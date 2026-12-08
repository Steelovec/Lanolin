use std::time::Duration;

use reqwest::{Client, RequestBuilder, StatusCode, Url, header::HeaderValue, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use thiserror::Error;
use tokio::sync::Mutex;

pub struct GitHubSync {
    base: Url,
    client: Client,
    key: HeaderValue,
    request: Mutex<()>,
}

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("Gitea Mirror connection settings are missing.")]
    Unconfigured,
    #[error("The Gitea Mirror URL or API key is invalid.")]
    Config,
    #[error("A GitHub sync request is already in progress.")]
    Busy,
    #[error("Lanolin could not reach Gitea Mirror. Check its URL and connection.")]
    Offline,
    #[error(
        "Gitea Mirror refused the request (HTTP {0}). Check its connection settings and use a write-enabled API key."
    )]
    Status(StatusCode),
    #[error(
        "Gitea Mirror returned an unexpected response. Check its activity log and configuration."
    )]
    Response,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Imported {
    success: bool,
    new_repositories: usize,
    failed_sources: Vec<String>,
}

#[derive(Deserialize)]
struct Tracked {
    success: bool,
    repositories: Vec<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    id: String,
    source_provider: Option<String>,
    status: String,
    mirrored_location: Option<String>,
}

#[derive(Deserialize)]
struct Queued {
    success: bool,
}

pub struct SyncResult {
    pub discovered: usize,
    pub pending: usize,
    pub queued: usize,
    pub failed_sources: usize,
}

impl GitHubSync {
    pub fn new(base: &str, key: &str) -> Result<Self, SyncError> {
        let base = Url::parse(base).map_err(|_| SyncError::Config)?;
        if !matches!(base.scheme(), "http" | "https")
            || base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(SyncError::Config);
        }
        let mut key = HeaderValue::from_str(key).map_err(|_| SyncError::Config)?;
        key.set_sensitive(true);
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|_| SyncError::Config)?;
        Ok(Self {
            base,
            client,
            key,
            request: Mutex::new(()),
        })
    }

    pub async fn run(&self) -> Result<SyncResult, SyncError> {
        let _request = self.request.try_lock().map_err(|_| SyncError::Busy)?;
        let imported: Imported = self
            .send(self.client.post(self.endpoint("api/sync")?))
            .await?;
        let tracked: Tracked = self
            .send(self.client.get(self.endpoint("api/github/repositories")?))
            .await?;
        if !imported.success || !tracked.success {
            return Err(SyncError::Response);
        }
        let mut pending = 0;
        let mut ids = Vec::new();
        for repo in tracked.repositories {
            if repo
                .source_provider
                .as_deref()
                .is_some_and(|kind| kind != "github")
            {
                continue;
            }
            match repo.status.as_str() {
                "mirrored" | "synced" => ids.push(repo.id),
                "failed" if repo.mirrored_location.is_some_and(|url| !url.is_empty()) => {
                    ids.push(repo.id);
                }
                "imported" | "failed" => pending += 1,
                _ => {}
            }
        }
        for batch in ids.chunks(250) {
            let queued: Queued = self
                .send(
                    self.client
                        .post(self.endpoint("api/job/sync-repo")?)
                        .json(&serde_json::json!({ "repositoryIds": batch })),
                )
                .await?;
            if !queued.success {
                return Err(SyncError::Response);
            }
        }
        Ok(SyncResult {
            discovered: imported.new_repositories,
            pending,
            queued: ids.len(),
            failed_sources: imported.failed_sources.len(),
        })
    }

    fn endpoint(&self, path: &str) -> Result<Url, SyncError> {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .map_err(|_| SyncError::Config)?
            .pop_if_empty()
            .extend(path.split('/'));
        Ok(url)
    }

    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, SyncError> {
        let response = request
            .header("x-api-key", self.key.clone())
            .send()
            .await
            .map_err(|_| SyncError::Offline)?;
        if !response.status().is_success() {
            return Err(SyncError::Status(response.status()));
        }
        response.json().await.map_err(|_| SyncError::Response)
    }
}

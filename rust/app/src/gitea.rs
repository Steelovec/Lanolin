use std::time::Duration;

use git_host_rs::port::{ProtocolError, repository_path};
use reqwest::{Client, Method, Response, StatusCode, Url, header::HeaderValue, redirect::Policy};
use serde::Deserialize;
use settings_rs::port::HostConfig;
use thiserror::Error;

const PAGE_LIMIT: u16 = 100;
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum HostError {
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error("invalid Git host configuration")]
    Config,
    #[error("could not connect to the Git host")]
    Transport,
    #[error("Git host returned HTTP {0}")]
    Status(StatusCode),
    #[error("Git host response exceeded its limit")]
    Limit,
    #[error("Git host returned an unexpected response")]
    Response,
    #[error("invalid repository ref or file path")]
    Path,
}

impl HostError {
    pub fn transient(&self) -> bool {
        matches!(self, Self::Transport)
            || matches!(self, Self::Status(status) if status.is_server_error() || *status == StatusCode::TOO_MANY_REQUESTS)
    }
}

pub struct Gitea {
    client: Client,
    base: String,
    authorization: HeaderValue,
    token: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Repository {
    #[serde(flatten)]
    base: git_host_rs::port::Repository,
    #[serde(default)]
    pub mirror: bool,
    pub mirror_updated: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

impl std::ops::Deref for Repository {
    type Target = git_host_rs::port::Repository;

    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub path: String,
    pub mode: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: Option<usize>,
    pub sha: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Commit {
    pub sha: String,
    commit: Option<CommitDetails>,
}

#[derive(Clone, Debug, Deserialize)]
struct CommitDetails {
    committer: Option<Committer>,
}

#[derive(Clone, Debug, Deserialize)]
struct Committer {
    date: Option<String>,
}

impl Commit {
    pub fn date(&self) -> &str {
        self.commit
            .as_ref()
            .and_then(|commit| commit.committer.as_ref())
            .and_then(|committer| committer.date.as_deref())
            .unwrap_or_default()
    }
}

#[derive(Deserialize)]
struct TreePage {
    tree: Option<Vec<Entry>>,
    truncated: bool,
}

impl Gitea {
    pub fn redact(&self, text: &str) -> String {
        text.replace(&self.token, "[redacted]")
    }

    pub fn protected_suffix(&self, text: &str) -> usize {
        crate::ai::protected_suffix(text, &self.token)
    }

    pub fn new(config: HostConfig) -> Result<Self, HostError> {
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| HostError::Config)?;
        let mut authorization = HeaderValue::from_str(&format!("token {}", config.token))
            .map_err(|_| HostError::Config)?;
        authorization.set_sensitive(true);
        Ok(Self {
            client,
            base: format!("{}/api/v1", config.url),
            authorization,
            token: config.token,
        })
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Response, HostError> {
        let mut url = Url::parse(&format!("{}{path}", self.base)).map_err(|_| HostError::Path)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().copied());
        }
        let exposed = url.as_str().contains(&self.token)
            || path.contains(&self.token)
            || query.iter().any(|(_, value)| value.contains(&self.token));
        if exposed {
            return Err(HostError::Path);
        }
        let response = self
            .client
            .request(method, url)
            .header(reqwest::header::AUTHORIZATION, self.authorization.clone())
            .send()
            .await
            .map_err(|_| HostError::Transport)?;
        let status = response.status();
        if !status.is_success() {
            return Err(HostError::Status(status));
        }
        Ok(response)
    }

    async fn body(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<u8>, HostError> {
        self.body_up_to(path, query, RESPONSE_LIMIT)
            .await?
            .ok_or(HostError::Limit)
    }

    async fn body_up_to(
        &self,
        path: &str,
        query: &[(&str, &str)],
        limit: usize,
    ) -> Result<Option<Vec<u8>>, HostError> {
        let mut response = self.request(Method::GET, path, query).await?;
        if response
            .content_length()
            .is_some_and(|size| size > limit as u64)
        {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| HostError::Transport)? {
            if bytes.len().saturating_add(chunk.len()) > limit {
                return Ok(None);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(Some(bytes))
    }

    pub async fn list_repos(&self) -> Result<Vec<Repository>, HostError> {
        let mut result = Vec::new();
        for page in 1..=PAGE_LIMIT {
            let bytes = self
                .body(
                    "/user/repos",
                    &[
                        ("page", &page.to_string()),
                        ("limit", "50"),
                        ("order_by", "id"),
                    ],
                )
                .await?;
            let repos: Option<Vec<Repository>> =
                serde_json::from_slice(&bytes).map_err(|_| ProtocolError::Response)?;
            let repos = repos.unwrap_or_default();
            let empty = repos.is_empty();
            result.extend(repos);
            if empty {
                return Ok(result);
            }
        }
        Err(HostError::Limit)
    }

    pub async fn repository(&self, repo: &str) -> Result<Repository, HostError> {
        let bytes = self.body(&repository_path(repo)?, &[]).await?;
        serde_json::from_slice(&bytes).map_err(|_| HostError::Response)
    }

    pub async fn tree(&self, repo: &str, sha: &str) -> Result<Vec<Entry>, HostError> {
        check_sha(sha)?;
        let path = format!("{}/git/trees/{sha}", repository_path(repo)?);
        let mut entries = Vec::new();
        for page in 1..=PAGE_LIMIT {
            let bytes = self
                .body(
                    &path,
                    &[
                        ("recursive", "true"),
                        ("page", &page.to_string()),
                        ("per_page", "1000"),
                    ],
                )
                .await?;
            let tree: TreePage = serde_json::from_slice(&bytes).map_err(|_| HostError::Response)?;
            entries.extend(tree.tree.unwrap_or_default());
            if !tree.truncated {
                return Ok(entries);
            }
        }
        Err(HostError::Limit)
    }

    pub async fn file(&self, repo: &str, sha: &str, path: &str) -> Result<Vec<u8>, HostError> {
        self.file_up_to(repo, sha, path, RESPONSE_LIMIT)
            .await?
            .ok_or(HostError::Limit)
    }

    pub async fn file_up_to(
        &self,
        repo: &str,
        sha: &str,
        path: &str,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, HostError> {
        check_sha(sha)?;
        let mut raw = Url::parse(&format!("{}{}/raw", self.base, repository_path(repo)?))
            .map_err(|_| HostError::Path)?;
        {
            let mut segments = raw.path_segments_mut().map_err(|_| HostError::Path)?;
            for part in path.split('/') {
                if matches!(part, "" | "." | "..") || part.contains(['\\', '\0']) {
                    return Err(HostError::Path);
                }
                segments.push(part);
            }
        }
        let endpoint = raw
            .path()
            .strip_prefix(
                Url::parse(&self.base)
                    .map_err(|_| HostError::Config)?
                    .path(),
            )
            .ok_or(HostError::Path)?;
        self.body_up_to(endpoint, &[("ref", sha)], limit).await
    }

    pub async fn commits(&self, repo: &str, branch: &str) -> Result<Vec<Commit>, HostError> {
        let path = format!("{}/commits", repository_path(repo)?);
        let bytes = self
            .body(&path, &[("sha", branch), ("limit", "1"), ("page", "1")])
            .await?;
        let commits: Vec<Commit> =
            serde_json::from_slice(&bytes).map_err(|_| HostError::Response)?;
        for commit in &commits {
            check_sha(&commit.sha)?;
        }
        Ok(commits)
    }

    pub async fn mirror_sync(&self, repo: &str) -> Result<(), HostError> {
        let path = format!("{}/mirror-sync", repository_path(repo)?);
        self.request(Method::POST, &path, &[]).await?;
        Ok(())
    }
}

fn check_sha(sha: &str) -> Result<(), HostError> {
    if matches!(sha.len(), 40 | 64) && sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(HostError::Path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, extract::Request, response::Response, routing::any};
    use serde_json::json;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    async fn fixture(request: Request) -> Response {
        assert_eq!(request.headers()["authorization"], "token fixture-token");
        let page = request.uri().query().unwrap_or_default();
        let body = match (request.method().as_str(), request.uri().path()) {
            ("GET", "/prefix/api/v1/user/repos") if page.contains("page=1") => json!([{
                "id": 42, "full_name":"me/project", "description":"Tools", "private":false,
                "default_branch":"main", "empty":false,
            }])
            .to_string(),
            ("GET", "/prefix/api/v1/user/repos") => "[]".into(),
            ("GET", "/prefix/api/v1/repos/me/project/commits") => {
                json!([{ "sha": SHA }]).to_string()
            }
            ("GET", path) if path.ends_with(SHA) => {
                let first = page.contains("page=1&");
                json!({"tree": [{"path": if first {"README.md"} else {"src/main.rs"},
                               "type": "blob", "mode": "100644"}], "truncated": first})
                .to_string()
            }
            ("GET", "/prefix/api/v1/repos/me/project/raw/docs/a%20b.md") => {
                assert_eq!(page, format!("ref={SHA}"));
                "# A tool".into()
            }
            ("POST", "/prefix/api/v1/repos/me/project/mirror-sync") => {
                return Response::builder().status(202).body(Body::empty()).unwrap();
            }
            _ => {
                return Response::builder()
                    .status(404)
                    .body(Body::from("fixture-token"))
                    .unwrap();
            }
        };
        Response::new(Body::from(body))
    }

    #[tokio::test]
    async fn reads_mocked_pages_and_only_posts_explicit_sync() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, Router::new().fallback(any(fixture)))
                .await
                .unwrap();
        });
        let client = Gitea::new(HostConfig {
            url: format!("http://{address}/prefix"),
            token: "fixture-token".into(),
        })
        .unwrap();
        assert_eq!(client.list_repos().await.unwrap()[0].id, 42);
        assert_eq!(
            client.commits("me/project", "main").await.unwrap()[0].sha,
            SHA
        );
        assert_eq!(client.tree("me/project", SHA).await.unwrap().len(), 2);
        assert_eq!(
            client.file("me/project", SHA, "docs/a b.md").await.unwrap(),
            b"# A tool"
        );
        assert!(client.file("me/project", SHA, "../outside").await.is_err());
        assert_eq!(
            client
                .repository("me/missing")
                .await
                .unwrap_err()
                .to_string(),
            "Git host returned HTTP 404 Not Found"
        );
        client.mirror_sync("me/project").await.unwrap();
        task.abort();
    }
}

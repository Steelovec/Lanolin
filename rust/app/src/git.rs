pub use crate::gitea::Repository;
use async_trait::async_trait;

use crate::gitea::{Commit, Entry, Gitea, HostError};

#[async_trait]
pub trait GitHost: Send + Sync {
    async fn list_repos(&self) -> Result<Vec<Repository>, HostError>;
    async fn repository(&self, name: &str) -> Result<Repository, HostError>;
    async fn tree(&self, name: &str, sha: &str) -> Result<Vec<Entry>, HostError>;
    async fn file(&self, name: &str, sha: &str, path: &str) -> Result<Vec<u8>, HostError>;
    async fn file_up_to(
        &self,
        name: &str,
        sha: &str,
        path: &str,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, HostError> {
        let bytes = self.file(name, sha, path).await?;
        Ok((bytes.len() <= limit).then_some(bytes))
    }
    async fn commits(&self, name: &str, branch: &str) -> Result<Vec<Commit>, HostError>;
    async fn mirror_sync(&self, name: &str) -> Result<(), HostError>;
    fn redact(&self, text: &str) -> String {
        text.to_owned()
    }
    fn protected_suffix(&self, _text: &str) -> usize {
        0
    }
}

#[async_trait]
impl GitHost for Gitea {
    async fn list_repos(&self) -> Result<Vec<Repository>, HostError> {
        Gitea::list_repos(self).await
    }
    async fn repository(&self, name: &str) -> Result<Repository, HostError> {
        Gitea::repository(self, name).await
    }
    async fn tree(&self, name: &str, sha: &str) -> Result<Vec<Entry>, HostError> {
        Gitea::tree(self, name, sha).await
    }
    async fn file(&self, name: &str, sha: &str, path: &str) -> Result<Vec<u8>, HostError> {
        Gitea::file(self, name, sha, path).await
    }
    async fn file_up_to(
        &self,
        name: &str,
        sha: &str,
        path: &str,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, HostError> {
        Gitea::file_up_to(self, name, sha, path, limit).await
    }
    async fn commits(&self, name: &str, branch: &str) -> Result<Vec<Commit>, HostError> {
        Gitea::commits(self, name, branch).await
    }
    async fn mirror_sync(&self, name: &str) -> Result<(), HostError> {
        Gitea::mirror_sync(self, name).await
    }
    fn redact(&self, text: &str) -> String {
        Gitea::redact(self, text)
    }
    fn protected_suffix(&self, text: &str) -> usize {
        Gitea::protected_suffix(self, text)
    }
}

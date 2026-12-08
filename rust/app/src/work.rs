use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{StreamExt, TryStreamExt, stream};
use sqlx::SqlitePool;
use thiserror::Error;

use crate::{
    ai::{self, Ai, AiError, Metadata},
    db::{self, DbError},
    git::{GitHost, Repository},
    gitea::{Commit, Entry, HostError},
    github_sync::GitHubSync,
    jobs::{self, Job, Kind, Outcome},
    retrieval::{self, Source, VectorChunk},
};

pub struct Library {
    pub db: SqlitePool,
    pub git: Box<dyn GitHost>,
    pub github_sync: Option<GitHubSync>,
    pub ai: Box<dyn Ai>,
    pub max_input_chars: usize,
    pub max_file_bytes: usize,
    pub embedding_parallelism: usize,
    pub job_timeout: Duration,
    pub chat_chunks: u32,
    pub stats: Mutex<Stats>,
}

#[derive(Default)]
pub struct Stats {
    pub index: Option<Progress>,
    pub average_files: usize,
    pub total_time: Duration,
    pub checked_at: HashMap<i64, i64>,
    pub failures: HashMap<(String, Kind), (String, WorkError)>,
}

impl Stats {
    pub fn seconds_per_file(&self) -> Option<f64> {
        (self.average_files > 0).then(|| self.total_time.as_secs_f64() / self.average_files as f64)
    }
}

pub struct Progress {
    pub name: String,
    pub sha: String,
    pub files: usize,
    pub fetched: usize,
    pub chunks: usize,
    pub embedded: usize,
    pub started: Instant,
}

impl Progress {
    pub fn percent(&self) -> usize {
        if self.files == 0 {
            return 0;
        }
        let read = self.fetched * 20 / self.files;
        let embed = self.embedded * 79 / self.chunks.max(1);
        read + embed
    }
}

#[derive(Debug, Error)]
pub enum WorkError {
    #[error(transparent)]
    Db(#[from] DbError),
    #[error(transparent)]
    Host(#[from] HostError),
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error("repository changed while the request was running")]
    Identity,
    #[error("this repository has no commits")]
    Empty,
    #[error("this repository is not an active pull mirror")]
    NotMirror,
    #[error("repository job timed out")]
    Timeout,
}

impl WorkError {
    fn retry(&self) -> bool {
        match self {
            Self::Host(error) => error.transient(),
            Self::Ai(error) => error.transient(),
            Self::Db(_) | Self::Timeout => true,
            _ => false,
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_secs()).ok())
        .unwrap_or_default()
}

impl Library {
    pub fn stats(&self) -> MutexGuard<'_, Stats> {
        self.stats.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn index_progress(&self, job: &Job, change: impl FnOnce(&mut Progress)) {
        if let Some(progress) = self.stats().index.as_mut()
            && progress.name == job.full_name
            && progress.sha == job.commit_sha
        {
            change(progress);
        }
    }

    pub async fn current(&self, name: &str) -> Result<(Repository, Option<String>), WorkError> {
        let repo = self.git.repository(name).await?;
        if repo.full_name != name {
            return Err(WorkError::Identity);
        }
        let head = self.head(&repo).await?;
        Ok((repo, head.map(|commit| commit.sha)))
    }

    async fn head(&self, repo: &Repository) -> Result<Option<Commit>, WorkError> {
        if repo.empty {
            return Ok(None);
        }
        Ok(self
            .git
            .commits(&repo.full_name, &repo.default_branch)
            .await?
            .into_iter()
            .next())
    }

    async fn observe(
        &self,
        connection: &mut sqlx::SqliteConnection,
        repo: &Repository,
        head: Option<&Commit>,
        refresh: bool,
    ) -> Result<(), WorkError> {
        db::record_repository(
            connection,
            &repo.full_name,
            repo.id,
            head.map(|commit| commit.sha.as_str()),
        )
        .await?;
        if let Some(head) = head
            && self.ai.check_privacy(repo.private).is_ok()
        {
            sqlx::query(
                "INSERT INTO jobs(full_name, commit_sha, kind, available_at)
                 SELECT full_name, head_sha, 'metadata', coalesce(min(unixepoch(?4), ?5), ?5)
                 FROM repositories WHERE full_name = ?1 AND host_id = ?2 AND head_sha = ?3
                 UNION ALL
                 SELECT full_name, head_sha, 'index', coalesce(min(unixepoch(?4), ?5), ?5)
                 FROM repositories WHERE full_name = ?1 AND host_id = ?2 AND head_sha = ?3
                 AND (?7 OR NOT EXISTS (
                     SELECT 1 FROM indexed_commits WHERE full_name = ?1 AND commit_sha = ?3 AND model = ?6
                 ))
                 ON CONFLICT(full_name, commit_sha, kind) DO UPDATE SET
                    state = 'queued', attempts = 0, available_at = excluded.available_at
                 WHERE (jobs.kind = 'index' AND jobs.state = 'done')
                    OR (jobs.state = 'failed' AND ?7)",
            )
            .bind(&repo.full_name).bind(repo.id).bind(&head.sha)
            .bind(head.date()).bind(now()).bind(self.ai.embedding_model()).bind(refresh)
            .execute(&mut *connection).await.map_err(DbError::from)?;
        }
        Ok(())
    }

    pub async fn refresh(&self, name: &str) -> Result<(), WorkError> {
        let repo = self.git.repository(name).await?;
        if repo.full_name != name {
            return Err(WorkError::Identity);
        }
        let head = self.head(&repo).await?;
        let mut transaction = self
            .db
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(DbError::from)?;
        self.observe(&mut transaction, &repo, head.as_ref(), true)
            .await?;
        if repo.mirror && !repo.archived {
            jobs::request_mirror_on(&mut transaction, name, now()).await?;
        }
        transaction.commit().await.map_err(DbError::from)?;
        self.stats().checked_at.insert(repo.id, now());
        Ok(())
    }

    pub async fn discover(&self) -> Result<(), WorkError> {
        let repos = self.git.list_repos().await?;
        let heads: Vec<_> = stream::iter(repos)
            .map(|repo| async move {
                let head = self.head(&repo).await;
                (repo, head)
            })
            .buffer_unordered(6)
            .collect()
            .await;
        let mut transaction = self
            .db
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(DbError::from)?;
        let mut checked = Vec::new();
        for (repo, head) in heads {
            match head {
                Ok(head) => {
                    self.observe(&mut transaction, &repo, head.as_ref(), false)
                        .await?;
                    checked.push((repo.id, now()));
                }
                Err(error) => eprintln!("Repository head check failed: {error}"),
            }
        }
        transaction.commit().await.map_err(DbError::from)?;
        self.stats().checked_at = checked.into_iter().collect();
        Ok(())
    }

    pub async fn sync_mirrors(&self, name: Option<&str>) -> Result<usize, WorkError> {
        let repos = if let Some(name) = name {
            let repo = self.git.repository(name).await?;
            if repo.full_name != name {
                return Err(WorkError::Identity);
            }
            if !repo.mirror || repo.archived {
                return Err(WorkError::NotMirror);
            }
            vec![repo]
        } else {
            self.git.list_repos().await?
        };
        let mut transaction = self
            .db
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(DbError::from)?;
        let mut count = 0;
        let time = now();
        for repo in repos
            .into_iter()
            .filter(|repo| repo.mirror && !repo.archived)
        {
            let name = &repo.full_name;
            db::forget_replaced_repository(&mut transaction, name, repo.id).await?;
            sqlx::query("INSERT INTO repositories (full_name, host_id) VALUES (?, ?) ON CONFLICT DO NOTHING")
                .bind(name)
                .bind(repo.id)
                .execute(&mut *transaction)
                .await
                .map_err(DbError::from)?;
            jobs::request_mirror_on(&mut transaction, name, time).await?;
            count += 1;
        }
        transaction.commit().await.map_err(DbError::from)?;
        Ok(count)
    }

    pub fn redact(&self, value: &str) -> String {
        self.ai.redact(&self.git.redact(value))
    }

    pub fn redact_stream_piece(&self, pending: &mut String, token: &str) -> String {
        pending.push_str(token);
        let mut safe = self.redact(pending);
        let suffix = self
            .ai
            .protected_suffix(&safe)
            .max(self.git.protected_suffix(&safe));
        *pending = safe.split_off(safe.len() - suffix);
        safe
    }

    pub async fn metadata(
        &self,
        name: &str,
        sha: &str,
        host_id: i64,
    ) -> Result<Option<Metadata>, WorkError> {
        let cached: Option<(String, String)> = sqlx::query_as(
            "SELECT description, tags_json FROM metadata JOIN repositories USING(full_name) WHERE full_name = ? AND commit_sha = ? AND host_id = ?",
        ).bind(name).bind(sha).bind(host_id).fetch_optional(&self.db).await.map_err(DbError::from)?;
        cached
            .map(|(description, tags)| {
                let tags = serde_json::from_str(&tags).map_err(|_| AiError::Response)?;
                Ok(Metadata { description, tags })
            })
            .transpose()
    }

    pub async fn enqueue(&self, name: &str, kind: Kind) -> Result<(), WorkError> {
        let (repo, sha) = self.current(name).await?;
        if !matches!(kind, Kind::Mirror) {
            self.ai.check_privacy(repo.private)?;
            if sha.is_none() {
                return Err(WorkError::Empty);
            }
        }
        db::set_repository(&self.db, name, repo.id, sha.as_deref()).await?;
        match kind {
            Kind::Mirror => jobs::request_mirror(&self.db, name, now()).await?,
            _ => {
                jobs::enqueue(
                    &self.db,
                    kind,
                    name,
                    sha.as_deref().ok_or(WorkError::Empty)?,
                    now(),
                )
                .await?
            }
        }
        Ok(())
    }

    pub(crate) async fn verify_identity(&self, name: &str, id: i64) -> Result<(), WorkError> {
        let current = self.git.repository(name).await?;
        if current.id != id || current.full_name != name {
            return Err(WorkError::Identity);
        }
        self.ai.check_privacy(current.private)?;
        Ok(())
    }

    async fn run_job(&self, kind: Kind, job: &Job) -> Result<(), WorkError> {
        let repo = self.git.repository(&job.full_name).await?;
        let expected: Option<i64> =
            sqlx::query_scalar("SELECT host_id FROM repositories WHERE full_name = ?")
                .bind(&job.full_name)
                .fetch_optional(&self.db)
                .await
                .map_err(DbError::from)?;
        if repo.full_name != job.full_name
            || repo.id != job.host_id
            || expected != Some(job.host_id)
        {
            return Err(WorkError::Identity);
        }
        if matches!(kind, Kind::Mirror) {
            if !repo.mirror || repo.archived {
                return Err(WorkError::NotMirror);
            }
            self.git.mirror_sync(&repo.full_name).await?;
            return Ok(());
        }
        self.ai.check_privacy(repo.private)?;
        match kind {
            Kind::Metadata => self.generate(job, &repo).await,
            Kind::Index => self.index(job, &repo).await,
            Kind::Mirror => Ok(()),
        }
    }

    async fn generate(&self, job: &Job, repo: &Repository) -> Result<(), WorkError> {
        let name = &job.full_name;
        let sha = &job.commit_sha;
        if self.metadata(name, sha, repo.id).await?.is_some() {
            return Ok(());
        }
        let mut tree = self.git.tree(name, sha).await?;
        tree.retain(|entry| supported(entry, self.max_file_bytes));
        tree.sort_by(|left, right| left.path.cmp(&right.path));
        let readme = if let Some(entry) = tree.iter().find(|entry| is_readme(&entry.path)) {
            self.git
                .file_up_to(name, sha, &entry.path, self.max_file_bytes)
                .await?
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .filter(|text| indexable_text(text))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let budget = self.max_input_chars.min(100_000);
        let files = tree
            .iter()
            .map(|entry| entry.path.as_str())
            .take(200)
            .collect::<Vec<_>>()
            .join("\n");
        let project = serde_json::json!({
            "readme": self.redact(&readme).chars().take(budget / 2).collect::<String>(),
            "file_tree": self.redact(&files).chars().take(budget.div_ceil(2)).collect::<String>(),
        });
        self.verify_identity(name, repo.id).await?;
        let metadata = ai::describe(self.ai.as_ref(), &project.to_string(), repo.private).await?;
        if self.redact(&metadata.description) != metadata.description
            || metadata.tags.iter().any(|tag| self.redact(tag) != *tag)
        {
            return Err(AiError::Credential.into());
        }
        let tags = serde_json::to_string(&metadata.tags).map_err(|_| AiError::Response)?;
        sqlx::query(
            "INSERT OR IGNORE INTO metadata(full_name, commit_sha, description, tags_json)
             SELECT full_name, ?, ?, ? FROM repositories WHERE full_name = ? AND host_id = ?",
        )
        .bind(sha)
        .bind(metadata.description)
        .bind(tags)
        .bind(name)
        .bind(repo.id)
        .execute(&self.db)
        .await
        .map_err(DbError::from)?;
        Ok(())
    }

    async fn index(&self, job: &Job, repo: &Repository) -> Result<(), WorkError> {
        let name = &job.full_name;
        let sha = &job.commit_sha;
        let model = self.ai.embedding_model();
        let tree = index_entries(self.git.tree(name, sha).await?, self.max_file_bytes);
        self.index_progress(job, |progress| progress.files = tree.len());
        let previous = if retrieval::indexed(&self.db, name, sha, model, repo.id).await? {
            Some(sha.clone())
        } else {
            retrieval::previous_index(&self.db, name, model, repo.id).await?
        };
        let mut previous_hashes = HashMap::new();
        if let Some(previous) = &previous {
            let previous_tree = if previous == sha {
                tree.clone()
            } else {
                match self.git.tree(name, previous).await {
                    Ok(tree) => index_entries(tree, self.max_file_bytes),
                    // A force-push can make the old tree unreachable.
                    Err(HostError::Status(reqwest::StatusCode::NOT_FOUND)) => Vec::new(),
                    Err(error) => return Err(error.into()),
                }
            };
            let cached: HashSet<_> = retrieval::cached_files(&self.db, name, previous, model)
                .await?
                .into_iter()
                .filter(|(_, first_chunk, _)| indexable_text(first_chunk))
                .map(|(path, _, _)| path)
                .collect();
            previous_hashes.extend(
                previous_tree
                    .into_iter()
                    .filter(|entry| cached.contains(&entry.path))
                    .filter_map(|entry| Some((entry.path, entry.sha?))),
            );
        }
        let mut sources = Vec::new();
        let mut unchanged = Vec::new();
        for entry in tree {
            self.index_progress(job, |progress| progress.fetched += 1);
            if entry
                .sha
                .as_ref()
                .is_some_and(|sha| previous_hashes.get(&entry.path) == Some(sha))
                && self.redact(&entry.path) == entry.path
            {
                unchanged.push(entry.path);
                continue;
            }
            let Some(raw) = self
                .git
                .file_up_to(name, sha, &entry.path, self.max_file_bytes)
                .await?
            else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(&raw) else {
                continue;
            };
            if !indexable_text(text) {
                continue;
            }
            let text = self.redact(text);
            let lines: Vec<_> = text.lines().collect();
            for (index, lines) in lines.chunks(30).enumerate() {
                let content = lines.join("\n").chars().take(1800).collect::<String>();
                if content.trim().is_empty() {
                    continue;
                }
                sources.push(Source {
                    path: self.redact(&entry.path),
                    line_start: (index * 30 + 1) as i64,
                    line_end: (index * 30 + lines.len()) as i64,
                    content,
                });
            }
        }
        self.index_progress(job, |progress| progress.chunks = sources.len());
        let mut sources = sources.into_iter();
        let batches = std::iter::from_fn(|| {
            let batch: Vec<_> = sources.by_ref().take(8).collect();
            (!batch.is_empty()).then_some(batch)
        });
        let chunks: Vec<VectorChunk> = stream::iter(batches)
            .map(|batch| async move {
                self.verify_identity(name, repo.id).await?;
                let texts: Vec<_> = batch.iter().map(|source| source.content.as_str()).collect();
                let embeddings = self.ai.embed_batch(&texts).await?;
                if embeddings.len() != batch.len() {
                    return Err(WorkError::Ai(AiError::Response));
                }
                self.index_progress(job, |progress| progress.embedded += batch.len());
                Ok(batch
                    .into_iter()
                    .zip(embeddings)
                    .map(|(source, embedding)| VectorChunk { source, embedding })
                    .collect::<Vec<_>>())
            })
            .buffer_unordered(self.embedding_parallelism)
            .try_fold(Vec::new(), |mut chunks, batch| async {
                chunks.extend(batch);
                Ok(chunks)
            })
            .await?;
        let mut transaction = self
            .db
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(DbError::from)?;
        let current: Option<i64> =
            sqlx::query_scalar("SELECT host_id FROM repositories WHERE full_name = ?")
                .bind(name)
                .fetch_optional(&mut *transaction)
                .await
                .map_err(DbError::from)?;
        if current != Some(repo.id) {
            return Err(WorkError::Identity);
        }
        let keep = if previous.as_deref() == Some(sha) {
            unchanged.as_slice()
        } else {
            &[]
        };
        retrieval::store(&mut transaction, name, sha, model, chunks, keep).await?;
        if let Some(previous) = previous.filter(|previous| previous != sha) {
            for path in unchanged {
                retrieval::reuse_file(&mut transaction, name, &previous, sha, model, &path).await?;
            }
        }
        transaction.commit().await.map_err(DbError::from)?;
        Ok(())
    }

    pub async fn process_one(&self, kind: Kind, time: i64) -> Result<bool, WorkError> {
        let Some(job) = jobs::claim(&self.db, kind, time).await? else {
            return Ok(false);
        };
        let start = Instant::now();
        if matches!(kind, Kind::Index) {
            self.stats().index = Some(Progress {
                name: job.full_name.clone(),
                sha: job.commit_sha.clone(),
                files: 0,
                fetched: 0,
                chunks: 0,
                embedded: 0,
                started: start,
            });
        }
        let result = tokio::time::timeout(self.job_timeout, self.run_job(kind, &job))
            .await
            .unwrap_or(Err(WorkError::Timeout));
        let elapsed = start.elapsed();
        let outcome = match &result {
            Ok(()) => Outcome::Done,
            Err(error) if error.retry() && job.attempts < 3 => Outcome::Retry,
            Err(_) => Outcome::Failed,
        };
        let mut files = 0;
        if matches!(kind, Kind::Index) {
            let mut stats = self.stats();
            if let Some(progress) = stats.index.take() {
                files = progress.files;
                if result.is_ok() && files != 0 {
                    stats.average_files += files;
                    stats.total_time += elapsed;
                }
            }
        }
        jobs::settle(&self.db, &job, outcome, time.max(now())).await?;
        eprintln!(
            "Lanolin job kind={} id={} attempt={} outcome={:?} elapsed_ms={} files={} error={}",
            kind.name(),
            job.id,
            job.attempts,
            outcome,
            elapsed.as_millis(),
            files,
            result
                .as_ref()
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default(),
        );
        let mut stats = self.stats();
        let key = (job.full_name, kind);
        if matches!(outcome, Outcome::Failed)
            && let Err(error) = result
        {
            stats.failures.insert(key, (job.commit_sha, error));
        } else {
            stats.failures.remove(&key);
        }
        Ok(true)
    }
}

pub fn workers(library: Arc<Library>) -> [tokio::task::JoinHandle<()>; 4] {
    let discovery = library.clone();
    let discovery = tokio::spawn(async move {
        loop {
            if let Err(error) = discovery.discover().await {
                eprintln!("Repository discovery failed: {error}");
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
    let [mirror, metadata, index] = [Kind::Mirror, Kind::Metadata, Kind::Index].map(|kind| {
        let library = library.clone();
        tokio::spawn(async move {
            loop {
                match library.process_one(kind, now()).await {
                    Ok(true) => continue,
                    Ok(false) => (),
                    Err(error) => eprintln!("{error}"),
                }
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        })
    });
    [discovery, mirror, metadata, index]
}

fn index_entries(mut tree: Vec<Entry>, max_bytes: usize) -> Vec<Entry> {
    tree.retain(|entry| supported(entry, max_bytes));
    tree.sort_by(|left, right| {
        (!is_readme(&left.path), &left.path).cmp(&(!is_readme(&right.path), &right.path))
    });
    tree
}

pub(crate) fn is_readme(path: &str) -> bool {
    matches!(
        path.to_ascii_lowercase().as_str(),
        "readme" | "readme.md" | "readme.rst" | "readme.txt" | "readme.markdown"
    )
}

fn indexable_text(text: &str) -> bool {
    !text
        .bytes()
        .any(|byte| byte.is_ascii_control() && !matches!(byte, b'\t' | b'\r' | b'\n' | 12))
        && !text.lines().take(5).any(|line| {
            let line = line.to_ascii_lowercase();
            [
                "@generated",
                "do not edit",
                "automatically generated",
                "auto-generated",
            ]
            .iter()
            .any(|marker| line.contains(marker))
        })
}

pub(crate) fn supported(entry: &Entry, max_bytes: usize) -> bool {
    entry.kind == "blob"
        && entry.size.is_none_or(|size| size <= max_bytes)
        && matches!(entry.mode.as_str(), "100644" | "100755")
        && entry.path.split('/').all(|segment| {
            let lower = segment.to_ascii_lowercase();
            !lower.is_empty()
                && !lower.starts_with('.')
                && !lower.ends_with(".lock")
                && !lower.contains(".min.")
                && !lower.contains(".generated.")
                && !matches!(
                    lower.as_str(),
                    "package-lock.json"
                        | "npm-shrinkwrap.json"
                        | "pnpm-lock.yaml"
                        | "vendor"
                        | "vendors"
                        | "third_party"
                        | "third-party"
                        | "generated"
                        | "gen"
                        | "coverage"
                        | "node_modules"
                        | "target"
                        | "build"
                        | "dist"
                        | "venv"
                        | "env"
                        | "secrets"
                )
        })
        && (is_readme(&entry.path)
            || entry.path.rsplit_once('.').is_some_and(|(_, ext)| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "txt"
                        | "md"
                        | "rst"
                        | "rs"
                        | "py"
                        | "sh"
                        | "go"
                        | "java"
                        | "js"
                        | "ts"
                        | "tsx"
                        | "jsx"
                        | "c"
                        | "h"
                        | "cpp"
                        | "sql"
                        | "rb"
                        | "php"
                        | "css"
                        | "html"
                        | "toml"
                        | "yaml"
                        | "yml"
                        | "json"
                        | "xml"
                        | "swift"
                        | "kt"
                        | "cs"
                        | "vue"
                )
            }))
}

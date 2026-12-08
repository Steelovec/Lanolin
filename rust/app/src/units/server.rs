use std::{env, net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail};
use lanolin::{
    ai, db,
    gitea::Gitea,
    github_sync::GitHubSync,
    web,
    work::{Library, workers},
};
use settings_rs::port::{HostConfig, Provider, ProviderConfig};

pub async fn library(git: Gitea, config: ProviderConfig) -> Result<Library> {
    let get = |key: &str| env::var(key).ok();
    let max_input_chars = config.max_input_chars;
    let embedding_model = get("LANOLIN_EMBEDDING_MODEL").unwrap_or_else(|| {
        match config.provider {
            Provider::Ollama => "nomic-embed-text",
            Provider::Api => "text-embedding-3-small",
        }
        .into()
    });
    if embedding_model.trim().is_empty() {
        bail!("LANOLIN_EMBEDDING_MODEL must name an embedding model");
    }
    let path =
        PathBuf::from(get("LANOLIN_DB_PATH").unwrap_or_else(|| "data/lanolin/lanolin.db".into()));
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .context("could not create the Lanolin database directory")?;
    }
    let max_file_bytes = positive_env("LANOLIN_MAX_FILE_BYTES", 128 * 1024, 1024 * 1024)?;
    let github_sync = match (get("GITEA_MIRROR_URL"), get("GITEA_MIRROR_API_KEY")) {
        (Some(url), Some(key)) if !url.trim().is_empty() && !key.trim().is_empty() => {
            Some(GitHubSync::new(&url, &key)?)
        }
        _ => None,
    };
    Ok(Library {
        db: db::open(&path).await?,
        git: Box::new(git),
        github_sync,
        ai: ai::configured(config, embedding_model)?,
        max_input_chars,
        stats: Default::default(),
        max_file_bytes,
        embedding_parallelism: positive_env("LANOLIN_EMBEDDING_PARALLELISM", 3, 16)?,
        chat_chunks: positive_env("LANOLIN_CHAT_CHUNKS", 4, 12)? as u32,
        job_timeout: Duration::from_secs(
            positive_env("LANOLIN_JOB_TIMEOUT_SECONDS", 720, 840)? as u64
        ),
    })
}

#[tokio::main]
pub async fn run() -> Result<()> {
    let get = |key: &str| env::var(key).ok();
    let host = HostConfig::from_lookup(get)?;
    let config = ProviderConfig::from_lookup(get)?;
    let library = Arc::new(library(Gitea::new(host)?, config).await?);
    let address: SocketAddr = get("LANOLIN_LISTEN_ADDR")
        .as_deref()
        .unwrap_or("127.0.0.1:7080")
        .parse()
        .context("LANOLIN_LISTEN_ADDR must be a socket address")?;
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .context("could not bind Lanolin listener")?;
    eprintln!("Lanolin listening on http://{}", listener.local_addr()?);
    let tasks = workers(library.clone());
    let result = axum::serve(listener, web::router(library)).await;
    for task in tasks {
        task.abort();
    }
    result.context("Lanolin server failed")
}

fn positive_env(key: &str, default: usize, max: usize) -> Result<usize> {
    match env::var(key) {
        Ok(value) => value
            .parse::<usize>()
            .ok()
            .filter(|value| (1..=max).contains(value))
            .with_context(|| format!("{key} must be between 1 and {max}")),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(_) => bail!("{key} must be a positive integer"),
    }
}

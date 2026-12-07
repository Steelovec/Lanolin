use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use git_host_rs::port::repository_path;
use lanolin::{
    ai,
    gitea::{Gitea, HostError},
    jobs::Kind,
};
use serde_json::json;
use settings_rs::port::{HostConfig, ProviderConfig};

pub fn args(command: &str, original: &ArgMatches) -> Result<ArgMatches, clap::Error> {
    let extra = original
        .get_many::<OsString>("args")
        .into_iter()
        .flatten()
        .cloned();
    let parser = match command {
        "describe" => Command::new("describe")
            .bin_name("lanolin describe")
            .arg(
                Arg::new("path")
                    .required(true)
                    .value_parser(value_parser!(PathBuf)),
            )
            .arg(flag("private")),
        "propose" => Command::new("propose")
            .bin_name("lanolin propose")
            .arg(Arg::new("repo").long("repo"))
            .arg(limit())
            .arg(flag("dry-run"))
            .arg(flag("overwrite")),
        "apply" => Command::new("apply")
            .bin_name("lanolin apply")
            .arg(limit())
            .arg(flag("yes"))
            .arg(flag("dry-run"))
            .arg(flag("overwrite")),
        "serve" => Command::new("serve").bin_name("lanolin serve"),
        _ => Command::new("check-provider").bin_name("lanolin check-provider"),
    };
    parser.try_get_matches_from(std::iter::once(OsString::from(command)).chain(extra))
}

fn flag(name: &'static str) -> Arg {
    Arg::new(name).long(name).action(ArgAction::SetTrue)
}

fn limit() -> Arg {
    Arg::new("limit")
        .long("limit")
        .value_parser(value_parser!(u64).range(1..))
}

fn get(key: &str) -> Option<String> {
    env::var(key).ok()
}

#[tokio::main]
pub async fn check_provider() -> Result<()> {
    let config = ProviderConfig::from_lookup(get)?;
    let model = config.model.clone();
    let ai = ai::configured(config, String::new())?;
    let time = Instant::now();
    if ai.complete("", "Reply with OK.").await?.trim().is_empty() {
        bail!("Provider returned an empty completion.");
    }
    println!(
        "{}",
        json!({
            "status":"success", "model": ai.redact(&model),
            "response_seconds": (time.elapsed().as_secs_f64() * 1000.0).round() / 1000.0
        })
    );
    Ok(())
}

#[tokio::main]
pub async fn describe(args: ArgMatches) -> Result<()> {
    let config = ProviderConfig::from_lookup(get)?;
    let limit = config.max_input_chars;
    let private = args.get_flag("private");
    let ai = ai::configured(config, String::new())?;
    ai.check_privacy(private)?;
    let path = args
        .get_one::<PathBuf>("path")
        .context("PATH must be a project folder.")?;
    if !path.is_dir() {
        bail!("PATH must be a project folder.");
    }
    let input =
        local_context(path, limit).context("Could not read the project folder or README.")?;
    let confidence = if input["readme"].as_str().is_some_and(|s| !s.is_empty()) {
        "normal"
    } else {
        "low"
    };
    let metadata = ai::describe(ai.as_ref(), &input.to_string(), private).await?;
    println!(
        "{}",
        json!({"description":metadata.description,"tags":metadata.tags,"confidence":confidence})
    );
    Ok(())
}

fn local_context(root: &Path, limit: usize) -> std::io::Result<serde_json::Value> {
    let mut todo = vec![root.to_path_buf()];
    let mut names = Vec::new();
    let mut readmes = Vec::new();
    let mut languages = BTreeMap::<&str, usize>::new();
    while let Some(directory) = todo.pop() {
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with('.')
                || matches!(
                    name.as_str(),
                    "node_modules"
                        | "venv"
                        | "env"
                        | "virtualenv"
                        | "__pycache__"
                        | "build"
                        | "dist"
                        | "target"
                        | "out"
                )
            {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                todo.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let language = match extension.as_str() {
                "py" => Some("Python"),
                "rs" => Some("Rust"),
                "js" | "jsx" => Some("JavaScript"),
                "ts" | "tsx" => Some("TypeScript"),
                "go" => Some("Go"),
                "rb" => Some("Ruby"),
                "sh" => Some("Shell"),
                "c" => Some("C"),
                "cpp" => Some("C++"),
                "html" => Some("HTML"),
                "java" => Some("Java"),
                "css" => Some("CSS"),
                "sql" => Some("SQL"),
                _ => None,
            };
            let manifest = matches!(
                name.as_str(),
                "dockerfile"
                    | "makefile"
                    | "go.mod"
                    | "cargo.toml"
                    | "package.json"
                    | "pyproject.toml"
                    | "requirements.txt"
                    | "gemfile"
                    | "composer.json"
                    | "pom.xml"
                    | "build.gradle"
                    | "tsconfig.json"
            );
            let readme = matches!(
                name.as_str(),
                "readme" | "readme.md" | "readme.rst" | "readme.txt"
            );
            if let Some(language) = language {
                *languages.entry(language).or_default() += 1;
            }
            if manifest
                || language.is_some()
                || readme
                || matches!(
                    extension.as_str(),
                    "md" | "rst" | "txt" | "toml" | "json" | "yaml" | "yml" | "ini" | "xml"
                )
            {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                names.push((
                    !manifest,
                    relative.components().count(),
                    relative.to_string_lossy().into_owned(),
                ));
            }
            if readme && directory == root {
                readmes.push(path);
            }
        }
    }
    names.sort();
    readmes.sort();
    let mut readme = Vec::new();
    if let Some(path) = readmes.first() {
        fs::File::open(path)?
            .take(limit.min(100_000).saturating_mul(4) as u64 + 3)
            .read_to_end(&mut readme)?;
    }
    let limit = limit.min(100_000);
    let readme = String::from_utf8_lossy(&readme);
    let readme = readme
        .trim_start_matches('\u{feff}')
        .trim()
        .chars()
        .take(limit)
        .collect::<String>();
    let mut languages: Vec<_> = languages.into_iter().collect();
    languages.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), *name));
    let language_text = languages
        .into_iter()
        .map(|(name, _)| name)
        .collect::<Vec<_>>()
        .join(", ");
    let language_text: String = language_text.chars().take(limit / 5).collect();
    let remaining = limit - language_text.chars().count();
    let tree_budget = (remaining / 2).max(remaining.saturating_sub(readme.chars().count()));
    let mut tree = String::new();
    let mut used = 0;
    for (_, _, name) in names {
        let newline = usize::from(!tree.is_empty());
        let next = used + newline + name.chars().count();
        if next > tree_budget {
            break;
        }
        if newline == 1 {
            tree.push('\n');
        }
        tree.push_str(&name);
        used = next;
    }
    let readme: String = readme
        .chars()
        .take(remaining.saturating_sub(used))
        .collect();
    Ok(json!({"readme": readme, "file_tree":tree, "languages":language_text}))
}

pub fn apply() -> Result<()> {
    HostConfig::from_lookup(get)?;
    bail!(
        "Forgejo metadata writes have been retired. Use the repository page to generate and store metadata in Lanolin."
    );
}

#[tokio::main]
pub async fn propose(args: ArgMatches) -> Result<()> {
    let host = HostConfig::from_lookup(get)?;
    let dry_run = args.get_flag("dry-run");
    let config = (!dry_run)
        .then(|| ProviderConfig::from_lookup(get))
        .transpose()?;
    let requested = args
        .get_one::<String>("repo")
        .filter(|name| !name.is_empty());
    let git = Gitea::new(host)?;
    let repos = if let Some(name) = requested {
        repository_path(name)?;
        vec![git.repository(name).await.map_err(legacy_host_error)?]
    } else {
        git.list_repos().await.map_err(legacy_host_error)?
    };
    let limit = args.get_one::<u64>("limit").copied().unwrap_or(u64::MAX);
    let candidates: Vec<_> = repos
        .into_iter()
        .filter(|repo| args.get_flag("overwrite") || repo.description.trim().is_empty())
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .collect();
    if dry_run {
        for repo in candidates {
            println!(
                "Would consider {}{}.",
                json!(git.redact(&repo.full_name)),
                if repo.private { " (private)" } else { "" }
            );
        }
        return Ok(());
    }

    let config = config.context("missing provider configuration")?;
    let library = super::server::library(git, config).await?;
    let mut queued = 0;
    for repository in candidates {
        if library.ai.check_privacy(repository.private).is_ok() && !repository.empty {
            library
                .enqueue(&repository.full_name, Kind::Metadata)
                .await?;
            queued += 1;
        }
    }
    println!("Queued {queued} metadata job(s).");
    Ok(())
}

fn legacy_host_error(error: HostError) -> anyhow::Error {
    match error {
        HostError::Transport => {
            anyhow::anyhow!("Could not complete the Forgejo GET request. Check the connection.")
        }
        error => error.into(),
    }
}

pub fn status(result: Result<()>) -> std::process::ExitCode {
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

pub fn parse_error(error: clap::Error) -> std::process::ExitCode {
    let status = if error.use_stderr() { 2 } else { 0 };
    let _ = error.print();
    std::process::ExitCode::from(status)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn local_context_keeps_readme_and_ignores_symlinks_and_hidden_files() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("README.md"), "# Tool").unwrap();
        fs::write(temp.path().join("main.rs"), "fn main() {}").unwrap();
        fs::write(temp.path().join(".hidden.py"), "pass").unwrap();
        symlink(temp.path().join("README.md"), temp.path().join("alias.py")).unwrap();
        let data = local_context(temp.path(), 600).unwrap();
        assert_eq!(data["readme"], "# Tool");
        assert_eq!(data["file_tree"], "README.md\nmain.rs");
        assert_eq!(data["languages"], "Rust");
    }
}

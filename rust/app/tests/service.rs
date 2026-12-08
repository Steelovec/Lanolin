use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::any,
};
use lanolin::{
    ai, db,
    gitea::Gitea,
    github_sync::GitHubSync,
    jobs::Kind,
    web,
    work::{Library, now},
};
use serde_json::{Value, json};
use settings_rs::port::{HostConfig, ProviderConfig};
use tower::ServiceExt;

const NEXT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

#[derive(Default)]
struct Fixture {
    completions: AtomicUsize,
    mirror: AtomicUsize,
    advance: AtomicUsize,
    embeddings: AtomicUsize,
    embed_inputs: AtomicUsize,
    github_imports: AtomicUsize,
    github_syncs: AtomicUsize,
    catalog: AtomicUsize,
}

async fn remote(State(state): State<Arc<Fixture>>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    if path.starts_with("/api/v1/") {
        assert_eq!(request.headers()["authorization"], "token fixture-token");
    } else {
        assert!(!request.headers().contains_key("authorization"));
    }
    if path.starts_with("/mirror/api/") {
        assert_eq!(request.headers()["x-api-key"], "fixture-mirror-key");
    }
    let repo = json!({
        "id": 42, "full_name":"me/project", "description":"<script>bad</script>",
        "private":false,"default_branch":"main","empty":false,
        "mirror":true,"mirror_updated":"2026-12-01T10:30:00Z",
    });
    let hosted = json!({
        "id": 43, "full_name":"me/hosted", "description":"",
        "private":false,"default_branch":"main","empty":true,"mirror":false,
    });
    let archived = json!({
        "id": 44, "full_name":"me/archived", "description":"",
        "private":false,"default_branch":"main","empty":true,"mirror":true,"archived":true,
    });
    let head = if state.advance.load(Ordering::SeqCst) == 0 {
        SHA
    } else {
        NEXT
    };
    let body = match path.as_str() {
        "/mirror/api/sync" => {
            assert_eq!(request.method(), "POST");
            state.github_imports.fetch_add(1, Ordering::SeqCst);
            json!({"success":true,"newRepositories":1,"failedSources":[]})
        }
        "/mirror/api/github/repositories" => {
            assert_eq!(request.method(), "GET");
            assert_eq!(state.github_imports.load(Ordering::SeqCst), 1);
            json!({"success":true,"repositories":[
                {"id":"github-mirror","sourceProvider":"github","status":"mirrored"},
                {"id":"needs-approval","sourceProvider":"github","status":"pending-approval"},
                {"id":"new-github","sourceProvider":"github","status":"imported"},
                {"id":"gitlab-mirror","sourceProvider":"gitlab","status":"synced"}
            ]})
        }
        "/mirror/api/job/sync-repo" => {
            assert_eq!(request.method(), "POST");
            let body = to_bytes(request.into_body(), 4096).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body, json!({"repositoryIds":["github-mirror"]}));
            state.github_syncs.fetch_add(1, Ordering::SeqCst);
            json!({"success":true})
        }
        "/api/v1/user/repos" if state.catalog.load(Ordering::SeqCst) == 1 => json!([]),
        "/api/v1/user/repos" if state.catalog.load(Ordering::SeqCst) == 2 => {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        "/api/v1/user/repos"
            if request
                .uri()
                .query()
                .unwrap_or_default()
                .starts_with("page=1&") =>
        {
            json!([repo, hosted, archived])
        }
        "/api/v1/user/repos" => json!([]),
        "/api/v1/repos/me/project" => repo,
        "/api/v1/repos/me/hosted" => hosted,
        "/api/v1/repos/me/archived" => archived,
        "/api/v1/repos/me/project/commits" => json!([{"sha":head}]),
        path if path.ends_with(SHA) || path.ends_with(NEXT) => {
            let first = path.ends_with(SHA);
            let mut tree = vec![
                json!({"path":"README.md","type":"blob","mode":"100644","sha":"same-readme"}),
                json!({"path":"src/main.rs","type":"blob","mode":"100644","sha": if first {"source-a"} else {"source-b"}}),
                json!({"path":"src/space & café.config","type":"blob","mode":"100644","sha":"config"}),
                json!({"path":"latest","type":"blob","mode":"120000","sha":"link"}),
                json!({"path":"Cargo.lock","type":"blob","mode":"100644","sha":"lock"}),
                json!({"path":"vendor/package.js","type":"blob","mode":"100644","sha":"vendored"}),
                json!({"path":"huge.txt","type":"blob","mode":"100644","size":999999,"sha":"large"}),
                json!({"path":"generated.rs","type":"blob","mode":"100644","sha":"generated"}),
                json!({"path":"binary.txt","type":"blob","mode":"100644","sha":"binary"}),
            ];
            if first {
                tree.push(json!({"path":"old.rs","type":"blob","mode":"100644","sha":"deleted"}));
            }
            json!({"tree":tree,"truncated":false})
        }
        "/api/v1/repos/me/project/raw/README.md" => {
            assert!(request.uri().query().is_some_and(
                |query| query == format!("ref={SHA}") || query == format!("ref={NEXT}")
            ));
            return "Uses SQLite.\nRun the planner to index files.".into_response();
        }
        "/api/v1/repos/me/project/raw/src/main.rs" => {
            let text = if request.uri().query() == Some(&format!("ref={SHA}")) {
                "fn original() {}\n"
            } else {
                "fn changed() {}\n"
            };
            return text.repeat(300).into_response();
        }
        "/api/v1/repos/me/project/raw/old.rs" => return "fn old() {}".into_response(),
        "/api/v1/repos/me/project/raw/generated.rs" => {
            return "// @generated\nfn ignore_me() {}".into_response();
        }
        "/api/v1/repos/me/project/raw/binary.txt" => return vec![0_u8, 159, 146].into_response(),
        "/api/v1/repos/me/project/raw/src/space%20&%20caf%C3%A9.config" => {
            return "<script>fixture-token</script>".into_response();
        }
        "/api/v1/repos/me/project/mirror-sync" => {
            assert_eq!(request.method(), "POST");
            state.mirror.fetch_add(1, Ordering::SeqCst);
            return StatusCode::ACCEPTED.into_response();
        }
        "/v1/embeddings" => {
            state.embeddings.fetch_add(1, Ordering::SeqCst);
            let bytes = to_bytes(request.into_body(), 100_000).await.unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            let count = request["input"].as_array().map_or(1, Vec::len);
            state.embed_inputs.fetch_add(count, Ordering::SeqCst);
            let data: Vec<_> = (0..count)
                .rev()
                .map(|index| {
                    let code = request["input"]
                        .as_array()
                        .and_then(|texts| texts[index].as_str())
                        .is_some_and(|text| text.starts_with("fn"));
                    json!({"index":index,"embedding": if code {[0.2,0.8]} else {[0.8,0.2]}})
                })
                .collect();
            json!({"data":data})
        }
        "/v1/chat/completions" => {
            let bytes = to_bytes(request.into_body(), 100_000).await.unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            if request["stream"] == true {
                assert!(
                    request["messages"][1]["content"]
                        .as_str()
                        .unwrap()
                        .contains("README.md")
                );
                return (
                    [("content-type", "text/event-stream")],
                    concat!(
                        "data: {\"choices\":[{\"delta\":{\"content\":\"Uses SQLite [README.md:1].\"}}]}\n\n",
                        "data: {\"choices\":[{\"delta\":{\"content\":\"fixture-\"}}]}\n\n",
                        "data: {\"choices\":[{\"delta\":{\"content\":\"token\"}}]}\n\n",
                        "data: [DONE]\n\n"
                    ),
                ).into_response();
            }
            assert_eq!(request["reasoning_effort"], "none");
            let attempt = state.completions.fetch_add(1, Ordering::SeqCst);
            if attempt == 0 {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            let content = if attempt == 1 {
                "not JSON"
            } else {
                r#"{"description":"Repository planner","tags":["rust","tools","sqlite"]}"#
            };
            json!({"choices":[{"message":{"content":content}}]})
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    axum::Json(body).into_response()
}

async fn hit(app: &Router, method: &str, path: &str, body: &'static str) -> (StatusCode, String) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 512_000).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

async fn setup(
    fixture: &Arc<Fixture>,
    directory: &tempfile::TempDir,
    github: bool,
) -> (Arc<Library>, tokio::task::JoinHandle<()>) {
    let remote = Router::new()
        .fallback(any(remote))
        .with_state(fixture.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let process = tokio::spawn(async move {
        axum::serve(listener, remote).await.unwrap();
    });
    let settings = ProviderConfig::from_lookup(|key| match key {
        "LANOLIN_PROVIDER" => Some("ollama".into()),
        "LANOLIN_BASE_URL" => Some(format!("{url}/v1")),
        "LANOLIN_MODEL" => Some("fixture-model".into()),
        _ => None,
    })
    .unwrap();
    let library = Arc::new(Library {
        db: db::open(&directory.path().join("lanolin.db"))
            .await
            .unwrap(),
        git: Box::new(
            Gitea::new(HostConfig {
                url: url.clone(),
                token: "fixture-token".into(),
            })
            .unwrap(),
        ),
        github_sync: github
            .then(|| GitHubSync::new(&format!("{url}/mirror/"), "fixture-mirror-key").unwrap()),
        ai: ai::configured(settings, "fixture-embedding".into()).unwrap(),
        max_input_chars: 6000,
        stats: Default::default(),
        max_file_bytes: 128 * 1024,
        embedding_parallelism: 3,
        chat_chunks: 4,
        job_timeout: std::time::Duration::from_secs(720),
    });
    (library, process)
}

#[tokio::test]
async fn github_sync_is_visible_with_an_empty_or_unavailable_forgejo_catalog() {
    let fixture = Arc::new(Fixture::default());
    fixture.catalog.store(1, Ordering::SeqCst);
    let directory = tempfile::tempdir().unwrap();
    let (library, process) = setup(&fixture, &directory, true).await;
    let app = web::router(library);
    let (status, page) = hit(&app, "GET", "/", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("No repositories yet") && page.contains(">Sync GitHub</button>"));

    fixture.catalog.store(2, Ordering::SeqCst);
    let (status, page) = hit(&app, "GET", "/", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Repositories unavailable") && page.contains(">Sync GitHub</button>"));
    let (status, _) = hit(&app, "POST", "/sync/github", "").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(fixture.github_imports.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.github_syncs.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.mirror.load(Ordering::SeqCst), 0);
    process.abort();
}

#[tokio::test]
async fn repository_actions_cache_metadata_and_stream_commit_scoped_citations() {
    let fixture = Arc::new(Fixture::default());
    let directory = tempfile::tempdir().unwrap();
    let (library, process) = setup(&fixture, &directory, false).await;
    let app = web::router(library.clone());

    let (status, list) = hit(&app, "GET", "/", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(list.contains("/repos/me/project") && !list.contains("<script>bad</script>"));
    assert!(
        list.contains("Last sync") && list.contains("Preparing 0%") && list.contains("Sync GitHub")
    );
    let (status, setup) = hit(&app, "POST", "/sync/github", "").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(setup.contains("GITEA_MIRROR_URL") && setup.contains("GITEA_MIRROR_API_KEY"));
    let (_, filtered) = hit(&app, "GET", "/?q=missing", "").await;
    assert!(filtered.contains("No repositories match"));
    let (status, page) = hit(&app, "GET", "/repos/me/project", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("Ask about this repo")
            && page.contains(">Code</a>")
            && page.contains("Sync now")
    );
    let (status, files) = hit(&app, "GET", "/repos/me/project/files", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(files.contains("README.md") && files.contains("Uses SQLite"));
    assert!(!files.contains(">main.rs<") && files.contains("Symbolic link"));
    let folder_url = format!("/repos/me/project/files?at={SHA}&dir=src");
    let (status, folder) = hit(&app, "GET", &folder_url, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(folder.contains("main.rs") && !folder.contains("README.md"));
    assert!(folder.contains("space%20&#38;%20caf%C3%A9.config"));
    let (status, file) = hit(
        &app,
        "GET",
        &format!("/repos/me/project/file/{SHA}/README.md"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        file.contains("id=\"L1\"") && file.contains("href=\"#L1\"") && file.contains("Uses SQLite")
    );
    let (status, config) = hit(
        &app,
        "GET",
        &format!("/repos/me/project/file/{SHA}/src/space%20%26%20caf%C3%A9.config"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(config.contains("&#60;script&#62;[redacted]&#60;/script&#62;"));
    let (_, binary) = hit(
        &app,
        "GET",
        &format!("/repos/me/project/file/{SHA}/binary.txt"),
        "",
    )
    .await;
    assert!(binary.contains("Preview is available for text files"));
    assert!(page.contains("<progress") && page.contains("disabled"));
    let (status, error) = hit(&app, "POST", "/repos/me/project/chat", "question=").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error.contains("Details") && error.contains("2,000 characters"));
    let (status, notice) = hit(&app, "POST", "/repos/me/project/chat", "question=How").await;
    assert_eq!(status, StatusCode::OK);
    assert!(notice.contains("Preparing this repo"));
    library.discover().await.unwrap();
    assert_eq!(
        hit(&app, "POST", "/sync", "").await.0,
        StatusCode::SEE_OTHER
    );
    assert_eq!(
        hit(&app, "POST", "/repos/me/project/sync", "").await.0,
        StatusCode::SEE_OTHER
    );
    for repo in ["hosted", "archived"] {
        assert_eq!(
            hit(&app, "POST", &format!("/repos/me/{repo}/sync"), "")
                .await
                .0,
            StatusCode::CONFLICT
        );
    }
    assert_eq!(
        hit(&app, "POST", "/repos/me/project/refresh", "").await.0,
        StatusCode::SEE_OTHER
    );
    assert!(library.process_one(Kind::Metadata, now()).await.unwrap());
    assert!(
        library
            .metadata("me/project", SHA, 42)
            .await
            .unwrap()
            .is_none()
    );
    let retry: i64 = sqlx::query_scalar("SELECT available_at FROM jobs WHERE kind='metadata'")
        .fetch_one(&library.db)
        .await
        .unwrap();
    assert!(library.process_one(Kind::Metadata, retry).await.unwrap());
    assert_eq!(
        library
            .metadata("me/project", SHA, 42)
            .await
            .unwrap()
            .unwrap()
            .description,
        "Repository planner"
    );
    assert_eq!(fixture.completions.load(Ordering::SeqCst), 3);
    assert_eq!(
        hit(&app, "POST", "/repos/me/project/metadata", "").await.0,
        StatusCode::ACCEPTED
    );
    assert!(!library.process_one(Kind::Metadata, now()).await.unwrap());

    assert!(library.process_one(Kind::Index, now()).await.unwrap());
    assert_eq!(fixture.embeddings.load(Ordering::SeqCst), 2);
    assert_eq!(fixture.embed_inputs.load(Ordering::SeqCst), 12);
    assert!(library.process_one(Kind::Mirror, now()).await.unwrap());
    assert_eq!(fixture.mirror.load(Ordering::SeqCst), 1);
    assert!(!library.process_one(Kind::Mirror, now()).await.unwrap());
    let (status, page) = hit(&app, "GET", "/status", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Average time per file"));
    let (status, answer) = hit(
        &app,
        "POST",
        "/repos/me/project/chat",
        "question=What+database",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(answer.contains("event: sources") && answer.contains("README.md#L1"));
    assert!(answer.contains("event: text") && answer.contains("Uses SQLite"));
    assert!(answer.contains("event: done"));
    assert!(answer.contains("[redacted]") && !answer.contains("fixture-"));
    let inputs = fixture.embed_inputs.load(Ordering::SeqCst);
    fixture.advance.store(1, Ordering::SeqCst);
    let (_, pinned) = hit(
        &app,
        "GET",
        &format!("/repos/me/project/files?at={SHA}"),
        "",
    )
    .await;
    let (_, current) = hit(&app, "GET", "/repos/me/project/files", "").await;
    assert!(pinned.contains(">old.rs<") && !current.contains(">old.rs<"));
    library.discover().await.unwrap();
    assert!(library.process_one(Kind::Index, now()).await.unwrap());
    assert_eq!(fixture.embed_inputs.load(Ordering::SeqCst), inputs + 10);
    let paths = sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT path FROM chunks WHERE commit_sha = ? ORDER BY path",
    )
    .bind(NEXT)
    .fetch_all(&library.db)
    .await
    .unwrap();
    assert_eq!(paths, ["README.md", "src/main.rs"]);
    assert_eq!(
        hit(&app, "POST", "/repos/me/project/refresh", "").await.0,
        StatusCode::SEE_OTHER
    );
    assert!(library.process_one(Kind::Index, now()).await.unwrap());
    assert_eq!(fixture.embed_inputs.load(Ordering::SeqCst), inputs + 10);
    process.abort();
}

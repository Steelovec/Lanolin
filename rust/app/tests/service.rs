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
}

async fn remote(State(state): State<Arc<Fixture>>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    if path.starts_with("/api/v1/") {
        assert_eq!(request.headers()["authorization"], "token fixture-token");
    } else {
        assert!(!request.headers().contains_key("authorization"));
    }
    let repo = json!({
        "id": 42, "full_name":"me/project", "description":"<script>bad</script>",
        "private":false,"default_branch":"main","empty":false,
        "mirror":true,"mirror_updated":"2026-12-01T10:30:00Z",
    });
    let head = if state.advance.load(Ordering::SeqCst) == 0 {
        SHA
    } else {
        NEXT
    };
    let body = match path.as_str() {
        "/api/v1/user/repos"
            if request
                .uri()
                .query()
                .unwrap_or_default()
                .starts_with("page=1&") =>
        {
            json!([repo])
        }
        "/api/v1/user/repos" => json!([]),
        "/api/v1/repos/me/project" => repo,
        "/api/v1/repos/me/project/commits" => json!([{"sha":head}]),
        path if path.ends_with(SHA) || path.ends_with(NEXT) => {
            json!({"tree":[{"path":"README.md","type":"blob","mode":"100644","sha":"same-readme"}],"truncated":false})
        }
        "/api/v1/repos/me/project/raw/README.md" => {
            assert_eq!(
                request.uri().query().unwrap_or_default(),
                format!("ref={SHA}")
            );
            return "Uses SQLite.\nRun the planner to index files.".into_response();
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
            let data: Vec<_> = (0..count)
                .rev()
                .map(|index| json!({"index":index,"embedding":[0.8,0.2]}))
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

#[tokio::test]
async fn repository_actions_cache_metadata_and_stream_commit_scoped_citations() {
    let fixture = Arc::new(Fixture::default());
    let remote = Router::new()
        .fallback(any(remote))
        .with_state(fixture.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let process = tokio::spawn(async move {
        axum::serve(listener, remote).await.unwrap();
    });
    let directory = tempfile::tempdir().unwrap();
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
                url,
                token: "fixture-token".into(),
            })
            .unwrap(),
        ),
        ai: ai::configured(settings, "fixture-embedding".into()).unwrap(),
        max_input_chars: 6000,
        stats: Default::default(),
        max_file_bytes: 128 * 1024,
        embedding_parallelism: 3,
        chat_chunks: 4,
        job_timeout: std::time::Duration::from_secs(720),
    });
    let app = web::router(library.clone());

    let (status, list) = hit(&app, "GET", "/", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(list.contains("/repos/me/project") && !list.contains("<script>bad</script>"));
    assert!(list.contains("Last sync") && list.contains("Preparing 0%"));
    let (_, filtered) = hit(&app, "GET", "/?q=missing", "").await;
    assert!(filtered.contains("No repositories match"));
    let (status, page) = hit(&app, "GET", "/repos/me/project", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Ask about this repo"));
    let (status, files) = hit(&app, "GET", "/repos/me/project/files", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(files.contains("README.md") && files.contains("Uses SQLite"));
    let (status, file) = hit(
        &app,
        "GET",
        &format!("/repos/me/project/file/{SHA}/README.md"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(file.contains("id=\"L1\"") && file.contains("Uses SQLite"));
    assert!(page.contains("<progress") && page.contains("disabled"));
    let (status, error) = hit(&app, "POST", "/repos/me/project/chat", "question=").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error.contains("Details") && error.contains("2,000 characters"));
    let (status, notice) = hit(&app, "POST", "/repos/me/project/chat", "question=How").await;
    assert_eq!(status, StatusCode::OK);
    assert!(notice.contains("Preparing this repo"));
    library.discover().await.unwrap();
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
    assert!(library.process_one(Kind::Mirror, now()).await.unwrap());
    assert_eq!(fixture.mirror.load(Ordering::SeqCst), 1);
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
    let calls = fixture.embeddings.load(Ordering::SeqCst);
    fixture.advance.store(1, Ordering::SeqCst);
    library.discover().await.unwrap();
    assert!(library.process_one(Kind::Index, now()).await.unwrap());
    assert_eq!(fixture.embeddings.load(Ordering::SeqCst), calls);
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT path FROM chunks WHERE commit_sha = ?")
            .bind(NEXT)
            .fetch_one(&library.db)
            .await
            .unwrap(),
        "README.md"
    );
    process.abort();
}

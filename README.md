# Lanolin

Lanolin browses Git repositories on Forgejo or Gitea, generates descriptions and tags, and answers questions with file and line citations. It stores generated metadata, jobs, and the search index in its own SQLite database. Existing Forgejo and Gitea Mirror services continue to host and back up the repositories.

## Configure

Install a Rust toolchain with Cargo, rustfmt, and Clippy. The bundled SQLite and sqlite-vec extensions also require a C compiler and linker. Copy `.env.example` to an ignored `.env` and fill in the values below. The server reads its process environment. The example is shell-compatible.

| Variable | Value |
| --- | --- |
| `FORGEJO_URL` | Forgejo or Gitea site URL, including any deployment path, without `/api/v1`. |
| `FORGEJO_TOKEN` | Access token from your Git host. Use permissions to list and read the intended repositories. Explicit mirror sync requires repository write permission. |
| `GITEA_MIRROR_URL` | Optional Gitea Mirror URL reachable from Lanolin, without `/api`. |
| `GITEA_MIRROR_API_KEY` | Write-enabled key from the Gitea Mirror account connected to GitHub. Required for **Sync GitHub**. |
| `LANOLIN_PROVIDER` | `ollama` (default) or `api` for a hosted OpenAI-compatible provider. |
| `LANOLIN_BASE_URL` | OpenAI-compatible URL, for example `http://127.0.0.1:11434/v1` for local Ollama. Use an HTTPS URL for the hosted provider. |
| `LANOLIN_MODEL` | Installed chat model for Ollama or model identifier for the hosted provider. |
| `LANOLIN_EMBEDDING_MODEL` | Installed embedding model. Defaults to `nomic-embed-text` for Ollama and `text-embedding-3-small` for hosted API mode. |
| `LANOLIN_API_KEY` | Hosted API key. Leave blank for Ollama. |
| `LANOLIN_ALLOW_PRIVATE_TO_REMOTE` | Defaults to `false`. Set `true` only if you intend to send private repository content to the hosted provider. |
| `LANOLIN_LISTEN_ADDR` | Defaults to `127.0.0.1:7080`. |
| `LANOLIN_DB_PATH` | Defaults to `data/lanolin/lanolin.db`. Put this in a private, persistent directory. |
| `LANOLIN_TIMEOUT_SECONDS` | Defaults to 30. |
| `LANOLIN_MAX_FILE_BYTES` | Maximum file size for preparation. Defaults to 131072 bytes (128 KiB). |
| `LANOLIN_EMBEDDING_PARALLELISM` | Concurrent embedding requests during indexing. Defaults to 3. |
| `LANOLIN_JOB_TIMEOUT_SECONDS` | Maximum time per background job attempt. Defaults to 720. |
| `LANOLIN_CHAT_CHUNKS` | Maximum number of excerpts per question. Defaults to 4. |
| `LANOLIN_MAX_INPUT_CHARS` | Description prompt character budget. Defaults to 6000. |

Keep credentials in the process environment or private `.env`. Use the default loopback listener or expose it through a private, access-controlled proxy. Any user who can reach the UI can browse repositories accessible to the configured token.

Stop Lanolin before copying its SQLite database as a file, or use an SQLite-aware backup. The Compose backup script only stops Forgejo and Gitea Mirror.

## Run

From the repository root:

```sh
set -a
. ./.env
set +a
cargo run --manifest-path rust/app/Cargo.toml -- serve
```

Open [the local UI](http://127.0.0.1:7080). Use **Sync GitHub** on the repository list to discover repositories and request a sync for existing GitHub mirrors through Gitea Mirror. Its Auto-mirror setting controls provisioning of newly discovered repositories. Open a pull mirror and use **Sync now** to request a Git pull for that repository. In each repository, **Code** opens the file browser and **Ask** opens chat. Lanolin prepares accessible repositories after default-branch changes. Use **Work queue** to see Lanolin’s background jobs. [Set up Sync GitHub](docs/SETUP.md#lanolin-repository-service)

`check-provider` and `describe PATH [--private]` also run as standalone commands. `propose` queues local metadata work for a running server to process. The former `apply` workflow that wrote descriptions and topics to Forgejo has been retired.

## Test

```sh
cd rust/app
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Tests use temporary databases and mocked Git host and AI endpoints. See the [port plan and verification history](docs/PLAN.md) and [Forgejo and Gitea Mirror setup](docs/SETUP.md).

# Lanolin plan

- Done — Setup, inventory, both deterministic gates, SQLite and mirror tests, the web service, CLI cutover, and Python removal. The lifted app passed all 15 CLI cases with Python hidden. Playwright verified indexing and chat with file citations on a mocked repository.
- In progress — None.
- Next — Configure the deployed Git host and AI endpoints for live use.
- Use `( )` for open steps and `(x)` for completed steps.

## Speed and repository UI

- (x) Automatically prepare repositories and filter index inputs.
- (x) Reuse embeddings for unchanged files.
- (x) Batch and parallelize embeddings with bounded retries.
- (x) Generate metadata with a short, no-thinking prompt.
- (x) Bound chat context and stream answers.
- (x) Report job timings and queue status.
- (x) Show searchable repository cards.
- (x) Put chat first on the repository page.
- (x) Offer one manual refresh action.
- (x) Show chat progress, controls, and linked citations.
- (x) Explain errors and recovery steps.
- (x) Polish the responsive UI and update the runbook.
- (x) Add one-click sync for connected pull mirrors and a commit-pinned code browser.
- (x) Expose GitHub account sync through Gitea Mirror even when Forgejo lists no mirrors.

## Rust port

- (x) Part 0 — Verify the toolchain, register Rust Anything with Codex, install the Rust skills, and document the conventions.
- (x) Part 1 — Inventory the Python app and plan the port without changing the app. This section is the port plan.
- (x) Part 2 — Gate configuration and the Git host's deterministic protocol helpers. Test the new SQLite and mirror units against their specifications. Verify the HTTP client on a mocked server.
- (x) Part 3 — Build the Git host interface, web UI, and AI features with tests.
- (x) Finish — Lift into a standalone Rust app, verify the recorded cases and Rust tests, and retire the original Python CLI in a separate commit.

### Python baseline

The original Lanolin app was a Python 3.12 CLI. The web UIs in Compose belonged to Forgejo and Gitea Mirror. Its commands were `describe PATH [--private]`, `check-provider`, `propose`, and `apply`.

`rust-anything analyze . --lang python` found one Python package and one caution-rated PyO3 unit, `app/lanolin/`, spanning nine modules and four test files. The analyzer linked zero tests to the unit. The actual suite collected and passed 41.

| Module | Responsibility |
| --- | --- |
| `__init__`, `__main__` | Package marker and module entry point. |
| `cli` | Argument parsing, command dispatch, JSON stdout, safe stderr, timing. |
| `settings` | Provider, URL, printable model and key, numeric limits, privacy opt-in, redaction. |
| `project` | Walk local files, skip noise and symlinks, read the root README, prioritize manifests, summarize languages. |
| `providers` | Provider protocol and OpenAI-compatible client, transport retry and sanitized errors. |
| `describe` | Budget and delimit untrusted context, validate generated metadata, retry invalid JSON once, infer confidence. |
| `forgejo` | Host settings, owner/name encoding, authenticated reads, paginated lists and trees, commit-pinned README, metadata writes. |
| `review` | Atomic proposal files, dry run and review, identity and stale-data checks, resumable description/topic updates. |

### Storage

Python stores proposals in `proposals.json`. Its root has `forgejo_url` and `proposals[]`. Each proposal has `repo`, `repo_id`, `old_description`, `old_topics[]`, and `new` with `description`, `tags[]`, and `confidence`. The default path is relative to the CLI working directory. Python creates the file with mode 0600 and atomically swaps it into place.

Python has no SQLite schema or migrations. Forgejo and Gitea Mirror own their separate SQLite stores under `data/`. Lanolin's SQLx migrations create `repositories(full_name PK, host_id, head_sha)`, `metadata(full_name FK, commit_sha, description, tags_json, PRIMARY KEY(full_name, commit_sha))`, and `jobs(id PK, full_name FK, commit_sha, kind, attempts, available_at, lease_until, state)` with a unique job identity on `(full_name, commit_sha, kind)`. Retrieval stores file and line sections and embedding BLOBs in `chunks`. `indexed_commits` tracks completed indexes. Both use repository name, commit, and model, and sqlite-vec ranks results with cosine distance. The migration test opens a fresh database and reopens it.

### External calls and configuration

- Python sends `POST {LANOLIN_BASE_URL}/chat/completions` to Ollama or the hosted provider. Only the hosted provider uses the bearer API key. Model output, timing, and network outcomes vary.
- Python sends `GET` requests under Forgejo `/api/v1` for `/user/repos`, repo details and topics, default branch commit, recursive tree pages, raw README at that commit, and languages. Its legacy apply flow sends `PATCH` for description and `PUT` for topics. The requested Rust service stores AI metadata locally and uses a separate explicit mirror-sync operation.
- The Python app makes no direct GitHub API calls, runs no git subprocesses, and has no Lanolin mirror job. The separate Gitea Mirror service discovers repositories via GitHub and provisions pull mirrors on Forgejo. Forgejo fetches Git data. Compose health and backup scripts call Docker, curl, or Bun outside the app.
- Provider env variables are `LANOLIN_PROVIDER` (defaults to `ollama`, also accepts `api`), `LANOLIN_BASE_URL` (required, HTTPS for hosted), `LANOLIN_MODEL` (required), `LANOLIN_API_KEY` (required for hosted and empty for Ollama), `LANOLIN_TIMEOUT_SECONDS` (30), `LANOLIN_MAX_INPUT_CHARS` (6000), and `LANOLIN_ALLOW_PRIVATE_TO_REMOTE` (false).
- Host env variables are `FORGEJO_URL` (site URL before `/api/v1`) and `FORGEJO_TOKEN` (required). Proposed Rust service settings add `LANOLIN_LISTEN_ADDR`, `LANOLIN_DB_PATH`, and `LANOLIN_EMBEDDING_MODEL`.
- Compose and backup separately read `ROOT_URL`, `FORGEJO_WEB_PORT`, `PUID`, `PGID`, `BETTER_AUTH_URL`, `BETTER_AUTH_TRUSTED_ORIGINS`, `BETTER_AUTH_SECRET`, `ENCRYPTION_SECRET`, and `BACKUP_DIR`. The GitHub token is configured in the Mirror UI. Use fixture credentials for recordings.

### Order and verification

| Order | Unit | Determinism and coverage |
| --- | --- | --- |
| 1 | Config | Deterministic with an explicit env map. `test_provider.py` covers invalid input and request defaults. `test_cli.py` and `test_forgejo_review.py` exercise env dispatch. Bridge and record argument-driven validation. |
| 2 | SQLite schema and migrations | Deterministic on fresh and seeded databases. Requires new SQLx migration tests. There is no Python DB behavior to record. |
| 3 | Mirror job | Scheduling and state transitions can be tested with a fixed clock and mocked Git host. The remote sync is time- and network-dependent. There is no existing Lanolin job or Python test to record. |
| 4 | Gitea-compatible client | URL construction and decoding are deterministic. Python host mock cases cover auth, pagination, commit-pinned reads, and HTTP errors. Live network and new commits/sync operations need mocked HTTP coverage. |
| 5 | Git host trait and web UI | New service. Mock-server and router tests cover repository listing, file access, commits, sync, rendering, and repository-scoped SSE. |
| 6 | AI, queue, and retrieval | Model answers and live network are nondeterministic. Test validation, retry, cache isolation, job retries, vector lookup, and citations with fixtures and fake providers. Existing `test_describe.py`, `test_provider.py`, and `test_cli.py` cover the original provider and metadata behavior. |

Gate risks include Python Unicode and URL normalization, exception identity, map ordering, unbounded Python integers, and timing. The port retired the original `apply` write workflow and kept its source in Git history. Replays use fixed inputs, temporary state, and fixture service settings.

The original source and PyO3 bridges are available in pre-lift commit `66e03af`. Both deterministic gates passed again against an archive of that commit, with the archived `app/` on `PYTHONPATH`. The lifted app runs the CLI recordings from `rust/app-cases/` in `cargo test`. Its standard test and lint commands are in the [README](../README.md#test).

## Phase 1 — Infrastructure

- (x) Add the Forgejo Compose configuration, environment example, Git ignore rules, and [manual setup guide](SETUP.md).
- ( ) Set up a dedicated Proxmox VM with Ubuntu Server, separate from Sheardle.
- ( ) Install Docker and Tailscale inside the VM.
- ( ) Set up Forgejo with `ROOT_URL` set to its Tailscale name.
- ( ) Disable Forgejo registration.

## Phase 2 — Mirror mode

- (x) Add Gitea Mirror to Compose and document manual setup.
- (x) Add backup and health checks, troubleshooting, and a restore checklist.
- ( ) Start the services on the VM and create the first Gitea Mirror account.
- ( ) Create and connect a read-only GitHub token and a scoped Forgejo token in the Mirror UI.
- ( ) Test read-only mirrors with 2–3 repositories, then mirror all repositories.
- ( ) Set the 8-hour schedule, enable new-repo discovery, and confirm the protection and cleanup settings.
- ( ) Configure Tailscale Serve for both UIs.
- ( ) Back up data to a second disk or offsite and test a restore.

## Phase 3 — AI core

- (x) Implement and test a shared OpenAI-compatible provider for Ollama and hosted APIs.
- (x) Validate provider configuration from the environment and document it in `.env.example`.
- (x) Add the folder description and provider-check commands. Test both offline with sample projects and an in-memory HTTP transport.
- ( ) Set up Ollama with a small 3–4B model on the PC and verify it over Tailscale.
- ( ) Verify the hosted provider with an API key.
- ( ) Run the AI app on a real repository using the chosen provider.

## Phase 4 — Descriptions and tags

- (x) Implement Forgejo README, file tree, language, and metadata reads.
- (x) Generate descriptions and topics in a local proposal file and test the read-only workflow.
- (x) Implement and test preview, confirmation, and description/topic writes with an in-memory Forgejo transport.
- ( ) Set up the token, review a real proposal, and verify an approved update on the live Forgejo instance.

## Phase 5 — Sorting and Q&A over repos

- ( ) Group repositories and find duplicates, abandoned repositories, and repositories without a README.
- ( ) Start with simple repository Q&A, such as finding repositories that use PostgreSQL.
- ( ) Add a search index later.

## Phase 6 — Hosting-mode AI features

- ( ) Suggest commit messages.
- ( ) Write release notes.
- ( ) Summarize diffs.

## Phase 7 — Security pass and polish

- ( ) Review the [security checklist](SECURITY.md).
- ( ) Write the install guide.
- ( ) Decide on a project license. License is TBD.

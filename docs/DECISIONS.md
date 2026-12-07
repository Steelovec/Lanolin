# Decisions

## Rust port

- Use `docs/PLAN.md` for the inventory and progress log as requested in the latest migration instructions. Work and commit on `rust-port`.
- Treat SQLite, job scheduling, and the web UI as new Lanolin behavior. The SQLite stores owned by Forgejo and Gitea Mirror are outside the migration.
- Use specification-based Rust tests for SQLite migrations and the new mirror job, as confirmed during the port. The other existing deterministic behavior keeps its Rust Anything comparison.
- Run the configuration gate through a small adapter around the existing validators. The bridge cannot translate the settings classes directly. Pass fixture maps explicitly and keep keys and tokens out of successful output. The intermediate CLI checks argument-free command configuration in Rust and retains Python fallback for subsequent command work.
- Keep `FORGEJO_URL`, `FORGEJO_TOKEN`, and the existing AI env names as the starting configuration contract. Default the web listener to loopback and use a separate Lanolin SQLite file.
- Key metadata and retrieval by repository full name and commit. Use fixture credentials and mock services to characterize the original behavior.
- The Rust service will keep AI metadata local. An explicit pull mirror sync requests a refresh from the Git host. Legacy `apply` tests that expect description/topic mutations describe a different contract and cannot prove that the local-only Rust behavior is equivalent.
- Persist mirror requests as coalescing jobs with atomic claims, expiring leases, fenced completion, and bounded retry delay. A request may be delivered again after a crash. Running the Forgejo refresh twice is acceptable and no metadata is written to Forgejo.
- Gate repository path construction and strict list-response decoding with Python fixture cases. Use a mocked HTTP server to verify authentication, pagination, commit-pinned file reads, and the explicit mirror sync endpoint.
- Use axum 0.8, Askama, and a locally served htmx 2.0.11 asset. Use POST for questions to keep them out of URLs and send answers and file/line citations as SSE events. Default to single-user loopback access through the existing private deployment model.
- Use separate Ollama and hosted implementations over their common OpenAI-compatible API. Preserve the private-content opt-in for hosted AI and recheck repository identity and privacy before egress. Retry temporary provider failures using the persistent job queue.
- Store embeddings in the Lanolin database and use sqlite-vec cosine scoring after filtering by repository identity, commit, and model. This allows different embedding dimensions across models. Index supported text files up to the configured per-file byte limit, with paths and line ranges for citations. Reuse unchanged Git blobs across commits with the same model.
- Create new database files with mode 0600 on Unix because the index can include private repository excerpts. Use SQLite's extension registration ABI for the bundled sqlite-vec code. Verification used single-core Cargo builds after intermittent compiler crashes on this machine.
- Keep `describe` and `check-provider` as Rust CLI commands. Replace `propose` with local job submission and retire Forgejo writes from `apply`. The 15 recorded CLI cases cover validation and a connection error. The [lift ledger](../rust/DECISIONS.md) documents the Python API, CLI family, and error obligations outside that recording. The integration test covers the new successful web, Git host, and model flows.

## Existing deployment and Python implementation

- **Decision** — Use Forgejo as the Git server. **Reason** — It is lightweight, fits low-RAM hardware, and has a web GUI.
- **Decision** — Use Gitea Mirror for GitHub backups. **Reason** — It already provides scheduled mirroring. Gitea Mirror is AGPL-3.0. Lanolin uses it as a separate service through its REST API and never copies or modifies its code.
- **Decision** — Run Lanolin in a separate VM from Sheardle. **Reason** — Isolate repositories from a compromise of the public app.
- **Decision** — Use Tailscale as the sole access path. **Reason** — Keep Lanolin private, with no public access or Funnel.
- **Decision** — Use one OpenAI-compatible interface for both AI providers. **Reason** — Switching providers takes a config change.
- **Decision** — Start with a local 3–4B Ollama model and offer an API-key provider. **Reason** — Ollama keeps private repository content local. The API-key provider is the recommended default on weak servers.
- **Decision** — Limit AI writes to descriptions and topics, with human review. The AI never edits mirrored code. **Reason** — Preserve mirror contents and keep a human in control of metadata.
- **Decision** — Use Python for the AI app. **Reason** — TBD.
- **Decision** — Lanolin license is TBD. **Reason** — TBD.
- **Decision** — Pin Forgejo and Gitea Mirror to exact image versions. **Reason** — Make upgrades deliberate and repeatable.
- **Decision** — Recommend Smart force-push protection. **Reason** — Preserve pre-rewrite history when Gitea Mirror detects it. Forgejo can still pull independently, so keep separate backups. [Force-push protection](https://gitea-mirror.raylabs.io/docs/force-push-protection/)
- **Decision** — Archive missing-source mirrors on Forgejo. **Reason** — Retain cloneable history after a source disappears. [Cleanup](https://gitea-mirror.raylabs.io/docs/cleanup-and-reconcile/)
- **Decision** — Cap Forgejo at 768 MiB and Gitea Mirror at 512 MiB. **Reason** — Leave about 768 MiB for Ubuntu, Docker, and Tailscale on a 2 GiB VM.
- **Decision** — Implement one OpenAI-compatible chat API for Ollama and hosted providers. **Reason** — Both use the same request and response format, so configuration selects the provider. [Ollama compatibility](https://docs.ollama.com/api/openai-compatibility) · [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create)
- **Decision** — Use httpx for provider calls. **Reason** — The shared API needs only an HTTP client with timeouts and a test transport.
- **Decision** — Validate JSON with Pydantic and retry invalid metadata once. **Reason** — A small model can correct its first answer, while the CLI reports a failure if validation still fails.
- **Decision** — Block hosted requests for private projects by default. **Reason** — Sending private context to a third party requires explicit opt-in.
- **Decision** — Treat Lanolin metadata on GitHub pull mirrors as temporary unless the source agrees. **Reason** — In the pinned Gitea Mirror v3.65.0, a Gitea Mirror–initiated sync reconciles the Forgejo description with GitHub, including clearing it if the upstream description is empty. It also replaces the topic list when topic copying is enabled and upstream topics are available. Turning off `GITEA_ADD_TOPICS` protects local topics from this reconciliation. The pinned release still syncs the description. Forgejo's independent Git pull is a separate operation. Use hosted Forgejo repositories for Lanolin-only metadata that must persist. [Mirror destination docs](https://gitea-mirror.raylabs.io/docs/destinations/) · [Topic setting](https://gitea-mirror.raylabs.io/docs/environment-variables/#gitea-destination) · [Pinned sync path](https://github.com/RayLabsHQ/gitea-mirror/blob/v3.65.0/src/lib/gitea-enhanced.ts#L1271-L1295) · [Pinned description and topic handling](https://github.com/RayLabsHQ/gitea-mirror/blob/v3.65.0/src/lib/gitea.ts#L800-L875)

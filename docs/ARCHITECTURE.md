# Architecture

## Components

- **Forgejo.** Git server and web GUI for read-only pull mirrors and hosted repositories. The AI app reads repositories and writes metadata through its API.
- **Gitea Mirror.** Separate Docker service that discovers GitHub repositories using a read-only token and creates Forgejo pull mirrors over the Compose network at `http://forgejo:3000`. It keeps its SQLite data in `./data/gitea-mirror`.
- **Lanolin AI app.** Phase 3 runs as a Python 3.12 CLI that describes local project folders. Forgejo integration, grouping, Q&A, and hosting features are planned.
- **AI providers.** One httpx client sends OpenAI-compatible chat completions to Ollama on the PC over Tailscale or to a hosted API over HTTPS. Environment variables choose the endpoint and model.
- **Tailscale.** Serve proxies Forgejo on HTTPS 443 to loopback port 3000 and Gitea Mirror on HTTPS 8443 to loopback port 4321. Forgejo’s `ROOT_URL` uses its Tailscale name.
- **Proxmox VM.** Dedicated Ubuntu Server VM running Docker, separate from Sheardle. The VM has about 2 GB RAM. Forgejo is capped at 768 MiB and Gitea Mirror at 512 MiB.

## Phase 3 description flow

1. The CLI reads README text, selects useful paths, and infers languages from file extensions.
2. The core blocks hosted requests for private projects by default, applies a character budget, and places the context in a delimited JSON data block.
3. The shared provider posts messages to `/chat/completions` with a timeout and retries a transport error once.
4. Pydantic checks the returned JSON against the description and tag constraints. On invalid output, the core asks once more with stricter instructions.
5. The CLI prints the validated text as JSON. Missing or empty README text lowers the confidence flag.

## Mirror and planned Forgejo metadata flow

1. Gitea Mirror discovers GitHub repositories and requests pull mirrors through the Forgejo API.
2. Forgejo fetches Git data from GitHub into read-only pull mirrors. Forgejo can refresh them on its own schedule.
3. In Phase 4, the AI app will read context through the Forgejo API and reuse the Phase 3 description flow.
4. A human will review the result before the app writes the description and topics through the API.

```text
GitHub <-- discovery -- Gitea Mirror -- API --> Forgejo
GitHub -- Git data ---------------------------> Forgejo
Local project --> Phase 3 CLI <--> AI provider
Phase 4 plan: Forgejo API <--> Lanolin AI app, with human review before writes
```

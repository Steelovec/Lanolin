# Architecture

## Components

- **Forgejo.** Git server and web GUI for read-only pull mirrors and hosted repositories. The AI app reads repositories and writes metadata through its API.
- **Gitea Mirror.** Separate Docker service that discovers GitHub repositories using a read-only token and creates Forgejo pull mirrors over the Compose network at `http://forgejo:3000`. It keeps its SQLite data in `./data/gitea-mirror`.
- **Lanolin AI app.** Python 3.12 CLI that describes local folders and proposes metadata for Forgejo repositories. Grouping, Q&A, and hosting features are planned.
- **AI providers.** One httpx client sends OpenAI-compatible chat completions to Ollama on the PC over Tailscale or to a hosted API over HTTPS. Environment variables choose the endpoint and model.
- **Tailscale.** Serve proxies Forgejo on HTTPS 443 to loopback port 3000 and Gitea Mirror on HTTPS 8443 to loopback port 4321. Forgejo’s `ROOT_URL` uses its Tailscale name.
- **Proxmox VM.** Dedicated Ubuntu Server VM running Docker, separate from Sheardle. The VM has about 2 GB RAM. Forgejo is capped at 768 MiB and Gitea Mirror at 512 MiB.

## Phase 3 description flow

1. The CLI reads README text, selects useful paths, and infers languages from file extensions.
2. The core blocks hosted requests for private projects by default, applies a character budget, and places the context in a delimited JSON data block.
3. The shared provider posts messages to `/chat/completions` with a timeout and retries a transport error once.
4. Pydantic checks the returned JSON against the description and tag constraints. On invalid output, the core asks once more with stricter instructions.
5. The CLI prints the validated text as JSON. Missing or empty README text lowers the confidence flag.

## Mirror and Forgejo metadata flow

1. Gitea Mirror discovers GitHub repositories and requests pull mirrors through the Forgejo API.
2. Forgejo fetches Git data from GitHub into read-only pull mirrors. Forgejo can refresh them on its own schedule.
3. `propose` reads repository metadata, the default-branch README and tree, and language stats over the Forgejo API. The Phase 3 flow validates proposed metadata and enforces the hosted-provider privacy rule.
4. `propose` saves old and proposed values locally. `apply` compares current metadata with the proposal and displays a diff. The approved writes can change only the description and topics.
5. Gitea Mirror may restore source metadata on its next sync. See the [decision log](DECISIONS.md).

```text
GitHub <-- discovery -- Gitea Mirror -- API --> Forgejo
GitHub -- Git data ---------------------------> Forgejo
Local project --> Phase 3 CLI <--> AI provider
Forgejo API -- reads --> propose --> proposals.json --> review and apply
Forgejo API <-- approved metadata writes ---------------------------+
```

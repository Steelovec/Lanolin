# Architecture

## Components

- **Forgejo.** Git server and web GUI for read-only pull mirrors and hosted repositories. The AI app reads repositories and writes metadata through its API.
- **Gitea Mirror.** Separate Docker service that discovers GitHub repositories using a read-only token and creates Forgejo pull mirrors over the Compose network at `http://forgejo:3000`. It keeps its SQLite data in `./data/gitea-mirror`.
- **Lanolin AI app.** Python Docker service for descriptions, topics, grouping, and Q&A. Hosting mode adds commit message suggestions, release notes, and diff summaries.
- **AI providers.** Local Ollama starts with a small 3–4B model. The API-key provider suits weak servers. One OpenAI-compatible interface lets configuration select either provider.
- **Tailscale.** Serve proxies Forgejo on HTTPS 443 to loopback port 3000 and Gitea Mirror on HTTPS 8443 to loopback port 4321. Forgejo’s `ROOT_URL` uses its Tailscale name.
- **Proxmox VM.** Dedicated Ubuntu Server VM running Docker, separate from Sheardle. The VM has about 2 GB RAM. Forgejo is capped at 768 MiB and Gitea Mirror at 512 MiB.

## Mirror and metadata flow

1. Gitea Mirror discovers GitHub repositories and requests pull mirrors through the Forgejo API.
2. Forgejo fetches Git data from GitHub into read-only pull mirrors. Forgejo can refresh them on its own schedule.
3. The Lanolin AI app reads the README, file tree, and languages through the Forgejo API.
4. The app sends repository context to the configured provider and receives a one-line description and 3–5 topics.
5. A human reviews the result. The app writes the reviewed description and topics through the Forgejo API.

```text
GitHub <-- discovery -- Gitea Mirror -- API --> Forgejo
GitHub -- Git data ---------------------------> Forgejo
Forgejo -- API read --> Lanolin AI app <--> AI provider
Lanolin AI app -- API write after human review --> Forgejo
```

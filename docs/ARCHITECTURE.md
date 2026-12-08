# Architecture

## Components

- **Forgejo or Gitea** hosts repositories and provides the Git API. Lanolin lists repositories, reads commits, trees and raw files, and can request an explicit pull-mirror refresh.
- **Gitea Mirror** discovers GitHub repositories with its own read-only token and provisions Forgejo pull mirrors. Forgejo fetches Git data. Both services keep their existing separate SQLite data.
- **Lanolin** is an axum web service with Askama templates and htmx. It keeps its SQLx-managed SQLite database under `data/lanolin/` by default. AI output and job state live in this database.
- **AI providers** are Ollama and a hosted OpenAI-compatible implementation. Both take their configuration from the process environment. Hosted use for private repositories requires explicit opt-in.
- **Tailscale** provides the private access path in the existing Proxmox deployment. Lanolin defaults to a loopback listener.

## Metadata and chat

1. Lanolin polls accessible repositories in the background and resolves their default branches to commits. Queue entries for metadata and indexing carry that commit, and local cache entries are scoped to repository identity and commit.
2. A worker claims a job in SQLite and reads repository content at the recorded commit. For metadata, it asks the AI provider for typed JSON and retries invalid output once. Temporary connection, rate-limit, and server failures return the job to the queue with backoff.
3. For indexing, the worker batches embeddings and copies cached chunks for unchanged Git blobs. It stores file paths and line ranges. The retrieval query filters by repository, commit, and embedding model, then scores the remaining chunks with sqlite-vec cosine distance.
4. The chat endpoint verifies repository access and privacy, retrieves excerpts, and streams citations and answer text over server-sent events.
5. **Sync GitHub** requests account discovery and updates for existing GitHub mirrors through Gitea Mirror. Gitea Mirror owns provisioning and force-push protection. **Sync now** on a pull mirror queues a direct fetch request to the Git host. Lanolin observes changed default-branch commits on later checks. AI descriptions and tags are stored locally.

The **Code** view starts at the latest default-branch commit. Folder and file links carry the same commit, so a sync can update the repository without changing the files in an open browsing session.

The [setup guide](SETUP.md) covers the Git services. The [README](../README.md) covers Lanolin configuration and operation.

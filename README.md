# Lanolin

Lanolin is a self-hosted Git home that backs up GitHub repositories and uses AI to describe, tag, and explain projects.

- The name comes from lanolin, the natural oil that protects wool.
- **Status** — Early planning, nothing built yet
- [Project plan](docs/PLAN.md)
- **License** — TBD

## Modes

- **Mirror mode.** Gitea Mirror pulls GitHub repositories into Forgejo on a schedule as read-only backup copies.
- **Hosting mode.** Create repositories, push and pull, work with branches, and open pull requests in your own Forgejo instance. Forgejo provides a web GUI.

## AI features

- Generate a one-line description and 3–5 tags (Forgejo topics) per repository. A human reviews the metadata, and the app writes it through the Forgejo API.
- Group projects and find duplicates, abandoned repositories, and repositories without a README.
- Ask questions such as “Which repos use PostgreSQL?”
- In hosting mode, suggest commit messages, write release notes, and summarize diffs.
- The AI never edits code in mirrored repositories.

## AI providers

- **Ollama.** Start with a small local 3–4B model. Use Ollama by default for private repositories.
- **API key.** Recommended for weak servers. This provider sends repository content to a third party.
- Both providers use one OpenAI-compatible interface. Switch providers in configuration.

## Architecture

- Forgejo, Gitea Mirror, and the Python AI app run as Docker services in a dedicated Ubuntu Server VM on Proxmox, separate from Sheardle.
- Access Lanolin through Tailscale only. Set Forgejo’s `ROOT_URL` to its Tailscale name.
- Keep data folder backups on a second disk or offsite, and take Proxmox VM backups.

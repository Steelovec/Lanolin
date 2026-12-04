# Lanolin plan

- Current work covers Phase 2 repo preparation. Phase 1 VM setup and verification remain manual prerequisites.
- Use `( )` for open steps and `(x)` for completed steps.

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

- ( ) Define a shared OpenAI-compatible provider interface.
- ( ) Set up the Ollama provider with a small 3–4B model. Exact model is TBD.
- ( ) Add the API-key provider.
- ( ) Add a config file to select the provider. File format is TBD.
- ( ) Test the AI app on one repository.

## Phase 4 — Descriptions and tags

- ( ) Read READMEs, file trees, and languages through the Forgejo API.
- ( ) Generate a one-line description and 3–5 topics for each repository.
- ( ) Have a human review the proposed metadata.
- ( ) Write reviewed descriptions and topics through the Forgejo API.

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

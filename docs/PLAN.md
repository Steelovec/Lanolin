# Lanolin plan

- Current work covers the Rust port. The infrastructure and Python app phases below track the existing deployment and live checks.
- Use `( )` for open steps and `(x)` for completed steps.

## Rust port

- (x) Part 0 — Verify the toolchain, register Rust Anything with Codex, install the Rust skills, and document the conventions.
- ( ) Part 1 — Inventory the Python app and write `PORT_PLAN.md` without changing the app.
- ( ) Part 2 — Gate configuration, SQLite schema and migrations, mirror job, and the Gitea-compatible client in that order. Wire each unit after its gate passes.
- ( ) Part 3 — Hand-port the Git host interface, web UI, and AI features with unit tests.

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

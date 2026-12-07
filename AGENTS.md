# Agent instructions

## Project

Lanolin is a self-hosted Git home that backs up GitHub repositories and hosts Git projects. Its AI app describes, tags, and explains projects.

## Stack

- Forgejo, Gitea Mirror, Docker, and Tailscale.
- Python for the existing Lanolin AI app. The port uses Rust edition 2024.

## Rules

- Work only on the current phase in [the plan](docs/PLAN.md), then stop.
- Keep changes small and simple. Add only requested features.
- Keep secrets out of code and Git. Store them in `.env`, keep `.env` out of Git, and provide a secret-free `.env.example`.
- Ask before deleting files, changing data formats, or adding a dependency.
- Ask when unsure.
- Give a short summary and list the changed files.
- Make small commits with clear messages. Commit to `main` only when instructed.

## Rust port

- Follow the Rust port parts in [the plan](docs/PLAN.md). Stop and report at the end of each part.
- Use Rust edition 2024. Keep application logic in the library and `anyhow` in the binary. Use typed errors with `thiserror`.
- Keep `unwrap` and `expect` out of request handlers.
- Add tests for each slice. Keep rustfmt and Clippy clean.
- Read secrets only from environment variables. Use an ignored `.env` for local values and placeholders in `.env.example`.
- Run `rust-anything gate` for each deterministic unit before `app wire`. Get approval before running `app lift` or removing Python code.

## Definition of done

- The application runs.
- Tests pass when tests exist.
- Documentation reflects the changes.
- Mark the completed checkbox in [the plan](docs/PLAN.md) with `(x)`.

## Project details

- [Architecture](docs/ARCHITECTURE.md)
- [Decisions](docs/DECISIONS.md)
- [Security](docs/SECURITY.md)

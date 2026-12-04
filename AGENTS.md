# Agent instructions

## Project

Lanolin is a self-hosted Git home that backs up GitHub repositories and hosts Git projects. Its AI app describes, tags, and explains projects.

## Stack

- Forgejo, Gitea Mirror, Docker, and Tailscale.
- Python for the Lanolin AI app. Framework is TBD.

## Rules

- Work only on the current phase in [the plan](docs/PLAN.md), then stop.
- Keep changes small and simple. Add only requested features.
- Keep secrets out of code and Git. Store them in `.env`, keep `.env` out of Git, and provide a secret-free `.env.example`.
- Ask before deleting files, changing data formats, or adding a dependency.
- Ask when unsure.
- Give a short summary and list the changed files.
- Make small commits with clear messages. Commit to `main` only when instructed.

## Definition of done

- The application runs.
- Tests pass when tests exist.
- Documentation reflects the changes.
- Mark the completed checkbox in [the plan](docs/PLAN.md) with `(x)`.

## Project details

- [Architecture](docs/ARCHITECTURE.md)
- [Decisions](docs/DECISIONS.md)
- [Security](docs/SECURITY.md)

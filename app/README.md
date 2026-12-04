# Lanolin AI core

The Python 3.12 CLI describes local projects and lets you review Forgejo metadata proposals before applying them. It uses the same OpenAI-compatible HTTP client for local Ollama and a hosted provider.

## Install

From the Lanolin repo root:

```sh
cd app
python3.12 -m venv .venv
. .venv/bin/activate
python -m pip install -r requirements.txt
```

## Configure and run

Set the `LANOLIN_` process environment variables listed in [the example](../.env.example). If you use an environment file for non-secret settings, export the AI variables into your shell before running the CLI. The app reads the process environment.

```sh
export LANOLIN_PROVIDER=ollama
export LANOLIN_BASE_URL=https://YOUR-PC.TAILNET.ts.net/v1
export LANOLIN_MODEL=YOUR_INSTALLED_MODEL
python -m lanolin check-provider
python -m lanolin describe /path/to/project --private
```

- See the [provider setup guide](../docs/SETUP.md#phase-3--ai-core) for a PC running Ollama over Tailscale or a hosted API key.
- Use `--private` for private projects. The hosted provider refuses them unless you explicitly opt in with `LANOLIN_ALLOW_PRIVATE_TO_REMOTE=true`.
- `describe` prints `description`, `tags`, and `confidence`. Missing or empty README text yields `"confidence": "low"`. The CLI only reads the README contents. The tree and language summary come from file names.
- `check-provider` sends a small generic prompt and reports the model and elapsed time. Both commands return a nonzero exit code on failure. Status logs and errors go to stderr.
- `python -m lanolin propose` reads Forgejo projects and saves `proposals.json`. `python -m lanolin apply` reviews that file and writes approved descriptions and topics. See the [Forgejo token and review setup](../docs/SETUP.md#phase-4--forgejo-metadata-review).

## Test

Run `python -m pytest` from `app/`. Tests use fake providers and an in-memory HTTP transport.

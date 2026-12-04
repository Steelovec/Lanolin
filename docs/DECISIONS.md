# Decisions

- **Decision** — Use Forgejo as the Git server. **Reason** — It is lightweight, fits low-RAM hardware, and has a web GUI.
- **Decision** — Use Gitea Mirror for GitHub backups. **Reason** — It already provides scheduled mirroring. Gitea Mirror is AGPL-3.0. Lanolin uses it as a separate service through its REST API and never copies or modifies its code.
- **Decision** — Run Lanolin in a separate VM from Sheardle. **Reason** — Isolate repositories from a compromise of the public app.
- **Decision** — Use Tailscale as the sole access path. **Reason** — Keep Lanolin private, with no public access or Funnel.
- **Decision** — Use one OpenAI-compatible interface for both AI providers. **Reason** — Switching providers takes a config change.
- **Decision** — Start with a local 3–4B Ollama model and offer an API-key provider. **Reason** — Ollama keeps private repository content local. The API-key provider is the recommended default on weak servers.
- **Decision** — Limit AI writes to descriptions and topics, with human review. The AI never edits mirrored code. **Reason** — Preserve mirror contents and keep a human in control of metadata.
- **Decision** — Use Python for the AI app. **Reason** — TBD.
- **Decision** — Lanolin license is TBD. **Reason** — TBD.
- **Decision** — Pin Forgejo and Gitea Mirror to exact image versions. **Reason** — Make upgrades deliberate and repeatable.
- **Decision** — Recommend Smart force-push protection. **Reason** — Preserve pre-rewrite history when Gitea Mirror detects it. Forgejo can still pull independently, so keep separate backups. [Force-push protection](https://gitea-mirror.raylabs.io/docs/force-push-protection/)
- **Decision** — Archive missing-source mirrors on Forgejo. **Reason** — Retain cloneable history after a source disappears. [Cleanup](https://gitea-mirror.raylabs.io/docs/cleanup-and-reconcile/)
- **Decision** — Cap Forgejo at 768 MiB and Gitea Mirror at 512 MiB. **Reason** — Leave about 768 MiB for Ubuntu, Docker, and Tailscale on a 2 GiB VM.
- **Decision** — Implement one OpenAI-compatible chat API for Ollama and hosted providers. **Reason** — Both use the same request and response format, so configuration selects the provider. [Ollama compatibility](https://docs.ollama.com/api/openai-compatibility) · [Chat Completions](https://developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create)
- **Decision** — Use httpx for provider calls. **Reason** — The shared API needs only an HTTP client with timeouts and a test transport.
- **Decision** — Validate JSON with Pydantic and retry invalid metadata once. **Reason** — A small model can correct its first answer, while the CLI reports a failure if validation still fails.
- **Decision** — Block hosted requests for private projects by default. **Reason** — Sending private context to a third party requires explicit opt-in.

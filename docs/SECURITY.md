# Security checklist

- ( ) Use a read-only GitHub personal access token for mirroring. Enter it in Gitea Mirror's Configuration UI for encrypted storage.
- (x) Ignore `.env` and `data/` in Git and provide a secret-free `.env.example`.
- ( ) Disable Forgejo registration and enable 2FA on the admin account.
- (x) Bind both Compose web ports to VM loopback only.
- ( ) Allow remote access through Tailscale only. Keep public ports closed and leave Funnel disabled.
- ( ) Keep API keys out of logs.
- ( ) Use Ollama by default for private repositories. API-provider mode sends repository content to a third party.
- ( ) Treat READMEs and code as untrusted input that can contain prompt injections. Treat AI output as suggestions, restrict AI writes to descriptions and topics, and require human review.
- ( ) Back up data folders to a second disk or offsite, take Proxmox VM backups, and test a restore. A mirror on the same machine is insufficient for recovery if that machine fails.
- ( ) Keep Forgejo, Gitea Mirror, and the VM updated.

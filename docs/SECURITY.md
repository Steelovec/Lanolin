# Security checklist

- ( ) Use a read-only GitHub personal access token for mirroring. Enter it in Gitea Mirror's Configuration UI for encrypted storage.
- (x) Ignore `.env` and `data/` in Git and provide a secret-free `.env.example`.
- ( ) Disable Forgejo registration and enable 2FA on the admin account.
- (x) Bind both Compose web ports to VM loopback only.
- ( ) Allow remote access through Tailscale only. Keep public ports closed and leave Funnel disabled.
- (x) Keep Phase 3 provider credentials and project contents out of CLI logs. Request errors omit provider response bodies and raw transport messages.
- (x) Default to Ollama and block the hosted provider for projects marked private unless the operator opts in. Hosted requests send project context to a third party.
- (x) Treat project context as untrusted data and validate model output as text. Phase 3 exposes no tools or write actions to the model.
- ( ) Restrict Phase 4 Forgejo writes to descriptions and topics and require human review.
- ( ) Back up data folders to a second disk or offsite, take Proxmox VM backups, and test a restore. A mirror on the same machine is insufficient for recovery if that machine fails.
- ( ) Keep Forgejo, Gitea Mirror, and the VM updated.

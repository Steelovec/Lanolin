# Security checklist

- ( ) Use a read-only GitHub personal access token for mirroring. Enter it in Gitea Mirror's Configuration UI for encrypted storage.
- (x) Ignore `.env` and `data/` in Git and provide a secret-free `.env.example`.
- ( ) Disable Forgejo registration and enable 2FA on the admin account.
- (x) Bind both Compose web ports to VM loopback only.
- ( ) Allow remote access through Tailscale only. Keep public ports closed and leave Funnel disabled.
- (x) Keep Phase 3 provider credentials and project contents out of CLI logs. Request errors omit provider response bodies and raw transport messages.
- (x) Default to Ollama and block the hosted provider for projects marked private unless the operator opts in. Hosted requests send project context to a third party.
- (x) Treat project context as untrusted data and validate model output as text. Phase 3 exposes no tools or write actions to the model.
- (x) Restrict Phase 4 Forgejo writes to descriptions and topics. Require interactive approval or an explicit bulk approval after review. Low-confidence proposals require individual approval.
- (x) Use Forgejo's privacy flag when proposing metadata. Keep the token out of proposals and logs. Keep the local proposal file private and out of Git.
- ( ) Verify the live Forgejo token permissions and review a real metadata proposal.
- ( ) Back up data folders to a second disk or offsite, take Proxmox VM backups, and test a restore. A mirror on the same machine is insufficient for recovery if that machine fails.
- ( ) Keep Forgejo, Gitea Mirror, and the VM updated.

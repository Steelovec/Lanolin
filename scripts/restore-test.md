# Restore test

- ( ) Pick an archive and check that `tar -tzf <archive>` lists both data folders.
- ( ) Prepare a scratch folder on a disposable VM with Docker and the same pinned images. Copy the Compose file from the backup date and prepare a scratch `.env` with local URLs. Use the original encryption and session secrets if they were configured in `.env`. The archive contains any keys the image generated.
- ( ) Before starting either service, isolate the scratch VM from GitHub and notification destinations so restored schedules cannot run against live endpoints.
- ( ) Extract the archive in the scratch folder with `tar -xzf <archive>`. Use an account that can restore the original file owners and permissions. Confirm the restored `data/gitea-mirror` owner matches `PUID` and `PGID`.
- ( ) Run `docker compose -p lanolin-restore up -d`. Use the default loopback ports and open them locally or through an SSH tunnel. Run `./scripts/check.sh` from a copy of the repo in the scratch folder.
- ( ) Sign in to Forgejo and Gitea Mirror. Open a mirrored repo in Forgejo, check a known commit, and confirm the repo and its saved configuration are listed in Gitea Mirror. Keep the scratch instance offline throughout the check.
- ( ) Record the successful restore date and stop the scratch project with `docker compose -p lanolin-restore down`.

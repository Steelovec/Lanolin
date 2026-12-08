# Lanolin runbook

Lanolin runs as a Rust binary on HAL-9k from `/home/glados/Documents/Lanolin` on `rust-port`. It listens on `127.0.0.1:7080` and uses `data/lanolin/lanolin.db` with the current configuration. Compose in this checkout defines Forgejo and Gitea Mirror. The configured Forgejo is reachable through the existing SSH forward on port 3000. The Ollama configuration targets a separate endpoint.

## Build and operate Lanolin

Run these commands as `glados` on HAL-9k.

```bash
cd /home/glados/Documents/Lanolin
. /home/glados/.cargo/env
CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 cargo build --locked --manifest-path rust/app/Cargo.toml
```

Start the user service from the repo root.

```bash
systemd-run --user --unit=lanolin --collect --property=Type=exec \
  --working-directory="$PWD" /usr/bin/bash -c '
    set +x
    set -a
    . ./.env
    set +a
    exec ./rust/app/target/debug/lanolin serve
  '
```

| Operation | Command |
| --- | --- |
| Status | `systemctl --user is-active lanolin.service` |
| Stop | `systemctl --user stop lanolin.service` |
| Restart an active unit | `systemctl --user restart lanolin.service` |
| Recent logs | `journalctl --user -u lanolin.service -n 50 --no-pager` |
| Follow logs | `journalctl --user -u lanolin.service -f` |

After a stop, rerun the start command because systemd collects the transient unit. Start it again after reboot. User lingering is disabled on HAL-9k, so keep a login session on the host while using the service. Start, restart, journal access, and stop were verified with a temporary unit and SQLite database on port 7080.

## Configuration and smoke test

Lanolin reads process environment variables. The service command above sources the trusted, ignored `.env` and exports its assignments. For a direct terminal launch, an exported `FORGEJO_TOKEN` works without a token entry in `.env`. Keep shell tracing off and keep the token out of command arguments and logs. The current file permits other users to read it. Run `chmod 600 .env` to restrict access.

In this checkout, `FORGEJO_TOKEN`, `FORGEJO_URL`, `LANOLIN_PROVIDER`, `LANOLIN_BASE_URL`, and `LANOLIN_MODEL` are set in `.env`. The invoking shell had them unset. The embedding model override and hosted API key are unset. For the full variable list, see the [README](../README.md#configure).

Run the provider smoke test from the repo root. It checks AI configuration and sends a small chat request.

```bash
if (
  set +x
  set -a
  . ./.env
  set +a
  timeout 45 ./rust/app/target/debug/lanolin check-provider
) >/dev/null 2>&1; then
  printf 'PASS\n'
else
  printf 'FAIL\n'
fi
```

Observed results:

```text
FAIL
PASS
```

## Live checks

Verified on HAL-9k on 2026-12-07. The temporary Lanolin unit was stopped after testing.

| Check | Result |
| --- | --- |
| Forgejo health, authenticated user, repository listing | HTTP 200, 200, 200 |
| Configured Ollama model inventory | HTTP 200. Both the configured chat model and the default embedding model appeared. |
| Ollama embedding request | HTTP 200 |
| Separate Ollama chat HTTP probe | HTTP 000 after a 45-second timeout. |
| Lanolin `GET /health` and `GET /` on port 7080 | HTTP 200, 200. Health returned 200 again after restarting the temporary unit. |
| Gitea Mirror on the Forgejo VM | unverified |
| Forgejo mirror-write permission and live sync, indexing, and repo chat | unverified. A mocked workflow test passed. |

Check Forgejo from the repo root. The token goes through curl's standard input and each request reports only the HTTP status. Check Lanolin after starting it.

```bash
(
  set +x
  set -a
  . ./.env
  set +a
  status() { curl --noproxy '*' -s --max-time 10 -o /dev/null -w '%{http_code}\n' "$@"; }
  status "${FORGEJO_URL%/}/api/healthz"
  printf 'Authorization: token %s\n' "$FORGEJO_TOKEN" |
    status --header @- "${FORGEJO_URL%/}/api/v1/user"
  printf 'Authorization: token %s\n' "$FORGEJO_TOKEN" |
    status --header @- "${FORGEJO_URL%/}/api/v1/user/repos?page=1&limit=1"
  status http://127.0.0.1:7080/health
)
```

For Ollama, check the installed models without printing the configured model names.

```bash
(
  set +x
  set -a
  . ./.env
  set +a
  base=${LANOLIN_BASE_URL%/}
  curl --noproxy '*' -fsS --max-time 10 "${base%/v1}/api/tags" |
    python3 -c 'import json, os, sys
names = {model["name"] for model in json.load(sys.stdin)["models"]}
for role, name in (
    ("Chat", os.environ["LANOLIN_MODEL"]),
    ("Embedding", os.environ.get("LANOLIN_EMBEDDING_MODEL") or "nomic-embed-text"),
):
    print(role + " model:", "present" if name in names or name + ":latest" in names else "missing")'
)
```

## Laptop access and repository jobs

With your laptop on the tailnet, keep this SSH session open.

```bash
ssh -NT -o ExitOnForwardFailure=yes \
  -L 127.0.0.1:7080:127.0.0.1:7080 glados@athena.taile1bb66.ts.net
```

Open [Lanolin](http://127.0.0.1:7080/). The host's Tailscale DNS name and SSH listener were verified. Laptop authentication and the end-to-end tunnel are **unverified**. If port 7080 is in use on the laptop, use `127.0.0.1:17080:127.0.0.1:7080` in the forward and open `http://127.0.0.1:17080/`.

Lanolin checks accessible repositories at startup and every 30 seconds. When it sees a new default-branch commit, it prepares the description, tags, and search index in the background. The home page shows progress and the Git host's last mirror sync time when available. Choose a repository and ask a question once the box becomes available. The file links under the answer open the cited revision and line.

On the repository list, choose **Sync GitHub** to discover repositories and queue a sync through Gitea Mirror. Follow the [connection setup](SETUP.md#lanolin-repository-service) if the button asks for a URL and key. Check Gitea Mirror activity for progress or a sync held for force-push approval. When Gitea Mirror is unconfigured, **Sync pull mirrors** can request a Git fetch for existing active Forgejo pull mirrors. On an individual pull mirror, **Sync now** requests a Git fetch directly through Forgejo. Those direct fetches need a Forgejo token with repository write permission. Lanolin checks for the updated commits in the background.

Select **Code** to browse the default branch by folder and open a text file. Select a line number to link to that line. Folder, file, and citation links stay on their original commit. Open the repository menu and choose **Refresh now** to check the branch, reindex, and retry failed AI preparation. On a pull mirror this also requests a sync. Lanolin reuses embeddings for unchanged Git blobs when the prior tree is available.

Use [Work queue](http://127.0.0.1:7080/status) for queued jobs, the jobs currently running, and the average indexing time per file since Lanolin started. The journal records job kind, outcome, duration, and file count. A failed operation may offer a **Details** fold-out. The journal retains the technical job result across service restarts.

| Optional setting | Default | Effect |
| --- | --- | --- |
| `LANOLIN_MAX_FILE_BYTES` | 131072 | Skip files larger than 128 KiB. |
| `LANOLIN_EMBEDDING_PARALLELISM` | 3 | Run up to three requests at a time, with up to eight excerpts per request. |
| `LANOLIN_JOB_TIMEOUT_SECONDS` | 720 | Limit the duration of a job attempt. Temporary failures get up to three attempts with backoff. |
| `LANOLIN_CHAT_CHUNKS` | 4 | Retrieve up to four excerpts, capped at 700 characters per excerpt. |

Ollama metadata requests disable reasoning with `reasoning_effort: none` and include Qwen3's `/no_think` switch. Lanolin strips any remaining thinking blocks before it validates JSON. [Ollama compatibility](https://docs.ollama.com/api/openai-compatibility) · [Qwen3 thinking modes](https://qwenlm.github.io/blog/qwen3/)

### Apply this update on HAL-9k

1. Build Lanolin with the command above. Restart the active user unit or run the start command if it is stopped.
2. Open the home page and **Work queue**. Pick a repository with text files and wait for preparation. Ask a question and follow a citation to verify the configured Ollama instance and Git host together.
3. To verify mirror sync, choose **Sync now** on a test pull mirror. Check the last sync time and confirm that a new default-branch revision appears under **Code** and is prepared automatically.

The defaults work with the existing service environment and Lanolin database. Set an optional override in the ignored `.env` and restart Lanolin to apply it.

## Backups and restore

Run the Compose backup on the **Forgejo VM**, from its Compose checkout. The VM's checkout path, backup schedule, and archive history are **unverified**. `BACKUP_DIR` is set in the local `.env`, but its directory is unavailable or unwritable on HAL-9k. The local checkout also has no `data/forgejo` or `data/gitea-mirror`.

```bash
ssh lanolin@lanolin
cd /path/to/compose-checkout
./scripts/backup.sh
```

Use a maintenance window. The script reads `BACKUP_DIR` through Compose, stops the running Forgejo and Gitea Mirror services for a consistent archive, validates the tarball, retains seven dated archives, and starts the services that were running. It archives the checkout's `data/` tree and uses the pinned Forgejo image to preserve access to container-owned files. Keep an encrypted copy of `.env` separately. The backup was **unverified** because it would stop existing containers.

For Lanolin's SQLite database on HAL-9k, use an online SQLite backup once a writable `BACKUP_DIR` is available here, or stop Lanolin and include its whole `data/lanolin/` directory in a separate archive. That directory can contain WAL files. A VM archive includes Lanolin's database only when it is stored under that VM's `data/`. Backup of the live Lanolin database is **unverified**.

For a stopped Lanolin database at the current default path, run this from the repo root after making `BACKUP_DIR` available. Rerun the Lanolin start command afterward. The archive and extraction commands passed a scratch SQLite round trip.

```bash
(
  set +x
  set -e
  set -a
  . ./.env
  set +a
  backup_dir=$(realpath -e -- "${BACKUP_DIR:?Set BACKUP_DIR}")
  [[ -d "$backup_dir" && -w "$backup_dir" ]]
  [[ "$backup_dir/" != "$(realpath -e data)/"* ]]
  if systemctl --user is-active --quiet lanolin.service; then
    systemctl --user stop lanolin.service
  fi
  [[ -f data/lanolin/lanolin.db ]]
  umask 077
  tmp=$(mktemp "$backup_dir/.lanolin-app-XXXXXXXX")
  trap 'if [[ -f "$tmp" ]]; then unlink -- "$tmp"; fi' EXIT
  tar -czf "$tmp" -C data lanolin
  tar -tzf "$tmp" >/dev/null
  mv -T -- "$tmp" "$backup_dir/lanolin-app-$(date -u +%Y%m%dT%H%M%S%NZ).tar.gz"
)
```

Restore test on a disposable VM, **unverified**. Copy the Compose file and health script from the backup date, and create a private scratch `.env` with local URLs and the original encryption and session secrets where configured. Isolate the VM from GitHub and notification destinations before starting services.

```bash
cd /path/to/isolated/restore-checkout
archive='/path/to/lanolin-YYYYMMDDTtimestampZ.tar.gz'
test ! -e data
tar -tzf "$archive" >/dev/null
sudo tar --numeric-owner --same-owner -xzf "$archive" -C "$PWD"
docker compose -p lanolin-restore up -d forgejo gitea-mirror
COMPOSE_PROJECT_NAME=lanolin-restore ./scripts/check.sh
# After signing in and checking a known mirrored commit:
docker compose -p lanolin-restore down
```

Check the restored Gitea Mirror data ownership against its configured PUID and PGID before startup. To inspect a separate Lanolin data archive, extract it to a new directory.

```bash
archive='/path/to/lanolin-app-YYYYMMDDTtimestampZ.tar.gz'
restore_dir=$(mktemp -d)
tar -tzf "$archive" >/dev/null
tar -xzf "$archive" -C "$restore_dir"
test -r "$restore_dir/lanolin/lanolin.db"
```

Stop the Lanolin unit and point `LANOLIN_DB_PATH` in the private configuration at `$restore_dir/lanolin/lanolin.db`, using the actual absolute directory. Start Lanolin and verify `/health`, metadata, and chat with an indexed repository. [Restore checklist](../scripts/restore-test.md)

## First 10 minutes

1. On HAL-9k, confirm Forgejo health and token HTTP 200. If port 3000 is down, reconnect the existing forward with `ssh -NT -o ExitOnForwardFailure=yes -L 127.0.0.1:3000:127.0.0.1:3000 lanolin@lanolin`.
2. Run the provider smoke test and confirm it returns `PASS`. Check the chat and embedding model inventory if it fails.
3. Build Lanolin, start the unit, and confirm `/health` returns HTTP 200.
4. Open the laptop tunnel. Select a repository and ask a question when its chat box becomes available.
5. Check the job status and journal. Schedule a maintenance window and an isolated restore test before relying on backups.

## Troubleshooting

| Symptom | Action |
| --- | --- |
| Forgejo HTTP 000 | Check the port 3000 tunnel and reachability of the Forgejo VM. |
| Forgejo HTTP 401 or 403 | Check whether the token is set in the service's environment. Verify the token and its repository and account permissions in Forgejo. |
| Provider smoke test returns `FAIL` | Check Ollama model availability. Retry after the model starts, then review the provider timeout setting if the failure persists. |
| Laptop tunnel cannot bind | Pick a free laptop-side port such as 17080. Keep the remote port at 7080. |
| Preparation stops or chat stays disabled | Read the repository status and its **Details**. Check **Work queue**, Ollama, and the embedding model. After resolving the reported problem, choose **Refresh now**. |
| Mirror job fails | Confirm the repository is a pull mirror and the token has write access. Consult the Forgejo logs on the VM. |
| Backup cannot open its destination | Confirm the directory exists and is writable on the Compose host and lives outside its `data/` tree. |

#!/usr/bin/env bash
set -euo pipefail
umask 077

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

die() {
    printf 'Backup failed: %s\n' "$*" >&2
    exit 1
}

# Read Compose's dotenv value without executing the file or printing other values.
backup_dir=$(docker compose config --environment | sed -n 's/^BACKUP_DIR=//p') ||
    die 'could not read Compose configuration'
[[ -n "$backup_dir" ]] || die 'set BACKUP_DIR in .env'
[[ -d "$backup_dir" ]] || die "directory does not exist: $backup_dir"
backup_dir=$(realpath -e -- "$backup_dir")
[[ -d data ]] || die './data does not exist'
data_dir=$(realpath -e -- data)
[[ "$backup_dir/" != "$data_dir/"* ]] || die 'BACKUP_DIR must be outside ./data'
archive_image=$(docker compose config --images forgejo) || die 'could not resolve Forgejo image'
[[ -n "$archive_image" ]] || die 'Forgejo image is missing from Compose'

# Serialize backups for this checkout, even with different output directories.
exec 9<.
flock -n 9 || die 'another backup is running'

running=$(docker compose ps --status running --services) || die 'could not inspect services'
services=()
for service in forgejo gitea-mirror; do
    if grep -Fxq -- "$service" <<< "$running"; then
        services+=("$service")
    fi
done

stamp=$(date -u +%Y%m%dT%H%M%S%NZ)
archive="$backup_dir/lanolin-$stamp.tar.gz"
temporary=$(mktemp -- "$backup_dir/.lanolin-XXXXXXXX.tar.gz")
resume=false

cleanup() {
    local status=$?
    trap - EXIT
    if [[ -n "$temporary" ]] && ! rm -f -- "$temporary"; then
        status=1
    fi
    if "$resume"; then
        printf 'Restarting previously running services: %s\n' "${services[*]}"
        docker compose start "${services[@]}" || status=1
    fi
    if (( status != 0 )); then
        printf 'Backup failed or services could not restart. Check the errors above.\n' >&2
    fi
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

if (( ${#services[@]} )); then
    resume=true
    printf 'Stopping services for a consistent SQLite backup: %s\n' "${services[*]}"
    docker compose stop "${services[@]}"
fi
active=$(docker compose ps --status running --status restarting --status paused --services) ||
    die 'could not confirm services are stopped'
[[ -z "$active" ]] || die 'all services must be stopped before archiving'

# The local Forgejo image can read container-owned files as root. Mount only the
# data read-only and stream the archive to the host without networking or logs.
docker run --rm --pull never --network none --read-only --log-driver none \
    --user 0:0 --entrypoint tar --volume "$data_dir:/source/data:ro" \
    "$archive_image" -czf - -C /source data > "$temporary"
# Check the archive before publishing it by atomic rename on the same disk.
tar -tzf "$temporary" >/dev/null
mv -T -- "$temporary" "$archive"
temporary=
printf 'Created %s\n' "$archive"

# UTC timestamps sort chronologically. Rotate only this script's archive names.
export LC_ALL=C
shopt -s nullglob
archives=()
for candidate in "$backup_dir"/lanolin-*.tar.gz; do
    if [[ -f "$candidate" && ! -L "$candidate" &&
        ${candidate##*/} =~ ^lanolin-[0-9]{8}T[0-9]{15}Z\.tar\.gz$ ]]; then
        archives+=("$candidate")
    fi
done
for ((index = 0; index < ${#archives[@]} - 7; index++)); do
    rm -- "${archives[index]}"
    printf 'Removed expired backup %s\n' "${archives[index]}"
done

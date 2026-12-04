#!/usr/bin/env bash
set -uo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." || exit 1
failed=0

check_service() {
    local service=$1 url=$2 container state

    # Compose supplies the container ID. Inspect checks Docker's current health.
    if container=$(docker compose ps -q "$service") && [[ -n "$container" ]] &&
        state=$(docker inspect --format '{{.State.Status}} {{.State.Health.Status}}' "$container") &&
        [[ "$state" == 'running healthy' ]]; then
        printf 'PASS %s is running and healthy\n' "$service"
    else
        printf 'FAIL %s is not running and healthy\n' "$service"
        failed=1
    fi

    # Probe the VM host's loopback port separately from the container healthcheck.
    local code
    if code=$(curl -sS --noproxy '*' --max-time 5 -o /dev/null -w '%{http_code}' "$url") &&
        [[ "$code" == 2?? ]]; then
        printf 'PASS %s answers at %s\n' "$service" "$url"
    else
        printf 'FAIL %s at %s (HTTP %s)\n' "$service" "$url" "${code:-unknown}"
        failed=1
    fi
}

check_service forgejo http://127.0.0.1:3000/api/healthz
check_service gitea-mirror http://127.0.0.1:4321/api/health
exit "$failed"

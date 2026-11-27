#!/usr/bin/env bash
set -euo pipefail

container=$(docker run --rm -d \
    -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=bootstrap_test \
    -p 127.0.0.1::5432 postgres:17)
trap 'docker stop "$container" >/dev/null 2>&1 || true' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

endpoint=$(docker port "$container" 5432/tcp)
if [[ ! "$endpoint" =~ ^127\.0\.0\.1:([0-9]+)$ ]]; then
    echo "Expected a loopback-only test database port" >&2
    exit 1
fi
attempt=0
until docker exec "$container" pg_isready -h 127.0.0.1 -U postgres -d bootstrap_test >/dev/null 2>&1; do
    attempt=$((attempt + 1))
    if (( attempt >= 60 )); then
        docker logs "$container" >&2
        exit 1
    fi
    sleep 1
done

BOOTSTRAP_TEST_DB_PORT="${endpoint##*:}" cargo test --locked -p api --features integration-tests --test graphql

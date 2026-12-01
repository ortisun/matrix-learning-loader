#!/usr/bin/env bash
# Verify the 0077 -> 0078 browser-scenario qualification cutover in isolation.
set -euo pipefail
cd "$(dirname "$0")/../.."

image=${1:-matrix-learning-postgres:17.12}
name="matrix-qualification-upgrade-$(uuidgen | tr '[:upper:]' '[:lower:]')"
cleanup() {
    docker container rm --force --volumes "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT

docker run -d --network none --name "$name" \
    -e POSTGRES_PASSWORD="$(uuidgen)" "$image" >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }

ready=false
for ((attempt=0; attempt<40; attempt++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_extension WHERE extname='pgcrypto' AND current_setting('listen_addresses')<>''" 2>/dev/null) == 1 ]]; then
        ready=true
        break
    fi
    sleep 1
done
if [[ $ready != true ]]; then
    echo 'PostgreSQL did not become ready for the qualification upgrade test.' >&2
    exit 1
fi

for migration in migrations/*.sql; do
    [[ $migration < migrations/0078_scenario_qualification.sql ]] || break
    db < "$migration"
done
db < tests/sql/scenario-qualification-preupgrade.sql
db < migrations/0078_scenario_qualification.sql
db < tests/sql/scenario-qualification-upgrade-assertions.sql

echo 'Scenario qualification upgrade held legacy approval, preserved replay, and fenced retired revisions.'

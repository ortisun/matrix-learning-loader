#!/usr/bin/env bash
# Publish a kubernetes-task/v1 laboratory through the scenario pipeline (ADR 0018):
# package import, real qualification on a disposable kind cluster, independent
# review, and no learner projection until task attempts are supported.
set -euo pipefail
cd "$(dirname "$0")/../.."

postgres_image=${1:-matrix-learning-postgres:17.12}
task_file=${2:-providers/kubernetes/examples/scale-web.task.json}
tmp=$(mktemp -d)
name="matrix-task-package-$(uuidgen | tr '[:upper:]' '[:lower:]')"
password=$(openssl rand -hex 24)
manager_token=$(openssl rand -hex 32)
reviewer_token=$(openssl rand -hex 32)
learner_token=$(openssl rand -hex 32)

cleanup() {
    docker container rm --force --volumes "$name" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT

command -v jq >/dev/null
command -v kind >/dev/null
cargo build --locked --offline -p catalog-check -p lab-worker

docker run -d --name "$name" -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD="$password" "$postgres_image" >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
login_db() {
    local role=$1
    shift
    docker exec -e PGPASSWORD="$password" -i "$name" \
        psql -h 127.0.0.1 -XqAt -v ON_ERROR_STOP=1 -U "$role" -d postgres "$@"
}
for ((attempt=0; attempt<40; attempt++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_extension WHERE extname='pgcrypto' AND current_setting('listen_addresses')<>''" 2>/dev/null) == 1 ]]; then
        break
    fi
    sleep 1
done
for migration in migrations/*.sql; do db < "$migration"; done
db -v pw="$password" -v manager_token="$manager_token" \
    -v reviewer_token="$reviewer_token" -v learner_token="$learner_token" \
    < tests/sql/scenario-package-setup.sql

dbport=$(docker port "$name" 5432/tcp | cut -d: -f2)
program_uuid=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='cks'")
importer_database="postgres://scenario_package_importer:$password@127.0.0.1:$dbport/postgres"
worker_database="postgres://scenario_package_worker:$password@127.0.0.1:$dbport/postgres"

# The fixture curriculum is CKS 1.37; place the task under its setup-5 objective.
mkdir "$tmp/labs"
jq '.program="cks" | .objective="setup-5"' "$task_file" > "$tmp/labs/task.json"
ttl=$(jq .ttl_seconds "$tmp/labs/task.json")
jq -n --argjson ttl "$ttl" \
    '{format_version:1,curriculum_version:"1.37",scenarios:[{file:"labs/task.json",ttl_seconds:$ttl}]}' \
    > "$tmp/manifest.json"
jq -n --argjson ttl "$((ttl / 2))" \
    '{format_version:1,curriculum_version:"1.37",scenarios:[{file:"labs/task.json",ttl_seconds:$ttl}]}' \
    > "$tmp/mismatched.json"
import() {
    DATABASE_URL="$importer_database" MATRIX_SESSION_TOKEN="$manager_token" \
        target/debug/catalog-check --scenario-package "$program_uuid" "$1"
}
if import "$tmp/mismatched.json" 2>/dev/null; then
    echo 'A task with a package TTL different from its ttl_seconds was imported.' >&2
    exit 1
fi
import "$tmp/manifest.json"
scenario_id=$(db -c "SELECT id FROM simulation.scenario WHERE specification->>'format'='kubernetes-task/v1'")
[[ -n $scenario_id ]]

unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
DATABASE_URL="$worker_database" target/debug/lab-worker --qualify-scenario "$scenario_id"
[[ $(db -c "SELECT contract||' '||(report->'setup'->>'score')::int||' '||(report->'solution'->>'score') FROM simulation.browser_scenario_qualification_event WHERE scenario_id='$scenario_id'") =~ ^kubernetes-task/v1\ [0-9]+\ 100$ ]]
[[ $(db -c "SELECT state FROM simulation.browser_scenario_qualification_job WHERE scenario_id='$scenario_id'") == completed ]]

approval=$(login_db scenario_package_reviewer \
    -v reviewer_token="$reviewer_token" -v scenario_id="$scenario_id" <<'SQL'
SELECT digest FROM simulation.reviewer_scenario(:'reviewer_token',:'scenario_id'::uuid) \gset
SELECT simulation.approve_browser_scenario(
 :'reviewer_token',:'scenario_id'::uuid,:'digest','Verified on a disposable kind cluster.'
);
SQL
)
[[ $approval == created ]]
[[ $(login_db scenario_package_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id'") == 0 ]]

echo 'Kubernetes task import, kind qualification and independent review passed.'

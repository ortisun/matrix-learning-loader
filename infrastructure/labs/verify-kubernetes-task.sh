#!/usr/bin/env bash
# A kubernetes-task/v1 laboratory end to end (ADR 0018): package import, real
# qualification on a disposable kind cluster, independent review, then a learner
# attempt on its own cluster, solved through the kubectl terminal, submitted,
# graded and removed.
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

attempt_id=$(uuidgen | tr '[:upper:]' '[:lower:]')
cleanup() {
    target/debug/kind-task-lab remove "$attempt_id" >/dev/null 2>&1 || true
    docker container rm --force --volumes "matrix-kterm-$attempt_id" >/dev/null 2>&1 || true
    docker container rm --force --volumes "$name" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT

command -v jq >/dev/null
command -v kind >/dev/null
docker image inspect matrix-kubectl:1.37.0 >/dev/null 2>&1 ||
    docker build -q -t matrix-kubectl:1.37.0 infrastructure/labs/kubectl >/dev/null
cargo build --locked --offline -p catalog-check -p lab-worker -p kind-rbac-lab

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
[[ $(login_db scenario_package_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.terminal_profile WHERE scenario_fingerprint=(SELECT public.digest(specification::text,'sha256') FROM simulation.scenario WHERE id='$scenario_id')") == 1 ]]
echo 'Kubernetes task import, kind qualification and independent review passed.'

# A learner starts the laboratory; the worker provisions its cluster and terminal.
as_learner() {
    db <<SQL
SELECT set_config('learning.tenant','8a000000-0000-4000-8000-000000000001',false) \gset
SELECT set_config('learning.user','8a000000-0000-4000-8000-000000000013',false) \gset
$1
SQL
}
[[ $(as_learner "SELECT simulation.request_lab('$attempt_id','8a000000-0000-4000-8000-000000000021','$scenario_id');") == "$attempt_id" ]]
[[ $(db -c "SELECT execution_provider FROM simulation.attempt WHERE id='$attempt_id'") == kubernetes-task ]]
worker() {
    DATABASE_URL="postgres://postgres:$password@127.0.0.1:$dbport/postgres" \
        LAB_HOST_ID=8a000000-0000-4000-8000-0000000000aa \
        target/debug/lab-worker --kubernetes-tasks-once
}
state() { db -c "SELECT state FROM simulation.attempt WHERE id='$attempt_id'"; }
worker
[[ $(state) == ready ]]
terminal="matrix-kterm-$attempt_id"
[[ $(db -c "SELECT count(*) FROM simulation.terminal_runtime WHERE attempt_id='$attempt_id'") == 1 ]]
[[ $(docker inspect -f '{{.HostConfig.NetworkMode}}' "$terminal") == "matrix-kt-${attempt_id//-/}" ]]

# The learner works only through the terminal, as the broker's exec user.
learner_kubectl() {
    docker exec -i --user 10001:10001 -w /work "$terminal" kubectl --request-timeout=20s "$@"
}
if learner_kubectl auth can-i list nodes >/dev/null 2>&1; then
    echo 'The learner kubeconfig can list nodes.' >&2
    exit 1
fi
steps=$(jq '.solution | length' "$tmp/labs/task.json")
for ((index=0; index<steps; index++)); do
    step=$(jq -c ".solution[$index]" "$tmp/labs/task.json")
    if [[ $(jq -r 'has("apply")' <<<"$step") == true ]]; then
        jq -r .apply <<<"$step" | learner_kubectl apply -f - >/dev/null
    else
        arguments=()
        while IFS= read -r argument; do arguments+=("$argument"); done \
            < <(jq -r '.kubectl[]' <<<"$step")
        learner_kubectl "${arguments[@]}" >/dev/null
    fi
done

# Submission closes the terminal, grades with the administrator kubeconfig and
# keeps the evidence; completion removes the cluster and its network.
[[ $(as_learner "SELECT simulation.submit_lab('$attempt_id');") == t ]]
worker
[[ $(state) == assessing ]]
if docker container inspect "$terminal" >/dev/null 2>&1; then
    echo 'The terminal survived submission.' >&2
    exit 1
fi
worker
[[ $(state) == completed ]]
[[ $(db -c "SELECT result->>'evaluator'||' '||(result->>'score')||'/'||(result->>'maximum') FROM simulation.attempt WHERE id='$attempt_id'") == 'kubernetes-task/1 100/100' ]]
[[ $(db -c "SELECT evidence->>'fingerprint'=encode(public.digest(a.specification::text,'sha256'),'hex') FROM simulation.submission s JOIN simulation.attempt a ON a.id=s.attempt_id WHERE s.attempt_id='$attempt_id'") == t ]]
worker
[[ -n $(db -c "SELECT cleaned_at FROM simulation.attempt WHERE id='$attempt_id'") ]]
if kind get clusters 2>/dev/null | grep -qx "matrix-kt-${attempt_id//-/}"; then
    echo 'The attempt cluster survived cleanup.' >&2
    exit 1
fi
if docker network inspect "matrix-kt-${attempt_id//-/}" >/dev/null 2>&1; then
    echo 'The attempt network survived cleanup.' >&2
    exit 1
fi
echo 'Kubernetes task attempt provisioning, terminal access, submission, grading and cleanup passed.'

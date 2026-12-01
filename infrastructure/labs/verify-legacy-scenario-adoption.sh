#!/usr/bin/env bash
# Verify audited adoption of a previously public defensive laboratory recipe.
set -euo pipefail
cd "$(dirname "$0")/../.."

postgres_image=${1:-matrix-learning-postgres:17.12}
pinned_lab_image='alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf'
recipe='content/programs/cncf/cks/labs/binary-integrity.json'
tmp=$(mktemp -d)
name="matrix-legacy-adoption-$(uuidgen | tr '[:upper:]' '[:lower:]')"
password=$(openssl rand -hex 24)
manager_token=$(openssl rand -hex 32)
reviewer_token=$(openssl rand -hex 32)
learner_token=$(openssl rand -hex 32)
other_learner_token=$(openssl rand -hex 32)
scenario_id='8b000000-0000-4000-8000-000000000031'
race_scenario_id='8b000000-0000-4000-8000-000000000032'
numeric_scenario_id='8b000000-0000-4000-8000-000000000033'
edition_id='8b000000-0000-4000-8000-000000000021'
blueprint_id='8b000000-0000-4000-8000-000000000041'
tenant_id='8b000000-0000-4000-8000-000000000001'
learner_id='8b000000-0000-4000-8000-000000000013'
other_learner_id='8b000000-0000-4000-8000-000000000014'
old_request='8b000000-0000-4000-8000-000000000051'
barred_request='8b000000-0000-4000-8000-000000000053'
race_request='8b000000-0000-4000-8000-000000000054'

cleanup() {
    docker container rm --force --volumes "$name" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT

command -v jq >/dev/null
[[ -f $recipe ]]
docker image inspect "$pinned_lab_image" >/dev/null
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

ready=false
for ((attempt=0; attempt<40; attempt++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_extension WHERE extname='pgcrypto' AND current_setting('listen_addresses')<>''" 2>/dev/null) == 1 ]]; then
        ready=true
        break
    fi
    sleep 1
done
if [[ $ready != true ]]; then
    echo 'PostgreSQL did not become ready for legacy scenario adoption.' >&2
    exit 1
fi
for migration in migrations/*.sql; do db < "$migration"; done
document=$(jq -c . "$recipe")
jq '.id="binary-integrity-adoption-race"' "$recipe" > "$tmp/race-recipe.json"
race_document=$(jq -c . "$tmp/race-recipe.json")
numeric_document=$(jq -c '.version=1.0' "$recipe")
db -v pw="$password" -v manager_token="$manager_token" \
    -v reviewer_token="$reviewer_token" -v learner_token="$learner_token" \
    -v other_learner_token="$other_learner_token" -v document="$document" \
    -v race_document="$race_document" -v numeric_document="$numeric_document" \
    < tests/sql/legacy-scenario-adoption-setup.sql

dbport=$(docker port "$name" 5432/tcp | cut -d: -f2)
program_uuid=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='cks'")
manager_database="postgres://legacy_adoption_manager:$password@127.0.0.1:$dbport/postgres"
denied_database="postgres://legacy_adoption_denied:$password@127.0.0.1:$dbport/postgres"
worker_database="postgres://legacy_adoption_worker:$password@127.0.0.1:$dbport/postgres"
run_adopt() {
    local database=$1
    local token=$2
    local requested_scenario=$3
    local ttl=$4
    local file=$5
    DATABASE_URL="$database" MATRIX_SESSION_TOKEN="$token" \
        target/debug/catalog-check --scenario-adopt \
        "$program_uuid" 1.37 "$requested_scenario" "$ttl" "$file"
}
request_lab() {
    local user_id=$1
    local request_id=$2
    local requested_scenario=${3:-$scenario_id}
    login_db legacy_adoption_learner -v tenant_id="$tenant_id" \
        -v user_id="$user_id" -v request_id="$request_id" \
        -v edition_id="$edition_id" -v scenario_id="$requested_scenario" <<'SQL'
SELECT set_config('learning.tenant', :'tenant_id', false) AS tenant_setting \gset
SELECT set_config('learning.user', :'user_id', false) AS user_setting \gset
SELECT coalesce(simulation.request_lab(
 :'request_id'::uuid,:'edition_id'::uuid,:'scenario_id'::uuid
)::text,'');
SQL
}
start_practical() {
    local token=$1
    login_db legacy_adoption_learner -v token="$token" \
        -v blueprint_id="$blueprint_id" <<'SQL'
SELECT status||'|'||coalesce(attempt_id::text,'')
FROM examination.start_practical_attempt(:'token',:'blueprint_id'::uuid);
SQL
}
list_practical() {
    local token=$1
    login_db legacy_adoption_learner -v token="$token" \
        -v blueprint_id="$blueprint_id" <<'SQL'
SELECT count(*) FROM examination.list_practical_blueprints(:'token','en-US')
WHERE blueprint_id=:'blueprint_id'::uuid;
SQL
}

# Before adoption the raw operator row is public and can admit learner work.
[[ $(login_db legacy_adoption_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id' AND edition_id='$edition_id'") == 1 ]]
[[ $(request_lab "$learner_id" "$old_request") == "$old_request" ]]
practical_started=$(start_practical "$learner_token")
[[ $practical_started == created\|* ]]
practical_attempt=${practical_started#created|}
[[ -n $practical_attempt ]]
[[ $(list_practical "$learner_token") == 1 ]]

# Expected material and authority are both mandatory; every failed call leaves
# the public legacy row, its attempts, and the queue untouched.
jq '.title="Unexpected replacement recipe"' "$recipe" > "$tmp/wrong-recipe.json"
if run_adopt "$manager_database" "$manager_token" "$scenario_id" 900 "$tmp/wrong-recipe.json" \
    >"$tmp/wrong.out" 2>"$tmp/wrong.err"; then
    echo 'Legacy adoption accepted different expected recipe material.' >&2
    exit 1
fi
if run_adopt "$manager_database" "$manager_token" "$scenario_id" 899 "$recipe" \
    >"$tmp/ttl.out" 2>"$tmp/ttl.err"; then
    echo 'Legacy adoption accepted a different expected lifetime.' >&2
    exit 1
fi
if run_adopt "$denied_database" "$manager_token" "$scenario_id" 900 "$recipe" \
    >"$tmp/denied.out" 2>"$tmp/denied.err"; then
    echo 'Legacy adoption succeeded without its database grant.' >&2
    exit 1
fi
if run_adopt "$manager_database" "$learner_token" "$scenario_id" 900 "$recipe" \
    >"$tmp/learner.out" 2>"$tmp/learner.err"; then
    echo 'Legacy adoption succeeded for a non-manager identity.' >&2
    exit 1
fi
if run_adopt "$manager_database" "$manager_token" "$numeric_scenario_id" 900 "$recipe" \
    >"$tmp/numeric.out" 2>"$tmp/numeric.err"; then
    echo 'Legacy adoption accepted a non-integer stored revision through JSONB equality.' >&2
    exit 1
fi
[[ $(db -c "SELECT approved::int FROM simulation.scenario WHERE id='$scenario_id'") == 1 ]]
[[ $(db -c "SELECT approved::int FROM simulation.scenario WHERE id='$numeric_scenario_id'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE scenario_id='$scenario_id'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE scenario_id='$numeric_scenario_id'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE scenario_id='$scenario_id'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE scenario_id='$numeric_scenario_id'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM simulation.attempt WHERE id IN ('$old_request','$practical_attempt')") == 2 ]]

# Adoption owns the scenario row through commit. A learner request that reaches
# final admission while that transition is uncommitted must wait, then observe
# the withdrawn row and create no attempt from the stale public snapshot.
adoption_fifo="$tmp/adoption.fifo"
mkfifo "$adoption_fifo"
docker exec -e PGPASSWORD="$password" -e PGAPPNAME=legacy-adoption-hold \
    -i "$name" psql -h 127.0.0.1 -XqAt -v ON_ERROR_STOP=1 \
    -U legacy_adoption_manager -d postgres \
    -v manager_token="$manager_token" -v program_uuid="$program_uuid" \
    -v scenario_id="$race_scenario_id" -v document="$race_document" \
    < "$adoption_fifo" > "$tmp/adoption-hold.out" 2> "$tmp/adoption-hold.err" &
adoption_pid=$!
exec 3> "$adoption_fifo"
printf '%s\n' \
    'BEGIN;' \
    "SELECT simulation.adopt_legacy_scenario(:'manager_token',:'program_uuid'::uuid,:'scenario_id'::uuid,'1.37',900,:'document'::jsonb);" >&3
adoption_waiting=false
for ((attempt=0; attempt<100; attempt++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_stat_activity WHERE application_name='legacy-adoption-hold' AND state='idle in transaction'") == 1 ]]; then
        adoption_waiting=true
        break
    fi
    sleep 0.1
done
if [[ $adoption_waiting != true ]]; then
    echo 'Adoption transaction did not reach its uncommitted hold.' >&2
    exit 1
fi

docker exec -e PGPASSWORD="$password" -e PGAPPNAME=legacy-admission \
    -i "$name" psql -h 127.0.0.1 -XqAt -v ON_ERROR_STOP=1 \
    -U legacy_adoption_learner -d postgres \
    -v tenant_id="$tenant_id" -v user_id="$other_learner_id" \
    -v request_id="$race_request" -v edition_id="$edition_id" \
    -v scenario_id="$race_scenario_id" > "$tmp/race-admission.out" \
    2> "$tmp/race-admission.err" <<'SQL' &
SELECT set_config('learning.tenant', :'tenant_id', false) AS tenant_setting \gset
SELECT set_config('learning.user', :'user_id', false) AS user_setting \gset
SELECT coalesce(simulation.request_lab(
 :'request_id'::uuid,:'edition_id'::uuid,:'scenario_id'::uuid
)::text,'');
SQL
admission_pid=$!
admission_blocked=false
for ((attempt=0; attempt<100; attempt++)); do
    if [[ $(db -c "SELECT count(*) FROM pg_stat_activity WHERE application_name='legacy-admission' AND wait_event_type='Lock'") == 1 ]]; then
        admission_blocked=true
        break
    fi
    sleep 0.1
done
if [[ $admission_blocked != true ]]; then
    echo 'Learner admission did not wait for the adoption scenario lock.' >&2
    exit 1
fi
printf '%s\n' 'COMMIT;' '\q' >&3
exec 3>&-
wait "$adoption_pid"
wait "$admission_pid"
[[ $(tr -d '\n' < "$tmp/adoption-hold.out") == created ]]
[[ -z $(tr -d '\n' < "$tmp/race-admission.out") ]]
[[ $(db -c "SELECT count(*) FROM simulation.attempt WHERE id='$race_request'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE scenario_id='$race_scenario_id' AND legacy_was_approved") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE scenario_id='$race_scenario_id' AND state='queued' AND attempts=0") == 1 ]]

# The production CLI adopts the exact legacy row without changing its UUID or
# any learner-owned snapshots. Qualification is queued in the same commit.
run_adopt "$manager_database" "$manager_token" "$scenario_id" 900 "$recipe"
db -v document="$document" -v scenario_id="$scenario_id" \
    -v old_request="$old_request" -v practical_attempt="$practical_attempt" \
    -v blueprint_id="$blueprint_id" <<'SQL'
SELECT set_config('legacy_adoption.expected_document', :'document', false)
 AS expected_document_setting \gset
SELECT set_config('legacy_adoption.scenario_id', :'scenario_id', false)
 AS scenario_id_setting \gset
SELECT set_config('legacy_adoption.old_request', :'old_request', false)
 AS old_request_setting \gset
SELECT set_config('legacy_adoption.practical_attempt', :'practical_attempt', false)
 AS practical_attempt_setting \gset
SELECT set_config('legacy_adoption.blueprint_id', :'blueprint_id', false)
 AS blueprint_id_setting \gset
DO $assertions$
BEGIN
 ASSERT (SELECT NOT approved AND ttl_seconds=900
  AND specification=current_setting('legacy_adoption.expected_document')::jsonb
  FROM simulation.scenario
  WHERE id=current_setting('legacy_adoption.scenario_id')::uuid),
  'adoption must retain the exact scenario identity and material while hiding it';
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_author_event
  WHERE scenario_id=current_setting('legacy_adoption.scenario_id')::uuid
   AND legacy_was_approved
   AND document=current_setting('legacy_adoption.expected_document')::jsonb
   AND actor_tenant_id='8b000000-0000-4000-8000-000000000001'
   AND actor_user_id='8b000000-0000-4000-8000-000000000011')=1,
  'adoption must leave one exact immutable manager audit';
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id=current_setting('legacy_adoption.scenario_id')::uuid
   AND state='queued' AND attempts=0
   AND material_digest=simulation.scenario_material_digest(
    current_setting('legacy_adoption.scenario_id')::uuid
   ))=1,
  'adoption must enqueue the exact current revision once';
 ASSERT (SELECT count(*) FROM simulation.attempt
  WHERE id IN (current_setting('legacy_adoption.old_request')::uuid,
               current_setting('legacy_adoption.practical_attempt')::uuid)
   AND scenario_id=current_setting('legacy_adoption.scenario_id')::uuid
   AND specification=current_setting('legacy_adoption.expected_document')::jsonb)=2,
  'adoption must retain existing ordinary and practical attempt snapshots';
 ASSERT (SELECT scenario_id=current_setting('legacy_adoption.scenario_id')::uuid
   AND specification=current_setting('legacy_adoption.expected_document')::jsonb
   AND specification_hash=digest(specification::text,'sha256')
  FROM examination.practical_blueprint
  WHERE id=current_setting('legacy_adoption.blueprint_id')::uuid),
  'adoption must retain the published blueprint pin';
END
$assertions$;
SQL
[[ $(login_db legacy_adoption_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id'") == 0 ]]
[[ $(request_lab "$learner_id" "$old_request") == "$old_request" ]]
[[ -z $(request_lab "$other_learner_id" "$barred_request") ]]
[[ $(start_practical "$learner_token") == "replayed|$practical_attempt" ]]
[[ $(start_practical "$other_learner_token") == 'not_found|' ]]
[[ $(list_practical "$learner_token") == 1 ]]
[[ $(list_practical "$other_learner_token") == 0 ]]

# Real provider qualification records the five binary-integrity cases, but a
# separate human review remains necessary before new learner admission.
unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
DATABASE_URL="$worker_database" target/debug/lab-worker --qualify-scenario "$scenario_id"
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_event WHERE scenario_id='$scenario_id' AND report->>'case_count'='5'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE scenario_id='$scenario_id' AND state='completed' AND finishing_xid IS NULL") == 1 ]]
[[ $(db -c "SELECT approved::int FROM simulation.scenario WHERE id='$scenario_id'") == 0 ]]
[[ $(login_db legacy_adoption_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id'") == 0 ]]

approval=$(login_db legacy_adoption_reviewer \
    -v reviewer_token="$reviewer_token" -v scenario_id="$scenario_id" <<'SQL'
SELECT digest FROM simulation.reviewer_scenario(
 :'reviewer_token',:'scenario_id'::uuid
) \gset
SELECT simulation.approve_browser_scenario(
 :'reviewer_token',:'scenario_id'::uuid,:'digest',
 'Independent review of the adopted defensive integrity recipe.'
);
SQL
)
[[ $approval == created ]]
[[ $(login_db legacy_adoption_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE id='$scenario_id' AND edition_id='$edition_id'") == 1 ]]
[[ $(request_lab "$other_learner_id" "$barred_request") == "$barred_request" ]]
[[ $(list_practical "$other_learner_token") == 1 ]]

# Exact CLI replay after qualification and review is audit-only: it must not
# demote the scenario, enqueue new work, or disturb retained learner history.
run_adopt "$manager_database" "$manager_token" "$scenario_id" 900 "$recipe"
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE scenario_id='$scenario_id'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_event WHERE scenario_id='$scenario_id'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE scenario_id='$scenario_id' AND state='completed'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_review_event WHERE scenario_id='$scenario_id'") == 1 ]]
[[ $(db -c "SELECT approved::int FROM simulation.scenario WHERE id='$scenario_id'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM simulation.attempt WHERE id IN ('$old_request','$practical_attempt','$barred_request')") == 3 ]]

echo 'Legacy scenario adoption, lock fencing, qualification, review and replay passed.'

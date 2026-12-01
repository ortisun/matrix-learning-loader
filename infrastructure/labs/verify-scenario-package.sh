#!/usr/bin/env bash
# Verify the versioned CKS scenario package through restricted CLI and worker roles.
set -euo pipefail
cd "$(dirname "$0")/../.."

postgres_image=${1:-matrix-learning-postgres:17.12}
pinned_lab_image='alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf'
package='content/programs/cncf/cks/scenario-package.json'
tmp=$(mktemp -d)
name="matrix-scenario-package-$(uuidgen | tr '[:upper:]' '[:lower:]')"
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
command -v node >/dev/null
[[ -f $package ]]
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
    echo 'PostgreSQL did not become ready for the scenario package test.' >&2
    exit 1
fi
for migration in migrations/*.sql; do db < "$migration"; done
db -v pw="$password" -v manager_token="$manager_token" \
    -v reviewer_token="$reviewer_token" -v learner_token="$learner_token" \
    < tests/sql/scenario-package-setup.sql

dbport=$(docker port "$name" 5432/tcp | cut -d: -f2)
program_uuid=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='cks'")
importer_database="postgres://scenario_package_importer:$password@127.0.0.1:$dbport/postgres"
denied_database="postgres://scenario_package_denied:$password@127.0.0.1:$dbport/postgres"
worker_database="postgres://scenario_package_worker:$password@127.0.0.1:$dbport/postgres"
run_import() {
    local database=$1
    local token=$2
    local manifest=$3
    DATABASE_URL="$database" MATRIX_SESSION_TOKEN="$token" \
        target/debug/catalog-check --scenario-package "$program_uuid" "$manifest"
}
stable_scenario_id() {
    node - "$program_uuid" "$1" "$2" <<'JS'
const {createHash} = require('node:crypto');
const [program, scenario, version] = process.argv.slice(2);
const hash = createHash('sha256');
hash.update('matrix-learning-loader/scenario-package-id/v1');
for (const field of [program, '1.37', 'setup-5', scenario, version]) {
  const bytes = Buffer.from(field, 'utf8');
  const length = Buffer.alloc(4);
  length.writeUInt32BE(bytes.length);
  hash.update(length);
  hash.update(bytes);
}
const id = hash.digest().subarray(0, 16);
id[6] = (id[6] & 0x0f) | 0x80;
id[8] = (id[8] & 0x3f) | 0x80;
const hex = id.toString('hex');
process.stdout.write(`${hex.slice(0,8)}-${hex.slice(8,12)}-${hex.slice(12,16)}-${hex.slice(16,20)}-${hex.slice(20)}`);
JS
}

# The checked-in package is the sole initial import source.
run_import "$importer_database" "$manager_token" "$package"
binary_document=$(jq -c . content/programs/cncf/cks/labs/binary-integrity.json)
troubleshooting_document=$(jq -c . content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json)
db -v binary_document="$binary_document" \
   -v troubleshooting_document="$troubleshooting_document" <<'SQL'
SELECT set_config('scenario_package.binary_document', :'binary_document', false)
 AS binary_document_setting \gset
SELECT set_config('scenario_package.troubleshooting_document', :'troubleshooting_document', false)
 AS troubleshooting_document_setting \gset
DO $assertions$
BEGIN
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_author_event
  WHERE program_id='cks' AND curriculum_version='1.37')=2;
 ASSERT (SELECT count(*) FROM simulation.scenario
  WHERE program_id='cks' AND curriculum_version='1.37'
   AND objective_id='setup-5' AND ttl_seconds=900 AND NOT approved)=2;
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_author_event
  WHERE program_id='cks' AND curriculum_version='1.37'
   AND actor_tenant_id='8a000000-0000-4000-8000-000000000001'
   AND actor_user_id='8a000000-0000-4000-8000-000000000011')=2;
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_job AS job
  JOIN simulation.browser_scenario_author_event AS event USING(scenario_id)
  WHERE event.program_id='cks' AND job.state='queued' AND job.attempts=0
   AND job.material_digest=simulation.scenario_material_digest(job.scenario_id))=2;
 ASSERT (SELECT specification=current_setting('scenario_package.binary_document')::jsonb FROM simulation.scenario
  WHERE specification->>'id'='binary-integrity');
 ASSERT (SELECT specification=current_setting('scenario_package.troubleshooting_document')::jsonb FROM simulation.scenario
  WHERE specification->>'id'='staging-integrity-troubleshooting');
END
$assertions$;
SQL
[[ $(login_db scenario_package_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE edition_id='8a000000-0000-4000-8000-000000000021'") == 0 ]]

# Exact package replay is idempotent. Both the database grant and the manager
# identity are independently necessary, and failed attempts leave no rows.
run_import "$importer_database" "$manager_token" "$package"
if run_import "$denied_database" "$manager_token" "$package" >"$tmp/denied.out" 2>"$tmp/denied.err"; then
    echo 'Scenario package import succeeded without its database grant.' >&2
    exit 1
fi
if run_import "$importer_database" "$learner_token" "$package" >"$tmp/learner.out" 2>"$tmp/learner.err"; then
    echo 'Scenario package import succeeded for a non-manager identity.' >&2
    exit 1
fi
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE program_id='cks'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job") == 2 ]]

# Derive ordering with the same version-8 identity contract as the importer.
# A legitimate first revision must roll back when a later stable revision UUID
# conflicts. A missing second file is also rejected before any partial commit.
mkdir -p "$tmp/conflict/labs" "$tmp/missing/labs"
binary_v1_id=$(stable_scenario_id binary-integrity 1)
troubleshooting_v1_id=$(stable_scenario_id staging-integrity-troubleshooting 1)
[[ $(db -c "SELECT count(*) FROM simulation.scenario WHERE (specification->>'id'='binary-integrity' AND id='$binary_v1_id') OR (specification->>'id'='staging-integrity-troubleshooting' AND id='$troubleshooting_v1_id')") == 2 ]]
if [[ $binary_v1_id > $troubleshooting_v1_id ]]; then
    conflict_source=content/programs/cncf/cks/labs/binary-integrity.json
    conflict_id=$binary_v1_id
    legitimate_code=staging-integrity-troubleshooting
    legitimate_source=content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json
else
    conflict_source=content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json
    conflict_id=$troubleshooting_v1_id
    legitimate_code=binary-integrity
    legitimate_source=content/programs/cncf/cks/labs/binary-integrity.json
fi
legitimate_revision=
for revision in {2..64}; do
    candidate_id=$(stable_scenario_id "$legitimate_code" "$revision")
    if [[ $candidate_id < $conflict_id ]]; then
        legitimate_revision=$revision
        break
    fi
done
if [[ -z $legitimate_revision ]]; then
    echo 'Could not derive a legitimate revision ordered before the conflict.' >&2
    exit 1
fi
jq --argjson revision "$legitimate_revision" \
    '.version=$revision | .title="Legitimate transaction sentinel"' \
    "$legitimate_source" > "$tmp/conflict/labs/legitimate.json"
jq '.title="Conflicting stable revision sentinel"' \
    "$conflict_source" > "$tmp/conflict/labs/conflict.json"
cp "$tmp/conflict/labs/legitimate.json" "$tmp/missing/labs/legitimate.json"
jq -n '{format_version:1,curriculum_version:"1.37",scenarios:[
    {file:"labs/legitimate.json",ttl_seconds:900},
    {file:"labs/conflict.json",ttl_seconds:900}
  ]}' > "$tmp/conflict/scenario-package.json"
jq -n '{format_version:1,curriculum_version:"1.37",scenarios:[
    {file:"labs/legitimate.json",ttl_seconds:900},
    {file:"labs/does-not-exist.json",ttl_seconds:900}
  ]}' > "$tmp/missing/scenario-package.json"
if run_import "$importer_database" "$manager_token" "$tmp/conflict/scenario-package.json" \
    >"$tmp/conflict.out" 2>"$tmp/conflict.err"; then
    echo 'Conflicting scenario package unexpectedly committed.' >&2
    exit 1
fi
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE program_id='cks'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE program_id='cks' AND scenario_code='$legitimate_code' AND revision=$legitimate_revision") == 0 ]]
if run_import "$importer_database" "$manager_token" "$tmp/missing/scenario-package.json" \
    >"$tmp/missing.out" 2>"$tmp/missing.err"; then
    echo 'Scenario package with a missing member unexpectedly committed.' >&2
    exit 1
fi
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE program_id='cks'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job") == 2 ]]

# Real provider qualification alone does not publish learner labs.
binary_id=$(db -c "SELECT id FROM simulation.scenario WHERE specification->>'id'='binary-integrity'")
troubleshooting_id=$(db -c "SELECT id FROM simulation.scenario WHERE specification->>'id'='staging-integrity-troubleshooting'")
unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
DATABASE_URL="$worker_database" target/debug/lab-worker --qualify-scenario "$binary_id"
DATABASE_URL="$worker_database" target/debug/lab-worker --qualify-scenario "$troubleshooting_id"
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_event") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_event AS event JOIN simulation.scenario AS scenario ON scenario.id=event.scenario_id WHERE (scenario.specification->>'id'='binary-integrity' AND event.report->>'case_count'='5') OR (scenario.specification->>'id'='staging-integrity-troubleshooting' AND event.report->>'case_count'='10')") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE state='completed' AND finishing_xid IS NULL") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.scenario WHERE id IN ('$binary_id','$troubleshooting_id') AND approved") == 0 ]]
[[ $(login_db scenario_package_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE edition_id='8a000000-0000-4000-8000-000000000021'") == 0 ]]

# Re-importing the exact package after qualification preserves its evidence and
# completed jobs; author replay must not enqueue or republish either scenario.
run_import "$importer_database" "$manager_token" "$package"
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_author_event WHERE program_id='cks'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_event") == 2 ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_job WHERE state='completed' AND finishing_xid IS NULL") == 2 ]]

approve_scenario() {
    local scenario_id=$1
    local rationale=$2
    login_db scenario_package_reviewer \
        -v reviewer_token="$reviewer_token" -v scenario_id="$scenario_id" \
        -v rationale="$rationale" <<'SQL'
SELECT digest FROM simulation.reviewer_scenario(
 :'reviewer_token',:'scenario_id'::uuid
) \gset
SELECT simulation.approve_browser_scenario(
 :'reviewer_token',:'scenario_id'::uuid,:'digest',:'rationale'
);
SQL
}
[[ $(approve_scenario "$binary_id" 'Independent review of the binary integrity recipe.') == created ]]
[[ $(login_db scenario_package_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE edition_id='8a000000-0000-4000-8000-000000000021' AND id IN ('$binary_id','$troubleshooting_id')") == 1 ]]
[[ $(approve_scenario "$troubleshooting_id" 'Independent review of both passive troubleshooting variants.') == created ]]
[[ $(login_db scenario_package_learner -c "SELECT count(*) FROM simulation.lesson_lab WHERE edition_id='8a000000-0000-4000-8000-000000000021' AND id IN ('$binary_id','$troubleshooting_id')") == 2 ]]

echo 'Scenario package import, qualification, independent review and learner projection passed.'

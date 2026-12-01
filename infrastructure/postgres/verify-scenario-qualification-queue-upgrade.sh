#!/usr/bin/env bash
# Verify selective 0078 -> 0079 queue backfill and legacy worker grant removal.
set -euo pipefail
cd "$(dirname "$0")/../.."

image=${1:-matrix-learning-postgres:17.12}
name="matrix-qualification-queue-$(uuidgen | tr '[:upper:]' '[:lower:]')"
queue_tmp=$(mktemp -d)
worker_pid=
cleanup() {
    if [[ -n $worker_pid ]]; then
        kill "$worker_pid" >/dev/null 2>&1 || true
        wait "$worker_pid" >/dev/null 2>&1 || true
    fi
    docker container rm --force --volumes "$name" >/dev/null 2>&1 || true
    rm -rf "$queue_tmp"
}
trap cleanup EXIT

docker run -d --network none --name "$name" \
    -e POSTGRES_PASSWORD="$(uuidgen)" "$image" >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
worker_db() {
    docker exec -e PGPASSWORD=synthetic-upgrade-only -i "$name" \
        psql -h 127.0.0.1 -XqAt -v ON_ERROR_STOP=1 \
        -U qualification_queue_legacy -d postgres "$@"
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
    echo 'PostgreSQL did not become ready for the qualification queue upgrade test.' >&2
    exit 1
fi

for migration in migrations/*.sql; do
    [[ $migration < migrations/0078_scenario_qualification.sql ]] || break
    db < "$migration"
done
db < tests/sql/scenario-qualification-preupgrade.sql
db < migrations/0078_scenario_qualification.sql
db <<'SQL'
CREATE ROLE qualification_queue_legacy LOGIN PASSWORD 'synthetic-upgrade-only';
GRANT USAGE ON SCHEMA simulation TO qualification_queue_legacy;
GRANT EXECUTE ON FUNCTION simulation.scenario_qualification_input(uuid),
 simulation.record_scenario_qualification(uuid,text,jsonb)
TO qualification_queue_legacy;

DO $fixture$
DECLARE
 program_uuid uuid;
 pending uuid:='78000000-0000-4000-8000-000000000034';
 passed uuid:='78000000-0000-4000-8000-000000000035';
 source_document jsonb;
 pending_document jsonb;
 passed_document jsonb;
 passed_digest text;
 passed_report jsonb;
BEGIN
 SELECT public_id INTO STRICT program_uuid
 FROM catalog.program WHERE program_id='qualification-upgrade';
 SELECT specification INTO STRICT source_document FROM simulation.scenario
 WHERE id='78000000-0000-4000-8000-000000000031';
 pending_document:=jsonb_set(
  jsonb_set(source_document,'{id}','"queue-backfill-pending"'),
  '{title}','"Queue backfill pending passive artifact"'
 );
 passed_document:=jsonb_set(
  jsonb_set(source_document,'{id}','"queue-backfill-passed"'),
  '{title}','"Queue backfill passed passive artifact"'
 );
 ASSERT simulation.author_store_scenario(
  repeat('81',32),program_uuid,pending,'1','verify-integrity',3600,pending_document
 )='created';
 ASSERT simulation.author_store_scenario(
  repeat('81',32),program_uuid,passed,'1','verify-integrity',3600,passed_document
 )='created';
 passed_digest:=simulation.scenario_material_digest(passed);
 passed_report:=jsonb_build_object(
  'contract','container-artifact-integrity/v1','evaluator','artifact-integrity/1',
  'scenario',passed_document->>'id','version',1,
  'scenario_fingerprint',encode(
   public.digest(convert_to(passed_document::text,'UTF8'),'sha256'),'hex'
  ),
  'image','alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf',
  'case_count',5,'maximum',100,
  'variants',jsonb_build_array(jsonb_build_object(
   'id','default',
   'seeds','["11111111-1111-4111-8111-111111111111",
             "22222222-2222-4222-8222-222222222222",
             "33333333-3333-4333-8333-333333333333",
             "44444444-4444-4444-8444-444444444444",
             "55555555-5555-4555-8555-555555555555"]'::jsonb,
   'initial_score',0,'incorrect_score',0,'partial_score',70,
   'reference_score',100,'alternative_score',100,
   'isolation_verified',true,'trusted_input_protected',true,
   'resource_limits_verified',true,'cleanup_verified',true
  ))
 );
 ASSERT simulation.record_scenario_qualification(
  passed,passed_digest,passed_report
 )='created';

 -- Cancel an active legacy hold before queue migration. The hold audit remains,
 -- but it is no longer input-eligible and must not be backfilled.
 UPDATE simulation.scenario SET approved=false
 WHERE id='78000000-0000-4000-8000-000000000033';
END
$fixture$;
SQL
db < migrations/0079_scenario_qualification_queue.sql

# Simulate a deployment which accidentally retained the old raw recorder grant.
# Session authorization (not SET ROLE) makes session_user the non-owner login,
# so a valid report still lacks the queue transaction marker and must fail.
bypass_digest=$(db -c "SELECT simulation.scenario_material_digest('78000000-0000-4000-8000-000000000034')")
bypass_report=$(db <<'SQL'
SELECT jsonb_build_object(
 'contract','container-artifact-integrity/v1','evaluator','artifact-integrity/1',
 'scenario',specification->>'id','version',(specification->>'version')::integer,
 'scenario_fingerprint',encode(
  public.digest(convert_to(specification::text,'UTF8'),'sha256'),'hex'
 ),
 'image','alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf',
 'case_count',5,'maximum',100,
 'variants',jsonb_build_array(jsonb_build_object(
  'id','default',
  'seeds','["11111111-1111-4111-8111-111111111111",
            "22222222-2222-4222-8222-222222222222",
            "33333333-3333-4333-8333-333333333333",
            "44444444-4444-4444-8444-444444444444",
            "55555555-5555-4555-8555-555555555555"]'::jsonb,
  'initial_score',0,'incorrect_score',0,'partial_score',70,
  'reference_score',100,'alternative_score',100,
  'isolation_verified',true,'trusted_input_protected',true,
  'resource_limits_verified',true,'cleanup_verified',true
 ))
)
FROM simulation.scenario
WHERE id='78000000-0000-4000-8000-000000000034';
SQL
)
db -c "GRANT EXECUTE ON FUNCTION simulation.record_scenario_qualification(uuid,text,jsonb) TO qualification_queue_legacy"
[[ $(db -c "SELECT has_column_privilege('qualification_queue_legacy','simulation.browser_scenario_qualification_job','finishing_xid','UPDATE')") == f ]]
if bypass_error=$(db -v bypass_digest="$bypass_digest" -v bypass_report="$bypass_report" 2>&1 <<'SQL'
\set VERBOSITY verbose
SET SESSION AUTHORIZATION qualification_queue_legacy;
SELECT simulation.record_scenario_qualification(
 '78000000-0000-4000-8000-000000000034',
 :'bypass_digest',:'bypass_report'::jsonb
);
SQL
); then
    echo 'Legacy raw recorder bypass unexpectedly succeeded.' >&2
    exit 1
fi
[[ $bypass_error == *23514*scenario_qualification_queue_lease* ]]
db <<'SQL'
DO $fenced$
BEGIN
 ASSERT NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_event
  WHERE scenario_id='78000000-0000-4000-8000-000000000034'
 );
 ASSERT NOT (SELECT approved FROM simulation.scenario
  WHERE id='78000000-0000-4000-8000-000000000034');
 ASSERT (SELECT state='queued' AND attempts=0 AND finishing_xid IS NULL
  FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id='78000000-0000-4000-8000-000000000034'),
  'rejected raw completion must not publish or mutate queued work';
END
$fenced$;
REVOKE EXECUTE ON FUNCTION simulation.record_scenario_qualification(uuid,text,jsonb)
FROM qualification_queue_legacy;
SQL

# Keep one claim transaction open through a FIFO. The second connection must
# skip that locked job, while an exact request for it must return immediately.
mkfifo "$queue_tmp/first-worker.in"
db < "$queue_tmp/first-worker.in" > "$queue_tmp/first-worker.out" &
worker_pid=$!
exec 9>"$queue_tmp/first-worker.in"
printf '%s\n' \
    'BEGIN;' \
    "SELECT 'FIRST|'||scenario_id::text||'|'||lease_token::text FROM simulation.claim_scenario_qualification('78000000-0000-4000-8000-000000000031');" \
    '\echo FIRST_READY' >&9
first_ready=false
for ((attempt=0; attempt<40; attempt++)); do
    if rg -q '^FIRST_READY$' "$queue_tmp/first-worker.out" 2>/dev/null; then
        first_ready=true
        break
    fi
    sleep 0.1
done
if [[ $first_ready != true ]]; then
    echo 'First qualification worker did not acquire its lease.' >&2
    exit 1
fi
first_claim=$(rg '^FIRST\|' "$queue_tmp/first-worker.out")
second_claim=$(db <<'SQL'
BEGIN;
SET LOCAL statement_timeout='2s';
SELECT 'SECOND|'||scenario_id::text||'|'||lease_token::text
FROM simulation.claim_scenario_qualification(NULL);
ROLLBACK;
SQL
)
same_claim=$(db <<'SQL'
BEGIN;
SET LOCAL statement_timeout='2s';
SELECT scenario_id FROM simulation.claim_scenario_qualification(
 '78000000-0000-4000-8000-000000000031'
);
ROLLBACK;
SQL
)
IFS='|' read -r first_label first_id first_token <<< "$first_claim"
IFS='|' read -r second_label second_id second_token <<< "$second_claim"
[[ $first_label == FIRST && $second_label == SECOND ]]
[[ $first_id == 78000000-0000-4000-8000-000000000031 ]]
[[ $second_id == 78000000-0000-4000-8000-000000000034 ]]
[[ -n $first_token && -n $second_token && $first_token != "$second_token" ]]
[[ -z $same_claim ]]
printf '%s\n' 'ROLLBACK;' '\q' >&9
exec 9>&-
wait "$worker_pid"
worker_pid=

db <<'SQL'
DO $assertions$
BEGIN
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_job)=2;
 ASSERT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id='78000000-0000-4000-8000-000000000031'
   AND state='queued' AND attempts=0
 ), 'active legacy holds must be backfilled';
 ASSERT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id='78000000-0000-4000-8000-000000000034'
   AND state='queued' AND attempts=0
 ), 'unqualified drafts must be backfilled';
 ASSERT NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id IN (
   '78000000-0000-4000-8000-000000000032',
   '78000000-0000-4000-8000-000000000033',
   '78000000-0000-4000-8000-000000000035'
  )
 ), 'withdrawn, cancelled and already-qualified revisions must stay out of the queue';
 ASSERT NOT has_function_privilege(
  'qualification_queue_legacy','simulation.scenario_qualification_input(uuid)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'qualification_queue_legacy',
  'simulation.record_scenario_qualification(uuid,text,jsonb)','EXECUTE'
 ), '0079 must revoke the raw recorder from every legacy worker grantee';
 ASSERT NOT has_table_privilege(
  'qualification_queue_legacy','simulation.browser_scenario_qualification_job',
  'SELECT,INSERT,UPDATE,DELETE'
 );
END
$assertions$;
SQL

# Exercise the fenced path through a real non-owner login. claim() establishes
# the lease and finish() sets the private transaction marker before recording.
db -c "GRANT EXECUTE ON FUNCTION simulation.claim_scenario_qualification(uuid), simulation.finish_scenario_qualification(uuid,uuid,jsonb), simulation.fail_scenario_qualification(uuid,uuid,text) TO qualification_queue_legacy"
worker_lease=$(worker_db -c "SELECT lease_token FROM simulation.claim_scenario_qualification('78000000-0000-4000-8000-000000000034')")
[[ -n $worker_lease ]]
worker_finish=$(worker_db -v worker_lease="$worker_lease" -v worker_report="$bypass_report" <<'SQL'
SELECT simulation.finish_scenario_qualification(
 '78000000-0000-4000-8000-000000000034',
 :'worker_lease',:'worker_report'::jsonb
);
SQL
)
[[ $worker_finish == completed ]]
[[ $(db -c "SELECT state='completed' AND finishing_xid IS NULL FROM simulation.browser_scenario_qualification_job WHERE scenario_id='78000000-0000-4000-8000-000000000034'") == t ]]
[[ $(db -c "SELECT count(*) FROM simulation.browser_scenario_qualification_event WHERE scenario_id='78000000-0000-4000-8000-000000000034'") == 1 ]]

echo 'Scenario qualification queue upgrade backfilled only eligible work and revoked legacy raw access.'

#!/usr/bin/env bash
# Exercise both commit orders and an actual worker's capture eligibility.
set -euo pipefail
cd "$(dirname "$0")/../.."
unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
umask 077

new_id() { uuidgen | tr '[:upper:]' '[:lower:]'; }
database="matrix-terminal-seal-$(new_id)"
scratch=$(mktemp -d)
password=$(openssl rand -hex 24)
worker_attempt=$(new_id)
submit_first=$(new_id)
input_first=$(new_id)
tenant=$(new_id)
learner=$(new_id)
broker_host=$(new_id)
worker_runtime_created=false

cleanup() {
    { exec 3>&-; } 2>/dev/null || true
    local child
    for child in $(jobs -pr); do
        kill "$child" 2>/dev/null || true
        wait "$child" 2>/dev/null || true
    done
    if [[ $worker_runtime_created == true ]]; then
        target/debug/learning-lab destroy "$worker_attempt" >/dev/null 2>&1 || true
    fi
    docker rm -fv "$database" >/dev/null 2>&1 || true
    rm -rf "$scratch"
}
trap cleanup EXIT

db() {
    docker exec -i "$database" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"
}
wait_until() {
    local description=$1 query=$2 i
    for ((i=0; i<160; i++)); do
        if [[ $(db -c "$query" 2>/dev/null || true) == t ]]; then return; fi
        sleep .05
    done
    printf 'Timed out waiting for %s.\n' "$description" >&2
    return 1
}
session() {
    local label=$1 output=$2
    docker exec -i -e "PGAPPNAME=$label" -e 'PGOPTIONS=-c statement_timeout=8000' "$database" \
        psql -XqAt -v ON_ERROR_STOP=1 -U postgres > "$output" 2> "$output.stderr"
}
assert_waiting() {
    wait_until 'the exact competing row lock' "
        SELECT EXISTS (
            SELECT FROM pg_stat_activity waiting
            JOIN pg_stat_activity holding ON holding.pid=ANY(pg_blocking_pids(waiting.pid))
            WHERE waiting.application_name='terminal-seal-contender'
              AND holding.application_name='terminal-seal-holder'
              AND waiting.wait_event_type='Lock'
        )"
}
submission() {
    printf "SET LOCAL ROLE terminal_race_web;\nSET LOCAL \"learning.tenant\"='%s';\nSET LOCAL \"learning.user\"='%s';\nSELECT simulation.submit_lab('%s');\n" \
        "$tenant" "$learner" "$1"
}
admission() {
    printf "SET LOCAL ROLE terminal_race_broker;\nSELECT count(*) FROM simulation.admit_terminal_io('%s','%s','%s');\n" \
        "$1" "$2" "$broker_host"
}
race() {
    local race_name=$1 holder=$2 contender=$3 first_expected=$4 second_expected=$5
    local pipe="$scratch/$race_name.in" holder_pid contender_pid
    mkfifo "$pipe"
    session terminal-seal-holder "$scratch/$race_name.held" < "$pipe" &
    holder_pid=$!
    exec 3>"$pipe"
    printf 'BEGIN;\n%s\n' "$holder" >&3
    wait_until 'the holder transaction after staging its operation' "
        SELECT EXISTS (
            SELECT FROM pg_stat_activity session
            JOIN pg_locks lock ON lock.pid=session.pid
            WHERE session.application_name='terminal-seal-holder'
              AND session.state='idle in transaction'
              AND lock.relation='simulation.attempt'::regclass
              AND lock.mode='RowExclusiveLock' AND lock.granted
        )"
    printf 'BEGIN;\n%s\nCOMMIT;\n' "$contender" |
        session terminal-seal-contender "$scratch/$race_name.waiting" 3>&- &
    contender_pid=$!
    assert_waiting
    printf 'COMMIT;\n' >&3
    exec 3>&-
    if ! wait "$holder_pid" || ! wait "$contender_pid"; then
        cat "$scratch/$race_name.held.stderr" "$scratch/$race_name.waiting.stderr" >&2
        return 1
    fi
    [[ $(cat "$scratch/$race_name.held") == "$first_expected" ]]
    [[ $(cat "$scratch/$race_name.waiting") == "$second_expected" ]]
}

cargo build --locked -p lab-worker -p learning-lab
docker run -d --name "$database" -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD="$password" matrix-learning-postgres:17.12 >/dev/null
wait_until 'PostgreSQL with pgcrypto' "SELECT EXISTS (SELECT FROM pg_extension WHERE extname='pgcrypto')"
for migration in migrations/*.sql; do
    [[ $migration == migrations/0053_terminal_submission_gate.sql ]] && break
    db < "$migration"
done
scenario=$(jq -c . content/programs/cncf/cks/labs/binary-integrity.json)
first_connection=$(new_id)
second_connection=$(new_id)
db -v tenant="$tenant" -v learner="$learner" -v host="$broker_host" \
    -v submit_first="$submit_first" -v input_first="$input_first" \
    -v first_connection="$first_connection" -v second_connection="$second_connection" \
    -v scenario="$scenario" -v password="$password" <<'SQL'
INSERT INTO identity.membership VALUES (:'tenant', :'learner');
INSERT INTO identity.session
VALUES (digest('terminal seal race fixture','sha256'), :'tenant', :'learner', now()+interval '5 minutes', NULL);
INSERT INTO catalog.program(program_id,name,listed)
VALUES ('terminal-seal-fixture','Synthetic terminal seal fixture',false);
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES ('terminal-seal-fixture','1','{"program":"terminal-seal-fixture","version":"1","domains":[{"id":"seal","objectives":[{"id":"seal","competency":"Freeze work before evaluation"}]}]}');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
VALUES ('terminal-seal-fixture','1','seal','seal',1,'en-US','Terminal seal fixture','Synthetic fixture.',
        ARRAY['https://example.test/']);
INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
VALUES ('terminal-seal-fixture','1','seal',:'scenario',180,true);
INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
SELECT candidate.attempt, :'tenant', :'learner', l.edition_id, s.id, s.specification, 'ready', now()+interval '5 minutes'
FROM simulation.scenario s JOIN content.lesson l USING(program_id,curriculum_version,objective_id)
CROSS JOIN (VALUES (:'submit_first'::uuid),(:'input_first'::uuid)) candidate(attempt)
WHERE s.program_id='terminal-seal-fixture';
INSERT INTO simulation.terminal_profile
SELECT DISTINCT digest(specification::text,'sha256') FROM simulation.attempt;
INSERT INTO simulation.terminal_runtime
SELECT id, gen_random_uuid(), digest(specification::text,'sha256'), :'host',
       encode(digest(id::text,'sha256'),'hex') FROM simulation.attempt;
INSERT INTO simulation.terminal_lease
SELECT attempt_id, generation, digest('terminal seal race fixture','sha256'),
       CASE WHEN attempt_id=:'submit_first' THEN :'first_connection'::uuid ELSE :'second_connection'::uuid END,
       now()+interval '2 minutes'
FROM simulation.terminal_runtime;
CREATE ROLE terminal_race_web;
CREATE ROLE terminal_race_broker;
CREATE ROLE terminal_race_worker LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA simulation TO terminal_race_web,terminal_race_broker,terminal_race_worker;
GRANT EXECUTE ON FUNCTION simulation.submit_lab(uuid) TO terminal_race_web;
GRANT SELECT ON simulation.attempt TO terminal_race_worker;
GRANT UPDATE(state,result,cleaned_at,next_try,retries) ON simulation.attempt TO terminal_race_worker;
GRANT SELECT,INSERT ON simulation.submission TO terminal_race_worker;
SQL

for migration in migrations/*.sql; do
    if [[ $migration < migrations/0053_terminal_submission_gate.sql ]]; then continue; fi
    db < "$migration"
done
db -c 'GRANT EXECUTE ON FUNCTION simulation.admit_terminal_io(uuid,uuid,uuid) TO terminal_race_broker'
[[ $(db -c 'SELECT count(*) FROM simulation.attempt WHERE terminal_io_until IS NULL') == 2 ]]
race submit-first "$(submission "$submit_first")" "$(admission "$submit_first" "$first_connection")" t 0
race input-first "$(admission "$input_first" "$second_connection")" "$(submission "$input_first")" 1 t
[[ $(db -c "SELECT count(*)=2 AND count(*) FILTER (WHERE terminal_io_until IS NOT NULL AND id='$input_first')=1
    FROM simulation.attempt WHERE state='capturing'") == t ]]
[[ $(db -c 'SELECT count(*) FROM simulation.terminal_lease') == 0 ]]
echo 'Both commit orders rejected new I/O after submission and preserved only the admitted window.'

db -c 'DELETE FROM simulation.attempt'
queue_worker_attempt() {
    db -v attempt="$worker_attempt" -v tenant="$tenant" -v learner="$learner" <<'SQL'
INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at)
SELECT :'attempt', :'tenant', :'learner', l.edition_id, s.id, s.specification, now()+interval '3 minutes'
FROM simulation.scenario s JOIN content.lesson l USING(program_id,curriculum_version,objective_id)
WHERE s.program_id='terminal-seal-fixture';
SQL
}
dbport=$(docker inspect -f '{{(index (index .NetworkSettings.Ports "5432/tcp") 0).HostPort}}' "$database")
worker_tick() {
    LAB_TERMINAL_REGISTRATION_ENABLED=false DATABASE_URL="postgres://terminal_race_worker:$password@127.0.0.1:$dbport/postgres" \
        target/debug/lab-worker --once
}
worker_runtime_created=true
queue_worker_attempt
worker_tick
[[ $(db -c "SELECT state FROM simulation.attempt WHERE id='$worker_attempt'") == ready ]]
db -c "UPDATE simulation.attempt SET state='capturing',submission_requested_at=clock_timestamp(),
        terminal_io_until=clock_timestamp()+interval '30 seconds' WHERE id='$worker_attempt'"
checkpoint=$(db -c "SELECT state||'|'||retries||'|'||next_try FROM simulation.attempt WHERE id='$worker_attempt'")
worker_tick
[[ $(db -c "SELECT state||'|'||retries||'|'||next_try FROM simulation.attempt WHERE id='$worker_attempt'") == "$checkpoint" ]]
[[ $(docker inspect -f '{{.State.Paused}}' "matrix-lab-$worker_attempt") == false ]]
[[ $(db -c 'SELECT count(*) FROM simulation.submission') == 0 ]]
db -c "UPDATE simulation.attempt SET terminal_io_until=clock_timestamp()+interval '500 milliseconds'
       WHERE id='$worker_attempt'"
wait_until 'the durable worker window deadline' "SELECT terminal_io_until<=clock_timestamp() FROM simulation.attempt WHERE id='$worker_attempt'"
worker_tick
[[ $(docker inspect -f '{{.State.Paused}}' "matrix-lab-$worker_attempt") == true ]]
[[ $(db -c "SELECT a.state='assessing' AND s.sealed_at>=a.terminal_io_until
           FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
           WHERE a.id='$worker_attempt'") == t ]]
worker_tick
[[ $(db -c "SELECT state='completed' AND result->>'score'='0' FROM simulation.attempt WHERE id='$worker_attempt'") == t ]]
worker_tick
[[ $(db -c "SELECT cleaned_at IS NOT NULL FROM simulation.attempt WHERE id='$worker_attempt'") == t ]]
[[ -z $(docker ps -aq --filter "name=^/matrix-lab-$worker_attempt$") ]]
echo 'The worker waited without a retry, then paused, captured, graded and removed the isolated runtime.'

worker_attempt=$(new_id)
queue_worker_attempt
worker_tick
[[ $(db -c "SELECT state FROM simulation.attempt WHERE id='$worker_attempt'") == ready ]]
db -c "UPDATE simulation.attempt SET state='capturing',submission_requested_at=clock_timestamp(),
        expires_at=clock_timestamp()-interval '1 second',
        terminal_io_until=clock_timestamp()+interval '30 seconds' WHERE id='$worker_attempt'"
worker_tick
[[ $(db -c "SELECT state='expired' AND cleaned_at IS NOT NULL AND terminal_io_until>clock_timestamp()
           AND NOT EXISTS(SELECT FROM simulation.submission WHERE attempt_id=a.id)
           FROM simulation.attempt a WHERE id='$worker_attempt'") == t ]]
[[ -z $(docker ps -aq --filter "name=^/matrix-lab-$worker_attempt$") ]]
echo 'An already expired attempt was removed without a snapshot even with a future test deadline.'

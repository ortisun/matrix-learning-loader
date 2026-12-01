#!/usr/bin/env bash
# Replay actual worker outcomes against disposable PostgreSQL and isolated local inputs.
set -euo pipefail
cd "$(dirname "$0")/../.."
umask 077

container="matrix-worker-metrics-$(uuidgen | tr '[:upper:]' '[:lower:]')"
lab_id=$(uuidgen | tr '[:upper:]' '[:lower:]')
password=$(openssl rand -hex 24)
tmp=$(mktemp -d)
worker_pid=

cleanup() {
    status=$?
    if [[ -n $worker_pid ]]; then
        kill -KILL "$worker_pid" 2>/dev/null || true
        wait "$worker_pid" 2>/dev/null || true
    fi
    if [[ $status != 0 ]]; then
        # Worker output contains only synthetic fixtures. Always redact the database password.
        sed -e "s/$password/[redacted]/g" "$tmp/"*.log >&2 2>/dev/null || true
    fi
    docker rm -fv "$container" >/dev/null 2>&1 || true
    rm -rf "$tmp"
    return "$status"
}
trap cleanup EXIT

db() {
    docker exec -i "$container" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "$@"
}
database_url() {
    printf 'postgres://%s:%s@127.0.0.1:%s/postgres' "$1" "$password" "$port"
}
wait_db() {
    local i
    for ((i=0; i<120; i++)); do
        if [[ $(db -c "$1" 2>/dev/null || true) == t ]]; then return; fi
        sleep .1
    done
    echo 'Timed out waiting for the worker database condition' >&2
    return 1
}

cargo build --locked -p source-monitor -p examination-worker -p lab-worker -p embedding-worker -p generation-worker
docker run -d --name "$container" -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD="$password" matrix-learning-postgres:17.12 >/dev/null
wait_db "SELECT current_setting('listen_addresses')<>'' AND EXISTS (
    SELECT FROM pg_extension WHERE extname='pgcrypto')"
port=$(docker port "$container" 5432/tcp)
port=${port##*:}
for migration in migrations/*.sql; do
    db < "$migration" >/dev/null
done
db -f - < tests/sql/worker-execution-telemetry.sql >/dev/null
db -f - < infrastructure/postgres/app-seed.sql >/dev/null
db -f - < infrastructure/postgres/app-generation-seed.sql >/dev/null

db -v password="$password" -v lab_id="$lab_id" <<'SQL' >/dev/null
CREATE ROLE metric_drill_writer LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA telemetry TO metric_drill_writer;
GRANT EXECUTE ON FUNCTION telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb) TO metric_drill_writer;

CREATE ROLE metric_drill_reporter;
GRANT USAGE ON SCHEMA telemetry TO metric_drill_reporter;
GRANT SELECT ON telemetry.worker_execution_window TO metric_drill_reporter;

ALTER ROLE app_recovery_deadline LOGIN PASSWORD :'password';
ALTER ROLE app_recovery_generation LOGIN PASSWORD :'password';

CREATE ROLE metric_drill_sources LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA sources TO metric_drill_sources;
GRANT SELECT, UPDATE(last_checked_at,last_observed_hash) ON sources.reference TO metric_drill_sources;
GRANT SELECT,UPDATE,DELETE ON sources.verification TO metric_drill_sources;
GRANT INSERT ON sources.review TO metric_drill_sources;

CREATE ROLE metric_drill_lab LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA simulation TO metric_drill_lab;
GRANT SELECT, UPDATE ON simulation.attempt TO metric_drill_lab;
UPDATE simulation.attempt SET id=:'lab_id', expires_at=clock_timestamp()+interval '10 minutes'
WHERE id='aaaaaaaa-9999-4999-8999-999999999999' AND state='queued';

CREATE ROLE metric_drill_embedding LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA retrieval TO metric_drill_embedding;
GRANT EXECUTE ON FUNCTION retrieval.embedding_configuration(text),
    retrieval.embedding_pending(text,integer),retrieval.defer_lesson_embedding(text,uuid,integer,text)
    TO metric_drill_embedding;
INSERT INTO retrieval.embedding_model(id,provider,provider_model,provider_digest,dimensions,
    modality,distance,normalization,preprocessing_version)
VALUES ('metrics-fixture','ollama','metrics-fixture:1',repeat('8',64),3,
    'text','cosine','unit','lesson-mean-v1');
SQL

export WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
WORKER_METRICS_DATABASE_URL=$(database_url metric_drill_writer)
WORKER_METRICS_INTERVAL_SECONDS=600

echo 'Verify a committed deadline grade and SIGTERM flush before the periodic export.'
DATABASE_URL="$(database_url app_recovery_deadline)" target/debug/examination-worker > "$tmp/exam.log" 2>&1 &
worker_pid=$!
wait_db "SELECT EXISTS (SELECT FROM examination.attempt
    WHERE blueprint_id='90000000-2222-4000-8000-000000000031' AND completion_source='deadline'
    GROUP BY blueprint_id HAVING count(*)=2)"
[[ $(db -c 'SELECT count(*) FROM telemetry.worker_execution_window') == 0 ]]
kill -TERM "$worker_pid"
for ((step=0; step<100; step++)); do
    if ! kill -0 "$worker_pid" 2>/dev/null; then break; fi
    sleep .1
done
if kill -0 "$worker_pid" 2>/dev/null; then
    echo 'Examination worker did not shut down after SIGTERM' >&2
    exit 1
fi
wait "$worker_pid"
worker_pid=
[[ $(db -c 'SELECT count(*) FROM telemetry.worker_execution_window') == 1 ]]
DATABASE_URL="$(database_url app_recovery_deadline)" target/debug/examination-worker --once > "$tmp/exam-idle.log" 2>&1
[[ $(db -c 'SELECT count(*) FROM telemetry.worker_execution_window') == 1 ]]

echo 'Verify source backoff and exhausted retry without fetching an external URL.'
for previous_attempts in 0 4; do
    db -c "UPDATE sources.verification SET attempts=$previous_attempts,due_at=statement_timestamp()-interval '1 second',lease=NULL" >/dev/null
    if DATABASE_URL="$(database_url metric_drill_sources)" SOURCE_HOSTS=unreachable.invalid \
        target/debug/source-monitor > "$tmp/source-$previous_attempts.log" 2>&1; then
        echo 'The synthetic disallowed origin unexpectedly succeeded' >&2
        exit 1
    fi
    [[ $(db -c "SELECT attempts||'|'||last_error FROM sources.verification") == "$((previous_attempts+1))|origin not approved" ]]
done

echo 'Verify failed generation and embedding deferral with a loopback-only unavailable provider.'
DATABASE_URL="$(database_url app_recovery_generation)" RETRIEVAL_GENERATION_OLLAMA_ORIGIN=http://127.0.0.1:1 \
    target/debug/generation-worker --once > "$tmp/generation.log" 2>&1
[[ $(db -c "SELECT failure FROM retrieval.generation_job
    WHERE receipt_id='50500000-0000-4000-8000-000000000051'") == provider_unavailable ]]
embedding_count=$(db -c 'SELECT least(count(*),8) FROM content.published_lesson')
[[ $embedding_count -gt 0 ]]
DATABASE_URL="$(database_url metric_drill_embedding)" RETRIEVAL_EMBEDDING_MODEL=metrics-fixture \
    RETRIEVAL_OLLAMA_ORIGIN=http://127.0.0.1:1 target/debug/embedding-worker --once > "$tmp/embedding.log" 2>&1
[[ $(db -c "SELECT count(*) FROM retrieval.lesson_embedding_retry WHERE model_id='metrics-fixture'") == "$embedding_count" ]]

echo 'Verify an invalid lab scenario and cleanup with an isolated runtime identifier.'
for stage in work cleanup; do
    DATABASE_URL="$(database_url metric_drill_lab)" LAB_TERMINAL_REGISTRATION_ENABLED=false \
        target/debug/lab-worker --once > "$tmp/lab-$stage.log" 2>&1
done
[[ $(db -v lab_id="$lab_id" <<'SQL'
SELECT state||'|'||(cleaned_at IS NOT NULL) FROM simulation.attempt WHERE id=:'lab_id';
SQL
) == 'failed|true' ]]

echo 'Verify telemetry permission loss leaves the worker outcome intact.'
db -v lab_id="$lab_id" <<'SQL' >/dev/null
REVOKE EXECUTE ON FUNCTION telemetry.record_worker_execution_window(uuid,bigint,bigint,jsonb)
    FROM metric_drill_writer;
UPDATE simulation.attempt SET cleaned_at=NULL WHERE id=:'lab_id';
SQL
DATABASE_URL="$(database_url metric_drill_lab)" LAB_TERMINAL_REGISTRATION_ENABLED=false \
    target/debug/lab-worker --once > "$tmp/lab-writer-denied.log" 2>&1
grep -q 'worker_metrics_storage_retry' "$tmp/lab-writer-denied.log"
[[ $(db -v lab_id="$lab_id" <<'SQL'
SELECT cleaned_at IS NOT NULL FROM simulation.attempt WHERE id=:'lab_id';
SQL
) == t ]]

series=$(db <<'SQL'
SET ROLE metric_drill_reporter;
SELECT point->>'workload'||'|'||(point->>'outcome')||'|'||sum((point->>'run_count')::bigint)
FROM telemetry.worker_execution_window AS batch CROSS JOIN LATERAL jsonb_array_elements(batch.points) AS point
GROUP BY point->>'workload',point->>'outcome' ORDER BY point->>'workload',point->>'outcome';
SQL
)
expected=$(printf '%s\n' "embedding_projection|deferred|$embedding_count" \
    'examination_deadline|succeeded|1' 'grounded_generation|failed|1' \
    'laboratory_cleanup|succeeded|1' 'laboratory_work|failed|1' \
    'source_verification|deferred|1' 'source_verification|failed|1')
[[ $series == "$expected" ]] || { printf 'Unexpected worker series:\n%s\n' "$series" >&2; exit 1; }
printf '%s\n' "$series"
{ printf '%s\n' 'SET ROLE metric_drill_reporter;'; cat infrastructure/telemetry/worker-execution-summary.sql; } | db
echo 'Worker metric counts, acknowledged domain outcomes, idle exclusion and graceful flush passed.'

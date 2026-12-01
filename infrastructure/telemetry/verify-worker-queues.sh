#!/usr/bin/env bash
# Apply the real migrations and exercise the scheduled worker queue sampler.
set -euo pipefail

cd "$(dirname "$0")/../.."
image=${1:-matrix-learning-postgres:17.12}
container="matrix-queue-telemetry-$(uuidgen | tr '[:upper:]' '[:lower:]')"

cleanup() {
    status=$?
    if [[ $status != 0 ]]; then
        docker logs --tail 20 "$container" >&2 2>/dev/null || true
    fi
    docker rm -fv "$container" >/dev/null 2>&1 || true
    return "$status"
}
trap cleanup EXIT

db() {
    docker exec -i "$container" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "$@"
}

docker run -d --network none --name "$container" -e POSTGRES_PASSWORD="$(uuidgen)" "$image" \
    postgres -c shared_preload_libraries=pg_cron,pg_stat_statements -c cron.use_background_workers=on >/dev/null

for ((step=0; step<90; step++)); do
    if [[ $(db -c "SELECT current_setting('listen_addresses')<>'' AND
        EXISTS(SELECT FROM pg_extension WHERE extname='pg_cron')" 2>/dev/null || true) == t ]]; then
        break
    fi
    if (( step == 89 )); then
        echo 'PostgreSQL did not become ready' >&2
        exit 1
    fi
    sleep 1
done

for migration in migrations/*.sql; do
    db <"$migration" >/dev/null
done
db -f - < tests/sql/worker-queue-telemetry.sql >/dev/null

# The SQL fixture rolls back. Exercise a real background worker in a
# separate transaction with only the permissions that deployment needs.
db <<'SQL' >/dev/null
INSERT INTO sources.reference (source_id,url,publisher,approved_hash)
VALUES ('67000000-0067-4067-8067-000000000067','https://queue-fixture.invalid/private','Fixture',digest('fixture','sha256'));
INSERT INTO sources.verification (source_id,due_at)
VALUES ('67000000-0067-4067-8067-000000000067',statement_timestamp()-interval '3 minutes');
INSERT INTO telemetry.worker_queue_sample (
    bucket_at, observed_at, workload, ready_count, waiting_count, in_flight_count, blocked_count
) VALUES ('2000-01-01 00:00:00+00','2000-01-01 00:00:00+00','source_verification',0,0,0,0);

CREATE ROLE worker_queue_cron_drill LOGIN;
GRANT USAGE ON SCHEMA cron,telemetry TO worker_queue_cron_drill;
GRANT EXECUTE ON FUNCTION telemetry.capture_worker_queue_sample() TO worker_queue_cron_drill;
CREATE ROLE worker_queue_retention_drill LOGIN;
GRANT USAGE ON SCHEMA cron,telemetry TO worker_queue_retention_drill;
GRANT EXECUTE ON FUNCTION telemetry.purge_worker_queue_samples(integer) TO worker_queue_retention_drill;
SET ROLE worker_queue_cron_drill;
SELECT cron.schedule('matrix-worker-queue-drill','1 second','SELECT telemetry.capture_worker_queue_sample()');
RESET ROLE;
SET ROLE worker_queue_retention_drill;
SELECT cron.schedule('matrix-worker-queue-retention-drill','1 second',
    'SELECT telemetry.purge_worker_queue_samples(1000)');
SQL

scheduled=false
for ((step=0; step<40; step++)); do
    if [[ $(db -c "SELECT EXISTS (SELECT FROM telemetry.worker_queue_sample
            WHERE workload='source_verification' AND ready_count=1 AND oldest_ready_seconds>=180)
        AND NOT EXISTS (SELECT FROM telemetry.worker_queue_sample WHERE bucket_at='2000-01-01 00:00:00+00')
        AND EXISTS (SELECT FROM cron.job_run_details
            WHERE username='worker_queue_cron_drill' AND status='succeeded')
        AND EXISTS (SELECT FROM cron.job_run_details
            WHERE username='worker_queue_retention_drill' AND status='succeeded')") == t ]]; then
        scheduled=true
        break
    fi
    sleep .25
done
if [[ $scheduled != true ]]; then
    db -c "SELECT username,status,return_message FROM cron.job_run_details
        WHERE username IN ('worker_queue_cron_drill','worker_queue_retention_drill')
        ORDER BY runid DESC LIMIT 6"
    exit 1
fi

db <<'SQL' >/dev/null
SET ROLE worker_queue_cron_drill;
SELECT cron.unschedule('matrix-worker-queue-drill');
RESET ROLE;
SET ROLE worker_queue_retention_drill;
SELECT cron.unschedule('matrix-worker-queue-retention-drill');
RESET ROLE;
CREATE ROLE worker_queue_report_drill;
GRANT USAGE ON SCHEMA telemetry TO worker_queue_report_drill;
GRANT EXECUTE ON FUNCTION telemetry.worker_queue_backlog() TO worker_queue_report_drill;
GRANT SELECT ON telemetry.worker_queue_sample TO worker_queue_report_drill;

-- Work completed after collection must disappear from the live counts and
-- remain visible in the historical sample.
UPDATE sources.reference SET last_checked_at=statement_timestamp()
WHERE source_id='67000000-0067-4067-8067-000000000067';
DELETE FROM sources.verification WHERE source_id='67000000-0067-4067-8067-000000000067';
SET ROLE worker_queue_report_drill;
DO $check$
BEGIN
    ASSERT (SELECT ready_count=0 AND oldest_ready_seconds IS NULL
            FROM telemetry.worker_queue_backlog() WHERE workload='source_verification');
    ASSERT (SELECT max(ready_count)=1
            FROM telemetry.worker_queue_sample WHERE workload='source_verification');
    ASSERT NOT EXISTS (SELECT FROM telemetry.worker_queue_sample
                       GROUP BY bucket_at HAVING count(*)<>8 OR count(DISTINCT observed_at)<>1);
END $check$;
SQL

report=$({
    printf '%s\n' 'SET ROLE worker_queue_report_drill;'
    cat infrastructure/telemetry/worker-queue-summary.sql
} | db)
printf '%s\n' "$report"
awk -F '|' '
    $1 == "source_verification" && $2 == 0 && $6 == "" && $8 >= 1 && $10 == 1 && $11 >= 180 { found=1 }
    END { exit !found }
' <<<"$report"
echo 'Worker queue sampling, pg_cron execution, least-privilege report and historical retention passed.'

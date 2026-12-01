#!/usr/bin/env bash
# Disposable, end-to-end verification of the bounded HTTP telemetry pipeline.
set -euo pipefail

cd "$(dirname "$0")/../.."

container="matrix-http-telemetry-$(uuidgen | tr '[:upper:]' '[:lower:]')"
suffix=$(printf '%s' "$container" | tr -cd '[:alnum:]' | tail -c 13)
web_role="http_web_$suffix"
metrics_role="http_metrics_$suffix"
report_role="http_report_$suffix"
tmp=$(mktemp -d)
server_pid=
password=
path_secret="path-$(openssl rand -hex 10)"
header_secret="header-$(openssl rand -hex 10)"
method_secret="SECRET$(openssl rand -hex 6 | tr '[:lower:]' '[:upper:]')"

sanitized_logs() {
    sed \
        -e "s/${password:-not-set}/[redacted-password]/g" \
        -e "s/$path_secret/[redacted-path]/g" \
        -e "s/$header_secret/[redacted-header]/g" \
        -e "s/$method_secret/[redacted-method]/g" \
        "$tmp/server.stdout" "$tmp/server.stderr" 2>/dev/null || true
}

stop_server() {
    if [[ -z $server_pid ]] || ! kill -0 "$server_pid" 2>/dev/null; then
        return
    fi
    kill -TERM "$server_pid" 2>/dev/null || true
    for ((attempt=0; attempt<60; attempt++)); do
        if ! kill -0 "$server_pid" 2>/dev/null; then
            wait "$server_pid" 2>/dev/null || true
            server_pid=
            return
        fi
        sleep 0.1
    done
    kill -KILL "$server_pid" 2>/dev/null || true
    wait "$server_pid" 2>/dev/null || true
    server_pid=
}

cleanup() {
    status=$?
    trap - EXIT
    if [[ $status != 0 ]]; then
        printf '%s\n' 'HTTP telemetry verification failed; sanitized server log follows:' >&2
        sanitized_logs >&2
    fi
    stop_server
    docker rm -fv "$container" >/dev/null 2>&1 || true
    rm -rf "$tmp"
    exit "$status"
}
trap cleanup EXIT

for dependency in cargo curl docker openssl uuidgen; do
    if ! command -v "$dependency" >/dev/null; then
        echo "Required command is unavailable: $dependency" >&2
        exit 1
    fi
done

db() {
    docker exec -i "$container" \
        psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "$@"
}

request_status() {
    method=$1
    path=$2
    shift 2
    curl --noproxy '*' --silent --show-error --max-time 5 \
        --output /dev/null --write-out '%{http_code}' \
        --request "$method" "$base$path" "$@"
}

request_total() {
    db -c "
        SELECT COALESCE(sum((point->>'request_count')::bigint),0)
        FROM telemetry.http_window AS batch
        CROSS JOIN LATERAL jsonb_array_elements(batch.series) AS point"
}

set_web_catalog_select() {
    action=$1
    if [[ $action == GRANT ]]; then
        db -v web_role="$web_role" <<'SQL'
GRANT SELECT ON catalog.public_program TO :"web_role";
SQL
    else
        db -v web_role="$web_role" <<'SQL'
REVOKE SELECT ON catalog.public_program FROM :"web_role";
SQL
    fi
}

set_metrics_execute() {
    action=$1
    if [[ $action == GRANT ]]; then
        db -v metrics_role="$metrics_role" <<'SQL'
GRANT EXECUTE ON FUNCTION telemetry.record_http_window(uuid,bigint,bigint,jsonb)
    TO :"metrics_role";
SQL
    else
        db -v metrics_role="$metrics_role" <<'SQL'
REVOKE EXECUTE ON FUNCTION telemetry.record_http_window(uuid,bigint,bigint,jsonb)
    FROM :"metrics_role";
SQL
    fi
}

wait_for_total() {
    expected=$1
    description=$2
    for ((attempt=0; attempt<160; attempt++)); do
        actual=$(request_total 2>"$tmp/request-total.stderr" || true)
        if [[ $actual == "$expected" ]]; then
            return
        fi
        if [[ $actual =~ ^[0-9]+$ ]] && (( actual > expected )); then
            echo "Expected $expected recorded requests for $description, found $actual" >&2
            return 1
        fi
        sleep 0.1
    done
    echo "Timed out waiting for $description (expected $expected, found ${actual:-unavailable})" >&2
    sed -e "s/${password:-not-set}/[redacted-password]/g" \
        "$tmp/request-total.stderr" >&2 || true
    return 1
}

assert_status() {
    expected=$1
    description=$2
    shift 2
    actual=$(request_status "$@")
    if [[ $actual != "$expected" ]]; then
        echo "Expected HTTP $expected for $description, found $actual" >&2
        return 1
    fi
}

assert_series() {
    expected_catalog_successes=$1
    expected_total=$((expected_catalog_successes + 4))
    db -v expected_catalog_successes="$expected_catalog_successes" \
       -v expected_total="$expected_total" \
       -v path_secret="$path_secret" -v header_secret="$header_secret" \
       -v method_secret="$method_secret" <<'SQL'
CREATE TEMP TABLE smoke_expected(
    catalog_successes bigint,
    total bigint,
    path_secret text,
    header_secret text,
    method_secret text
);
INSERT INTO smoke_expected VALUES (
    :'expected_catalog_successes', :'expected_total',
    :'path_secret', :'header_secret', :'method_secret'
);
DO $assert$
DECLARE
    actual bigint;
    bad_points bigint;
    expected_catalog_successes bigint := (SELECT catalog_successes FROM smoke_expected);
    expected_total bigint := (SELECT total FROM smoke_expected);
BEGIN
    IF EXISTS (
        SELECT FROM telemetry.http_window
        WHERE ended_at_ms < started_at_ms OR started_at_ms < 0
    ) THEN
        RAISE EXCEPTION 'invalid telemetry window bounds';
    END IF;

    WITH points AS (
        SELECT point
        FROM telemetry.http_window AS batch
        CROSS JOIN LATERAL jsonb_array_elements(batch.series) AS point
    )
    SELECT count(*) INTO bad_points
    FROM points
    WHERE jsonb_typeof(point->'buckets') <> 'array'
       OR jsonb_array_length(point->'buckets') <> 13
       OR (SELECT COALESCE(sum(value::bigint),0)
           FROM jsonb_array_elements_text(point->'buckets') AS value)
          <> (point->>'request_count')::bigint
       OR (point->>'elapsed_us_sum')::bigint < 0;
    IF bad_points <> 0 THEN
        RAISE EXCEPTION '% malformed or cumulative histogram points', bad_points;
    END IF;

    WITH points AS (
        SELECT point
        FROM telemetry.http_window AS batch
        CROSS JOIN LATERAL jsonb_array_elements(batch.series) AS point
    ), grouped AS (
        SELECT point->>'operation' AS operation,
               point->>'method' AS method,
               point->>'status_class' AS status_class,
               sum((point->>'request_count')::bigint) AS requests
        FROM points
        GROUP BY 1,2,3
    )
    SELECT COALESCE(sum(requests),0) INTO actual FROM grouped;
    IF actual <> expected_total THEN
        RAISE EXCEPTION 'expected % total requests, found %', expected_total, actual;
    END IF;

    WITH points AS (
        SELECT point
        FROM telemetry.http_window AS batch
        CROSS JOIN LATERAL jsonb_array_elements(batch.series) AS point
    ), grouped AS (
        SELECT point->>'operation' AS operation,
               point->>'method' AS method,
               point->>'status_class' AS status_class,
               sum((point->>'request_count')::bigint) AS requests
        FROM points
        GROUP BY 1,2,3
    ), expected(operation,method,status_class,requests) AS (VALUES
        ('catalog','GET','2xx',expected_catalog_successes),
        ('account','GET','4xx',1::bigint),
        ('catalog','GET','5xx',1::bigint),
        ('unmatched','GET','4xx',1::bigint),
        ('catalog','OTHER','4xx',1::bigint)
    )
    SELECT count(*) INTO actual
    FROM (
        (SELECT * FROM grouped EXCEPT SELECT * FROM expected)
        UNION ALL
        (SELECT * FROM expected EXCEPT SELECT * FROM grouped)
    ) AS difference;
    IF actual <> 0 THEN
        RAISE EXCEPTION 'recorded HTTP label series differ from the fixed expected labels';
    END IF;

    IF EXISTS (
        SELECT FROM telemetry.http_window
        CROSS JOIN smoke_expected
        WHERE series::text LIKE '%' || smoke_expected.path_secret || '%'
           OR series::text LIKE '%' || smoke_expected.header_secret || '%'
           OR series::text LIKE '%' || smoke_expected.method_secret || '%'
    ) THEN
        RAISE EXCEPTION 'raw path, method, or header secret reached telemetry storage';
    END IF;
END
$assert$;
SQL
}

printf '%s\n' '==> Build the local debug server'
cargo build --locked --bin learning-server

printf '%s\n' '==> Start isolated PostgreSQL 17.12'
password=$(openssl rand -hex 24)
docker run -d --name "$container" -p 127.0.0.1::5432 \
    -e POSTGRES_PASSWORD="$password" matrix-learning-postgres:17.12 >/dev/null
for ((attempt=0; attempt<180; attempt++)); do
    if [[ $(db -c "SELECT count(*)=1 FROM pg_extension WHERE extname='pgcrypto'" 2>/dev/null || true) == t ]]; then
        break
    fi
    if (( attempt == 179 )); then
        echo 'PostgreSQL did not become ready' >&2
        exit 1
    fi
    sleep 0.1
done

printf '%s\n' '==> Apply every application migration and the telemetry SQL contract test'
for migration in migrations/*.sql; do
    db <"$migration" >/dev/null
done
db < tests/sql/http-telemetry.sql >/dev/null

db -v web_role="$web_role" -v metrics_role="$metrics_role" \
   -v report_role="$report_role" -v pw="$password" <<'SQL'
CREATE ROLE :"web_role" LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA catalog TO :"web_role";
GRANT SELECT ON catalog.public_program TO :"web_role";

CREATE ROLE :"metrics_role" LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA telemetry TO :"metrics_role";
GRANT EXECUTE ON FUNCTION telemetry.record_http_window(uuid,bigint,bigint,jsonb)
    TO :"metrics_role";

CREATE ROLE :"report_role" LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA telemetry TO :"report_role";
GRANT SELECT ON telemetry.http_window TO :"report_role";
SQL

db_port=$(docker port "$container" 5432/tcp | sed -nE 's/^127\.0\.0\.1:([0-9]+)$/\1/p')
if [[ -z $db_port ]]; then
    echo 'PostgreSQL did not receive an isolated loopback port' >&2
    exit 1
fi
web_url="postgres://$web_role:$password@127.0.0.1:$db_port/postgres"
metrics_url="postgres://$metrics_role:$password@127.0.0.1:$db_port/postgres"

printf '%s\n' '==> Start the server with one-second HTTP export windows'
DATABASE_URL="$web_url" HTTP_METRICS_DATABASE_URL="$metrics_url" \
HTTP_METRICS_INTERVAL_SECONDS=1 LISTEN_ADDR=127.0.0.1:0 \
    target/debug/learning-server >"$tmp/server.stdout" 2>"$tmp/server.stderr" &
server_pid=$!
for ((attempt=0; attempt<160; attempt++)); do
    if address=$(sed -nE 's/^Listening on (127\.0\.0\.1:[0-9]+)$/\1/p' "$tmp/server.stdout") &&
       [[ -n $address ]]; then
        break
    fi
    if ! kill -0 "$server_pid" 2>/dev/null; then
        wait "$server_pid" || true
        echo 'Server exited before listening' >&2
        exit 1
    fi
    sleep 0.1
done
if [[ -z ${address:-} ]]; then
    echo 'Timed out waiting for the server listener' >&2
    exit 1
fi
base="http://$address"

printf '%s\n' '==> Record real public, account, denied-database, and bounded-label requests'
assert_status 200 'anonymous catalog' GET /en-US
assert_status 401 'anonymous session' GET /api/session
set_web_catalog_select REVOKE >/dev/null
assert_status 503 'catalog without its read grant' GET /en-US
set_web_catalog_select GRANT >/dev/null
assert_status 404 'unknown raw path' GET "/raw/$path_secret/segment" \
    -H "X-Secret-Looking: $header_secret"
assert_status 405 'arbitrary method' "$method_secret" /en-US \
    -H "X-Api-Key: $header_secret"

wait_for_total 5 'the initial exported windows'
assert_series 1

printf '%s\n' '==> Prove a failed export is retained and retried exactly once'
log_offset=$(wc -c <"$tmp/server.stderr" | tr -d '[:space:]')
set_metrics_execute REVOKE >/dev/null
assert_status 200 'catalog request queued while telemetry writes are denied' GET /en-US
for ((attempt=0; attempt<100; attempt++)); do
    if tail -c "+$((log_offset + 1))" "$tmp/server.stderr" | \
       grep -q 'http_metrics_storage_retry'; then
        export_failure_observed=1
        break
    fi
    sleep 0.1
done
if [[ ${export_failure_observed:-0} != 1 ]]; then
    echo 'Telemetry writer did not report an export attempt while EXECUTE was revoked' >&2
    exit 1
fi
if grep -Fq "$password" "$tmp/server.stdout" "$tmp/server.stderr" ||
   grep -Eq "$path_secret|$header_secret|$method_secret" \
       "$tmp/server.stdout" "$tmp/server.stderr"; then
    echo 'A secret appeared in the server log' >&2
    exit 1
fi
if [[ $(request_total) != 5 ]]; then
    echo 'The denied metrics write unexpectedly persisted its request' >&2
    exit 1
fi
set_metrics_execute GRANT >/dev/null
if [[ $(db -v metrics_role="$metrics_role" <<'SQL'
SELECT has_function_privilege(
    :'metrics_role',
    'telemetry.record_http_window(uuid,bigint,bigint,jsonb)',
    'EXECUTE'
);
SQL
) != t ]]; then
    echo 'The metrics writer EXECUTE grant was not restored' >&2
    exit 1
fi
wait_for_total 6 'the retained request after restoring the metrics grant'
assert_series 2
sleep 3
if [[ $(request_total) != 6 ]]; then
    echo 'The retained telemetry request was counted more than once' >&2
    exit 1
fi

printf '%s\n' '==> Run the operator summary through its separate read-only login'
if docker exec -e PGPASSWORD="$password" "$container" \
    psql -XqAt -v ON_ERROR_STOP=1 -h 127.0.0.1 -U "$metrics_role" -d postgres \
    -c 'SELECT count(*) FROM telemetry.http_window' >/dev/null 2>&1; then
    echo 'The metrics writer could read authoritative telemetry rows' >&2
    exit 1
fi
docker exec -i -e PGPASSWORD="$password" "$container" \
    psql -XqAt -F '|' -v ON_ERROR_STOP=1 -h 127.0.0.1 \
        -U "$report_role" -d postgres \
    < infrastructure/telemetry/http-summary.sql >"$tmp/http-summary"
if ! grep -q '^catalog|' "$tmp/http-summary"; then
    echo 'The operator summary did not include catalog telemetry' >&2
    exit 1
fi
if ! awk -F '|' 'NF != 9 || ($6 != "" && $6 !~ /^[0-9]+$/) { bad=1 } END { exit bad || NR == 0 }' \
    "$tmp/http-summary"; then
    echo 'The operator summary returned an invalid p95 bound' >&2
    exit 1
fi

if [[ ${VERIFY_HTTP_TELEMETRY_SHUTDOWN:-0} == 1 ]]; then
    printf '%s\n' '==> Exercise the optional graceful SIGTERM final flush'
    assert_status 200 'final catalog request before SIGTERM' GET /en-US
    kill -TERM "$server_pid"
    wait "$server_pid"
    server_pid=
    wait_for_total 7 'the graceful-shutdown final flush'
    assert_series 3
    printf '%s\n' 'Optional graceful SIGTERM flush passed.'
else
    printf '%s\n' 'Graceful SIGTERM flush not exercised; set VERIFY_HTTP_TELEMETRY_SHUTDOWN=1 to include it.'
fi

printf '%s\n' 'HTTP telemetry checks passed: fixed labels, minimal roles, noncumulative buckets, and lossless retry.'

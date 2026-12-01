#!/usr/bin/env bash
# Deterministic multi-connection checks for catalog authorization linearization.
set -euo pipefail

cd "$(dirname "$0")/../.."
container="matrix-catalog-concurrency-$(uuidgen | tr '[:upper:]' '[:lower:]')"
tmp=$(mktemp -d)

cleanup() {
    exit_code=$?
    { exec 3>&-; } 2>/dev/null || true
    for child in $(jobs -pr); do
        kill "$child" >/dev/null 2>&1 || true
        wait "$child" >/dev/null 2>&1 || true
    done
    if [[ $exit_code != 0 ]]; then
        docker logs --tail 40 "$container" 2>/dev/null || true
    fi
    docker rm -fv "$container" >/dev/null 2>&1 || true
    rm -rf "$tmp"
    return "$exit_code"
}
trap cleanup EXIT

db() {
    docker exec -i "$container" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "$@"
}

wait_for_query() {
    description=$1
    query=$2
    for ((attempt=0; attempt<200; attempt++)); do
        if [[ $(db -c "$query" 2>/dev/null || true) == t ]]; then
            return
        fi
        sleep 0.05
    done
    echo "Timed out waiting for $description" >&2
    db -c "SELECT application_name,state,wait_event_type,wait_event,left(query,120) FROM pg_stat_activity WHERE datname=current_database() ORDER BY application_name" >&2 || true
    return 1
}

report_lock_wait() {
    application=$1
    observed=$(db -c "SELECT application_name||' state='||state||' wait='||wait_event_type||':'||wait_event FROM pg_stat_activity WHERE application_name='$application'")
    printf 'observed %s\n' "$observed"
}

wait_for_child() {
    child=$1
    description=$2
    for ((attempt=0; attempt<200; attempt++)); do
        if ! kill -0 "$child" 2>/dev/null; then
            wait "$child"
            return
        fi
        sleep 0.05
    done
    echo "Timed out waiting for $description" >&2
    return 1
}

start_blocker() {
    fifo=$1
    application=$2
    statement=$3
    output=$4
    mkfifo "$fifo"
    docker exec -i -e "PGAPPNAME=$application" "$container" \
        psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres \
        <"$fifo" >"$output" 2>&1 &
    blocker_pid=$!
    exec 3>"$fifo"
    printf 'BEGIN;\n%s;\n' "$statement" >&3
}

release_blocker() {
    printf 'COMMIT;\n\\q\n' >&3
    exec 3>&-
    wait_for_child "$blocker_pid" "blocker transaction"
}

start_create() {
    application=$1
    token=$2
    code=$3
    name=$4
    output=$5
    {
        printf 'SET ROLE catalog_concurrency_web;\n'
        printf "SELECT catalog.admin_create_program('%s','%s','%s');\n" "$token" "$code" "$name"
    } | docker exec -i -e "PGAPPNAME=$application" "$container" \
        psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres \
        >"$output" 2>"$output.stderr" &
    creator_pid=$!
}

assert_create_result() {
    expected=$1
    output=$2
    actual=$(tr -d '\r\n' <"$output")
    if [[ $actual != "$expected" ]]; then
        echo "Expected create result '$expected', got '$actual'" >&2
        cat "$output.stderr" >&2 || true
        return 1
    fi
}

assert_no_creation() {
    code=$1
    if [[ $(db -c "SELECT NOT EXISTS(SELECT FROM catalog.program WHERE program_id='$code') AND NOT EXISTS(SELECT FROM catalog.program_creation_audit WHERE program_id='$code')") != t ]]; then
        echo "Unauthorized create left catalog or audit state for $code" >&2
        return 1
    fi
}

printf '==> Start isolated PostgreSQL 17.12\n'
docker run -d --network none --name "$container" \
    -e POSTGRES_PASSWORD="$(uuidgen)" matrix-learning-postgres:17.12 >/dev/null
for ((attempt=0; attempt<90; attempt++)); do
    if [[ $(db -c "SELECT count(*)=1 FROM pg_extension WHERE extname='pgcrypto'" 2>/dev/null || true) == t ]]; then
        break
    fi
    sleep 0.1
    if (( attempt == 89 )); then
        echo 'PostgreSQL did not become ready' >&2
        exit 1
    fi
done

printf '==> Apply current application migrations\n'
for migration in migrations/*.sql; do
    db <"$migration" >/dev/null
done

revoke_token=$(printf '61%.0s' {1..32})
grant_token=$(printf '62%.0s' {1..32})
expiry_token=$(printf '63%.0s' {1..32})
db -v revoke_token="$revoke_token" -v grant_token="$grant_token" -v expiry_token="$expiry_token" <<'SQL'
CREATE ROLE catalog_concurrency_web NOLOGIN;
GRANT USAGE ON SCHEMA catalog TO catalog_concurrency_web;
GRANT EXECUTE ON FUNCTION catalog.admin_create_program(text,text,text)
    TO catalog_concurrency_web;

INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('51000000-0000-0000-0000-000000000001','52000000-0000-0000-0000-000000000001'),
    ('51000000-0000-0000-0000-000000000002','52000000-0000-0000-0000-000000000002'),
    ('51000000-0000-0000-0000-000000000003','52000000-0000-0000-0000-000000000003');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
    (digest(:'revoke_token','sha256'),'51000000-0000-0000-0000-000000000001','52000000-0000-0000-0000-000000000001',clock_timestamp()+interval '1 hour',NULL),
    (digest(:'grant_token','sha256'),'51000000-0000-0000-0000-000000000002','52000000-0000-0000-0000-000000000002',clock_timestamp()+interval '1 hour',NULL),
    (digest(:'expiry_token','sha256'),'51000000-0000-0000-0000-000000000003','52000000-0000-0000-0000-000000000003',clock_timestamp()+interval '1 hour',NULL);
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
    ('51000000-0000-0000-0000-000000000001','52000000-0000-0000-0000-000000000001'),
    ('51000000-0000-0000-0000-000000000002','52000000-0000-0000-0000-000000000002'),
    ('51000000-0000-0000-0000-000000000003','52000000-0000-0000-0000-000000000003');
SQL

printf '==> Revocation commits before the waiting create\n'
start_blocker "$tmp/revoke.fifo" catalog-revoke-blocker \
    "UPDATE identity.session SET revoked_at=clock_timestamp() WHERE token_hash=public.digest('$revoke_token','sha256')" \
    "$tmp/revoke-blocker.out"
wait_for_query 'revocation blocker to hold its transaction' \
    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE application_name='catalog-revoke-blocker' AND state='idle in transaction')"
start_create catalog-revoke-create "$revoke_token" revoke-blocked 'Revocation blocked' "$tmp/revoke-create.out"
wait_for_query 'create to wait on the session row lock' \
    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE application_name='catalog-revoke-create' AND state='active' AND wait_event_type='Lock')"
report_lock_wait catalog-revoke-create
release_blocker
wait_for_child "$creator_pid" 'revoked create'
assert_create_result unauthenticated "$tmp/revoke-create.out"
assert_no_creation revoke-blocked

printf '==> Grant deletion commits before the waiting create\n'
start_blocker "$tmp/grant.fifo" catalog-grant-blocker \
    "DELETE FROM identity.platform_catalog_manager WHERE tenant_id='51000000-0000-0000-0000-000000000002' AND user_id='52000000-0000-0000-0000-000000000002'" \
    "$tmp/grant-blocker.out"
wait_for_query 'grant blocker to hold its transaction' \
    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE application_name='catalog-grant-blocker' AND state='idle in transaction')"
start_create catalog-grant-create "$grant_token" grant-blocked 'Grant blocked' "$tmp/grant-create.out"
wait_for_query 'create to wait on the manager grant row lock' \
    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE application_name='catalog-grant-create' AND state='active' AND wait_event_type='Lock')"
report_lock_wait catalog-grant-create
release_blocker
wait_for_child "$creator_pid" 'forbidden create'
assert_create_result forbidden "$tmp/grant-create.out"
assert_no_creation grant-blocked

printf '==> Token expiry wins after the create waits on its program code\n'
start_blocker "$tmp/expiry.fifo" catalog-expiry-blocker \
    "SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('expiry-blocked',22))" \
    "$tmp/expiry-blocker.out"
wait_for_query 'program-code blocker to hold its transaction' \
    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE application_name='catalog-expiry-blocker' AND state='idle in transaction')"
db -c "UPDATE identity.session SET expires_at=clock_timestamp()+interval '5 seconds' WHERE token_hash=public.digest('$expiry_token','sha256')" >/dev/null
start_create catalog-expiry-create "$expiry_token" expiry-blocked 'Expiry blocked' "$tmp/expiry-create.out"
wait_for_query 'create to wait on the program advisory lock' \
    "SELECT EXISTS(SELECT FROM pg_stat_activity WHERE application_name='catalog-expiry-create' AND state='active' AND wait_event_type='Lock' AND wait_event='advisory')"
report_lock_wait catalog-expiry-create
wait_for_query 'the locked creator session to expire' \
    "SELECT EXISTS(SELECT FROM identity.session WHERE token_hash=public.digest('$expiry_token','sha256') AND expires_at<=clock_timestamp())"
release_blocker
wait_for_child "$creator_pid" 'expired create'
assert_create_result unauthenticated "$tmp/expiry-create.out"
assert_no_creation expiry-blocked

printf 'Catalog concurrency checks passed: revocation, grant deletion and expiry all prevented durable creation.\n'

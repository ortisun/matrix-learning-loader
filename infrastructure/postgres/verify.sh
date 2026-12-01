#!/usr/bin/env bash
# Local, disposable recovery experiment. Requires Docker with a Linux engine.
set -euo pipefail
cd "$(dirname "$0")"
source_image=${1:-matrix-learning-postgres:17.12}
restore_image=${2:-$source_image}
run_id="matrix-pg-$(uuidgen | tr '[:upper:]' '[:lower:]')"
primary="$run_id-primary"
restored="$run_id-restored"
backup="$run_id-backup"
archive="$run_id-archive"
tmp=$(mktemp -d)
cleanup() {
    if [[ $? != 0 ]]; then
        docker logs --tail 20 "$primary" 2>/dev/null || true
        docker logs --tail 30 "$restored" 2>/dev/null || true
    fi
    docker rm -fv "$primary" "$restored" >/dev/null 2>&1 || true
    docker volume rm "$backup" "$archive" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT
sql() {
    docker exec -i "$1" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "${@:2}"
}
until_sql() {
    local seconds
    for ((seconds=0; seconds<90; seconds++)); do
        if [[ $(sql "$1" -c "$2" 2>/dev/null) == t ]]; then return; fi
        sleep 1
    done
    echo "Timed out waiting for $2" >&2
    return 1
}
settings=(-c "shared_preload_libraries=pg_cron,pg_stat_statements" -c cron.use_background_workers=on)
docker volume create "$backup" >/dev/null
docker volume create "$archive" >/dev/null
docker run --rm --network none -v "$backup:/backup" -v "$archive:/archive" "$source_image" \
    sh -ec 'chown postgres:postgres /backup /archive; chmod 700 /backup /archive'
docker run -d --network none --name "$primary" -e POSTGRES_PASSWORD="$(uuidgen)" \
    -v "$backup:/backup" -v "$archive:/archive" "$source_image" postgres "${settings[@]}" \
    -c archive_mode=on -c 'archive_command=test ! -f /archive/%f && cp %p /archive/%f' >/dev/null
# The initialization server listens only on a Unix socket. Wait for the final postmaster.
until_sql "$primary" "SELECT inet_server_port() IS NULL AND current_setting('listen_addresses') <> '' AND (SELECT count(*) FROM pg_extension)=10"
docker exec -u postgres "$primary" pg_basebackup -D /backup -X stream -c fast
docker exec -u postgres "$primary" pg_verifybackup /backup
sql "$primary" < seed.sql >/dev/null
until_sql "$primary" 'SELECT EXISTS (SELECT FROM job WHERE id=7)'
sql "$primary" -c "SELECT cron.unschedule('enqueue')" >/dev/null
sql "$primary" < fingerprint.sql > "$tmp/source"
grep -Fxq '2' "$tmp/source"
grep -Fxq '1,2' "$tmp/source"
grep -Fxq '7|a45f5785-d5a5-4cb1-8c3e-a56dccd8cfca' "$tmp/source"
sql "$primary" -c "SELECT pg_create_restore_point('learning_verified')" >/dev/null
sql "$primary" -c 'DELETE FROM concept' >/dev/null
wal=$(sql "$primary" -c 'SELECT pg_walfile_name(pg_switch_wal())')
until_sql "$primary" "SELECT (pg_stat_file('/archive/$wal', true)).size > 0 AND EXISTS (SELECT FROM pg_ls_dir('pg_wal/archive_status') n WHERE n='$wal.done')"
docker stop "$primary" >/dev/null
docker run --rm --network none -u postgres -v "$backup:/backup" "$restore_image" touch /backup/recovery.signal
docker run -d --network none --name "$restored" -v "$backup:/var/lib/postgresql/data" \
    -v "$archive:/archive:ro" "$restore_image" postgres "${settings[@]}" \
    -c 'restore_command=cp /archive/%f %p' -c recovery_target_name=learning_verified \
    -c recovery_target_action=promote >/dev/null
until_sql "$restored" 'SELECT NOT pg_is_in_recovery()'
sql "$restored" < fingerprint.sql > "$tmp/restored"
diff -u "$tmp/source" "$tmp/restored"
cat "$tmp/restored"
sql "$restored" -c 'SHOW server_version'
echo "Named-point recovery and multimodel comparison passed."

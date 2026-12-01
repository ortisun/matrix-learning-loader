#!/usr/bin/env bash
# Run the Rust client against a real stdio child and disposable PostgreSQL roles.
set -euo pipefail
cd "$(dirname "$0")/../.."
umask 077
name="matrix-mcp-$(uuidgen | tr '[:upper:]' '[:lower:]')"
tmp=$(mktemp -d)
trap 'docker rm -fv "$name" >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT
password=$(openssl rand -hex 24)
docker run -d --name "$name" -p 127.0.0.1::5432 -e POSTGRES_PASSWORD="$password" \
    matrix-learning-postgres:17.12 postgres \
    -c shared_preload_libraries=pg_cron,pg_stat_statements -c cron.use_background_workers=on >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "$@"; }
for ((step=0;step<60;step++)); do
    if [[ $(db -c "SELECT (SELECT count(*) FROM pg_extension)=10" 2>/dev/null) == t ]]; then break; fi
    sleep .25
done
for migration in migrations/*.sql; do db < "$migration" >/dev/null; done
db < infrastructure/postgres/app-seed.sql >/dev/null
db < tests/sql/mcp-lesson-access.sql >/dev/null
db -v password="$password" <<'SQL'
CREATE ROLE mcp_runtime_smoke LOGIN PASSWORD :'password';
CREATE ROLE mcp_consent_smoke LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA agent_tools TO mcp_runtime_smoke,mcp_consent_smoke;
GRANT EXECUTE ON FUNCTION
    agent_tools.list_mcp_lessons(text,uuid),agent_tools.read_mcp_lesson(text,uuid),
    agent_tools.authorize_mcp_lesson_delivery(text,uuid[]) TO mcp_runtime_smoke;
GRANT EXECUTE ON FUNCTION
    agent_tools.consent_mcp_lessons(text,uuid,text),agent_tools.revoke_mcp_lessons(text,uuid)
    TO mcp_consent_smoke;
INSERT INTO identity.membership(tenant_id,user_id)
VALUES ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','11111111-1111-4111-8111-111111111111');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
VALUES (digest(repeat('7',64),'sha256'),'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb',
    '11111111-1111-4111-8111-111111111111',clock_timestamp()+interval '15 minutes');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id)
VALUES ('recovery','1.0','restore-private-state','mcp-english',1,'en-US',
    'Recovery source lesson','Approved MCP fixture in English.',
    ARRAY['https://example.invalid/mcp'],'63000000-0063-4063-8063-000000000063');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES ('recovery','1.0','mcp-english','en-US',1,'mcp-verification','Synthetic fixture for scoped MCP');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id)
VALUES ('recovery','1.0','restore-private-state','mcp-wire-pressure',1,'pt-BR',
    'Synthetic stdio delivery fixture',repeat(chr(1),58000),
    ARRAY['https://example.invalid/mcp'],'63000000-0063-4063-8063-000000000064');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES ('recovery','1.0','mcp-wire-pressure','pt-BR',1,'mcp-verification','Synthetic fixture for bounded stdio');
SQL
program=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='recovery'")
db_port=$(docker port "$name" 5432/tcp | sed -nE 's/^127\.0\.0\.1:([0-9]+)$/\1/p')
[[ $db_port =~ ^[0-9]+$ ]]
binary="$PWD/target/debug/matrix-mcp"
owner=$(printf 'd%.0s' {1..64})
other=$(printf 'e%.0s' {1..64})
other_membership=$(printf '7%.0s' {1..64})
wrong_grant=$(printf '0%.0s' {1..64})
consent() {
    local session=$1
    shift
    MATRIX_SESSION_TOKEN="$session" \
        MATRIX_MCP_CONSENT_DATABASE_URL="postgres://mcp_consent_smoke:$password@127.0.0.1:$db_port/postgres" \
        "$binary" "$@"
}
runtime() {
    local grant=$1
    shift
    MATRIX_MCP_GRANT_TOKEN="$grant" \
        MATRIX_MCP_DATABASE_URL="postgres://mcp_runtime_smoke:$password@127.0.0.1:$db_port/postgres" \
        "$binary" "$@"
}
refused() {
    if "$@" >"$tmp/denied" 2>"$tmp/error"; then
        echo 'An unauthorized MCP operation unexpectedly succeeded' >&2
        return 1
    fi
    [[ ! -s "$tmp/denied" ]]
}
refused consent "$owner" consent "$program" pt-BR
consent "$owner" consent "$program" pt-BR --confirm >"$tmp/owner"
consent "$other" consent "$program" en-US --confirm >"$tmp/other"
grant=$(jq -er '.token | select(test("^[a-f0-9]{64}$"))' "$tmp/owner")
grant_id=$(jq -er '.grant_id | select(test("^[a-f0-9-]{36}$"))' "$tmp/owner")
english_grant=$(jq -er '.token | select(test("^[a-f0-9]{64}$"))' "$tmp/other")
english_id=$(jq -er '.grant_id | select(test("^[a-f0-9-]{36}$"))' "$tmp/other")
portuguese_uri=matrix-learning://lessons/48480000-0000-4000-8000-000000000048
english_uri=matrix-learning://lessons/63000000-0063-4063-8063-000000000063
jq -e --arg program "$program" \
    '.status=="created" and .program_id==$program and .locale=="pt-BR"' "$tmp/owner" >/dev/null
runtime "$grant" list >"$tmp/list"
jq -e --arg uri "$portuguese_uri" --arg foreign "$english_uri" \
    '.ttlMs==0 and .cacheScope=="private" and
     any(.resources[]; .uri==$uri and .mimeType=="application/json") and
     all(.resources[]; .uri!=$foreign)' "$tmp/list" >/dev/null
runtime "$grant" read "$portuguese_uri" >"$tmp/read"
jq -e --arg uri "$portuguese_uri" --arg program "$program" '
    .ttlMs==0 and .cacheScope=="private" and
    (.contents[0] | .uri==$uri and .mimeType=="application/json") and
    (.contents[0].text | fromjson | .program_id==$program and .locale=="pt-BR" and
      .edition_id=="48480000-0000-4000-8000-000000000048" and
      .body=="Conteúdo sintético complementar." and .sources==["https://example.invalid/recovery"])' \
    "$tmp/read" >/dev/null
runtime "$english_grant" read "$english_uri" | jq -e \
    '.contents[0].text | fromjson | .locale=="en-US" and .body=="Approved MCP fixture in English."' >/dev/null
refused runtime "$grant" read "$english_uri"
refused runtime "$english_grant" read "$portuguese_uri"
refused runtime "$grant" read 'file:///etc/hosts'
refused runtime "$grant" list 'invalid-cursor'
refused runtime "$wrong_grant" list
TEST_MCP_DATABASE_URL="postgres://mcp_runtime_smoke:$password@127.0.0.1:$db_port/postgres" \
TEST_MCP_ADMIN_URL="postgres://postgres:$password@127.0.0.1:$db_port/postgres" \
TEST_MCP_GRANT_TOKEN="$grant" \
TEST_MCP_DELIVERY_EDITION=63000000-0063-4063-8063-000000000064 \
    cargo test --locked -p matrix-mcp --test stdio_delivery -- --ignored
refused consent "$other" revoke "$grant_id"
refused consent "$other_membership" revoke "$grant_id"
consent "$other" revoke "$english_id" | jq -e '.status=="revoked"' >/dev/null
refused runtime "$english_grant" read "$english_uri"

# The still-live Portuguese credential must respect a new strict attempt for
# the same person under a different membership.
[[ $(db -c "SELECT status FROM examination.start_attempt(repeat('7',64),'90000000-2222-4000-8000-000000000029')") == created ]]
refused runtime "$grant" list
refused runtime "$grant" read "$portuguese_uri"
refused consent "$owner" consent "$program" pt-BR --confirm
consent "$owner" revoke "$grant_id" | jq -e '.status=="revoked"' >/dev/null
consent "$owner" revoke "$grant_id" | jq -e '.status=="revoked"' >/dev/null
printf '%s\n' 'MCP stdio discovery, consent, scoped reads, revocation and cross-membership strict examination passed.'

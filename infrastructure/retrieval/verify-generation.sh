#!/usr/bin/env bash
# Runs against a disposable PostgreSQL instance and a caller-provided local model.
set -euo pipefail
cd "$(dirname "$0")/../.."
unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
if [[ $# != 3 || ! $1 =~ ^http://127\.0\.0\.1:[0-9]+$ ||
      ! $2 =~ ^[A-Za-z0-9._/-]+:[A-Za-z0-9._-]+$ || ! $3 =~ ^[0-9a-f]{64}$ ]]; then
    echo "Usage: $0 http://127.0.0.1:PORT model:tag manifest-digest" >&2
    exit 2
fi
origin=$1
model=$2
digest=$3
registry_id=generation-verification
name="matrix-generation-web-$(uuidgen | tr '[:upper:]' '[:lower:]')"
tmp=$(mktemp -d)
pid=
cleanup() {
    if [[ -n $pid ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi
    if [[ ${VERIFY_GENERATED_DIAGRAM_EDITORS:-0} == 1 ]]; then
        docker rm -fv "$name-excalidraw" "$name-drawio" >/dev/null 2>&1 || true
    fi
    docker rm -fv "$name" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT

password=$(openssl rand -hex 24)
docker run -d --name "$name" -p 127.0.0.1::5432 -e POSTGRES_PASSWORD="$password" \
    matrix-learning-postgres:17.12 postgres -c shared_preload_libraries=pg_cron,pg_stat_statements \
    -c cron.use_background_workers=on >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "$@"; }
for ((step=0;step<60;step++)); do
    if [[ $(db -c "SELECT (SELECT count(*) FROM pg_extension)=10" 2>/dev/null) == t ]]; then break; fi
    sleep 0.25
done
for migration in migrations/*.sql; do db < "$migration" >/dev/null; done
db < infrastructure/postgres/app-seed.sql >/dev/null
db -v password="$password" -v id="$registry_id" -v model="$model" -v digest="$digest" <<'SQL'
CREATE ROLE generation_web_smoke LOGIN PASSWORD :'password';
CREATE ROLE generation_worker_smoke LOGIN PASSWORD :'password';
GRANT USAGE ON SCHEMA examination,retrieval,content,catalog,memory,identity,workspace TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION examination.begin_web_request(text,text,uuid),
    examination.finish_web_request(text,uuid) TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION retrieval.enqueue_generation(text,uuid,uuid,text,text,boolean),
    retrieval.read_generation(text,uuid,uuid),retrieval.read_evidence_context(text,uuid),
    retrieval.library_generations(text,uuid),
    retrieval.verified_generation_claim(text,uuid,uuid,smallint),
    retrieval.generation_model_available(text) TO generation_web_smoke;
GRANT SELECT ON content.approved_edition,catalog.public_program TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION catalog.can_manage_programs(text),catalog.author_program(text,uuid),
    curriculum.author_objectives(text,uuid,text),
    content.author_store_lesson(text,uuid,text,text,text,integer,text,text,text,text[]),
    content.author_lesson(text,uuid,uuid),content.reviewer_edition(text,uuid,uuid),
    content.approve_browser_edition(text,uuid,uuid,text,text),
    content.generated_lesson_source(text,uuid,uuid,smallint),
    content.create_generated_lesson(text,uuid,uuid,smallint,uuid,jsonb,text,text,text),
    content.lesson_generation_provenance(text,uuid,uuid)
    TO generation_web_smoke;
GRANT USAGE ON SCHEMA curriculum TO generation_web_smoke;
GRANT USAGE ON SCHEMA agent_memory TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION agent_memory.list_claims(text),agent_memory.focus_claim(text,uuid,uuid),
    agent_memory.remember_claim(text,uuid,uuid,smallint,uuid,smallint,jsonb),
    agent_memory.forget_claim(text,uuid) TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION identity.resolve_session(text),
    memory.generation_card_source(text,uuid,uuid,smallint),
    memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint)
    TO generation_web_smoke;
GRANT SELECT ON memory.card,memory.schedule TO generation_web_smoke;
GRANT SELECT,INSERT ON memory.review TO generation_web_smoke;
GRANT SELECT (card_id,width,height,description) ON memory.visual_card TO generation_web_smoke;
GRANT SELECT,INSERT ON workspace.diagram_revision TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION workspace.create_generation_diagram(text,uuid,uuid,smallint,text,uuid,jsonb,text)
    TO generation_web_smoke;
GRANT USAGE ON SCHEMA retrieval TO generation_worker_smoke;
GRANT EXECUTE ON FUNCTION retrieval.claim_generation(),
    retrieval.read_generation_sources(uuid,uuid),
    retrieval.finish_generation(uuid,uuid,text,jsonb) TO generation_worker_smoke;
INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest)
VALUES (:'id',:'model',:'digest');
SQL
if [[ ${VERIFY_GENERATED_LESSON_DRAFTS:-0} == 1 ]]; then
    db <<'SQL'
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id)
SELECT tenant_id,user_id FROM identity.session
WHERE token_hash=public.digest(repeat('d',64),'sha256');
SQL
fi
program=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='recovery'")

db_port=$(docker port "$name" 5432/tcp | sed -nE 's/^127\.0\.0\.1:([0-9]+)$/\1/p')
if [[ ${VERIFY_GENERATED_DIAGRAM_EDITORS:-0} == 1 ]]; then
    docker build -q -t matrix-learning-excalidraw:0.18.1 integrations/excalidraw >/dev/null
    docker run -d --name "$name-excalidraw" -e 'PLATFORM_ORIGIN=http://127.0.0.1:*' \
        -p 127.0.0.1::8080 matrix-learning-excalidraw:0.18.1 >/dev/null
    port=$(docker port "$name-excalidraw" 8080/tcp | cut -d: -f2)
    export EXCALIDRAW_ORIGIN="http://localhost:$port"
    docker run -d --name "$name-drawio" -p 127.0.0.1::8080 \
        jgraph/drawio@sha256:9911eb718f41ad68bd5f348f1c8ae4c54e032580d12b1c0a6bb65982f4e04576 >/dev/null
    port=$(docker port "$name-drawio" 8080/tcp | cut -d: -f2)
    export DRAWIO_ORIGIN="http://localhost:$port"
    for editor_origin in "$EXCALIDRAW_ORIGIN" "$DRAWIO_ORIGIN"; do
        for ((step=0;step<60;step++)); do
            if curl --noproxy '*' -fs "$editor_origin/" >/dev/null; then break; fi
            sleep 0.5
        done
        curl --noproxy '*' -fs "$editor_origin/" >/dev/null
    done
fi
start_server() {
    local configured_model=${1-$registry_id}
    local environment=(-u RETRIEVAL_EMBEDDING_MODEL -u RETRIEVAL_OLLAMA_ORIGIN
        -u EXAM_GRADING_DATABASE_URL -u RETRIEVAL_GENERATION_MODEL
        -u HTTP_METRICS_DATABASE_URL -u HTTP_METRICS_INTERVAL_SECONDS)
    if [[ -n $configured_model ]]; then environment+=("RETRIEVAL_GENERATION_MODEL=$configured_model"); fi
    DATABASE_URL="postgres://generation_web_smoke:$password@127.0.0.1:$db_port/postgres" \
        LISTEN_ADDR=127.0.0.1:0 RETRIEVAL_GRAPH_ENABLED=false env "${environment[@]}" \
        target/debug/learning-server >"$tmp/server" 2>&1 &
    pid=$!
    local step
    for ((step=0;step<60;step++)); do
        base=$(sed -nE 's/^Listening on (127\.0\.0\.1:[0-9]+)$/http:\/\/\1/p' "$tmp/server")
        if [[ -n $base ]]; then return; fi
        sleep 0.25
    done
    cat "$tmp/server" >&2
    return 1
}
start_server

owner=$(printf 'd%.0s' {1..64})
foreign=$(printf 'e%.0s' {1..64})
strict=$(printf 'f%.0s' {1..64})
evidence=48480000-0000-4000-8000-000000000049
receipt=$(uuidgen | tr '[:upper:]' '[:lower:]')
collection="$base/api/retrieval/evidence-sets/$evidence/generations"
question='Qual é o conteúdo complementar?'
request=$(jq -cn --arg id "$receipt" --arg question "$question" \
    '{request_id:$id,question:$question,consent:true}')
check_status() {
    local expected=$1 url=$2 actual
    shift 2
    actual=$(curl --noproxy '*' --max-time 15 -sS -o "$tmp/body" -D "$tmp/headers" \
        -w '%{http_code}' "$@" "$url")
    if [[ $actual != "$expected" ]]; then
        echo "Expected HTTP $expected, received $actual" >&2
        return 1
    fi
    grep -iq '^cache-control: private, no-store' "$tmp/headers"
}
post() {
    local expected=$1 token=$2 body=$3
    check_status "$expected" "$collection" --cookie "__Host-matrix=$token" \
        -H 'Content-Type: application/json' --data "$body"
}

post 503 "$owner" "$request"
check_status 200 "$base/pt-BR/library/evidence/$evidence/generate" --cookie "__Host-matrix=$owner"
if grep -Fq 'Solicitar rascunho' "$tmp/body"; then
    echo 'The unapproved model presents a consent form.' >&2
    exit 1
fi

db -v id="$registry_id" -v model="$model" -v digest="$digest" <<'SQL'
-- Instrument an isolated functional fixture with synthetic approval metadata.
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('52520000-0000-4000-8000-000000000052',:'model',:'digest','grounded-draft/1',
        repeat('a',64),repeat('b',64),repeat('c',64),repeat('d',64),'Synthetic functional fixture');
UPDATE retrieval.generation_model SET enabled=true,approval_id='52520000-0000-4000-8000-000000000052'
WHERE model_id=:'id';
SQL

post 403 "$owner" "$(jq -c '.consent=false' <<<"$request")"
post 423 "$strict" "$request"
post 404 "$foreign" "$request"
post 202 "$owner" "$request"
jq -e --arg id "$receipt" --arg evidence "$evidence" --arg model "$registry_id" '
    .id==$id and .evidence_id==$evidence and .state=="queued" and .model_id==$model
    and (has("question")|not) and (has("answer")|not)' "$tmp/body" >/dev/null
post 202 "$owner" "$request"
post 409 "$owner" "$(jq -c '.question="A different consented question"' <<<"$request")"
check_status 404 "$collection/$receipt" --cookie "__Host-matrix=$foreign"

kill "$pid"
wait "$pid" 2>/dev/null || true
pid=
start_server
collection="$base/api/retrieval/evidence-sets/$evidence/generations"
check_status 200 "$collection/$receipt" --cookie "__Host-matrix=$owner"
jq -e '.state=="queued"' "$tmp/body" >/dev/null

DATABASE_URL="postgres://generation_worker_smoke:$password@127.0.0.1:$db_port/postgres" \
    RETRIEVAL_GENERATION_OLLAMA_ORIGIN="$origin" target/debug/generation-worker --once
check_status 200 "$collection/$receipt" --cookie "__Host-matrix=$owner"
jq -e '
    .state=="completed" and .answer.policy=="grounded-draft/1" and .answer.status=="answered"
    and (.answer.claims|length)>=1 and (.answer.claims|length)<=2
    and all(.answer.claims[]; .citation=="S2" and .source_id=="48480000-0000-4000-8000-000000000048"
        and .revision==1 and (.content_hash|test("^[0-9a-f]{64}$"))
        and ("Conteúdo sintético complementar."[.start:.end])==.quote)
    and (has("question")|not)' "$tmp/body" >/dev/null

[[ $(db -c "SELECT NOT has_function_privilege('generation_web_smoke','retrieval.claim_generation()','EXECUTE')
AND NOT has_function_privilege('generation_web_smoke','retrieval.read_generation_sources(uuid,uuid)','EXECUTE')
AND has_function_privilege('generation_worker_smoke','retrieval.read_generation_sources(uuid,uuid)','EXECUTE')
AND NOT has_table_privilege('generation_worker_smoke','workspace.note','SELECT')
AND NOT has_table_privilege('generation_worker_smoke','agent_tools.execution','SELECT')
AND NOT has_table_privilege('generation_web_smoke','agent_tools.execution','SELECT')
AND NOT has_schema_privilege('generation_worker_smoke','agent_tools','USAGE')
AND NOT has_schema_privilege('generation_web_smoke','agent_tools','USAGE')
AND NOT has_function_privilege('generation_web_smoke','retrieval.finish_generation(uuid,uuid,text,jsonb)','EXECUTE')
AND NOT has_function_privilege('generation_worker_smoke','retrieval.enqueue_generation(text,uuid,uuid,text,text,boolean)','EXECUTE')
AND NOT has_function_privilege('generation_worker_smoke','retrieval.read_generation(text,uuid,uuid)','EXECUTE')") == t ]]
[[ $(db -v receipt="$receipt" <<'SQL'
SELECT state='completed' AND question IS NULL AND session_hash IS NULL
FROM retrieval.generation_job WHERE receipt_id=:'receipt'::uuid;
SQL
) == t ]]
[[ $(db -v receipt="$receipt" <<'SQL'
SELECT count(*)=1 AND min(execution.tool_id)='learning.read_approved_passages'
  AND min(execution.tool_version)=1 AND min(execution.source_count)=1
  AND count(execution.executed_at)=1
FROM agent_tools.execution execution
JOIN retrieval.generation_job job ON job.job_id=execution.job_id
WHERE job.receipt_id=:'receipt'::uuid;
SQL
) == t ]]
db < tests/sql/grounded-generation.sql >/dev/null

empty_evidence=$(uuidgen | tr '[:upper:]' '[:lower:]')
[[ $(db -v evidence="$empty_evidence" <<'SQL'
SELECT retrieval.save_evidence_set(repeat('d',64),:'evidence'::uuid,
  '{"locale":"pt-BR","program":null,"curriculum":null,
    "channels":{"lexical":true,"graph":false,"semantic":false},
    "embedding_model_id":null,"embedding_model_digest":null,"items":[]}'::jsonb
)->>'status';
SQL
) == created ]]
empty_receipt=$(uuidgen | tr '[:upper:]' '[:lower:]')
collection="$base/api/retrieval/evidence-sets/$empty_evidence/generations"
post 202 "$owner" "$(jq -c --arg id "$empty_receipt" '.request_id=$id' <<<"$request")"
DATABASE_URL="postgres://generation_worker_smoke:$password@127.0.0.1:$db_port/postgres" \
    RETRIEVAL_GENERATION_OLLAMA_ORIGIN=http://127.0.0.1:1 target/debug/generation-worker --once
check_status 200 "$collection/$empty_receipt" --cookie "__Host-matrix=$owner"
jq -e '.state=="completed" and .answer.status=="insufficient_evidence" and .answer.claims==[]' \
    "$tmp/body" >/dev/null
check_status 200 "$base/pt-BR/library/evidence/$empty_evidence/generations/$empty_receipt" --cookie "__Host-matrix=$owner"
grep -Fq 'Evidências insuficientes' "$tmp/body"
check_status 200 "$base/pt-BR/library/evidence/$empty_evidence/generate" --cookie "__Host-matrix=$owner"
grep -Fq 'Nenhuma aula pública salva' "$tmp/body"

wait_for_sql() {
    local statement=$1 step
    for ((step=0;step<100;step++)); do
        if [[ $(db -c "$statement") == t ]]; then return; fi
        sleep 0.1
    done
    echo 'Generation lock experiment missed its synchronization condition.' >&2
    return 1
}

collection="$base/api/retrieval/evidence-sets/$evidence/generations"
race_receipt=$(uuidgen | tr '[:upper:]' '[:lower:]')
post 202 "$owner" "$(jq -c --arg id "$race_receipt" '.request_id=$id' <<<"$request")"
IFS=$'\t' read -r claim same_transaction_denied < <(db -F $'\t' <<'SQL'
SET ROLE generation_worker_smoke;
WITH claimed AS MATERIALIZED (SELECT retrieval.claim_generation() job)
SELECT claimed.job,
  retrieval.read_generation_sources(
    (claimed.job->>'job_id')::uuid,(claimed.job->>'lease')::uuid
  ) IS NULL
FROM claimed;
SQL
)
[[ $same_transaction_denied == t ]]
race_job=$(jq -er '.job_id | select(test("^[a-f0-9-]{36}$"))' <<<"$claim")
race_lease=$(jq -er '.lease | select(test("^[a-f0-9-]{36}$"))' <<<"$claim")
[[ $(db -v job="$race_job" -v lease="$race_lease" <<'SQL'
SET ROLE generation_worker_smoke;
BEGIN;
SELECT jsonb_array_length(retrieval.read_generation_sources(:'job'::uuid,:'lease'::uuid));
ROLLBACK;
SQL
) == 1 ]]
[[ $(db -v job="$race_job" <<'SQL'
SELECT count(*)=1 AND count(execution.executed_at)=0 AND min(execution.source_count)=1
FROM agent_tools.execution execution WHERE execution.job_id=:'job'::uuid;
SQL
) == t ]]
race_sources=$(db -v job="$race_job" -v lease="$race_lease" <<'SQL'
SET ROLE generation_worker_smoke;
SELECT retrieval.read_generation_sources(:'job'::uuid,:'lease'::uuid);
SQL
)
jq -e 'length==1 and .[0].citation=="S2"
  and .[0].excerpt=="Conteúdo sintético complementar."' <<<"$race_sources" >/dev/null
mkfifo "$tmp/release"
exec 3<>"$tmp/release"
db -v lease="$race_lease" <"$tmp/release" >"$tmp/blocker" 2>&1 &
blocker=$!
printf '%s\n' "SET application_name='generation-permit-held'; BEGIN;" \
    "SELECT id FROM examination.web_request_permit WHERE id=:'lease'::uuid FOR UPDATE;" >&3
wait_for_sql "SELECT EXISTS (SELECT FROM pg_stat_activity WHERE application_name='generation-permit-held' AND state='idle in transaction')"
db -v job="$race_job" <<'SQL'
UPDATE retrieval.generation_job SET lease_expires_at=clock_timestamp()+interval '4 seconds'
WHERE job_id=:'job'::uuid;
SQL
db -v job="$race_job" -v lease="$race_lease" >"$tmp/finish" 2>&1 <<'SQL' &
SET application_name='generation-finishing';
SET statement_timeout='15s';
SET ROLE generation_worker_smoke;
SELECT retrieval.finish_generation(:'job'::uuid,:'lease'::uuid,'completed',
    '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb);
SQL
finishing=$!
wait_for_sql "SELECT EXISTS (SELECT FROM pg_stat_activity WHERE application_name='generation-finishing' AND wait_event_type='Lock')"
wait_for_sql "SELECT lease_expires_at<=clock_timestamp() FROM retrieval.generation_job WHERE job_id='$race_job'::uuid"
printf '%s\n' 'COMMIT;' '\q' >&3
exec 3>&-
wait "$blocker"
wait "$finishing"
grep -Fxq lost "$tmp/finish"
[[ $(db -v job="$race_job" -v lease="$race_lease" <<'SQL'
SELECT job.state='leased' AND job.answer IS NULL
  AND EXISTS(SELECT FROM examination.web_request_permit WHERE id=:'lease'::uuid)
FROM retrieval.generation_job job WHERE job.job_id=:'job'::uuid;
SQL
) == t ]]
echo "Queued consent survived a server restart. Local inference, exact cited claims, restricted grants and late-publication rollback passed."

# Clear the failed experiment's synthetic in-flight lease before the learner flow.
english_evidence=50510000-0000-4000-8000-000000000051
db -v job="$race_job" -v lease="$race_lease" -v evidence="$english_evidence" <<'SQL'
DELETE FROM retrieval.generation_job WHERE job_id=:'job'::uuid;
DELETE FROM examination.web_request_permit WHERE id=:'lease'::uuid;
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id)
VALUES('recovery','1.0','restore-private-state','physical-restore-reference',1,'en-US',
    'Recovery reference','The supplementary content is synthetic.',
    ARRAY['https://example.invalid/recovery'],'50510000-0000-4000-8000-000000000050');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES('recovery','1.0','physical-restore-reference','en-US',1,'generation-verification','Bilingual library fixture');
SELECT retrieval.save_evidence_set(repeat('d',64),:'evidence'::uuid,
    jsonb_build_object('locale','en-US','program','recovery','curriculum','1.0',
        'channels','{"lexical":true,"graph":false,"semantic":false}'::jsonb,
        'embedding_model_id',NULL,'embedding_model_digest',NULL,
        'items',jsonb_build_array(jsonb_build_object('kind','lesson','source_id',source.source_id,
            'revision',source.revision,'content_hash',retrieval.lesson_embedding_input_hash(source.title,source.body),
            'channel_ranks','[{"channel":"lexical","rank":1}]'::jsonb,'graph_path',NULL))))->>'status'
FROM retrieval.authorized_source source
WHERE source.kind='lesson' AND source.source_id='50510000-0000-4000-8000-000000000050';
-- Keep the review queue deterministic for the newly confirmed card.
UPDATE memory.card card SET created_at=clock_timestamp()+interval '1 day'
WHERE NOT EXISTS(SELECT FROM memory.review review WHERE review.card_id=card.id);
SQL
TEST_BASE_URL="$base" TEST_SESSION="$owner" TEST_SECOND_SESSION="$foreign" TEST_STRICT_SESSION="$strict" \
    TEST_COMPLETED_GENERATION_RECEIPT="$receipt" TEST_ENGLISH_EVIDENCE_ID="$english_evidence" \
    TEST_GENERATION_BROWSER_RECEIPT_FILE="$tmp/browser-receipt.json" TEST_GENERATION_PROGRAM="$program" \
    node tests/browser/library-generation.mjs
browser_receipt=$(jq -er --arg evidence "$evidence" '
    select(.evidence_id==$evidence) | .receipt_id | select(test("^[a-f0-9-]{36}$"))' "$tmp/browser-receipt.json")
generated_card=$(jq -er '.card_id | select(test("^[a-f0-9-]{36}$"))' "$tmp/browser-receipt.json")
[[ $(db -v card="$generated_card" -v receipt="$receipt" <<'SQL'
SELECT EXISTS(
    SELECT FROM memory.generated_card lineage
    JOIN retrieval.generation_job job USING(job_id)
    JOIN memory.card card ON card.id=lineage.card_id
    JOIN memory.review review ON review.card_id=card.id AND review.sequence=1
    WHERE card.id=:'card'::uuid AND job.receipt_id=:'receipt'::uuid AND lineage.claim_ordinal=1
      AND card.target=0.91::real AND review.target=card.target AND review.rating=3
) AND (SELECT count(*) FROM memory.review WHERE card_id=:'card'::uuid)=1
AND NOT has_table_privilege('generation_web_smoke','memory.generated_card','SELECT')
AND NOT has_function_privilege('generation_worker_smoke',
 'memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint)','EXECUTE');
SQL
) == t ]]
if [[ ${VERIFY_GENERATED_DIAGRAM_EDITORS:-0} == 1 ]]; then
    [[ $(db -v receipt="$receipt" <<'SQL'
SELECT count(*)=2 AND count(DISTINCT lineage.provider)=2
FROM workspace.generated_diagram lineage JOIN retrieval.generation_job job USING(job_id)
WHERE job.receipt_id=:'receipt'::uuid;
SQL
) == t ]]
fi
DATABASE_URL="postgres://generation_worker_smoke:$password@127.0.0.1:$db_port/postgres" \
    RETRIEVAL_GENERATION_OLLAMA_ORIGIN="$origin" target/debug/generation-worker --once
check_status 200 "$collection/$browser_receipt" --cookie "__Host-matrix=$owner"
jq -e '.state=="completed" and .answer.status=="answered" and any(.answer.claims[]; .citation=="S2")' \
    "$tmp/body" >/dev/null
check_status 200 "$base/pt-BR/library/evidence/$evidence/generations/$browser_receipt" --cookie "__Host-matrix=$owner"
grep -Fq 'Conteúdo sintético complementar.' "$tmp/body"
echo 'The browser-submitted draft completed and its own receipt displayed the verified quote.'
if [[ ${VERIFY_AGENT_MEMORY:-0} == 1 ]]; then
    expired_memory=64000000-0064-4064-8064-000000000065
    [[ $(db -v evidence="$evidence" -v receipt="$browser_receipt" -v memory="$expired_memory" <<'SQL'
SELECT agent_memory.remember_claim(repeat('d',64),:'evidence'::uuid,:'receipt'::uuid,
    1::smallint,:'memory'::uuid,7::smallint,
    retrieval.verified_generation_claim(repeat('d',64),:'evidence'::uuid,:'receipt'::uuid,1::smallint)->'source');
SQL
) == created ]]
    db -v memory="$expired_memory" <<'SQL' >/dev/null
UPDATE agent_memory.claim
SET created_at=statement_timestamp()-interval '8 days',expires_at=statement_timestamp()-interval '1 day'
WHERE memory_id=:'memory'::uuid;
CREATE ROLE generation_memory_cron_smoke LOGIN;
GRANT USAGE ON SCHEMA cron,agent_memory TO generation_memory_cron_smoke;
GRANT EXECUTE ON FUNCTION agent_memory.expire_claims(integer) TO generation_memory_cron_smoke;
SET ROLE generation_memory_cron_smoke;
SELECT cron.schedule('generation-memory-expiry','1 second','SELECT agent_memory.expire_claims(64)');
SQL
    expired_purged=false
    for ((step=0;step<30;step++)); do
        if [[ $(db -v memory="$expired_memory" <<'SQL'
SELECT NOT EXISTS(SELECT FROM agent_memory.claim WHERE memory_id=:'memory'::uuid)
   AND EXISTS(SELECT FROM agent_memory.claim_tombstone WHERE memory_id=:'memory'::uuid)
   AND EXISTS(SELECT FROM cron.job_run_details WHERE username='generation_memory_cron_smoke'
              AND status='succeeded');
SQL
) == t ]]; then
            expired_purged=true
            break
        fi
        sleep .25
    done
    if [[ $expired_purged != true ]]; then
        db -c "SELECT status,return_message FROM cron.job_run_details
            WHERE username='generation_memory_cron_smoke' ORDER BY runid DESC LIMIT 3"
        exit 1
    fi
    db -c "SET ROLE generation_memory_cron_smoke; SELECT cron.unschedule('generation-memory-expiry')" >/dev/null
    echo 'A scoped pg_cron worker erased expired memory content and retained its replay fence.'

    db <<'SQL'
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
SELECT public.digest(repeat('7',64),'sha256'),tenant_id,user_id,expires_at
FROM identity.session WHERE token_hash=public.digest(repeat('d',64),'sha256');
SQL
    for projection in focus list; do
        race_memory=$(uuidgen | tr '[:upper:]' '[:lower:]')
        [[ $(db -v evidence="$evidence" -v receipt="$browser_receipt" -v memory="$race_memory" <<'SQL'
SELECT agent_memory.remember_claim(repeat('d',64),:'evidence'::uuid,:'receipt'::uuid,
    1::smallint,:'memory'::uuid,30::smallint,
    retrieval.verified_generation_claim(repeat('d',64),:'evidence'::uuid,:'receipt'::uuid,1::smallint)->'source');
SQL
) == created ]]
        mkfifo "$tmp/memory-$projection-lock"
        exec 3<>"$tmp/memory-$projection-lock"
        db -v evidence="$evidence" -v memory="$race_memory" <&3 >"$tmp/memory-lock" 2>&1 &
        blocker=$!
        printf '%s\n' "SET application_name='generation-memory-lock'; BEGIN;" \
            "SELECT pg_advisory_xact_lock(hashtextextended(jsonb_build_array(tenant_id,learner_id,evidence_id)::text,48)) FROM retrieval.evidence_set WHERE evidence_id=:'evidence'::uuid;" >&3
        wait_for_sql "SELECT EXISTS (SELECT FROM pg_stat_activity WHERE application_name='generation-memory-lock' AND state='idle in transaction')"
        db -v projection="$projection" -v evidence="$evidence" -v memory="$race_memory" >"$tmp/memory-read" 2>&1 <<'SQL' &
SET application_name='generation-memory-read';
SET statement_timeout='15s';
SET ROLE generation_web_smoke;
SELECT CASE WHEN :'projection'='focus'
    THEN agent_memory.focus_claim(repeat('d',64),:'memory'::uuid,:'evidence'::uuid)
        = '{"status":"not_found"}'::jsonb
    ELSE NOT EXISTS(SELECT FROM jsonb_array_elements(
        agent_memory.list_claims(repeat('d',64))->'items') AS entry WHERE entry->>'id'=:'memory')
END;
SQL
        reader=$!
        wait_for_sql "SELECT EXISTS (SELECT FROM pg_stat_activity WHERE application_name='generation-memory-read' AND wait_event='advisory')"
        printf '%s\n' 'SET LOCAL ROLE generation_web_smoke;' \
            "SELECT agent_memory.forget_claim(repeat('7',64),:'memory'::uuid);" 'COMMIT;' '\q' >&3
        exec 3>&-
        wait "$blocker"
        wait "$reader"
        grep -Fxq deleted "$tmp/memory-lock"
        grep -Fxq t "$tmp/memory-read"
    done
    echo 'A memory removed by another session stayed absent from the waiting focus and list reads.'
fi

db -v id="$registry_id" <<'SQL'
UPDATE retrieval.generation_model SET enabled=false WHERE model_id=:'id';
SQL
check_status 200 "$base/pt-BR/library/evidence/$evidence/generate" --cookie "__Host-matrix=$owner"
grep -Fq "generations/$browser_receipt" "$tmp/body"
if grep -Fq 'Solicitar rascunho' "$tmp/body"; then
    echo 'The retired model still presents a consent form.' >&2
    exit 1
fi
check_status 200 "$base/pt-BR/library/evidence/$evidence" --cookie "__Host-matrix=$owner"
if grep -Fq 'Gerar rascunho com IA' "$tmp/body"; then
    echo 'Saved sources still offer a draft after model retirement.' >&2
    exit 1
fi
check_status 200 "$base/pt-BR/library/evidence/$evidence/generations/$browser_receipt" --cookie "__Host-matrix=$owner"
grep -Fq 'Conteúdo sintético complementar.' "$tmp/body"
post 202 "$owner" "$request"
jq -e '.state=="completed"' "$tmp/body" >/dev/null
retired_receipt=$(uuidgen | tr '[:upper:]' '[:lower:]')
post 503 "$owner" "$(jq -c --arg id "$retired_receipt" '.request_id=$id' <<<"$request")"
echo 'Live retirement closes new generation and preserves existing drafts, replay and history.'

db -c "UPDATE catalog.program SET listed=false WHERE program_id='recovery'" >/dev/null
check_status 409 "$base/pt-BR/library/evidence/$evidence/generations/$browser_receipt" --cookie "__Host-matrix=$owner"
grep -Fq 'As fontes mudaram' "$tmp/body"
if grep -Fq 'Conteúdo sintético complementar.' "$tmp/body"; then
    echo 'A withdrawn source was still rendered in its old draft.' >&2
    exit 1
fi
check_status 409 "$base/pt-BR/library/evidence/$evidence/generate" --cookie "__Host-matrix=$owner"
grep -Fq 'As fontes mudaram' "$tmp/body"
check_status 409 "$base/pt-BR/library/evidence/$evidence/generations/$receipt/cards/1" --cookie "__Host-matrix=$owner"
grep -Fq 'As fontes mudaram' "$tmp/body"
check_status 409 "$base/pt-BR/library/evidence/$evidence/generations/$receipt/diagrams/1" --cookie "__Host-matrix=$owner"
grep -Fq 'As fontes mudaram' "$tmp/body"
check_status 409 "$base/pt-BR/library/evidence/$evidence/generations/$receipt/lesson-drafts/1" --cookie "__Host-matrix=$owner"
grep -Fq 'As fontes mudaram' "$tmp/body"
if [[ ${VERIFY_AGENT_MEMORY:-0} == 1 ]]; then
    memory_id=$(jq -er '.agent_memory.id | select(test("^[a-f0-9-]{36}$"))' "$tmp/browser-receipt.json")
    check_status 200 "$base/pt-BR/library/memory/export" --cookie "__Host-matrix=$owner"
    jq -e --arg id "$memory_id" '.items==[] and any(.unavailable[]; .id==$id and (has("source")|not))' \
        "$tmp/body" >/dev/null
    check_status 409 "$base/pt-BR/library/evidence/$evidence/generate?memory=$memory_id" \
        --cookie "__Host-matrix=$owner"
fi
db -c "UPDATE catalog.program SET listed=true WHERE program_id='recovery'" >/dev/null
[[ $(db -v evidence="$english_evidence" <<'SQL'
SELECT retrieval.delete_evidence_set(repeat('d',64),:'evidence'::uuid);
SQL
) == deleted ]]
check_status 410 "$base/en-US/library/evidence/$english_evidence/generate" --cookie "__Host-matrix=$owner"
grep -Fq 'Source set removed' "$tmp/body"
[[ $(db -v evidence="$evidence" -v card="$generated_card" <<'SQL'
SELECT retrieval.delete_evidence_set(repeat('d',64),:'evidence'::uuid);
SELECT NOT EXISTS(SELECT FROM memory.generated_card WHERE card_id=:'card'::uuid)
   AND EXISTS(SELECT FROM memory.card WHERE id=:'card'::uuid)
   AND (SELECT count(*) FROM memory.review WHERE card_id=:'card'::uuid)=1;
SQL
) == $'deleted\nt' ]]
check_status 410 "$base/pt-BR/library/evidence/$evidence/generations/$receipt/cards/1" --cookie "__Host-matrix=$owner"
grep -Fq 'Conjunto de fontes removido' "$tmp/body"
check_status 410 "$base/pt-BR/library/evidence/$evidence/generations/$receipt/diagrams/1" --cookie "__Host-matrix=$owner"
grep -Fq 'Conjunto de fontes removido' "$tmp/body"
check_status 410 "$base/pt-BR/library/evidence/$evidence/generations/$receipt/lesson-drafts/1" --cookie "__Host-matrix=$owner"
grep -Fq 'Conjunto de fontes removido' "$tmp/body"
if [[ ${VERIFY_AGENT_MEMORY:-0} == 1 ]]; then
    check_status 200 "$base/pt-BR/library/memory/export" --cookie "__Host-matrix=$owner"
    jq -e '.items==[] and .unavailable==[]' "$tmp/body" >/dev/null
    echo 'Memory projection hid withdrawn content and evidence deletion removed the attached memory.'
fi
if [[ ${VERIFY_GENERATED_LESSON_DRAFTS:-0} == 1 ]]; then
    generated_edition=$(jq -er '.generated_lesson.edition | select(test("^[a-f0-9-]{36}$"))' "$tmp/browser-receipt.json")
    [[ $(db -v edition="$generated_edition" -v receipt="$receipt" -v program="$program" <<'SQL'
SELECT EXISTS(SELECT FROM content.approved_edition WHERE edition_id=:'edition'::uuid)
   AND EXISTS(SELECT FROM content.browser_review_event WHERE edition_id=:'edition'::uuid
              AND actor_user_id='22222222-2222-4222-8222-222222222222')
   AND NOT EXISTS(SELECT FROM retrieval.generation_job WHERE receipt_id=:'receipt'::uuid)
   AND content.lesson_generation_provenance(
       repeat('e',64),:'program'::uuid,:'edition'::uuid)->>'receipt_id'=:'receipt';
SQL
) == t ]]
    check_status 200 "$base/pt-BR/review/programs/$program/lessons/$generated_edition" --cookie "__Host-matrix=$foreign"
    grep -Fq 'Conteúdo sintético complementar.' "$tmp/body"
    echo 'Independent approval and exact editorial provenance survived deletion of the private generation.'
fi
if [[ ${VERIFY_GENERATED_DIAGRAM_EDITORS:-0} == 1 ]]; then
    [[ $(db <<'SQL'
SELECT NOT EXISTS(SELECT FROM workspace.generated_diagram)
  AND (SELECT count(*) FROM workspace.diagram_revision
       WHERE edition_id='48480000-0000-4000-8000-000000000048')=4;
SQL
) == t ]]
fi
echo 'Stale history and draft pages withhold quotes, and deleted evidence receives a recovery page.'

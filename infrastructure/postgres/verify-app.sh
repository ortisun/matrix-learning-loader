#!/usr/bin/env bash
# Disposable application-schema PITR drill. Uses only uniquely named, network-isolated resources.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
image=${1:-matrix-learning-postgres:17.12}
run_id="matrix-app-pg-$(uuidgen | tr '[:upper:]' '[:lower:]')"
primary="$run_id-primary"
restored="$run_id-restored"
backup="$run_id-backup"
archive="$run_id-archive"
tmp=$(mktemp -d)
cleanup() {
    status=$?
    if [[ $status != 0 ]]; then
        docker logs --tail 30 "$primary" 2>/dev/null || true
        docker logs --tail 40 "$restored" 2>/dev/null || true
    fi
    docker rm -fv "$primary" "$restored" >/dev/null 2>&1 || true
    docker volume rm "$backup" "$archive" >/dev/null 2>&1 || true
    rm -rf "$tmp"
    return "$status"
}
trap cleanup EXIT
sql() {
    docker exec -i "$1" psql -XqAt -v ON_ERROR_STOP=1 -U postgres -d postgres "${@:2}"
}
until_sql() {
    local container=$1 query=$2 seconds
    for ((seconds=0; seconds<90; seconds++)); do
        if [[ $(sql "$container" -c "$query" 2>/dev/null) == t ]]; then return; fi
        sleep 1
    done
    echo "Timed out waiting for application recovery database" >&2
    return 1
}
stage() { printf '\n==> %s\n' "$1"; }

settings=(-c "shared_preload_libraries=pg_cron,pg_stat_statements" -c cron.use_background_workers=on)
stage "Create isolated backup and WAL archive volumes"
docker volume create "$backup" >/dev/null
docker volume create "$archive" >/dev/null
docker run --rm --network none -v "$backup:/backup" -v "$archive:/archive" "$image" \
    sh -ec 'chown postgres:postgres /backup /archive; chmod 700 /backup /archive'

stage "Start isolated PostgreSQL 17.12 primary"
docker run -d --network none --name "$primary" -e POSTGRES_PASSWORD="$(uuidgen)" \
    -v "$backup:/backup" -v "$archive:/archive" "$image" postgres "${settings[@]}" \
    -c archive_mode=on -c 'archive_command=test ! -f /archive/%f && cp %p /archive/%f' >/dev/null
until_sql "$primary" "SELECT inet_server_port() IS NULL AND current_setting('listen_addresses')<>'' AND (SELECT count(*) FROM pg_extension)=10"

stage "Apply real application migrations"
for migration in "$root"/migrations/*.sql; do
    printf 'apply %s\n' "$(basename "$migration")"
    sql "$primary" < "$migration" >/dev/null
done

stage "Take and verify physical base backup"
docker exec -u postgres "$primary" pg_basebackup -D /backup -X stream -c fast
docker exec -u postgres "$primary" pg_verifybackup /backup

stage "Commit representative private state and pending work through WAL"
sql "$primary" < "$here/app-seed.sql" >/dev/null
sql "$primary" < "$here/app-generation-seed.sql" >/dev/null
sql "$primary" < "$root/tests/sql/generated-flashcards.sql" >/dev/null
sql "$primary" < "$root/tests/sql/generated-diagrams.sql" >/dev/null
sql "$primary" < "$root/tests/sql/generated-lesson-drafts.sql" >/dev/null
sql "$primary" < "$root/tests/sql/mcp-lesson-access.sql" >/dev/null
sql "$primary" < "$root/tests/sql/agent-memory.sql" >/dev/null
sql "$primary" < "$root/tests/sql/library-generation-history.sql" >/dev/null
sql "$primary" <<'SQL' >/dev/null
CREATE ROLE app_recovery_telemetry_reader;
GRANT USAGE ON SCHEMA telemetry TO app_recovery_telemetry_reader;
GRANT SELECT ON telemetry.http_window,telemetry.worker_queue_sample,telemetry.worker_execution_window,
    telemetry.terminal_window
    TO app_recovery_telemetry_reader;
DO $fixture$
DECLARE
    end_ms bigint := floor(extract(epoch FROM clock_timestamp()) * 1000)::bigint;
BEGIN
    ASSERT telemetry.record_http_window('66000000-0066-4066-8066-000000000066', end_ms-30000, end_ms,
        '[{"operation":"examination","method":"POST","status_class":"2xx","request_count":3,
           "elapsed_us_sum":150010,"buckets":[2,0,0,0,0,1,0,0,0,0,0,0,0]}]'::jsonb)='created';
    ASSERT telemetry.record_worker_execution_window('68000000-0068-4068-8068-000000000068', end_ms-30000, end_ms,
        '[{"workload":"examination_deadline","outcome":"succeeded","run_count":2,
           "elapsed_us_sum":25000,"buckets":[1,0,1,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}]'::jsonb)='created';
    ASSERT telemetry.record_terminal_window('69000000-0069-4069-8069-000000000069', end_ms-30000, end_ms,
        jsonb_build_array(jsonb_build_object('phase','gateway_attach','outcome','attached',
            'sample_count',2,'elapsed_us_sum',4200,'buckets',array_prepend(2,array_fill(0,ARRAY[21])))))='created';
END $fixture$;
SQL
sql "$primary" -c 'GRANT EXECUTE ON FUNCTION retrieval.library_generations(text,uuid),
    content.lesson_generation_provenance(text,uuid,uuid) TO app_recovery_reader' >/dev/null
sql "$primary" -c 'GRANT USAGE ON SCHEMA agent_memory TO app_recovery_reader;
    GRANT EXECUTE ON FUNCTION agent_memory.list_claims(text) TO app_recovery_reader' >/dev/null
sql "$primary" -c 'GRANT EXECUTE ON FUNCTION examination.list_practical_blueprints(text,text),
    examination.read_practical_attempt(text,uuid),
    examination.author_practical_blueprint(text,uuid,uuid) TO app_recovery_reader' >/dev/null
sql "$primary" -c 'GRANT EXECUTE ON FUNCTION simulation.reviewer_scenario(text,uuid),
    simulation.visible_scenario_qualification_status(text,uuid) TO app_recovery_reader' >/dev/null
sql "$primary" -c 'CREATE ROLE app_recovery_qualification;
    GRANT USAGE ON SCHEMA simulation TO app_recovery_qualification;
    GRANT EXECUTE ON FUNCTION simulation.claim_scenario_qualification(uuid),
        simulation.fail_scenario_qualification(uuid,uuid,text) TO app_recovery_qualification' >/dev/null
sql "$primary" <<'SQL' >/dev/null
DO $fixture$
DECLARE
    evidence constant uuid := '48480000-0000-4000-8000-000000000049';
    receipt constant uuid := '50500000-0000-4000-8000-000000000050';
    source jsonb := retrieval.verified_generation_claim(repeat('d',64),evidence,receipt,1::smallint)->'source';
    document constant text := '<mxfile><diagram id="recovery-map" name="Evidence"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="claim" parent="1" vertex="1" value="Recovery draft"><mxGeometry width="200" height="60" as="geometry"/></mxCell><mxCell id="quotation" parent="1" vertex="1" value="Recovery quotation"><mxGeometry x="300" width="200" height="60" as="geometry"/></mxCell><mxCell id="citation" parent="1" edge="1" source="claim" target="quotation" value="cites"><mxGeometry relative="1" as="geometry"/></mxCell></root></mxGraphModel></diagram></mxfile>';
BEGIN
    ASSERT workspace.create_generation_diagram(repeat('d',64),evidence,receipt,1::smallint,
        'drawio','61000000-0061-4061-8061-000000000061',source,document)='created';
END
$fixture$;
DO $fixture$
DECLARE
    evidence constant uuid := '48480000-0000-4000-8000-000000000049';
    receipt constant uuid := '50500000-0000-4000-8000-000000000050';
    source jsonb := content.generated_lesson_source(repeat('d',64),evidence,receipt,1::smallint)->'source';
    program uuid := (source->>'program_id')::uuid;
    outcome text;
    draft_edition uuid;
    material text;
BEGIN
    SELECT draft.status,draft.edition_id INTO STRICT outcome,draft_edition
    FROM content.create_generated_lesson(repeat('d',64),evidence,receipt,1::smallint,
        '62000000-0062-4062-8062-000000000062',source,'recovery-generated-lesson','Recovery model draft',
        'An editor revised this synthetic manuscript before approval.') draft;
    ASSERT outcome='created' AND draft_edition IS NOT NULL;
    SELECT review.material_digest INTO STRICT material
    FROM content.reviewer_edition(repeat('e',64),program,draft_edition) review;
    ASSERT content.approve_browser_edition(repeat('e',64),program,draft_edition,material,
        'Independent synthetic recovery review')='created';
END
$fixture$;
DO $fixture$
DECLARE
    evidence constant uuid := '48480000-0000-4000-8000-000000000049';
    receipt constant uuid := '50500000-0000-4000-8000-000000000050';
    source jsonb := retrieval.verified_generation_claim(repeat('d',64),evidence,receipt,1::smallint)->'source';
BEGIN
    ASSERT agent_memory.remember_claim(repeat('d',64),evidence,receipt,1::smallint,
        '64000000-0064-4064-8064-000000000064',30::smallint,source)='created';
END
$fixture$;
SQL
sql "$primary" <<'SQL' >/dev/null
CREATE ROLE app_recovery_mcp;
GRANT USAGE ON SCHEMA agent_tools TO app_recovery_mcp;
GRANT EXECUTE ON FUNCTION agent_tools.read_mcp_lesson(text,uuid) TO app_recovery_mcp;
SQL
sql "$primary" -c "SELECT agent_tools.consent_mcp_lessons(repeat('d',64),
    (SELECT public_id FROM catalog.program WHERE program_id='recovery'),'pt-BR')" >"$tmp/mcp-grant"
mcp_token=$(jq -er '.token | select(test("^[a-f0-9]{64}$"))' "$tmp/mcp-grant")
mcp_grant=$(jq -er '.grant_id | select(test("^[a-f0-9-]{36}$"))' "$tmp/mcp-grant")
mcp_state() {
    sql "$1" -v token="$mcp_token" <<'SQL'
SET ROLE app_recovery_mcp;
WITH material AS MATERIALIZED (
    SELECT agent_tools.read_mcp_lesson(:'token','48480000-0000-4000-8000-000000000048') AS value
)
SELECT coalesce('mcp-lesson|'||(value->>'locale')||'|'||
       encode(digest(value::text,'sha256'),'hex'),'mcp-lesson|unavailable') FROM material;
SQL
}
mcp_state "$primary" >"$tmp/mcp-source"
grep -Eq '^mcp-lesson\|pt-BR\|[0-9a-f]{64}$' "$tmp/mcp-source"
[[ $(sql "$primary" -c 'SELECT telemetry.capture_worker_queue_sample()') == 6 ]]
sql "$primary" < "$here/app-fingerprint.sql" > "$tmp/source"
grep -Fxq 'schemas|14' "$tmp/source"
grep -Fxq 'records|4|1|2|4|3|3|2|2|2' "$tmp/source"
grep -Eq '^personal-note-graph\|found\|[0-9a-f-]{36}\|explains\|outgoing\|56000000-0000-4000-8000-000000000002\|incoming\|56000000-0000-4000-8000-000000000001\|true\|not_found$' "$tmp/source"
grep -Fxq 'visual-card|93523c595d681e8dfa7e0eea0f9c88ef3ea9042b29a7497852259a6197bc8c15|eb427a58a3ab4489708fd1b4aff7b2acf1aedeb1157d257e52c833b7b1d19a6e|true' "$tmp/source"
grep -Fxq 'visual-card-recall|33333333-3333-4333-8333-333333333333|0|true|true|2|1' "$tmp/source"
grep -Fxq 'pending|1|1' "$tmp/source"
grep -Fxq 'terminal-capture|completed|2026-11-29T11:59:59.500000Z|true|true' "$tmp/source"
grep -Fxq 'role|app_recovery_reader|false' "$tmp/source"
grep -Eq '^generation-approval\|recovery-generation\|true\|false\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^generation-tool\|learning\.read_approved_passages\|1\|1\|1\|true\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^generated-card\|60000000-0060-4060-8060-000000000060\|50500000-0000-4000-8000-000000000050\|1\|1\|3\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^generated-diagram\|drawio\|1\|50500000-0000-4000-8000-000000000050\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^generated-lesson\|50500000-0000-4000-8000-000000000050\|1\|Independent synthetic recovery review\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^agent-memory\|64000000-0064-4064-8064-000000000064\|50500000-0000-4000-8000-000000000050\|[0-9a-f]{64}$' "$tmp/source"
grep -Fxq 'catalog|true|false|0' "$tmp/source"
grep -Eq '^catalog-event\|recovery-draft\|aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa\|11111111-1111-4111-8111-111111111111\|[0-9a-f-]{36}$' "$tmp/source"
grep -Eq '^content-audit\|3\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^listing-audit\|2\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^review-audit\|bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb\|22222222-2222-4222-8222-222222222222\|[0-9a-f-]{36}\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^editorial\|false\|[0-9]+\|1\|Recovery review\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^question-audit\|[0-9a-f-]{36}\|11111111-1111-4111-8111-111111111111\|22222222-2222-4222-8222-222222222222$' "$tmp/source"
grep -Eq '^question-studio\|true\|1\|Recovery question review\|[0-9a-f]{64}\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^blueprint-studio\|true\|true\|1\|920\|strict-theory-closed-book/1\|7250\|1\|recovery-question\|1\|[0-9a-f-]{36}$' "$tmp/source"
grep -Eq '^blueprint-studio-audit\|aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa\|11111111-1111-4111-8111-111111111111\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^practical-exam\|[0-9a-f-]{36}\|180\|completed\|70\|100\|[0-9a-f]{64}\|true$' "$tmp/source"
grep -Eq '^practical-studio\|true\|true\|1\|33333333-3333-4333-8333-333333333333\|1\|88888888-8888-4888-8888-888888888888\|[0-9a-f]{64}\|Synthetic practical publication for recovery$' "$tmp/source"
grep -Eq '^scenario-studio\|recovery-studio-artifact\|1\|180\|true\|false\|[0-9a-f]{64}\|Verify artifact scoring before approval\|[0-9a-f]{64}\|passed$' "$tmp/source"
grep -Eq '^scenario-qualification\|container-artifact-integrity/v1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^scenario-qualification-backlog\|recovery-queued-artifact\|pending\|[0-9a-f]{64}\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^scenario-adoption\|80000000-0080-4080-8080-000000000080\|true\|false\|queued\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^exam-result\|submitted\|1\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Fxq 'exam-saved|history|true|1|true|true' "$tmp/source"
grep -Fxq 'strict-resume|strict-theory-closed-book/1|active|owner|true|1|restricted|true' "$tmp/source"
grep -Eq '^exam-auto\|deadline\|submitted\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Fxq 'exam-auto-due|expired|history|true' "$tmp/source"
grep -Eq '^mistake\|[0-9a-f-]{36}\|practice\|interpretation\|1\|Histórico local do navegador\|Titularidade\|[0-9a-f]{64}\|true$' "$tmp/source"
grep -Eq '^lab-mistake\|[0-9a-f-]{36}\|99999999-9999-4999-8999-999999999999\|procedure\|70\|100\|proof\|70\|100\|[0-9a-f]{64}\|[0-9a-f]{64}\|true$' "$tmp/source"
grep -Eq '^mistake-card\|66666666-3333-4666-8666-666666666666\|[0-9a-f-]{36}\|practice\|0\|true\|true\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^fsrs-review\|66666666-6666-4666-8666-666666666666\|2\|2\|3\|2\|true\|true\|2\|1\|5\|2\|fsrs-rs/7[.]0[.]0\|34\|[0-9a-f]{64}\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^fsrs-schedule\|66666666-6666-4666-8666-666666666666\|2\|2099-01-02T00:00:00.000000Z\|5\|2\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^learner-evidence\|2\|3\|3\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^learner-evidence-trends\|[1-9][0-9]*\|[1-9][0-9]*\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^recall-calibration\|1\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^readiness\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^strict-item-history\|0\|1\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Fxq 'study-baseline|practice|99999999-3333-4999-8999-999999999999' "$tmp/source"
grep -Fxq 'curriculum-prerequisite|restore-private-state|verify-backup' "$tmp/source"
grep -Eq '^prerequisite-review\|[0-9a-f]{64}\|true\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^prerequisite-graph\|restore-private-state\|verify-backup\|1\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^retrieval-evidence\|found\|2\|44444444-4444-4444-8444-444444444444\|restore-private-state\|not_found\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^retrieval-context\|found\|2\|2\|1\|owner-a-final\|restore-private-state\|not_found\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^grounded-generation\|completed\|queued\|S2\|not_found\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^library-generation-history\|found\|2\|queued\|completed\|not_found\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^study-plan\|60000000-0000-4000-8000-000000000036\|1\|1\|2\|33333333-3333-4333-8333-333333333333\|1\|66666666-3333-4666-8666-666666666666\|[0-9a-f]{64}\|true\|true\|lab\|99999999-9999-4999-8999-999999999999$' "$tmp/source"
grep -Eq '^study-upcoming\|7\|1\|0\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^study-calendar\|America/Sao_Paulo\|1\|true\|true\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^authored-content\|browser-1\|1\|Restoring editorial work\|false\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^http-window\|66000000-0066-4066-8066-000000000066\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^worker-queue-sample\|6\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^worker-execution-window\|68000000-0068-4068-8068-000000000068\|[0-9a-f]{64}$' "$tmp/source"
grep -Eq '^terminal-window\|69000000-0069-4069-8069-000000000069\|[0-9a-f]{64}$' "$tmp/source"
grep -Fxq 'owner-a|owner-a-final|1|2|3|completed|1|2' "$tmp/source"
grep -Fxq 'owner-b|owner-b-private|0|0|0|queued|0|0' "$tmp/source"
cat "$tmp/source"

stage "Record recovery point, then simulate destructive application loss"
sql "$primary" -c "SELECT pg_create_restore_point('matrix_application_verified')" >/dev/null
sql "$primary" -c "INSERT INTO simulation.terminal_profile(scenario_fingerprint)
    SELECT digest(specification::text,'sha256') FROM simulation.scenario
    WHERE id='77000000-0077-4077-8077-000000000077'" >/dev/null
sql "$primary" -c "UPDATE simulation.scenario SET approved=false
    WHERE id IN ('79000000-0079-4079-8079-000000000079','80000000-0080-4080-8080-000000000080')" >/dev/null
[[ $(sql "$primary" -c "SELECT examination.author_set_practical_blueprint_availability(repeat('d',64),public_id,
    '75000000-0075-4075-8075-000000000075',1,'76000000-2076-4076-8076-000000000076',false,
    'Synthetic practical withdrawal after recovery point') FROM catalog.program WHERE program_id='recovery'") == changed ]]
sql "$primary" -c "DELETE FROM simulation.attempt WHERE practical_blueprint_id='75000000-0075-4075-8075-000000000075'" >/dev/null
sql "$primary" -c "UPDATE simulation.attempt SET terminal_io_until=NULL WHERE id='99999999-9999-4999-8999-999999999999'" >/dev/null
sql "$primary" -c "DELETE FROM workspace.note; DELETE FROM memory.card; DELETE FROM simulation.submission; DELETE FROM assessment.response; DELETE FROM sources.verification; DELETE FROM examination.attempt WHERE access_profile='strict-theory-closed-book/1' OR blueprint_id='90000000-2222-4000-8000-000000000031'" >/dev/null
sql "$primary" -c "DELETE FROM study_planner.day_plan; DELETE FROM study_planner.preference; DELETE FROM study_planner.calendar_settings" >/dev/null
sql "$primary" -c "DELETE FROM retrieval.generation_job" >/dev/null
sql "$primary" -c "DELETE FROM telemetry.http_window WHERE window_id='66000000-0066-4066-8066-000000000066'" >/dev/null
sql "$primary" -c 'DELETE FROM telemetry.worker_queue_sample' >/dev/null
sql "$primary" -c "DELETE FROM telemetry.worker_execution_window WHERE window_id='68000000-0068-4068-8068-000000000068'" >/dev/null
sql "$primary" -c "DELETE FROM telemetry.terminal_window WHERE window_id='69000000-0069-4069-8069-000000000069'" >/dev/null
[[ $(sql "$primary" -v grant_id="$mcp_grant" <<'SQL'
SELECT agent_tools.revoke_mcp_lessons(repeat('d',64),:'grant_id'::uuid);
SQL
) == revoked ]]
[[ $(mcp_state "$primary") == 'mcp-lesson|unavailable' ]]
sql "$primary" -c "INSERT INTO analytics.readiness_profile (
    program_id,curriculum_version,revision,window_days,coverage_minimum_percent,
    practice_weight,exams_weight,practical_weight,recall_weight,
    practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples
) VALUES ('recovery','1.0',2,60,50,70,0,30,0,1,0,1,0)" >/dev/null
[[ $(sql "$primary" -c "SELECT examination.author_set_blueprint_availability(repeat('d',64),public_id,
    '74000000-0074-4074-8074-000000000074',1,'74000000-2074-4074-8074-000000000074',false,
    'Synthetic withdrawal after recovery point') FROM catalog.program WHERE program_id='recovery'") == changed ]]
sql "$primary" < "$here/app-fingerprint.sql" > "$tmp/destroyed"
grep -Eq '^blueprint-studio\|false\|true\|2\|920\|strict-theory-closed-book/1\|7250\|1\|recovery-question\|1\|[0-9a-f-]{36}$' "$tmp/destroyed"
grep -Eq '^blueprint-studio-audit\|aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa\|11111111-1111-4111-8111-111111111111\|2\|[0-9a-f]{64}$' "$tmp/destroyed"
grep -Eq '^practical-studio\|false\|true\|2\|33333333-3333-4333-8333-333333333333\|1\|88888888-8888-4888-8888-888888888888\|[0-9a-f]{64}\|Synthetic practical withdrawal after recovery point$' "$tmp/destroyed"
grep -Eq '^scenario-studio\|recovery-studio-artifact\|1\|180\|true\|true\|[0-9a-f]{64}\|Verify artifact scoring before approval\|[0-9a-f]{64}\|passed$' "$tmp/destroyed"
grep -Eq '^scenario-qualification-backlog\|recovery-queued-artifact\|cancelled\|[0-9a-f]{64}\|[0-9a-f]{64}$' "$tmp/destroyed"
grep -Eq '^scenario-adoption\|80000000-0080-4080-8080-000000000080\|true\|false\|cancelled\|[0-9a-f]{64}$' "$tmp/destroyed"
if grep -q '^practical-exam|' "$tmp/destroyed"; then
    echo 'Practical examination attempt survived the simulated loss' >&2
    exit 1
fi
grep -Eq '^recall-calibration\|0\|0\|[0-9a-f]{64}$' "$tmp/destroyed"
grep -Eq '^readiness\|2\|[0-9a-f]{64}$' "$tmp/destroyed"
grep -Eq '^strict-item-history\|0\|0\|0\|[0-9a-f]{64}$' "$tmp/destroyed"
if grep -q '^generation-tool|' "$tmp/destroyed"; then
    echo 'Tool receipt survived generation job deletion' >&2
    exit 1
fi
if grep -q '^generated-diagram|' "$tmp/destroyed"; then
    echo 'Diagram lineage survived generation job deletion' >&2
    exit 1
fi
[[ $(sql "$primary" -c "SELECT count(*) FROM workspace.diagram_revision
    WHERE edition_id='48480000-0000-4000-8000-000000000048' AND provider='drawio' AND revision=1") == 1 ]]
[[ $(grep '^generated-lesson|' "$tmp/destroyed") == "$(grep '^generated-lesson|' "$tmp/source")" ]]
if grep -q '^agent-memory|' "$tmp/destroyed"; then
    echo 'Agent memory survived deletion of its owning job' >&2
    exit 1
fi
if grep -q '^http-window|' "$tmp/destroyed"; then
    echo 'HTTP telemetry window survived the simulated deletion' >&2
    exit 1
fi
if grep -q '^worker-queue-sample|' "$tmp/destroyed"; then
    echo 'Worker queue sample survived the simulated deletion' >&2
    exit 1
fi
if grep -q '^worker-execution-window|' "$tmp/destroyed"; then
    echo 'Worker execution window survived the simulated deletion' >&2
    exit 1
fi
if grep -q '^terminal-window|' "$tmp/destroyed"; then
    echo 'Terminal metrics window survived the simulated deletion' >&2
    exit 1
fi
if cmp -s "$tmp/source" "$tmp/destroyed"; then
    echo "Destructive transaction did not change the application fingerprint" >&2
    exit 1
fi
wal=$(sql "$primary" -c 'SELECT pg_walfile_name(pg_switch_wal())')
until_sql "$primary" "SELECT (pg_stat_file('/archive/$wal',true)).size>0 AND EXISTS (SELECT FROM pg_ls_dir('pg_wal/archive_status') n WHERE n='$wal.done')"

stage "Recover a fresh server to the named application restore point"
docker stop "$primary" >/dev/null
docker run --rm --network none -u postgres -v "$backup:/backup" "$image" touch /backup/recovery.signal
docker run -d --network none --name "$restored" -v "$backup:/var/lib/postgresql/data" \
    -v "$archive:/archive:ro" "$image" postgres "${settings[@]}" \
    -c 'restore_command=cp /archive/%f %p' -c recovery_target_name=matrix_application_verified \
    -c recovery_target_action=promote >/dev/null
until_sql "$restored" 'SELECT NOT pg_is_in_recovery()'
sql "$restored" < "$here/app-fingerprint.sql" > "$tmp/restored"
diff -u "$tmp/source" "$tmp/restored"
mcp_state "$restored" >"$tmp/mcp-restored"
diff -u "$tmp/mcp-source" "$tmp/mcp-restored"
cat "$tmp/mcp-restored"
sql "$restored" -c "UPDATE agent_tools.mcp_lesson_grant
    SET revoked_at=clock_timestamp() WHERE revoked_at IS NULL" >/dev/null
[[ $(mcp_state "$restored") == 'mcp-lesson|unavailable' ]]

stage "Recovered application fingerprint"
cat "$tmp/restored"
stage "Claim restored scenario qualification under its worker role"
sql "$restored" > "$tmp/qualification-claimed" <<'SQL'
SET ROLE app_recovery_qualification;
DO $test$
DECLARE claimed record;
BEGIN
    SELECT * INTO STRICT claimed FROM simulation.claim_scenario_qualification(NULL);
    ASSERT claimed.scenario_id='79000000-0079-4079-8079-000000000079' AND claimed.lease_token IS NOT NULL;
    ASSERT claimed.document::jsonb->>'id'='recovery-queued-artifact';
    ASSERT simulation.fail_scenario_qualification(claimed.scenario_id,claimed.lease_token,'provider_failed')='retry';
    SELECT * INTO STRICT claimed FROM simulation.claim_scenario_qualification('80000000-0080-4080-8080-000000000080');
    ASSERT claimed.scenario_id='80000000-0080-4080-8080-000000000080' AND claimed.lease_token IS NOT NULL;
    ASSERT claimed.document::jsonb->>'id'='recovery-adopted-artifact';
    ASSERT simulation.fail_scenario_qualification(claimed.scenario_id,claimed.lease_token,'provider_failed')='retry';
END
$test$;
RESET ROLE;
SET ROLE app_recovery_reader;
SELECT 'restored-qualification|'||simulation.visible_scenario_qualification_status(
    repeat('e',64),'79000000-0079-4079-8079-000000000079');
SQL
grep -Fx 'restored-qualification|retrying' "$tmp/qualification-claimed"
stage "Claim and finish the restored generation job under its worker role"
sql "$restored" > "$tmp/generation-finalized" <<'SQL'
SET ROLE app_recovery_generation;
SELECT retrieval.claim_generation()::text AS claim \gset
SELECT set_config('fixture.claim', :'claim', false) AS configured \gset
DO $test$
DECLARE job jsonb:=current_setting('fixture.claim')::jsonb;sources jsonb;
BEGIN
    ASSERT job->>'question'='Qual fonte pode ser consultada?' AND NOT job ? 'sources';
    sources:=retrieval.read_generation_sources((job->>'job_id')::uuid,(job->>'lease')::uuid);
    ASSERT sources->0->>'citation'='S2';
    ASSERT retrieval.finish_generation((job->>'job_id')::uuid,(job->>'lease')::uuid,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb)='completed';
END
$test$;
RESET fixture.claim;
RESET ROLE;
SET ROLE app_recovery_reader;
SELECT 'restored-generation-completed|'||(retrieval.read_generation(repeat('d',64),
    '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000051')
    ->'job'->'answer'->>'status');
SQL
grep -Fxq 'restored-generation-completed|insufficient_evidence' "$tmp/generation-finalized"
[[ $(sql "$restored" -c 'SELECT count(*) FROM agent_tools.execution WHERE executed_at IS NOT NULL') == 2 ]]
cat "$tmp/generation-finalized"
stage "Finalize recovered deadline work under the worker role"
sql "$restored" > "$tmp/finalized" <<'SQL'
SET ROLE app_recovery_deadline;
DO $$
DECLARE claimed record;
BEGIN
    SELECT * INTO STRICT claimed FROM examination.claim_expired_attempt();
    ASSERT claimed.inputs->0->>'selected'='history';
    ASSERT examination.finish_expired_attempt(claimed.attempt_id,
        '{"score":0,"maximum":1,"items":[{"ordinal":1,"stem":"O que a restauração deve preservar?","selected":"Histórico local do navegador","correct":"Titularidade","earned":0,"feedback":"A titularidade deve sobreviver à restauração."}]}')='submitted';
    ASSERT NOT EXISTS(SELECT FROM examination.claim_expired_attempt());
END $$;
RESET ROLE;
SET ROLE app_recovery_reader;
SELECT 'exam-auto-finalized|'||attempt.completion_source||'|'||attempt.state||'|'||(attempt.result->>'score')
FROM examination.list_blueprints(repeat('e',64),'pt-BR') blueprint
CROSS JOIN LATERAL examination.read_attempt_with_completion(repeat('e',64),blueprint.attempt_id) attempt
WHERE blueprint.blueprint_id='90000000-2222-4000-8000-000000000031';
SQL
grep -Fx 'exam-auto-finalized|deadline|submitted|0' "$tmp/finalized"
sql "$restored" -c 'SHOW server_version'
echo "Application migrations, private ownership, pending work and sealed evidence recovered successfully."
echo "Remaining production gaps: encrypted off-host retention, measured RPO/RTO under load, replication/failover, restore automation and major-version drills."

#!/usr/bin/env bash
# Run from a checkout with the native server and the hydration bundle already built.
set -euo pipefail
cd "$(dirname "$0")/../.."
unset WORKER_METRICS_DATABASE_URL WORKER_METRICS_INTERVAL_SECONDS
unset TERMINAL_METRICS_DATABASE_URL TERMINAL_METRICS_INTERVAL_SECONDS
unset TEST_RECALL_CALIBRATION_SESSION TEST_RECALL_CALIBRATION_OTHER_SESSION
unset TEST_STRICT_ITEM_HISTORY_SESSION TEST_STRICT_ITEM_HISTORY_OTHER_SESSION
name="matrix-web-$(uuidgen | tr '[:upper:]' '[:lower:]')"
tmp=$(mktemp -d)
pid=
proxy_pid=
gateway_pid=
broker_pid=
model_pid=
essay_model_pid=
speech_model_pid=
cleanup() {
    local child
    for child in "$proxy_pid" "$gateway_pid" "$broker_pid" "$model_pid" "$essay_model_pid" "$speech_model_pid" "$pid"; do
        if [[ -n $child ]]; then kill "$child" 2>/dev/null || true; wait "$child" 2>/dev/null || true; fi
    done
    docker rm -fv "$name-excalidraw" >/dev/null 2>&1 || true
    docker rm -fv "$name-drawio" >/dev/null 2>&1 || true
    docker rm -fv "$name-bpmn" >/dev/null 2>&1 || true
    docker rm -fv "$name" >/dev/null 2>&1 || true
    rm -rf "$tmp"
}
trap cleanup EXIT
if [[ ${VERIFY_LEARNER_JOURNEY:-0} == 1 ]]; then
    export VERIFY_EDITORS=1 VERIFY_LAB_TERMINAL=1
    unset RETRIEVAL_GENERATION_MODEL
fi
if [[ ${VERIFY_PRACTICAL_BLUEPRINT_STUDIO:-0} == 1 ]]; then export VERIFY_PRACTICAL_EXAM=1; fi
if [[ ${VERIFY_GENERATED_LABS_OPENAI:-0} == 1 ]]; then export VERIFY_GENERATED_LABS=1; fi
if [[ ${VERIFY_GENERATED_LABS:-0} == 1 ]]; then export VERIFY_SCENARIO_STUDIO=1; fi
unset LABORATORY_GENERATION_MODEL
if [[ ${VERIFY_PRACTICAL_EXAM:-0} == 1 ]]; then export VERIFY_LAB_TERMINAL=1; fi
if [[ ${VERIFY_TERMINAL_METRICS:-0} == 1 ]]; then export VERIFY_LAB_TERMINAL=1; fi
if [[ ${VERIFY_LAB_TERMINAL:-0} == 1 ]]; then export VERIFY_TERMINAL_TICKETS=1; fi
if [[ ${VERIFY_TROUBLESHOOTING:-0} == 1 ]]; then export VERIFY_LABS=1; fi
if [[ ${VERIFY_KIND_BROWSER:-0} == 1 ]]; then
    export LAB_KUBERNETES_BROWSER_ENABLED=true
else
    export LAB_KUBERNETES_BROWSER_ENABLED=false
fi
password=$(openssl rand -hex 24)
docker run -d --name "$name" -p 127.0.0.1::5432 -e POSTGRES_PASSWORD="$password" matrix-learning-postgres:17.12 >/dev/null
db() { docker exec -i "$name" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"; }
wait_database() {
    local attempt
    for ((attempt=0; attempt<60; attempt++)); do
        if [[ $(db -c "SELECT count(*) FROM pg_extension WHERE extname='pgcrypto' AND current_setting('listen_addresses')<>''" 2>/dev/null) == 1 ]]; then return; fi
        sleep 1
    done
    echo 'The fixture database did not start.' >&2
    return 1
}
wait_database
for migration in migrations/*.sql; do db < "$migration"; done
if [[ ${VERIFY_TERMINAL_METRICS:-0} == 1 ]]; then
    db -f - < tests/sql/terminal-telemetry.sql
fi
db < tests/sql/catalog-administration.sql
db < tests/sql/content-authoring.sql
db < tests/sql/browser-review.sql
db < tests/sql/browser-listing.sql
db < tests/sql/question-authoring.sql
db < tests/sql/question-review.sql
db < tests/sql/lesson-questions.sql
db < tests/sql/lesson-order.sql
db < tests/sql/lesson-labs.sql
db < tests/sql/timed-examination.sql
db < tests/sql/terminal-submission-gate.sql
db < tests/sql/terminal-retention.sql
db < tests/sql/personal-note-graph.sql
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    db < tests/sql/retrieval-graph.sql
    db < tests/sql/retrieval-refresh.sql
fi
if [[ ${VERIFY_RETRIEVAL_SEMANTIC:-0} == 1 ]]; then
    db < tests/sql/retrieval-vector.sql
fi
[[ $(db -c "SELECT ARRAY[
    memory.elapsed_days(null,now()),
    memory.elapsed_days('2026-03-08 00:00:00-05','2026-03-09 00:00:00-04'),
    memory.elapsed_days('2026-03-08 00:00:00-05','2026-03-09 01:00:00-04')
] = ARRAY[0,0,1]") == t ]]
db < infrastructure/web/discovery-fixture.sql
tenant=$(uuidgen | tr '[:upper:]' '[:lower:]')
token=$(openssl rand -hex 32)
other_token=$(openssl rand -hex 32)
catalog_token=$(openssl rand -hex 32)
review_token=$(openssl rand -hex 32)
strict_second_tenant_token=$(openssl rand -hex 32)
db -v other_token="$other_token" -v catalog_token="$catalog_token" -v review_token="$review_token" -v strict_token="$strict_second_tenant_token" -v pw="$password" -v tenant="$tenant" -v token="$token" <<'SQL'
CREATE ROLE author_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA curriculum, content TO author_test;
GRANT SELECT ON curriculum.objective TO author_test;
GRANT SELECT, INSERT ON content.lesson TO author_test;
GRANT SELECT, INSERT ON content.deck_version TO author_test;
GRANT EXECUTE ON FUNCTION content.store_deck_draft(text,text,text,text,integer,text,text,jsonb) TO author_test;
GRANT EXECUTE ON FUNCTION content.attach_lesson_asset(uuid,text,text,bytea) TO author_test;
GRANT INSERT, SELECT ON curriculum.inventory TO author_test;
GRANT EXECUTE ON FUNCTION curriculum.store_inventory(text,text,jsonb),
    content.store_lesson_draft(text,text,text,text,integer,text,text,text,text[]) TO author_test;
CREATE ROLE web_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA identity, catalog, curriculum, workspace, retrieval TO web_test;
GRANT USAGE ON SCHEMA agent_memory TO web_test;
GRANT EXECUTE ON FUNCTION agent_memory.list_claims(text),agent_memory.focus_claim(text,uuid,uuid),
    agent_memory.remember_claim(text,uuid,uuid,smallint,uuid,smallint,jsonb),
    agent_memory.forget_claim(text,uuid),
    retrieval.verified_generation_claim(text,uuid,uuid,smallint) TO web_test;
GRANT SELECT ON retrieval.authorized_source TO web_test;
GRANT EXECUTE ON FUNCTION retrieval.lexical_candidates(text,text,text,text,integer) TO web_test;
GRANT EXECUTE ON FUNCTION retrieval.lesson_embedding_input_hash(text,text),
    retrieval.save_evidence_set(text,uuid,jsonb),retrieval.read_evidence_set(text,uuid),
    retrieval.delete_evidence_set(text,uuid),retrieval.read_evidence_context(text,uuid)
    TO web_test;
GRANT EXECUTE ON FUNCTION identity.resolve_session(text) TO web_test;
GRANT USAGE ON SCHEMA simulation TO web_test;
GRANT EXECUTE ON FUNCTION simulation.author_scenarios(text,uuid),
    simulation.author_scenario(text,uuid,uuid),
    simulation.author_store_scenario(text,uuid,uuid,text,text,integer,jsonb),
    simulation.reviewer_scenarios(text),simulation.reviewer_scenario(text,uuid),
    simulation.approve_browser_scenario(text,uuid,text,text),
    simulation.visible_scenario_qualification_status(text,uuid) TO web_test;
GRANT SELECT ON simulation.my_attempt,simulation.lesson_lab,simulation.my_practical_evidence TO web_test;
GRANT EXECUTE ON FUNCTION simulation.request_lab(uuid,uuid,uuid),simulation.submit_lab(uuid) TO web_test;
GRANT USAGE ON SCHEMA memory TO web_test;
GRANT SELECT, INSERT ON workspace.personal_topic, workspace.topic_source TO web_test;
GRANT UPDATE (archived_at) ON workspace.personal_topic TO web_test;
GRANT INSERT (topic_id,note_id,note_revision,passage_start) ON memory.card TO web_test;
GRANT SELECT ON memory.card TO web_test;
GRANT SELECT (entry_id,program_id) ON workspace.mistake_entry TO web_test;
GRANT INSERT (id,edition_id,question,answer,target,kind) ON memory.card TO web_test;
GRANT SELECT,INSERT,UPDATE ON memory.review_preference TO web_test;
GRANT SELECT,INSERT ON memory.review TO web_test;
GRANT EXECUTE ON FUNCTION memory.create_mistake_card(text,uuid,uuid,text,text,smallint) TO web_test;
GRANT SELECT (card_id,width,height,description) ON memory.visual_card TO web_test;
GRANT EXECUTE ON FUNCTION
    memory.create_visual_card(text,uuid,uuid,text,text,text,smallint,text,integer,integer,integer,integer,integer,integer,bytea,bytea),
    memory.read_visual_face(text,uuid,boolean) TO web_test;
GRANT SELECT ON memory.schedule TO web_test;
GRANT SELECT, INSERT ON workspace.diagram_revision TO web_test;
GRANT SELECT, INSERT, UPDATE(title) ON workspace.drawing TO web_test;
GRANT SELECT, INSERT ON workspace.drawing_revision TO web_test;
GRANT SELECT, INSERT, DELETE ON workspace.connection TO web_test;
GRANT EXECUTE ON FUNCTION workspace.connection_sources(text,text) TO web_test;
GRANT SELECT ON workspace.note, workspace.note_revision, catalog.public_program TO web_test;
GRANT EXECUTE ON FUNCTION workspace.list_personal_notes(text,text,uuid,uuid,integer),
    workspace.read_personal_note_graph(text,uuid,uuid,integer),
    workspace.create_personal_note_link(text,uuid,uuid,text),
    workspace.delete_personal_note_link(text,uuid,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION catalog.can_manage_programs(text), catalog.admin_programs(text,text,integer),
    catalog.admin_create_program(text,text,text) TO web_test;
GRANT EXECUTE ON FUNCTION catalog.author_program(text,uuid), curriculum.author_curricula(text,uuid),
    curriculum.author_objectives(text,uuid,text), content.author_lessons(text,uuid),
    content.author_lesson(text,uuid,uuid), curriculum.author_store_inventory(text,uuid,text,jsonb),
    content.author_store_lesson(text,uuid,text,text,text,integer,text,text,text,text[]) TO web_test;
GRANT EXECUTE ON FUNCTION curriculum.author_store_prerequisites(text,uuid,text,integer,jsonb),
    curriculum.reviewer_prerequisites(text,uuid,text,integer),
    curriculum.approve_prerequisites(text,uuid,text,integer,text,text) TO web_test;
GRANT EXECUTE ON FUNCTION content.can_review(text),content.reviewer_queue(text),
    content.reviewer_edition(text,uuid,uuid),content.approve_browser_edition(text,uuid,uuid,text,text),
    content.lesson_generation_provenance(text,uuid,uuid),
    catalog.browser_listing(text,uuid),catalog.set_browser_listing(text,uuid,bigint,uuid,boolean,text) TO web_test;
GRANT INSERT(tenant_id,author_id,edition_id,body,note_id,title,tags),UPDATE(body,title,tags) ON workspace.note TO web_test;
GRANT USAGE ON SCHEMA content TO web_test;
GRANT SELECT ON content.approved_edition, content.published_lesson TO web_test;
GRANT EXECUTE ON FUNCTION content.read_lesson_asset(text,uuid,text) TO web_test;
GRANT EXECUTE ON FUNCTION assessment.read_item_figure(text,text) TO web_test;
CREATE ROLE reviewer_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA content TO reviewer_test;
GRANT SELECT ON content.lesson, content.deck_version TO reviewer_test;
GRANT INSERT (program_id,curriculum_version,deck_id,locale,revision,rationale) ON content.deck_approval TO reviewer_test;
GRANT INSERT (program_id,curriculum_version,lesson_id,locale,revision,rationale) ON content.approval TO reviewer_test;
WITH member AS (INSERT INTO identity.membership VALUES (:'tenant',gen_random_uuid()) RETURNING *)
INSERT INTO identity.session SELECT digest(:'token','sha256'), tenant_id, user_id, now() + interval '1 hour', null FROM member;
WITH member AS (INSERT INTO identity.membership VALUES (gen_random_uuid(),gen_random_uuid()) RETURNING *)
INSERT INTO identity.session SELECT digest(:'other_token','sha256'), tenant_id, user_id, now() + interval '1 hour', null FROM member;
INSERT INTO workspace.note (tenant_id,author_id,body)
SELECT tenant_id,user_id,CASE WHEN tenant_id=:'tenant' THEN 'first note' ELSE 'second note' END FROM identity.membership;
WITH member AS (
    INSERT INTO identity.membership(tenant_id,user_id)
    SELECT gen_random_uuid(),user_id FROM identity.membership WHERE tenant_id=:'tenant'
    RETURNING *
)
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
SELECT digest(:'strict_token','sha256'),tenant_id,user_id,now()+interval '1 hour' FROM member;
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id)
SELECT tenant_id,user_id FROM identity.membership WHERE tenant_id=:'tenant';
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
SELECT digest(:'catalog_token','sha256'),tenant_id,user_id,now()+interval '1 hour'
FROM identity.platform_catalog_manager;
WITH member AS (INSERT INTO identity.membership VALUES (:'tenant',gen_random_uuid()) RETURNING *),
     reviewer AS (INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) SELECT tenant_id,user_id FROM member RETURNING *)
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
SELECT digest(:'review_token','sha256'),tenant_id,user_id,now()+interval '1 hour' FROM reviewer;
INSERT INTO catalog.program(program_id,name)
SELECT 'zz-admin-page-' || lpad(number::text,2,'0') || CASE WHEN number=26 THEN '+/&é' ELSE '' END,
       'Pagination fixture ' || number
FROM generate_series(1,32) AS number;
SQL
dbport=$(docker port "$name" 5432/tcp | cut -d: -f2)
inventory=content/programs/cncf/cks/coverage.json
import_matrix() {
    DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --import "$1"
}
import_matrix "$inventory" &
first_import=$!
import_matrix "$inventory"
wait "$first_import"
[[ $(db -c 'SELECT count(*) FROM curriculum.objective') == 26 ]]
sed 's/Constrain workload connectivity/Limit workload connectivity/' "$inventory" > "$tmp/conflict.json"
if import_matrix "$tmp/conflict.json"; then echo "Conflicting revision accepted" >&2; exit 1; fi
import_lesson() {
    DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --lesson "$1"
}
lessons=(content/programs/cncf/cks/lessons/*.json)
DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" \
    target/debug/catalog-check --lesson-dir content/programs/cncf/cks/lessons
lesson=content/programs/cncf/cks/lessons/rbac.en-US.json
import_lesson "$lesson"
[[ $(db -c 'SELECT count(*) FROM content.published_lesson') == 0 ]]
[[ $(db -c 'SELECT count(*) FROM content.lesson') == "${#lessons[@]}" ]]
sed 's/cluster-hardening-1/missing-objective/' "$lesson" > "$tmp/invalid-lesson.json"
if import_lesson "$tmp/invalid-lesson.json"; then echo "Unknown objective accepted" >&2; exit 1; fi
db <<'SQL'
INSERT INTO content.lesson (program_id,curriculum_version,lesson_id,objective_id,revision,locale,title,body,source_urls)
SELECT 'cks','1.37','qa-reader','cluster-hardening-1',1,locale,'Synthetic reading fixture','Synthetic paragraph.',
       ARRAY['https://kubernetes.io/docs/'] FROM unnest(ARRAY['en-US','pt-BR']) AS locale;
SQL
draft_id=$(db -c "SELECT edition_id FROM content.lesson WHERE lesson_id='rbac-scope' AND locale='en-US' ORDER BY revision DESC LIMIT 1")
reader_editions=$(db -c "SELECT edition_id FROM content.lesson WHERE lesson_id='qa-reader' ORDER BY locale")
if DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" \
    target/debug/catalog-check --approve "$draft_id" 'unauthorized fixture'; then
    echo "Author could approve a lesson" >&2; exit 1
fi
approve_readers() {
    DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" \
        target/debug/catalog-check --approve-lessons 'Synthetic browser acceptance fixture'
}
# A duplicate at the end must roll back the entire review.
if printf '%s\n%s\n' "$reader_editions" "$reader_editions" | approve_readers; then
    echo "Duplicate approval accepted" >&2; exit 1
fi
[[ $(db -c "SELECT count(*) FROM content.approval") == 0 ]]
approve_readers <<< "$reader_editions"
[[ $(db -c "SELECT count(*) FROM content.approval WHERE reviewer='reviewer_test'") == 2 ]]
# Curated deck fixture: imported by the author, approved by the reviewer.
cat > "$tmp/deck.json" <<'JSON'
{"program":"cks","curriculum_version":"1.37","objective":"cluster-hardening-1","deck":"qa-rbac-basics","revision":1,
 "locale":"en-US","title":"Synthetic RBAC deck","cards":[
 {"id":"role-scope","front":"Which object grants permissions inside one namespace?","back":"A Role, bound with a RoleBinding.","references":["https://kubernetes.io/docs/reference/access-authn-authz/rbac/"]},
 {"id":"verbs","front":"Name the read verbs of RBAC.","back":"get, list and watch.","references":[]}]}
JSON
DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --deck "$tmp/deck.json"
DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --deck "$tmp/deck.json"
if DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --approve-deck "$tmp/deck.json" 'author cannot approve'; then
    echo "Author could approve a deck" >&2; exit 1
fi
sed 's/get, list and watch/get and list/' "$tmp/deck.json" > "$tmp/deck-changed.json"
if DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --approve-deck "$tmp/deck-changed.json" 'changed file'; then
    echo "A changed deck file was approved" >&2; exit 1
fi
DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --approve-deck "$tmp/deck.json" 'Synthetic deck fixture'
[[ $(db -c "SELECT count(*) FROM content.published_deck WHERE deck_id='qa-rbac-basics'") == 1 ]]
# Code markup fixture: two named files as tabs and a numbered marker.
db <<'SQL'
INSERT INTO content.lesson (program_id,curriculum_version,lesson_id,objective_id,revision,locale,title,body,source_urls)
VALUES ('cks','1.37','qa-code','cluster-hardening-1',1,'en-US','Synthetic code fixture',
$body$Opening lead for the code fixture.

## Policies

```yaml allow.yaml
kind: NetworkPolicy # (1)
metadata:
  name: allow
```
```yaml deny.yaml
kind: NetworkPolicy
```

1. The resource kind.

```console
$ kubectl get pods # every Pod
NAME  READY
web   1/1
```

```simulation
rolling-update
replicas: 4
max-surge: 1
max-unavailable: 1
```

```simulation
network-policy
namespace: observability team=obs
pod: shop/payments tier=payments
pod: shop/checkout tier=checkout
pod: shop/reports tier=reports
pod: observability/prometheus app=prometheus
target: payments 8443
policy: shop/allow-checkout on tier=payments from pods tier=checkout port 8443
policy: shop/allow-observability on tier=payments from namespaces team=obs off
```$body$, ARRAY['https://kubernetes.io/docs/']);
INSERT INTO content.approval (program_id,curriculum_version,lesson_id,locale,revision,rationale)
VALUES ('cks','1.37','qa-code','en-US',1,'Synthetic code markup fixture');
SQL
db -v owner_token="$token" -v foreign_token="$other_token" < tests/sql/retrieval-lexical.sql
db < tests/sql/assessment-fixture.sql
db -v pw="$password" <<'SQL'
GRANT USAGE ON SCHEMA assessment TO web_test,author_test,reviewer_test;
GRANT SELECT ON assessment.item_version,assessment.item_key TO reviewer_test;
GRANT INSERT(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
    ON assessment.approval TO reviewer_test;
GRANT SELECT,INSERT ON assessment.item_version,assessment.item_key TO author_test;
GRANT SELECT,INSERT ON assessment.essay_prompt TO author_test;
GRANT SELECT ON assessment.essay_prompt TO reviewer_test;
GRANT INSERT(program_id,curriculum_version,essay_id,revision,locale,rationale)
    ON assessment.essay_approval TO reviewer_test;
GRANT EXECUTE ON FUNCTION assessment.essay_list(text,text), assessment.read_essay(text,uuid,text),
    assessment.submit_essay(text,uuid,uuid,text,text) TO web_test;
GRANT EXECUTE ON FUNCTION assessment.valid_single_choice_options(jsonb),
    assessment.valid_authoritative_references(text[]),
    assessment.store_practice_draft(text,text,text,text,integer,text,jsonb),
    assessment.attach_item_figure(text,text,text,text,integer,text,text,text,bytea),
    assessment.store_lesson_items(text,text,jsonb),content.store_lesson_order(text,text,jsonb),
    content.store_retired_lessons(text,text,jsonb),simulation.store_lesson_labs(text,text,jsonb) TO author_test;
GRANT EXECUTE ON FUNCTION assessment.author_questions(text,uuid),assessment.author_question(text,uuid,uuid),
    assessment.author_store_question(text,uuid,text,text,text,integer,text,jsonb),
    assessment.reviewer_questions(text),assessment.reviewer_question(text,uuid,uuid),
    assessment.reviewer_question_programs(text),assessment.reviewer_question_page(text,uuid,integer),
    assessment.approve_browser_question(text,uuid,uuid,text,text) TO web_test;
GRANT USAGE ON SCHEMA examination TO web_test;
GRANT EXECUTE ON FUNCTION examination.start_attempt(text,uuid,uuid),
    examination.start_practical_attempt(text,uuid,uuid),examination.my_exam_history(text,text),
    study_planner.session_priorities(text,text,uuid[],text[]) TO web_test;
GRANT EXECUTE ON FUNCTION examination.list_blueprints_with_profile(text,text),examination.start_attempt(text,uuid),
    examination.read_attempt_with_profile(text,uuid),examination.read_attempt_with_completion(text,uuid),
    examination.save_answer(text,uuid,integer,integer,text,boolean),
    examination.autosave_answer(text,uuid,integer,integer,text,boolean),
    examination.begin_web_request(text,text,uuid),examination.finish_web_request(text,uuid),
    examination.my_exam_overview(text,text),
    simulation.my_review_window(text,uuid), simulation.end_review(text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION examination.author_blueprints(text,uuid),
    examination.author_blueprint(text,uuid,uuid),examination.author_blueprint_items(text,uuid,uuid),
    examination.author_blueprint_candidates(text,uuid,text,text),
    examination.author_create_blueprint(text,uuid,uuid,text,text,text,integer,text,smallint,uuid[]),
    examination.author_set_blueprint_availability(text,uuid,uuid,bigint,uuid,boolean,text) TO web_test;
GRANT EXECUTE ON FUNCTION examination.list_practical_blueprints(text,text),
    examination.list_practical_blueprints_with_profile(text,text),
    examination.start_practical_attempt(text,uuid),examination.read_practical_attempt(text,uuid),
    examination.read_practical_attempt_with_profile(text,uuid),
    examination.submit_practical_attempt(text,uuid),
    examination.practical_exam_review(text,uuid,text),
    examination.create_practical_review_cards(text,uuid,jsonb),
    examination.read_practical_exam_tasks(text,uuid),
    examination.view_practical_exam_task(text,uuid,integer),
    examination.save_practical_exam_task(text,uuid,integer,integer,boolean,text) TO web_test;
GRANT EXECUTE ON FUNCTION examination.author_practical_blueprints(text,uuid),
    examination.author_practical_blueprint(text,uuid,uuid),
    examination.author_practical_blueprint_candidates(text,uuid,text,text),
    examination.author_create_practical_blueprint(text,uuid,uuid,text,text,uuid,uuid,text,text,integer),
    examination.author_create_practical_blueprint_with_profile(text,uuid,uuid,text,text,uuid,uuid,text,text,integer,text),
    examination.author_practical_blueprints_with_profile(text,uuid),
    examination.author_practical_blueprint_with_profile(text,uuid,uuid),
    examination.author_set_practical_blueprint_availability(text,uuid,uuid,bigint,uuid,boolean,text) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.record_study_time(text,uuid,integer),
    workspace.read_study_time(text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.save_highlight(text,uuid,text,text,text,text,text,text,text,smallint),
    workspace.change_highlight(text,uuid,text,text,text,text), workspace.lesson_highlights(text,uuid),
    workspace.highlight_library(text,text[],uuid,text,boolean,boolean,text,integer),
    workspace.read_highlight(text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.home_dashboard(text,text),workspace.courses(text,text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION memory.card_decks(text,text) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.save_track(text,uuid,uuid,text,date,integer),
    workspace.archive_track(text,uuid),
    workspace.learner_tracks(text,text),
    workspace.knowledge_map_outline(text,uuid,text,text) TO web_test;
GRANT EXECUTE ON FUNCTION
    assessment.create_question_notebook(text,uuid,uuid,text,text,text,text,boolean,integer),
    assessment.read_question_notebook(text,uuid), assessment.lock_notebook_item(text,uuid,integer),
    assessment.record_notebook_answer(text,uuid,integer,text,text,text,text),
    assessment.question_bank(text,uuid,text,text) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.capture_notebook_mistake(text,uuid,integer) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.submit_speech_recording(text,uuid,text,text,text,bytea),
    workspace.speech_recordings(text), workspace.read_speech_recording(text,uuid),
    workspace.delete_speech_recording(text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.start_conversation(text,uuid,text,text,text,text,text,text),
    workspace.conversations(text), workspace.read_conversation(text,uuid),
    workspace.submit_conversation_turn(text,uuid,uuid,text,text,bytea,boolean),
    workspace.end_conversation(text,uuid), workspace.delete_conversation(text,uuid),
    memory.create_conversation_card(text,uuid,uuid,text,text,smallint) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.request_explanation(text,uuid,text,text),
    workspace.read_explanation(text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.agents_overview(text,text),
    workspace.decide_coach_insight(text,text,text), workspace.set_coach_fact_hidden(text,text,boolean),
    workspace.set_coach_enabled(text,boolean) TO web_test;
GRANT EXECUTE ON FUNCTION memory.lesson_decks(text,uuid), memory.adopt_deck(text,uuid,text) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.link_highlight_card(text,uuid,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.set_lesson_completion(text,uuid,boolean),
    workspace.completed_lessons(text) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.lesson_outline(text,uuid) TO web_test;
GRANT USAGE ON SCHEMA agent_tools TO web_test;
GRANT EXECUTE ON FUNCTION agent_tools.list_mcp_lesson_grants(text),
    agent_tools.consent_mcp_lessons(text,uuid,text),
    agent_tools.revoke_mcp_lessons(text,uuid) TO web_test;
GRANT EXECUTE ON FUNCTION simulation.author_request_scenario_generation(text,uuid,uuid,uuid,text,boolean),
    simulation.author_scenario_generation(text,uuid,uuid),
    simulation.author_scenario_generation_sources(text,uuid,text),
    simulation.scenario_generation_model_label(text) TO web_test;
CREATE ROLE exam_grader_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA examination TO exam_grader_test;
GRANT EXECUTE ON FUNCTION examination.prepare_submission(text,uuid),
    examination.finish_submission(text,uuid,jsonb) TO exam_grader_test;
CREATE ROLE exam_deadline_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA examination TO exam_deadline_test;
GRANT EXECUTE ON FUNCTION examination.claim_expired_attempt(),
    examination.finish_expired_attempt(uuid,jsonb),examination.defer_expired_attempt(uuid,text)
    TO exam_deadline_test;
GRANT SELECT ON assessment.approved_prompt,assessment.lesson_prompt,assessment.my_prompt,assessment.my_result TO web_test;
GRANT EXECUTE ON FUNCTION assessment.start_attempt(uuid,uuid,text,integer),
    assessment.lock_grading_inputs(uuid),assessment.record_response(uuid,jsonb,jsonb) TO web_test;
GRANT EXECUTE ON FUNCTION workspace.capture_mistake(text,text,uuid,integer),
    workspace.capture_lab_mistake(text,uuid),workspace.list_mistakes(text,uuid),
    workspace.read_mistake_with_practical(text,uuid),
    workspace.save_mistake(text,uuid,integer,text,text) TO web_test;
GRANT USAGE ON SCHEMA analytics TO web_test;
GRANT EXECUTE ON FUNCTION analytics.learner_evidence(text,uuid,text,integer),
    analytics.learner_statistics(text,uuid,text,integer,text),
    analytics.readiness_input(text,uuid,text) TO web_test;
GRANT USAGE ON SCHEMA study_planner TO web_test;
GRANT EXECUTE ON FUNCTION study_planner.read_daily_plan(text,text),
    study_planner.save_daily_plan(text,uuid,text,integer,text,integer,uuid,integer,integer,text),
    study_planner.read_daily_batch(text,uuid),study_planner.authorize_daily_review(text,uuid,uuid,integer) TO web_test;
GRANT EXECUTE ON FUNCTION study_planner.read_calendar(text),study_planner.save_calendar(text,text,integer[],integer),
    study_planner.save_calendar_plan(text,uuid,text,integer,text,integer,uuid,integer,integer,text,integer),
    study_planner.complete_activity(text,uuid,uuid) TO web_test;
SQL
import_practice() {
    DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --practice "$1"
}
practice_drafts=(content/programs/cncf/cks/questions/*.json)
DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" \
    target/debug/catalog-check --practice-dir content/programs/cncf/cks/questions
[[ $(db -c "SELECT count(*) FROM assessment.item_version WHERE program_id='cks'") == "${#practice_drafts[@]}" ]]
[[ $(db -c "SELECT count(*) FROM assessment.approved_prompt WHERE program_id='cks'") == 0 ]]
[[ $(db <<'SQL'
SELECT objective.domain_id||':'||count(*)
FROM curriculum.objective objective
WHERE (objective.program_id,objective.version)=('cks','1.37')
  AND (SELECT count(DISTINCT lesson.locale) FROM content.lesson lesson
       WHERE (lesson.program_id,lesson.curriculum_version,lesson.objective_id)=
             (objective.program_id,objective.version,objective.objective_id)
         AND lesson.lesson_id<>'qa-reader')=2
  AND (SELECT count(DISTINCT item.locale) FROM assessment.item_version item
       WHERE (item.program_id,item.curriculum_version,item.objective_id)=
             (objective.program_id,objective.version,objective.objective_id))=2
GROUP BY objective.domain_id ORDER BY objective.domain_id;
SQL
) == $'cluster-hardening:4\nmicroservices:4\nruntime:5\nsetup:5\nsupply-chain:4\nsystem-hardening:4' ]]
practice_draft=content/programs/cncf/cks/questions/role-scope.en-US.json
import_practice "$practice_draft"
sed 's/A workload needs/A test workload needs/' "$practice_draft" > "$tmp/changed-practice.json"
if import_practice "$tmp/changed-practice.json"; then echo "Conflicting assessment revision accepted" >&2; exit 1; fi
review_fixture="$tmp/assessment-review-fixture.json"
sed -e 's/"role-scope"/"qa-review-command"/' -e 's/"cluster-hardening-1"/"setup-5"/' "$practice_draft" > "$review_fixture"
import_practice "$review_fixture"
approve_practice() {
    DATABASE_URL="postgres://$1:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --approve-practice "$2" 'Synthetic approval fixture'
}
if approve_practice author_test "$review_fixture"; then echo "Author could approve an assessment" >&2; exit 1; fi
sed 's/A workload needs/A test workload needs/' "$review_fixture" > "$tmp/changed-review-fixture.json"
if approve_practice reviewer_test "$tmp/changed-review-fixture.json"; then echo "Reviewer approved altered assessment" >&2; exit 1; fi
approve_practice reviewer_test "$review_fixture"
approve_practice reviewer_test "$review_fixture"
[[ $(db -c "SELECT count(*) FROM assessment.approval WHERE reviewer='reviewer_test' AND item_id='qa-review-command'") == 1 ]]
concurso_package=content/programs/concursos/analista-ti
db -c "INSERT INTO catalog.program(program_id,name,listed) VALUES('concurso-analista-ti','Analista de TI (modelo Cebraspe)',true)"
import_matrix "$concurso_package/coverage.json"
# Whole directories import and approve over one connection; an author still
# cannot approve.
DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" \
    target/debug/catalog-check --practice-dir "$concurso_package/questions"
if DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" \
    target/debug/catalog-check --approve-practice-dir "$concurso_package/questions" 'author cannot approve'; then
    echo "Author approved a question directory" >&2; exit 1
fi
DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" \
    target/debug/catalog-check --approve-practice-dir "$concurso_package/questions" 'Synthetic concurso fixture' >/dev/null
[[ $(db -c "SELECT count(*) FROM assessment.approved_prompt WHERE program_id='concurso-analista-ti'") == 23 ]]
# ADR 0025: essay prompts follow the author/reviewer split, and a deterministic
# loopback model grades answers through the essay-grading worker.
essay_prompt="$concurso_package/essays/governanca-de-dados.pt-BR.json"
import_essay() {
    DATABASE_URL="postgres://$1:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check "$2" "$3" ${4:+"$4"}
}
import_essay author_test --essay "$essay_prompt"
import_essay author_test --essay "$essay_prompt"
jq '.title += " (alterado)"' "$essay_prompt" > "$tmp/essay-changed.json"
if import_essay author_test --essay "$tmp/essay-changed.json"; then echo "Conflicting essay revision accepted" >&2; exit 1; fi
if import_essay author_test --approve-essay "$essay_prompt" 'author cannot approve'; then
    echo "Author approved an essay" >&2; exit 1
fi
if import_essay reviewer_test --approve-essay "$tmp/essay-changed.json" 'changed file'; then
    echo "Reviewer approved an altered essay" >&2; exit 1
fi
import_essay reviewer_test --approve-essay "$essay_prompt" 'Synthetic essay fixture'
[[ $(db -c "SELECT count(*) FROM assessment.approved_essay WHERE program_id='concurso-analista-ti'") == 1 ]]
essay_model=local/essay-grader:1
essay_digest=$(openssl rand -hex 32)
export TEST_ESSAY_MODEL_LOG="$tmp/essay-model.jsonl"
: > "$TEST_ESSAY_MODEL_LOG"
node tests/browser/fake-essay-model.mjs "$essay_model" "$essay_digest" "$TEST_ESSAY_MODEL_LOG" > "$tmp/essay-model" 2>&1 &
essay_model_pid=$!
for ((attempt=0; attempt<50; attempt++)); do
    TEST_ESSAY_MODEL_ORIGIN=$(head -n 1 "$tmp/essay-model")
    [[ $TEST_ESSAY_MODEL_ORIGIN == http://127.0.0.1:* ]] && break
    sleep .1
done
[[ $TEST_ESSAY_MODEL_ORIGIN == http://127.0.0.1:* ]]
export TEST_ESSAY_MODEL_ORIGIN
db -v pw="$password" -v model="$essay_model" -v digest="$essay_digest" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('25250000-0000-4000-8000-000000000025',:'model',:'digest','essay-grading/1',
    repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic essay reviewer');
INSERT INTO assessment.essay_grading_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
VALUES ('essay-grader','ollama',:'model',:'digest','25250000-0000-4000-8000-000000000025',true);
CREATE ROLE essay_grader_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA assessment TO essay_grader_test;
GRANT EXECUTE ON FUNCTION assessment.claim_essay_grading(),
    assessment.finish_essay_grading(uuid,uuid,text,jsonb) TO essay_grader_test;
SQL
cargo build --locked -p generation-worker --bin essay-grading-worker
export TEST_ESSAY_WORKER_BIN="$PWD/target/debug/essay-grading-worker"
export TEST_ESSAY_WORKER_DATABASE_URL="postgres://essay_grader_test:$password@127.0.0.1:$dbport/postgres"
export ESSAY_GRADING_MODEL=essay-grader
# ADR 0026: a loopback stand-in for OpenAI transcription and the worker that calls it.
export TEST_SPEECH_MODEL_LOG="$tmp/speech-model.jsonl"
: > "$TEST_SPEECH_MODEL_LOG"
node tests/browser/fake-transcription.mjs "$TEST_SPEECH_MODEL_LOG" > "$tmp/speech-model" 2>&1 &
speech_model_pid=$!
for ((attempt=0; attempt<50; attempt++)); do
    TEST_SPEECH_MODEL_ORIGIN=$(head -n 1 "$tmp/speech-model")
    [[ $TEST_SPEECH_MODEL_ORIGIN == http://127.0.0.1:* ]] && break
    sleep .1
done
[[ $TEST_SPEECH_MODEL_ORIGIN == http://127.0.0.1:* ]]
export TEST_SPEECH_MODEL_ORIGIN
db -v pw="$password" <<'SQL'
CREATE ROLE speech_worker_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA workspace TO speech_worker_test;
GRANT EXECUTE ON FUNCTION workspace.claim_speech_transcription(),
    workspace.finish_speech_transcription(uuid,uuid,text,jsonb,text,real) TO speech_worker_test;
SQL
cargo build --locked -p generation-worker --bin speech-transcription-worker
export TEST_SPEECH_WORKER_BIN="$PWD/target/debug/speech-transcription-worker"
export TEST_SPEECH_WORKER_DATABASE_URL="postgres://speech_worker_test:$password@127.0.0.1:$dbport/postgres"
export SPEECH_TRANSCRIPTION_ENABLED=true
# ADR 0027: the conversation partner replies through the same loopback model
# under its own approval, and transcribes recorded turns through the stand-in.
db -v pw="$password" -v model="$essay_model" -v digest="$essay_digest" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('27270000-0000-4000-8000-000000000027',:'model',:'digest','conversation-partner/1',
    repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic conversation reviewer');
INSERT INTO workspace.conversation_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
VALUES ('conversation-partner','ollama',:'model',:'digest','27270000-0000-4000-8000-000000000027',true);
CREATE ROLE conversation_worker_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA workspace TO conversation_worker_test;
GRANT EXECUTE ON FUNCTION workspace.claim_conversation_turn(),
    workspace.finish_conversation_turn(uuid,uuid,text,text,jsonb,real,jsonb) TO conversation_worker_test;
SQL
cargo build --locked -p generation-worker --bin conversation-partner-worker
export TEST_CONVERSATION_WORKER_BIN="$PWD/target/debug/conversation-partner-worker"
export TEST_CONVERSATION_WORKER_DATABASE_URL="postgres://conversation_worker_test:$password@127.0.0.1:$dbport/postgres"
export CONVERSATION_MODEL=conversation-partner
# ADR 0033: the topic explainer answers through the same loopback model.
db -v pw="$password" -v model="$essay_model" -v digest="$essay_digest" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('33330000-0000-4000-8000-000000000001',:'model',:'digest','topic-explainer/1',
    repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic explainer reviewer');
INSERT INTO workspace.explainer_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
VALUES ('topic-explainer','ollama',:'model',:'digest','33330000-0000-4000-8000-000000000001',true);
CREATE ROLE explainer_worker_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA workspace TO explainer_worker_test;
GRANT EXECUTE ON FUNCTION workspace.claim_explanation(),
    workspace.finish_explanation(uuid,uuid,text,jsonb) TO explainer_worker_test;
SQL
cargo build --locked -p generation-worker --bin topic-explainer-worker
export TEST_EXPLAINER_WORKER_BIN="$PWD/target/debug/topic-explainer-worker"
export TEST_EXPLAINER_WORKER_DATABASE_URL="postgres://explainer_worker_test:$password@127.0.0.1:$dbport/postgres"
export EXPLAINER_MODEL=topic-explainer
db < infrastructure/web/examination-fixture.sql
db -v manager_token="$catalog_token" -v learner_token="$other_token" -f - < tests/sql/blueprint-studio.sql
if [[ ${VERIFY_SCENARIO_STUDIO:-0} == 1 ]]; then
    db -v pw="$password" <<'SQL'
CREATE ROLE qualification_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA simulation TO qualification_test;
GRANT EXECUTE ON FUNCTION simulation.claim_scenario_qualification(uuid),
    simulation.finish_scenario_qualification(uuid,uuid,jsonb),
    simulation.fail_scenario_qualification(uuid,uuid,text) TO qualification_test;
SQL
    db -v manager_token="$catalog_token" -v learner_token="$other_token" \
        -v reviewer_token="$review_token" -f - < tests/sql/scenario-studio.sql
    db -v manager_token="$catalog_token" -v reviewer_token="$review_token" \
        -v learner_token="$other_token" -f - < tests/sql/scenario-qualification-queue.sql
    db -v manager_token="$catalog_token" -v reviewer_token="$review_token" -v learner_token="$other_token" \
        -f - < tests/sql/kubernetes-task-scenarios.sql
    echo 'Scenario studio PostgreSQL checks passed.'
    cargo build --locked -p lab-worker
    export TEST_SCENARIO_QUALIFICATION_BIN="$PWD/target/debug/lab-worker"
    export TEST_SCENARIO_QUALIFICATION_DATABASE_URL="postgres://qualification_test:$password@127.0.0.1:$dbport/postgres"
fi
db -v owner_token="$token" -v foreign_token="$other_token" -f - < tests/sql/examination-autosave.sql
db -v owner_token="$token" -v foreign_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/examination-readiness.sql
db < infrastructure/web/readiness-fixture.sql
item_history_token=$(openssl rand -hex 32)
item_history_other_token=$(openssl rand -hex 32)
if [[ ${VERIFY_STRICT_ITEM_HISTORY:-0} == 1 ]]; then
    db -v item_history_token="$item_history_token" -v item_history_other_token="$item_history_other_token" \
        -v keep_item_history_fixture=1 -f - < tests/sql/strict-item-history.sql
    export TEST_STRICT_ITEM_HISTORY_SESSION="$item_history_token"
    export TEST_STRICT_ITEM_HISTORY_OTHER_SESSION="$item_history_other_token"
else
    db -v item_history_token="$item_history_token" -v item_history_other_token="$item_history_other_token" \
        -f - < tests/sql/strict-item-history.sql
fi
db -v owner_token="$catalog_token" -v alternate_token="$token" \
    -v other_tenant_token="$strict_second_tenant_token" -v unrelated_token="$other_token" \
    < tests/sql/strict-examination.sql
db -v owner_token="$token" -v unrelated_token="$other_token" < tests/sql/examination-deadline.sql
db -v manager_token="$catalog_token" -v learner_token="$other_token" -f - < tests/sql/generated-laboratory-drafts.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/study-time.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/highlights.sql
db -f - < tests/sql/notebook.sql
db -v owner_token="$token" -f - < tests/sql/connections.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/curated-decks.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/card-decks.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/learner-tracks.sql
# The concurso package keeps growing; the notebook and coach tests compare
# against the counts in its question files.
concurso_items=$(jq -s '[.[] | select(.locale=="pt-BR")] | length' "$concurso_package"/questions/*.json)
licitacoes_items=$(jq -s '[.[] | select(.locale=="pt-BR" and .objective=="licitacoes")] | length' \
    "$concurso_package"/questions/*.json)
db -v owner_token="$token" -v other_token="$other_token" -v concurso_items="$concurso_items" \
    -f - < tests/sql/question-notebooks.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/essay-grading.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/speech-recordings.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/conversation.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/topic-explainer.sql
db -v owner_token="$token" -v other_token="$other_token" -v licitacoes_items="$licitacoes_items" \
    -f - < tests/sql/agents-coach.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/review-preferences.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/highlight-cards.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/home-dashboard.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/lesson-completion.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/lesson-outline.sql
db -v learner_token="$other_token" -v manager_token="$catalog_token" -v reviewer_token="$review_token" \
    -f - < tests/sql/lesson-assets.sql
db -v owner_token="$token" -v other_token="$other_token" -f - < tests/sql/mcp-grant-listing.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/error-notebook.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/practical-error-notebook.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/mistake-flashcards.sql
db -v owner_token="$token" -v other_token="$review_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/visual-cards.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/learner-evidence.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" -f - < tests/sql/learner-evidence-trends.sql
calibration_token=$(openssl rand -hex 32)
calibration_other_token=$(openssl rand -hex 32)
if [[ ${VERIFY_RECALL_CALIBRATION:-0} == 1 ]]; then
    db -v calibration_token="$calibration_token" -v calibration_other_token="$calibration_other_token" \
        -v keep_calibration_fixture=1 -f - < tests/sql/recall-calibration.sql
    export TEST_RECALL_CALIBRATION_SESSION="$calibration_token"
    export TEST_RECALL_CALIBRATION_OTHER_SESSION="$calibration_other_token"
else
    db -v calibration_token="$calibration_token" -v calibration_other_token="$calibration_other_token" \
        -f - < tests/sql/recall-calibration.sql
fi
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/study-plan.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/study-calendar.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/study-plan-refresh.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/adaptive-plan.sql
db -v owner_token="$token" -v peer_token="$review_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/personal-tracks.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/upcoming-study-plan.sql
db -v owner_token="$token" -v other_token="$other_token" \
    -v other_tenant_token="$strict_second_tenant_token" < tests/sql/study-activity-completion.sql
db -v author_token="$catalog_token" -v reviewer_token="$review_token" -v learner_token="$token" \
    -v foreign_token="$other_token" -v author_other_token="$strict_second_tenant_token" \
    < tests/sql/curriculum-prerequisites.sql
db -v owner_token="$token" -v other_token="$other_token" -v other_tenant_token="$strict_second_tenant_token" \
    < tests/sql/retrieval-evidence-sets.sql
db -v owner_token="$token" -v other_token="$other_token" \
    < tests/sql/retrieval-context.sql
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    db -v author_token="$catalog_token" -v reviewer_token="$review_token" < tests/sql/retrieval-prerequisites.sql
    db -v author_token="$catalog_token" -v reviewer_token="$review_token" < tests/sql/retrieval-graph-paths.sql
fi
if [[ ${VERIFY_EDITORS:-0} == 1 ]]; then
    docker build -q -t matrix-learning-excalidraw:0.18.1 integrations/excalidraw >/dev/null
    docker run -d --name "$name-excalidraw" -e 'PLATFORM_ORIGIN=http://127.0.0.1:*' -p 127.0.0.1::8080 matrix-learning-excalidraw:0.18.1 >/dev/null
    port=$(docker port "$name-excalidraw" 8080/tcp | cut -d: -f2)
    export EXCALIDRAW_ORIGIN="http://localhost:$port"
    docker run -d --name "$name-drawio" -p 127.0.0.1::8080 jgraph/drawio@sha256:9911eb718f41ad68bd5f348f1c8ae4c54e032580d12b1c0a6bb65982f4e04576 >/dev/null
    port=$(docker port "$name-drawio" 8080/tcp | cut -d: -f2)
    export DRAWIO_ORIGIN="http://localhost:$port"
    docker build -q -t matrix-learning-bpmn:18.33.1 integrations/bpmn >/dev/null
    docker run -d --name "$name-bpmn" -e 'PLATFORM_ORIGIN=http://127.0.0.1:*' -p 127.0.0.1::8080 matrix-learning-bpmn:18.33.1 >/dev/null
    port=$(docker port "$name-bpmn" 8080/tcp | cut -d: -f2)
    export BPMN_ORIGIN="http://localhost:$port"
    for ((i=0; i<90; i++)); do curl -fs "$DRAWIO_ORIGIN/" >/dev/null && break; sleep 1; done
fi
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    export RETRIEVAL_GRAPH_ENABLED=true
    db <<'SQL'
INSERT INTO content.lesson(program_id,curriculum_version,lesson_id,objective_id,revision,locale,title,body,source_urls)
VALUES ('cks','1.37','qa-related','cluster-hardening-1',1,'pt-BR','Synthetic related fixture','Related paragraph.',
        ARRAY['https://kubernetes.io/docs/']);
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES ('cks','1.37','qa-related','pt-BR',1,'retrieval-fixture','Synthetic graph acceptance fixture');
GRANT EXECUTE ON FUNCTION retrieval.related_editions(uuid[],text,integer) TO web_test;
GRANT EXECUTE ON FUNCTION retrieval.related_edition_paths(uuid[],text,integer) TO web_test;
CREATE ROLE cron_graph_test LOGIN;
GRANT USAGE ON SCHEMA retrieval,cron TO cron_graph_test;
GRANT EXECUTE ON FUNCTION retrieval.refresh_context_if_dirty() TO cron_graph_test;
SET ROLE cron_graph_test;
SELECT cron.schedule('matrix-graph-browser-fixture','1 second','SELECT * FROM retrieval.refresh_context_if_dirty()');
RESET ROLE;
SQL
    graph_refreshed() {
        [[ $(db -c "SELECT requested_generation=completed_generation AND completed_at IS NOT NULL AND EXISTS (SELECT FROM cron.job_run_details WHERE username='cron_graph_test' AND status='succeeded') FROM retrieval.context_graph_refresh WHERE singleton") == t ]]
    }
    for ((i=0; i<30; i++)); do
        if graph_refreshed; then break; fi
        sleep .5
    done
    if ! graph_refreshed; then
        db -c "SELECT requested_generation,completed_generation FROM retrieval.context_graph_refresh"
        db -c "SELECT status,return_message FROM cron.job_run_details WHERE username='cron_graph_test' ORDER BY runid DESC LIMIT 3"
        echo "Scheduled graph refresh did not complete" >&2
        exit 1
    fi
    db -c "SET ROLE cron_graph_test; SELECT cron.unschedule('matrix-graph-browser-fixture')" >/dev/null
else
    export RETRIEVAL_GRAPH_ENABLED=false
fi
if [[ ${VERIFY_RETRIEVAL_SEMANTIC:-0} == 1 ]]; then
    : "${RETRIEVAL_OLLAMA_ORIGIN:?loopback Ollama URL is required}"
    : "${TEST_EMBEDDING_MODEL:?installed provider tag is required}"
    : "${TEST_EMBEDDING_DIGEST:?pinned provider digest is required}"
    : "${TEST_EMBEDDING_DIMENSIONS:?provider dimension count is required}"
    export RETRIEVAL_EMBEDDING_MODEL=qa-local-model
    db -v pw="$password" -v model="$TEST_EMBEDDING_MODEL" -v digest="$TEST_EMBEDDING_DIGEST" -v dims="$TEST_EMBEDDING_DIMENSIONS" <<'SQL'
INSERT INTO retrieval.embedding_model(id,provider,provider_model,provider_digest,dimensions,modality,distance,normalization,preprocessing_version)
VALUES ('qa-local-model','ollama',:'model',:'digest',:'dims'::integer,'text','cosine','unit','lesson-mean-v1');
CREATE ROLE embedding_worker_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA retrieval TO embedding_worker_test;
GRANT EXECUTE ON FUNCTION retrieval.embedding_configuration(text) TO embedding_worker_test,web_test;
GRANT EXECUTE ON FUNCTION retrieval.embedding_pending(text,integer),
    retrieval.store_lesson_embedding(text,uuid,integer,text,public.vector),
    retrieval.defer_lesson_embedding(text,uuid,integer,text) TO embedding_worker_test;
GRANT EXECUTE ON FUNCTION retrieval.vector_candidates(text,public.vector,text,text,text,integer) TO web_test;
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
VALUES
('cks','1.37','setup-5','qa-semantic-relevant',1,'pt-BR','Verificação de origem',
 'Valide a soma criptográfica SHA-256 de cada binário baixado antes de instalá-lo.',ARRAY['https://kubernetes.io/docs/']),
('cks','1.37','setup-5','qa-semantic-unrelated',1,'pt-BR','Horta urbana',
 'Os tomateiros crescem melhor em solo adubado e luz direta.',ARRAY['https://kubernetes.io/docs/']);
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
SELECT program_id,curriculum_version,lesson_id,locale,revision,'vector-fixture','Synthetic pgvector acceptance fixture'
FROM content.lesson WHERE lesson_id IN ('qa-semantic-relevant','qa-semantic-unrelated');
SQL
    cargo build --locked -p embedding-worker
    embedding_database="postgres://embedding_worker_test:$password@127.0.0.1:$dbport/postgres"
    DATABASE_URL="$embedding_database" target/debug/embedding-worker --once
    [[ $(db -c "SELECT count(*) FROM retrieval.lesson_embedding e JOIN content.lesson l USING(edition_id) WHERE l.lesson_id IN ('qa-semantic-relevant','qa-semantic-unrelated')") == 2 ]]
else
    unset RETRIEVAL_EMBEDDING_MODEL RETRIEVAL_OLLAMA_ORIGIN
fi
wait_listener() {
    local child=$1 log=$2 attempt
    for ((attempt=0; attempt<50; attempt++)); do
        if grep -q '^Listening on ' "$log"; then
            sed -n 's/^Listening on //p' "$log"
            return
        fi
        if ! kill -0 "$child" 2>/dev/null; then break; fi
        sleep .2
    done
    echo "No listener was reported in $(basename "$log")." >&2
    cat "$log" >&2
    return 1
}
listen_address=127.0.0.1:0
if [[ ${VERIFY_TERMINAL_TICKETS:-0} == 1 ]]; then
    export VERIFY_LABS=1
    export LAB_TERMINAL_REGISTRATION_ENABLED=true
    export LAB_HOST_ID
    LAB_HOST_ID=$(uuidgen | tr '[:upper:]' '[:lower:]')
    export LAB_TERMINAL_TICKETS_ENABLED=true LAB_TERMINAL_ALLOW_LOOPBACK_HTTP=true
    if [[ ${VERIFY_LAB_TERMINAL:-0} == 1 ]]; then
        cargo build --locked -p terminal-gateway -p terminal-broker
        export TEST_TERMINAL_CONTROL_SOCKET
        TEST_TERMINAL_CONTROL_SOCKET="$(cd "$tmp" && pwd -P)/break.sock"
        node tests/browser/terminal-test-proxy.mjs "$tmp/upstreams.json" \
            "$TEST_TERMINAL_CONTROL_SOCKET" >"$tmp/proxy" 2>&1 &
        proxy_pid=$!
        public_address=$(wait_listener "$proxy_pid" "$tmp/proxy")
        export LAB_TERMINAL_BROWSER_ENABLED=true
    else
        terminal_port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
        listen_address="127.0.0.1:$terminal_port"
        public_address=$listen_address
        export LAB_TERMINAL_BROWSER_ENABLED=false
    fi
    export LAB_TERMINAL_ORIGIN="http://$public_address"
    export TEST_TERMINAL_ORIGIN="$LAB_TERMINAL_ORIGIN"
else
    export LAB_TERMINAL_REGISTRATION_ENABLED=false LAB_TERMINAL_TICKETS_ENABLED=false LAB_TERMINAL_BROWSER_ENABLED=false
    unset TEST_TERMINAL_ORIGIN
fi
if [[ ${VERIFY_GENERATED_LABS_OPENAI:-0} == 1 ]]; then
    # Live drill against a pinned OpenAI snapshot (ADR 0012). The key stays in
    # the worker environment; the disposable database stores only the pin.
    [[ -n ${MATRIX_AI_API_KEY:-} ]] || { echo 'MATRIX_AI_API_KEY is required' >&2; exit 1; }
    openai_snapshot=${LABORATORY_OPENAI_SNAPSHOT:-gpt-5.5-2026-04-23}
    db -v pw="$password" -v model="$openai_snapshot" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('86860000-0000-4000-8000-000000000087',:'model',
    encode(digest('openai-model:'||:'model','sha256'),'hex'),'laboratory-draft/1',
    repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic drill reviewer');
INSERT INTO simulation.scenario_generation_model(model_id,provider,provider_model,provider_digest,approval_id,enabled)
VALUES ('laboratory-drafter','openai',:'model',encode(digest('openai-model:'||:'model','sha256'),'hex'),
    '86860000-0000-4000-8000-000000000087',true);
CREATE ROLE laboratory_draft_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA simulation TO laboratory_draft_test;
GRANT EXECUTE ON FUNCTION simulation.claim_scenario_generation(),
    simulation.read_scenario_generation_source(uuid,uuid),
    simulation.finish_scenario_generation(uuid,uuid,text,jsonb) TO laboratory_draft_test;
SQL
    cargo build --locked -p generation-worker --bin laboratory-draft-worker
    export TEST_LABORATORY_DRAFT_BIN="$PWD/target/debug/laboratory-draft-worker"
    export TEST_LABORATORY_DRAFT_DATABASE_URL="postgres://laboratory_draft_test:$password@127.0.0.1:$dbport/postgres"
    export TEST_LABORATORY_MODEL_LIVE=1 TEST_LABORATORY_MODEL_LABEL="OpenAI · $openai_snapshot"
    export LABORATORY_GENERATION_MODEL=laboratory-drafter
elif [[ ${VERIFY_GENERATED_LABS:-0} == 1 ]]; then
    # A deterministic loopback model stands in for a pinned local Ollama model.
    laboratory_model=local/laboratory-drafter:1
    laboratory_digest=$(openssl rand -hex 32)
    export TEST_LABORATORY_MODEL_LOG="$tmp/laboratory-model.jsonl"
    : > "$TEST_LABORATORY_MODEL_LOG"
    node tests/browser/fake-laboratory-model.mjs "$laboratory_model" "$laboratory_digest" \
        "$TEST_LABORATORY_MODEL_LOG" > "$tmp/laboratory-model" 2>&1 &
    model_pid=$!
    for ((attempt=0; attempt<50; attempt++)); do
        TEST_LABORATORY_MODEL_ORIGIN=$(head -n 1 "$tmp/laboratory-model")
        [[ $TEST_LABORATORY_MODEL_ORIGIN == http://127.0.0.1:* ]] && break
        sleep .1
    done
    [[ $TEST_LABORATORY_MODEL_ORIGIN == http://127.0.0.1:* ]]
    export TEST_LABORATORY_MODEL_ORIGIN
    db -v pw="$password" -v model="$laboratory_model" -v digest="$laboratory_digest" <<'SQL'
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('86860000-0000-4000-8000-000000000086',:'model',:'digest','laboratory-draft/1',
    repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic drill reviewer');
INSERT INTO simulation.scenario_generation_model(model_id,provider_model,provider_digest,approval_id,enabled)
VALUES ('laboratory-drafter',:'model',:'digest','86860000-0000-4000-8000-000000000086',true);
CREATE ROLE laboratory_draft_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA simulation TO laboratory_draft_test;
GRANT EXECUTE ON FUNCTION simulation.claim_scenario_generation(),
    simulation.read_scenario_generation_source(uuid,uuid),
    simulation.finish_scenario_generation(uuid,uuid,text,jsonb) TO laboratory_draft_test;
SQL
    cargo build --locked -p generation-worker --bin laboratory-draft-worker
    export TEST_LABORATORY_DRAFT_BIN="$PWD/target/debug/laboratory-draft-worker"
    export TEST_LABORATORY_DRAFT_DATABASE_URL="postgres://laboratory_draft_test:$password@127.0.0.1:$dbport/postgres"
    export TEST_LABORATORY_MODEL_LABEL="Ollama · $laboratory_model"
    export LABORATORY_GENERATION_MODEL=laboratory-drafter
fi
start_application() {
    : > "$tmp/server"
    DATABASE_URL="postgres://web_test:$password@127.0.0.1:$dbport/postgres" \
    EXAM_GRADING_DATABASE_URL="postgres://exam_grader_test:$password@127.0.0.1:$dbport/postgres" \
    LISTEN_ADDR="$listen_address" env -u HTTP_METRICS_DATABASE_URL -u HTTP_METRICS_INTERVAL_SECONDS \
        target/debug/learning-server >"$tmp/server" 2>&1 &
    pid=$!
    app_address=$(wait_listener "$pid" "$tmp/server")
}
if [[ ${VERIFY_KIND_BROWSER:-0} == 1 ]]; then
    db <<'SQL'
GRANT EXECUTE ON FUNCTION simulation.browser_kubernetes_labs(text,uuid),
    simulation.submit_browser_kubernetes_lab(text,uuid,uuid,uuid,jsonb) TO web_test;
SQL
fi
start_application
base="http://$app_address"
if [[ ${VERIFY_LAB_TERMINAL:-0} == 1 ]]; then
    jq -n --arg port "${app_address##*:}" '{application: ($port|tonumber)}' > "$tmp/upstreams.json"
    base="$LAB_TERMINAL_ORIGIN"
fi
endpoint="$base/api/session"
check_status() {
    local expected=$1
    shift
    local actual
    actual=$(curl -sS -o "$tmp/body" -w '%{http_code}' "$@" "$endpoint")
    if [[ $actual != "$expected" ]]; then echo "Expected $expected, got $actual" >&2; return 1; fi
}
check_status 401
check_status 401 --cookie "__Host-matrix=bad"
check_status 200 --cookie "__Host-matrix=$token" -H "X-Tenant-Id: $(uuidgen)"
grep -Fxq "$tenant" "$tmp/body"
endpoint="$base/api/notes"
check_status 401
for ((i=0; i<3; i++)); do
    check_status 200 --cookie "__Host-matrix=$token"
    grep -Fxq '["first note"]' "$tmp/body"
    check_status 200 --cookie "__Host-matrix=$other_token"
    grep -Fxq '["second note"]' "$tmp/body"
done
endpoint="$base/api/session"
if [[ ${VERIFY_LABS:-0} == 1 ]]; then
    cargo build --locked -p learning-lab -p lab-worker
    spec=$(jq -c '.id="qa-integrity" | .title="Synthetic practical assessment" | .objective="cluster-hardening-1"' content/programs/cncf/cks/labs/binary-integrity.json)
    db -v pw="$password" -v spec="$spec" <<'SQL'
CREATE ROLE lab_worker_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA simulation TO lab_worker_test;
GRANT SELECT ON simulation.attempt TO lab_worker_test;
GRANT UPDATE(state,result,cleaned_at,next_try,retries) ON simulation.attempt TO lab_worker_test;
GRANT SELECT,INSERT ON simulation.submission TO lab_worker_test;
INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
VALUES ('cks','1.37','cluster-hardening-1',:'spec'::jsonb,120,true);
SQL
    db -v owner_token="$token" -v foreign_token="$other_token" < tests/sql/terminal-authority.sql
    db -v owner_token="$token" -v foreign_token="$other_token" < tests/sql/review-window.sql
    if [[ ${VERIFY_TERMINAL_TICKETS:-0} == 1 ]]; then
        db <<'SQL'
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest(specification::text,'sha256') FROM simulation.scenario WHERE approved;
GRANT EXECUTE ON FUNCTION simulation.register_terminal_runtime(uuid,uuid,text,bytea) TO lab_worker_test;
GRANT EXECUTE ON FUNCTION simulation.issue_terminal_ticket(text,uuid,bytea,text) TO web_test;
CREATE ROLE terminal_broker_test;
GRANT USAGE ON SCHEMA simulation TO terminal_broker_test;
GRANT EXECUTE ON FUNCTION simulation.consume_terminal_ticket(bytea,text,uuid,uuid) TO terminal_broker_test;
SQL
    fi
    export LAB_WORKER_DB="postgres://lab_worker_test:$password@127.0.0.1:$dbport/postgres"
    export LAB_TEST_DB="$name"
fi
if [[ ${VERIFY_PRACTICAL_BLUEPRINT_STUDIO:-0} == 1 ]]; then
    db -v manager_token="$catalog_token" -v learner_token="$other_token" -f - < tests/sql/practical-blueprint-studio.sql
    echo 'Practical blueprint studio PostgreSQL checks passed.'
fi
if [[ ${VERIFY_PRACTICAL_EXAM:-0} == 1 ]]; then
    TEST_PRACTICAL_BLUEPRINT=$(uuidgen | tr '[:upper:]' '[:lower:]')
    TEST_PRACTICAL_SHORT_BLUEPRINT=$(uuidgen | tr '[:upper:]' '[:lower:]')
    export TEST_PRACTICAL_BLUEPRINT TEST_PRACTICAL_SHORT_BLUEPRINT
    db -v owner_token="$token" -v foreign_token="$other_token" -f - < tests/sql/practical-examination.sql
    echo 'Practical examination PostgreSQL checks passed.'
    db -f - < tests/sql/strict-practical-examination.sql
    echo 'Strict practical examination PostgreSQL checks passed.'
    db -v full_id="$TEST_PRACTICAL_BLUEPRINT" -v short_id="$TEST_PRACTICAL_SHORT_BLUEPRINT" <<'SQL'
INSERT INTO examination.practical_blueprint(id,edition_id,scenario_id,title,duration_seconds,available)
SELECT fixture.id,edition.edition_id,scenario.id,fixture.title,fixture.duration,true
FROM (VALUES
    (:'full_id'::uuid,'Simulado prático de integridade',120),
    (:'short_id'::uuid,'Simulado prático com prazo curto',5)
) fixture(id,title,duration)
CROSS JOIN content.approved_edition edition
JOIN simulation.scenario scenario USING(program_id,curriculum_version,objective_id)
WHERE edition.lesson_id='qa-reader' AND edition.locale='pt-BR'
  AND scenario.specification->>'id'='qa-integrity';
SQL
    # A dedicated learner with two memberships takes the closed-book attempt,
    # so its restriction cannot affect the learners used by other drills.
    TEST_STRICT_PRACTICAL_BLUEPRINT=$(uuidgen | tr '[:upper:]' '[:lower:]')
    TEST_STRICT_PRACTICAL_SESSION=$(openssl rand -hex 32)
    TEST_STRICT_PRACTICAL_OTHER_SESSION=$(openssl rand -hex 32)
    export TEST_STRICT_PRACTICAL_BLUEPRINT TEST_STRICT_PRACTICAL_SESSION TEST_STRICT_PRACTICAL_OTHER_SESSION
    db -v blueprint_id="$TEST_STRICT_PRACTICAL_BLUEPRINT" -v session="$TEST_STRICT_PRACTICAL_SESSION" \
        -v other_session="$TEST_STRICT_PRACTICAL_OTHER_SESSION" <<'SQL'
WITH learner AS (SELECT gen_random_uuid() AS user_id,gen_random_uuid() AS home,gen_random_uuid() AS other),
membership AS (
    INSERT INTO identity.membership(tenant_id,user_id)
    SELECT home,user_id FROM learner UNION ALL SELECT other,user_id FROM learner
    RETURNING tenant_id,user_id
)
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
SELECT digest(CASE WHEN membership.tenant_id=learner.home THEN :'session' ELSE :'other_session' END,'sha256'),
    membership.tenant_id,membership.user_id,now()+interval '2 hours'
FROM membership JOIN learner ON learner.user_id=membership.user_id;
INSERT INTO examination.practical_blueprint(id,edition_id,scenario_id,title,duration_seconds,available,access_profile)
SELECT :'blueprint_id'::uuid,edition.edition_id,scenario.id,'Simulado prático sem consulta',120,true,
    'strict-practical-closed-book/1'
FROM content.approved_edition edition
JOIN simulation.scenario scenario USING(program_id,curriculum_version,objective_id)
WHERE edition.lesson_id='qa-reader' AND edition.locale='pt-BR'
  AND scenario.specification->>'id'='qa-integrity';
SQL
fi
if [[ ${VERIFY_LAB_TERMINAL:-0} == 1 ]]; then
    db -v pw="$password" <<'SQL'
ALTER ROLE terminal_broker_test LOGIN PASSWORD :'pw';
GRANT EXECUTE ON FUNCTION simulation.renew_terminal_lease(uuid,uuid,uuid),
    simulation.admit_terminal_io(uuid,uuid,uuid),
    simulation.read_terminal_retention(bytea,uuid,uuid,uuid),
    simulation.release_terminal_lease(uuid,uuid,uuid) TO terminal_broker_test;
SQL
    if [[ ${VERIFY_TERMINAL_METRICS:-0} == 1 ]]; then
        db -v pw="$password" <<'SQL'
CREATE ROLE terminal_metrics_drill_writer LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA telemetry TO terminal_metrics_drill_writer;
GRANT EXECUTE ON FUNCTION telemetry.record_terminal_window(uuid,bigint,bigint,jsonb)
    TO terminal_metrics_drill_writer;
CREATE ROLE terminal_metrics_drill_reporter;
GRANT USAGE ON SCHEMA telemetry TO terminal_metrics_drill_reporter;
GRANT SELECT ON telemetry.terminal_window TO terminal_metrics_drill_reporter;
SQL
        export TERMINAL_METRICS_DATABASE_URL="postgres://terminal_metrics_drill_writer:$password@127.0.0.1:$dbport/postgres"
        export TERMINAL_METRICS_INTERVAL_SECONDS=600
    fi
fi
start_terminal_services() {
    local broker_socket principal_uid step
    broker_socket="$(cd "$tmp" && pwd -P)/broker.sock"
    : > "$tmp/broker"
    : > "$tmp/gateway"
    principal_uid=$(id -u)
    LAB_TERMINAL_BROKER_SOCKET="$broker_socket" LAB_TERMINAL_GATEWAY_UID="$principal_uid" \
        LAB_TERMINAL_BROKER_DATABASE_URL="postgres://terminal_broker_test:$password@127.0.0.1:$dbport/postgres" \
        target/debug/terminal-broker >"$tmp/broker" 2>&1 &
    broker_pid=$!
    for ((step=0; step<50; step++)); do
        if [[ -S $broker_socket ]] || ! kill -0 "$broker_pid" 2>/dev/null; then break; fi
        sleep .2
    done
    if [[ ! -S $broker_socket ]] || ! kill -0 "$broker_pid" 2>/dev/null; then
        echo 'The terminal broker did not create its private socket.' >&2
        cat "$tmp/broker" >&2
        exit 1
    fi
    env -u DATABASE_URL -u LAB_TERMINAL_BROKER_DATABASE_URL -u DOCKER_HOST \
        LAB_TERMINAL_BROKER_SOCKET="$broker_socket" LAB_TERMINAL_BROKER_UID="$principal_uid" \
        LAB_TERMINAL_GATEWAY_ADDR=127.0.0.1:0 target/debug/terminal-gateway >"$tmp/gateway" 2>&1 &
    gateway_pid=$!
    gateway_address=$(wait_listener "$gateway_pid" "$tmp/gateway")
    jq -n --arg application "${app_address##*:}" --arg gateway "${gateway_address##*:}" \
        '{application: ($application|tonumber), gateway: ($gateway|tonumber)}' > "$tmp/upstreams.next"
    mv "$tmp/upstreams.next" "$tmp/upstreams.json"
}
if [[ ${VERIFY_LAB_TERMINAL:-0} == 1 ]]; then
    start_terminal_services
fi
cargo build --locked -p examination-worker
ASSESSMENT_TEST_DB="$name" TEST_BASE_URL="$base" TEST_SESSION="$token" TEST_SECOND_SESSION="$other_token" TEST_CATALOG_SESSION="$catalog_token" TEST_REVIEW_SESSION="$review_token" \
EXAM_WORKER_DATABASE_URL="postgres://exam_deadline_test:$password@127.0.0.1:$dbport/postgres" EXAM_WORKER_BIN="$PWD/target/debug/examination-worker" \
TEST_STRICT_SECOND_TENANT_SESSION="$strict_second_tenant_token" npm --prefix tests/browser test
[[ $(db -c "SELECT count(*) FROM catalog.program WHERE program_id='algebra-foundations' AND name='Fundamentos de Álgebra' AND NOT listed") == 1 ]]
[[ $(db -c "SELECT count(*) FROM catalog.public_program WHERE program_id='algebra-foundations'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM catalog.program_creation_audit WHERE program_id IN ('algebra-foundations','parallel-draft')") == 2 ]]
[[ $(db -c "SELECT count(*) FROM curriculum.objective WHERE program_id='algebra-foundations' AND version='browser-1'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM content.lesson WHERE program_id='algebra-foundations' AND lesson_id='comparison-example'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM content.approved_edition WHERE program_id='algebra-foundations'") == 0 ]]
[[ $(db -c "SELECT count(*) FROM content.approval WHERE program_id='algebra-foundations' AND lesson_id='comparison-example'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM content.browser_review_event event JOIN content.lesson lesson USING(edition_id) JOIN identity.platform_content_reviewer reviewer ON reviewer.tenant_id=event.actor_tenant_id AND reviewer.user_id=event.actor_user_id WHERE lesson.program_id='algebra-foundations'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM catalog.listing_event WHERE program_id='algebra-foundations'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM content.authoring_event WHERE program_id='algebra-foundations' AND curriculum_version='browser-1'") == 3 ]]
draft_public_id=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='algebra-foundations'")
endpoint="$base/pt-BR/programs/$draft_public_id"
check_status 404
[[ $(db -c "SELECT count(*) FROM assessment.response response JOIN assessment.attempt attempt ON response.attempt_id=attempt.id WHERE attempt.item_id='qa-practice'") == 8 ]]
[[ $(db -c "SELECT count(*) FROM workspace.mistake_entry WHERE source_kind IN ('practice','exam')") == 2 ]]
[[ $(db -c "SELECT count(*) FROM workspace.mistake_entry WHERE source_kind='lab'") == "${VERIFY_LABS:-0}" ]]
[[ $(db -c "SELECT count(*) FROM assessment.response response JOIN assessment.attempt attempt ON response.attempt_id=attempt.id WHERE attempt.item_id='zz-browser-studio' AND response.result->>'score'='1'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM assessment.browser_question_review_event event JOIN assessment.item_version item USING(item_uuid) WHERE item.item_id='zz-browser-studio'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM assessment.response r JOIN assessment.attempt a ON r.attempt_id=a.id WHERE a.locale='en-US' AND a.revision=1 AND r.result->>'score'='0'") == 1 ]]
[[ $(db -c "SELECT count(*) FROM workspace.note_revision") == 3 ]]
[[ $(db -c "SELECT count(*) FROM memory.review") == $((6 + ${VERIFY_LABS:-0})) ]]
[[ $(db -c "SELECT count(*) FROM memory.visual_card visual JOIN memory.review reviewed ON reviewed.card_id=visual.card_id
    WHERE reviewed.sequence=1 AND reviewed.rating=3 AND reviewed.elapsed_days=0 AND reviewed.predicted_recall IS NULL
    AND reviewed.scheduler='fsrs-rs/7.0.0' AND reviewed.due_at=reviewed.reviewed_at+interval '24 hours'*reviewed.interval_days
    AND visual.original_png<>visual.masked_png") == 2 ]]
[[ $(db -c "SELECT rating=3 AND elapsed_days=0 AND r.target=0.93::real AND cardinality(parameters)=34 AND due_at=reviewed_at+interval '24 hours'*interval_days FROM memory.review r JOIN memory.card c ON c.id=r.card_id WHERE c.edition_id IS NOT NULL AND c.target=0.93::real") == t ]]
[[ $(db -c "SELECT count(DISTINCT (r.card_id,r.sequence)) FROM study_planner.day_review planned JOIN memory.review r ON r.card_id=planned.card_id AND r.sequence=planned.sequence WHERE r.sequence=1 AND r.rating=3 AND r.elapsed_days=0 AND r.target=0.90::real AND r.scheduler='fsrs-rs/7.0.0'") == 2 ]]
[[ $(db -c "SELECT count(*) FROM study_planner.calendar_settings WHERE revision=2 AND time_zone='America/Sao_Paulo' AND availability[extract(isodow FROM clock_timestamp() AT TIME ZONE time_zone)::integer]=0") == 1 ]]
[[ $(db -c "SELECT count(*) FROM study_planner.day_plan WHERE calendar_revision=1 AND time_zone='America/Sao_Paulo'") == 1 ]]
for source in practice lab; do
    expected=1
    if [[ $source == lab ]]; then expected=${VERIFY_LABS:-0}; fi
    [[ $(db -v source="$source" <<'SQL'
SELECT count(*) FROM memory.review r JOIN memory.card c ON c.id=r.card_id
JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
WHERE e.source_kind=:'source' AND (e.tenant_id,e.learner_id)=(c.tenant_id,c.learner_id)
AND r.sequence=1 AND r.rating=3 AND r.elapsed_days=0 AND r.target=0.90::real
AND r.predicted_recall IS NULL AND r.scheduler='fsrs-rs/7.0.0' AND cardinality(r.parameters)=34
AND r.due_at=r.reviewed_at+interval '24 hours'*r.interval_days;
SQL
    ) == "$expected" ]]
done
# Shift the first synthetic review and its deadline together to exercise a later lapse.
db -c "UPDATE memory.review r SET reviewed_at=reviewed_at-interval '30 days', due_at=due_at-interval '30 days' FROM memory.card c WHERE c.id=r.card_id AND c.edition_id IS NOT NULL AND c.target=0.93::real"
curl -fsS --cookie "__Host-matrix=$token" "$base/en-US/reviews" > "$tmp/review-page"
review_action=$(sed -nE 's/.*action="(\/en-US\/reviews\/[a-f0-9-]+)".*/\1/p' "$tmp/review-page" | head -1)
# The page also has technique forms; take the key from the rating form only.
review_csrf=$(sed -nE "s#.*action=\"$review_action\"[^>]*>(.*)#\1#p" "$tmp/review-page" \
    | sed -E 's#</form>.*##' | sed -nE 's/.*name="csrf" value="([a-f0-9]+)".*/\1/p' | head -1)
[[ -n $review_action && -n $review_csrf ]]
endpoint="$base$review_action"
grade_due_fixture() {
    [[ $(curl -sS -o /dev/null -w '%{http_code}' --cookie "__Host-matrix=$token" --data "sequence=2&rating=1&csrf=$review_csrf" "$endpoint") == 303 ]]
}
grade_due_fixture &
first_grade=$!
grade_due_fixture
wait "$first_grade"
DATABASE_URL="postgres://web_test:$password@127.0.0.1:$dbport/postgres" TEST_SESSION="$token" cargo test --locked -p learning-server --test review_replay -- --ignored
prerequisite_program=$(db <<'SQL'
INSERT INTO catalog.program(program_id,name,listed) VALUES
    ('qa-cli-prerequisites','Synthetic prerequisite CLI fixture',true) RETURNING public_id;
INSERT INTO curriculum.inventory(program_id,version,document) VALUES
    ('qa-cli-prerequisites','1.0','{"program":"qa-cli-prerequisites","version":"1.0","domains":[
        {"id":"statistics","objectives":[{"id":"median","competency":"Find the median"},
          {"id":"group","competency":"Group ordered values"},
          {"id":"sort","competency":"Order values"}]}]}');
SQL
)
cat > "$tmp/prerequisites.json" <<'JSON'
{"curriculum_version":"1.0","revision":1,"objectives":[
  {"objective_id":"median","requires":[{"objective_id":"group","source":"https://example.test/statistics",
    "rationale":"Group the values to identify the middle position."}]},
  {"objective_id":"group","requires":[{"objective_id":"sort","source":"https://example.test/statistics",
    "rationale":"Order the values before grouping them."}]},
  {"objective_id":"sort","requires":[]}
]}
JSON
run_prerequisite_cli() {
    local session=$1
    shift
    DATABASE_URL="postgres://web_test:$password@127.0.0.1:$dbport/postgres" \
        MATRIX_SESSION_TOKEN="$session" target/debug/catalog-check "$@"
}
cks_program=$(db -c "SELECT public_id FROM catalog.program WHERE program_id='cks'")
for cks_prerequisites in content/programs/cncf/cks/prerequisites/*.json; do
    cks_version=$(jq -er '.curriculum_version' "$cks_prerequisites")
    cks_revision=$(jq -er '.revision' "$cks_prerequisites")
    run_prerequisite_cli "$catalog_token" --prerequisite-draft "$cks_program" "$cks_prerequisites"
    cks_prerequisite_preview=$(run_prerequisite_cli "$review_token" --review-prerequisites \
        "$cks_program" "$cks_version" "$cks_revision")
    jq -e --slurpfile expected "$cks_prerequisites" '
        def ordered: sort_by(.objective_id) | map(.requires |= sort_by(.objective_id));
        .status=="found" and .can_approve and (.approved|not)
        and (.digest|test("^[0-9a-f]{64}$"))
        and ((.objectives|ordered)==($expected[0].objectives|ordered))' <<<"$cks_prerequisite_preview" >/dev/null
done
[[ $(db -c "SELECT count(*) FROM curriculum.published_prerequisites('cks','1.37')") == 0 ]]

run_prerequisite_cli "$catalog_token" --prerequisite-draft "$prerequisite_program" "$tmp/prerequisites.json"
[[ $(db -c "SELECT count(*) FROM curriculum.published_prerequisites('qa-cli-prerequisites','1.0')") == 0 ]]
prerequisite_preview=$(run_prerequisite_cli "$review_token" --review-prerequisites "$prerequisite_program" 1.0 1)
prerequisite_digest=$(jq -er '.digest | select(test("^[0-9a-f]{64}$"))' <<<"$prerequisite_preview")
jq -e '.status=="found" and .can_approve and (.approved|not) and (.objectives[0].requires[0].objective_id=="sort")' \
    <<<"$prerequisite_preview" >/dev/null
if run_prerequisite_cli "$catalog_token" --approve-prerequisites "$prerequisite_program" 1.0 1 "$prerequisite_digest" 'Unauthorized actor'; then
    echo "The curriculum author could approve a prerequisite set" >&2
    exit 1
fi
run_prerequisite_cli "$review_token" --approve-prerequisites "$prerequisite_program" 1.0 1 "$prerequisite_digest" 'Reviewed statistics sequence'
[[ $(db -c "SELECT string_agg(objective_id||':'||prerequisite_id,',' ORDER BY objective_id) FROM curriculum.published_prerequisites('qa-cli-prerequisites','1.0')") == 'group:sort,median:group' ]]
db <<'SQL'
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
SELECT program_id,version,objective_id,objective_id,1,'en-US',competency,
       'Synthetic statistics lesson.',ARRAY['https://example.test/statistics']
FROM curriculum.objective WHERE program_id='qa-cli-prerequisites' AND objective_id<>'group';
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
SELECT program_id,curriculum_version,lesson_id,locale,revision,'Synthetic prerequisite CLI lesson'
FROM content.lesson WHERE program_id='qa-cli-prerequisites';
SQL
[[ $(db -v learner_token="$other_token" -v program="$prerequisite_program" <<'SQL'
SET ROLE web_test;
SELECT study_planner.save_daily_plan(:'learner_token',:'program','1.0',10,'',0,gen_random_uuid(),2,5,'en-US');
SQL
) == 'saved' ]]
curl -fsS --cookie "__Host-matrix=$other_token" "$base/en-US/study-plan" > "$tmp/prerequisite-plan.html"
grep -Fq 'Study prerequisite' "$tmp/prerequisite-plan.html"
grep -Fq 'Order values' "$tmp/prerequisite-plan.html"
grep -Fq 'Find the median' "$tmp/prerequisite-plan.html"
db -v learner_token="$other_token" <<'SQL'
INSERT INTO workspace.note(tenant_id,author_id,edition_id,body)
SELECT learner.tenant_id,learner.user_id,lesson.edition_id,'alnilamprerequisitefixture'
FROM identity.resolve_session(:'learner_token') learner
CROSS JOIN content.published_lesson lesson
WHERE lesson.program_id='qa-cli-prerequisites' AND lesson.lesson_id='median';
SQL
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    db <<'SQL'
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id)
SELECT 'qa-cli-prerequisites','1.0',CASE WHEN ordinal=11 THEN 'sort' ELSE 'median' END,
       'graph-merge-'||ordinal,1,'en-US','jointprovenancefixture','Synthetic search ranking fixture.',
       ARRAY['https://example.test/statistics'],
       format('47100000-0000-4000-8000-%s',lpad(ordinal::text,12,'0'))::uuid
FROM generate_series(1,11) ordinal;
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
SELECT program_id,curriculum_version,lesson_id,locale,revision,'Synthetic graph fusion lesson'
FROM content.lesson WHERE program_id='qa-cli-prerequisites' AND lesson_id LIKE 'graph-merge-%';
SET ROLE cron_graph_test;
SELECT refreshed FROM retrieval.refresh_context_if_dirty();
SQL
fi
evidence_search='{"query":"alnilamprerequisitefixture","locale":"en-US","program":"qa-cli-prerequisites","curriculum":"1.0"}'
search_prerequisites() {
    local session=$1
    curl -fsS --cookie "__Host-matrix=$session" -H 'Content-Type: application/json' \
        --data "$evidence_search" "$base/api/search"
}
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    search_prerequisites "$other_token" |
        jq -e --arg digest "$prerequisite_digest" '.channels.graph
            and any(.hits[]; .kind=="note" and (has("graph_path")|not))
            and any(.hits[]; .kind=="lesson" and .title=="Order values" and .matched_via==["graph"]
                and .graph_path.program_id=="qa-cli-prerequisites" and .graph_path.curriculum_version=="1.0"
                and .graph_path.objectives==["median","group","sort"]
                and .graph_path.prerequisite_release=={revision:1,material_digest:$digest})' >/dev/null
    search_prerequisites "$token" | jq -e '.hits | length==0' >/dev/null
    # Equal lexical scores and pinned edition IDs put the foundation after the
    # first ten graph anchors. It is therefore found independently by both channels.
    curl -fsS --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
        --data '{"query":"jointprovenancefixture","locale":"en-US","program":"qa-cli-prerequisites","curriculum":"1.0"}' \
        "$base/api/search" |
        jq -e 'any(.hits[]; .source_id=="47100000-0000-4000-8000-000000000011"
            and (.matched_via|index("lexical")) and (.matched_via|index("graph"))
            and .graph_path.anchor_edition_id=="47100000-0000-4000-8000-000000000001"
            and .graph_path.objectives==["median","group","sort"])' >/dev/null
fi
search_prerequisites "$other_token" | jq -e 'any(.hits[]; .kind=="note")' >/dev/null
[[ $(db -c 'SELECT count(*) FROM retrieval.evidence_set') == 0 ]]
evidence_id=$(uuidgen | tr '[:upper:]' '[:lower:]')
evidence_request=$(jq -cn --arg id "$evidence_id" --argjson search "$evidence_search" '{request_id:$id,search:$search}')
evidence_collection="$base/api/retrieval/evidence-sets"
evidence_url="$evidence_collection/$evidence_id"
evidence_context_url="$evidence_url/context"
evidence_passages_url="$evidence_url/passages"
passage_question='{"question":"alnilamprerequisitefixture"}'
endpoint="$evidence_collection"
check_status 415 --cookie "__Host-matrix=$other_token" --data 'query=unapproved'
check_status 403 --cookie "__Host-matrix=$other_token" -H 'Sec-Fetch-Site: same-site' \
    -H 'Content-Type: application/json' --data "$evidence_request"
check_status 405 --cookie "__Host-matrix=$other_token" -X OPTIONS \
    -H 'Origin: https://example.test' -H 'Access-Control-Request-Method: POST' -D "$tmp/evidence-headers"
if grep -iq '^access-control-allow-origin:' "$tmp/evidence-headers"; then
    echo "Evidence preflight unexpectedly allowed a cross-origin request" >&2
    exit 1
fi
check_status 201 --cookie "__Host-matrix=$other_token" -H 'Sec-Fetch-Site: same-origin' \
    -H 'Content-Type: application/json' --data "$evidence_request" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
cp "$tmp/body" "$tmp/evidence-manifest"
jq -e --arg id "$evidence_id" '.id==$id and .locale=="en-US" and .program=="qa-cli-prerequisites"
    and any(.items[]; .kind=="note" and (.content_hash|test("^[0-9a-f]{64}$"))
      and .channel_ranks==[{channel:"lexical",rank:1}])' "$tmp/evidence-manifest" >/dev/null
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    jq -e --arg digest "$prerequisite_digest" 'any(.items[];
        .graph_path.objectives==["median","group","sort"]
        and .graph_path.prerequisite_release=={revision:1,material_digest:$digest})' "$tmp/evidence-manifest" >/dev/null
fi
endpoint="$evidence_context_url"
check_status 200 --cookie "__Host-matrix=$other_token" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
cp "$tmp/body" "$tmp/evidence-context"
jq -e --arg id "$evidence_id" --slurpfile evidence "$tmp/evidence-manifest" '
    .evidence_id==$id and .locale=="en-US" and .policy=="ranked-prefix/1"
    and .characters==([.sources[] | (.title|length)+(.excerpt|length)] | add)
    and .characters>0 and .characters<=16000
    and .omitted==(($evidence[0].items|length)-(.sources|length))
    and (.sources|length)>0 and (.sources|length)<=8
    and all(.sources[]; .citation==("S"+(.rank|tostring)) and .rank>=1
        and (.kind=="lesson" or .kind=="note")
        and (.source_id|test("^[0-9a-f-]{36}$")) and .revision>0
        and (.content_hash|test("^[0-9a-f]{64}$"))
        and (.truncated|type)=="boolean"
        and (. as $source | any($evidence[0].items[];
            .source_id==$source.source_id and .revision==$source.revision
            and .content_hash==$source.content_hash and .graph_path==$source.graph_path)))
    and any(.sources[]; .kind=="note"
        and .title=="Find the median" and .excerpt=="alnilamprerequisitefixture"
        and (.truncated|not))' "$tmp/evidence-context" >/dev/null
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    jq -e 'any(.sources[]; .graph_path.program_id=="qa-cli-prerequisites"
            and .graph_path.objectives[0]=="median")' \
        "$tmp/evidence-context" >/dev/null
fi
check_status 404 --cookie "__Host-matrix=$token" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
endpoint="$evidence_passages_url"
check_status 200 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data "$passage_question" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
jq -e --arg id "$evidence_id" --slurpfile context "$tmp/evidence-context" '
    .evidence_id==$id and .context_policy=="ranked-prefix/1" and .policy=="extractive-passages/1"
    and .status=="found" and (.passages|length)>=1 and (.passages|length)<=3
    and any(.passages[]; .kind=="note" and .text=="alnilamprerequisitefixture")
    and all(.passages[]; . as $quote | any($context[0].sources[];
        .citation==$quote.citation and .kind==$quote.kind and .source_id==$quote.source_id
        and .revision==$quote.revision and .content_hash==$quote.content_hash
        and .excerpt[$quote.start:$quote.end]==$quote.text))
    and (has("question")|not)' "$tmp/body" >/dev/null
cp "$tmp/body" "$tmp/evidence-passages"
check_status 200 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data "$passage_question"
cmp "$tmp/evidence-passages" "$tmp/body"
check_status 200 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data '{"question":"completelyunmatchedpassagefixture"}'
jq -e '.status=="insufficient_evidence" and .passages==[]' "$tmp/body" >/dev/null
check_status 422 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data '{"question":"  "}'
check_status 422 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data '{"question":"alnilamprerequisitefixture","passages":[]}'
check_status 403 --cookie "__Host-matrix=$other_token" -H 'Sec-Fetch-Site: cross-site' \
    -H 'Content-Type: application/json' --data "$passage_question"
check_status 404 --cookie "__Host-matrix=$token" -H 'Content-Type: application/json' \
    --data "$passage_question"
[[ $(db -c "SELECT count(*) FROM retrieval.evidence_set") == 1 ]]
[[ $(db -c "SELECT NOT EXISTS(SELECT FROM retrieval.evidence_set e WHERE to_jsonb(e)::text LIKE '%alnilamprerequisitefixture%') AND NOT EXISTS(SELECT FROM retrieval.evidence_item i WHERE to_jsonb(i)::text LIKE '%alnilamprerequisitefixture%')") == t ]]
retry_evidence_request=$(jq -c '.search.query="A changed query does not replace an evidence set"' <<<"$evidence_request")
endpoint="$evidence_collection"
check_status 200 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' --data "$retry_evidence_request"
cmp "$tmp/evidence-manifest" "$tmp/body"
endpoint="$evidence_url"
check_status 200 --cookie "__Host-matrix=$other_token"
cmp "$tmp/evidence-manifest" "$tmp/body"
check_status 404 --cookie "__Host-matrix=$token" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
check_status 404 --cookie "__Host-matrix=$token" -X DELETE
check_status 403 --cookie "__Host-matrix=$other_token" -X DELETE -H 'Sec-Fetch-Site: cross-site'
if [[ ${VERIFY_RETRIEVAL_GRAPH:-0} == 1 ]]; then
    jq '.revision=2 | .objectives[].requires=[]' "$tmp/prerequisites.json" > "$tmp/prerequisites-replaced.json"
    run_prerequisite_cli "$catalog_token" --prerequisite-draft "$prerequisite_program" "$tmp/prerequisites-replaced.json"
    updated_digest=$(run_prerequisite_cli "$review_token" --review-prerequisites "$prerequisite_program" 1.0 2 |
        jq -er '.digest')
    run_prerequisite_cli "$review_token" --approve-prerequisites "$prerequisite_program" 1.0 2 "$updated_digest" 'Replace the synthetic relationship'
    [[ $(db -c "SELECT requested_generation>completed_generation FROM retrieval.context_graph_refresh WHERE singleton") == t ]]
    search_prerequisites "$other_token" |
        jq -e 'any(.hits[]; .kind=="note") and all(.hits[]; .graph_path.prerequisite_release==null)
            and all(.hits[]; .title!="Order values")' >/dev/null
else
    db -c "UPDATE workspace.note SET body='Revised after the evidence capture' WHERE body='alnilamprerequisitefixture'"
fi
endpoint="$evidence_context_url"
check_status 409 --cookie "__Host-matrix=$other_token" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
endpoint="$evidence_passages_url"
check_status 409 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data "$passage_question"
endpoint="$evidence_url"
check_status 409 --cookie "__Host-matrix=$other_token" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
check_status 204 --cookie "__Host-matrix=$other_token" -X DELETE
check_status 204 --cookie "__Host-matrix=$other_token" -X DELETE
check_status 410 --cookie "__Host-matrix=$other_token"
check_status 404 --cookie "__Host-matrix=$token"
endpoint="$evidence_context_url"
check_status 410 --cookie "__Host-matrix=$other_token" -D "$tmp/evidence-headers"
grep -iq '^cache-control: private, no-store' "$tmp/evidence-headers"
check_status 404 --cookie "__Host-matrix=$token"
endpoint="$evidence_passages_url"
check_status 410 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' \
    --data "$passage_question"
endpoint="$evidence_collection"
check_status 410 --cookie "__Host-matrix=$other_token" -H 'Content-Type: application/json' --data "$evidence_request"
[[ $(db -c 'SELECT count(*) FROM retrieval.evidence_set') == 0 ]]
[[ $(db -c 'SELECT count(*) FROM retrieval.evidence_item') == 0 ]]
db -c 'REVOKE EXECUTE ON FUNCTION retrieval.lesson_embedding_input_hash(text,text) FROM web_test'
search_prerequisites "$other_token" >/dev/null
echo "Private evidence capture, context assembly, exact cited passages, abstention and deletion passed."
if [[ ${VERIFY_REFERENCE_PROGRAMS:-0} == 1 ]]; then
    db < tests/sql/exam-objective-scale.sql
    db <<'SQL'
INSERT INTO catalog.program(program_id,name) VALUES
    ('aws-cloud-practitioner','AWS Certified Cloud Practitioner');
GRANT USAGE ON SCHEMA examination TO author_test;
GRANT EXECUTE ON FUNCTION examination.store_blueprint_draft(uuid,text,text,text,text,integer,smallint,jsonb)
    TO author_test;
SQL
    import_blueprint() {
        DATABASE_URL="postgres://author_test:$password@127.0.0.1:$dbport/postgres" target/debug/catalog-check --blueprint "$1"
    }
    packages=(content/programs/aws/cloud-practitioner)
    public_ids=()
    for package in "${packages[@]}"; do
        program=$(jq -er '.program' "$package/coverage.json")
        public_id=$(db -v program="$program" <<'SQL'
SELECT public_id FROM catalog.program WHERE program_id=:'program';
SQL
)
        public_ids+=("$public_id")
        import_matrix "$package/coverage.json"
        for lesson in "$package"/lessons/*.json; do import_lesson "$lesson"; done
        for question in "$package"/questions/*.json; do import_practice "$question"; done
        for blueprint in "$package"/blueprints/*.json; do import_blueprint "$blueprint"; done
        import_blueprint "$package/blueprints/pt-BR.json"
        jq '.title += " (conflicting replay)"' "$package/blueprints/pt-BR.json" > "$tmp/reference-conflict.json"
        if import_blueprint "$tmp/reference-conflict.json"; then
            echo "Conflicting reference blueprint accepted." >&2
            exit 1
        fi
        endpoint="$base/pt-BR/programs/$public_id"
        check_status 404 --cookie "__Host-matrix=$token"
        [[ $(db -v program="$program" <<'SQL'
SELECT (SELECT count(*) FROM examination.blueprint WHERE program_id=:'program' AND NOT available)=2
   AND NOT EXISTS(SELECT FROM content.approval WHERE program_id=:'program')
   AND NOT EXISTS(SELECT FROM assessment.approval WHERE program_id=:'program');
SQL
) == t ]]
        while read -r edition; do
            DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" \
                target/debug/catalog-check --approve "$edition" 'Disposable reference program fixture'
        done < <(db -v program="$program" <<'SQL'
SELECT edition_id FROM content.lesson WHERE program_id=:'program' ORDER BY locale;
SQL
)
        for question in "$package"/questions/*.json; do approve_practice reviewer_test "$question"; done
        db -v program="$program" <<'SQL'
BEGIN;
UPDATE examination.blueprint SET available=true WHERE program_id=:'program';
UPDATE catalog.program SET listed=true WHERE program_id=:'program';
COMMIT;
SQL
    done
    ASSESSMENT_TEST_DB="$name" TEST_BASE_URL="$base" TEST_SESSION="$token" TEST_SECOND_SESSION="$other_token" \
        TEST_AWS_PROGRAM="${public_ids[0]}" node tests/browser/reference-programs.mjs
fi
# Run after the fixtures which assert exact counts of notebook revisions and reviews.
TEST_BASE_URL="$base" TEST_SESSION="$token" TEST_SECOND_SESSION="$other_token" node tests/browser/personal-tracks.mjs
if [[ ${VERIFY_TROUBLESHOOTING:-0} == 1 ]]; then
    troubleshooting=content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json
    troubleshooting_edition=$(db <<'SQL'
SELECT edition_id FROM content.lesson
WHERE (program_id,curriculum_version,lesson_id,revision,locale)=
    ('cks','1.37','binary-integrity',1,'pt-BR');
SQL
)
    DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" \
        target/debug/catalog-check --approve "$troubleshooting_edition" 'Disposable troubleshooting fixture'
    troubleshooting_scenario=$(db -v specification="$(jq -c . "$troubleshooting")" <<'SQL'
INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
VALUES('cks','1.37','setup-5',:'specification'::jsonb,240,true)
RETURNING id;
SQL
)
    if [[ ${VERIFY_LAB_TERMINAL:-0} == 1 ]]; then
        db -v scenario="$troubleshooting_scenario" <<'SQL'
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest(specification::text,'sha256') FROM simulation.scenario WHERE id=:'scenario'::uuid;
SQL
    fi
    TEST_BASE_URL="$base" TEST_SESSION="$token" TEST_SECOND_SESSION="$other_token" \
        TEST_TROUBLESHOOTING_EDITION="$troubleshooting_edition" \
        TEST_TROUBLESHOOTING_SCENARIO="$troubleshooting_scenario" \
        node tests/browser/troubleshooting.mjs
fi
if [[ ${VERIFY_TERMINAL_METRICS:-0} == 1 ]]; then
    endpoint="http://$gateway_address/lab-terminal/ws"
    check_status 403 -H 'Origin: https://terminal-metrics-fixture.invalid'

    finish_terminal_metrics() {
        local process=$1 log=$2 step
        kill -TERM "$process"
        for ((step=0; step<120; step++)); do
            if ! kill -0 "$process" 2>/dev/null; then
                wait "$process"
                return
            fi
            sleep .1
        done
        echo "Terminal metrics process did not shut down" >&2
        sed -e "s/$password/[redacted]/g" "$log" >&2
        return 1
    }
    finish_terminal_metrics "$gateway_pid" "$tmp/gateway"
    gateway_pid=
    finish_terminal_metrics "$broker_pid" "$tmp/broker"
    broker_pid=
    {
        printf '%s\n' 'SET ROLE terminal_metrics_drill_reporter;'
        cat infrastructure/telemetry/terminal-summary.sql
    } | db
    db -f - < infrastructure/telemetry/assert-terminal-browser.sql
fi
if [[ ${VERIFY_LEARNER_JOURNEY:-0} == 1 ]]; then
    journey_edition=$(db -c "SELECT edition_id FROM content.lesson
        WHERE (program_id,curriculum_version,lesson_id,revision,locale)=('cks','1.37','binary-integrity',2,'pt-BR')")
    [[ -n $journey_edition ]]
    DATABASE_URL="postgres://reviewer_test:$password@127.0.0.1:$dbport/postgres" \
        target/debug/catalog-check --approve "$journey_edition" 'Disposable learner journey fixture'
    journey_token=$(openssl rand -hex 32)
    journey_spec=$(jq -c . content/programs/cncf/cks/labs/binary-integrity.json)
    db -v learner_token="$journey_token" -v spec="$journey_spec" <<'SQL'
WITH member AS (INSERT INTO identity.membership VALUES (gen_random_uuid(),gen_random_uuid()) RETURNING *)
INSERT INTO identity.session SELECT digest(:'learner_token','sha256'), tenant_id, user_id, now() + interval '1 hour', null FROM member;
WITH scenario AS (
    INSERT INTO simulation.scenario(program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
    VALUES ('cks','1.37','setup-5',:'spec'::jsonb,240,true)
    RETURNING specification
)
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest(specification::text,'sha256') FROM scenario;
SQL
    # A metrics drill shuts down the terminal processes after making its assertions.
    if [[ -z $gateway_pid ]]; then start_terminal_services; fi
    journey() {
        TEST_BASE_URL="$base" TEST_SECOND_SESSION="$other_token" TEST_JOURNEY_SESSION="$journey_token" \
            TEST_JOURNEY_EDITION="$journey_edition" node tests/browser/learner-journey.mjs "$1" "$tmp/journey.json"
    }
    journey learn
    journey_snapshot() {
        db -v edition="$journey_edition" \
            -v attempt="$(jq -er '.attempt | split("/") | last' "$tmp/journey.json")" \
            -v entry="$(jq -er '.entry | split("/") | last' "$tmp/journey.json")" \
            -v personal_card="$(jq -er .personalCard "$tmp/journey.json")" \
            -v remedial_card="$(jq -er .remedialCard "$tmp/journey.json")" \
            -f - < tests/sql/learner-journey.sql
    }
    journey_snapshot > "$tmp/journey-before"
    if [[ ! -s $tmp/journey-before ]]; then
        echo 'The expected learner evidence was missing before restart.' >&2
        exit 1
    fi
    kill "$gateway_pid" "$broker_pid" "$pid"
    for child in "$gateway_pid" "$broker_pid" "$pid"; do wait "$child" || true; done
    gateway_pid= broker_pid= pid=
    rm -f "$tmp/broker.sock"
    docker restart "$name" >/dev/null
    wait_database
    dbport=$(docker port "$name" 5432/tcp | cut -d: -f2)
    export LAB_WORKER_DB="postgres://lab_worker_test:$password@127.0.0.1:$dbport/postgres"
    if [[ ${VERIFY_TERMINAL_METRICS:-0} == 1 ]]; then
        export TERMINAL_METRICS_DATABASE_URL="postgres://terminal_metrics_drill_writer:$password@127.0.0.1:$dbport/postgres"
    fi
    start_application
    start_terminal_services
    journey recover
    journey_snapshot > "$tmp/journey-after"
    cmp "$tmp/journey-before" "$tmp/journey-after"
    echo 'Learner journey recovered from PostgreSQL after restarting the web server, terminal services and database.'
fi
if [[ ${VERIFY_KIND_BROWSER:-0} == 1 ]]; then
    kind_browser_token=$(openssl rand -hex 32)
    kind_browser_edition=$(uuidgen | tr '[:upper:]' '[:lower:]')
    kind_browser_scenario=$(uuidgen | tr '[:upper:]' '[:lower:]')
    kind_browser_document=$(jq -c . content/programs/cncf/cks/labs/namespace-configmap-reader.pt-BR.json)
    db -v learner_token="$kind_browser_token" <<'SQL'
WITH member AS (INSERT INTO identity.membership VALUES (gen_random_uuid(),gen_random_uuid()) RETURNING *)
INSERT INTO identity.session SELECT digest(:'learner_token','sha256'), tenant_id, user_id, now() + interval '1 hour', null FROM member;
SQL
    db -v pw="$password" -v learner_token="$kind_browser_token" \
        -v edition="$kind_browser_edition" -v scenario="$kind_browser_scenario" \
        -v scenario_document="$kind_browser_document" -f - < tests/sql/kubernetes-browser.sql
    cargo build --locked -p lab-worker
    TEST_BASE_URL="$base" TEST_SESSION="$kind_browser_token" TEST_SECOND_SESSION="$other_token" \
        TEST_KIND_EDITION="$kind_browser_edition" TEST_KIND_SCENARIO="$kind_browser_scenario" \
        LAB_TEST_DB="$name" \
        KIND_CAPTURE_DB="postgres://kind_browser_capture:$password@127.0.0.1:$dbport/postgres" \
        KIND_GRADE_DB="postgres://kind_browser_grade:$password@127.0.0.1:$dbport/postgres" \
        node tests/browser/kubernetes-policy.mjs
fi
endpoint="$base/api/session"
db -c "UPDATE identity.session SET expires_at=now()"
check_status 401 --cookie "__Host-matrix=$token"
db -c "UPDATE identity.session SET expires_at=now()+interval '1 hour', revoked_at=now()"
check_status 401 --cookie "__Host-matrix=$token"
endpoint="$base/en-US/lessons/$draft_id"
check_status 401
check_status 401 --cookie "__Host-matrix=$token"
if [[ ${VERIFY_EDITORS:-0} == 1 ]]; then
    [[ $(db -c "SELECT count(DISTINCT provider) FROM workspace.diagram_revision WHERE revision=1") == 3 ]]
fi
wc -c target/site/pkg/learning_web_bg.wasm
if [[ ${VERIFY_LIVE_SOURCES:-0} == 1 ]]; then
    db -v pw="$password" <<'SQL'
CREATE ROLE monitor_test LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA sources TO monitor_test;
GRANT SELECT, UPDATE(last_checked_at,last_observed_hash) ON sources.reference TO monitor_test;
GRANT SELECT,UPDATE,DELETE ON sources.verification TO monitor_test;
GRANT INSERT ON sources.review TO monitor_test;
-- Deliberately different baseline simulates an official source changing.
INSERT INTO sources.reference(url,publisher,approved_hash)
VALUES ('https://kubernetes.io/docs/reference/access-authn-authz/rbac/','Kubernetes',decode(repeat('00',32),'hex'));
SQL
    for ((i=0; i<2; i++)); do
        db -c 'INSERT INTO sources.verification(source_id) SELECT source_id FROM sources.reference'
        DATABASE_URL="postgres://monitor_test:$password@127.0.0.1:$dbport/postgres" SOURCE_HOSTS=kubernetes.io target/debug/source-monitor
    done
    [[ $(db -c 'SELECT count(*) FROM sources.review') == 1 ]]
    [[ $(db <<'SQL'
SELECT count(*) FROM sources.affected_lesson affected
JOIN content.lesson lesson USING(edition_id)
WHERE (lesson.program_id,lesson.curriculum_version,lesson.lesson_id)=('cks','1.37','rbac-scope')
  AND lesson.revision IN (1,2);
SQL
) == 4 ]]
    [[ $(db -c 'SELECT count(*) FROM sources.verification') == 0 ]]
    [[ $(db -c "SELECT count(*) FROM content.approval WHERE lesson_id='qa-reader'") == 2 ]]
    echo "Source change detected, deduplicated and traced to both locales of each RBAC revision."
fi

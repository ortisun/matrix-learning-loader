SELECT 'schemas|'||count(*) FROM pg_namespace
WHERE nspname IN ('identity','catalog','workspace','curriculum','content','sources','memory','simulation','retrieval','assessment','examination','analytics','study_planner','agent_tools');
SELECT 'records|'||(SELECT count(*) FROM workspace.note)||'|'||(SELECT count(*) FROM workspace.note_revision)||'|'||
       (SELECT count(*) FROM workspace.diagram_revision)||'|'||(SELECT count(*) FROM memory.card)||'|'||
       (SELECT count(*) FROM memory.review)||'|'||(SELECT count(*) FROM simulation.attempt)||'|'||
       (SELECT count(*) FROM simulation.submission)||'|'||(SELECT count(*) FROM assessment.response)||'|'||
       (SELECT count(*) FROM workspace.mistake_entry);
SELECT 'private-digest|'||encode(digest(string_agg(value,E'\n' ORDER BY value),'sha256'),'hex')
FROM (
    SELECT note_id::text||'|'||tenant_id||'|'||author_id||'|'||body AS value FROM workspace.note
    UNION ALL SELECT card_id::text||'|'||sequence||'|'||rating FROM memory.review
    UNION ALL SELECT attempt_id::text||'|'||evidence::text FROM simulation.submission
    UNION ALL SELECT attempt_id::text||'|'||result::text FROM assessment.response
) private_records;
SELECT 'pending|'||(SELECT count(*) FROM sources.verification WHERE due_at<=now() AND lease IS NULL)||'|'||
       (SELECT count(*) FROM simulation.attempt WHERE state='queued' AND cleaned_at IS NULL);
SELECT 'terminal-capture|'||a.state||'|'||
       to_char(a.terminal_io_until AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')||'|'||
       (s.sealed_at>=a.terminal_io_until)||'|'||(
           SELECT terminal_io_until IS NULL FROM simulation.attempt
           WHERE id='aaaaaaaa-9999-4999-8999-999999999999'
       )
FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
WHERE a.id='99999999-9999-4999-8999-999999999999';
SELECT 'role|'||rolname||'|'||rolsuper FROM pg_roles WHERE rolname='app_recovery_reader';
SELECT 'generation-approval|'||model.model_id||'|'||model.enabled||'|'||model.retired||'|'||
       encode(digest(to_jsonb(approval)::text,'sha256'),'hex')
FROM retrieval.generation_model model
JOIN retrieval.generation_model_approval approval USING(approval_id)
WHERE model.model_id='recovery-generation';
SELECT 'generation-tool|'||execution.tool_id||'|'||execution.tool_version||'|'||
       execution.attempt_no||'|'||execution.source_count||'|'||(execution.executed_at IS NOT NULL)||'|'||
       encode(digest(to_jsonb(execution)::text,'sha256'),'hex')
FROM agent_tools.execution execution
JOIN retrieval.generation_job job USING(job_id)
WHERE job.receipt_id='50500000-0000-4000-8000-000000000050';
SELECT 'generated-card|'||card.id||'|'||job.receipt_id||'|'||lineage.claim_ordinal||'|'||
       review.sequence||'|'||review.rating||'|'||
       encode(digest(jsonb_build_array(to_jsonb(lineage),to_jsonb(card),to_jsonb(review))::text,'sha256'),'hex')
FROM memory.generated_card lineage JOIN retrieval.generation_job job USING(job_id)
JOIN memory.card card ON card.id=lineage.card_id
JOIN memory.review review ON review.card_id=card.id
WHERE card.id='60000000-0060-4060-8060-000000000060';
SELECT 'generated-diagram|'||lineage.provider||'|'||lineage.claim_ordinal||'|'||job.receipt_id||'|'||
       encode(digest(jsonb_build_array(to_jsonb(lineage),to_jsonb(diagram))::text,'sha256'),'hex')
FROM workspace.generated_diagram lineage
JOIN workspace.diagram_revision diagram USING (tenant_id,author_id,edition_id,provider,revision)
JOIN retrieval.generation_job job USING(job_id)
WHERE lineage.request_nonce='61000000-0061-4061-8061-000000000061';
SELECT 'study-baseline|'||activity_reason||'|'||activity_source FROM study_planner.day_plan
WHERE id='60000000-0000-4000-8000-000000000036';
SELECT 'curriculum-prerequisite|'||objective_id||'|'||prerequisite_id
FROM curriculum.published_prerequisites('recovery','1.0');
BEGIN;
LOAD 'age';
SET LOCAL search_path=pg_catalog,ag_catalog,public;
SELECT 'prerequisite-graph|'||source_objective::text||'|'||target_objective::text||'|'||
       graph_revision::text||'|'||graph_digest::text
FROM ag_catalog.cypher('retrieval_context',$cypher$
    MATCH (source:Objective)-[requirement:REQUIRES]->(target:Objective)
    WHERE source.program_id='recovery' AND source.curriculum_version='1.0'
      AND target.program_id='recovery' AND target.curriculum_version='1.0'
    RETURN source.objective_id,target.objective_id,requirement.release_revision,requirement.material_digest
$cypher$) AS (source_objective ag_catalog.agtype,target_objective ag_catalog.agtype,
              graph_revision ag_catalog.agtype,graph_digest ag_catalog.agtype);
COMMIT;
SELECT 'catalog-event|'||program_id||'|'||actor_tenant_id||'|'||actor_user_id||'|'||event_id
FROM catalog.program_creation_audit WHERE program_id='recovery-draft';
SELECT 'content-audit|'||count(*)||'|'||encode(digest(string_agg(event_id::text,'|' ORDER BY event_id),'sha256'),'hex')
FROM content.authoring_event WHERE program_id='recovery-draft' AND curriculum_version='browser-1';
SELECT 'listing-audit|'||count(*)||'|'||encode(digest(string_agg(to_jsonb(event)::text,'|' ORDER BY to_jsonb(event)::text),'sha256'),'hex')
FROM catalog.listing_event event WHERE program_id='recovery-draft';
SELECT 'review-audit|'||actor_tenant_id||'|'||actor_user_id||'|'||event.event_id||'|'||event.material_digest
FROM content.browser_review_event event JOIN content.lesson lesson USING(edition_id)
WHERE lesson.program_id='recovery-draft';
SELECT 'question-audit|'||item.item_uuid||'|'||author.actor_user_id||'|'||reviewer.actor_user_id
FROM assessment.item_version item
JOIN assessment.browser_question_author_event author USING(item_uuid)
JOIN assessment.browser_question_review_event reviewer USING(item_uuid)
WHERE item.program_id='recovery-draft' AND item.item_id='restore-question';
SELECT 'blueprint-studio-audit|'||author.actor_tenant_id||'|'||author.actor_user_id||'|'||
       count(decision.request_id)||'|'||
       encode(digest(jsonb_build_array(to_jsonb(author),
           jsonb_agg(to_jsonb(decision) ORDER BY decision.visibility_version))::text,'sha256'),'hex')
FROM examination.browser_blueprint_author_event author
JOIN examination.blueprint_visibility_event decision USING(blueprint_id)
WHERE author.blueprint_id='74000000-0074-4074-8074-000000000074'
GROUP BY author.request_id;
SELECT a.item_uuid AS question_uuid, p.public_id AS question_program_uuid
FROM assessment.item_version a JOIN catalog.program p USING(program_id)
WHERE a.program_id='recovery-draft' AND a.item_id='restore-question' \gset

SELECT lesson.edition_id AS generated_edition,program.public_id AS generated_program
FROM content.lesson lesson JOIN catalog.program program USING(program_id)
WHERE lesson.program_id='recovery' AND lesson.curriculum_version='1.0'
  AND lesson.lesson_id='recovery-generated-lesson' AND lesson.locale='pt-BR' AND lesson.revision=1 \gset

SET ROLE app_recovery_telemetry_reader;
SELECT 'http-window|'||window_id::text||'|'||
       encode(digest(jsonb_build_array(started_at_ms,ended_at_ms,series)::text,'sha256'),'hex')
FROM telemetry.http_window
WHERE window_id='66000000-0066-4066-8066-000000000066';
SELECT 'worker-queue-sample|'||count(*)||'|'||
       encode(digest(jsonb_agg(to_jsonb(sample) ORDER BY bucket_at,workload)::text,'sha256'),'hex')
FROM telemetry.worker_queue_sample AS sample
HAVING count(*)>0;
SELECT 'worker-execution-window|'||window_id::text||'|'||
       encode(digest(jsonb_build_array(started_at_ms,ended_at_ms,points)::text,'sha256'),'hex')
FROM telemetry.worker_execution_window
WHERE window_id='68000000-0068-4068-8068-000000000068';
SELECT 'terminal-window|'||window_id::text||'|'||
       encode(digest(jsonb_build_array(started_at_ms,ended_at_ms,points)::text,'sha256'),'hex')
FROM telemetry.terminal_window
WHERE window_id='69000000-0069-4069-8069-000000000069';
RESET ROLE;

SELECT 'scenario-qualification|'||qualification.contract||'|'||
       encode(digest(jsonb_build_array(qualification.event_id,qualification.scenario_id,
           qualification.scenario_material_digest,qualification.provider_fingerprint,
           qualification.report,qualification.completed_at)::text,'sha256'),'hex')
FROM simulation.browser_scenario_qualification_event AS qualification
WHERE qualification.scenario_id='77000000-0077-4077-8077-000000000077';
SELECT 'scenario-adoption|'||event.scenario_id||'|'||event.legacy_was_approved||'|'||
    scenario.approved||'|'||job.state||'|'||job.material_digest
FROM simulation.browser_scenario_author_event AS event
JOIN simulation.scenario AS scenario ON scenario.id=event.scenario_id
JOIN simulation.browser_scenario_qualification_job AS job USING(scenario_id)
WHERE event.scenario_id='80000000-0080-4080-8080-000000000080';
SET ROLE app_recovery_reader;
SELECT 'scenario-studio|'||scenario.scenario_code||'|'||scenario.revision||'|'||
       scenario.ttl_seconds||'|'||scenario.approved||'|'||scenario.terminal_enabled||'|'||
       scenario.digest||'|'||scenario.rationale||'|'||encode(digest(scenario.document,'sha256'),'hex')||'|'||
       simulation.visible_scenario_qualification_status(repeat('e',64),scenario.scenario_id)
FROM simulation.reviewer_scenario(repeat('e',64),'77000000-0077-4077-8077-000000000077') scenario;
SELECT 'scenario-qualification-backlog|'||scenario.scenario_code||'|'||
       simulation.visible_scenario_qualification_status(repeat('e',64),scenario.scenario_id)||'|'||
       scenario.digest||'|'||encode(digest(scenario.document,'sha256'),'hex')
FROM simulation.reviewer_scenario(repeat('e',64),'79000000-0079-4079-8079-000000000079') scenario;
SELECT 'agent-memory|'||(entry->>'id')||'|'||(entry->>'receipt_id')||'|'||
       encode(digest(entry::text,'sha256'),'hex')
FROM jsonb_array_elements(agent_memory.list_claims(repeat('d',64))->'items') entry
WHERE entry->>'id'='64000000-0064-4064-8064-000000000064';
WITH provenance AS MATERIALIZED (
    SELECT content.lesson_generation_provenance(
        repeat('e',64),:'generated_program'::uuid,:'generated_edition'::uuid
    ) AS material
)
SELECT 'generated-lesson|'||(material->>'receipt_id')||'|'||(material->>'ordinal')||'|'||
       review.approval_rationale||'|'||
       encode(digest(jsonb_build_array(material,review.material_digest,review.body)::text,'sha256'),'hex')
FROM provenance,content.reviewer_edition(repeat('e',64),:'generated_program'::uuid,:'generated_edition'::uuid) review;
WITH graph AS MATERIALIZED (
    SELECT workspace.read_personal_note_graph(repeat('9',64),'56000000-0000-4000-8000-000000000001',NULL,20) AS source,
           workspace.read_personal_note_graph(repeat('9',64),'56000000-0000-4000-8000-000000000002',NULL,20) AS target,
           workspace.read_personal_note_graph(repeat('e',64),'56000000-0000-4000-8000-000000000001',NULL,20) AS foreign_result
)
SELECT 'personal-note-graph|'||(source->>'status')||'|'||(source->'links'->0->>'id')||'|'||
       (source->'links'->0->>'kind')||'|'||(source->'links'->0->>'direction')||'|'||
       (source->'links'->0->'note'->>'id')||'|'||(target->'links'->0->>'direction')||'|'||
       (target->'links'->0->'note'->>'id')||'|'||(source->'links'->0->>'id'=target->'links'->0->>'id')||'|'||
       (foreign_result->>'status')
FROM graph;
SELECT 'visual-card|'||
       encode(digest(memory.read_visual_face(repeat('9',64),'55555555-0055-4555-8555-555555555555',true),'sha256'),'hex')||'|'||
       encode(digest(memory.read_visual_face(repeat('9',64),'55555555-0055-4555-8555-555555555555',false),'sha256'),'hex')||'|'||
       (memory.read_visual_face(repeat('e',64),'55555555-0055-4555-8555-555555555555',true) IS NULL
        AND memory.read_visual_face(repeat('e',64),'55555555-0055-4555-8555-555555555555',false) IS NULL);
SET "learning.tenant"='cccccccc-cccc-4ccc-8ccc-cccccccccccc';
SET "learning.user"='33333333-3333-4333-8333-333333333334';
SELECT 'visual-card-recall|'||card.edition_id||'|'||schedule.reviews||'|'||
       (schedule.due_at=card.created_at)||'|'||(card.target=0.91::real)||'|'||visual.width||'|'||visual.height
FROM memory.card card JOIN memory.schedule schedule USING(id) JOIN memory.visual_card visual ON visual.card_id=card.id
WHERE card.id='55555555-0055-4555-8555-555555555555';
WITH stored AS MATERIALIZED (
    SELECT retrieval.read_evidence_set(repeat('d',64),'48480000-0000-4000-8000-000000000049') AS result,
           retrieval.read_evidence_set(repeat('e',64),'48480000-0000-4000-8000-000000000049') AS foreign_result
)
SELECT 'retrieval-evidence|'||(result->>'status')||'|'||jsonb_array_length(result->'evidence'->'items')||'|'||
       (result->'evidence'->'items'->0->>'source_id')||'|'||
       (result->'evidence'->'items'->1->'graph_path'->'objectives'->>0)||'|'||
       (foreign_result->>'status')||'|'||encode(digest((result->'evidence')::text,'sha256'),'hex')
FROM stored;
WITH assembled AS MATERIALIZED (
    SELECT retrieval.read_evidence_context(repeat('d',64),'48480000-0000-4000-8000-000000000049') AS result,
           retrieval.read_evidence_context(repeat('e',64),'48480000-0000-4000-8000-000000000049') AS foreign_result
)
SELECT 'retrieval-context|'||(result->>'status')||'|'||(result->'context'->>'captured_count')||'|'||
       jsonb_array_length(result->'context'->'sources')||'|'||
       (result->'context'->'sources'->0->>'rank')||'|'||
       (result->'context'->'sources'->0->>'excerpt')||'|'||
       (result->'context'->'sources'->1->'graph_path'->'objectives'->>0)||'|'||
       (foreign_result->>'status')||'|'||encode(digest((result->'context')::text,'sha256'),'hex')
FROM assembled;
WITH drafts AS MATERIALIZED (
    SELECT retrieval.read_generation(repeat('d',64),
               '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000050') AS finished,
           retrieval.read_generation(repeat('d',64),
               '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000051') AS pending,
           retrieval.read_generation(repeat('e',64),
               '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000050') AS foreign_result
)
SELECT 'grounded-generation|'||(finished->'job'->>'state')||'|'||(pending->'job'->>'state')||'|'||
       (finished->'job'->'answer'->'claims'->0->>'citation')||'|'||(foreign_result->>'status')||'|'||
       encode(digest((finished->'job')::text,'sha256'),'hex')
FROM drafts;
WITH recent AS MATERIALIZED (
    SELECT retrieval.library_generations(repeat('d',64),'48480000-0000-4000-8000-000000000049') AS owned,
           retrieval.library_generations(repeat('e',64),'48480000-0000-4000-8000-000000000049') AS foreign_result
)
SELECT 'library-generation-history|'||(owned->>'status')||'|'||jsonb_array_length(owned->'jobs')||'|'||
       (owned->'jobs'->0->>'state')||'|'||(owned->'jobs'->1->>'state')||'|'||
       (foreign_result->>'status')||'|'||encode(digest((owned->'jobs')::text,'sha256'),'hex')
FROM recent;
WITH review AS MATERIALIZED (
    SELECT curriculum.reviewer_prerequisites(repeat('e',64),program.public_id,'1.0',1) AS material
    FROM catalog.public_program program WHERE program.program_id='recovery'
)
SELECT 'prerequisite-review|'||(material->>'digest')||'|'||(material->>'approved')||'|'||
       encode(digest((material->'objectives')::text,'sha256'),'hex')
FROM review;
SELECT 'catalog|'||catalog.can_manage_programs(repeat('d',64))||'|'||
       (SELECT listed FROM catalog.admin_programs(repeat('d',64),NULL,10) WHERE program_id='recovery-draft')||'|'||
       (SELECT count(*) FROM catalog.public_program WHERE program_id='recovery-draft');
SELECT 'authored-content|'||inventory.version||'|'||inventory.objective_count||'|'||
       edition.title||'|'||edition.approved||'|'||encode(digest(draft.body,'sha256'),'hex')
FROM catalog.admin_programs(repeat('d',64),NULL,10) program
CROSS JOIN LATERAL curriculum.author_curricula(repeat('d',64),program.public_id) inventory
CROSS JOIN LATERAL content.author_lessons(repeat('d',64),program.public_id) edition
CROSS JOIN LATERAL content.author_lesson(repeat('d',64),program.public_id,edition.edition_id) draft
WHERE program.program_id='recovery-draft' AND edition.lesson_id='restore-editorial';
SELECT 'editorial|'||listing.listed||'|'||listing.listing_version||'|'||listing.approved_editions||'|'||review.approval_rationale||'|'||review.material_digest
FROM catalog.admin_programs(repeat('d',64),NULL,10) program
CROSS JOIN LATERAL catalog.browser_listing(repeat('d',64),program.public_id) listing
CROSS JOIN LATERAL content.author_lessons(repeat('d',64),program.public_id) edition
CROSS JOIN LATERAL content.reviewer_edition(repeat('e',64),program.public_id,edition.edition_id) review
WHERE program.program_id='recovery-draft' AND edition.lesson_id='restore-publication';
SELECT 'question-studio|'||draft.approved||'|'||draft.revision||'|'||review.approval_rationale||'|'||
       encode(digest(draft.material::text,'sha256'),'hex')||'|'||review.digest
FROM assessment.author_question(repeat('d',64),:'question_program_uuid',:'question_uuid') draft,
     assessment.reviewer_question(repeat('e',64),:'question_program_uuid',:'question_uuid') review;
SELECT 'blueprint-studio|'||blueprint.available||'|'||blueprint.ever_released||'|'||
       blueprint.visibility_version||'|'||blueprint.duration_seconds||'|'||blueprint.access_profile||'|'||
       blueprint.objective_minimum_bps||'|'||item.ordinal||'|'||item.item_id||'|'||item.revision||'|'||item.item_uuid
FROM catalog.public_program program
CROSS JOIN LATERAL examination.author_blueprint(repeat('d',64),program.public_id,
    '74000000-0074-4074-8074-000000000074') blueprint
CROSS JOIN LATERAL examination.author_blueprint_items(repeat('d',64),program.public_id,
    blueprint.blueprint_id) item
WHERE program.program_id='recovery';
SELECT 'practical-studio|'||blueprint.available||'|'||blueprint.ever_released||'|'||
       blueprint.visibility_version||'|'||blueprint.edition_id||'|'||blueprint.edition_revision||'|'||
       blueprint.scenario_id||'|'||blueprint.scenario_fingerprint||'|'||blueprint.last_rationale
FROM catalog.public_program program
CROSS JOIN LATERAL examination.author_practical_blueprint(repeat('d',64),program.public_id,
    '75000000-0075-4075-8075-000000000075') blueprint
WHERE program.program_id='recovery';
SELECT 'practical-exam|'||blueprint.attempt_id||'|'||blueprint.duration_seconds||'|'||
       attempt.state||'|'||(attempt.result->>'score')||'|'||(attempt.result->>'maximum')||'|'||
       encode(digest(jsonb_build_array(attempt.expires_at,attempt.result)::text,'sha256'),'hex')||'|'||
       (NOT EXISTS(SELECT FROM examination.read_practical_attempt(repeat('e',64),blueprint.attempt_id)))
FROM examination.list_practical_blueprints(repeat('75',32),'pt-BR') blueprint
CROSS JOIN LATERAL examination.read_practical_attempt(repeat('75',32),blueprint.attempt_id) attempt
WHERE blueprint.blueprint_id='75000000-0075-4075-8075-000000000075';
SELECT 'exam-result|'||attempt.state||'|'||(attempt.result->>'score')||'|'||(attempt.result->>'maximum')||'|'||
       encode(digest(attempt.result::text,'sha256'),'hex')
FROM examination.list_blueprints(repeat('d',64),'pt-BR') blueprint
CROSS JOIN LATERAL examination.read_attempt(repeat('d',64),blueprint.attempt_id) attempt
WHERE blueprint.blueprint_id='90000000-2222-4000-8000-000000000028';
SELECT 'exam-saved|'||(attempt.items->0->>'selected')||'|'||(attempt.items->0->>'flagged')||'|'||
       (attempt.items->0->>'revision')||'|'||(attempt.result IS NULL)||'|'||
       (NOT (attempt.items->0 ? 'correct_option_id'))
FROM examination.list_blueprints(repeat('e',64),'pt-BR') blueprint
CROSS JOIN LATERAL examination.read_attempt(repeat('e',64),blueprint.attempt_id) attempt
WHERE blueprint.blueprint_id='90000000-2222-4000-8000-000000000028';
SELECT 'strict-resume|'||attempt.access_profile||'|'||attempt.state||'|'||(attempt.items->0->>'selected')||'|'||
       (attempt.items->0->>'flagged')||'|'||(attempt.items->0->>'revision')||'|'||
       decision.status||'|'||(decision.active_attempt_id IS NULL)
FROM (SELECT attempt_id FROM examination.list_blueprints(repeat('f',64),'en-US')
      WHERE blueprint_id='90000000-2222-4000-8000-000000000029') blueprint
CROSS JOIN LATERAL examination.read_attempt_with_profile(repeat('f',64),blueprint.attempt_id) attempt
CROSS JOIN LATERAL examination.begin_web_request(repeat('a',64),'attempt',blueprint.attempt_id) decision;
SELECT 'exam-auto|'||attempt.completion_source||'|'||attempt.state||'|'||(attempt.result->>'score')||'|'||
       encode(digest(attempt.result::text,'sha256'),'hex')
FROM examination.list_blueprints(repeat('d',64),'pt-BR') blueprint
CROSS JOIN LATERAL examination.read_attempt_with_completion(repeat('d',64),blueprint.attempt_id) attempt
WHERE blueprint.blueprint_id='90000000-2222-4000-8000-000000000031';
SELECT 'exam-auto-due|'||attempt.state||'|'||(attempt.items->0->>'selected')||'|'||(attempt.completion_source IS NULL)
FROM examination.list_blueprints(repeat('e',64),'pt-BR') blueprint
CROSS JOIN LATERAL examination.read_attempt_with_completion(repeat('e',64),blueprint.attempt_id) attempt
WHERE blueprint.blueprint_id='90000000-2222-4000-8000-000000000031';
SELECT 'mistake|'||entry.entry_id||'|'||detail.source_kind||'|'||detail.category||'|'||detail.item_revision||'|'||
       detail.selected_answer||'|'||detail.correct_answer||'|'||encode(digest(detail.note,'sha256'),'hex')||'|'||
       (NOT EXISTS(SELECT FROM workspace.read_mistake(repeat('e',64),entry.entry_id)))
FROM workspace.list_mistakes(repeat('d',64),NULL) entry
CROSS JOIN LATERAL workspace.read_mistake(repeat('d',64),entry.entry_id) detail
WHERE detail.source_kind='practice';
SELECT 'lab-mistake|'||entry.entry_id||'|'||detail.source_attempt||'|'||detail.category||'|'||
       (detail.practical_result->>'score')||'|'||(detail.practical_result->>'maximum')||'|'||
       (detail.practical_result->'criteria'->0->>'path')||'|'||(detail.practical_result->'criteria'->0->>'earned')||'|'||
       (detail.practical_result->'criteria'->0->>'possible')||'|'||
       encode(digest(detail.note,'sha256'),'hex')||'|'||encode(digest(detail.practical_result::text,'sha256'),'hex')||'|'||
       (NOT EXISTS(SELECT FROM workspace.read_mistake_with_practical(repeat('e',64),entry.entry_id)))
FROM workspace.list_mistakes(repeat('d',64),NULL) entry
CROSS JOIN LATERAL workspace.read_mistake_with_practical(repeat('d',64),entry.entry_id) detail
WHERE detail.source_kind='lab';
SET "learning.tenant"='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
SET "learning.user"='11111111-1111-4111-8111-111111111111';
SELECT 'owner-a|'||(SELECT string_agg(body,',' ORDER BY body) FROM workspace.note)||'|'||
       (SELECT count(*) FROM workspace.note_revision)||'|'||(SELECT count(*) FROM workspace.diagram_revision)||'|'||
       (SELECT count(*) FROM memory.card)||'|'||(SELECT string_agg(state,',' ORDER BY state) FROM simulation.my_attempt)||'|'||
       (SELECT count(*) FROM simulation.my_practical_evidence)||'|'||(SELECT count(*) FROM assessment.my_result);
SELECT 'mistake-card|'||c.id||'|'||c.mistake_entry_id||'|'||e.source_kind||'|'||s.reviews||'|'||
       (s.due_at=c.created_at)||'|'||(c.target=0.90::real)||'|'||
       encode(digest(jsonb_build_array(c.question,c.answer)::text,'sha256'),'hex')
FROM memory.card c JOIN memory.schedule s USING (id)
CROSS JOIN LATERAL workspace.read_mistake_with_practical(repeat('d',64),c.mistake_entry_id) e
WHERE c.mistake_entry_id IS NOT NULL;

WITH decisions AS MATERIALIZED (
    SELECT review.* FROM memory.review AS review
    WHERE review.card_id='66666666-6666-4666-8666-666666666666'
),latest AS MATERIALIZED (
    SELECT * FROM decisions ORDER BY sequence DESC LIMIT 1
),summary AS (
    SELECT count(*) AS reviews,
           encode(digest(jsonb_agg(to_jsonb(decision) ORDER BY sequence)::text,'sha256'),'hex') AS decision_digest
    FROM decisions AS decision
)
SELECT 'fsrs-review|'||latest.card_id||'|'||summary.reviews||'|'||latest.sequence||'|'||latest.rating||'|'||
       latest.elapsed_days||'|'||(latest.target=0.90::real)||'|'||(latest.predicted_recall=0.80::real)||'|'||
       latest.stability||'|'||latest.stability_fast||'|'||latest.difficulty||'|'||latest.interval_days||'|'||
       latest.scheduler||'|'||cardinality(latest.parameters)||'|'||
       encode(digest(array_send(latest.parameters),'sha256'),'hex')||'|'||summary.decision_digest
FROM latest CROSS JOIN summary;
SELECT 'fsrs-schedule|'||schedule.id||'|'||schedule.reviews||'|'||
       to_char(schedule.due_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')||'|'||
       schedule.difficulty||'|'||schedule.stability||'|'||schedule.stability_fast||'|'||
       encode(digest(to_jsonb(schedule)::text,'sha256'),'hex')
FROM memory.schedule AS schedule
WHERE schedule.id='66666666-6666-4666-8666-666666666666';

WITH evidence AS MATERIALIZED (
    SELECT analytics.learner_evidence(repeat('d',64),NULL,NULL,30) AS report
)
SELECT 'learner-evidence|'||(report->'practice'->>'attempts')||'|'||
       (report->'exam'->>'attempts')||'|'||(report->'recall'->>'reviews')||'|'||
       (report->'recall'->>'due')||'|'||
       encode(digest((report-'daily'-'objectives'-'recall_calibration_input')::text,'sha256'),'hex')
FROM evidence
UNION ALL
SELECT 'learner-evidence-trends|'||days.active_count||'|'||(report->'objectives'->>'total')||'|'||
       encode(digest(jsonb_build_array(days.active,report->'objectives')::text,'sha256'),'hex')
FROM evidence
CROSS JOIN LATERAL (
    -- Only days with records participate so a UTC midnight rollover can add
    -- an empty chart bucket without changing the recovery fingerprint.
    SELECT count(*) AS active_count, jsonb_agg(value ORDER BY value->>'date') AS active
    FROM jsonb_array_elements(report->'daily') AS days(value)
    WHERE (value->'practice'->>'attempts')::bigint > 0
       OR (value->'exam'->>'attempts')::bigint > 0
       OR (value->'practical'->>'attempts')::bigint > 0
       OR (value->>'reviews')::bigint > 0
) AS days
UNION ALL
SELECT 'recall-calibration|'||(report->'recall_calibration_input'->>'total_reviews')||'|'||
       (report->'recall_calibration_input'->>'total_cohorts')||'|'||
       encode(digest((report->'recall_calibration_input')::text,'sha256'),'hex')
FROM evidence;
WITH readiness AS MATERIALIZED (
    SELECT analytics.readiness_input(repeat('d',64),NULL,NULL)->'selected' AS profile
)
SELECT fingerprint.value
FROM readiness CROSS JOIN LATERAL (VALUES
    (1,'readiness|'||coalesce(profile->>'revision','withdrawn')||'|'||
       encode(digest((profile-'strict_item_history')::text,'sha256'),'hex')),
    (2,'strict-item-history|'||(profile#>>'{strict_item_history,no_earlier,assigned}')||'|'||
       (profile#>>'{strict_item_history,earlier,assigned}')||'|'||
       (profile#>>'{strict_item_history,earlier,correct}')||'|'||
       encode(digest((profile->'strict_item_history')::text,'sha256'),'hex'))
) fingerprint(ordinal,value)
ORDER BY fingerprint.ordinal;
WITH planning AS MATERIALIZED (
    SELECT study_planner.read_daily_plan(repeat('d',64),'pt-BR') AS report,
        study_planner.read_daily_batch(repeat('d',64),'60000000-0000-4000-8000-000000000036') AS batch
)
SELECT 'study-plan|'||(report->'plan'->>'id')||'|'||(report->'preferences'->>'revision')||'|'||
       (report->'plan'->>'assigned')||'|'||(report->'plan'->>'review_minutes')||'|'||
       (report->'plan'->'activity'->>'edition')||'|'||(batch->>'remaining')||'|'||
       (batch->'card'->>'id')||'|'||encode(digest(jsonb_build_array(report,batch)::text,'sha256'),'hex')||'|'||
       (study_planner.read_daily_batch(repeat('e',64),'60000000-0000-4000-8000-000000000036') IS NULL)||'|'||
       (report->'plan'->>'activity_refreshed')||'|'||(report->'plan'->'activity'->>'reason')||'|'||
       (report->'plan'->'activity'->>'source_id')
FROM planning;
WITH planning AS MATERIALIZED (
    SELECT study_planner.read_daily_plan(repeat('d',64),'pt-BR')->'upcoming_inputs' AS forecast
)
SELECT 'study-upcoming|'||jsonb_array_length(forecast->'days')||'|'||
       (forecast->'days'->0->>'due_reviews')||'|'||jsonb_array_length(forecast->'activities')||'|'||
       encode(digest(forecast::text,'sha256'),'hex')
FROM planning;
WITH calendar AS MATERIALIZED (
    SELECT study_planner.read_calendar(repeat('d',64)) AS settings,
        study_planner.read_calendar(repeat('e',64)) AS unrelated
)
SELECT 'study-calendar|'||(settings->>'time_zone')||'|'||(settings->>'revision')||'|'||
       (settings->'availability'='[30,30,30,30,30,30,30]'::jsonb)||'|'||
       (unrelated->>'revision'='0')||'|'||encode(digest(settings::text,'sha256'),'hex')
FROM calendar;

SET "learning.tenant"='bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb';
SET "learning.user"='22222222-2222-4222-8222-222222222222';
SELECT 'owner-b|'||(SELECT string_agg(body,',' ORDER BY body) FROM workspace.note)||'|'||
       (SELECT count(*) FROM workspace.note_revision)||'|'||(SELECT count(*) FROM workspace.diagram_revision)||'|'||
       (SELECT count(*) FROM memory.card)||'|'||(SELECT string_agg(state,',' ORDER BY state) FROM simulation.my_attempt)||'|'||
       (SELECT count(*) FROM simulation.my_practical_evidence)||'|'||(SELECT count(*) FROM assessment.my_result);
RESET ROLE;

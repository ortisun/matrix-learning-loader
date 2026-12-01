\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.error_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.error_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.error_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

DO $test$
DECLARE
    owner_token text := current_setting('test.error_owner');
    other_token text := current_setting('test.error_other');
    other_tenant_token text := current_setting('test.error_other_tenant');
    edition uuid;
    practice uuid;
    correct_practice uuid;
    exam_attempt uuid;
    strict_attempt uuid;
    practice_entry uuid;
    exam_entry uuid;
    original_revision integer;
    captured record;
    detail record;
    exam_result jsonb := '{"score":0,"maximum":2,"items":[
        {"ordinal":1,"stem":"Qual princípio limita permissões?","selected":"Acesso irrestrito","correct":"Privilégio mínimo","earned":0,"feedback":"O acesso irrestrito amplia o impacto de credenciais comprometidas."},
        {"ordinal":2,"stem":"Qual recurso vincula permissões?","selected":null,"correct":"RoleBinding","earned":0,"feedback":null}]}';
BEGIN
    SELECT edition_id INTO STRICT edition FROM content.approved_edition WHERE lesson_id='qa-reader' AND locale='pt-BR';
    ASSERT NOT has_table_privilege('web_test','workspace.mistake_entry','SELECT');
    ASSERT NOT has_function_privilege('exam_grader_test','workspace.read_mistake_with_practical(text,uuid)','EXECUTE');

    SET LOCAL ROLE web_test;
    PERFORM set_config('learning.tenant',tenant_id::text,true),set_config('learning.user',user_id::text,true)
    FROM identity.resolve_session(owner_token);
    practice := assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
    correct_practice := assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
    ASSERT practice IS NOT NULL AND correct_practice IS NOT NULL;
    ASSERT (SELECT status FROM workspace.capture_mistake(owner_token,'practice',practice,1))='not_found';
    ASSERT assessment.record_response(practice,'{"choice_id":"node"}',
        '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node","correct_option_id":"role","score":0,"maximum":1,"feedback":{"outcome":"incorrect","message":"incorrect-feedback-sentinel"}}');
    ASSERT assessment.record_response(correct_practice,'{"choice_id":"role"}',
        '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"role","correct_option_id":"role","score":1,"maximum":1,"feedback":{"outcome":"correct","message":"reviewed-answer-sentinel"}}');
    ASSERT (SELECT status FROM workspace.capture_mistake(owner_token,'practice',correct_practice,1))='not_found';
    ASSERT (SELECT status FROM workspace.capture_mistake(other_token,'practice',practice,1))='not_found';
    ASSERT (SELECT status FROM workspace.capture_mistake(other_tenant_token,'practice',practice,1))='not_found';
    SELECT * INTO STRICT captured FROM workspace.capture_mistake(owner_token,'practice',practice,1);
    ASSERT captured.status='created' AND captured.entry_id IS NOT NULL;
    practice_entry := captured.entry_id;
    SELECT * INTO STRICT captured FROM workspace.capture_mistake(other_token,'practice',practice,1);
    ASSERT captured.status='not_found' AND captured.entry_id IS NULL;
    SELECT * INTO STRICT captured FROM workspace.capture_mistake(other_tenant_token,'practice',practice,1);
    ASSERT captured.status='not_found' AND captured.entry_id IS NULL;

    PERFORM set_config('learning.tenant',tenant_id::text,true),set_config('learning.user',user_id::text,true)
    FROM identity.resolve_session(other_token);
    SELECT * INTO STRICT detail FROM workspace.read_mistake_with_practical(owner_token,practice_entry);
    ASSERT detail.selected_answer='Node' AND detail.correct_answer='Role' AND detail.item_revision=1;
    ASSERT detail.feedback='incorrect-feedback-sentinel' AND cardinality(detail.source_urls)=1;
    original_revision := detail.revision;
    ASSERT workspace.save_mistake(owner_token,practice_entry,original_revision,'concept','Minha revisão')='saved';
    ASSERT workspace.save_mistake(owner_token,practice_entry,original_revision,'concept','Minha revisão')='replayed';
    ASSERT workspace.save_mistake(owner_token,practice_entry,original_revision,'other','Edição em conflito')='stale';
    ASSERT workspace.save_mistake(owner_token,practice_entry,original_revision+1,'concept',repeat('x',4001))='invalid';
    ASSERT workspace.save_mistake(other_token,practice_entry,original_revision+1,'concept','Outra pessoa')='not_found';
    ASSERT NOT EXISTS(SELECT FROM workspace.read_mistake_with_practical(other_token,practice_entry));
    SELECT * INTO STRICT captured FROM workspace.capture_mistake(owner_token,'practice',practice,1);
    ASSERT captured.status='replayed' AND captured.entry_id=practice_entry;
    SELECT * INTO STRICT detail FROM workspace.read_mistake_with_practical(owner_token,practice_entry);
    ASSERT detail.revision=original_revision+1 AND detail.note='Minha revisão';

    SELECT attempt_id INTO STRICT exam_attempt FROM examination.start_attempt(owner_token,'90000000-0000-4000-8000-000000000028') WHERE status='created';
    ASSERT examination.save_answer(owner_token,exam_attempt,1,0,'all',false)='saved';
    ASSERT (SELECT status FROM workspace.capture_mistake(owner_token,'exam',exam_attempt,1))='not_found';
    RESET ROLE;

    SET LOCAL ROLE exam_grader_test;
    ASSERT (SELECT status FROM examination.prepare_submission(owner_token,exam_attempt))='ready';
    ASSERT examination.finish_submission(owner_token,exam_attempt,exam_result)='submitted';
    RESET ROLE;

    SET LOCAL ROLE web_test;
    ASSERT (SELECT status FROM workspace.capture_mistake(other_token,'exam',exam_attempt,1))='not_found';
    ASSERT (SELECT status FROM workspace.capture_mistake(owner_token,'exam',exam_attempt,2))='not_found';
    SELECT * INTO STRICT captured FROM workspace.capture_mistake(owner_token,'exam',exam_attempt,1);
    ASSERT captured.status='created' AND captured.entry_id IS NOT NULL;
    exam_entry := captured.entry_id;
    SELECT * INTO STRICT captured FROM workspace.capture_mistake(other_token,'exam',exam_attempt,1);
    ASSERT captured.status='not_found' AND captured.entry_id IS NULL;
    SELECT * INTO STRICT detail FROM workspace.read_mistake_with_practical(owner_token,exam_entry);
    ASSERT detail.source_kind='exam' AND detail.source_ordinal=1 AND detail.objective_id='setup-5';
    ASSERT detail.selected_answer='Acesso irrestrito' AND detail.correct_answer='Privilégio mínimo';
    ASSERT (SELECT count(*) FROM workspace.list_mistakes(owner_token,NULL))=2;
    ASSERT (SELECT count(*) FROM workspace.list_mistakes(owner_token,exam_entry))=1;
    ASSERT NOT EXISTS(SELECT FROM workspace.list_mistakes(other_token,practice_entry));
    RESET ROLE;

    INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,
        stem,options,policy,authoritative_references)
    SELECT program_id,curriculum_version,objective_id,item_id,2,locale,'Revised question',
        '[{"id":"role","text":"Revised Role"},{"id":"node","text":"Revised Node"}]',policy,authoritative_references
    FROM assessment.item_version WHERE item_id='qa-practice' AND locale='pt-BR' AND revision=1;
    INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,
        correct_option_id,correct_feedback,incorrect_feedback)
    VALUES ('cks','1.37','cluster-hardening-1','qa-practice',2,'pt-BR','node','Revised key','Revised explanation');
    INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
    VALUES ('cks','1.37','cluster-hardening-1','qa-practice',2,'pt-BR','Synthetic change after capture');
    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT detail FROM workspace.read_mistake_with_practical(owner_token,practice_entry);
    ASSERT detail.item_revision=1 AND detail.selected_answer='Node' AND detail.correct_answer='Role';
    ASSERT detail.feedback='incorrect-feedback-sentinel';

    SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
    ASSERT (SELECT status FROM workspace.capture_mistake(owner_token,'practice',practice,1))='restricted';
    ASSERT workspace.save_mistake(other_tenant_token,practice_entry,original_revision+1,'concept','Bloqueada')='restricted';
    BEGIN
        PERFORM workspace.read_mistake_with_practical(owner_token,practice_entry);
        RAISE EXCEPTION 'the strict exam permitted reading a stored mistake';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM workspace.list_mistakes(other_tenant_token,NULL);
        RAISE EXCEPTION 'the strict exam permitted listing through another membership';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    RESET ROLE;

    DELETE FROM examination.attempt WHERE id=strict_attempt;
    DELETE FROM assessment.response WHERE attempt_id=practice;
    DELETE FROM examination.attempt WHERE id=exam_attempt;
    SET LOCAL ROLE web_test;
    ASSERT NOT EXISTS(SELECT FROM workspace.list_mistakes(owner_token,NULL));
    RESET ROLE;
END
$test$;
ROLLBACK;

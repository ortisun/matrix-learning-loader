\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.deadline_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.deadline_other', :'unrelated_token', true) AS unrelated_token \gset

DO $test$
DECLARE
    owner_token text := current_setting('test.deadline_owner');
    other_token text := current_setting('test.deadline_other');
    blueprint_uuid uuid := '90000000-0000-4000-8000-000000000031';
    first_attempt uuid;
    other_attempt uuid;
    claim record;
    viewed record;
    automatic_result jsonb := '{"score":1,"maximum":2,"items":[
        {"ordinal":1,"stem":"Qual princípio limita permissões?","selected":null,"correct":"Privilégio mínimo","earned":0,"feedback":null},
        {"ordinal":2,"stem":"Qual recurso vincula permissões?","selected":"RoleBinding","correct":"RoleBinding","earned":1,
         "feedback":"Um RoleBinding concede as permissões de um papel dentro de um namespace."}]}';
    manual_result jsonb := '{"score":0,"maximum":2,"items":[
        {"ordinal":1,"stem":"Qual princípio limita permissões?","selected":null,"correct":"Privilégio mínimo","earned":0,"feedback":null},
        {"ordinal":2,"stem":"Qual recurso vincula permissões?","selected":null,"correct":"RoleBinding","earned":0,"feedback":null}]}';
BEGIN
    ASSERT NOT has_function_privilege('web_test','examination.claim_expired_attempt()','EXECUTE');
    ASSERT NOT has_function_privilege('exam_grader_test','examination.claim_expired_attempt()','EXECUTE');
    ASSERT NOT has_function_privilege('exam_deadline_test','examination.prepare_submission(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('exam_deadline_test','examination.read_attempt_with_completion(text,uuid)','EXECUTE');
    ASSERT NOT has_table_privilege('exam_deadline_test','examination.attempt_item','SELECT');

    SET LOCAL ROLE web_test;
    SELECT attempt_id INTO STRICT first_attempt FROM examination.start_attempt(owner_token,blueprint_uuid)
    WHERE status='created';
    SELECT attempt_id INTO STRICT other_attempt FROM examination.start_attempt(other_token,blueprint_uuid)
    WHERE status='created';
    ASSERT examination.save_answer(owner_token,first_attempt,2,0,'binding',true)='saved';
    RESET ROLE;

    SET LOCAL ROLE exam_deadline_test;
    ASSERT NOT EXISTS(SELECT FROM examination.claim_expired_attempt()), 'an early claim must return zero rows';
    ASSERT examination.finish_expired_attempt(first_attempt,automatic_result)<>'submitted';
    RESET ROLE;

    ALTER TABLE examination.attempt DISABLE TRIGGER protect_attempt_snapshot;
    UPDATE examination.attempt SET started_at=clock_timestamp()-interval '10 minutes',
        deadline_at=clock_timestamp()-interval '10 seconds' WHERE id=first_attempt;
    UPDATE examination.attempt SET started_at=clock_timestamp()-interval '10 minutes',
        deadline_at=clock_timestamp()-interval '1 second' WHERE id=other_attempt;
    ALTER TABLE examination.attempt ENABLE TRIGGER protect_attempt_snapshot;

    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT viewed FROM examination.read_attempt_with_completion(owner_token,first_attempt);
    ASSERT viewed.state='expired' AND viewed.result IS NULL AND viewed.completion_source IS NULL;
    ASSERT NOT (viewed.items->0 ? 'correct_option_id');
    ASSERT examination.save_answer(owner_token,first_attempt,2,1,'node',false)='expired';
    RESET ROLE;

    UPDATE identity.session SET revoked_at=clock_timestamp() WHERE token_hash=digest(owner_token,'sha256');
    UPDATE examination.blueprint SET available=false WHERE id=blueprint_uuid;

    SET LOCAL ROLE exam_deadline_test;
    BEGIN
        SELECT * INTO STRICT claim FROM examination.claim_expired_attempt();
        ASSERT claim.attempt_id=first_attempt;
        RAISE EXCEPTION 'simulate interrupted claim' USING ERRCODE='P0031';
    EXCEPTION WHEN SQLSTATE 'P0031' THEN NULL;
    END;
    ASSERT examination.finish_expired_attempt(first_attempt,automatic_result)='not_claimed';
    SELECT * INTO STRICT claim FROM examination.claim_expired_attempt();
    ASSERT claim.attempt_id=first_attempt AND claim.inputs->1->>'selected'='binding';
    ASSERT claim.inputs->1->>'correct_option_id'='binding';
    ASSERT examination.finish_expired_attempt(other_attempt,manual_result)<>'submitted', 'a different attempt was never claimed';
    ASSERT examination.finish_expired_attempt(first_attempt,'{}')='invalid';
    ASSERT examination.finish_expired_attempt(first_attempt,automatic_result)='submitted';
    SELECT * INTO STRICT claim FROM examination.claim_expired_attempt();
    ASSERT claim.attempt_id=other_attempt;
    ASSERT examination.defer_expired_attempt(other_attempt,'invalid_snapshot')='deferred';
    ASSERT NOT EXISTS(SELECT FROM examination.claim_expired_attempt()), 'a deferred item must not hot-loop';
    FOR retry IN 2..5 LOOP
        RESET ROLE;
        UPDATE examination.attempt SET deadline_finalization_next_try=clock_timestamp()-interval '1 second'
        WHERE id=other_attempt;
        SET LOCAL ROLE exam_deadline_test;
        SELECT * INTO STRICT claim FROM examination.claim_expired_attempt();
        ASSERT claim.attempt_id=other_attempt;
        ASSERT examination.defer_expired_attempt(other_attempt,'invalid_snapshot')=
            CASE WHEN retry=5 THEN 'quarantined' ELSE 'deferred' END;
    END LOOP;
    ASSERT NOT EXISTS(SELECT FROM examination.claim_expired_attempt()), 'quarantined work must leave the worker queue';
    RESET ROLE;

    UPDATE identity.session SET revoked_at=NULL WHERE token_hash=digest(owner_token,'sha256');

    SET LOCAL ROLE exam_grader_test;
    ASSERT (SELECT status FROM examination.prepare_submission(owner_token,first_attempt))='replayed';
    ASSERT (SELECT status FROM examination.prepare_submission(other_token,other_attempt))='ready';
    ASSERT examination.finish_submission(other_token,other_attempt,manual_result)='submitted';
    RESET ROLE;

    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT viewed FROM examination.read_attempt_with_completion(owner_token,first_attempt);
    ASSERT viewed.state='submitted' AND viewed.result=automatic_result AND viewed.completion_source='deadline';
    ASSERT NOT EXISTS(SELECT FROM examination.read_attempt_with_completion(other_token,first_attempt));
    SELECT * INTO STRICT viewed FROM examination.read_attempt_with_completion(other_token,other_attempt);
    ASSERT viewed.state='submitted' AND viewed.result=manual_result AND viewed.completion_source='manual';
    RESET ROLE;

    BEGIN
        UPDATE examination.attempt SET completion_source='manual' WHERE id=first_attempt;
        RAISE EXCEPTION 'a stored completion source was mutable';
    EXCEPTION WHEN object_not_in_prerequisite_state OR check_violation THEN NULL;
    END;
END
$test$;

-- The full supported 50-item recipe can exceed the old 2 MiB limit even
-- with valid item text. JSON escapes these characters to six bytes each.
DO $test$
DECLARE
    owner_token text := current_setting('test.deadline_owner');
    blueprint_uuid uuid := '90000000-0000-4000-8000-000000000032';
    exam uuid;
    claim record;
    ordinal integer;
    stem text := repeat(chr(1),16384);
    correct text := repeat(chr(2),8192);
    feedback text := repeat(chr(3),16384);
    result jsonb;
BEGIN
    INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,
        stem,options,policy,authoritative_references)
    SELECT 'cks','1.37','setup-5','qa-deadline-envelope-'||n,1,'pt-BR',stem,
        jsonb_build_array(jsonb_build_object('id','a','text',correct),jsonb_build_object('id','b','text','Other')),
        'single-choice-exact/1',ARRAY['https://example.invalid/envelope']
    FROM generate_series(1,50) n;
    INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,
        correct_option_id,correct_feedback,incorrect_feedback)
    SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'a',feedback,feedback
    FROM assessment.item_version WHERE item_id LIKE 'qa-deadline-envelope-%';
    INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
    SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Synthetic size qualification'
    FROM assessment.item_version WHERE item_id LIKE 'qa-deadline-envelope-%';
    INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds)
    VALUES (blueprint_uuid,'cks','1.37','pt-BR','Full examination envelope',600);
    INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
    SELECT blueprint_uuid,substring(item_id FROM '[0-9]+$')::integer,item_uuid
    FROM assessment.item_version WHERE item_id LIKE 'qa-deadline-envelope-%';
    UPDATE examination.blueprint SET available=true WHERE id=blueprint_uuid;

    SET LOCAL ROLE web_test;
    SELECT attempt_id INTO STRICT exam FROM examination.start_attempt(owner_token,blueprint_uuid) WHERE status='created';
    FOR ordinal IN 1..50 LOOP
        ASSERT examination.save_answer(owner_token,exam,ordinal,0,'a',false)='saved';
    END LOOP;
    RESET ROLE;

    ALTER TABLE examination.attempt DISABLE TRIGGER protect_attempt_snapshot;
    UPDATE examination.attempt SET started_at=clock_timestamp()-interval '11 minutes',
        deadline_at=clock_timestamp()-interval '1 minute' WHERE id=exam;
    ALTER TABLE examination.attempt ENABLE TRIGGER protect_attempt_snapshot;

    SELECT jsonb_build_object('score',50,'maximum',50,'items',jsonb_agg(jsonb_build_object(
        'ordinal',n,'stem',stem,'selected',correct,'correct',correct,'earned',1,'feedback',feedback) ORDER BY n))
    INTO result FROM generate_series(1,50) n;
    ASSERT octet_length(result::text)>14745600;
    SET LOCAL ROLE exam_deadline_test;
    SELECT * INTO STRICT claim FROM examination.claim_expired_attempt();
    ASSERT claim.attempt_id=exam AND jsonb_array_length(claim.inputs)=50;
    ASSERT examination.finish_expired_attempt(exam,result)='submitted';
    RESET ROLE;
END
$test$;
ROLLBACK;

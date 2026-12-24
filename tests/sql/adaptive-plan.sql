\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.adaptive_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.adaptive_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.adaptive_tenant', :'other_tenant_token', true) AS tenant_token \gset

DO $test$
DECLARE
    owner_token text:=current_setting('test.adaptive_owner');
    program_uuid uuid;
    edition uuid;
    wrong_attempt uuid;
    correction uuid;
    suggestion record;
    strict_attempt uuid;
    owner_scope record;
    scenario uuid:=gen_random_uuid();
    retry uuid:=gen_random_uuid();
    sealed jsonb;
    specification jsonb := '{"id":"qa-practical-mistake","version":1,"title":"Revisar a evidência prática"}';
    partial_grade jsonb := '{"scenario":"qa-practical-mistake","version":1,"evaluator":"artifact-integrity/1",
       "score":70,"maximum":100,"criteria":[{"path":"release","earned":70,"possible":70,"kind":"matching_bytes"},
       {"path":"checksum","earned":0,"possible":30,"kind":"recorded_digest"}]}';
BEGIN
    SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
    SELECT edition_id INTO STRICT edition FROM content.published_lesson
    WHERE program_id='cks' AND curriculum_version='1.37'
      AND lesson_id='qa-reader' AND locale='pt-BR';

    SET LOCAL ROLE web_test;
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[]::uuid[],ARRAY[]::text[]));
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[gen_random_uuid()],ARRAY['1.37']));
    BEGIN
        PERFORM study_planner.session_priorities(NULL,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']);
        RAISE EXCEPTION 'anonymous session received recommendations';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM study_planner.session_priorities(owner_token,'pt-BR',ARRAY[program_uuid],ARRAY[]::text[]);
        RAISE EXCEPTION 'mismatched curriculum scope accepted';
    EXCEPTION WHEN invalid_parameter_value THEN NULL;
    END;
    SELECT * INTO STRICT suggestion FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']);
    ASSERT suggestion.reason IS NULL AND suggestion.edition_id IS NULL;
    ASSERT suggestion.program_key='cks' AND suggestion.exam_title IS NOT NULL
        AND suggestion.exam_seconds BETWEEN 1 AND 600;
    wrong_attempt:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
    ASSERT assessment.record_response(wrong_attempt,'{"choice_id":"node"}',
        '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node",
          "correct_option_id":"role","score":0,"maximum":1,
          "feedback":{"outcome":"incorrect","message":"incorrect-feedback-sentinel"}}');
    SELECT * INTO STRICT suggestion FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']);
    ASSERT suggestion.reason='practice' AND suggestion.edition_id=edition;
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['different-version']));
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        current_setting('test.adaptive_other'),'pt-BR',ARRAY[program_uuid],ARRAY['1.37'])
        WHERE reason='practice');
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        current_setting('test.adaptive_tenant'),'pt-BR',ARRAY[program_uuid],ARRAY['1.37'])
        WHERE reason='practice');

    PERFORM study_planner.session_priorities(owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']);
    correction:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
    ASSERT assessment.record_response(correction,'{"choice_id":"role"}',
        '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"role",
          "correct_option_id":"role","score":1,"maximum":1,
          "feedback":{"outcome":"correct","message":"reviewed-answer-sentinel"}}');
    RESET ROLE;
    UPDATE assessment.response SET responded_at=clock_timestamp()-interval '2 minutes'
    WHERE attempt_id=wrong_attempt;
    UPDATE assessment.response SET responded_at=clock_timestamp()-interval '1 minute'
    WHERE attempt_id=correction;
    SET LOCAL ROLE web_test;
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']) WHERE reason='practice');

    RESET ROLE;
    SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
    INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
    VALUES (scenario,'cks','1.37','cluster-hardening-1',specification,120,false);
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at,result,cleaned_at)
    SELECT retry,owner_scope.tenant_id,owner_scope.user_id,edition,scenario,specification,
        'completed',clock_timestamp()-interval '1 minute',partial_grade,clock_timestamp();
    sealed := jsonb_build_object('format','artifact-integrity/submission-v1','scenario','qa-practical-mistake',
        'version',1,'fingerprint',encode(digest(specification::text,'sha256'),'hex'),
        'artifacts',jsonb_build_array(jsonb_build_object('path','release','state',
            jsonb_build_object('status','captured','bytes',jsonb_build_array(41,42),'sha256','fixture-artifact-digest'))));
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    VALUES (retry,sealed,clock_timestamp());
    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT suggestion FROM study_planner.session_priorities(
        owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']);
    ASSERT suggestion.reason='lab' AND suggestion.retry_scenario=scenario;
    ASSERT NOT EXISTS (SELECT FROM study_planner.session_priorities(
        current_setting('test.adaptive_other'),'pt-BR',ARRAY[program_uuid],ARRAY['1.37'])
        WHERE retry_scenario IS NOT NULL);

    SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
        owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
    BEGIN
        PERFORM study_planner.session_priorities(owner_token,'pt-BR',ARRAY[program_uuid],ARRAY['1.37']);
        RAISE EXCEPTION 'strict exam allowed session suggestions';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END $test$;
ROLLBACK;

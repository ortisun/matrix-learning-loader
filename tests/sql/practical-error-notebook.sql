\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.lab_mistake_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.lab_mistake_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.lab_mistake_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

CREATE FUNCTION pg_temp.pause_practical_mistake_fixture()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.lab_attempt='93000000-0000-4000-8000-000000000033' THEN
        PERFORM pg_sleep(0.65);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER pause_practical_mistake_fixture BEFORE INSERT ON workspace.mistake_entry
FOR EACH ROW EXECUTE FUNCTION pg_temp.pause_practical_mistake_fixture();

DO $test$
DECLARE
    owner_token text := current_setting('test.lab_mistake_owner');
    other_token text := current_setting('test.lab_mistake_other');
    other_tenant_token text := current_setting('test.lab_mistake_other_tenant');
    expiring_token text := repeat('73',32);
    owner_scope record;
    edition uuid;
    scenario uuid := gen_random_uuid();
    original uuid := gen_random_uuid();
    expired_save uuid := '93000000-0000-4000-8000-000000000033';
    pending uuid := gen_random_uuid();
    without_seal uuid := gen_random_uuid();
    full_score uuid := gen_random_uuid();
    bad_path uuid := gen_random_uuid();
    bad_decimal uuid := gen_random_uuid();
    bad_trim uuid := gen_random_uuid();
    excessive_criteria uuid := gen_random_uuid();
    strict_attempt uuid;
    saved uuid;
    captured record;
    own_entry record;
    sealed jsonb;
    specification jsonb := '{"id":"qa-practical-mistake","version":1,"title":"Revisar a evidência prática"}';
    partial_grade jsonb := '{"scenario":"qa-practical-mistake","version":1,"evaluator":"artifact-integrity/1",
       "score":70,"maximum":100,"criteria":[{"path":"release","earned":70,"possible":70,"kind":"matching_bytes"},
       {"path":"checksum","earned":0,"possible":30,"kind":"recorded_digest"}]}';
BEGIN
    SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
    SELECT edition_id INTO STRICT edition FROM content.approved_edition
    WHERE lesson_id='qa-reader' AND locale='pt-BR';
    INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
    VALUES (scenario,'cks','1.37','cluster-hardening-1',specification,120,false);
    INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at,result,cleaned_at)
    SELECT fixture.id,owner_scope.tenant_id,owner_scope.user_id,edition,scenario,specification,
        fixture.state,clock_timestamp()-interval '1 minute',fixture.grade,clock_timestamp()
    FROM (VALUES
        (original,'completed',partial_grade),
        (expired_save,'completed',partial_grade),
        (pending,'expired',NULL::jsonb),
        (without_seal,'completed',partial_grade),
        (full_score,'completed',jsonb_set(jsonb_set(partial_grade,'{score}','100'),'{criteria,1,earned}','30')),
        (bad_path,'completed',jsonb_set(partial_grade,'{criteria,1,path}',to_jsonb(repeat('é',513)))),
        (bad_decimal,'completed',jsonb_set(partial_grade,'{score}','70.0')),
        (bad_trim,'completed',jsonb_set(partial_grade,'{criteria,1,path}',to_jsonb(E'checksum\t'::text))),
        (excessive_criteria,'completed',jsonb_set(jsonb_set(jsonb_set(partial_grade,'{score}','0'),'{maximum}','33'),'{criteria}',
         (SELECT jsonb_agg(jsonb_build_object('path','proof-'||n,'earned',0,'possible',1)) FROM generate_series(1,33) n)))
    ) fixture(id,state,grade);
    sealed := jsonb_build_object('format','artifact-integrity/submission-v1','scenario','qa-practical-mistake',
        'version',1,'fingerprint',encode(digest(specification::text,'sha256'),'hex'),
        'artifacts',jsonb_build_array(jsonb_build_object('path','release','state',
            jsonb_build_object('status','captured','bytes',jsonb_build_array(41,42),'sha256','fixture-artifact-digest'))));
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    SELECT id,sealed,clock_timestamp() FROM unnest(ARRAY[original,expired_save,full_score,bad_path,bad_decimal,bad_trim,excessive_criteria]) id;

    ASSERT NOT has_table_privilege('web_test','simulation.submission','SELECT');
    ASSERT NOT has_table_privilege('web_test','workspace.mistake_entry','SELECT');
    ASSERT NOT has_function_privilege('exam_grader_test','workspace.capture_lab_mistake(text,uuid)','EXECUTE');
    SET LOCAL ROLE web_test;
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,pending))='not_found';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,without_seal))='not_found';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,full_score))='not_found';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,bad_path))='not_found';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,bad_decimal))='not_found';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,bad_trim))='not_found';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,excessive_criteria))='not_found';
    SELECT * INTO STRICT captured FROM workspace.capture_lab_mistake(owner_token,original);
    ASSERT captured.status='created' AND captured.entry_id IS NOT NULL;
    saved := captured.entry_id;
    SELECT * INTO STRICT captured FROM workspace.capture_lab_mistake(other_token,original);
    ASSERT captured.status='not_found' AND captured.entry_id IS NULL;
    SELECT * INTO STRICT captured FROM workspace.capture_lab_mistake(other_tenant_token,original);
    ASSERT captured.status='not_found' AND captured.entry_id IS NULL;
    SELECT * INTO STRICT captured FROM workspace.capture_lab_mistake(owner_token,original);
    ASSERT captured.status='replayed' AND captured.entry_id=saved;
    ASSERT NOT EXISTS(SELECT FROM workspace.read_mistake_with_practical(other_token,saved));
    SELECT * INTO STRICT own_entry FROM workspace.read_mistake_with_practical(owner_token,saved);
    ASSERT own_entry.source_kind='lab' AND own_entry.source_attempt=original AND own_entry.item_revision=1;
    ASSERT own_entry.practical_result->>'score'='70' AND own_entry.practical_result->>'maximum'='100';
    ASSERT own_entry.practical_result->'criteria'->1->>'path'='checksum';
    ASSERT own_entry.practical_result->'criteria'->1->>'earned'='0';
    ASSERT NOT (own_entry.practical_result->'criteria'->0 ? 'kind');
    ASSERT own_entry.practical_result::text NOT LIKE '%fixture-artifact-digest%';
    ASSERT NOT (own_entry.practical_result ? 'artifacts');
    RESET ROLE;

    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    VALUES(digest(expiring_token,'sha256'),owner_scope.tenant_id,owner_scope.user_id,clock_timestamp()+interval '0.4 seconds');
    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT captured FROM workspace.capture_lab_mistake(expiring_token,expired_save);
    ASSERT captured.status='unauthenticated' AND captured.entry_id IS NULL;
    ASSERT (SELECT count(*) FROM workspace.list_mistakes(owner_token,NULL))=1;

    SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(owner_token,'90000000-0000-4000-8000-000000000029')
    WHERE status='created';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(owner_token,original))='restricted';
    ASSERT (SELECT status FROM workspace.capture_lab_mistake(other_tenant_token,original))='restricted';
    BEGIN
        PERFORM workspace.read_mistake_with_practical(owner_token,saved);
        RAISE EXCEPTION 'strict exam allowed reading a laboratory error';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    RESET ROLE;

    DELETE FROM examination.attempt WHERE id=strict_attempt;
    DELETE FROM simulation.submission WHERE attempt_id=original;
    SET LOCAL ROLE web_test;
    ASSERT NOT EXISTS(SELECT FROM workspace.read_mistake_with_practical(owner_token,saved));
    RESET ROLE;
END
$test$;
ROLLBACK;

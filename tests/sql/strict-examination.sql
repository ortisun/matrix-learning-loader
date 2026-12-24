\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.strict_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.strict_alternate', :'alternate_token', true) AS alternate_token \gset
SELECT set_config('test.strict_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset
SELECT set_config('test.strict_unrelated', :'unrelated_token', true) AS unrelated_token \gset

DO $test$
DECLARE
    owner_token text := current_setting('test.strict_owner');
    alternate_token text := current_setting('test.strict_alternate');
    other_tenant_token text := current_setting('test.strict_other_tenant');
    unrelated_token text := current_setting('test.strict_unrelated');
    canceled_token text := repeat('49',32);
    timed uuid := '90000000-0000-4000-8000-000000000028';
    closed_book uuid := '90000000-0000-4000-8000-000000000029';
    another_closed_book uuid := '90000000-0000-4000-8000-000000000030';
    permit record;
    decision record;
    started record;
    practice uuid;
BEGIN
    ASSERT NOT has_table_privilege('web_test','examination.attempt','SELECT');
    ASSERT NOT has_function_privilege('web_test','examination.active_strict_attempt(uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('web_test','examination.prepare_submission(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('exam_grader_test','examination.begin_web_request(text,text,uuid)','EXECUTE');

    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    SELECT digest(canceled_token,'sha256'),tenant_id,user_id,clock_timestamp()+interval '1 minute'
    FROM identity.resolve_session(owner_token);

    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT permit FROM examination.begin_web_request(owner_token,'study',NULL);
    ASSERT permit.status='allowed' AND permit.permit_id IS NOT NULL;
    ASSERT NOT examination.finish_web_request(alternate_token,permit.permit_id);
    ASSERT NOT examination.finish_web_request(unrelated_token,permit.permit_id);
    SELECT attempt_id INTO STRICT practice FROM examination.start_attempt(owner_token,timed);
    ASSERT practice IS NOT NULL, 'an ordinary timed exam can coexist with a study request';
    SELECT * INTO STRICT decision FROM examination.start_attempt(other_tenant_token,closed_book);
    ASSERT decision.status='busy' AND decision.attempt_id IS NULL,
        'an admitted study request must defer strict start before its clock runs';
    ASSERT examination.finish_web_request(owner_token,permit.permit_id);
    ASSERT NOT examination.finish_web_request(owner_token,permit.permit_id);

    SELECT * INTO STRICT permit FROM examination.begin_web_request(canceled_token,'study',NULL);
    ASSERT permit.status='allowed';
    RESET ROLE;
    DELETE FROM identity.session WHERE token_hash=digest(canceled_token,'sha256');
    SET LOCAL ROLE web_test;
    ASSERT NOT examination.finish_web_request(canceled_token,permit.permit_id),
        'a removed session must never deliver its admitted response';
    SELECT * INTO STRICT decision FROM examination.start_attempt(owner_token,closed_book);
    ASSERT decision.status='busy' AND decision.attempt_id IS NULL,
        'cancellation must leave its lease in force until expiry';
    RESET ROLE;
    UPDATE examination.web_request_permit SET issued_at=clock_timestamp()-interval '13 seconds',
        expires_at=clock_timestamp()-interval '1 second' WHERE id=permit.permit_id;
    SET LOCAL ROLE web_test;

    SELECT * INTO STRICT started FROM examination.start_attempt(owner_token,closed_book);
    ASSERT started.status='created' AND started.attempt_id IS NOT NULL;
    SELECT * INTO STRICT decision FROM examination.start_attempt(alternate_token,closed_book);
    ASSERT decision.status='replayed' AND decision.attempt_id=started.attempt_id;
    SELECT * INTO STRICT decision FROM examination.start_attempt(alternate_token,another_closed_book);
    ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;
    SELECT * INTO STRICT decision FROM examination.start_attempt(other_tenant_token,closed_book);
    ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;

    SELECT * INTO STRICT decision FROM examination.begin_web_request(alternate_token,'study',NULL);
    ASSERT decision.status='restricted' AND decision.active_attempt_id=started.attempt_id
        AND decision.permit_id IS NULL;
    SELECT * INTO STRICT decision FROM examination.begin_web_request(other_tenant_token,'attempt',started.attempt_id);
    ASSERT decision.status='restricted' AND decision.active_attempt_id IS NULL
        AND decision.permit_id IS NULL;
    SELECT * INTO STRICT decision FROM examination.begin_web_request(unrelated_token,'study',NULL);
    ASSERT decision.status='allowed' AND decision.active_attempt_id IS NULL;
    ASSERT examination.finish_web_request(unrelated_token,decision.permit_id);
    SELECT * INTO STRICT decision FROM examination.begin_web_request(alternate_token,'resume',NULL);
    ASSERT decision.status='allowed';
    ASSERT examination.finish_web_request(alternate_token,decision.permit_id);
    ASSERT (SELECT count(*) FROM examination.list_blueprints_with_profile(alternate_token,'en-US'))=1;
    ASSERT (SELECT access_profile FROM examination.list_blueprints_with_profile(alternate_token,'en-US')
        WHERE attempt_id=started.attempt_id)='strict-theory-closed-book/1';
    ASSERT NOT EXISTS(SELECT FROM examination.read_attempt_with_profile(alternate_token,practice));
    ASSERT NOT EXISTS(SELECT FROM examination.my_exam_history(alternate_token,'en-US')
        WHERE attempt_id IS DISTINCT FROM started.attempt_id OR can_retake);
    SELECT * INTO STRICT decision FROM examination.start_attempt(alternate_token,timed,practice);
    ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;
    ASSERT examination.save_answer(alternate_token,practice,1,0,'least',false)='restricted';
    ASSERT examination.save_answer(alternate_token,started.attempt_id,1,0,'least',true)='saved';
    RESET ROLE;

    SET LOCAL ROLE exam_grader_test;
    ASSERT (SELECT status FROM examination.prepare_submission(alternate_token,practice))='restricted';
    RESET ROLE;

    BEGIN
        UPDATE examination.blueprint SET access_profile='timed-practice/1' WHERE id=closed_book;
        RAISE EXCEPTION 'released access profile was mutable';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        UPDATE examination.attempt SET access_profile='timed-practice/1' WHERE id=started.attempt_id;
        RAISE EXCEPTION 'snapshotted access profile was mutable';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    ALTER TABLE examination.attempt DISABLE TRIGGER protect_attempt_snapshot;
    UPDATE examination.attempt SET started_at=clock_timestamp()-interval '4 minutes',
        deadline_at=clock_timestamp()-interval '1 second' WHERE id=started.attempt_id;
    ALTER TABLE examination.attempt ENABLE TRIGGER protect_attempt_snapshot;

    SET LOCAL ROLE web_test;
    SELECT * INTO STRICT decision FROM examination.begin_web_request(other_tenant_token,'study',NULL);
    ASSERT decision.status='allowed' AND decision.active_attempt_id IS NULL;
    ASSERT examination.finish_web_request(other_tenant_token,decision.permit_id);
    ASSERT (SELECT state FROM examination.read_attempt_with_profile(alternate_token,started.attempt_id))='expired';
    ASSERT examination.save_answer(alternate_token,started.attempt_id,1,1,'all',false)='expired';
    RESET ROLE;
END
$test$;
ROLLBACK;

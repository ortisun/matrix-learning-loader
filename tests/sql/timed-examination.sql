\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE examination_web_test NOLOGIN;
GRANT USAGE ON SCHEMA examination TO examination_web_test;
GRANT EXECUTE ON FUNCTION examination.list_blueprints(text,text),
    examination.start_attempt(text,uuid),examination.start_attempt(text,uuid,uuid),
    examination.my_exam_history(text,text),examination.my_exam_overview(text,text),examination.read_attempt(text,uuid),
    examination.save_answer(text,uuid,integer,integer,text,boolean)
TO examination_web_test;

CREATE ROLE examination_grader_test NOLOGIN;
GRANT USAGE ON SCHEMA examination TO examination_grader_test;
GRANT EXECUTE ON FUNCTION examination.prepare_submission(text,uuid),
    examination.finish_submission(text,uuid,jsonb)
TO examination_grader_test;

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('exam-fixture','Examination fixture',true),
       ('exam-other','Other examination fixture',true),
       ('exam-unlisted','Unlisted examination fixture',false);

INSERT INTO curriculum.inventory(program_id,version,document) VALUES
('exam-fixture','1','{"program":"exam-fixture","version":"1","domains":[{"id":"exam-domain","objectives":[{"id":"exam-objective","competency":"Timed examination"}]}]}'),
('exam-other','1','{"program":"exam-other","version":"1","domains":[{"id":"exam-domain","objectives":[{"id":"exam-objective","competency":"Other examination"}]}]}'),
('exam-unlisted','1','{"program":"exam-unlisted","version":"1","domains":[{"id":"exam-domain","objectives":[{"id":"exam-objective","competency":"Unlisted examination"}]}]}');

INSERT INTO assessment.item_version(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    stem,options,policy,authoritative_references
) VALUES
('exam-fixture','1','exam-objective','exam-q1',1,'en-US','Original question one',
 '[{"id":"a","text":"Option A"},{"id":"b","text":"Option B"},{"id":"c","text":"Option C"}]',
 'single-choice-exact/1',ARRAY['https://example.test/q1']),
('exam-fixture','1','exam-objective','exam-q2',1,'en-US','Original question two',
 '[{"id":"b","text":"Second"},{"id":"a","text":"First"},{"id":"c","text":"Third"}]',
 'single-choice-exact/1',ARRAY['https://example.test/q2']),
('exam-fixture','1','exam-objective','exam-unapproved',1,'en-US','Unapproved question',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/unapproved']),
('exam-other','1','exam-objective','exam-other-q',1,'en-US','Other program question',
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]',
 'single-choice-exact/1',ARRAY['https://example.test/other']);

INSERT INTO assessment.item_key(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    correct_option_id,correct_feedback,incorrect_feedback
) VALUES
('exam-fixture','1','exam-objective','exam-q1',1,'en-US','a','Q1 correct feedback','Q1 incorrect feedback'),
('exam-fixture','1','exam-objective','exam-q2',1,'en-US','b','Q2 correct feedback','Q2 incorrect feedback'),
('exam-fixture','1','exam-objective','exam-unapproved',1,'en-US','a','Correct','Incorrect'),
('exam-other','1','exam-objective','exam-other-q',1,'en-US','a','Correct','Incorrect');

INSERT INTO assessment.approval(
    program_id,curriculum_version,objective_id,item_id,revision,locale,rationale
)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Exam fixture approval'
FROM assessment.item_version WHERE item_id IN ('exam-q1','exam-q2','exam-other-q');

INSERT INTO examination.blueprint(
    program_id,curriculum_version,locale,title,duration_seconds
) VALUES
('exam-fixture','1','en-US','Main timed examination',3600),
('exam-fixture','1','en-US','Expiry examination',1),
('exam-fixture','1','en-US','Rollback examination',3600),
('exam-fixture','1','en-US','Deadline wait examination',1),
('exam-fixture','1','en-US','Gap examination',3600),
('exam-fixture','1','en-US','Unapproved examination',3600),
('exam-fixture','1','en-US','Mismatched examination',3600),
('exam-fixture','1','en-US','Unavailable examination',3600),
('exam-unlisted','1','en-US','Unlisted examination',3600);

SELECT set_config('test.exam_main',id::text,true)
FROM examination.blueprint WHERE title='Main timed examination';
SELECT set_config('test.exam_expiry',id::text,true)
FROM examination.blueprint WHERE title='Expiry examination';
SELECT set_config('test.exam_rollback',id::text,true)
FROM examination.blueprint WHERE title='Rollback examination';
SELECT set_config('test.exam_deadline_wait',id::text,true)
FROM examination.blueprint WHERE title='Deadline wait examination';
SELECT set_config('test.exam_gap',id::text,true)
FROM examination.blueprint WHERE title='Gap examination';
SELECT set_config('test.exam_unapproved',id::text,true)
FROM examination.blueprint WHERE title='Unapproved examination';
SELECT set_config('test.exam_mismatch',id::text,true)
FROM examination.blueprint WHERE title='Mismatched examination';
SELECT set_config('test.exam_unavailable',id::text,true)
FROM examination.blueprint WHERE title='Unavailable examination';
SELECT set_config('test.exam_unlisted',id::text,true)
FROM examination.blueprint WHERE title='Unlisted examination';

INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_main')::uuid,ordinal,item_uuid FROM (
    SELECT 1 ordinal,item_uuid FROM assessment.item_version WHERE item_id='exam-q1'
    UNION ALL
    SELECT 2,item_uuid FROM assessment.item_version WHERE item_id='exam-q2'
) items;
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_expiry')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-q1';
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_rollback')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-q1';
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_deadline_wait')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-q1';
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_gap')::uuid,ordinal,item_uuid FROM (
    SELECT 1 ordinal,item_uuid FROM assessment.item_version WHERE item_id='exam-q1'
    UNION ALL
    SELECT 3,item_uuid FROM assessment.item_version WHERE item_id='exam-q2'
) items;
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_unapproved')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-unapproved';
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_mismatch')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-other-q';
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_unavailable')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-q1';
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT current_setting('test.exam_unlisted')::uuid,1,item_uuid
FROM assessment.item_version WHERE item_id='exam-q1';

-- Both questions have their key first. Only the main exam may reorder them.
INSERT INTO examination.independent_options(blueprint_id,program_id)
VALUES(current_setting('test.exam_main')::uuid,'exam-fixture');

UPDATE examination.blueprint SET available=true
WHERE title<>'Unavailable examination';

DO $test$
DECLARE
    tenant uuid := '91000000-0000-0000-0000-000000000001';
    owner_one uuid := '92000000-0000-0000-0000-000000000001';
    owner_two uuid := '92000000-0000-0000-0000-000000000002';
    owner_three uuid := '92000000-0000-0000-0000-000000000003';
    other_tenant uuid := '91000000-0000-0000-0000-000000000002';
    expired_user uuid := '92000000-0000-0000-0000-000000000004';
    revoked_user uuid := '92000000-0000-0000-0000-000000000005';
BEGIN
    INSERT INTO identity.membership(tenant_id,user_id) VALUES
        (tenant,owner_one),(tenant,owner_two),(tenant,owner_three),
        (other_tenant,owner_one),(tenant,expired_user),(tenant,revoked_user);
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
        (digest(repeat('a1',32),'sha256'),tenant,owner_one,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('a2',32),'sha256'),tenant,owner_two,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('a3',32),'sha256'),tenant,owner_three,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('a4',32),'sha256'),other_tenant,owner_one,clock_timestamp()+interval '1 hour',NULL),
        (digest(repeat('a5',32),'sha256'),tenant,expired_user,clock_timestamp()-interval '1 second',NULL),
        (digest(repeat('a6',32),'sha256'),tenant,revoked_user,clock_timestamp()+interval '1 hour',clock_timestamp());
END
$test$;

-- A released blueprint keeps identity and recipe immutable while availability
-- remains an operator-controlled withdrawal toggle.
DO $test$
BEGIN
    BEGIN
        UPDATE examination.blueprint SET title='Changed title'
        WHERE id=current_setting('test.exam_main')::uuid;
        RAISE EXCEPTION 'released blueprint title changed';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
        SELECT current_setting('test.exam_main')::uuid,3,item_uuid
        FROM assessment.item_version WHERE item_id='exam-unapproved';
        RAISE EXCEPTION 'released blueprint recipe changed';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE
    token text := repeat('a1',32);
    started record;
    replay record;
BEGIN
    ASSERT (SELECT item_count FROM examination.list_blueprints(token,'en-US')
            WHERE blueprint_id=current_setting('test.exam_main')::uuid)=2;
    ASSERT NOT EXISTS(SELECT FROM examination.list_blueprints(token,'pt-BR'));
    BEGIN
        PERFORM examination.list_blueprints('short','en-US');
        RAISE EXCEPTION 'unauthenticated blueprint list accepted';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;

    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,'93000000-0000-0000-0000-000000000099'
    );
    ASSERT started.status='not_found' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,current_setting('test.exam_unavailable')::uuid
    );
    ASSERT started.status='not_found' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,current_setting('test.exam_unlisted')::uuid
    );
    ASSERT started.status='not_found' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,current_setting('test.exam_gap')::uuid
    );
    ASSERT started.status='invalid' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,current_setting('test.exam_unapproved')::uuid
    );
    ASSERT started.status='invalid' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,current_setting('test.exam_mismatch')::uuid
    );
    ASSERT started.status='invalid' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        repeat('a5',32),current_setting('test.exam_main')::uuid
    );
    ASSERT started.status='unauthenticated' AND started.attempt_id IS NULL;
    SELECT * INTO STRICT started FROM examination.start_attempt(
        repeat('a6',32),current_setting('test.exam_main')::uuid
    );
    ASSERT started.status='unauthenticated' AND started.attempt_id IS NULL;

    SELECT * INTO STRICT started FROM examination.start_attempt(
        token,current_setting('test.exam_main')::uuid
    );
    ASSERT started.status='created' AND started.attempt_id IS NOT NULL;
    SELECT * INTO STRICT replay FROM examination.start_attempt(
        token,current_setting('test.exam_main')::uuid
    );
    ASSERT replay.status='replayed' AND replay.attempt_id=started.attempt_id;
    PERFORM set_config('test.exam_attempt',started.attempt_id::text,true);
END
$test$;
RESET ROLE;

-- The two keys must occupy different slots. Both attempts and result
-- review use the stored order, with every original id/text pair intact.
DO $test$
DECLARE positions integer;
BEGIN
    SELECT count(DISTINCT choice.slot) INTO positions
    FROM examination.attempt_item i
    CROSS JOIN LATERAL jsonb_array_elements(i.options) WITH ORDINALITY choice(value,slot)
    WHERE i.attempt_id=current_setting('test.exam_attempt')::uuid
      AND choice.value->>'id'=i.correct_option_id;
    ASSERT positions=2, 'an authoring position must not give away the key';
    ASSERT NOT EXISTS (
        SELECT FROM examination.attempt_item i JOIN assessment.item_version v USING(item_uuid)
        WHERE i.attempt_id=current_setting('test.exam_attempt')::uuid
          AND (NOT i.options @> v.options OR jsonb_array_length(i.options)<>jsonb_array_length(v.options))
    );
END
$test$;

-- Withdrawal does not hide the durable resumable attempt from its owner.
UPDATE examination.blueprint SET available=false
WHERE id=current_setting('test.exam_main')::uuid;
SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE attempt_view record;
BEGIN
    ASSERT (SELECT attempt_id FROM examination.list_blueprints(
        repeat('a1',32),'en-US'
    ) WHERE blueprint_id=current_setting('test.exam_main')::uuid)
        =current_setting('test.exam_attempt')::uuid;
    ASSERT NOT EXISTS(
        SELECT FROM examination.list_blueprints(repeat('a2',32),'en-US')
        WHERE blueprint_id=current_setting('test.exam_main')::uuid
    );

    SELECT * INTO STRICT attempt_view FROM examination.read_attempt(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid
    );
    ASSERT attempt_view.title='Main timed examination'
       AND attempt_view.locale='en-US' AND attempt_view.state='active'
       AND attempt_view.remaining_seconds>0 AND attempt_view.result IS NULL
       AND jsonb_array_length(attempt_view.items)=2
       AND attempt_view.items->0->>'stem'='Original question one'
       AND attempt_view.items->0->'selected'='null'::jsonb
       AND (attempt_view.items->0->>'flagged')::boolean=false
       AND (attempt_view.items->0->>'revision')::integer=0
       AND NOT (attempt_view.items->0 ? 'correct_option_id')
       AND NOT (attempt_view.items->0 ? 'correct_feedback');
    ASSERT NOT EXISTS(SELECT FROM examination.read_attempt(
        repeat('a2',32),current_setting('test.exam_attempt')::uuid
    ));

    -- Malicious GUC values never substitute for the exact session owner.
    PERFORM set_config('learning.tenant','91000000-0000-0000-0000-000000000001',true);
    PERFORM set_config('learning.user','92000000-0000-0000-0000-000000000001',true);
    ASSERT NOT EXISTS(SELECT FROM examination.read_attempt(
        repeat('a4',32),current_setting('test.exam_attempt')::uuid
    ));
END
$test$;
RESET ROLE;

SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE attempt_id uuid := current_setting('test.exam_attempt')::uuid;
BEGIN
    ASSERT examination.save_answer(repeat('a1',32),attempt_id,0,0,'a',false)='invalid';
    ASSERT examination.save_answer(repeat('a1',32),attempt_id,1,0,'missing',false)='invalid';
    ASSERT examination.save_answer(repeat('a1',32),attempt_id,1,0,'a',false)='saved';
    ASSERT examination.save_answer(repeat('a1',32),attempt_id,1,0,'a',false)='replayed';
    ASSERT examination.save_answer(repeat('a1',32),attempt_id,1,0,'b',false)='stale';
    ASSERT examination.save_answer(repeat('a1',32),attempt_id,1,1,'a',true)='saved';
    ASSERT examination.save_answer(repeat('a2',32),attempt_id,1,2,'a',true)='not_found';
    ASSERT examination.save_answer('short',attempt_id,1,2,'a',true)='unauthenticated';
END
$test$;
RESET ROLE;

-- Changing legacy question rows after start cannot alter the attempt snapshot.
UPDATE assessment.item_version SET stem='Mutated legacy question'
WHERE item_id='exam-q1';
UPDATE assessment.item_key SET correct_option_id='b',correct_feedback='Mutated feedback'
WHERE item_id='exam-q1';

SET LOCAL ROLE examination_grader_test;
DO $test$
DECLARE
    prepared record;
    outcome text;
    result jsonb := '{
      "score":1,"maximum":2,"items":[
        {"ordinal":1,"stem":"Original question one","selected":"Option A","correct":"Option A","earned":1,"feedback":"Q1 correct feedback"},
        {"ordinal":2,"stem":"Original question two","selected":null,"correct":"Second","earned":0,"feedback":null}
      ]
    }';
BEGIN
    SELECT * INTO STRICT prepared FROM examination.prepare_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid
    );
    ASSERT prepared.status='ready' AND jsonb_array_length(prepared.inputs)=2
       AND prepared.inputs->0->>'stem'='Original question one'
       AND prepared.inputs->0->>'correct_option_id'='a'
       AND prepared.inputs->0->>'correct_feedback'='Q1 correct feedback';
    ASSERT examination.finish_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,'[]'::jsonb
    )='invalid';
    ASSERT examination.finish_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,
        jsonb_set(result #- '{items,0,selected}','{items,0,unknown}','true'::jsonb)
    )='invalid';
    outcome := examination.finish_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,result
    );
    ASSERT outcome='submitted';
    ASSERT examination.finish_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,result
    )='replayed';
    ASSERT examination.finish_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,
        jsonb_set(result,'{items,0,feedback}','"Changed feedback"')
    )='conflict';
    ASSERT examination.finish_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,
        jsonb_set(result,'{score}','0')
    )='conflict';
    SELECT * INTO STRICT prepared FROM examination.prepare_submission(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid
    );
    ASSERT prepared.status='replayed' AND prepared.inputs IS NULL;
    SELECT * INTO STRICT prepared FROM examination.prepare_submission(
        repeat('a2',32),current_setting('test.exam_attempt')::uuid
    );
    ASSERT prepared.status='not_found' AND prepared.inputs IS NULL;
END
$test$;
RESET ROLE;

SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE attempt_view record;
BEGIN
    SELECT * INTO STRICT attempt_view FROM examination.read_attempt(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid
    );
    ASSERT attempt_view.state='submitted' AND attempt_view.remaining_seconds>0
       AND attempt_view.result->>'score'='1';
    ASSERT examination.save_answer(
        repeat('a1',32),current_setting('test.exam_attempt')::uuid,2,0,'b',false
    )='submitted';
END
$test$;
RESET ROLE;

-- Expiry blocks new answers but still permits grading the saved snapshot.
SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE started record;
BEGIN
    SELECT * INTO STRICT started FROM examination.start_attempt(
        repeat('a2',32),current_setting('test.exam_expiry')::uuid
    );
    ASSERT started.status='created';
    PERFORM set_config('test.expiry_attempt',started.attempt_id::text,true);
END
$test$;
RESET ROLE;
SELECT pg_sleep(1.1);

SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE attempt_view record;
BEGIN
    SELECT * INTO STRICT attempt_view FROM examination.read_attempt(
        repeat('a2',32),current_setting('test.expiry_attempt')::uuid
    );
    ASSERT attempt_view.state='expired' AND attempt_view.remaining_seconds=0;
    ASSERT examination.save_answer(
        repeat('a2',32),current_setting('test.expiry_attempt')::uuid,1,0,'a',false
    )='expired';
END
$test$;
RESET ROLE;

SET LOCAL ROLE examination_grader_test;
DO $test$
DECLARE
    prepared record;
    result jsonb := '{
      "score":0,"maximum":1,"items":[
        {"ordinal":1,"stem":"Mutated legacy question","selected":null,"correct":"Option B","earned":0,"feedback":null}
      ]
    }';
BEGIN
    SELECT * INTO STRICT prepared FROM examination.prepare_submission(
        repeat('a2',32),current_setting('test.expiry_attempt')::uuid
    );
    ASSERT prepared.status='ready';
    ASSERT examination.finish_submission(
        repeat('a2',32),current_setting('test.expiry_attempt')::uuid,result
    )='submitted';
END
$test$;
RESET ROLE;

-- A trigger-side session expiry rolls back an autosave and its revision.
SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE started record;
BEGIN
    SELECT * INTO STRICT started FROM examination.start_attempt(
        repeat('a3',32),current_setting('test.exam_rollback')::uuid
    );
    ASSERT started.status='created';
    PERFORM set_config('test.rollback_attempt',started.attempt_id::text,true);
END
$test$;
RESET ROLE;

CREATE FUNCTION pg_temp.expire_answer_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $function$
BEGIN
    IF NEW.attempt_id=current_setting('test.rollback_attempt')::uuid
       AND NEW.selected_option='b' THEN
        UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
        WHERE token_hash=public.digest(repeat('a3',32),'sha256');
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER zz_expire_answer_session
BEFORE UPDATE ON examination.attempt_item
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_answer_session();

SET LOCAL ROLE examination_web_test;
DO $test$
BEGIN
    ASSERT examination.save_answer(
        repeat('a3',32),current_setting('test.rollback_attempt')::uuid,1,0,'b',false
    )='unauthenticated';
    ASSERT EXISTS(SELECT FROM examination.read_attempt(
        repeat('a3',32),current_setting('test.rollback_attempt')::uuid
    ));
END
$test$;
RESET ROLE;
DROP TRIGGER zz_expire_answer_session ON examination.attempt_item;

-- The deadline is checked again after the item-row/trigger wait. Crossing it
-- inside the autosave subtransaction leaves the answer and revision untouched.
SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE started record;
BEGIN
    SELECT * INTO STRICT started FROM examination.start_attempt(
        repeat('a3',32),current_setting('test.exam_deadline_wait')::uuid
    );
    ASSERT started.status='created';
    PERFORM set_config('test.deadline_wait_attempt',started.attempt_id::text,true);
END
$test$;
RESET ROLE;

CREATE FUNCTION pg_temp.delay_answer_past_deadline()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $function$
BEGIN
    IF NEW.attempt_id=current_setting('test.deadline_wait_attempt')::uuid THEN
        PERFORM pg_sleep(1.1);
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER zz_delay_answer_past_deadline
BEFORE UPDATE ON examination.attempt_item
FOR EACH ROW EXECUTE FUNCTION pg_temp.delay_answer_past_deadline();
SET LOCAL ROLE examination_web_test;
DO $test$
BEGIN
    ASSERT examination.save_answer(
        repeat('a3',32),current_setting('test.deadline_wait_attempt')::uuid,1,0,'a',false
    )='expired';
END
$test$;
RESET ROLE;
DROP TRIGGER zz_delay_answer_past_deadline ON examination.attempt_item;

DO $test$
DECLARE saved record;
BEGIN
    SELECT * INTO STRICT saved FROM examination.attempt_item
    WHERE attempt_id=current_setting('test.rollback_attempt')::uuid AND ordinal=1;
    ASSERT saved.selected_option IS NULL AND NOT saved.flagged AND saved.answer_revision=0;
    SELECT * INTO STRICT saved FROM examination.attempt_item
    WHERE attempt_id=current_setting('test.deadline_wait_attempt')::uuid AND ordinal=1;
    ASSERT saved.selected_option IS NULL AND NOT saved.flagged AND saved.answer_revision=0;
    ASSERT (SELECT count(*) FROM examination.attempt
            WHERE blueprint_id=current_setting('test.exam_main')::uuid
              AND tenant_id='91000000-0000-0000-0000-000000000001'
              AND learner_id='92000000-0000-0000-0000-000000000001')=1;
END
$test$;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('examination_web_test','examination.blueprint','SELECT');
    ASSERT NOT has_table_privilege('examination_web_test','examination.attempt','SELECT');
    ASSERT NOT has_table_privilege('examination_web_test','examination.attempt_item','SELECT');
    ASSERT NOT has_function_privilege('examination_web_test',
        'examination.prepare_submission(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('examination_grader_test',
        'examination.read_attempt(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'examination.list_blueprints(text,text)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'examination.finish_submission(text,uuid,jsonb)','EXECUTE');
END
$test$;

-- Withdrawal blocks a fresh start, while ordinary retries can still reopen the result.
SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE original uuid:=current_setting('test.exam_attempt')::uuid;
    blueprint uuid:=current_setting('test.exam_main')::uuid;
BEGIN
    ASSERT (SELECT status FROM examination.start_attempt(repeat('a1',32),blueprint,original))='not_found';
    ASSERT (SELECT attempt_id FROM examination.start_attempt(repeat('a1',32),blueprint))=original;
END $test$;
RESET ROLE;
UPDATE examination.blueprint SET available=true WHERE id=current_setting('test.exam_main')::uuid;
SET LOCAL ROLE examination_web_test;
DO $test$
DECLARE original uuid:=current_setting('test.exam_attempt')::uuid;
    blueprint uuid:=current_setting('test.exam_main')::uuid;
    fresh record;
BEGIN
    ASSERT (SELECT status FROM examination.start_attempt(repeat('a4',32),blueprint,original))='not_found';
    SELECT * INTO STRICT fresh FROM examination.start_attempt(repeat('a1',32),blueprint,original);
    ASSERT fresh.status='created' AND fresh.attempt_id<>original;
    ASSERT (SELECT attempt_id FROM examination.start_attempt(repeat('a1',32),blueprint,original))=fresh.attempt_id;
    ASSERT (SELECT attempt_id FROM examination.start_attempt(repeat('a1',32),blueprint))=fresh.attempt_id;
    ASSERT (SELECT attempt_id FROM examination.list_blueprints(repeat('a1',32),'en-US')
        WHERE blueprint_id=blueprint)=fresh.attempt_id;
    ASSERT (SELECT attempt_id FROM examination.my_exam_overview(repeat('a1',32),'en-US')
        WHERE blueprint_id=blueprint)=fresh.attempt_id;
    ASSERT (SELECT count(*) FROM examination.my_exam_history(repeat('a1',32),'en-US')
        WHERE blueprint_id=blueprint AND (attempt_id=original AND score=1 OR attempt_id=fresh.attempt_id AND score IS NULL))=2;
    ASSERT NOT EXISTS(SELECT FROM examination.my_exam_history(repeat('a4',32),'en-US')
        WHERE blueprint_id=blueprint AND attempt_id IS NOT NULL);
    ASSERT (SELECT result->>'score' FROM examination.read_attempt(repeat('a1',32),original))='1';
END $test$;
RESET ROLE;

ROLLBACK;

\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE question_review_test NOLOGIN;
GRANT USAGE ON SCHEMA assessment TO question_review_test;
GRANT EXECUTE ON FUNCTION assessment.reviewer_questions(text),
    assessment.reviewer_question_programs(text),assessment.reviewer_question_page(text,uuid,integer),
    assessment.reviewer_question(text,uuid,uuid),
    assessment.approve_browser_question(text,uuid,uuid,text,text)
TO question_review_test;

INSERT INTO catalog.program(program_id,name,public_id,listed) VALUES
    ('question-review','Question review','a3000000-0000-0000-0000-000000000001',true),
    ('question-other','Other questions','a3000000-0000-0000-0000-000000000002',false);
INSERT INTO curriculum.inventory(program_id,version,document)
SELECT program_id,'1',jsonb_build_object('program',program_id,'version','1',
    'domains',jsonb_build_array(jsonb_build_object('id','d','objectives',
        jsonb_build_array(jsonb_build_object('id','o','competency','Review questions')))))
FROM catalog.program WHERE program_id IN ('question-review','question-other');
INSERT INTO assessment.item_version(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    stem,options,policy,authoritative_references
)
SELECT 'question-review','1','o',item_id,1,'en-US','Choose the safe option.',
    '[{"id":"a","text":"Safe option"},{"id":"b","text":"Unsafe option"}]',
    'single-choice-exact/1',ARRAY['https://example.test/reference']
FROM unnest(ARRAY['browser','self','legacy','stale','expiry','revocation']) item_id;
INSERT INTO assessment.item_key(
    program_id,curriculum_version,objective_id,item_id,revision,locale,
    correct_option_id,correct_feedback,incorrect_feedback
)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
    'a','Correct private feedback','Incorrect private feedback'
FROM assessment.item_version WHERE program_id='question-review';
INSERT INTO assessment.approval(
    program_id,curriculum_version,objective_id,item_id,revision,locale,reviewer,rationale
) VALUES ('question-review','1','o','legacy',1,'en-US','legacy-cli','Legacy decision');

INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000001'),
    ('a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000002'),
    ('a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000003'),
    ('a1000000-0000-0000-0000-000000000002','a2000000-0000-0000-0000-000000000003'),
    ('a1000000-0000-0000-0000-000000000002','a2000000-0000-0000-0000-000000000001');
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) VALUES
    ('a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000001'),
    ('a1000000-0000-0000-0000-000000000002','a2000000-0000-0000-0000-000000000003');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at)
SELECT digest(repeat(token,32),'sha256'),tenant::uuid,person::uuid,
    clock_timestamp()+CASE WHEN token='a4' THEN interval '-1 second' ELSE interval '1 hour' END,
    CASE WHEN token='a5' THEN clock_timestamp() END
FROM (VALUES
    ('a1','a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000001'),
    ('a2','a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000002'),
    ('a3','a1000000-0000-0000-0000-000000000002','a2000000-0000-0000-0000-000000000003'),
    ('a4','a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000001'),
    ('a5','a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000001'),
    ('a6','a1000000-0000-0000-0000-000000000002','a2000000-0000-0000-0000-000000000001')
) fixture(token,tenant,person);
INSERT INTO assessment.browser_question_author_event(item_uuid,actor_tenant_id,actor_user_id)
SELECT item_uuid,'a1000000-0000-0000-0000-000000000001','a2000000-0000-0000-0000-000000000003'
FROM assessment.item_version WHERE program_id='question-review' AND item_id='self';
SELECT set_config('test.question_legacy',item_uuid::text,true)
FROM assessment.item_version WHERE program_id='question-review' AND item_id='legacy';

SET LOCAL ROLE question_review_test;
DO $test$
DECLARE
    token text := repeat('a1',32);
    program uuid := 'a3000000-0000-0000-0000-000000000001';
    selected_item uuid;
    detail record;
    initial_digest text;
BEGIN
    ASSERT (SELECT count(*) FROM assessment.reviewer_questions(token))=5;
    ASSERT (SELECT string_agg(item_id,',' ORDER BY position)
        FROM assessment.reviewer_questions(token) WITH ORDINALITY
        AS pending(program_uuid,program_name,item_uuid,curriculum_version,objective_id,
                   item_id,revision,locale,stem,position))='browser,expiry,revocation,self,stale';
    -- Migration 0116: the queue pages through every waiting draft and can be
    -- narrowed to one program, in the same order as the first 50.
    ASSERT (SELECT string_agg(item_id,',' ORDER BY position)
        FROM assessment.reviewer_question_page(token,NULL,1) WITH ORDINALITY
        AS pending(program_uuid,program_name,item_uuid,curriculum_version,objective_id,
                   item_id,revision,locale,stem,matching,position))='browser,expiry,revocation,self,stale';
    ASSERT (SELECT bool_and(matching=5) FROM assessment.reviewer_question_page(token,program,1));
    ASSERT NOT EXISTS(SELECT FROM assessment.reviewer_question_page(token,program,2)), 'page 2 is past the end';
    ASSERT NOT EXISTS(SELECT FROM assessment.reviewer_question_page(token,
        'a3000000-0000-0000-0000-000000000002',1)), 'the filter keeps one program';
    ASSERT (SELECT waiting FROM assessment.reviewer_question_programs(token) WHERE program_uuid=program)=5;
    BEGIN
        PERFORM assessment.reviewer_question_page(token,NULL,0);
        RAISE EXCEPTION 'page 0 accepted';
    EXCEPTION WHEN invalid_parameter_value THEN NULL;
    END;
    BEGIN
        PERFORM assessment.reviewer_question_page(repeat('a2',32),NULL,1);
        RAISE EXCEPTION 'non-reviewer read a queue page';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM assessment.reviewer_question_programs(repeat('a2',32));
        RAISE EXCEPTION 'non-reviewer read queue programs';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    SELECT item_uuid INTO STRICT selected_item FROM assessment.reviewer_questions(token)
    WHERE item_id='browser';
    SELECT * INTO STRICT detail FROM assessment.reviewer_question(token,program,selected_item);
    ASSERT detail.program_uuid=program AND detail.program_name='Question review';
    ASSERT detail.item_uuid=selected_item AND detail.objective_id='o' AND detail.revision=1;
    ASSERT detail.stem='Choose the safe option.' AND detail.digest ~ '^[0-9a-f]{64}$';
    ASSERT detail.material->>'correct_option_id'='a';
    ASSERT detail.material->>'correct_feedback'='Correct private feedback';
    ASSERT detail.material->>'incorrect_feedback'='Incorrect private feedback';
    ASSERT detail.material->'references'='["https://example.test/reference"]'::jsonb;
    ASSERT detail.approval_rationale IS NULL AND NOT detail.own_draft;
    initial_digest:=detail.digest;
    ASSERT NOT EXISTS(SELECT FROM assessment.reviewer_question(token,
        'a3000000-0000-0000-0000-000000000002',selected_item));
    ASSERT NOT EXISTS(SELECT FROM assessment.reviewer_question(token,program,gen_random_uuid()));
    BEGIN
        PERFORM assessment.reviewer_questions(repeat('a2',32));
        RAISE EXCEPTION 'non-reviewer read private queue';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM assessment.reviewer_question(repeat('a6',32),program,selected_item);
        RAISE EXCEPTION 'reviewer role crossed tenant membership';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM assessment.reviewer_question('invalid',program,selected_item);
        RAISE EXCEPTION 'anonymous read private material';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    ASSERT assessment.approve_browser_question(NULL,program,selected_item,initial_digest,'Reason')='unauthenticated';
    ASSERT assessment.approve_browser_question(repeat('a4',32),program,selected_item,initial_digest,'Reason')='unauthenticated';
    ASSERT assessment.approve_browser_question(repeat('a5',32),program,selected_item,initial_digest,'Reason')='unauthenticated';
    ASSERT assessment.approve_browser_question(repeat('a2',32),program,selected_item,initial_digest,'Reason')='forbidden';
    ASSERT assessment.approve_browser_question(repeat('a6',32),program,selected_item,initial_digest,'Reason')='forbidden';
    ASSERT assessment.approve_browser_question(token,gen_random_uuid(),selected_item,initial_digest,'Reason')='not_found';
    ASSERT assessment.approve_browser_question(token,program,gen_random_uuid(),initial_digest,'Reason')='not_found';
    ASSERT assessment.approve_browser_question(token,program,selected_item,'invalid','Reason')='invalid';
    ASSERT assessment.approve_browser_question(token,program,selected_item,initial_digest,E' \n\t')='invalid';
    ASSERT assessment.approve_browser_question(token,program,selected_item,initial_digest,repeat('x',2001))='invalid';
    ASSERT assessment.approve_browser_question(token,program,selected_item,initial_digest,E'Bad\x01reason')='invalid';
    ASSERT assessment.approve_browser_question(token,program,selected_item,repeat('0',64),'Reason')='stale';
    ASSERT assessment.approve_browser_question(token,program,selected_item,initial_digest,E'Reviewed\n\tExact material')='created';
    ASSERT assessment.approve_browser_question(token,program,selected_item,initial_digest,E'Reviewed\n\tExact material')='replayed';
    ASSERT assessment.approve_browser_question(token,program,selected_item,initial_digest,'Changed rationale')='conflict';
    ASSERT assessment.approve_browser_question(repeat('a3',32),program,selected_item,initial_digest,E'Reviewed\n\tExact material')='conflict';
    ASSERT NOT EXISTS(SELECT FROM assessment.reviewer_questions(token) WHERE item_id='browser');
    SELECT * INTO STRICT detail FROM assessment.reviewer_question(token,program,selected_item);
    ASSERT detail.approval_rationale=E'Reviewed\n\tExact material';
    SELECT item_uuid INTO STRICT selected_item FROM assessment.reviewer_questions(token) WHERE item_id='self';
    SELECT * INTO STRICT detail FROM assessment.reviewer_question(repeat('a3',32),program,selected_item);
    ASSERT detail.own_draft;
    ASSERT assessment.approve_browser_question(repeat('a3',32),program,selected_item,detail.digest,'Self review')='self_review';
    selected_item:=current_setting('test.question_legacy')::uuid;
    SELECT * INTO STRICT detail FROM assessment.reviewer_question(token,program,selected_item);
    ASSERT detail.approval_rationale='Legacy decision';
    ASSERT assessment.approve_browser_question(token,program,selected_item,detail.digest,'Legacy decision')='conflict';
    BEGIN
        PERFORM * FROM assessment.item_key;
        RAISE EXCEPTION 'browser role read raw answer keys';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM assessment.private_question_material(selected_item);
        RAISE EXCEPTION 'browser role called unscoped material helper';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
    BEGIN
        PERFORM * FROM assessment.browser_question_review_event;
        RAISE EXCEPTION 'browser role read raw review audit';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- The digest covers the exact identity, public prompt and all private key data.
DO $test$
DECLARE
    target uuid;
    before_digest text;
BEGIN
    SELECT item_uuid INTO STRICT target FROM assessment.item_version
    WHERE program_id='question-review' AND item_id='stale';
    SELECT digest INTO STRICT before_digest FROM assessment.reviewer_question(repeat('a1',32),
        'a3000000-0000-0000-0000-000000000001',target);
    UPDATE assessment.item_key SET incorrect_feedback='Changed private feedback'
    WHERE program_id='question-review' AND item_id='stale';
    ASSERT assessment.approve_browser_question(repeat('a1',32),
        'a3000000-0000-0000-0000-000000000001',target,before_digest,'Old key')='stale';
    ASSERT NOT EXISTS(SELECT FROM assessment.approval WHERE program_id='question-review' AND item_id='stale');
    ASSERT (SELECT reviewer FROM assessment.approval WHERE program_id='question-review' AND item_id='legacy')='legacy-cli';
    ASSERT (SELECT count(*) FROM assessment.browser_question_review_event)=1;
    ASSERT EXISTS(SELECT FROM assessment.browser_question_review_event
        WHERE actor_tenant_id='a1000000-0000-0000-0000-000000000001'
          AND actor_user_id='a2000000-0000-0000-0000-000000000001');
    BEGIN
        UPDATE assessment.browser_question_review_event SET rationale='tampered';
        RAISE EXCEPTION 'audit changed';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
    BEGIN
        DELETE FROM assessment.browser_question_review_event;
        RAISE EXCEPTION 'audit deleted';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;

-- Expiry or grant revocation from a write-side wait/trigger rolls both writes back.
CREATE FUNCTION pg_temp.expire_question_reviewer() RETURNS trigger LANGUAGE plpgsql AS $function$
BEGIN
    IF NEW.item_id='expiry' THEN
        UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
        WHERE token_hash=public.digest(repeat('a1',32),'sha256');
    ELSIF NEW.item_id='revocation' THEN
        DELETE FROM identity.platform_content_reviewer
        WHERE tenant_id='a1000000-0000-0000-0000-000000000001'
          AND user_id='a2000000-0000-0000-0000-000000000001';
    END IF;
    RETURN NEW;
END
$function$;
CREATE TRIGGER expire_question_reviewer AFTER INSERT ON assessment.approval
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_question_reviewer();
DO $test$
DECLARE question record;
BEGIN
    FOR question IN SELECT item_uuid,item_id FROM assessment.item_version
        WHERE program_id='question-review' AND item_id IN ('expiry','revocation') LOOP
        ASSERT assessment.approve_browser_question(repeat('a1',32),
            'a3000000-0000-0000-0000-000000000001',question.item_uuid,
            assessment.question_material_digest(question.item_uuid),'Clock expiry')
            =CASE question.item_id WHEN 'expiry' THEN 'unauthenticated' ELSE 'forbidden' END;
    END LOOP;
    ASSERT NOT EXISTS(SELECT FROM assessment.approval
        WHERE program_id='question-review' AND item_id IN ('expiry','revocation'));
    ASSERT (SELECT count(*) FROM assessment.browser_question_review_event)=1;
END
$test$;
DROP TRIGGER expire_question_reviewer ON assessment.approval;

-- Approval of a newer revision changes selection, never an existing attempt.
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
VALUES ('question-review','1','o','lesson',1,'en-US','Lesson','Body',ARRAY['https://example.test/']);
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
VALUES ('question-review','1','lesson',1,'en-US','Lesson approval');
SELECT set_config('learning.tenant','a1000000-0000-0000-0000-000000000001',true);
SELECT set_config('learning.user','a2000000-0000-0000-0000-000000000002',true);
SELECT assessment.start_attempt('a4000000-0000-0000-0000-000000000001',edition_id,'browser',1)
FROM content.lesson WHERE program_id='question-review';
INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references)
SELECT program_id,curriculum_version,objective_id,item_id,2,locale,'New revision prompt',options,policy,authoritative_references
FROM assessment.item_version WHERE program_id='question-review' AND item_id='browser';
INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,correct_option_id,correct_feedback,incorrect_feedback)
VALUES ('question-review','1','o','browser',2,'en-US','b','New correct feedback','New incorrect feedback');
DO $test$
DECLARE target uuid;
BEGIN
    SELECT item_uuid INTO STRICT target FROM assessment.item_version
    WHERE program_id='question-review' AND item_id='browser' AND revision=2;
    ASSERT assessment.approve_browser_question(repeat('a1',32),
        'a3000000-0000-0000-0000-000000000001',target,
        assessment.question_material_digest(target),repeat('r',2000))='created';
    ASSERT (SELECT revision FROM assessment.approved_prompt WHERE program_id='question-review' AND item_id='browser')=2;
    ASSERT (SELECT (revision,stem) FROM assessment.my_prompt
        WHERE attempt_id='a4000000-0000-0000-0000-000000000001')=ROW(1,'Choose the safe option.'::text);
    ASSERT (SELECT (prompt_revision,correct_option_id) FROM assessment.lock_grading_inputs(
        'a4000000-0000-0000-0000-000000000001'))=ROW(1,'a'::text);
    ASSERT NOT EXISTS(SELECT FROM information_schema.columns
        WHERE table_schema='assessment' AND table_name IN ('approved_prompt','my_prompt')
          AND column_name IN ('correct_option_id','correct_feedback','incorrect_feedback','material','digest'));
    ASSERT NOT has_function_privilege('public','assessment.reviewer_questions(text)','EXECUTE');
    ASSERT NOT has_function_privilege('public','assessment.reviewer_question_page(text,uuid,integer)','EXECUTE');
    ASSERT NOT has_function_privilege('public','assessment.reviewer_question_programs(text)','EXECUTE');
    ASSERT NOT has_function_privilege('question_review_test','assessment.waiting_questions()','EXECUTE');
    ASSERT NOT has_function_privilege('public','assessment.reviewer_question(text,uuid,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public','assessment.approve_browser_question(text,uuid,uuid,text,text)','EXECUTE');
    ASSERT NOT has_function_privilege('question_review_test','assessment.question_material_digest(uuid)','EXECUTE');
    ASSERT NOT has_table_privilege('question_review_test','assessment.approval','INSERT');
    ASSERT NOT has_table_privilege('question_review_test','assessment.item_version','SELECT');
END
$test$;
-- Queue size is bounded even when many independent drafts await review.
INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references)
SELECT 'question-other','1','o','pending-'||number,1,'en-US','Pending prompt',
    '[{"id":"a","text":"Alpha"},{"id":"b","text":"Beta"}]',
    'single-choice-exact/1',ARRAY['https://example.test/']
FROM generate_series(1,55) number;
INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,correct_option_id,correct_feedback,incorrect_feedback)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'a','Correct','Incorrect'
FROM assessment.item_version WHERE program_id='question-other';
SET LOCAL ROLE question_review_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM assessment.reviewer_questions(repeat('a1',32)))=50;
END
$test$;
RESET ROLE;
DELETE FROM identity.platform_content_reviewer
WHERE tenant_id='a1000000-0000-0000-0000-000000000001';
DO $test$
BEGIN
    ASSERT assessment.approve_browser_question(repeat('a1',32),gen_random_uuid(),gen_random_uuid(),repeat('0',64),'Reason')='forbidden';
    ASSERT NOT EXISTS(SELECT FROM information_schema.columns
        WHERE table_schema='assessment' AND table_name='browser_question_review_event'
          AND column_name LIKE '%token%');
END
$test$;
DELETE FROM identity.membership
WHERE tenant_id='a1000000-0000-0000-0000-000000000001'
  AND user_id='a2000000-0000-0000-0000-000000000001';
DO $test$
BEGIN
    ASSERT (SELECT count(*) FROM assessment.browser_question_review_event
        WHERE actor_tenant_id='a1000000-0000-0000-0000-000000000001'
          AND actor_user_id='a2000000-0000-0000-0000-000000000001')=2;
END
$test$;

ROLLBACK;

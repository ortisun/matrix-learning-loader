\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.st_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.st_other', :'other_token', true) AS other_token \gset

DO $test$
DECLARE first uuid; second uuid; other_objective uuid;
BEGIN
 ASSERT has_function_privilege('web_test','workspace.record_study_time(text,uuid,integer)','EXECUTE');
 ASSERT has_function_privilege('web_test','workspace.read_study_time(text,uuid)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.study_time','SELECT,INSERT,UPDATE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','cluster-hardening-1','qa-time-a',1,'en-US','Time A','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','cluster-hardening-1','qa-time-b',1,'en-US','Time B','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-1','qa-time-c',1,'en-US','Time C','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','cluster-hardening-1','qa-time-draft',1,'en-US','Draft','Body',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 SELECT 'cks','1.37',lesson,'en-US',1,'Study time fixture' FROM unnest(ARRAY['qa-time-a','qa-time-b','qa-time-c']) AS lesson;
 PERFORM set_config('test.st_a',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-time-a'),true);
 PERFORM set_config('test.st_b',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-time-b'),true);
 PERFORM set_config('test.st_c',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-time-c'),true);
 PERFORM set_config('test.st_draft',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-time-draft'),true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.st_owner'); result jsonb;
 a uuid:=current_setting('test.st_a')::uuid; b uuid:=current_setting('test.st_b')::uuid;
BEGIN
 result:=workspace.record_study_time(owner,a,500);
 ASSERT result->>'status'='recorded' AND (result->>'added')::int=30,'a first beat is capped at 30 seconds';
 result:=workspace.record_study_time(owner,a,30);
 ASSERT (result->>'added')::int<=1,'an immediate second beat adds only the elapsed time';
 ASSERT workspace.record_study_time(owner,a,-1)->>'status'='invalid';
 ASSERT workspace.record_study_time(owner,current_setting('test.st_draft')::uuid,10)->>'status'='not_found',
  'draft lessons do not count';
 ASSERT workspace.record_study_time('short',a,10)->>'status'<>'recorded';
END $test$;
RESET ROLE;

-- Simulate elapsed time, then study a second lesson of the same objective.
UPDATE workspace.study_time SET last_beat_at=last_beat_at-interval '40 seconds';
SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.st_owner'); result jsonb;
 a uuid:=current_setting('test.st_a')::uuid; b uuid:=current_setting('test.st_b')::uuid;
 c uuid:=current_setting('test.st_c')::uuid; before jsonb;
BEGIN
 before:=workspace.read_study_time(owner,a);
 result:=workspace.record_study_time(owner,b,30);
 ASSERT (result->>'added')::int=30;
 ASSERT (result->>'lesson_seconds')::int=30,'lesson total follows the lesson';
 ASSERT (result->>'topic_seconds')::int=(before->>'topic_seconds')::int+30,'topic total spans the objective';
 ASSERT (result->>'today_seconds')::int=(before->>'today_seconds')::int+30;
 ASSERT (workspace.read_study_time(owner,c)->>'topic_seconds')::int=0,'another objective is separate';
 ASSERT (workspace.read_study_time(current_setting('test.st_other'),a)->>'lesson_seconds')::int=0,
  'another learner sees only their own time';
 ASSERT workspace.read_study_time('short',a) IS NULL;
END $test$;
RESET ROLE;

-- A closed-book exam stops study-time recording.
DO $test$
DECLARE auth record;
BEGIN
 SELECT * INTO STRICT auth FROM identity.resolve_session(current_setting('test.st_owner'));
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,scoring_policy,
  started_at,deadline_at,access_profile)
 SELECT gen_random_uuid(),b.id,auth.tenant_id,auth.user_id,b.title,b.locale,b.duration_seconds,b.scoring_policy,
  clock_timestamp(),clock_timestamp()+interval '1 minute','strict-theory-closed-book/1'
 FROM examination.blueprint b WHERE b.id='90000000-0000-4000-8000-000000000029';
END $test$;
SET LOCAL ROLE web_test;
DO $test$ BEGIN
 ASSERT workspace.record_study_time(current_setting('test.st_owner'),current_setting('test.st_a')::uuid,10)->>'status'='restricted';
END $test$;
RESET ROLE;

ROLLBACK;

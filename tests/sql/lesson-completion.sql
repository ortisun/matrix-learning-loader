\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.lc_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.lc_other', :'other_token', true) AS other_token \gset

-- One lesson in two languages and two revisions, plus a draft.
DO $test$
BEGIN
 ASSERT has_function_privilege('web_test','workspace.set_lesson_completion(text,uuid,boolean)','EXECUTE');
 ASSERT has_function_privilege('web_test','workspace.completed_lessons(text)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','workspace.lesson_completion','SELECT,INSERT,UPDATE,DELETE');
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','setup-2','qa-done',1,'en-US','Done 1','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-2','qa-done',2,'en-US','Done 2','Body',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-2','qa-done',1,'pt-BR','Feita 1','Corpo',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','setup-2','qa-done-draft',1,'en-US','Draft','Body',ARRAY['https://kubernetes.io/docs/']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 VALUES ('cks','1.37','qa-done','en-US',1,'Completion fixture'),('cks','1.37','qa-done','en-US',2,'Completion fixture'),
        ('cks','1.37','qa-done','pt-BR',1,'Completion fixture');
 PERFORM set_config('test.lc_en1',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-done' AND locale='en-US' AND revision=1),true);
 PERFORM set_config('test.lc_en2',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-done' AND locale='en-US' AND revision=2),true);
 PERFORM set_config('test.lc_pt',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-done' AND locale='pt-BR'),true);
 PERFORM set_config('test.lc_draft',(SELECT edition_id::text FROM content.lesson WHERE lesson_id='qa-done-draft'),true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner text:=current_setting('test.lc_owner'); result jsonb; first_at text; marks jsonb;
BEGIN
 result:=workspace.set_lesson_completion(owner,current_setting('test.lc_en1')::uuid,true);
 ASSERT result->>'status'='ok' AND (result->>'completed')::boolean AND result->>'completed_at' IS NOT NULL;
 first_at:=result->>'completed_at';
 result:=workspace.set_lesson_completion(owner,current_setting('test.lc_pt')::uuid,true);
 ASSERT result->>'completed_at'=first_at,'marking again keeps the first completion time';
 marks:=workspace.completed_lessons(owner);
 ASSERT (SELECT count(*) FROM jsonb_array_elements(marks) AS m(x) WHERE x->>'lesson'='qa-done')=1,
  'one record covers every language and revision';
 ASSERT (SELECT x->>'program' FROM jsonb_array_elements(marks) AS m(x) WHERE x->>'lesson'='qa-done')<>'cks',
  'the public program id is returned';
 ASSERT NOT EXISTS (SELECT FROM jsonb_array_elements(workspace.completed_lessons(current_setting('test.lc_other'))) AS m(x)
                    WHERE x->>'lesson'='qa-done'),'another learner sees nothing';
 result:=workspace.set_lesson_completion(owner,current_setting('test.lc_en2')::uuid,false);
 ASSERT result->>'status'='ok' AND NOT (result->>'completed')::boolean;
 ASSERT NOT EXISTS (SELECT FROM jsonb_array_elements(workspace.completed_lessons(owner)) AS m(x) WHERE x->>'lesson'='qa-done'),
  'undo from another revision removes the record';
 ASSERT workspace.set_lesson_completion(owner,current_setting('test.lc_draft')::uuid,true)->>'status'='not_found';
 ASSERT workspace.set_lesson_completion(owner,current_setting('test.lc_en1')::uuid,NULL)->>'status'='invalid';
 ASSERT workspace.set_lesson_completion('short',current_setting('test.lc_en1')::uuid,true)->>'status'='unauthenticated';
 ASSERT workspace.completed_lessons('short') IS NULL;
END $test$;
RESET ROLE;

-- A strict examination blocks completion changes.
DO $test$
DECLARE auth record;
BEGIN
 SELECT * INTO STRICT auth FROM identity.resolve_session(current_setting('test.lc_owner'));
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,scoring_policy,
  started_at,deadline_at,access_profile)
 SELECT gen_random_uuid(),b.id,auth.tenant_id,auth.user_id,b.title,b.locale,b.duration_seconds,b.scoring_policy,
  clock_timestamp(),clock_timestamp()+interval '1 minute','strict-theory-closed-book/1'
 FROM examination.blueprint b WHERE b.id='90000000-0000-4000-8000-000000000029';
END $test$;
SET LOCAL ROLE web_test;
DO $test$ BEGIN
 ASSERT workspace.set_lesson_completion(current_setting('test.lc_owner'),current_setting('test.lc_en1')::uuid,true)->>'status'='restricted';
END $test$;
RESET ROLE;
ROLLBACK;

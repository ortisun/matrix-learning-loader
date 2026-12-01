\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.plan_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.plan_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.plan_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

CREATE FUNCTION pg_temp.pause_daily_plan_fixture()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF current_setting('test.plan_pause',true)='on' THEN PERFORM pg_sleep(0.65);END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER pause_daily_plan_fixture BEFORE INSERT ON study_planner.day_plan
FOR EACH ROW EXECUTE FUNCTION pg_temp.pause_daily_plan_fixture();

DO $test$
DECLARE
 owner_token text:=current_setting('test.plan_owner');
 other_token text:=current_setting('test.plan_other');
 other_tenant_token text:=current_setting('test.plan_other_tenant');
 expiring_token text:=repeat('37',32);
 owner_scope record;other_scope record;other_tenant_scope record;
 program_uuid uuid;edition uuid;outside_edition uuid;wrong_attempt uuid;correct_attempt uuid;entry uuid;
 first_card uuid:=gen_random_uuid();second_card uuid:=gen_random_uuid();late_card uuid:=gen_random_uuid();
 outside_card uuid:=gen_random_uuid();foreign_card uuid:=gen_random_uuid();other_tenant_card uuid:=gen_random_uuid();
 first_request uuid:=gen_random_uuid();second_request uuid:=gen_random_uuid();third_request uuid:=gen_random_uuid();
 first_plan uuid;second_plan uuid;third_plan uuid;strict_attempt uuid;
 target_day text:=((clock_timestamp() AT TIME ZONE 'UTC')::date+30)::text;
 data jsonb;batch jsonb;
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT other_scope FROM identity.resolve_session(other_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id=other_tenant_scope.user_id AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
 SELECT edition_id INTO STRICT edition FROM content.approved_edition
 WHERE program_id='cks' AND curriculum_version='1.37' AND lesson_id='qa-reader' AND locale='pt-BR';
 ASSERT NOT has_table_privilege('web_test','study_planner.preference','SELECT');
 ASSERT NOT has_table_privilege('web_test','study_planner.day_plan','SELECT');
 ASSERT NOT has_table_privilege('web_test','study_planner.day_review','INSERT');
 ASSERT NOT has_function_privilege('exam_grader_test','study_planner.read_daily_batch(text,uuid)','EXECUTE');
 ASSERT NOT has_function_privilege('exam_grader_test','study_planner.authorize_daily_review(text,uuid,uuid,integer)','EXECUTE');

 INSERT INTO curriculum.inventory(program_id,version,document)
 SELECT program_id,'plan-other-version',jsonb_set(document,'{version}','"plan-other-version"')
 FROM curriculum.inventory WHERE program_id='cks' AND version='1.37';
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 SELECT program_id,'plan-other-version',objective_id,'plan-outside-scope',1,locale,
  'Synthetic out-of-scope card anchor',body,source_urls FROM content.lesson WHERE edition_id=edition
 RETURNING edition_id INTO outside_edition;

 SET LOCAL ROLE web_test;
 data:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT data->'preferences'='null'::jsonb AND data->'plan'='null'::jsonb;
 ASSERT study_planner.read_daily_batch(owner_token,gen_random_uuid()) IS NULL;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'2026-02-30',0,
  gen_random_uuid(),2,5,'pt-BR')='invalid';
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,
  ((clock_timestamp() AT TIME ZONE 'UTC')::date-1)::text,0,gen_random_uuid(),2,5,'pt-BR')='invalid';
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,target_day,0,
  gen_random_uuid(),100,5,'pt-BR')='invalid','untrusted allocation cannot exceed the daily budget';

 PERFORM set_config('learning.tenant',owner_scope.tenant_id::text,true),
         set_config('learning.user',owner_scope.user_id::text,true);
 wrong_attempt:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
 ASSERT assessment.record_response(wrong_attempt,'{"choice_id":"node"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node",
    "correct_option_id":"role","score":0,"maximum":1,"feedback":{"outcome":"incorrect","message":"incorrect-feedback-sentinel"}}');
 SELECT entry_id INTO STRICT entry FROM workspace.capture_mistake(owner_token,'practice',wrong_attempt,1)
 WHERE status='created';
 RESET ROLE;

 -- An out-of-scope and two foreign cards are older than both eligible cards.
 -- The second eligible card is anchored through the notebook, not a lesson.
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,question,answer,target,created_at)
 VALUES
  (first_card,owner_scope.tenant_id,owner_scope.user_id,edition,NULL,'First planned review','First answer',0.90,clock_timestamp()-interval '10 days'),
  (second_card,owner_scope.tenant_id,owner_scope.user_id,NULL,entry,'Second planned review','Second answer',0.90,clock_timestamp()-interval '9 days'),
  (outside_card,owner_scope.tenant_id,owner_scope.user_id,outside_edition,NULL,'Outside curriculum','Outside answer',0.90,clock_timestamp()-interval '20 days'),
  (foreign_card,other_scope.tenant_id,other_scope.user_id,edition,NULL,'Foreign learner','Foreign answer sentinel',0.90,clock_timestamp()-interval '20 days'),
  (other_tenant_card,other_tenant_scope.tenant_id,other_tenant_scope.user_id,edition,NULL,'Other membership','Other tenant answer sentinel',0.90,clock_timestamp()-interval '20 days');

 SET LOCAL ROLE web_test;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,target_day,0,first_request,2,5,'pt-BR')='saved';
 data:=study_planner.read_daily_plan(owner_token,'pt-BR');
 first_plan:=(data->'plan'->>'id')::uuid;
 ASSERT first_plan IS NOT NULL AND (data->'preferences'->>'revision')::integer=1;
 ASSERT data->'preferences'->>'target_date'=target_day;
 ASSERT (data->'plan'->>'assigned')::integer=2 AND (data->'plan'->>'minutes')::integer=10;
 ASSERT (data->'plan'->>'review_minutes')::integer+(data->'plan'->'activity'->>'minutes')::integer<=10;
 ASSERT data->'plan'->'activity'->>'reason'='practice'
  AND data->'plan'->'activity'->>'source_id'=wrong_attempt::text;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,target_day,0,first_request,2,5,'pt-BR')='replayed';
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',12,target_day,0,first_request,3,6,'pt-BR')='conflict';
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,target_day,0,gen_random_uuid(),2,5,'pt-BR')='conflict';
 batch:=study_planner.read_daily_batch(owner_token,first_plan);
 ASSERT (batch->>'remaining')::integer=2 AND (batch->>'completed')::integer=0;
 ASSERT batch->'card'->>'id'=first_card::text AND batch->'card'->>'sequence'='1';
 ASSERT batch->'card'->>'question'='First planned review' AND batch->'card'->'mistake_entry'='null'::jsonb;
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,first_card,1)='authorized';
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,first_card,2)='not_found';
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,outside_card,1)='not_found';
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,foreign_card,1)='not_found';
 ASSERT study_planner.authorize_daily_review(other_token,first_plan,first_card,1)='not_found';
 ASSERT study_planner.authorize_daily_review(other_tenant_token,first_plan,first_card,1)='not_found';
 ASSERT study_planner.read_daily_batch(other_token,first_plan) IS NULL;
 ASSERT study_planner.read_daily_batch(other_tenant_token,first_plan) IS NULL;
 ASSERT study_planner.read_daily_plan(other_token,'pt-BR')->'preferences'='null'::jsonb;
 ASSERT study_planner.read_daily_plan(other_tenant_token,'pt-BR')->'preferences'='null'::jsonb;
 RESET ROLE;

 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
 VALUES(late_card,owner_scope.tenant_id,owner_scope.user_id,edition,'Arrived after allocation','Not in this batch',0.90,
  clock_timestamp()-interval '8 days');
 -- This event represents a review completed in the ordinary global queue.
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,stability_fast,difficulty,
  interval_days,due_at,scheduler,parameters)
 VALUES(first_card,1,3,clock_timestamp(),0,0.90,1,1,5,1,clock_timestamp()+interval '1 day','fixture',ARRAY[0.1]::real[]);

 SET LOCAL ROLE web_test;
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,late_card,1)='not_found';
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,first_card,1)='authorized',
  'an exact assigned tuple remains authorized for canonical rating replay';
 batch:=study_planner.read_daily_batch(owner_token,first_plan);
 ASSERT (batch->>'remaining')::integer=1 AND (batch->>'completed')::integer=1;
 ASSERT batch->'card'->>'id'=second_card::text AND batch->'card'->>'mistake_entry'=entry::text;
 PERFORM set_config('learning.tenant',owner_scope.tenant_id::text,true),
         set_config('learning.user',owner_scope.user_id::text,true);
 correct_attempt:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
 ASSERT assessment.record_response(correct_attempt,'{"choice_id":"role"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"role",
    "correct_option_id":"role","score":1,"maximum":1,"feedback":{"outcome":"correct","message":"reviewed-answer-sentinel"}}');
 RESET ROLE;
 -- now() is transaction-scoped; distinguish the two independently recorded occasions.
 UPDATE assessment.response SET responded_at=clock_timestamp()-interval '2 minutes' WHERE attempt_id=wrong_attempt;
 UPDATE assessment.response SET responded_at=clock_timestamp()-interval '1 minute' WHERE attempt_id=correct_attempt;

 SET LOCAL ROLE web_test;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,target_day,1,second_request,2,5,'pt-BR')='saved';
 data:=study_planner.read_daily_plan(owner_token,'pt-BR');
 second_plan:=(data->'plan'->>'id')::uuid;
 ASSERT second_plan<>first_plan AND (data->'preferences'->>'revision')::integer=2;
 ASSERT (data->'plan'->>'assigned')::integer=2 AND (data->'plan'->>'completed')::integer=1,
  'regeneration carries completed progress and allocates only the remaining daily quota';
 ASSERT data->'plan'->'activity'->>'source_id' IS DISTINCT FROM wrong_attempt::text,
  'a later comparable success must remove the prior miss from current remediation';
 ASSERT study_planner.read_daily_batch(owner_token,first_plan) IS NULL;
 ASSERT study_planner.authorize_daily_review(owner_token,first_plan,second_card,1)='not_found';
 batch:=study_planner.read_daily_batch(owner_token,second_plan);
 ASSERT (batch->>'remaining')::integer=1 AND (batch->>'completed')::integer=1
  AND batch->'card'->>'id'=second_card::text;
 ASSERT study_planner.authorize_daily_review(owner_token,second_plan,late_card,1)='not_found';
 RESET ROLE;

 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,stability_fast,difficulty,
  interval_days,due_at,scheduler,parameters)
 VALUES(second_card,1,1,clock_timestamp(),0,0.90,1,1,5,1,clock_timestamp()+interval '1 day','fixture',ARRAY[0.1]::real[]);
 SET LOCAL ROLE web_test;
 batch:=study_planner.read_daily_batch(owner_token,second_plan);
 ASSERT batch='{"remaining":0,"completed":2,"card":null}'::jsonb;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',2,third_request,2,5,'pt-BR')='saved';
 data:=study_planner.read_daily_plan(owner_token,'pt-BR');
 third_plan:=(data->'plan'->>'id')::uuid;
 ASSERT (data->'preferences'->>'revision')::integer=3 AND data->'preferences'->'target_date'='null'::jsonb;
 ASSERT (data->'plan'->>'assigned')::integer=2 AND (data->'plan'->>'completed')::integer=2;
 ASSERT study_planner.read_daily_batch(owner_token,third_plan)='{"remaining":0,"completed":2,"card":null}'::jsonb;
 ASSERT study_planner.authorize_daily_review(owner_token,third_plan,late_card,1)='not_found';
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',3,gen_random_uuid(),1,5,'pt-BR')='budget_spent',
  'lowering a cap below completed work must preserve the current plan and preference';
 ASSERT (study_planner.read_daily_plan(owner_token,'pt-BR')->'preferences'->>'revision')::integer=3;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,target_day,0,first_request,2,5,'pt-BR')='replayed';
 ASSERT (study_planner.read_daily_plan(owner_token,'pt-BR')->'plan'->>'id')::uuid=third_plan,
  'retrying an earlier save must not reactivate its obsolete plan';
 RESET ROLE;

 -- Expiry after an inserted plan must roll back both preferences and allocation.
 INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
 VALUES(digest(expiring_token,'sha256'),owner_scope.tenant_id,owner_scope.user_id,clock_timestamp()+interval '0.4 seconds');
 PERFORM set_config('test.plan_pause','on',true);
 SET LOCAL ROLE web_test;
 ASSERT study_planner.save_daily_plan(expiring_token,program_uuid,'1.37',10,'',3,gen_random_uuid(),2,5,'pt-BR')='unauthenticated';
 PERFORM set_config('test.plan_pause','off',true);
 data:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (data->'preferences'->>'revision')::integer=3 AND (data->'plan'->>'id')::uuid=third_plan;
 ASSERT study_planner.authorize_daily_review(expiring_token,third_plan,late_card,1)='unauthenticated';

 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',3,gen_random_uuid(),2,5,'pt-BR')='restricted';
 ASSERT study_planner.authorize_daily_review(owner_token,third_plan,late_card,1)='restricted';
 ASSERT study_planner.authorize_daily_review(other_tenant_token,third_plan,late_card,1)='restricted';
 BEGIN
  PERFORM study_planner.read_daily_plan(owner_token,'pt-BR');
  RAISE EXCEPTION 'strict exam allowed reading the study plan';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 BEGIN
  PERFORM study_planner.read_daily_batch(other_tenant_token,third_plan);
  RAISE EXCEPTION 'strict exam allowed the batch through another membership';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 ASSERT study_planner.read_daily_batch(other_token,third_plan) IS NULL;
 RESET ROLE;
END
$test$;
ROLLBACK;

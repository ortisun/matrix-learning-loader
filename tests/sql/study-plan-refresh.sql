\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.refresh_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.refresh_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.refresh_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

DO $test$
DECLARE
 owner_token text:=current_setting('test.refresh_owner');
 other_token text:=current_setting('test.refresh_other');
 other_tenant_token text:=current_setting('test.refresh_other_tenant');
 owner_scope record;other_tenant_scope record;
 program_uuid uuid;edition uuid;plan_request uuid:=gen_random_uuid();plan_id uuid;
 first_card uuid:=gen_random_uuid();second_card uuid:=gen_random_uuid();
 wrong_attempt uuid;correct_attempt uuid;strict_attempt uuid;
 snapshot_edition uuid;snapshot_reason text;snapshot_source uuid;snapshot_locale text;
 report jsonb;saved_activity jsonb;batch_before jsonb;batch_after jsonb;
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id=other_tenant_scope.user_id
    AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
 SELECT edition_id INTO STRICT edition FROM content.published_lesson
 WHERE program_id='cks' AND curriculum_version='1.37'
   AND lesson_id='qa-reader' AND locale='pt-BR';

 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
 VALUES
  (first_card,owner_scope.tenant_id,owner_scope.user_id,edition,
   'Refresh card one','Answer one',0.90,clock_timestamp()-interval '2 days'),
  (second_card,owner_scope.tenant_id,owner_scope.user_id,edition,
   'Refresh card two','Answer two',0.90,clock_timestamp()-interval '1 day');

 SET LOCAL ROLE web_test;
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',0,
  plan_request,2,5,'pt-BR')='saved';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 plan_id:=(report->'plan'->>'id')::uuid;
 saved_activity:=report->'plan'->'activity';
 ASSERT plan_id=plan_request;
 ASSERT (report->'plan'->>'activity_refreshed')::boolean=false,
  'a newly saved deterministic activity must not be marked refreshed';
 ASSERT saved_activity->>'locale'='pt-BR'
  AND saved_activity->>'reason'='continue'
  AND saved_activity->'source_id'='null'::jsonb,
  'the selected fallback must retain the requested Portuguese locale';
 ASSERT (report->'plan'->>'assigned')::integer=2
  AND (report->'plan'->>'completed')::integer=0;
 RESET ROLE;
 SELECT activity_edition,activity_reason,activity_source,activity_locale
 INTO STRICT snapshot_edition,snapshot_reason,snapshot_source,snapshot_locale
 FROM study_planner.day_plan WHERE id=plan_id;
 ASSERT snapshot_edition=(saved_activity->>'edition')::uuid
  AND snapshot_reason=saved_activity->>'reason'
  AND snapshot_source IS NULL AND snapshot_locale='pt-BR';
 SET LOCAL ROLE web_test;
 ASSERT study_planner.read_daily_plan(other_token,'pt-BR')->'plan'='null'::jsonb;
 ASSERT study_planner.read_daily_plan(other_tenant_token,'pt-BR')->'plan'='null'::jsonb;

 PERFORM set_config('learning.tenant',owner_scope.tenant_id::text,true),
         set_config('learning.user',owner_scope.user_id::text,true);
 wrong_attempt:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
 ASSERT assessment.record_response(wrong_attempt,'{"choice_id":"node"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node",
    "correct_option_id":"role","score":0,"maximum":1,
    "feedback":{"outcome":"incorrect","message":"incorrect-feedback-sentinel"}}');

 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (report->'plan'->>'id')::uuid=plan_id
  AND report->'plan'->'activity' IS DISTINCT FROM saved_activity,
  'the live recommendation may change without replacing the immutable plan';
 ASSERT (report->'plan'->>'activity_refreshed')::boolean=true,
  'a later eligible miss must mark the saved activity stale';
 ASSERT report->'plan'->'activity'->>'reason'='practice'
  AND report->'plan'->'activity'->>'source_id'=wrong_attempt::text
  AND report->'plan'->'activity'->>'locale'='pt-BR';
 ASSERT (report->'plan'->>'assigned')::integer=2
  AND (report->'plan'->>'completed')::integer=0,
  'activity refresh detection must not alter the saved review allocation';
 report:=study_planner.read_daily_plan(owner_token,'en-US');
 ASSERT report->'plan'->'activity'->>'locale'='pt-BR'
  AND report->'plan'->'activity'->>'source_id'=wrong_attempt::text,
  'live recommendation locale must remain pinned to the saved request, not the viewing locale';

 RESET ROLE;
 ASSERT (SELECT (activity_edition,activity_reason,activity_source,activity_locale)
         FROM study_planner.day_plan WHERE id=plan_id)
        =(snapshot_edition,snapshot_reason,snapshot_source,snapshot_locale),
  'live refresh must not mutate the durable activity snapshot';
 SET LOCAL ROLE web_test;

 correct_attempt:=assessment.start_attempt(gen_random_uuid(),edition,'qa-practice',1);
 ASSERT assessment.record_response(correct_attempt,'{"choice_id":"role"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"role",
    "correct_option_id":"role","score":1,"maximum":1,
    "feedback":{"outcome":"correct","message":"reviewed-answer-sentinel"}}');
 RESET ROLE;
 -- now() is transaction-scoped, so make the comparable result order explicit.
 UPDATE assessment.response SET responded_at=clock_timestamp()-interval '2 minutes'
 WHERE attempt_id=wrong_attempt;
 UPDATE assessment.response SET responded_at=clock_timestamp()-interval '1 minute'
 WHERE attempt_id=correct_attempt;

 SET LOCAL ROLE web_test;
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (report->'plan'->>'id')::uuid=plan_id;
 ASSERT (report->'plan'->>'activity_refreshed')::boolean=false,
  'later full credit for the exact comparable item must suppress the prior miss';
 ASSERT report->'plan'->'activity'->>'reason'='continue'
  AND report->'plan'->'activity'->'source_id'='null'::jsonb
  AND report->'plan'->'activity'->>'locale'='pt-BR';
 ASSERT (report->'plan'->>'assigned')::integer=2
  AND (report->'plan'->>'completed')::integer=0;
 ASSERT (report->'preferences'->>'revision')::integer=1,
  'refresh projection must not create a new preference or plan revision';

 batch_before:=study_planner.read_daily_batch(owner_token,plan_id);
 RESET ROLE;
 UPDATE catalog.program SET listed=false WHERE program_id='cks';
 SET LOCAL ROLE web_test;
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 batch_after:=study_planner.read_daily_batch(owner_token,plan_id);
 ASSERT (report->'plan'->>'id')::uuid=plan_id
  AND report->'plan'->'activity'->>'available'='false'
  AND (report->'plan'->>'activity_refreshed')::boolean=false,
  'withdrawal must preserve the plan snapshot but expose no live candidate';
 ASSERT (report->'plan'->>'assigned')::integer=2
  AND (report->'plan'->>'completed')::integer=0
  AND batch_after=batch_before,
  'withdrawal must not alter the immutable review batch';
 RESET ROLE;
 UPDATE catalog.program SET listed=true WHERE program_id='cks';
 SET LOCAL ROLE web_test;

 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 BEGIN
  PERFORM study_planner.read_daily_plan(owner_token,'pt-BR');
  RAISE EXCEPTION 'strict examination allowed the owner refresh projection';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 BEGIN
  PERFORM study_planner.read_daily_plan(other_tenant_token,'pt-BR');
  RAISE EXCEPTION 'strict examination allowed refresh through another membership';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 ASSERT study_planner.read_daily_plan(other_token,'pt-BR')->'plan'='null'::jsonb;
 RESET ROLE;
END
$test$;
ROLLBACK;

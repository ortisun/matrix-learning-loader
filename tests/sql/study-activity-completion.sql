\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.completion_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.completion_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.completion_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

DO $test$
DECLARE
 owner_token text:=current_setting('test.completion_owner');
 other_token text:=current_setting('test.completion_other');
 other_tenant_token text:=current_setting('test.completion_other_tenant');
 owner_scope record;other_tenant_scope record;
 program_uuid uuid;reader_edition uuid;reader_objective text;objective_a text;objective_b text;
 first_plan uuid:=gen_random_uuid();second_plan uuid:=gen_random_uuid();
 first_miss uuid;later_miss uuid;later_success uuid;strict_attempt uuid;
 report jsonb;ranking jsonb;completed_at timestamptz;stored record;
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id=other_tenant_scope.user_id
    AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
 SELECT edition_id,objective_id INTO STRICT reader_edition,reader_objective
 FROM content.published_lesson
 WHERE program_id='cks' AND curriculum_version='1.37'
   AND lesson_id='qa-reader' AND locale='pt-BR';
 SELECT objective_id INTO STRICT objective_a FROM curriculum.objective
 WHERE program_id='cks' AND version='1.37' AND objective_id<>reader_objective
 ORDER BY objective_id COLLATE "C" LIMIT 1;
 SELECT objective_id INTO STRICT objective_b FROM curriculum.objective
 WHERE program_id='cks' AND version='1.37' AND objective_id NOT IN (reader_objective,objective_a)
 ORDER BY objective_id COLLATE "C" LIMIT 1;

 -- Two more published objectives give the planner somewhere to advance.
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,
  title,body,source_urls)
 VALUES('cks','1.37',objective_a,'completion-a',1,'pt-BR',
  'Conclusão A','Corpo A',ARRAY['https://example.test/completion-a']),
       ('cks','1.37',objective_b,'completion-b',1,'pt-BR',
  'Conclusão B','Corpo B',ARRAY['https://example.test/completion-b']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 VALUES ('cks','1.37','completion-a','pt-BR',1,'Completion fixture'),
        ('cks','1.37','completion-b','pt-BR',1,'Completion fixture');

 PERFORM set_config('learning.tenant',owner_scope.tenant_id::text,true),
         set_config('learning.user',owner_scope.user_id::text,true);
 SET LOCAL ROLE web_test;
 -- A current miss places the reader lesson first, with its source result.
 first_miss:=assessment.start_attempt(gen_random_uuid(),reader_edition,'qa-practice',1);
 ASSERT assessment.record_response(first_miss,'{"choice_id":"node"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node",
    "correct_option_id":"role","score":0,"maximum":1,
    "feedback":{"outcome":"incorrect","message":"completion-miss-sentinel"}}');
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',0,
  first_plan,2,5,'pt-BR')='saved';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (report->'plan'->>'id')::uuid=first_plan
  AND (report->'plan'->'activity'->>'edition')::uuid=reader_edition
  AND report->'plan'->'activity'->>'reason'='practice'
  AND report->'plan'->'activity'->>'source_id'=first_miss::text
  AND report->'plan'->'activity_completed_at' IS NULL,
  'the miss must select the reader lesson before completion';

 -- Rejected requests leave no completion behind.
 ASSERT study_planner.complete_activity(owner_token,first_plan,NULL)='invalid';
 ASSERT study_planner.complete_activity(owner_token,NULL,reader_edition)='invalid';
 ASSERT study_planner.complete_activity(repeat('0',64),first_plan,reader_edition)='unauthenticated';
 ASSERT study_planner.complete_activity(owner_token,gen_random_uuid(),reader_edition)='not_found';
 ASSERT study_planner.complete_activity(other_token,first_plan,reader_edition)='not_found',
  'another learner must not complete the owner plan';
 ASSERT study_planner.complete_activity(other_tenant_token,first_plan,reader_edition)='not_found',
  'the same user in another tenant must not complete the owner plan';
 ASSERT study_planner.complete_activity(owner_token,first_plan,
  (SELECT edition_id FROM content.published_lesson WHERE lesson_id='completion-a'))='conflict',
  'a stale page showing another activity must conflict';
 RESET ROLE;
 ASSERT NOT EXISTS(SELECT FROM study_planner.activity_completion);
 SET LOCAL ROLE web_test;

 ASSERT study_planner.complete_activity(owner_token,first_plan,reader_edition)='completed';
 ASSERT study_planner.complete_activity(owner_token,first_plan,reader_edition)='replayed';
 ASSERT study_planner.complete_activity(owner_token,first_plan,
  (SELECT edition_id FROM content.published_lesson WHERE lesson_id='completion-a'))='conflict',
  'a completed plan must not accept a second activity';

 RESET ROLE;
 SELECT * INTO STRICT stored FROM study_planner.activity_completion WHERE plan_id=first_plan;
 ASSERT (stored.tenant_id,stored.learner_id)=(owner_scope.tenant_id,owner_scope.user_id)
  AND stored.edition_id=reader_edition AND stored.objective_id=reader_objective
  AND stored.activity_reason='practice' AND stored.activity_source=first_miss
  AND stored.program_id='cks' AND stored.curriculum_version='1.37';
 completed_at:=stored.completed_at;
 BEGIN
  UPDATE study_planner.activity_completion SET objective_id=objective_a WHERE plan_id=first_plan;
  RAISE EXCEPTION 'activity completion was mutable';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;END;
 SET LOCAL ROLE web_test;

 -- Today's plan keeps the completed activity; the ranking moves past it.
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (report->'plan'->'activity'->>'edition')::uuid=reader_edition
  AND report->'plan'->'activity'->>'reason'='practice'
  AND report->'plan'->'activity'->>'source_id'=first_miss::text
  AND (report->'plan'->'activity'->>'available')::boolean
  AND (report->'plan'->>'activity_refreshed')::boolean=false
  AND report->'plan'->>'activity_completed_at' ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}$',
  'the completed activity must remain today''s activity';
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(report->'upcoming_inputs'->'activities') item
                   WHERE item->>'objective_id'=reader_objective),
  'the completed objective must not be scheduled again this week';
 ASSERT jsonb_array_length(report->'upcoming_inputs'->'activities')>0;
 RESET ROLE;
 SELECT jsonb_agg(to_jsonb(activity) ORDER BY activity.priority) INTO ranking
 FROM study_planner.rank_activities(owner_scope.tenant_id,owner_scope.user_id,'cks','1.37','pt-BR') activity;
 SET LOCAL ROLE web_test;
 ASSERT ranking->0->>'objective_id'<>reader_objective
  AND ranking->-1->>'objective_id'=reader_objective,
  'a studied objective must move behind objectives still waiting for study';
 ASSERT study_planner.read_daily_plan(other_token,'pt-BR')->'plan'='null'::jsonb;
 ASSERT study_planner.read_daily_plan(other_tenant_token,'pt-BR')->'plan'='null'::jsonb;

 -- A new plan revision starts from the next activity and has its own completion.
 ASSERT study_planner.save_daily_plan(owner_token,program_uuid,'1.37',10,'',1,
  second_plan,2,5,'pt-BR')='saved';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (report->'plan'->>'id')::uuid=second_plan
  AND report->'plan'->'activity'->>'objective'=ranking->0->>'objective_id'
  AND report->'plan'->'activity_completed_at' IS NULL,
  'the next plan must recommend the first unstudied objective';
 ASSERT study_planner.complete_activity(owner_token,first_plan,reader_edition)='replayed',
  'an identical retry from the superseded plan must stay idempotent';
 ASSERT study_planner.complete_activity(owner_token,second_plan,reader_edition)='conflict';

 -- A miss after the completion returns the objective to the front.
 later_miss:=assessment.start_attempt(gen_random_uuid(),reader_edition,'qa-practice',1);
 ASSERT assessment.record_response(later_miss,'{"choice_id":"node"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"node",
    "correct_option_id":"role","score":0,"maximum":1,
    "feedback":{"outcome":"incorrect","message":"completion-later-miss-sentinel"}}');
 RESET ROLE;
 UPDATE assessment.response SET responded_at=completed_at+interval '1 minute'
 WHERE attempt_id=later_miss;
 SELECT * INTO STRICT stored FROM study_planner.rank_activities(
  owner_scope.tenant_id,owner_scope.user_id,'cks','1.37','pt-BR') ORDER BY priority LIMIT 1;
 SET LOCAL ROLE web_test;
 ASSERT stored.objective_id=reader_objective AND stored.reason='practice'
  AND stored.source_id=later_miss,
  'a miss recorded after the completion must make the objective current again';
 report:=study_planner.read_daily_plan(owner_token,'pt-BR');
 ASSERT (report->'plan'->>'activity_refreshed')::boolean
  AND (report->'plan'->'activity'->>'edition')::uuid=reader_edition,
  'the open plan must show the returned objective as an updated recommendation';

 -- Later full credit retires the miss; the earlier completion still counts.
 later_success:=assessment.start_attempt(gen_random_uuid(),reader_edition,'qa-practice',1);
 ASSERT assessment.record_response(later_success,'{"choice_id":"role"}',
  '{"policy":"single-choice-exact/1","prompt_id":"qa-practice","selected_option_id":"role",
    "correct_option_id":"role","score":1,"maximum":1,
    "feedback":{"outcome":"correct","message":"completion-success-sentinel"}}');
 RESET ROLE;
 UPDATE assessment.response SET responded_at=completed_at+interval '2 minutes'
 WHERE attempt_id=later_success;
 SELECT jsonb_agg(to_jsonb(activity) ORDER BY activity.priority) INTO ranking
 FROM study_planner.rank_activities(owner_scope.tenant_id,owner_scope.user_id,'cks','1.37','pt-BR') activity;
 SET LOCAL ROLE web_test;
 ASSERT ranking->-1->>'objective_id'=reader_objective
  AND ranking->-1->>'reason'='continue',
  'without a current miss the studied objective must stay behind';

 -- The strict examination policy blocks completion.
 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 ASSERT study_planner.complete_activity(owner_token,second_plan,
  (report->'plan'->'activity'->>'edition')::uuid)='restricted';
 ASSERT study_planner.complete_activity(other_tenant_token,second_plan,reader_edition)='restricted';
 RESET ROLE;
 ASSERT NOT EXISTS(SELECT FROM study_planner.activity_completion WHERE plan_id=second_plan);
END
$test$;
ROLLBACK;

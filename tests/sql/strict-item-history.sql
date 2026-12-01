\set ON_ERROR_STOP on
BEGIN;

SELECT set_config('test.item_history_owner', :'item_history_token', true) AS owner_token \gset
SELECT set_config('test.item_history_other', :'item_history_other_token', true) AS other_token \gset

DO $test$
DECLARE
 owner_token constant text:=current_setting('test.item_history_owner');
 other_token constant text:=current_setting('test.item_history_other');
 fixture_program constant text:='zz-strict-history-fixture';
 fixture_version constant text:='zz-item-history-fixture';
 options constant jsonb:='[{"id":"right","text":"private-item-history-right"},{"id":"wrong","text":"private-item-history-wrong"}]';
 owner_tenant uuid:=gen_random_uuid();owner_learner uuid:=gen_random_uuid();
 other_tenant uuid:=gen_random_uuid();other_learner uuid:=gen_random_uuid();
 program_uuid uuid;practice_edition uuid;other_edition uuid;
 candidate_blueprint uuid:=gen_random_uuid();open_blueprint uuid:=gen_random_uuid();tie_blueprint uuid:=gen_random_uuid();
 candidate_attempt uuid:=gen_random_uuid();open_attempt uuid:=gen_random_uuid();tie_attempt uuid:=gen_random_uuid();
 old_practice uuid:=gen_random_uuid();later_practice uuid:=gen_random_uuid();foreign_practice uuid:=gen_random_uuid();
 scope_mismatch_practice uuid:=gen_random_uuid();
 candidate_start timestamptz:=clock_timestamp()-interval '1 day';
 candidate_result jsonb;
BEGIN
 ASSERT owner_token~'^[0-9A-Fa-f]{64}$'
  AND other_token~'^[0-9A-Fa-f]{64}$'
  AND owner_token<>other_token,
  'item-history tokens must be distinct 64-character hexadecimal values';
 ASSERT NOT EXISTS(
  SELECT FROM identity.session
  WHERE token_hash IN(digest(owner_token,'sha256'),digest(other_token,'sha256'))
 ), 'item-history tokens must identify new disposable sessions';

 -- Keep the synthetic curriculum out of the CKS authoring surface. The ID
 -- sorts after the admin pagination fixture and the title after CKS readiness.
 INSERT INTO catalog.program(program_id,name,listed)
 VALUES(fixture_program,'ZZ Synthetic strict history fixture',true)
 RETURNING public_id INTO STRICT program_uuid;
 PERFORM set_config('test.item_history_program',program_uuid::text,true);

 INSERT INTO identity.membership(tenant_id,user_id)
 VALUES(owner_tenant,owner_learner),(other_tenant,other_learner);
 INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
 VALUES(digest(owner_token,'sha256'),owner_tenant,owner_learner,clock_timestamp()+interval '1 hour'),
       (digest(other_token,'sha256'),other_tenant,other_learner,clock_timestamp()+interval '1 hour');
 ASSERT owner_tenant<>other_tenant AND owner_learner<>other_learner,
  'the item-history fixture requires two dedicated identities';

 INSERT INTO curriculum.inventory(program_id,version,document)
 VALUES(fixture_program,fixture_version,jsonb_build_object(
  'program',fixture_program,'version',fixture_version,'domains',jsonb_build_array(jsonb_build_object(
   'id','item-history-domain','objectives',jsonb_build_array(
    jsonb_build_object('id','item-history-objective','competency','Synthetic strict item history'),
    jsonb_build_object('id','item-history-other-objective','competency','Synthetic scope mismatch'))))));
 INSERT INTO analytics.readiness_profile(
  program_id,curriculum_version,revision,window_days,coverage_minimum_percent,
  practice_weight,exams_weight,practical_weight,recall_weight,
  practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples
 ) VALUES(fixture_program,fixture_version,1,30,100,25,25,25,25,1,1,1,1);

 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,
  revision,locale,title,body,source_urls)
 VALUES(fixture_program,fixture_version,'item-history-objective','item-history-practice',1,'pt-BR',
  'Synthetic item-history practice','Synthetic item-history practice body',
  ARRAY['https://example.invalid/item-history']),
 (fixture_program,fixture_version,'item-history-other-objective','item-history-other-scope',1,'en-US',
  'Synthetic other-scope practice','Synthetic other-scope practice body',
  ARRAY['https://example.invalid/item-history-other-scope']);
 SELECT edition_id INTO STRICT practice_edition FROM content.lesson
 WHERE (program_id,curriculum_version,lesson_id,revision,locale)=
  (fixture_program,fixture_version,'item-history-practice',1,'pt-BR');
 SELECT edition_id INTO STRICT other_edition FROM content.lesson
 WHERE (program_id,curriculum_version,lesson_id,revision,locale)=
  (fixture_program,fixture_version,'item-history-other-scope',1,'en-US');

 INSERT INTO assessment.item_version(
  program_id,curriculum_version,objective_id,item_id,revision,locale,
  stem,options,policy,authoritative_references
 ) VALUES
 (fixture_program,fixture_version,'item-history-objective','no-prior-correct',1,'en-US','private-item-history-stem-1',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','no-prior-wrong',1,'en-US','private-item-history-stem-2',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','no-prior-blank',1,'en-US','private-item-history-stem-3',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','prior-practice',1,'pt-BR','private-item-history-old-practice',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','prior-practice',2,'en-US','private-item-history-stem-4',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','prior-open-exam',1,'en-US','private-item-history-stem-5',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','prior-equal-start',1,'en-US','private-item-history-stem-6',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','duplicate-logical-item',1,'en-US','private-item-history-stem-7',options,'single-choice-exact/1',ARRAY['fixture']),
 (fixture_program,fixture_version,'item-history-objective','duplicate-logical-item',2,'en-US','private-item-history-stem-8',options,'single-choice-exact/1',ARRAY['fixture']),
 -- Same item_id, but another objective: this is a distinct logical item.
 (fixture_program,fixture_version,'item-history-other-objective','no-prior-blank',1,'en-US','private-item-history-other-objective',options,'single-choice-exact/1',ARRAY['fixture']);
 INSERT INTO assessment.item_key(
  program_id,curriculum_version,objective_id,item_id,revision,locale,
  correct_option_id,correct_feedback,incorrect_feedback
 ) SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
   'right','private-item-history-correct-feedback','private-item-history-incorrect-feedback'
 FROM assessment.item_version WHERE program_id=fixture_program AND curriculum_version=fixture_version;
 INSERT INTO assessment.approval(
  program_id,curriculum_version,objective_id,item_id,revision,locale,rationale
 ) SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
   'Synthetic item-history fixture'
 FROM assessment.item_version WHERE program_id=fixture_program AND curriculum_version=fixture_version;

 -- An ungraded, out-of-window practice assignment still establishes earlier
 -- exposure across both a locale and revision change.
 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,
  curriculum_version,objective_id,item_id,revision,locale,started_at)
 VALUES(old_practice,owner_tenant,owner_learner,practice_edition,fixture_program,fixture_version,
   'item-history-objective','prior-practice',1,'pt-BR',candidate_start-interval '45 days'),
  -- Assigning this item after the strict examination began must not make it earlier.
  (later_practice,owner_tenant,owner_learner,practice_edition,fixture_program,fixture_version,
   'item-history-objective','no-prior-correct',1,'en-US',candidate_start+interval '1 minute'),
  -- A different membership's earlier assignment must not affect the owner.
  (foreign_practice,other_tenant,other_learner,practice_edition,fixture_program,fixture_version,
   'item-history-objective','no-prior-wrong',1,'en-US',candidate_start-interval '1 day'),
  -- A same-ID assignment under another objective must also remain irrelevant.
  (scope_mismatch_practice,owner_tenant,owner_learner,other_edition,fixture_program,fixture_version,
   'item-history-other-objective','no-prior-blank',1,'en-US',candidate_start-interval '1 day');

 INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,
  duration_seconds,access_profile)
 VALUES(candidate_blueprint,fixture_program,fixture_version,'en-US','Synthetic strict item-history examination',7200,'strict-theory-closed-book/1'),
       (open_blueprint,fixture_program,fixture_version,'en-US','Synthetic earlier open examination',7200,'timed-practice/1'),
       (tie_blueprint,fixture_program,fixture_version,'en-US','Synthetic equal-start examination',7200,'timed-practice/1');

 -- Earlier examination assignments count without an answer, submission, or
 -- strict profile. The second starts at the exact same instant as the strict
 -- candidate, making the <= chronology boundary observable.
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,
  duration_seconds,scoring_policy,access_profile,started_at,deadline_at,
  deadline_finalization_status,deadline_finalization_retries,
  deadline_finalization_next_try,deadline_finalization_error)
 VALUES(open_attempt,open_blueprint,owner_tenant,owner_learner,'Earlier open examination','en-US',
   7200,'fixed-single-choice-sum/1','timed-practice/1',candidate_start-interval '2 hours',candidate_start,
   'quarantined',5,'infinity','invalid_snapshot'),
  (tie_attempt,tie_blueprint,owner_tenant,owner_learner,'Equal-start examination','en-US',
   7200,'fixed-single-choice-sum/1','timed-practice/1',candidate_start,candidate_start+interval '2 hours',
   'quarantined',5,'infinity','invalid_snapshot');
 INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,
  stem,options,correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
 SELECT open_attempt,1,item.item_uuid,item.item_id,item.revision,item.stem,item.options,'right',
  'private-item-history-correct-feedback','private-item-history-incorrect-feedback',NULL,0
 FROM assessment.item_version item
 WHERE item.program_id=fixture_program AND item.curriculum_version=fixture_version AND item.item_id='prior-open-exam'
 UNION ALL
 SELECT tie_attempt,1,item.item_uuid,item.item_id,item.revision,item.stem,item.options,'right',
  'private-item-history-correct-feedback','private-item-history-incorrect-feedback',NULL,0
 FROM assessment.item_version item
 WHERE item.program_id=fixture_program AND item.curriculum_version=fixture_version AND item.item_id='prior-equal-start';

 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,
  duration_seconds,scoring_policy,access_profile,started_at,deadline_at)
 VALUES(candidate_attempt,candidate_blueprint,owner_tenant,owner_learner,
  'Strict item-history examination','en-US',7200,'fixed-single-choice-sum/1',
  'strict-theory-closed-book/1',candidate_start,candidate_start+interval '2 hours');
 INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,
  stem,options,correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
 SELECT candidate_attempt,assignment.ordinal,item.item_uuid,item.item_id,item.revision,
  item.stem,item.options,'right','private-item-history-correct-feedback',
  'private-item-history-incorrect-feedback',assignment.selected_option,
  CASE WHEN assignment.selected_option IS NULL THEN 0 ELSE 1 END
 FROM (VALUES
  (1,'no-prior-correct',1,'right'),
  (2,'no-prior-wrong',1,'wrong'),
  (3,'no-prior-blank',1,NULL),
  (4,'prior-practice',2,'wrong'),
  (5,'prior-open-exam',1,'wrong'),
  (6,'prior-equal-start',1,NULL),
  (7,'duplicate-logical-item',1,'right'),
  (8,'duplicate-logical-item',2,'wrong')
 ) AS assignment(ordinal,item_id,revision,selected_option)
 JOIN assessment.item_version item
  ON item.program_id=fixture_program AND item.curriculum_version=fixture_version
 AND item.objective_id='item-history-objective' AND item.locale='en-US'
 AND item.item_id=assignment.item_id AND item.revision=assignment.revision;

 SELECT jsonb_build_object(
  'score',sum(CASE WHEN item.selected_option=item.correct_option_id THEN 1 ELSE 0 END),
  'maximum',count(*),
  'items',jsonb_agg(jsonb_build_object(
   'ordinal',item.ordinal,'stem',item.stem,
   'selected',selected_option.value,'correct',correct_option.value,
   'earned',CASE WHEN item.selected_option=item.correct_option_id THEN 1 ELSE 0 END,
   'feedback',CASE WHEN item.selected_option IS NULL THEN NULL
    WHEN item.selected_option=item.correct_option_id THEN item.correct_feedback
    ELSE item.incorrect_feedback END
  ) ORDER BY item.ordinal)
 ) INTO STRICT candidate_result
 FROM examination.attempt_item item
 LEFT JOIN LATERAL(
  SELECT option->>'text' value FROM jsonb_array_elements(item.options) entry(option)
  WHERE option->>'id'=item.selected_option
 ) selected_option ON true
 CROSS JOIN LATERAL(
  SELECT option->>'text' value FROM jsonb_array_elements(item.options) entry(option)
  WHERE option->>'id'=item.correct_option_id
 ) correct_option
 WHERE item.attempt_id=candidate_attempt;
 UPDATE examination.attempt SET state='submitted',result=candidate_result,
  submitted_at=candidate_start+interval '1 hour'
 WHERE id=candidate_attempt;
 ASSERT examination.valid_submission_result(candidate_attempt,candidate_result),
  'the strict fixture must use the ordinary fixed-sum result contract';
END
$test$;

-- Use the restricted browser role when the surrounding harness has installed
-- and granted it. A migrations-only disposable database can still exercise
-- the same session-authorized entry point as its migration owner.
SELECT CASE WHEN EXISTS(SELECT FROM pg_roles WHERE rolname='web_test')
 THEN has_function_privilege('web_test','analytics.readiness_input(text,uuid,text)','EXECUTE')
 ELSE false END AS use_item_history_web_role \gset
SELECT set_config('test.item_history_restricted_role', :'use_item_history_web_role', true) \gset
\if :use_item_history_web_role
SET LOCAL ROLE web_test;
\endif

DO $test$
DECLARE
 owner_token constant text:=current_setting('test.item_history_owner');
 other_token constant text:=current_setting('test.item_history_other');
 fixture_version constant text:='zz-item-history-fixture';
 program_uuid constant uuid:=current_setting('test.item_history_program')::uuid;
 snapshot jsonb;other_snapshot jsonb;history jsonb;exam_signal jsonb;
BEGIN
 IF current_setting('test.item_history_restricted_role')::boolean THEN
  ASSERT current_user='web_test';
  ASSERT NOT has_function_privilege(current_user,
   'analytics.strict_item_history_projection(uuid,uuid,uuid,text,timestamptz,integer)','EXECUTE'),
   'the browser role must use the authorized readiness boundary';
 END IF;

 snapshot:=analytics.readiness_input(owner_token,program_uuid,fixture_version);
 ASSERT snapshot#>>'{selected,target,version}'=fixture_version;
 history:=snapshot#>'{selected,strict_item_history}';
 ASSERT history='{
  "no_earlier":{"assigned":3,"answered":2,"correct":1},
  "earlier":{"assigned":3,"answered":2,"correct":0},
  "duplicate_excluded":2
 }'::jsonb,
 'strict item history must classify earlier assignments, blanks, and duplicate revisions';
 ASSERT jsonb_array_length(snapshot#>'{selected,signals}')=4
  AND NOT EXISTS(
   SELECT FROM jsonb_array_elements(snapshot#>'{selected,signals}') signal
   WHERE signal->>'kind'='strict_item_history'
  ), 'item history must not replace or duplicate the existing weighted signals';
 SELECT value INTO STRICT exam_signal
 FROM jsonb_array_elements(snapshot#>'{selected,signals}') value
 WHERE value->>'kind'='exams';
 ASSERT exam_signal='{
  "kind":"exams","weight":25,"minimum":1,"samples":1,
  "earned":2,"possible":8,"low_bps":2500,"high_bps":2500
 }'::jsonb, 'the strict history comparison must not alter fixed-sum exam evidence';
 ASSERT snapshot::text NOT LIKE '%private-item-history-%'
  AND snapshot::text NOT LIKE '%'||owner_token||'%'
  AND snapshot::text NOT LIKE '%'||other_token||'%',
  'readiness must not reveal item snapshots, answer material, feedback, or session tokens';

 other_snapshot:=analytics.readiness_input(other_token,program_uuid,fixture_version);
 ASSERT other_snapshot#>'{selected,strict_item_history}'='{
  "no_earlier":{"assigned":0,"answered":0,"correct":0},
  "earlier":{"assigned":0,"answered":0,"correct":0},
  "duplicate_excluded":0
 }'::jsonb,
 'a foreign learner with an earlier practice assignment but no submitted strict exam reports zeros';
END
$test$;

\if :use_item_history_web_role
RESET ROLE;
\endif

-- Presence of this variable intentionally preserves browser-inspection data.
-- Normal integration runs are disposable and leave the database unchanged.
\if :{?keep_item_history_fixture}
COMMIT;
\else
ROLLBACK;
\endif

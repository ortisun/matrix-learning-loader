\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.readiness_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.readiness_foreign', :'foreign_token', true) AS foreign_token \gset
SELECT set_config('test.readiness_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

DO $test$
DECLARE
 owner_token text:=current_setting('test.readiness_owner');
 foreign_token text:=current_setting('test.readiness_foreign');
 other_tenant_token text:=current_setting('test.readiness_other_tenant');
 owner_scope record;foreign_scope record;other_tenant_scope record;
 public_program uuid:=gen_random_uuid();hidden_public uuid:=gen_random_uuid();
 edition uuid;practical_edition uuid;question_one uuid;question_two uuid;question_three uuid;
 first_practice uuid:=gen_random_uuid();repeat_practice uuid:=gen_random_uuid();
 range_practice uuid:=gen_random_uuid();foreign_practice uuid:=gen_random_uuid();
 other_tenant_practice uuid:=gen_random_uuid();practical_scenario uuid:=gen_random_uuid();
 invalid_scenario uuid:=gen_random_uuid();first_lab uuid:=gen_random_uuid();repeat_lab uuid:=gen_random_uuid();
 invalid_lab uuid:=gen_random_uuid();answered_exam uuid:=gen_random_uuid();
 unanswered_exam uuid:=gen_random_uuid();timed_exam uuid:=gen_random_uuid();selected_blueprint uuid;
 lesson_card uuid:=gen_random_uuid();mistake_card uuid:=gen_random_uuid();entry uuid:=gen_random_uuid();
 snapshot jsonb;foreign_snapshot jsonb;signal jsonb;strict_attempt uuid;
 curriculum jsonb:='{"program":"qa-readiness","version":"readiness-v1","domains":[{"id":"readiness-domain","objectives":[
  {"id":"objective-practice","competency":"Practice"},{"id":"objective-exam","competency":"Exam"},
  {"id":"objective-unanswered","competency":"Unanswered"},{"id":"objective-practical","competency":"Practical"}]}]}';
 options jsonb:='[{"id":"right","text":"Right"},{"id":"wrong","text":"Wrong"}]';
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT foreign_scope FROM identity.resolve_session(foreign_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id<>foreign_scope.user_id;
 ASSERT owner_scope.user_id=other_tenant_scope.user_id
  AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 ASSERT has_function_privilege('web_test','analytics.readiness_input(text,uuid,text)','EXECUTE');
 ASSERT NOT has_function_privilege('exam_grader_test','analytics.readiness_input(text,uuid,text)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','analytics.readiness_projection(uuid,uuid,uuid,text,timestamptz)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','analytics.readiness_profile','SELECT,INSERT,UPDATE,DELETE');

 SET LOCAL ROLE web_test;
 snapshot:=analytics.readiness_input(owner_token,NULL,NULL);
 ASSERT snapshot->'targets'='[]'::jsonb AND snapshot->'selected'='null'::jsonb;
 ASSERT snapshot->>'as_of'~'^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$';
 BEGIN
  PERFORM analytics.readiness_input(owner_token,public_program,NULL);
  RAISE EXCEPTION 'incomplete readiness filter was accepted';
 EXCEPTION WHEN invalid_parameter_value THEN NULL;END;
 BEGIN
  PERFORM analytics.readiness_input(owner_token,public_program,'   ');
  RAISE EXCEPTION 'malformed readiness version was accepted';
 EXCEPTION WHEN invalid_parameter_value THEN NULL;END;
 BEGIN
  PERFORM analytics.readiness_input(repeat('00',32),NULL,NULL);
  RAISE EXCEPTION 'invalid session read readiness';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 RESET ROLE;

 INSERT INTO catalog.program(program_id,name,listed,public_id)
 VALUES('qa-readiness','Synthetic readiness target',true,public_program),
       ('qa-readiness-hidden','Hidden readiness target',false,hidden_public);
 INSERT INTO curriculum.inventory(program_id,version,document)
 VALUES('qa-readiness','readiness-v1',curriculum),
       ('qa-readiness-hidden','readiness-v1',jsonb_set(curriculum,'{program}','"qa-readiness-hidden"'));

 INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
  coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
  practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
 VALUES('qa-readiness','readiness-v1',1,7,60,25,25,25,25,1,1,1,1),
       ('qa-readiness','readiness-v1',2,30,75,40,30,20,10,2,2,2,2),
       ('qa-readiness-hidden','readiness-v1',1,30,50,100,0,0,0,1,0,0,0);

 BEGIN
  UPDATE analytics.readiness_profile SET window_days=31
  WHERE (program_id,curriculum_version,revision)=('qa-readiness','readiness-v1',2);
  RAISE EXCEPTION 'readiness profile update was accepted';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;END;
 BEGIN
  DELETE FROM analytics.readiness_profile
  WHERE (program_id,curriculum_version,revision)=('qa-readiness','readiness-v1',1);
  RAISE EXCEPTION 'readiness profile deletion was accepted';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;END;
 BEGIN
  INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
   coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
   practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
  VALUES('qa-readiness','readiness-v1',100,6,50,25,25,25,25,1,1,1,1);
  RAISE EXCEPTION 'readiness window below seven days was accepted';
 EXCEPTION WHEN check_violation THEN NULL;END;
 BEGIN
  INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
   coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
   practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
  VALUES('qa-readiness','readiness-v1',101,30,0,25,25,25,25,1,1,1,1);
  RAISE EXCEPTION 'zero coverage threshold was accepted';
 EXCEPTION WHEN check_violation THEN NULL;END;
 BEGIN
  INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
   coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
   practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
  VALUES('qa-readiness','readiness-v1',102,30,50,25,25,25,24,1,1,1,1);
  RAISE EXCEPTION 'weights not summing to one hundred were accepted';
 EXCEPTION WHEN check_violation THEN NULL;END;
 BEGIN
  INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
   coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
   practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
  VALUES('qa-readiness','readiness-v1',103,30,50,0,100,0,0,1,1,0,0);
  RAISE EXCEPTION 'zero-weight signal accepted a sample minimum';
 EXCEPTION WHEN check_violation THEN NULL;END;
 BEGIN
  INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
   coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
   practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
  VALUES('qa-readiness','readiness-v1',104,30,50,1,99,0,0,0,1001,0,0);
  RAISE EXCEPTION 'positive-weight signal accepted invalid sample bounds';
 EXCEPTION WHEN check_violation THEN NULL;END;

 INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,enabled,window_days,
  coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
  practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
 VALUES('qa-readiness','readiness-v1',3,false,30,75,40,30,20,10,2,2,2,2);
 SET LOCAL ROLE web_test;
 ASSERT analytics.readiness_input(owner_token,public_program,'readiness-v1') IS NULL,
  'a disabled latest revision must withdraw the target without falling back';
 snapshot:=analytics.readiness_input(owner_token,NULL,NULL);
 ASSERT snapshot->'targets'='[]'::jsonb;
 RESET ROLE;
 INSERT INTO analytics.readiness_profile(program_id,curriculum_version,revision,window_days,
  coverage_minimum_percent,practice_weight,exams_weight,practical_weight,recall_weight,
  practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples)
 VALUES('qa-readiness','readiness-v1',4,30,75,40,30,20,10,2,2,2,2);

 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('qa-readiness','readiness-v1','objective-practice','readiness-lesson',1,'pt-BR',
  'Synthetic readiness lesson','Synthetic readiness body',ARRAY['https://example.invalid/readiness']),
 ('qa-readiness','readiness-v1','objective-practical','readiness-practical',1,'pt-BR',
  'Synthetic practical lesson','Synthetic practical body',ARRAY['https://example.invalid/practical']);
 SELECT edition_id INTO STRICT edition FROM content.lesson
  WHERE program_id='qa-readiness' AND lesson_id='readiness-lesson';
 SELECT edition_id INTO STRICT practical_edition FROM content.lesson
  WHERE program_id='qa-readiness' AND lesson_id='readiness-practical';

 INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,
  stem,options,policy,authoritative_references)
 VALUES
 ('qa-readiness','readiness-v1','objective-practice','practice-repeat',1,'pt-BR','Practice first',options,'single-choice-exact/1',ARRAY['fixture']),
 ('qa-readiness','readiness-v1','objective-practice','practice-repeat',2,'en-US','Practice repeat',options,'single-choice-exact/1',ARRAY['fixture']),
 ('qa-readiness','readiness-v1','objective-practice','practice-range',1,'pt-BR','Practice range',options,'single-choice-exact/1',ARRAY['fixture']),
 ('qa-readiness','readiness-v1','objective-exam','exam-answered',1,'pt-BR','Exam answered',options,'single-choice-exact/1',ARRAY['fixture']),
 ('qa-readiness','readiness-v1','objective-unanswered','exam-unanswered',1,'pt-BR','Exam unanswered',options,'single-choice-exact/1',ARRAY['fixture']);
 INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,
  correct_option_id,correct_feedback,incorrect_feedback)
 SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'right',
  'private-correct-readiness-sentinel','private-incorrect-readiness-sentinel'
 FROM assessment.item_version WHERE program_id='qa-readiness';
 INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
 SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Synthetic readiness fixture'
 FROM assessment.item_version WHERE program_id='qa-readiness';
 SELECT item_uuid INTO STRICT question_one FROM assessment.item_version
  WHERE program_id='qa-readiness' AND item_id='practice-repeat' AND revision=1;
 SELECT item_uuid INTO STRICT question_two FROM assessment.item_version
  WHERE program_id='qa-readiness' AND item_id='exam-answered';
 SELECT item_uuid INTO STRICT question_three FROM assessment.item_version
  WHERE program_id='qa-readiness' AND item_id='exam-unanswered';

 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 VALUES
 (first_practice,owner_scope.tenant_id,owner_scope.user_id,edition,'qa-readiness','readiness-v1','objective-practice','practice-repeat',1,'pt-BR',clock_timestamp()-interval '60 days'),
 (repeat_practice,owner_scope.tenant_id,owner_scope.user_id,edition,'qa-readiness','readiness-v1','objective-practice','practice-repeat',2,'en-US',clock_timestamp()-interval '2 days'),
 (range_practice,owner_scope.tenant_id,owner_scope.user_id,edition,'qa-readiness','readiness-v1','objective-practice','practice-range',1,'pt-BR',clock_timestamp()-interval '1 day'),
 (foreign_practice,foreign_scope.tenant_id,foreign_scope.user_id,edition,'qa-readiness','readiness-v1','objective-practice','practice-repeat',1,'pt-BR',clock_timestamp()-interval '1 day'),
 (other_tenant_practice,other_tenant_scope.tenant_id,other_tenant_scope.user_id,edition,'qa-readiness','readiness-v1','objective-practice','practice-repeat',1,'pt-BR',clock_timestamp()-interval '1 day');
 INSERT INTO assessment.response(attempt_id,answer,result,responded_at)
 VALUES
 (first_practice,'{"choice_id":"wrong"}','{"score":0,"maximum":1,"private":"answer-sentinel"}',clock_timestamp()-interval '1 day'),
 (repeat_practice,'{"choice_id":"right"}','{"score":1,"maximum":1}',clock_timestamp()),
 (range_practice,'{"choice_id":"right"}','{"score":1,"maximum":1}',clock_timestamp()),
 (foreign_practice,'{"choice_id":"right"}','{"score":1,"maximum":1}',clock_timestamp()),
 (other_tenant_practice,'{"choice_id":"right"}','{"score":1,"maximum":1}',clock_timestamp());

 INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds)
 VALUES(practical_scenario,'qa-readiness','readiness-v1','objective-practical','{"id":"readiness-practical","version":1,"title":"readiness practical"}',120),
       (invalid_scenario,'qa-readiness','readiness-v1','objective-unanswered','{"id":"invalid-practical","version":1,"title":"invalid readiness practical"}',120);
 INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,
  created_at,expires_at,result,cleaned_at)
 VALUES
 (first_lab,owner_scope.tenant_id,owner_scope.user_id,practical_edition,practical_scenario,
  '{"id":"readiness-practical","version":1,"title":"readiness practical"}','completed',clock_timestamp()-interval '60 days',clock_timestamp()-interval '1 day',
  '{"scenario":"readiness-practical","version":1,"evaluator":"fixture/1","score":1,"maximum":2,"criteria":[{"path":"result","earned":1,"possible":2}],"private":"artifact-sentinel"}',clock_timestamp()),
 (repeat_lab,owner_scope.tenant_id,owner_scope.user_id,practical_edition,practical_scenario,
  '{"id":"readiness-practical","version":1,"title":"readiness practical"}','completed',clock_timestamp()-interval '1 day',clock_timestamp()+interval '1 day',
  '{"scenario":"readiness-practical","version":1,"evaluator":"fixture/1","score":2,"maximum":2,"criteria":[{"path":"result","earned":2,"possible":2}]}',clock_timestamp()),
 (invalid_lab,owner_scope.tenant_id,owner_scope.user_id,practical_edition,invalid_scenario,
  '{"id":"invalid-practical","version":1,"title":"invalid readiness practical"}','completed',clock_timestamp()-interval '1 day',clock_timestamp()+interval '1 day',
  '{"scenario":"invalid-practical","version":1,"evaluator":"fixture/1","score":1,"maximum":2,"criteria":[{"path":"result","earned":1,"possible":2}]}',clock_timestamp());
 INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
 SELECT a.id,jsonb_build_object('scenario',a.specification->'id','version',a.specification->'version',
  'fingerprint',CASE WHEN a.id=invalid_lab THEN repeat('0',64)
   ELSE encode(digest(a.specification::text,'sha256'),'hex') END,
  'private','durable-artifact-sentinel'),
  clock_timestamp()-CASE WHEN a.id=first_lab THEN interval '1 day' ELSE interval '0 days' END
 FROM simulation.attempt a WHERE a.id IN(first_lab,repeat_lab,invalid_lab);
 -- Historical attribution is the pinned edition. Moving a mutable scenario row
 -- must not move an already sealed grade to another program or objective.
 UPDATE simulation.scenario SET program_id='qa-readiness-hidden',objective_id='objective-unanswered'
 WHERE id=practical_scenario;

 FOR selected_blueprint IN SELECT gen_random_uuid() FROM generate_series(1,3) LOOP
  INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds,access_profile)
  VALUES(selected_blueprint,'qa-readiness','readiness-v1','pt-BR','Synthetic readiness exam',600,
   'strict-theory-closed-book/1');
 END LOOP;
 -- Give each result an exact immutable snapshot. The third attempt is timed and
 -- proves that ordinary practice exams do not enter readiness exam evidence.
 SELECT id INTO selected_blueprint FROM examination.blueprint WHERE program_id='qa-readiness' ORDER BY id LIMIT 1;
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
  scoring_policy,access_profile,started_at,deadline_at,state,result,submitted_at)
 VALUES(answered_exam,selected_blueprint,owner_scope.tenant_id,owner_scope.user_id,'Answered strict exam','pt-BR',600,
  'fixed-single-choice-sum/1','strict-theory-closed-book/1',clock_timestamp()-interval '2 days',clock_timestamp()-interval '1 day',
  'submitted','{"score":1,"maximum":1,"items":[{"ordinal":1,"stem":"Exam answered","selected":"Right","correct":"Right","earned":1,"feedback":"private-correct-readiness-sentinel"}]}',clock_timestamp()-interval '1 day');
 INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,options,
  correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
 VALUES(answered_exam,1,question_two,'exam-answered',1,'Exam answered',options,'right','private-correct-readiness-sentinel','private-incorrect-readiness-sentinel','right',1);

 SELECT id INTO selected_blueprint FROM examination.blueprint WHERE program_id='qa-readiness' ORDER BY id OFFSET 1 LIMIT 1;
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
  scoring_policy,access_profile,started_at,deadline_at,state,result,submitted_at)
 VALUES(unanswered_exam,selected_blueprint,owner_scope.tenant_id,owner_scope.user_id,'Unanswered strict exam','pt-BR',600,
  'fixed-single-choice-sum/1','strict-theory-closed-book/1',clock_timestamp()-interval '2 days',clock_timestamp()-interval '1 day',
  'submitted','{"score":0,"maximum":1,"items":[{"ordinal":1,"stem":"Exam unanswered","selected":null,"correct":"Right","earned":0,"feedback":null}]}',clock_timestamp()-interval '1 day');
 INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,options,
  correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
 VALUES(unanswered_exam,1,question_three,'exam-unanswered',1,'Exam unanswered',options,'right','private-correct-readiness-sentinel','private-incorrect-readiness-sentinel',NULL,0);

 SELECT id INTO selected_blueprint FROM examination.blueprint WHERE program_id='qa-readiness' ORDER BY id OFFSET 2 LIMIT 1;
 UPDATE examination.blueprint b SET access_profile='timed-practice/1' WHERE b.id=selected_blueprint;
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
  scoring_policy,access_profile,started_at,deadline_at,state,result,submitted_at)
 VALUES(timed_exam,selected_blueprint,owner_scope.tenant_id,owner_scope.user_id,'Timed exam','pt-BR',600,
  'fixed-single-choice-sum/1','timed-practice/1',clock_timestamp()-interval '2 days',clock_timestamp()-interval '1 day',
  'submitted','{"score":1,"maximum":1,"items":[{"ordinal":1,"stem":"Exam answered","selected":"Right","correct":"Right","earned":1,"feedback":"private-correct-readiness-sentinel"}]}',clock_timestamp()-interval '1 day');
 INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,options,
  correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
 VALUES(timed_exam,1,question_two,'exam-answered',1,'Exam answered',options,'right','private-correct-readiness-sentinel','private-incorrect-readiness-sentinel','right',1);

 INSERT INTO workspace.mistake_entry(entry_id,tenant_id,learner_id,source_kind,practice_attempt,
  source_ordinal,source_item_uuid,source_locale,question,selected_answer,correct_answer,feedback,
  program_id,curriculum_version,objective_id,item_id,item_revision,evidence_at)
 VALUES(entry,owner_scope.tenant_id,owner_scope.user_id,'practice',first_practice,1,question_one,'pt-BR',
  'Practice first','Wrong','Right','private-mistake-sentinel','qa-readiness','readiness-v1',
  'objective-practice','practice-repeat',1,clock_timestamp()-interval '1 day');
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,question,answer,target,created_at)
 VALUES(lesson_card,owner_scope.tenant_id,owner_scope.user_id,edition,NULL,'Lesson recall','private-card-answer',0.9,clock_timestamp()-interval '10 days'),
       (mistake_card,owner_scope.tenant_id,owner_scope.user_id,NULL,entry,'Mistake recall','private-card-answer',0.9,clock_timestamp()-interval '10 days');
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,stability_fast,
  difficulty,interval_days,due_at,scheduler,parameters)
 VALUES(lesson_card,1,3,clock_timestamp()-interval '3 days',0,0.9,1,1,5,1,clock_timestamp(),'fixture',ARRAY[0.1]::real[]),
       (lesson_card,2,1,clock_timestamp()-interval '1 day',2,0.9,1,1,5,1,clock_timestamp(),'fixture',ARRAY[0.1]::real[]),
       (mistake_card,1,4,clock_timestamp()-interval '1 day',0,0.9,1,1,5,1,clock_timestamp(),'fixture',ARRAY[0.1]::real[]);

 SET LOCAL ROLE web_test;
 snapshot:=analytics.readiness_input(owner_token,public_program,'readiness-v1');
 ASSERT snapshot->'selected'->>'revision'='4' AND snapshot->'selected'->>'window_days'='30';
 ASSERT snapshot->'selected'->'target'->>'program_id'=public_program::text;
 ASSERT snapshot->'selected'->'coverage'='{"assessed":3,"total":4,"minimum_percent":75}'::jsonb,
  'unanswered exam items and invalid practical grades must not create coverage';
 ASSERT jsonb_array_length(snapshot->'selected'->'signals')=4;
 SELECT value INTO STRICT signal FROM jsonb_array_elements(snapshot->'selected'->'signals') value
  WHERE value->>'kind'='practice';
 ASSERT signal='{"kind":"practice","weight":40,"minimum":2,"samples":2,"earned":1,"possible":2,"low_bps":0,"high_bps":10000}'::jsonb,
  'only the first whole-history exposure per logical practice item is eligible';
 SELECT value INTO STRICT signal FROM jsonb_array_elements(snapshot->'selected'->'signals') value
  WHERE value->>'kind'='exams';
 ASSERT signal='{"kind":"exams","weight":30,"minimum":2,"samples":2,"earned":1,"possible":2,"low_bps":0,"high_bps":10000}'::jsonb;
 SELECT value INTO STRICT signal FROM jsonb_array_elements(snapshot->'selected'->'signals') value
  WHERE value->>'kind'='practical';
 ASSERT signal='{"kind":"practical","weight":20,"minimum":2,"samples":1,"earned":1,"possible":2,"low_bps":5000,"high_bps":5000}'::jsonb,
  'observed ranges remain present below the configured sufficiency minimum';
 SELECT value INTO STRICT signal FROM jsonb_array_elements(snapshot->'selected'->'signals') value
  WHERE value->>'kind'='recall';
 ASSERT signal='{"kind":"recall","weight":10,"minimum":2,"samples":2,"earned":1,"possible":2,"low_bps":0,"high_bps":10000}'::jsonb,
  'only the latest in-window review of each exact-scope card is eligible';
 ASSERT snapshot::text NOT LIKE '%private-%' AND snapshot::text NOT LIKE '%answer-sentinel%'
  AND snapshot::text NOT LIKE '%artifact-sentinel%';
 ASSERT jsonb_array_length(snapshot->'targets')=1
  AND snapshot->'targets'->0->>'program_id'=public_program::text;
 foreign_snapshot:=analytics.readiness_input(owner_token,NULL,NULL);
 ASSERT foreign_snapshot->'selected'->'target'->>'program_id'=public_program::text,
  'the unfiltered dashboard must select the first stable configured target';
 ASSERT analytics.readiness_input(owner_token,gen_random_uuid(),'readiness-v1') IS NULL;
 ASSERT analytics.readiness_input(owner_token,hidden_public,'readiness-v1') IS NULL;

 foreign_snapshot:=analytics.readiness_input(foreign_token,public_program,'readiness-v1');
 SELECT value INTO STRICT signal FROM jsonb_array_elements(foreign_snapshot->'selected'->'signals') value
  WHERE value->>'kind'='practice';
 ASSERT signal->>'samples'='1' AND signal->>'earned'='1';
 foreign_snapshot:=analytics.readiness_input(other_tenant_token,public_program,'readiness-v1');
 SELECT value INTO STRICT signal FROM jsonb_array_elements(foreign_snapshot->'selected'->'signals') value
  WHERE value->>'kind'='practice';
 ASSERT signal->>'samples'='1' AND signal->>'earned'='1';

 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 BEGIN
  PERFORM analytics.readiness_input(owner_token,public_program,'readiness-v1');
  RAISE EXCEPTION 'strict exam allowed readiness for its learner';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 BEGIN
  PERFORM analytics.readiness_input(other_tenant_token,public_program,'readiness-v1');
  RAISE EXCEPTION 'strict exam allowed readiness through another tenant membership';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 ASSERT analytics.readiness_input(foreign_token,public_program,'readiness-v1') IS NOT NULL;
 RESET ROLE;
END
$test$;
ROLLBACK;

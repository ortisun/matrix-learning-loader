\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.evidence_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.evidence_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.evidence_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

-- All rows are synthetic and roll back. No laboratory runtime is involved.
DO $test$
DECLARE
 owner_token text:=current_setting('test.evidence_owner');
 other_token text:=current_setting('test.evidence_other');
 other_tenant_token text:=current_setting('test.evidence_other_tenant');
 owner_scope record;other_scope record;other_tenant_scope record;
 program_uuid uuid:=gen_random_uuid();edition uuid;second_edition uuid;question_uuid uuid;second_question_uuid uuid;
 first_wrong uuid:=gen_random_uuid();second_wrong uuid:=gen_random_uuid();
 correct_attempt uuid:=gen_random_uuid();old_attempt uuid:=gen_random_uuid();future_attempt uuid:=gen_random_uuid();
 revised_attempt uuid:=gen_random_uuid();other_version_attempt uuid:=gen_random_uuid();
 foreign_attempt uuid:=gen_random_uuid();other_tenant_attempt uuid:=gen_random_uuid();
 scenario uuid:=gen_random_uuid();first_lab uuid:=gen_random_uuid();second_lab uuid:=gen_random_uuid();
 full_lab uuid:=gen_random_uuid();new_evaluator_lab uuid:=gen_random_uuid();new_rubric_lab uuid:=gen_random_uuid();
 unsealed_lab uuid:=gen_random_uuid();old_lab uuid:=gen_random_uuid();foreign_lab uuid:=gen_random_uuid();
 exam_one uuid:=gen_random_uuid();exam_two uuid:=gen_random_uuid();exam_strict uuid:=gen_random_uuid();
 exam_open uuid:=gen_random_uuid();blueprint uuid;strict_attempt uuid;entry uuid;
 lesson_card uuid:=gen_random_uuid();mistake_card uuid:=gen_random_uuid();
 snapshot jsonb;again_snapshot jsonb;other_snapshot jsonb;row_value jsonb;fixture record;
 specification jsonb:='{"id":"qa-evidence-lab","version":1,"title":"Synthetic repeated criterion"}';
 partial_grade jsonb:='{"scenario":"qa-evidence-lab","version":1,"evaluator":"artifact-integrity/1",
  "score":0,"maximum":2,"criteria":[{"path":"shared-output","earned":0,"possible":1},
  {"path":"shared-output","earned":0,"possible":1}]}';
 wrong_result jsonb:='{"policy":"single-choice-exact/1","prompt_id":"qa-evidence-question",
  "selected_option_id":"node","correct_option_id":"role","score":0,"maximum":1,
  "feedback":{"outcome":"incorrect","message":"evidence-private-feedback-sentinel"}}';
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT other_scope FROM identity.resolve_session(other_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id=other_tenant_scope.user_id AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 ASSERT owner_scope.user_id<>other_scope.user_id;
 ASSERT has_function_privilege('web_test','analytics.learner_evidence(text,uuid,text,integer)','EXECUTE');
 ASSERT NOT has_function_privilege('exam_grader_test','analytics.learner_evidence(text,uuid,text,integer)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','analytics.owned_scopes(uuid,uuid)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','simulation.submission','SELECT');
 ASSERT NOT has_table_privilege('web_test','assessment.item_key','SELECT');
 ASSERT NOT has_table_privilege('web_test','examination.attempt_item','SELECT');

 -- A withdrawn program still owns historical evidence. Both curriculum versions
 -- use the same objective/item identifiers so omission of version changes counts.
 INSERT INTO catalog.program(program_id,name,listed,public_id)
 VALUES('qa-evidence-fixture','Synthetic evidence scope',false,program_uuid);
 INSERT INTO curriculum.inventory(program_id,version,document)
 SELECT 'qa-evidence-fixture',versions.version,jsonb_set(jsonb_set(document,'{program}',
  '"qa-evidence-fixture"'),'{version}',to_jsonb(versions.version))
 FROM curriculum.inventory CROSS JOIN unnest(ARRAY['evidence-v1','evidence-v2']) versions(version)
 WHERE program_id='cks' AND curriculum.inventory.version='1.37';
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 SELECT 'qa-evidence-fixture',version,objective_id,'qa-evidence-lesson',1,locale,
  'Synthetic evidence lesson',body,source_urls
 FROM content.lesson CROSS JOIN unnest(ARRAY['evidence-v1','evidence-v2']) versions(version)
 WHERE program_id='cks' AND curriculum_version='1.37' AND lesson_id='qa-reader' AND locale='pt-BR';
 SELECT edition_id INTO STRICT edition FROM content.lesson
 WHERE program_id='qa-evidence-fixture' AND curriculum_version='evidence-v1';
 SELECT edition_id INTO STRICT second_edition FROM content.lesson
 WHERE program_id='qa-evidence-fixture' AND curriculum_version='evidence-v2';
 INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,
  stem,options,policy,authoritative_references)
 SELECT 'qa-evidence-fixture',v.version,objective_id,'qa-evidence-question',v.revision,locale,
  'Synthetic evidence question revision '||v.revision,options,policy,authoritative_references
 FROM assessment.item_version CROSS JOIN (VALUES('evidence-v1',1),('evidence-v1',2),('evidence-v2',1)) v(version,revision)
 WHERE program_id='cks' AND curriculum_version='1.37' AND item_id='qa-practice'
  AND assessment.item_version.revision=1 AND locale='pt-BR';
 INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,
  correct_option_id,correct_feedback,incorrect_feedback)
 SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,
  'role','evidence-private-correct-feedback-sentinel','evidence-private-feedback-sentinel'
 FROM assessment.item_version WHERE program_id='qa-evidence-fixture';
 INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
 SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Synthetic evidence comparison'
 FROM assessment.item_version WHERE program_id='qa-evidence-fixture';
 SELECT item_uuid INTO STRICT question_uuid FROM assessment.item_version
 WHERE program_id='qa-evidence-fixture' AND curriculum_version='evidence-v1' AND revision=1;
 SELECT item_uuid INTO STRICT second_question_uuid FROM assessment.item_version
 WHERE program_id='qa-evidence-fixture' AND curriculum_version='evidence-v1' AND revision=2;

 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 SELECT f.id,f.tenant,f.learner,CASE WHEN f.version='evidence-v2' THEN second_edition ELSE edition END,
  'qa-evidence-fixture',f.version,'cluster-hardening-1','qa-evidence-question',f.revision,'pt-BR',
  clock_timestamp()-interval '1 minute'-make_interval(days=>f.age)
 FROM (VALUES
  (first_wrong,owner_scope.tenant_id,owner_scope.user_id,'evidence-v1',1,2),
  (second_wrong,owner_scope.tenant_id,owner_scope.user_id,'evidence-v1',1,1),
  (correct_attempt,owner_scope.tenant_id,owner_scope.user_id,'evidence-v1',1,0),
  (old_attempt,owner_scope.tenant_id,owner_scope.user_id,'evidence-v1',1,91),
  (future_attempt,owner_scope.tenant_id,owner_scope.user_id,'evidence-v1',1,-2),
  (revised_attempt,owner_scope.tenant_id,owner_scope.user_id,'evidence-v1',2,0),
  (other_version_attempt,owner_scope.tenant_id,owner_scope.user_id,'evidence-v2',1,0),
  (foreign_attempt,other_scope.tenant_id,other_scope.user_id,'evidence-v1',1,0),
  (other_tenant_attempt,other_tenant_scope.tenant_id,other_tenant_scope.user_id,'evidence-v1',1,0)
 ) f(id,tenant,learner,version,revision,age);
 INSERT INTO assessment.response(attempt_id,answer,result,responded_at)
 SELECT a.id,jsonb_build_object('choice_id',CASE WHEN a.id=correct_attempt THEN 'role' ELSE 'node' END),
  CASE WHEN a.id=correct_attempt THEN jsonb_set(jsonb_set(jsonb_set(wrong_result,
   '{selected_option_id}','"role"'),'{score}','1'),'{feedback,outcome}','"correct"') ELSE wrong_result END,
  a.started_at+interval '1 second'
 FROM assessment.attempt a WHERE a.program_id='qa-evidence-fixture';
 ASSERT NOT EXISTS(SELECT FROM workspace.mistake_entry WHERE program_id='qa-evidence-fixture');

 SET LOCAL ROLE web_test;
 -- Poison the caller's GUC scope; the token must remain authoritative.
 PERFORM set_config('learning.tenant',other_scope.tenant_id::text,true),
         set_config('learning.user',other_scope.user_id::text,true);
 snapshot:=analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',30);
 ASSERT snapshot->'practice'='{"attempts":4,"earned":1,"possible":4}'::jsonb;
 ASSERT jsonb_array_length(snapshot->'recurring')=1;
 row_value:=snapshot->'recurring'->0;
 ASSERT row_value->>'kind'='practice' AND row_value->>'id'=second_wrong::text;
 ASSERT (row_value->>'misses')::integer=2 AND (row_value->>'attempts')::integer=3,
  'retries, old events and a different revision must not inflate the exact comparator';
 ASSERT row_value->>'objective'='cluster-hardening-1';
 ASSERT row_value->'detail'='null'::jsonb AND row_value->'ordinal'='null'::jsonb;
 ASSERT snapshot::text NOT LIKE '%evidence-private-feedback-sentinel%';
 ASSERT snapshot::text NOT LIKE '%correct_option_id%';
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(snapshot->'recent') r
  WHERE r->>'id' IN(old_attempt::text,future_attempt::text));
 ASSERT analytics.learner_evidence(owner_token,program_uuid,'missing-version',30) IS NULL;
 ASSERT analytics.learner_evidence(owner_token,gen_random_uuid(),'evidence-v1',30) IS NULL;
 BEGIN
  PERFORM analytics.learner_evidence(owner_token,program_uuid,NULL,30);
  RAISE EXCEPTION 'incomplete scope filter was accepted';
 EXCEPTION WHEN invalid_parameter_value THEN NULL;END;
 BEGIN
  PERFORM analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',8);
  RAISE EXCEPTION 'unsupported evidence interval was accepted';
 EXCEPTION WHEN invalid_parameter_value THEN NULL;END;
 BEGIN
  PERFORM analytics.learner_evidence(repeat('00',32),program_uuid,'evidence-v1',30);
  RAISE EXCEPTION 'invalid session read learner evidence';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 ASSERT (analytics.learner_evidence(owner_token,program_uuid,'evidence-v2',30)->'practice'->>'attempts')::integer=1;
 other_snapshot:=analytics.learner_evidence(other_token,program_uuid,'evidence-v1',30);
 ASSERT (other_snapshot->'practice'->>'attempts')::integer=1 AND jsonb_array_length(other_snapshot->'recurring')=0;
 other_snapshot:=analytics.learner_evidence(other_tenant_token,program_uuid,'evidence-v1',30);
 ASSERT (other_snapshot->'practice'->>'attempts')::integer=1 AND jsonb_array_length(other_snapshot->'recurring')=0;
 PERFORM set_config('learning.tenant',owner_scope.tenant_id::text,true),
         set_config('learning.user',owner_scope.user_id::text,true);
 ASSERT assessment.record_response(second_wrong,'{"choice_id":"node"}',wrong_result);
 ASSERT (analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',30)->'practice')=snapshot->'practice';
 SELECT entry_id INTO STRICT entry FROM workspace.capture_mistake(owner_token,'practice',first_wrong,1)
 WHERE status='created';
 ASSERT (analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',30)->'recurring')=snapshot->'recurring',
  'saving an annotation must not change independently graded recurrence';
 RESET ROLE;

 -- Two timed exam attempts repeat one answered error. Their unanswered second
 -- ordinal is not a repeated mistake; the same item in strict mode is separate.
 FOR fixture IN SELECT * FROM (VALUES(exam_one,'timed-practice/1'),(exam_two,'timed-practice/1'),
  (exam_strict,'strict-theory-closed-book/1'),(exam_open,'timed-practice/1')) f(id,profile) LOOP
  blueprint:=gen_random_uuid();
  INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds,access_profile)
  VALUES(blueprint,'qa-evidence-fixture','evidence-v1','pt-BR','Synthetic evidence exam',600,fixture.profile);
  INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
   scoring_policy,access_profile,started_at,deadline_at)
  VALUES(fixture.id,blueprint,owner_scope.tenant_id,owner_scope.user_id,'Synthetic evidence exam','pt-BR',600,
   'fixed-single-choice-sum/1',fixture.profile,clock_timestamp()-interval '2 minutes',clock_timestamp()+interval '8 minutes');
  INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,options,
   correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
  SELECT fixture.id,n,CASE WHEN n=1 THEN question_uuid ELSE second_question_uuid END,
   'qa-evidence-question',n,'Synthetic evidence question revision '||n,
   '[{"id":"role","text":"Role"},{"id":"node","text":"Node"}]','role',
   'evidence-private-correct-feedback-sentinel','evidence-private-feedback-sentinel',
   CASE WHEN n=1 THEN 'node' END,CASE WHEN n=1 THEN 1 ELSE 0 END FROM generate_series(1,2) n;
  IF fixture.id<>exam_open THEN
   UPDATE examination.attempt SET state='submitted',submitted_at=clock_timestamp(),
    result='{"score":0,"maximum":2,"items":[
     {"ordinal":1,"stem":"Synthetic evidence question revision 1","selected":"Node","correct":"Role","earned":0,"feedback":"evidence-private-feedback-sentinel"},
     {"ordinal":2,"stem":"Synthetic evidence question revision 2","selected":null,"correct":"Role","earned":0,"feedback":null}]}'
   WHERE id=fixture.id;
  END IF;
 END LOOP;

 INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds)
 VALUES(scenario,'qa-evidence-fixture','evidence-v1','cluster-hardening-1',specification,120);
 INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at,result,cleaned_at)
 SELECT f.id,CASE WHEN f.id=foreign_lab THEN other_scope.tenant_id ELSE owner_scope.tenant_id END,
  CASE WHEN f.id=foreign_lab THEN other_scope.user_id ELSE owner_scope.user_id END,
  edition,scenario,CASE WHEN f.id=new_rubric_lab THEN jsonb_set(specification,'{version}','2') ELSE specification END,
  'completed',clock_timestamp()-interval '1 minute',
  CASE WHEN f.id=full_lab THEN jsonb_set(jsonb_set(jsonb_set(partial_grade,'{score}','2'),'{criteria,0,earned}','1'),'{criteria,1,earned}','1')
       WHEN f.id=new_evaluator_lab THEN jsonb_set(partial_grade,'{evaluator}','"artifact-integrity/2"')
       WHEN f.id=new_rubric_lab THEN jsonb_set(partial_grade,'{version}','2') ELSE partial_grade END,clock_timestamp()
 FROM unnest(ARRAY[first_lab,second_lab,full_lab,new_evaluator_lab,new_rubric_lab,unsealed_lab,old_lab,foreign_lab]) f(id);
 INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
 SELECT a.id,jsonb_build_object('format','artifact-integrity/submission-v1','scenario','qa-evidence-lab',
  'version',a.specification->'version','fingerprint',encode(digest(a.specification::text,'sha256'),'hex'),
  'artifacts',jsonb_build_array(jsonb_build_object('path','shared-output','state',
   jsonb_build_object('status','captured','sha256','evidence-private-artifact-sentinel','bytes',jsonb_build_array(41,42))))),
  clock_timestamp()-CASE WHEN a.id=old_lab THEN interval '91 days' WHEN a.id=first_lab THEN interval '2 days'
   WHEN a.id=second_lab THEN interval '1 day' ELSE interval '1 minute' END
 FROM simulation.attempt a WHERE a.scenario_id=scenario AND a.id<>unsealed_lab;

 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,question,answer,target,created_at)
 VALUES(lesson_card,owner_scope.tenant_id,owner_scope.user_id,edition,NULL,'Synthetic recall','evidence-private-card-answer',0.90,clock_timestamp()-interval '50 days'),
       (mistake_card,owner_scope.tenant_id,owner_scope.user_id,NULL,entry,'Synthetic remediation','evidence-private-card-answer',0.90,clock_timestamp());
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,stability_fast,difficulty,
  interval_days,due_at,scheduler,parameters)
 VALUES(lesson_card,1,3,clock_timestamp()-interval '45 days',0,0.90,1,1,5,44,clock_timestamp()-interval '1 day','fixture',ARRAY[0.1]::real[]),
       (mistake_card,1,1,clock_timestamp(),0,0.90,1,1,5,1,clock_timestamp()+interval '1 day','fixture',ARRAY[0.1]::real[]);

 SET LOCAL ROLE web_test;
 snapshot:=analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',30);
 ASSERT snapshot->'practice'='{"attempts":4,"earned":1,"possible":4}'::jsonb;
 ASSERT snapshot->'exam'='{"attempts":3,"earned":0,"possible":6}'::jsonb;
 ASSERT snapshot->'practical'='{"attempts":5,"earned":2,"possible":10}'::jsonb;
 ASSERT snapshot->'recall'='{"reviews":1,"again":1,"due":1}'::jsonb;
 ASSERT jsonb_array_length(snapshot->'recent')<=8 AND jsonb_array_length(snapshot->'recurring')<=8;
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(snapshot->'recent') r
  WHERE r->>'id' IN(exam_open::text,unsealed_lab::text,old_lab::text,foreign_lab::text));
 ASSERT (SELECT count(*) FROM jsonb_array_elements(snapshot->'recurring') r WHERE r->>'kind'='lab')=2,
  'duplicate paths represent separate criterion ordinals, not four failures of one criterion';
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(snapshot->'recurring') r WHERE r->>'kind'='lab'
  AND (r->>'misses'<>'2' OR r->>'attempts'<>'3' OR r->>'detail'<>'shared-output' OR r->>'ordinal' NOT IN('1','2')));
 ASSERT (SELECT count(*) FROM jsonb_array_elements(snapshot->'recurring') r WHERE r->>'kind'='exam')=1;
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(snapshot->'recurring') r WHERE r->>'kind'='exam'
  AND (r->>'misses'<>'2' OR r->>'attempts'<>'2' OR r->>'ordinal'<>'1')),
  'unanswered items and a different access profile must not merge into repeated answered errors';
 ASSERT snapshot::text NOT LIKE '%evidence-private-%';
 ASSERT snapshot::text NOT LIKE '%correct_option_id%' AND snapshot::text NOT LIKE '%"artifacts"%'
  AND snapshot::text NOT LIKE '%"bytes"%';
 again_snapshot:=analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',7);
 ASSERT again_snapshot->'recall'=snapshot->'recall';
 again_snapshot:=analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',90);
 ASSERT again_snapshot->'practice'=snapshot->'practice' AND again_snapshot->'practical'=snapshot->'practical';
 ASSERT (again_snapshot->'recall'->>'reviews')::integer=2 AND (again_snapshot->'recall'->>'due')::integer=1;
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(snapshot->'scopes') s
  WHERE s->>'program_id'=program_uuid::text AND s->>'version'='evidence-v2'),
  'scope choices include owned evidence across versions, independent of current filter';
 other_snapshot:=analytics.learner_evidence(other_tenant_token,program_uuid,'evidence-v1',30);
 ASSERT (other_snapshot->'practical'->>'attempts')::integer=0
  AND (other_snapshot->'exam'->>'attempts')::integer=0 AND (other_snapshot->'recall'->>'reviews')::integer=0;

 SELECT attempt_id INTO STRICT strict_attempt FROM examination.start_attempt(
  owner_token,'90000000-0000-4000-8000-000000000029') WHERE status='created';
 BEGIN
  PERFORM analytics.learner_evidence(owner_token,program_uuid,'evidence-v1',30);
  RAISE EXCEPTION 'strict exam allowed learner evidence';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 BEGIN
  PERFORM analytics.learner_evidence(other_tenant_token,program_uuid,'evidence-v1',30);
  RAISE EXCEPTION 'strict exam allowed evidence through another membership';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 ASSERT analytics.learner_evidence(other_token,program_uuid,'evidence-v1',30) IS NOT NULL;
 RESET ROLE;
END
$test$;
ROLLBACK;

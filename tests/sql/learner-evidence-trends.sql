\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.trends_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.trends_other', :'other_token', true) AS other_token \gset
SELECT set_config('test.trends_other_tenant', :'other_tenant_token', true) AS other_tenant_token \gset

-- All records are disposable. Fixed timestamps exercise the internal projection;
-- current timestamps exercise the authenticated route without changing its API.
DO $test$
DECLARE
 owner_token text:=current_setting('test.trends_owner');
 other_token text:=current_setting('test.trends_other');
 other_tenant_token text:=current_setting('test.trends_other_tenant');
 owner_scope record;other_scope record;other_tenant_scope record;
 as_of timestamptz:='2026-02-10 12:00:00+00';
 cutoff timestamptz:='2026-02-03 12:00:00+00';
 midpoint timestamptz:='2026-02-07 00:00:00+00';
 core_public uuid:=gen_random_uuid();overflow_public uuid:=gen_random_uuid();
 core_edition uuid;exam_item_one uuid;exam_item_two uuid;
 route_event timestamptz;
 snapshot jsonb;all_snapshot jsonb;statistics jsonb;dst_snapshot jsonb;route_snapshot jsonb;other_snapshot jsonb;
 row_value jsonb;
 attempt_id uuid;blueprint_id uuid;scenario_id uuid;lab_id uuid;card_id uuid;
 specification jsonb:='{"id":"qa-trends-lab","version":1,"title":"Trend laboratory"}';
 valid_grade jsonb;
BEGIN
 SELECT * INTO STRICT owner_scope FROM identity.resolve_session(owner_token);
 SELECT * INTO STRICT other_scope FROM identity.resolve_session(other_token);
 SELECT * INTO STRICT other_tenant_scope FROM identity.resolve_session(other_tenant_token);
 ASSERT owner_scope.user_id<>other_scope.user_id;
 ASSERT owner_scope.user_id=other_tenant_scope.user_id AND owner_scope.tenant_id<>other_tenant_scope.tenant_id;
 ASSERT has_function_privilege('web_test','analytics.learner_evidence(text,uuid,text,integer)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test',
  'analytics.evidence_projection(uuid,uuid,uuid,text,timestamptz,integer)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test',
  'analytics.evidence_trends_projection(uuid,uuid,uuid,text,timestamptz,integer)','EXECUTE');

 INSERT INTO catalog.program(program_id,name,listed,public_id) VALUES
  ('qa-trends-core','Trend core program',false,core_public),
  ('qa-trends-overflow','Trend overflow program',false,overflow_public);

 INSERT INTO curriculum.inventory(program_id,version,document) VALUES
 ('qa-trends-core','trend-v1','{"program":"qa-trends-core","version":"trend-v1","domains":[
   {"id":"trend-domain","objectives":[
    {"id":"practice-objective","competency":"Practice trend competency"},
    {"id":"exam-objective","competency":"Exam trend competency"},
    {"id":"lab-objective","competency":"Lab trend competency"}]}]}'::jsonb),
 ('qa-trends-core','trend-v2','{"program":"qa-trends-core","version":"trend-v2","domains":[
   {"id":"trend-domain","objectives":[
    {"id":"practice-objective","competency":"Revised practice competency"}]}]}'::jsonb),
 ('qa-trends-overflow','trend-v1',jsonb_build_object(
   'program','qa-trends-overflow','version','trend-v1','domains',jsonb_build_array(
    jsonb_build_object('id','overflow-domain','objectives',(
     SELECT jsonb_agg(jsonb_build_object(
      'id','overflow-'||lpad(n::text,2,'0'),'competency','Overflow competency '||n) ORDER BY n)
     FROM generate_series(1,25) n)))));

 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,
  locale,title,body,source_urls)
 SELECT 'qa-trends-core','trend-v1',objective_id,'lesson-'||objective_id,1,'pt-BR',
  'Lesson '||objective_id,'Disposable trend fixture',ARRAY['https://example.test/trends']
 FROM unnest(ARRAY['practice-objective','exam-objective','lab-objective']) objective_id;
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,
  locale,title,body,source_urls)
 VALUES('qa-trends-core','trend-v2','practice-objective','lesson-practice-objective',1,'pt-BR',
  'Revised practice lesson','Disposable trend fixture',ARRAY['https://example.test/trends']);
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,
  locale,title,body,source_urls)
 SELECT 'qa-trends-overflow','trend-v1','overflow-'||lpad(n::text,2,'0'),
  'lesson-overflow-'||lpad(n::text,2,'0'),1,'pt-BR','Overflow lesson '||n,
  'Disposable overflow fixture',ARRAY['https://example.test/trends']
 FROM generate_series(1,25) n;
 SELECT edition_id INTO STRICT core_edition FROM content.lesson
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v1'
  AND objective_id='practice-objective';

 INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,
  locale,stem,options,policy,authoritative_references)
 SELECT 'qa-trends-core','trend-v1',objective_id,item_id,1,'pt-BR',stem,
  '[{"id":"yes","text":"Yes"},{"id":"no","text":"No"}]',
  'single-choice-exact/1',ARRAY['https://example.test/trends']
 FROM (VALUES
  ('practice-objective','practice-item','Trend practice item'),
  ('exam-objective','exam-item-one','Trend exam item one'),
  ('exam-objective','exam-item-two','Trend exam item two')) item(objective_id,item_id,stem);
 INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,
  locale,stem,options,policy,authoritative_references)
 VALUES('qa-trends-core','trend-v2','practice-objective','practice-item',1,'pt-BR',
  'Revised trend practice item','[{"id":"yes","text":"Yes"},{"id":"no","text":"No"}]',
  'single-choice-exact/1',ARRAY['https://example.test/trends']);
 INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,
  locale,stem,options,policy,authoritative_references)
 SELECT 'qa-trends-overflow','trend-v1','overflow-'||lpad(n::text,2,'0'),
  'overflow-item-'||lpad(n::text,2,'0'),1,'pt-BR','Overflow item '||n,
  '[{"id":"yes","text":"Yes"},{"id":"no","text":"No"}]',
  'single-choice-exact/1',ARRAY['https://example.test/trends']
 FROM generate_series(1,25) n;
 INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,
  locale,correct_option_id,correct_feedback,incorrect_feedback)
 SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'yes',
  'Correct fixture feedback','Incorrect fixture feedback'
 FROM assessment.item_version WHERE program_id IN('qa-trends-core','qa-trends-overflow');
 INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
 SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Trend fixture approval'
 FROM assessment.item_version WHERE program_id IN('qa-trends-core','qa-trends-overflow');
 SELECT item_uuid INTO STRICT exam_item_one FROM assessment.item_version
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v1' AND item_id='exam-item-one';
 SELECT item_uuid INTO STRICT exam_item_two FROM assessment.item_version
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v1' AND item_id='exam-item-two';

 -- Exact cutoff, midpoint and as-of are included. Events one microsecond outside
 -- the rolling interval, malformed grades, another version and both foreign
 -- memberships are present so a broad scope or date predicate changes the result.
 FOR attempt_id,route_event IN
  SELECT gen_random_uuid(),happened FROM (VALUES
   (cutoff),
   (midpoint),
   (as_of),
   (cutoff-interval '1 microsecond'),
   (as_of+interval '1 microsecond'),
   ('2026-02-05 08:00:00+00'::timestamptz)) event(happened)
 LOOP
  INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
   objective_id,item_id,revision,locale,started_at)
  VALUES(attempt_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,'qa-trends-core','trend-v1',
   'practice-objective','practice-item',1,'pt-BR',route_event-interval '1 second');
  INSERT INTO assessment.response(attempt_id,answer,result,responded_at)
  VALUES(attempt_id,'{"choice_id":"yes"}',
   CASE route_event
    WHEN cutoff THEN '{"score":1,"maximum":2}'::jsonb
    WHEN midpoint THEN '{"score":2,"maximum":3}'::jsonb
    WHEN as_of THEN '{"score":3,"maximum":4}'::jsonb
    WHEN '2026-02-05 08:00:00+00'::timestamptz THEN '{"score":"1","maximum":2}'::jsonb
    ELSE '{"score":9,"maximum":10}'::jsonb END,
   route_event);
 END LOOP;

 -- Same public program and objective in another version must not enter trend-v1.
 SELECT edition_id INTO STRICT core_edition FROM content.lesson
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v2';
 attempt_id:=gen_random_uuid();
 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 VALUES(attempt_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,'qa-trends-core','trend-v2',
  'practice-objective','practice-item',1,'pt-BR','2026-02-09 12:00:00+00');
 INSERT INTO assessment.response VALUES(attempt_id,'{"choice_id":"yes"}',
  '{"score":20,"maximum":20}','2026-02-09 12:00:00+00');

 SELECT edition_id INTO STRICT core_edition FROM content.lesson
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v1'
  AND objective_id='practice-objective';
 FOR row_value IN SELECT jsonb_build_object('tenant',tenant_id,'learner',learner_id,'earned',earned)
  FROM (VALUES
   (other_scope.tenant_id,other_scope.user_id,7),
   (other_tenant_scope.tenant_id,other_tenant_scope.user_id,8)) foreign_row(tenant_id,learner_id,earned)
 LOOP
  attempt_id:=gen_random_uuid();
  INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
   objective_id,item_id,revision,locale,started_at)
  VALUES(attempt_id,(row_value->>'tenant')::uuid,(row_value->>'learner')::uuid,core_edition,
   'qa-trends-core','trend-v1','practice-objective','practice-item',1,'pt-BR',
   '2026-02-08 12:00:00+00');
  INSERT INTO assessment.response VALUES(attempt_id,'{"choice_id":"yes"}',
   jsonb_build_object('score',(row_value->>'earned')::integer,'maximum',10),'2026-02-08 12:00:00+00');
 END LOOP;

 -- Twenty-five distinct overflow objectives prove total is calculated before
 -- the response cap while the core filter remains an exact three-row scope.
 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 SELECT gen_random_uuid(),owner_scope.tenant_id,owner_scope.user_id,l.edition_id,
  'qa-trends-overflow','trend-v1',l.objective_id,
  replace(l.objective_id,'overflow-','overflow-item-'),1,'pt-BR','2026-02-09 10:59:59+00'
 FROM content.lesson l WHERE l.program_id='qa-trends-overflow';
 INSERT INTO assessment.response(attempt_id,answer,result,responded_at)
 SELECT a.id,'{"choice_id":"yes"}','{"score":1,"maximum":1}','2026-02-09 11:00:00+00'
 FROM assessment.attempt a WHERE a.program_id='qa-trends-overflow';

 -- Objective normalization uses answered, pinned items rather than the aggregate
 -- attempt maximum. Daily totals still reconcile to one aggregate per submission.
 FOR route_event IN SELECT unnest(ARRAY[midpoint-interval '1 second',midpoint]) LOOP
  blueprint_id:=gen_random_uuid();attempt_id:=gen_random_uuid();
  INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds)
  VALUES(blueprint_id,'qa-trends-core','trend-v1','pt-BR','Trend exam',600);
  INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
   scoring_policy,access_profile,started_at,deadline_at,state,result,submitted_at)
  VALUES(attempt_id,blueprint_id,owner_scope.tenant_id,owner_scope.user_id,'Trend exam','pt-BR',600,
   'fixed-single-choice-sum/1','timed-practice/1',route_event-interval '2 minutes',
   route_event+interval '8 minutes','submitted',
   CASE WHEN route_event<midpoint THEN
    '{"score":1,"maximum":2,"items":[
      {"ordinal":1,"stem":"Trend exam item one","selected":"Yes","correct":"Yes","earned":1,"feedback":"ok"},
      {"ordinal":2,"stem":"Trend exam item two","selected":null,"correct":"Yes","earned":0,"feedback":null}]}'::jsonb
   ELSE
    '{"score":1,"maximum":2,"items":[
      {"ordinal":1,"stem":"Trend exam item one","selected":"Yes","correct":"Yes","earned":1,"feedback":"ok"},
      {"ordinal":2,"stem":"Trend exam item two","selected":"No","correct":"Yes","earned":0,"feedback":"no"}]}'::jsonb
   END,route_event);
  INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,
   options,correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
  VALUES
   (attempt_id,1,exam_item_one,'exam-item-one',1,'Trend exam item one',
    '[{"id":"yes","text":"Yes"},{"id":"no","text":"No"}]','yes','ok','no','yes',1),
   (attempt_id,2,exam_item_two,'exam-item-two',1,'Trend exam item two',
    '[{"id":"yes","text":"Yes"},{"id":"no","text":"No"}]','yes','ok','no',
    CASE WHEN route_event<midpoint THEN NULL ELSE 'no' END,
    CASE WHEN route_event<midpoint THEN 0 ELSE 1 END);
 END LOOP;
 -- This submission is aggregate-compatible for daily totals but invalid for
 -- objective attribution because it has no matching pinned result items.
 blueprint_id:=gen_random_uuid();attempt_id:=gen_random_uuid();
 INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds)
 VALUES(blueprint_id,'qa-trends-core','trend-v1','pt-BR','Malformed trend exam',600);
 INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
  scoring_policy,access_profile,started_at,deadline_at,state,result,submitted_at)
 VALUES(attempt_id,blueprint_id,owner_scope.tenant_id,owner_scope.user_id,'Malformed trend exam','pt-BR',600,
  'fixed-single-choice-sum/1','timed-practice/1','2026-02-09 09:00:00+00','2026-02-09 09:10:00+00',
  'submitted','{"score":2,"maximum":2,"items":[]}','2026-02-09 09:05:00+00');

 -- Practical timestamps come from the immutable seal. created_at/expires_at are
 -- intentionally unrelated. A fingerprint mismatch remains in aggregate daily
 -- totals but is excluded from the stricter objective attribution.
 SELECT edition_id INTO STRICT core_edition FROM content.lesson
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v1' AND objective_id='lab-objective';
 scenario_id:=gen_random_uuid();
 INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds)
 VALUES(scenario_id,'qa-trends-core','trend-v1','lab-objective',specification,120);
 FOR route_event IN SELECT unnest(ARRAY['2026-02-04 14:00:00+00'::timestamptz,as_of]) LOOP
  lab_id:=gen_random_uuid();
  valid_grade:=jsonb_build_object('scenario','qa-trends-lab','version',1,'evaluator','trend-evaluator/1',
   'score',CASE WHEN route_event=as_of THEN 3 ELSE 2 END,'maximum',5,'criteria',jsonb_build_array(
    jsonb_build_object('path','trend-output','earned',CASE WHEN route_event=as_of THEN 3 ELSE 2 END,'possible',5)));
  INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,
   created_at,expires_at,result,cleaned_at)
  VALUES(lab_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,scenario_id,specification,'completed',
   '2025-01-01 00:00:00+00','2025-01-01 00:02:00+00',valid_grade,'2025-01-01 00:03:00+00');
  INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
  VALUES(lab_id,jsonb_build_object('scenario','qa-trends-lab','version',1,
   'fingerprint',encode(digest(specification::text,'sha256'),'hex')),route_event);
 END LOOP;
 lab_id:=gen_random_uuid();
 valid_grade:='{"scenario":"qa-trends-lab","version":1,"evaluator":"trend-evaluator/1",
  "score":5,"maximum":5,"criteria":[{"path":"trend-output","earned":5,"possible":5}]}'::jsonb;
 INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,
  expires_at,result,cleaned_at)
 VALUES(lab_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,scenario_id,specification,
  'completed','2026-02-09 10:00:00+00',valid_grade,'2026-02-09 10:01:00+00');
 INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
 VALUES(lab_id,'{"scenario":"qa-trends-lab","version":1,
  "fingerprint":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"}',
  '2026-02-09 09:30:00+00');

 -- Review days are projected in UTC and include zero-filled days around them.
 SELECT edition_id INTO STRICT core_edition FROM content.lesson
 WHERE program_id='qa-trends-core' AND curriculum_version='trend-v1'
  AND objective_id='practice-objective';
 card_id:=gen_random_uuid();
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
 VALUES(card_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,
  'Trend review','Disposable answer',0.9,'2026-02-01 00:00:00+00');
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,stability,
  stability_fast,difficulty,interval_days,due_at,scheduler,parameters) VALUES
 (card_id,1,1,'2026-02-05 08:00:00+00',0,0.9,1,1,5,1,'2026-02-06 08:00:00+00','fixture',ARRAY[0.1]::real[]),
 (card_id,2,3,midpoint,2,0.9,2,2,5,2,'2026-02-09 00:00:00+00','fixture',ARRAY[0.1]::real[]);

 -- The New York fall transition contains a 25-hour local day. A one-day
 -- window is nevertheless exactly 24 hours and its dates are always UTC.
 attempt_id:=gen_random_uuid();
 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 VALUES(attempt_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,'qa-trends-core','trend-v1',
  'practice-objective','practice-item',1,'pt-BR','2026-11-01 04:29:59+00');
 INSERT INTO assessment.response VALUES(attempt_id,'{"choice_id":"yes"}',
  '{"score":6,"maximum":10}','2026-11-01 04:30:00+00');
 PERFORM set_config('TimeZone','America/New_York',true);
 SELECT analytics.evidence_projection(owner_scope.tenant_id,owner_scope.user_id,
  core_public,'trend-v1','2026-11-02 04:30:00+00',1) INTO STRICT dst_snapshot;
 ASSERT dst_snapshot->'practice'='{"attempts":1,"earned":6,"possible":10}'::jsonb;
 ASSERT jsonb_array_length(dst_snapshot->'daily')=2;
 ASSERT dst_snapshot->'daily'->0->>'date'='2026-11-01'
  AND dst_snapshot->'daily'->0->'practice'='{"attempts":1,"earned":6,"possible":10}'::jsonb;
 ASSERT dst_snapshot->'daily'->1->>'date'='2026-11-02';
 PERFORM set_config('TimeZone','UTC',true);

 SELECT analytics.evidence_projection(owner_scope.tenant_id,owner_scope.user_id,
  core_public,'trend-v1',as_of,7) INTO STRICT snapshot;
 ASSERT jsonb_array_length(snapshot->'daily')=8;
 ASSERT snapshot->'daily'=jsonb_build_array(
  jsonb_build_object('date','2026-02-03','practice',jsonb_build_object('attempts',1,'earned',1,'possible',2),
   'exam',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'practical',jsonb_build_object('attempts',0,'earned',0,'possible',0),'reviews',0,'again',0),
  jsonb_build_object('date','2026-02-04','practice',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'exam',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'practical',jsonb_build_object('attempts',1,'earned',2,'possible',5),'reviews',0,'again',0),
  jsonb_build_object('date','2026-02-05','practice',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'exam',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'practical',jsonb_build_object('attempts',0,'earned',0,'possible',0),'reviews',1,'again',1),
  jsonb_build_object('date','2026-02-06','practice',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'exam',jsonb_build_object('attempts',1,'earned',1,'possible',2),
   'practical',jsonb_build_object('attempts',0,'earned',0,'possible',0),'reviews',0,'again',0),
  jsonb_build_object('date','2026-02-07','practice',jsonb_build_object('attempts',1,'earned',2,'possible',3),
   'exam',jsonb_build_object('attempts',1,'earned',1,'possible',2),
   'practical',jsonb_build_object('attempts',0,'earned',0,'possible',0),'reviews',1,'again',0),
  jsonb_build_object('date','2026-02-08','practice',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'exam',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'practical',jsonb_build_object('attempts',0,'earned',0,'possible',0),'reviews',0,'again',0),
  jsonb_build_object('date','2026-02-09','practice',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'exam',jsonb_build_object('attempts',1,'earned',2,'possible',2),
   'practical',jsonb_build_object('attempts',1,'earned',5,'possible',5),'reviews',0,'again',0),
  jsonb_build_object('date','2026-02-10','practice',jsonb_build_object('attempts',1,'earned',3,'possible',4),
   'exam',jsonb_build_object('attempts',0,'earned',0,'possible',0),
   'practical',jsonb_build_object('attempts',1,'earned',3,'possible',5),'reviews',0,'again',0));

 ASSERT (SELECT jsonb_build_object(
   'attempts',sum((value->'practice'->>'attempts')::integer),
   'earned',sum((value->'practice'->>'earned')::integer),
   'possible',sum((value->'practice'->>'possible')::integer))
  FROM jsonb_array_elements(snapshot->'daily') entry(value))=snapshot->'practice';
 ASSERT (SELECT jsonb_build_object(
   'attempts',sum((value->'exam'->>'attempts')::integer),
   'earned',sum((value->'exam'->>'earned')::integer),
   'possible',sum((value->'exam'->>'possible')::integer))
  FROM jsonb_array_elements(snapshot->'daily') entry(value))=snapshot->'exam';
 ASSERT (SELECT jsonb_build_object(
   'attempts',sum((value->'practical'->>'attempts')::integer),
   'earned',sum((value->'practical'->>'earned')::integer),
   'possible',sum((value->'practical'->>'possible')::integer))
  FROM jsonb_array_elements(snapshot->'daily') entry(value))=snapshot->'practical';
 ASSERT (SELECT sum((value->>'reviews')::integer) FROM jsonb_array_elements(snapshot->'daily') entry(value))
  =(snapshot->'recall'->>'reviews')::integer;
 ASSERT (SELECT sum((value->>'again')::integer) FROM jsonb_array_elements(snapshot->'daily') entry(value))
  =(snapshot->'recall'->>'again')::integer;

 ASSERT snapshot->'objectives'->>'total'='3';
 ASSERT jsonb_array_length(snapshot->'objectives'->'rows')=3;
 SELECT value INTO STRICT row_value FROM jsonb_array_elements(snapshot->'objectives'->'rows') entry(value)
 WHERE value->>'objective_id'='practice-objective' AND value->>'kind'='practice';
 ASSERT row_value->>'program_id'=core_public::text AND row_value->>'version'='trend-v1'
  AND row_value->>'program_title'='Trend core program'
  AND row_value->>'objective_title'='Practice trend competency';
 ASSERT row_value->'earlier'='{"attempts":1,"earned":1,"possible":2}'::jsonb;
 ASSERT row_value->'recent'='{"attempts":2,"earned":5,"possible":7}'::jsonb;
 SELECT value INTO STRICT row_value FROM jsonb_array_elements(snapshot->'objectives'->'rows') entry(value)
 WHERE value->>'objective_id'='exam-objective' AND value->>'kind'='exam';
 ASSERT row_value->'earlier'='{"attempts":1,"earned":1,"possible":1}'::jsonb;
 ASSERT row_value->'recent'='{"attempts":2,"earned":1,"possible":2}'::jsonb;
 SELECT value INTO STRICT row_value FROM jsonb_array_elements(snapshot->'objectives'->'rows') entry(value)
 WHERE value->>'objective_id'='lab-objective' AND value->>'kind'='lab';
 ASSERT row_value->'earlier'='{"attempts":1,"earned":2,"possible":5}'::jsonb;
 ASSERT row_value->'recent'='{"attempts":1,"earned":3,"possible":5}'::jsonb;

 SELECT analytics.evidence_projection(owner_scope.tenant_id,owner_scope.user_id,
  NULL,NULL,as_of,7) INTO STRICT all_snapshot;
 ASSERT all_snapshot->'objectives'->>'total'='29';
 ASSERT jsonb_array_length(all_snapshot->'objectives'->'rows')=24;
 ASSERT NOT EXISTS(SELECT FROM jsonb_array_elements(snapshot->'objectives'->'rows') entry(value)
  WHERE value->>'program_id'<>core_public::text OR value->>'version'<>'trend-v1');

 -- Statistics read the same graded events: every objective result of the
 -- period is one task, and every task belongs to its curriculum domain.
 statistics:=analytics.statistics_projection(owner_scope.tenant_id,owner_scope.user_id,
  core_public,'trend-v1',as_of,7,'en-US');
 ASSERT (statistics->'tasks'->'current'->>'solved')::integer=(
  SELECT sum((value->'earlier'->>'attempts')::integer+(value->'recent'->>'attempts')::integer)
  FROM jsonb_array_elements(snapshot->'objectives'->'rows') entry(value)),
  'statistics count the objective results of the period';
 ASSERT (statistics->'exams'->>'theory')::integer=(snapshot->'exam'->>'attempts')::integer;
 ASSERT (SELECT sum((value->>'tasks')::integer) FROM jsonb_array_elements(statistics->'domains') entry(value))
  <=(statistics->'tasks'->'current'->>'solved')::integer;
 ASSERT jsonb_array_length(statistics->'weeks')=4 AND jsonb_array_length(statistics->'reviews'->'forecast')=14;
 ASSERT has_function_privilege('web_test','analytics.learner_statistics(text,uuid,text,integer,text)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test',
  'analytics.statistics_projection(uuid,uuid,uuid,text,timestamptz,integer,text)','EXECUTE');
 BEGIN
  PERFORM analytics.learner_statistics(owner_token,core_public,'trend-v1',14,'en-US');
  RAISE EXCEPTION 'an unsupported window was accepted';
 EXCEPTION WHEN invalid_parameter_value THEN NULL;
 END;

 -- The public path must use the verified session rather than poisoned caller
 -- settings. Current events are inserted after fixed assertions so they cannot
 -- influence the deterministic internal projection.
 route_event:=clock_timestamp();attempt_id:=gen_random_uuid();
 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 VALUES(attempt_id,owner_scope.tenant_id,owner_scope.user_id,core_edition,'qa-trends-core','trend-v1',
  'practice-objective','practice-item',1,'pt-BR',route_event-interval '1 second');
 INSERT INTO assessment.response VALUES(attempt_id,'{"choice_id":"yes"}',
  '{"score":4,"maximum":5}',route_event);
 attempt_id:=gen_random_uuid();
 INSERT INTO assessment.attempt(id,tenant_id,learner_id,edition_id,program_id,curriculum_version,
  objective_id,item_id,revision,locale,started_at)
 VALUES(attempt_id,other_tenant_scope.tenant_id,other_tenant_scope.user_id,core_edition,
  'qa-trends-core','trend-v1','practice-objective','practice-item',1,'pt-BR',route_event-interval '1 second');
 INSERT INTO assessment.response VALUES(attempt_id,'{"choice_id":"yes"}',
  '{"score":9,"maximum":9}',route_event);

 SET LOCAL ROLE web_test;
 PERFORM set_config('learning.tenant',other_scope.tenant_id::text,true),
         set_config('learning.user',other_scope.user_id::text,true);
 route_snapshot:=analytics.learner_evidence(owner_token,core_public,'trend-v1',7);
 ASSERT (SELECT sum((value->'practice'->>'attempts')::integer)
  FROM jsonb_array_elements(route_snapshot->'daily') entry(value))=1;
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(route_snapshot->'daily') entry(value)
  WHERE value->>'date'=to_char(route_event AT TIME ZONE 'UTC','YYYY-MM-DD')
   AND value->'practice'='{"attempts":1,"earned":4,"possible":5}'::jsonb);
 ASSERT route_snapshot->'objectives'->>'total'='1';

 other_snapshot:=analytics.learner_evidence(other_tenant_token,core_public,'trend-v1',7);
 ASSERT (SELECT sum((value->'practice'->>'attempts')::integer)
  FROM jsonb_array_elements(other_snapshot->'daily') entry(value))=1;
 ASSERT EXISTS(SELECT FROM jsonb_array_elements(other_snapshot->'daily') entry(value)
  WHERE value->'practice'='{"attempts":1,"earned":9,"possible":9}'::jsonb);
 ASSERT other_snapshot->'objectives'->>'total'='1';
 RESET ROLE;
END
$test$;
ROLLBACK;

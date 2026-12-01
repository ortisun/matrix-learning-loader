\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.calibration_token', :'calibration_token', true) AS calibration_token \gset
SELECT set_config('test.calibration_other_token', :'calibration_other_token', true) AS calibration_other_token \gset

-- This fixture owns its identities and learning records. It rolls back during
-- verification; defining keep_calibration_fixture keeps two dedicated learners
-- available for local browser checks without changing any existing learner.
DO $test$
DECLARE
 calibration_token text:=current_setting('test.calibration_token');
 calibration_other_token text:=current_setting('test.calibration_other_token');
 owner_tenant uuid:=gen_random_uuid();owner_user uuid:=gen_random_uuid();
 other_tenant uuid:=gen_random_uuid();other_user uuid:=gen_random_uuid();
 program_public uuid:=gen_random_uuid();edition uuid;card uuid;
 fixture_as_of timestamptz:=date_trunc('second',clock_timestamp());
 main_parameters real[]:=pg_catalog.array_fill(0.1::real,ARRAY[34]);
 isolated_parameters real[]:=pg_catalog.array_fill(0.2::real,ARRAY[34]);
 invalid_parameters real[]:=ARRAY['NaN'::real]||pg_catalog.array_fill(0.4::real,ARRAY[33]);
 revision_parameters real[];revision_hashes text[]:=ARRAY[]::text[];returned_hashes text[];
 main_hash text;isolated_hash text;
 snapshot jsonb;route_snapshot jsonb;other_snapshot jsonb;cap_snapshot jsonb;
 cohort jsonb;isolated_cohort jsonb;band jsonb;
 card_number integer;prediction real;squared_error_ppm2 numeric;
BEGIN
 ASSERT calibration_token~'^[0-9A-Fa-f]{64}$'
  AND calibration_other_token~'^[0-9A-Fa-f]{64}$'
  AND calibration_token<>calibration_other_token,
  'calibration session tokens must be distinct 64-character hexadecimal strings';

 INSERT INTO identity.membership(tenant_id,user_id) VALUES
  (owner_tenant,owner_user),(other_tenant,other_user);
 INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
  (public.digest(calibration_token,'sha256'),owner_tenant,owner_user,fixture_as_of+interval '7 days'),
  (public.digest(calibration_other_token,'sha256'),other_tenant,other_user,fixture_as_of+interval '7 days');

 INSERT INTO catalog.program(program_id,name,listed,public_id)
 VALUES('zz-recall-calibration','Recall calibration fixture',false,program_public);
 INSERT INTO curriculum.inventory(program_id,version,document) VALUES(
  'zz-recall-calibration','calibration-v1',
  '{"program":"zz-recall-calibration","version":"calibration-v1","domains":[
    {"id":"calibration","objectives":[
      {"id":"forecast-quality","competency":"Recall forecast quality"}]}]}'::jsonb);
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,
  locale,title,body,source_urls)
 VALUES('zz-recall-calibration','calibration-v1','forecast-quality','calibration-cards',1,
  'en-US','Recall calibration cards','Disposable recall calibration fixture.',
  ARRAY['https://example.invalid/recall-calibration']);
 SELECT edition_id INTO STRICT edition FROM content.lesson
 WHERE program_id='zz-recall-calibration' AND curriculum_version='calibration-v1';

 -- Ten cards contribute three comparable forecasts apiece. Each eligible row
 -- has a preceding review and at least one elapsed day. The first five cards
 -- forecast 0.6 and the remainder forecast 0.8; all use Good, Good, Again.
 FOR card_number IN 1..10 LOOP
  card:=gen_random_uuid();
  prediction:=CASE WHEN card_number<=5 THEN 0.6::real ELSE 0.8::real END;
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
  VALUES(card,owner_tenant,owner_user,edition,'Calibration card '||card_number,
   'Synthetic answer '||card_number,0.9,fixture_as_of-interval '8 days');
  INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,
   predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
  VALUES
   (card,1,3,fixture_as_of-interval '7 days',0,0.9,NULL,1,1,5,1,
    fixture_as_of-interval '6 days','fsrs-rs/7.0.0',main_parameters),
   (card,2,3,fixture_as_of-interval '6 days',1,0.9,prediction,2,2,5,1,
    fixture_as_of-interval '5 days','fsrs-rs/7.0.0',main_parameters),
   (card,3,3,fixture_as_of-interval '4 days',2,0.9,prediction,3,3,5,1,
    fixture_as_of-interval '3 days','fsrs-rs/7.0.0',main_parameters),
   (card,4,1,fixture_as_of-interval '2 days',2,0.9,prediction,1,1,6,1,
    fixture_as_of-interval '1 day','fsrs-rs/7.0.0',main_parameters);
 END LOOP;

 -- A newer, independently parameterized forecast must remain its own cohort.
 card:=gen_random_uuid();
 INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
 VALUES(card,owner_tenant,owner_user,edition,'Perfect forecast cohort','Synthetic answer',0.9,
  fixture_as_of-interval '2 days');
 INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,
  predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
 VALUES
  (card,1,3,fixture_as_of-interval '2 days',0,0.9,NULL,1,1,5,1,
   fixture_as_of-interval '1 day','fsrs-rs/7.0.0',isolated_parameters),
  (card,2,3,fixture_as_of-interval '1 hour',1,0.9,1,2,2,5,1,
   fixture_as_of+interval '23 hours','fsrs-rs/7.0.0',isolated_parameters);

 -- These sequence-two rows resemble legacy or tampered records. None may enter
 -- a cohort even though it has a preceding row and otherwise falls in-window.
 -- The fifth claims one elapsed day after only 18 hours, so the canonical
 -- memory.elapsed_days result disagrees with its stored counter.
 FOR card_number IN 1..5 LOOP
  card:=gen_random_uuid();
  INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
  VALUES(card,owner_tenant,owner_user,edition,'Rejected calibration row '||card_number,
   'Synthetic answer',0.9,fixture_as_of-interval '3 days');
  INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,
   predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
  VALUES(card,1,3,
   CASE WHEN card_number=5 THEN fixture_as_of-interval '30 hours'
        ELSE fixture_as_of-interval '3 days' END,
   0,0.9,NULL,1,1,5,1,
   CASE WHEN card_number=5 THEN fixture_as_of-interval '29 hours'
        ELSE fixture_as_of-interval '2 days' END,
   'fsrs-rs/7.0.0',main_parameters);
  INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,
   predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
  VALUES(card,2,3,
   CASE WHEN card_number=5 THEN fixture_as_of-interval '12 hours'
        ELSE fixture_as_of-interval '1 day' END,
   CASE WHEN card_number=5 THEN 1 ELSE 2 END,0.9,
   CASE card_number WHEN 1 THEN NULL WHEN 2 THEN 'NaN'::real ELSE 0.7::real END,
   2,2,5,1,fixture_as_of,
   CASE WHEN card_number=4 THEN 'fsrs-rs/7.0' ELSE 'fsrs-rs/7.0.0' END,
   CASE WHEN card_number=3 THEN invalid_parameters ELSE main_parameters END);
 END LOOP;

 main_hash:=pg_catalog.encode(public.digest(pg_catalog.array_send(main_parameters),'sha256'),'hex');
 isolated_hash:=pg_catalog.encode(public.digest(pg_catalog.array_send(isolated_parameters),'sha256'),'hex');

 ASSERT has_function_privilege('web_test',
  'analytics.learner_evidence(text,uuid,text,integer)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test',
  'analytics.recall_calibration_projection(uuid,uuid,uuid,text,timestamptz,integer)','EXECUTE'),
  'the raw calibration helper must not be granted to the web role';

 SELECT analytics.recall_calibration_projection(owner_tenant,owner_user,program_public,
  'calibration-v1',fixture_as_of,30) INTO STRICT snapshot;
 ASSERT snapshot->>'total_reviews'='31' AND snapshot->>'total_cohorts'='2';
 ASSERT jsonb_array_length(snapshot->'cohorts')=2;
 ASSERT snapshot::text NOT LIKE '%brier%' AND snapshot::text NOT LIKE '%score%',
  'PostgreSQL must expose sufficient statistics, not a computed numeric score';

 SELECT value INTO STRICT cohort FROM jsonb_array_elements(snapshot->'cohorts') value
 WHERE value->>'parameters_sha256'=main_hash;
 ASSERT cohort->>'scheduler'='fsrs-rs/7.0.0'
  AND cohort->>'reviews'='30' AND cohort->>'cards'='10';
 ASSERT jsonb_array_length(cohort->'bands')=2;
 SELECT value INTO STRICT band FROM jsonb_array_elements(cohort->'bands') value
 WHERE value->>'decile'='6';
 ASSERT band='{"decile":6,"reviews":15,"cards":5,"recalled":10,
  "prediction_sum_ppm":9000000,"prediction_square_sum_ppm2":5400000000000,
  "recalled_prediction_sum_ppm":6000000}'::jsonb;
 SELECT value INTO STRICT band FROM jsonb_array_elements(cohort->'bands') value
 WHERE value->>'decile'='8';
 ASSERT band='{"decile":8,"reviews":15,"cards":5,"recalled":10,
  "prediction_sum_ppm":12000000,"prediction_square_sum_ppm2":9600000000000,
  "recalled_prediction_sum_ppm":8000000}'::jsonb;
 ASSERT (SELECT sum((value->>'prediction_sum_ppm')::numeric)
  FROM jsonb_array_elements(cohort->'bands') value)/30000000=0.7,
  'mean predicted recall must be 0.7';
 ASSERT (SELECT sum((value->>'recalled')::integer)
  FROM jsonb_array_elements(cohort->'bands') value)=20,
  'twenty of thirty comparable reviews must be recalled';
 SELECT sum((value->>'recalled')::numeric*1000000000000
   -2*(value->>'recalled_prediction_sum_ppm')::numeric*1000000
   +(value->>'prediction_square_sum_ppm2')::numeric)
 INTO STRICT squared_error_ppm2 FROM jsonb_array_elements(cohort->'bands') value;
 ASSERT squared_error_ppm2=7000000000000
  AND squared_error_ppm2/1000000000000/30=7::numeric/30,
  'the exact Brier numerator must be 7 for N=30';

 -- The independently parameterized singleton is newest, in band 9, and does
 -- not merge with the main cohort even though its scheduler version is equal.
 ASSERT snapshot->'cohorts'->0->>'parameters_sha256'=isolated_hash;
 isolated_cohort:=snapshot->'cohorts'->0;
 ASSERT isolated_cohort->>'scheduler'='fsrs-rs/7.0.0'
  AND isolated_cohort->>'reviews'='1' AND isolated_cohort->>'cards'='1';
 ASSERT isolated_cohort->'bands'='[{"decile":9,"reviews":1,"cards":1,"recalled":1,
  "prediction_sum_ppm":1000000,"prediction_square_sum_ppm2":1000000000000,
  "recalled_prediction_sum_ppm":1000000}]'::jsonb;

 -- Exercise the four-cohort response cap without changing the fixture that can
 -- be committed for browser checks. This nested block is a subtransaction: its
 -- sentinel exception rolls back five temporary model revisions after every
 -- assertion has run, while an assertion failure retains its distinct SQLSTATE.
 BEGIN
  FOR card_number IN 1..5 LOOP
   revision_parameters:=pg_catalog.array_fill(
    (0.4+card_number::numeric/100)::real,ARRAY[34]);
   revision_hashes:=revision_hashes||pg_catalog.encode(public.digest(
    pg_catalog.array_send(revision_parameters),'sha256'),'hex');
   card:=gen_random_uuid();
   INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target,created_at)
   VALUES(card,owner_tenant,owner_user,edition,'Temporary model revision '||card_number,
    'Synthetic answer',0.9,fixture_as_of-interval '3 days');
   INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,
    predicted_recall,stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
   VALUES
    (card,1,3,fixture_as_of-interval '2 days',0,0.9,NULL,1,1,5,1,
     fixture_as_of-interval '1 day','fsrs-rs/7.0.0',revision_parameters),
    (card,2,3,fixture_as_of-make_interval(mins=>60-card_number*10),1,0.9,
     (0.5+card_number::numeric/20)::real,2,2,5,1,fixture_as_of+interval '1 day',
     'fsrs-rs/7.0.0',revision_parameters);
  END LOOP;

  SELECT analytics.recall_calibration_projection(owner_tenant,owner_user,program_public,
   'calibration-v1',fixture_as_of,30) INTO STRICT cap_snapshot;
  ASSERT cap_snapshot->>'total_reviews'='36' AND cap_snapshot->>'total_cohorts'='7',
   'uncapped totals must include all five temporary model revisions';
  ASSERT jsonb_array_length(cap_snapshot->'cohorts')=4,
   'only four newest cohorts may be returned';
  SELECT pg_catalog.array_agg(value->>'parameters_sha256' ORDER BY ordinality)
  INTO STRICT returned_hashes
  FROM jsonb_array_elements(cap_snapshot->'cohorts') WITH ORDINALITY row(value,ordinality);
  ASSERT returned_hashes=ARRAY[
   revision_hashes[5],revision_hashes[4],revision_hashes[3],revision_hashes[2]],
   'the returned cohorts must be the newest four in descending capture order';

  RAISE EXCEPTION 'rollback temporary calibration revisions';
 EXCEPTION WHEN raise_exception THEN
  IF SQLERRM<>'rollback temporary calibration revisions' THEN RAISE;END IF;
 END;
 SELECT analytics.recall_calibration_projection(owner_tenant,owner_user,program_public,
  'calibration-v1',fixture_as_of,30) INTO STRICT cap_snapshot;
 ASSERT cap_snapshot=snapshot,
  'the cohort-cap test must leave the committable browser fixture unchanged';

 SELECT analytics.recall_calibration_projection(other_tenant,other_user,program_public,
  'calibration-v1',fixture_as_of,30) INTO STRICT other_snapshot;
 ASSERT other_snapshot='{"total_reviews":0,"total_cohorts":0,"cohorts":[]}'::jsonb;

 SET LOCAL ROLE web_test;
 PERFORM set_config('learning.tenant',other_tenant::text,true),
         set_config('learning.user',other_user::text,true);
 route_snapshot:=analytics.learner_evidence(calibration_token,program_public,'calibration-v1',30);
 ASSERT route_snapshot->'recall_calibration_input'=snapshot;
 ASSERT route_snapshot->'recall_calibration_input'->>'total_reviews'='31';
 ASSERT analytics.learner_evidence(calibration_token,gen_random_uuid(),'calibration-v1',30) IS NULL;
 ASSERT analytics.learner_evidence(calibration_other_token,program_public,'calibration-v1',30) IS NULL,
  'a foreign membership must not acquire the owner calibration scope';
 RESET ROLE;
END
$test$;

\if :{?keep_calibration_fixture}
COMMIT;
\else
ROLLBACK;
\endif

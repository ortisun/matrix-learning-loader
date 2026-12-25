\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.pe_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.pe_foreign', :'foreign_token', true) AS foreign_token \gset

-- Private publication fixtures use the already approved and terminal-allowlisted
-- defensive integrity scenario supplied by the disposable harness.
DO $test$
DECLARE
  source simulation.scenario%ROWTYPE;
  main_edition uuid; stale_edition uuid; wrong_edition uuid; wrong_objective text;
  mutated_scenario uuid:=gen_random_uuid();
  unapproved_scenario uuid:=gen_random_uuid();
  no_terminal_scenario uuid:=gen_random_uuid();
  rejected boolean;
BEGIN
  SELECT s.* INTO STRICT source FROM simulation.scenario s
  WHERE s.approved AND s.specification->>'id'='qa-integrity';
  ASSERT EXISTS(SELECT FROM simulation.terminal_profile p
    WHERE p.scenario_fingerprint=digest(source.specification::text,'sha256'));
  SELECT objective.objective_id INTO STRICT wrong_objective
  FROM curriculum.objective objective
  WHERE objective.program_id=source.program_id AND objective.version=source.curriculum_version
    AND objective.objective_id<>source.objective_id
  ORDER BY objective.objective_id LIMIT 1;

  INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,
    revision,locale,title,body,source_urls) VALUES
   (source.program_id,source.curriculum_version,source.objective_id,'qa-pe-main',1,'pt-BR',
    'Practical examination fixture','Private fixture.',ARRAY['https://kubernetes.io/docs/']),
   (source.program_id,source.curriculum_version,source.objective_id,'qa-pe-stale',1,'pt-BR',
    'Stale practical fixture','Private fixture.',ARRAY['https://kubernetes.io/docs/']),
   (source.program_id,source.curriculum_version,wrong_objective,'qa-pe-wrong',1,'pt-BR',
    'Wrong scope practical fixture','Private fixture.',ARRAY['https://kubernetes.io/docs/']);
  INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
  VALUES
   (source.program_id,source.curriculum_version,'qa-pe-main','pt-BR',1,'Practical exam fixture'),
   (source.program_id,source.curriculum_version,'qa-pe-stale','pt-BR',1,'Stale fixture'),
   (source.program_id,source.curriculum_version,'qa-pe-wrong','pt-BR',1,'Wrong scope fixture');
  SELECT edition_id INTO STRICT main_edition FROM content.lesson
    WHERE lesson_id='qa-pe-main' AND locale='pt-BR' AND revision=1;
  SELECT edition_id INTO STRICT stale_edition FROM content.lesson
    WHERE lesson_id='qa-pe-stale' AND locale='pt-BR' AND revision=1;
  SELECT edition_id INTO STRICT wrong_edition FROM content.lesson
    WHERE lesson_id='qa-pe-wrong' AND locale='pt-BR' AND revision=1;

  INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,
    specification,ttl_seconds,approved) VALUES
   (mutated_scenario,source.program_id,source.curriculum_version,source.objective_id,
    source.specification||'{"fixture":"mutated"}',120,true),
   (unapproved_scenario,source.program_id,source.curriculum_version,source.objective_id,
    source.specification||'{"fixture":"unapproved"}',120,false),
   (no_terminal_scenario,source.program_id,source.curriculum_version,source.objective_id,
    source.specification||'{"fixture":"no-terminal"}',120,true);
  INSERT INTO simulation.terminal_profile(scenario_fingerprint) VALUES
   (digest((source.specification||'{"fixture":"mutated"}')::text,'sha256')),
   (digest((source.specification||'{"fixture":"unapproved"}')::text,'sha256'));

  PERFORM set_config('test.pe_main',gen_random_uuid()::text,true);
  PERFORM set_config('test.pe_timely',gen_random_uuid()::text,true);
  PERFORM set_config('test.pe_late',gen_random_uuid()::text,true);
  PERFORM set_config('test.pe_quota',gen_random_uuid()::text,true);
  PERFORM set_config('test.pe_unreleased',gen_random_uuid()::text,true);
  PERFORM set_config('test.pe_stale',gen_random_uuid()::text,true);
  PERFORM set_config('test.pe_mutated',gen_random_uuid()::text,true);
  INSERT INTO examination.practical_blueprint(id,edition_id,scenario_id,title,duration_seconds,
    available,specification,specification_hash) VALUES
   (current_setting('test.pe_main')::uuid,main_edition,source.id,'Timed practical fixture',60,true,'{}',decode(repeat('00',32),'hex')),
   (current_setting('test.pe_timely')::uuid,main_edition,source.id,'Timely seal fixture',5,true,'{}',decode(repeat('00',32),'hex')),
   (current_setting('test.pe_late')::uuid,main_edition,source.id,'Late seal fixture',5,true,'{}',decode(repeat('00',32),'hex')),
   (current_setting('test.pe_quota')::uuid,main_edition,source.id,'Quota fixture',30,true,'{}',decode(repeat('00',32),'hex')),
   (current_setting('test.pe_unreleased')::uuid,main_edition,source.id,'Unreleased fixture',30,false,'{}',decode(repeat('00',32),'hex')),
   (current_setting('test.pe_stale')::uuid,stale_edition,source.id,'Stale fixture',30,true,'{}',decode(repeat('00',32),'hex')),
   (current_setting('test.pe_mutated')::uuid,main_edition,mutated_scenario,'Mutated fixture',30,true,'{}',decode(repeat('00',32),'hex'));

  rejected:=false;
  BEGIN
    INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,
      available,specification,specification_hash)
    VALUES(wrong_edition,source.id,'Wrong scope',30,true,'{}',decode(repeat('00',32),'hex'));
  EXCEPTION WHEN check_violation THEN rejected:=true; END;
  ASSERT rejected,'scope-mismatched publication succeeded';
  rejected:=false;
  BEGIN
    INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,
      available,specification,specification_hash)
    VALUES(main_edition,unapproved_scenario,'Unapproved',30,true,'{}',decode(repeat('00',32),'hex'));
  EXCEPTION WHEN check_violation THEN rejected:=true; END;
  ASSERT rejected,'unapproved publication succeeded';
  rejected:=false;
  BEGIN
    INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,
      available,specification,specification_hash)
    VALUES(main_edition,no_terminal_scenario,'No terminal',30,true,'{}',decode(repeat('00',32),'hex'));
  EXCEPTION WHEN check_violation THEN rejected:=true; END;
  ASSERT rejected,'non-allowlisted publication succeeded';
  rejected:=false;
  BEGIN
    INSERT INTO examination.practical_blueprint(edition_id,scenario_id,title,duration_seconds,
      available,specification,specification_hash)
    VALUES(main_edition,source.id,'Too long',source.ttl_seconds+1,true,'{}',decode(repeat('00',32),'hex'));
  EXCEPTION WHEN check_violation THEN rejected:=true; END;
  ASSERT rejected,'publication longer than its scenario succeeded';

  DELETE FROM content.approval WHERE lesson_id='qa-pe-stale' AND locale='pt-BR' AND revision=1;
  UPDATE simulation.scenario SET specification=specification||'{"changed":true}' WHERE id=mutated_scenario;
  PERFORM set_config('test.pe_edition',main_edition::text,true);
  PERFORM set_config('test.pe_scenario',source.id::text,true);
  PERFORM set_config('test.pe_instructions',source.specification->>'instructions',true);
END $test$;

-- Blueprint identity is pinned and immutable; availability remains reversible.
DO $test$
DECLARE original_title text;
BEGIN
  SELECT title INTO STRICT original_title FROM examination.practical_blueprint
    WHERE id=current_setting('test.pe_main')::uuid;
  BEGIN UPDATE examination.practical_blueprint SET title='changed'
    WHERE id=current_setting('test.pe_main')::uuid;
  EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;
  ASSERT (SELECT title=original_title FROM examination.practical_blueprint
    WHERE id=current_setting('test.pe_main')::uuid);
  BEGIN DELETE FROM examination.practical_blueprint WHERE id=current_setting('test.pe_main')::uuid;
  EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;
  ASSERT EXISTS(SELECT FROM examination.practical_blueprint WHERE id=current_setting('test.pe_main')::uuid);
  ASSERT (SELECT specification_hash=digest(specification::text,'sha256')
    FROM examination.practical_blueprint WHERE id=current_setting('test.pe_main')::uuid);

  ASSERT has_function_privilege('web_test','examination.list_practical_blueprints(text,text)','EXECUTE');
  ASSERT has_function_privilege('web_test','examination.start_practical_attempt(text,uuid)','EXECUTE');
  ASSERT has_function_privilege('web_test','examination.read_practical_attempt(text,uuid)','EXECUTE');
  ASSERT has_function_privilege('web_test','examination.submit_practical_attempt(text,uuid)','EXECUTE');
  ASSERT NOT has_table_privilege('web_test','examination.practical_blueprint','SELECT');
  ASSERT NOT has_table_privilege('web_test','simulation.attempt','SELECT');
  ASSERT NOT has_table_privilege('web_test','simulation.submission','SELECT');
  ASSERT NOT has_function_privilege('exam_grader_test','examination.start_practical_attempt(text,uuid)','EXECUTE');
  ASSERT NOT has_function_privilege('lab_worker_test','examination.submit_practical_attempt(text,uuid)','EXECUTE');
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE d record; requested uuid;
BEGIN
  ASSERT EXISTS(SELECT FROM examination.list_practical_blueprints(current_setting('test.pe_owner'),'pt-BR')
    WHERE blueprint_id=current_setting('test.pe_main')::uuid AND duration_seconds=60 AND attempt_id IS NULL);
  ASSERT NOT EXISTS(SELECT FROM examination.list_practical_blueprints(current_setting('test.pe_owner'),'en-US'));
  BEGIN
    PERFORM examination.list_practical_blueprints('short','pt-BR');
    RAISE EXCEPTION 'unauthenticated list succeeded' USING ERRCODE='P0091';
  EXCEPTION WHEN insufficient_privilege THEN NULL; END;
  FOREACH requested IN ARRAY ARRAY[current_setting('test.pe_unreleased')::uuid,
    current_setting('test.pe_stale')::uuid,current_setting('test.pe_mutated')::uuid,
    '90000000-0000-4000-8000-000000000099'::uuid] LOOP
    SELECT * INTO STRICT d FROM examination.start_practical_attempt(current_setting('test.pe_owner'),requested);
    ASSERT d.status='not_found' AND d.attempt_id IS NULL;
  END LOOP;
  SELECT * INTO STRICT d FROM examination.start_practical_attempt('short',current_setting('test.pe_main')::uuid);
  ASSERT d.status='unauthenticated' AND d.attempt_id IS NULL;
END $test$;
RESET ROLE;

-- Ordinary and practical labs share the exact-membership two-active quota.
DO $test$
DECLARE auth record; spec jsonb;
BEGIN
  SELECT * INTO STRICT auth FROM identity.resolve_session(current_setting('test.pe_owner'));
  SELECT specification INTO STRICT spec FROM examination.practical_blueprint
    WHERE id=current_setting('test.pe_main')::uuid;
  INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
  VALUES
   (gen_random_uuid(),auth.tenant_id,auth.user_id,current_setting('test.pe_edition')::uuid,
    current_setting('test.pe_scenario')::uuid,spec,'ready',clock_timestamp()+interval '1 minute'),
   (gen_random_uuid(),auth.tenant_id,auth.user_id,current_setting('test.pe_edition')::uuid,
    current_setting('test.pe_scenario')::uuid,spec,'ready',clock_timestamp()+interval '1 minute');
END $test$;
SET LOCAL ROLE web_test;
DO $test$ DECLARE d record; BEGIN
  SELECT * INTO STRICT d FROM examination.start_practical_attempt(
    current_setting('test.pe_owner'),current_setting('test.pe_quota')::uuid);
  ASSERT d.status='limit' AND d.attempt_id IS NULL;
END $test$;
RESET ROLE;
DELETE FROM simulation.attempt WHERE practical_blueprint_id IS NULL
 AND edition_id=current_setting('test.pe_edition')::uuid AND state='ready';

-- Strict theory hides and rejects practical work learner-wide.
DO $test$
DECLARE auth record; strict_attempt uuid:=gen_random_uuid();
BEGIN
  SELECT * INTO STRICT auth FROM identity.resolve_session(current_setting('test.pe_owner'));
  INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,
    duration_seconds,scoring_policy,started_at,deadline_at,access_profile)
  SELECT strict_attempt,b.id,auth.tenant_id,auth.user_id,b.title,b.locale,b.duration_seconds,
    b.scoring_policy,clock_timestamp(),clock_timestamp()+interval '1 minute','strict-theory-closed-book/1'
  FROM examination.blueprint b WHERE b.id='90000000-0000-4000-8000-000000000029';
  PERFORM set_config('test.pe_strict',strict_attempt::text,true);
END $test$;
SET LOCAL ROLE web_test;
DO $test$ DECLARE d record; BEGIN
  ASSERT NOT EXISTS(SELECT FROM examination.list_practical_blueprints(current_setting('test.pe_owner'),'pt-BR'));
  SELECT * INTO STRICT d FROM examination.start_practical_attempt(
    current_setting('test.pe_owner'),current_setting('test.pe_main')::uuid);
  ASSERT d.status='restricted' AND d.attempt_id IS NULL;
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_owner'),gen_random_uuid())='restricted';
END $test$;
RESET ROLE;
DELETE FROM examination.attempt WHERE id=current_setting('test.pe_strict')::uuid;

-- Start is scoped and idempotent; the stored deadline is the exact blueprint duration.
SET LOCAL ROLE web_test;
DO $test$
DECLARE started record; replay record; viewed record;
BEGIN
  SELECT * INTO STRICT started FROM examination.start_practical_attempt(
    current_setting('test.pe_owner'),current_setting('test.pe_main')::uuid);
  ASSERT started.status='created' AND started.attempt_id IS NOT NULL;
  SELECT * INTO STRICT replay FROM examination.start_practical_attempt(
    current_setting('test.pe_owner'),current_setting('test.pe_main')::uuid);
  ASSERT replay.status='replayed' AND replay.attempt_id=started.attempt_id;
  PERFORM set_config('test.pe_attempt',started.attempt_id::text,true);
  SELECT * INTO STRICT viewed FROM examination.read_practical_attempt(
    current_setting('test.pe_owner'),started.attempt_id);
  ASSERT viewed.title='Timed practical fixture' AND viewed.language='pt-BR'
    AND viewed.state='queued' AND viewed.remaining_seconds>0 AND viewed.result IS NULL
    AND viewed.instructions=current_setting('test.pe_instructions');
  ASSERT NOT EXISTS(SELECT FROM examination.read_practical_attempt(
    current_setting('test.pe_foreign'),started.attempt_id));
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_foreign'),started.attempt_id)='not_found';
  ASSERT examination.submit_practical_attempt('short',started.attempt_id)='unauthenticated';
  BEGIN
    PERFORM examination.read_practical_attempt('short',started.attempt_id);
    RAISE EXCEPTION 'unauthenticated read succeeded' USING ERRCODE='P0092';
  EXCEPTION WHEN insufficient_privilege THEN NULL; END;
END $test$;
RESET ROLE;

DO $test$
DECLARE rejected boolean:=false;
BEGIN
  ASSERT (SELECT expires_at=created_at+interval '60 seconds' FROM simulation.attempt
    WHERE id=current_setting('test.pe_attempt')::uuid);
  ASSERT (SELECT count(*)=1 FROM simulation.attempt
    WHERE practical_blueprint_id=current_setting('test.pe_main')::uuid);
  BEGIN
    UPDATE simulation.attempt SET expires_at=expires_at+interval '1 second'
    WHERE id=current_setting('test.pe_attempt')::uuid;
  EXCEPTION WHEN object_not_in_prerequisite_state THEN rejected:=true; END;
  ASSERT rejected,'practical deadline was mutable';
  UPDATE examination.practical_blueprint SET available=false WHERE id=current_setting('test.pe_main')::uuid;
END $test$;
SET LOCAL ROLE web_test;
DO $test$ BEGIN
  ASSERT (SELECT attempt_id FROM examination.list_practical_blueprints(current_setting('test.pe_owner'),'pt-BR')
    WHERE blueprint_id=current_setting('test.pe_main')::uuid)=current_setting('test.pe_attempt')::uuid;
  ASSERT NOT EXISTS(SELECT FROM examination.list_practical_blueprints(current_setting('test.pe_foreign'),'pt-BR')
    WHERE blueprint_id=current_setting('test.pe_main')::uuid);
END $test$;
RESET ROLE;

-- Evidence is illegal before manual submit, then legal while the attempt is capturing.
DO $test$
DECLARE constraint_name text;
BEGIN
  BEGIN
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    VALUES(current_setting('test.pe_attempt')::uuid,'{"synthetic":true}',clock_timestamp());
    RAISE EXCEPTION 'pre-submit evidence accepted' USING ERRCODE='P0093';
  EXCEPTION WHEN check_violation THEN
    GET STACKED DIAGNOSTICS constraint_name=CONSTRAINT_NAME;
    ASSERT constraint_name='practical_submission_before_deadline';
  END;
  UPDATE simulation.attempt SET state='ready' WHERE id=current_setting('test.pe_attempt')::uuid;
END $test$;
SET LOCAL ROLE web_test;
DO $test$
DECLARE d record;
BEGIN
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_attempt')::uuid)='submitted';
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_attempt')::uuid)='replayed';
  ASSERT (SELECT state='capturing' AND result IS NULL FROM examination.read_practical_attempt(
    current_setting('test.pe_owner'),current_setting('test.pe_attempt')::uuid));
  SELECT * INTO STRICT d FROM examination.start_attempt(current_setting('test.pe_owner'),
    '90000000-0000-4000-8000-000000000029');
  ASSERT d.status='busy' AND d.attempt_id IS NULL;
END $test$;
RESET ROLE;
INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
SELECT id,'{"synthetic":true}',greatest(submission_requested_at,clock_timestamp())
FROM simulation.attempt WHERE id=current_setting('test.pe_attempt')::uuid;

-- A timely sealed submission can finish grading after cutoff.
SET LOCAL ROLE web_test;
DO $test$ DECLARE started record; BEGIN
  SELECT * INTO STRICT started FROM examination.start_practical_attempt(
    current_setting('test.pe_owner'),current_setting('test.pe_timely')::uuid);
  ASSERT started.status='created';
  PERFORM set_config('test.pe_timely_attempt',started.attempt_id::text,true);
END $test$;
RESET ROLE;
UPDATE simulation.attempt SET state='ready' WHERE id=current_setting('test.pe_timely_attempt')::uuid;
SET LOCAL ROLE web_test;
DO $test$ BEGIN
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_timely_attempt')::uuid)='submitted';
END $test$;
RESET ROLE;
SELECT set_config('test.pe_timely_sealed_at',
  greatest(submission_requested_at,clock_timestamp())::text,true)
FROM simulation.attempt WHERE id=current_setting('test.pe_timely_attempt')::uuid;
SELECT pg_sleep(greatest(0,extract(epoch FROM expires_at-clock_timestamp()))+0.05)
FROM simulation.attempt WHERE id=current_setting('test.pe_timely_attempt')::uuid;
SET LOCAL ROLE web_test;
DO $test$ BEGIN
  ASSERT (SELECT state FROM examination.read_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_timely_attempt')::uuid))='capturing';
END $test$;
RESET ROLE;
INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
VALUES(current_setting('test.pe_timely_attempt')::uuid,'{"synthetic":true}',
  current_setting('test.pe_timely_sealed_at')::timestamptz);
UPDATE simulation.attempt SET state='assessing' WHERE id=current_setting('test.pe_timely_attempt')::uuid;
SET CONSTRAINTS simulation.practical_grade_has_evidence IMMEDIATE;
UPDATE simulation.attempt SET state='completed',cleaned_at=clock_timestamp(),
 result='{"score":100,"maximum":100,"criteria":[{"path":"release","earned":70,"possible":70},{"path":"checksum","earned":30,"possible":30}]}'
WHERE id=current_setting('test.pe_timely_attempt')::uuid;
SET CONSTRAINTS simulation.practical_grade_has_evidence IMMEDIATE;
SET LOCAL ROLE web_test;
DO $test$ DECLARE viewed record; BEGIN
  SELECT * INTO STRICT viewed FROM examination.read_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_timely_attempt')::uuid);
  ASSERT viewed.state='completed' AND viewed.remaining_seconds=0 AND viewed.result->>'score'='100';
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_timely_attempt')::uuid)='replayed';
END $test$;
RESET ROLE;

-- The exact cutoff is exclusive. An unsealed expired attempt exposes no result or score.
DO $test$
DECLARE auth record; blueprint examination.practical_blueprint%ROWTYPE;
  late_attempt_uuid uuid:=gen_random_uuid(); started timestamptz:=clock_timestamp()-interval '10 seconds';
  constraint_name text;
BEGIN
  SELECT * INTO STRICT auth FROM identity.resolve_session(current_setting('test.pe_owner'));
  SELECT * INTO STRICT blueprint FROM examination.practical_blueprint
    WHERE id=current_setting('test.pe_late')::uuid;
  INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,
    state,created_at,expires_at,practical_blueprint_id)
  VALUES(late_attempt_uuid,auth.tenant_id,auth.user_id,blueprint.edition_id,blueprint.scenario_id,
    blueprint.specification,'queued',started,started+interval '5 seconds',blueprint.id);
  UPDATE simulation.attempt SET state='capturing',submission_requested_at=started+interval '1 second'
    WHERE id=late_attempt_uuid;
  BEGIN
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    VALUES(late_attempt_uuid,'{"synthetic":true}',started+interval '5 seconds');
    RAISE EXCEPTION 'cutoff evidence accepted' USING ERRCODE='P0094';
  EXCEPTION WHEN check_violation THEN
    GET STACKED DIAGNOSTICS constraint_name=CONSTRAINT_NAME;
    ASSERT constraint_name='practical_submission_before_deadline';
  END;
  UPDATE simulation.attempt SET state='expired' WHERE id=late_attempt_uuid;
  PERFORM set_config('test.pe_expired',late_attempt_uuid::text,true);
END $test$;
SET LOCAL ROLE web_test;
DO $test$ DECLARE viewed record; BEGIN
  SELECT * INTO STRICT viewed FROM examination.read_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_expired')::uuid);
  ASSERT viewed.state='expired' AND viewed.remaining_seconds=0 AND viewed.result IS NULL;
  ASSERT examination.submit_practical_attempt(current_setting('test.pe_owner'),
    current_setting('test.pe_expired')::uuid)='unavailable';
END $test$;
RESET ROLE;

SET LOCAL ROLE web_test;
DO $test$
DECLARE owner_token text:=current_setting('test.pe_owner');
  blueprint uuid:=current_setting('test.pe_timely')::uuid;
  original uuid:=current_setting('test.pe_timely_attempt')::uuid;
  fresh record;
BEGIN
  ASSERT (SELECT status FROM examination.start_practical_attempt(
    current_setting('test.pe_foreign'),blueprint,original))='not_found';
  SELECT * INTO STRICT fresh FROM examination.start_practical_attempt(owner_token,blueprint,original);
  ASSERT fresh.status='created' AND fresh.attempt_id<>original;
  ASSERT (SELECT attempt_id FROM examination.start_practical_attempt(owner_token,blueprint,original))=fresh.attempt_id;
  ASSERT (SELECT attempt_id FROM examination.start_practical_attempt(owner_token,blueprint))=fresh.attempt_id;
  ASSERT (SELECT result->>'score' FROM examination.read_practical_attempt(owner_token,original))='100';
  ASSERT (SELECT count(*) FROM examination.my_exam_history(owner_token,'pt-BR')
    WHERE blueprint_id=blueprint AND (attempt_id=original AND score=100 OR attempt_id=fresh.attempt_id AND score IS NULL))=2;
END $test$;
RESET ROLE;

ROLLBACK;

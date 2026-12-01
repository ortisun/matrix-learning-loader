\set ON_ERROR_STOP on
BEGIN;

-- A closed-book practical attempt restricts its learner like strict theory,
-- except for that attempt's own page, submission and terminal authority.
-- The fixture uses a fresh learner so earlier drills cannot leave labs behind.
DO $test$
DECLARE
  source simulation.scenario%ROWTYPE;
  edition uuid;
  learner uuid:=gen_random_uuid(); unrelated uuid:=gen_random_uuid();
  home_tenant uuid:=gen_random_uuid(); other_tenant uuid:=gen_random_uuid();
BEGIN
  SELECT s.* INTO STRICT source FROM simulation.scenario s
  WHERE s.approved AND s.specification->>'id'='qa-integrity';
  INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,
    revision,locale,title,body,source_urls) VALUES
   (source.program_id,source.curriculum_version,source.objective_id,'qa-spe-main',1,'pt-BR',
    'Strict practical fixture','Private fixture.',ARRAY['https://kubernetes.io/docs/'])
  RETURNING edition_id INTO edition;
  INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
  VALUES(source.program_id,source.curriculum_version,'qa-spe-main','pt-BR',1,'Strict practical fixture');

  INSERT INTO identity.membership(tenant_id,user_id) VALUES
   (home_tenant,learner),(other_tenant,learner),(home_tenant,unrelated);
  INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
   (digest(repeat('a1',32),'sha256'),home_tenant,learner,clock_timestamp()+interval '1 hour'),
   (digest(repeat('b2',32),'sha256'),other_tenant,learner,clock_timestamp()+interval '1 hour'),
   (digest(repeat('c3',32),'sha256'),home_tenant,unrelated,clock_timestamp()+interval '1 hour');

  PERFORM set_config('test.spe_strict',gen_random_uuid()::text,true);
  PERFORM set_config('test.spe_other_strict',gen_random_uuid()::text,true);
  PERFORM set_config('test.spe_timed',gen_random_uuid()::text,true);
  INSERT INTO examination.practical_blueprint(id,edition_id,scenario_id,title,duration_seconds,
    available,specification,specification_hash,access_profile) VALUES
   (current_setting('test.spe_strict')::uuid,edition,source.id,'Strict practical fixture',60,true,
    '{}',decode(repeat('00',32),'hex'),'strict-practical-closed-book/1'),
   (current_setting('test.spe_other_strict')::uuid,edition,source.id,'Second strict fixture',60,true,
    '{}',decode(repeat('00',32),'hex'),'strict-practical-closed-book/1'),
   (current_setting('test.spe_timed')::uuid,edition,source.id,'Timed companion fixture',60,true,
    '{}',decode(repeat('00',32),'hex'),'timed-practice/1');

  PERFORM set_config('test.spe_learner',learner::text,true);
  PERFORM set_config('test.spe_unrelated',unrelated::text,true);
  PERFORM set_config('test.spe_home',home_tenant::text,true);
  PERFORM set_config('test.spe_edition',edition::text,true);
  PERFORM set_config('test.spe_scenario',source.id::text,true);
END $test$;

-- The profile is part of the immutable blueprint identity, and the policy
-- helpers stay private to definer functions.
DO $test$
DECLARE rejected boolean:=false;
BEGIN
  BEGIN
    UPDATE examination.practical_blueprint SET access_profile='timed-practice/1'
    WHERE id=current_setting('test.spe_strict')::uuid;
  EXCEPTION WHEN object_not_in_prerequisite_state THEN rejected:=true; END;
  ASSERT rejected,'practical access profile was mutable';
  ASSERT has_function_privilege('web_test','examination.list_practical_blueprints_with_profile(text,text)','EXECUTE');
  ASSERT has_function_privilege('web_test','examination.read_practical_attempt_with_profile(text,uuid)','EXECUTE');
  ASSERT NOT has_function_privilege('web_test','examination.active_strict_attempts(uuid)','EXECUTE');
  ASSERT NOT has_function_privilege('web_test','examination.strict_attempt_restricts(uuid,uuid,uuid)','EXECUTE');
END $test$;

-- Closed-book admission waits for an uncleaned laboratory and for an admitted
-- request, and starts no clock while either exists.
INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
SELECT gen_random_uuid(),current_setting('test.spe_home')::uuid,current_setting('test.spe_learner')::uuid,
  current_setting('test.spe_edition')::uuid,s.id,s.specification,'failed',clock_timestamp()+interval '1 minute'
FROM simulation.scenario s WHERE s.id=current_setting('test.spe_scenario')::uuid;
SET LOCAL ROLE web_test;
DO $test$ DECLARE d record; BEGIN
  SELECT * INTO STRICT d FROM examination.start_practical_attempt(repeat('a1',32),
    current_setting('test.spe_strict')::uuid);
  ASSERT d.status='busy' AND d.attempt_id IS NULL,'an uncleaned lab must defer strict practical start';
END $test$;
RESET ROLE;
UPDATE simulation.attempt SET cleaned_at=clock_timestamp()
WHERE learner_id=current_setting('test.spe_learner')::uuid AND practical_blueprint_id IS NULL;
SET LOCAL ROLE web_test;
DO $test$ DECLARE permit record; d record; BEGIN
  SELECT * INTO STRICT permit FROM examination.begin_web_request(repeat('b2',32),'study',NULL);
  ASSERT permit.status='allowed';
  SELECT * INTO STRICT d FROM examination.start_practical_attempt(repeat('a1',32),
    current_setting('test.spe_strict')::uuid);
  ASSERT d.status='busy' AND d.attempt_id IS NULL,'an admitted request in another membership must defer start';
  ASSERT examination.finish_web_request(repeat('b2',32),permit.permit_id);
  ASSERT NOT EXISTS(SELECT FROM examination.list_practical_blueprints_with_profile(repeat('a1',32),'pt-BR')
    WHERE attempt_id IS NOT NULL);
END $test$;

-- Start is idempotent. The catalog then shows only the active attempt, in any
-- interface language, and nothing to the learner's other membership.
DO $test$ DECLARE started record; replay record; listed record; BEGIN
  SELECT * INTO STRICT started FROM examination.start_practical_attempt(repeat('a1',32),
    current_setting('test.spe_strict')::uuid);
  ASSERT started.status='created' AND started.attempt_id IS NOT NULL;
  SELECT * INTO STRICT replay FROM examination.start_practical_attempt(repeat('a1',32),
    current_setting('test.spe_strict')::uuid);
  ASSERT replay.status='replayed' AND replay.attempt_id=started.attempt_id;
  PERFORM set_config('test.spe_attempt',started.attempt_id::text,true);
  SELECT * INTO STRICT listed FROM examination.list_practical_blueprints_with_profile(repeat('a1',32),'en-US');
  ASSERT listed.attempt_id=started.attempt_id AND listed.access_profile='strict-practical-closed-book/1';
  ASSERT NOT EXISTS(SELECT FROM examination.list_practical_blueprints(repeat('b2',32),'pt-BR'));
  ASSERT NOT EXISTS(SELECT FROM examination.list_blueprints_with_profile(repeat('a1',32),'pt-BR')),
    'theory catalog must not list blueprints during a strict practical attempt';
  ASSERT (SELECT count(*) FROM examination.list_practical_blueprints(repeat('c3',32),'pt-BR')
    WHERE blueprint_id=current_setting('test.spe_strict')::uuid AND attempt_id IS NULL)=1,
    'another learner in the tenant is unaffected';
END $test$;

-- The web gate admits only this attempt's scoped requests and the exam catalog.
DO $test$ DECLARE decision record; attempt uuid:=current_setting('test.spe_attempt')::uuid; BEGIN
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('a1',32),'study',NULL);
  ASSERT decision.status='restricted' AND decision.permit_id IS NULL AND decision.active_attempt_id=attempt;
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('a1',32),'attempt',gen_random_uuid());
  ASSERT decision.status='restricted';
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('b2',32),'study',NULL);
  ASSERT decision.status='restricted' AND decision.active_attempt_id IS NULL,
    'another membership must not learn the attempt identity';
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('b2',32),'attempt',attempt);
  ASSERT decision.status='restricted';
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('c3',32),'study',NULL);
  ASSERT decision.status='allowed';
  ASSERT examination.finish_web_request(repeat('c3',32),decision.permit_id);
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('a1',32),'resume',NULL);
  ASSERT decision.status='allowed';
  ASSERT examination.finish_web_request(repeat('a1',32),decision.permit_id);
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('a1',32),'attempt',attempt);
  ASSERT decision.status='allowed';
  ASSERT examination.finish_web_request(repeat('a1',32),decision.permit_id);

  SELECT * INTO STRICT decision FROM examination.start_practical_attempt(repeat('a1',32),
    current_setting('test.spe_timed')::uuid);
  ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;
  SELECT * INTO STRICT decision FROM examination.start_practical_attempt(repeat('a1',32),
    current_setting('test.spe_other_strict')::uuid);
  ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;
  SELECT * INTO STRICT decision FROM examination.start_practical_attempt(repeat('b2',32),
    current_setting('test.spe_timed')::uuid);
  ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;
  SELECT * INTO STRICT decision FROM examination.start_attempt(repeat('a1',32),
    '90000000-0000-4000-8000-000000000029');
  ASSERT decision.status='restricted' AND decision.attempt_id IS NULL;

  ASSERT (SELECT state='queued' AND access_profile='strict-practical-closed-book/1'
    FROM examination.read_practical_attempt_with_profile(repeat('a1',32),attempt));
  ASSERT NOT EXISTS(SELECT FROM examination.read_practical_attempt(repeat('b2',32),attempt));
  ASSERT examination.submit_practical_attempt(repeat('b2',32),attempt)='restricted';
  ASSERT examination.submit_practical_attempt(repeat('a1',32),gen_random_uuid())='restricted';
  ASSERT examination.submit_practical_attempt(repeat('a1',32),attempt)='unavailable',
    'a queued attempt cannot be submitted yet';
END $test$;
RESET ROLE;

DO $test$ DECLARE rejected boolean:=false; BEGIN
  ASSERT examination.strict_attempt_restricts(current_setting('test.spe_learner')::uuid,
    current_setting('test.spe_home')::uuid,NULL);
  ASSERT examination.strict_attempt_restricts(current_setting('test.spe_learner')::uuid,
    NULL,current_setting('test.spe_attempt')::uuid);
  ASSERT NOT examination.strict_attempt_restricts(current_setting('test.spe_learner')::uuid,
    current_setting('test.spe_home')::uuid,current_setting('test.spe_attempt')::uuid);
  PERFORM set_config('learning.tenant',current_setting('test.spe_home'),true),
          set_config('learning.user',current_setting('test.spe_learner'),true);
  BEGIN
    PERFORM simulation.request_lab(gen_random_uuid(),current_setting('test.spe_edition')::uuid,
      current_setting('test.spe_scenario')::uuid);
  EXCEPTION WHEN insufficient_privilege THEN rejected:=true; END;
  ASSERT rejected,'an ordinary lab started during a strict practical attempt';
  PERFORM set_config('learning.tenant','',true),set_config('learning.user','',true);
END $test$;

-- Terminal authority: the active attempt keeps its ticket, writer lease and
-- retained terminal. Another lab of the same learner stays closed.
DO $test$
DECLARE
  attempt uuid:=current_setting('test.spe_attempt')::uuid;
  companion uuid:=gen_random_uuid();
  host uuid:=gen_random_uuid(); generation uuid:=gen_random_uuid();
  companion_generation uuid:=gen_random_uuid();
  fingerprint bytea; spec jsonb;
BEGIN
  SELECT specification INTO STRICT spec FROM simulation.attempt a WHERE a.id=attempt;
  fingerprint:=digest(spec::text,'sha256');
  INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at)
  VALUES(companion,current_setting('test.spe_home')::uuid,current_setting('test.spe_learner')::uuid,
    current_setting('test.spe_edition')::uuid,current_setting('test.spe_scenario')::uuid,spec,'ready',
    clock_timestamp()+interval '1 minute');
  INSERT INTO simulation.terminal_runtime(attempt_id,generation,scenario_fingerprint,host_id,container_id) VALUES
   (attempt,generation,fingerprint,host,repeat('7',64)),
   (companion,companion_generation,fingerprint,host,repeat('8',64));
  UPDATE simulation.attempt a SET state='ready' WHERE a.id=attempt;
  INSERT INTO simulation.terminal_lease(attempt_id,generation,session_hash,connection_id,expires_at)
  VALUES(companion,companion_generation,digest(repeat('a1',32),'sha256'),gen_random_uuid(),
    clock_timestamp()+interval '9 seconds');
  PERFORM set_config('test.spe_companion',companion::text,true);
  PERFORM set_config('test.spe_host',host::text,true);
  PERFORM set_config('test.spe_generation',generation::text,true);
END $test$;
SET LOCAL ROLE web_test;
DO $test$ DECLARE issued record; BEGIN
  SELECT * INTO STRICT issued FROM simulation.issue_terminal_ticket(repeat('a1',32),
    current_setting('test.spe_attempt')::uuid,digest('spe-ticket','sha256'),'https://learning.example.test');
  ASSERT issued.status='issued',issued.status;
  SELECT * INTO STRICT issued FROM simulation.issue_terminal_ticket(repeat('a1',32),
    current_setting('test.spe_companion')::uuid,digest('spe-companion','sha256'),'https://learning.example.test');
  ASSERT issued.status='restricted',issued.status;
END $test$;
RESET ROLE;
DO $test$
DECLARE attempt uuid:=current_setting('test.spe_attempt')::uuid; host uuid:=current_setting('test.spe_host')::uuid;
  connection uuid:=gen_random_uuid(); consumed record;
BEGIN
  SELECT * INTO STRICT consumed FROM simulation.consume_terminal_ticket(digest('spe-ticket','sha256'),
    'https://learning.example.test',host,connection);
  ASSERT consumed.attempt_id=attempt AND consumed.lease_expires_at>consumed.authority_time;
  ASSERT EXISTS(SELECT FROM simulation.renew_terminal_lease(attempt,connection,host));
  ASSERT EXISTS(SELECT FROM simulation.admit_terminal_io(attempt,connection,host));
  ASSERT EXISTS(SELECT FROM simulation.read_terminal_retention(digest('spe-ticket','sha256'),attempt,
    current_setting('test.spe_generation')::uuid,host));
  ASSERT NOT EXISTS(SELECT FROM simulation.renew_terminal_lease(
    current_setting('test.spe_companion')::uuid,
    (SELECT l.connection_id FROM simulation.terminal_lease l
     WHERE l.attempt_id=current_setting('test.spe_companion')::uuid),host)),
    'another lab writer lease was renewed during a strict practical attempt';
END $test$;

-- Submission ends the restriction while capture and grading continue.
SET LOCAL ROLE web_test;
DO $test$ DECLARE decision record; BEGIN
  ASSERT examination.submit_practical_attempt(repeat('a1',32),current_setting('test.spe_attempt')::uuid)='submitted';
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('a1',32),'study',NULL);
  ASSERT decision.status='allowed' AND decision.active_attempt_id IS NULL;
  ASSERT examination.finish_web_request(repeat('a1',32),decision.permit_id);
  ASSERT (SELECT state='capturing' FROM examination.read_practical_attempt_with_profile(repeat('a1',32),
    current_setting('test.spe_attempt')::uuid));
END $test$;
RESET ROLE;

-- The deadline also ends it, without a worker transition.
DO $test$
DECLARE blueprint examination.practical_blueprint%ROWTYPE; started timestamptz:=clock_timestamp()-interval '61 seconds';
BEGIN
  SELECT * INTO STRICT blueprint FROM examination.practical_blueprint
  WHERE id=current_setting('test.spe_strict')::uuid;
  INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,
    state,created_at,expires_at,practical_blueprint_id)
  VALUES(gen_random_uuid(),current_setting('test.spe_home')::uuid,current_setting('test.spe_unrelated')::uuid,
    blueprint.edition_id,blueprint.scenario_id,blueprint.specification,'queued',started,
    started+make_interval(secs=>blueprint.duration_seconds),blueprint.id);
  ASSERT NOT EXISTS(SELECT FROM examination.active_strict_attempt(current_setting('test.spe_unrelated')::uuid));
END $test$;
SET LOCAL ROLE web_test;
DO $test$ DECLARE decision record; BEGIN
  SELECT * INTO STRICT decision FROM examination.begin_web_request(repeat('c3',32),'study',NULL);
  ASSERT decision.status='allowed';
  ASSERT examination.finish_web_request(repeat('c3',32),decision.permit_id);
END $test$;
RESET ROLE;

ROLLBACK;

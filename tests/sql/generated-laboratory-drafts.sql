\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.gld_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.gld_learner', :'learner_token', true) AS learner_token \gset

-- Laboratory drafts use their own approved model registry and prompt policy.
DO $test$
DECLARE
 lab_approval uuid:=gen_random_uuid(); grounded_approval uuid:=gen_random_uuid();
 rejected boolean;
BEGIN
 INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
  prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer) VALUES
  (lab_approval,'local/lab-drafter:1',repeat('b',64),'laboratory-draft/1',
   repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic reviewer'),
  (grounded_approval,'local/grounded:1',repeat('c',64),'grounded-draft/1',
   repeat('5',64),repeat('6',64),repeat('7',64),repeat('8',64),'Synthetic reviewer');
 INSERT INTO simulation.scenario_generation_model(model_id,provider_model,provider_digest,approval_id,enabled)
 VALUES('lab-drafter',(SELECT provider_model FROM retrieval.generation_model_approval WHERE approval_id=lab_approval),
  repeat('b',64),lab_approval,true);

 rejected:=false;
 BEGIN
  INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest,approval_id)
  VALUES('borrowed-lab-approval','local/lab-drafter:1',repeat('b',64),lab_approval);
 EXCEPTION WHEN check_violation THEN rejected:=true; END;
 ASSERT rejected,'grounded generation borrowed a laboratory approval';
 rejected:=false;
 BEGIN
  INSERT INTO simulation.scenario_generation_model(model_id,provider_model,provider_digest,approval_id,enabled)
  VALUES('borrowed-grounded-approval','local/grounded:1',repeat('c',64),grounded_approval,true);
 EXCEPTION WHEN check_violation THEN rejected:=true; END;
 ASSERT rejected,'laboratory generation borrowed a grounded approval';
 rejected:=false;
 BEGIN
  UPDATE simulation.scenario_generation_model SET provider_digest=repeat('d',64) WHERE model_id='lab-drafter';
 EXCEPTION WHEN check_violation THEN rejected:=true; END;
 ASSERT rejected,'laboratory model pin was mutable';

 -- ADR 0012: an OpenAI entry pins a dated snapshot through its derived digest.
 INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
  prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer) VALUES
  (md5('gld-openai')::uuid,'gpt-5.5-2026-04-23',
   encode(digest('openai-model:gpt-5.5-2026-04-23','sha256'),'hex'),'laboratory-draft/1',
   repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic reviewer'),
  (md5('gld-openai-alias')::uuid,'gpt-5.5',encode(digest('openai-model:gpt-5.5','sha256'),'hex'),
   'laboratory-draft/1',repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic reviewer');
 rejected:=false;
 BEGIN
  INSERT INTO simulation.scenario_generation_model(model_id,provider,provider_model,provider_digest,approval_id)
  VALUES('openai-alias','openai','gpt-5.5',encode(digest('openai-model:gpt-5.5','sha256'),'hex'),
   md5('gld-openai-alias')::uuid);
 EXCEPTION WHEN check_violation THEN rejected:=true; END;
 ASSERT rejected,'an undated OpenAI alias was registered';
 INSERT INTO simulation.scenario_generation_model(model_id,provider,provider_model,provider_digest,approval_id)
 VALUES('openai-drafter','openai','gpt-5.5-2026-04-23',
  encode(digest('openai-model:gpt-5.5-2026-04-23','sha256'),'hex'),md5('gld-openai')::uuid);
 rejected:=false;
 BEGIN
  UPDATE simulation.scenario_generation_model SET provider='ollama' WHERE model_id='openai-drafter';
 EXCEPTION WHEN check_violation THEN rejected:=true; END;
 ASSERT rejected,'a model provider was mutable';
 ASSERT (SELECT provider='openai' AND provider_model='gpt-5.5-2026-04-23'
  FROM simulation.scenario_generation_model_label('openai-drafter')) IS NULL,
  'a disabled model must not be offered';
 ASSERT (SELECT provider='ollama' FROM simulation.scenario_generation_model_label('lab-drafter'));

 ASSERT has_function_privilege('web_test',
  'simulation.author_request_scenario_generation(text,uuid,uuid,uuid,text,boolean)','EXECUTE');
 ASSERT has_function_privilege('web_test','simulation.author_scenario_generation(text,uuid,uuid)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','simulation.claim_scenario_generation()','EXECUTE');
 ASSERT NOT has_function_privilege('web_test',
  'simulation.finish_scenario_generation(uuid,uuid,text,jsonb)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test',
  'simulation.read_scenario_generation_source(uuid,uuid)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','agent_tools.laboratory_execution','SELECT');
 ASSERT has_function_privilege('web_test','simulation.scenario_generation_model_label(text)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','simulation.scenario_generation_job','SELECT,INSERT,UPDATE,DELETE');

 PERFORM set_config('test.gld_program',(SELECT public_id::text FROM catalog.program WHERE program_id='cks'),true);
 PERFORM set_config('test.gld_edition',(SELECT edition_id::text FROM content.approved_edition
  WHERE program_id='cks' AND lesson_id='qa-reader' AND locale='pt-BR'),true);
 PERFORM set_config('test.gld_first',gen_random_uuid()::text,true);
 PERFORM set_config('test.gld_second',gen_random_uuid()::text,true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE
 manager text:=current_setting('test.gld_manager'); learner text:=current_setting('test.gld_learner');
 program uuid:=current_setting('test.gld_program')::uuid; edition uuid:=current_setting('test.gld_edition')::uuid;
 first_request uuid:=current_setting('test.gld_first')::uuid; viewed record;
BEGIN
 ASSERT simulation.author_request_scenario_generation(learner,program,first_request,edition,'lab-drafter',true)='forbidden';
 ASSERT simulation.author_request_scenario_generation('short',program,first_request,edition,'lab-drafter',true)='unauthenticated';
 ASSERT simulation.author_request_scenario_generation(manager,program,first_request,edition,'lab-drafter',false)='consent_required';
 ASSERT simulation.author_request_scenario_generation(manager,program,first_request,edition,'missing-model',true)='unavailable';
 ASSERT simulation.author_request_scenario_generation(manager,gen_random_uuid(),first_request,edition,'lab-drafter',true)='not_found';
 ASSERT simulation.author_request_scenario_generation(manager,program,first_request,edition,'lab-drafter',true)='created';
 ASSERT simulation.author_request_scenario_generation(manager,program,first_request,edition,'lab-drafter',true)='replayed';
 ASSERT simulation.author_request_scenario_generation(manager,program,first_request,gen_random_uuid(),'lab-drafter',true)='conflict';
 ASSERT simulation.author_request_scenario_generation(manager,program,gen_random_uuid(),edition,'lab-drafter',true)='busy',
  'one pending draft per manager';
 SELECT * INTO STRICT viewed FROM simulation.author_scenario_generation(manager,program,first_request);
 ASSERT viewed.state='queued' AND viewed.document IS NULL AND viewed.locale='pt-BR'
  AND viewed.scenario_code='generated-'||replace(first_request::text,'-','');
 BEGIN
  PERFORM simulation.author_scenario_generation(learner,program,first_request);
  RAISE EXCEPTION 'learner read a laboratory generation' USING ERRCODE='P0186';
 EXCEPTION WHEN insufficient_privilege THEN NULL; END;
END $test$;
RESET ROLE;

-- Worker: lease ownership, scope binding and completion.
DO $test$
DECLARE
 claimed jsonb; first_request uuid:=current_setting('test.gld_first')::uuid; document jsonb;
BEGIN
 claimed:=simulation.claim_scenario_generation();
 ASSERT claimed->>'request_id'=first_request::text AND claimed->>'locale'='pt-BR'
  AND claimed->>'source' LIKE 'https://%'
  AND claimed->>'code'='generated-'||replace(first_request::text,'-','');
 ASSERT claimed->>'provider'='ollama','the claim names the provider of the pinned model';
 ASSERT NOT (claimed ? 'lesson_body') AND NOT (claimed ? 'lesson_title'),
  'the claim must not release lesson text outside the registered tool';
 ASSERT (SELECT executed_at IS NULL FROM agent_tools.laboratory_execution
  WHERE request_id=first_request AND attempt_no=1
   AND tool_id='learning.read_approved_lesson' AND tool_version=1),
  'the claim records one authorization for the current attempt';
 ASSERT simulation.claim_scenario_generation() IS NULL,'a leased job was claimed twice';
 document:=jsonb_build_object('id',claimed->>'code','version',1,'objective',claimed->>'objective',
  'source',claimed->>'source','title','Synthetic generated draft');

 -- The tool refuses an authorization from its own transaction, a foreign lease,
 -- and completion before the source was read.
 ASSERT simulation.read_scenario_generation_source(first_request,(claimed->>'lease')::uuid) IS NULL;
 ASSERT NOT simulation.finish_scenario_generation(first_request,(claimed->>'lease')::uuid,'completed',document),
  'a draft completed before its source was read';
 UPDATE agent_tools.laboratory_execution
 SET authorization_xid=(pg_current_xact_id()::text::bigint-1)::text::xid8
 WHERE request_id=first_request;
 ASSERT simulation.read_scenario_generation_source(first_request,gen_random_uuid()) IS NULL;
 ASSERT (SELECT simulation.read_scenario_generation_source(first_request,(claimed->>'lease')::uuid)->>'title')
  ='Synthetic reading fixture';
 ASSERT (SELECT executed_at IS NOT NULL FROM agent_tools.laboratory_execution WHERE request_id=first_request);
 ASSERT NOT simulation.finish_scenario_generation(first_request,gen_random_uuid(),'completed',document),
  'a foreign lease finished the job';
 ASSERT NOT simulation.finish_scenario_generation(first_request,(claimed->>'lease')::uuid,'completed',
  document||'{"id":"generated-forged"}'),'a document outside the server scope was stored';
 ASSERT NOT simulation.finish_scenario_generation(first_request,(claimed->>'lease')::uuid,'completed',
  document||'{"source":"https://attacker.example/"}');
 ASSERT simulation.finish_scenario_generation(first_request,(claimed->>'lease')::uuid,'completed',document);
 ASSERT NOT simulation.finish_scenario_generation(first_request,(claimed->>'lease')::uuid,'completed',document),
  'a completed job accepted a second result';
END $test$;
SET LOCAL ROLE web_test;
DO $test$ DECLARE viewed record; BEGIN
 SELECT * INTO STRICT viewed FROM simulation.author_scenario_generation(current_setting('test.gld_manager'),
  current_setting('test.gld_program')::uuid,current_setting('test.gld_first')::uuid);
 ASSERT viewed.state='completed' AND (viewed.document::jsonb)->>'title'='Synthetic generated draft';
 ASSERT simulation.author_request_scenario_generation(current_setting('test.gld_manager'),
  current_setting('test.gld_program')::uuid,current_setting('test.gld_second')::uuid,
  current_setting('test.gld_edition')::uuid,'lab-drafter',true)='created';
END $test$;
RESET ROLE;

-- Provider unavailability retries once, then fails without a document.
DO $test$
DECLARE claimed jsonb; second_request uuid:=current_setting('test.gld_second')::uuid;
BEGIN
 claimed:=simulation.claim_scenario_generation();
 ASSERT simulation.finish_scenario_generation(second_request,(claimed->>'lease')::uuid,'provider_unavailable',NULL);
 ASSERT (SELECT state='queued' AND attempts=1 FROM simulation.scenario_generation_job WHERE request_id=second_request);
 claimed:=simulation.claim_scenario_generation();
 ASSERT (SELECT count(*)=2 FROM agent_tools.laboratory_execution WHERE request_id=second_request),
  'each attempt receives its own tool authorization';
 ASSERT simulation.finish_scenario_generation(second_request,(claimed->>'lease')::uuid,'provider_unavailable',NULL);
 ASSERT (SELECT state='failed' AND failure='provider_unavailable' AND document IS NULL
  FROM simulation.scenario_generation_job WHERE request_id=second_request);
END $test$;

-- Revoked authority and expiry stop pending work before any provider call.
DO $test$
DECLARE manager record; revoked uuid:=gen_random_uuid(); stale uuid:=gen_random_uuid(); claimed jsonb;
BEGIN
 SELECT * INTO STRICT manager FROM identity.resolve_session(current_setting('test.gld_manager'));
 SET LOCAL ROLE web_test;
 ASSERT simulation.author_request_scenario_generation(current_setting('test.gld_manager'),
  current_setting('test.gld_program')::uuid,revoked,current_setting('test.gld_edition')::uuid,'lab-drafter',true)='created';
 RESET ROLE;
 DELETE FROM identity.platform_catalog_manager WHERE (tenant_id,user_id)=(manager.tenant_id,manager.user_id);
 claimed:=simulation.claim_scenario_generation();
 ASSERT claimed->>'skipped'='true' AND claimed->>'request_id'=revoked::text;
 ASSERT (SELECT state='failed' AND failure='unavailable' FROM simulation.scenario_generation_job WHERE request_id=revoked);
 INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES(manager.tenant_id,manager.user_id);

 SET LOCAL ROLE web_test;
 ASSERT simulation.author_request_scenario_generation(current_setting('test.gld_manager'),
  current_setting('test.gld_program')::uuid,stale,current_setting('test.gld_edition')::uuid,'lab-drafter',true)='created';
 RESET ROLE;
 UPDATE simulation.scenario_generation_job SET created_at=clock_timestamp()-interval '11 minutes',
  expires_at=clock_timestamp()-interval '1 minute' WHERE request_id=stale;
 ASSERT simulation.claim_scenario_generation() IS NULL;
 ASSERT (SELECT state='failed' AND failure='expired' FROM simulation.scenario_generation_job WHERE request_id=stale);
END $test$;

-- A refused lesson tool ends the attempt without a document or provider call.
DO $test$
DECLARE refused uuid:=gen_random_uuid(); claimed jsonb;
BEGIN
 SET LOCAL ROLE web_test;
 ASSERT simulation.author_request_scenario_generation(current_setting('test.gld_manager'),
  current_setting('test.gld_program')::uuid,refused,current_setting('test.gld_edition')::uuid,'lab-drafter',true)='created';
 RESET ROLE;
 claimed:=simulation.claim_scenario_generation();
 ASSERT claimed->>'request_id'=refused::text;
 ASSERT NOT simulation.finish_scenario_generation(refused,(claimed->>'lease')::uuid,'unavailable','{}'::jsonb);
 ASSERT simulation.finish_scenario_generation(refused,(claimed->>'lease')::uuid,'unavailable',NULL);
 ASSERT (SELECT state='failed' AND failure='unavailable' AND document IS NULL
  FROM simulation.scenario_generation_job WHERE request_id=refused);
END $test$;

ROLLBACK;

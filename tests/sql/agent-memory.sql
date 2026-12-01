\set ON_ERROR_STOP on
BEGIN;

DO $test$
BEGIN
 ASSERT NOT has_schema_privilege('public','agent_memory','USAGE');
 ASSERT NOT has_function_privilege('public',
  'agent_memory.remember_claim(text,uuid,uuid,smallint,uuid,smallint,jsonb)','EXECUTE');
 ASSERT NOT has_function_privilege('public','agent_memory.list_claims(text)','EXECUTE');
 ASSERT NOT has_function_privilege('public','agent_memory.focus_claim(text,uuid,uuid)','EXECUTE');
 ASSERT NOT has_function_privilege('public','agent_memory.forget_claim(text,uuid)','EXECUTE');
 ASSERT NOT has_function_privilege('public','agent_memory.expire_claims(integer)','EXECUTE');
 ASSERT NOT has_table_privilege('app_recovery_reader','agent_memory.claim',
  'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER');
 ASSERT NOT has_table_privilege('app_recovery_reader','agent_memory.claim_tombstone',
  'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER');
END $test$;

GRANT USAGE ON SCHEMA agent_memory TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION
 agent_memory.remember_claim(text,uuid,uuid,smallint,uuid,smallint,jsonb),
 agent_memory.list_claims(text),agent_memory.focus_claim(text,uuid,uuid),
 agent_memory.forget_claim(text,uuid),
 retrieval.verified_generation_claim(text,uuid,uuid,smallint) TO app_recovery_reader;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
 owner_token constant text:=repeat('d',64);foreign_token constant text:=repeat('e',64);
 strict_token constant text:=repeat('f',64);
 evidence constant uuid:='48480000-0000-4000-8000-000000000049';
 receipt constant uuid:='50500000-0000-4000-8000-000000000050';
 memory_id constant uuid:='64640000-0000-4000-8000-000000000001';
 second_id constant uuid:='64640000-0000-4000-8000-000000000002';
 source jsonb;listed jsonb;focused jsonb;
BEGIN
 source:=retrieval.verified_generation_claim(owner_token,evidence,receipt,1::smallint)->'source';
 ASSERT agent_memory.remember_claim(NULL,evidence,receipt,1::smallint,memory_id,30::smallint,source)='unauthenticated';
 ASSERT agent_memory.remember_claim(strict_token,evidence,receipt,1::smallint,memory_id,30::smallint,source)='restricted';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,0::smallint,memory_id,30::smallint,source)='invalid';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,memory_id,14::smallint,source)='invalid';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,memory_id,30::smallint,
  'null'::jsonb)='invalid';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,memory_id,30::smallint,
  source||'{"title":"changed"}'::jsonb)='stale';
 ASSERT agent_memory.remember_claim(foreign_token,evidence,receipt,1::smallint,memory_id,30::smallint,source)='not_found';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,memory_id,30::smallint,source)='created';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,memory_id,30::smallint,source)='replayed';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,memory_id,90::smallint,source)='conflict';
 ASSERT agent_memory.remember_claim(owner_token,evidence,receipt,1::smallint,second_id,30::smallint,source)='conflict';

 listed:=agent_memory.list_claims(owner_token);
 ASSERT listed->>'status'='found' AND jsonb_array_length(listed->'items')=1
  AND jsonb_array_length(listed->'unavailable')=0;
 ASSERT listed->'items'->0->>'id'=memory_id::text
  AND listed->'items'->0->>'evidence_id'=evidence::text
  AND listed->'items'->0->>'receipt_id'=receipt::text
  AND listed->'items'->0->>'ordinal'='1' AND listed->'items'->0->'source'=source;
 ASSERT NOT listed::text LIKE '%Qual é o conteúdo complementar?%'
  AND NOT listed::text LIKE '%Nota privada%' AND NOT listed->'items'->0 ? 'retention_days';
 focused:=agent_memory.focus_claim(owner_token,memory_id,evidence);
 ASSERT focused->>'status'='found' AND focused->'item'=listed->'items'->0;
 ASSERT agent_memory.focus_claim(owner_token,memory_id,gen_random_uuid())='{"status":"not_found"}'::jsonb;
 ASSERT agent_memory.focus_claim(foreign_token,memory_id,evidence)='{"status":"not_found"}'::jsonb;
 ASSERT agent_memory.list_claims(strict_token)='{"status":"restricted"}'::jsonb;
END $test$;
RESET ROLE;

UPDATE catalog.program SET listed=false WHERE program_id='recovery';
SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE listed jsonb;
BEGIN
 listed:=agent_memory.list_claims(repeat('d',64));
 ASSERT listed->>'status'='found' AND listed->'items'='[]'::jsonb
  AND jsonb_array_length(listed->'unavailable')=1;
 ASSERT listed->'unavailable'->0->>'id'='64640000-0000-4000-8000-000000000001'
  AND NOT listed->'unavailable'->0 ? 'source'
  AND NOT listed->'unavailable'->0 ? 'evidence_id'
  AND NOT listed->'unavailable'->0 ? 'receipt_id';
 ASSERT agent_memory.focus_claim(repeat('d',64),'64640000-0000-4000-8000-000000000001',
  '48480000-0000-4000-8000-000000000049')='{"status":"stale"}'::jsonb;
END $test$;
RESET ROLE;
UPDATE catalog.program SET listed=true WHERE program_id='recovery';

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
 source jsonb:=retrieval.verified_generation_claim(repeat('d',64),
  '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
 ASSERT agent_memory.forget_claim(repeat('d',64),'64640000-0000-4000-8000-000000000001')='deleted';
 ASSERT agent_memory.forget_claim(repeat('d',64),'64640000-0000-4000-8000-000000000001')='replayed';
 ASSERT agent_memory.focus_claim(repeat('d',64),'64640000-0000-4000-8000-000000000001',
  '48480000-0000-4000-8000-000000000049')='{"status":"not_found"}'::jsonb;
 ASSERT agent_memory.remember_claim(repeat('d',64),'48480000-0000-4000-8000-000000000049',
  '50500000-0000-4000-8000-000000000050',1::smallint,
  '64640000-0000-4000-8000-000000000001',30::smallint,source)='conflict';
 ASSERT agent_memory.remember_claim(repeat('d',64),'48480000-0000-4000-8000-000000000049',
  '50500000-0000-4000-8000-000000000050',1::smallint,
  '64640000-0000-4000-8000-000000000003',7::smallint,source)='created';
 ASSERT agent_memory.forget_claim(repeat('d',64),gen_random_uuid())='not_found';
END $test$;
RESET ROLE;
DO $test$
BEGIN
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim WHERE memory_id='64640000-0000-4000-8000-000000000001');
 ASSERT (SELECT array_agg(column_name::text ORDER BY ordinal_position)=
  ARRAY['tenant_id','learner_id','memory_id','job_id','claim_ordinal']::text[]
  FROM information_schema.columns WHERE table_schema='agent_memory' AND table_name='claim_tombstone');
END $test$;

-- Expiration is effective at read time before operator cleanup.
UPDATE agent_memory.claim SET created_at=clock_timestamp()-interval '2 seconds',
 expires_at=clock_timestamp()-interval '1 second'
WHERE memory_id='64640000-0000-4000-8000-000000000003';
SET LOCAL ROLE app_recovery_reader;
DO $test$
BEGIN
 ASSERT agent_memory.focus_claim(repeat('d',64),'64640000-0000-4000-8000-000000000003',
  '48480000-0000-4000-8000-000000000049')='{"status":"not_found"}'::jsonb;
 ASSERT agent_memory.list_claims(repeat('d',64))=
  '{"status":"found","items":[],"unavailable":[]}'::jsonb;
 ASSERT NOT has_function_privilege('app_recovery_reader','agent_memory.expire_claims(integer)','EXECUTE');
END $test$;
RESET ROLE;
DO $test$
BEGIN
 ASSERT agent_memory.expire_claims(1000)=1;
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim WHERE memory_id='64640000-0000-4000-8000-000000000003');
 ASSERT EXISTS(SELECT FROM agent_memory.claim_tombstone WHERE memory_id='64640000-0000-4000-8000-000000000003');
END $test$;

-- Late session loss rolls the candidate and the trigger mutation back.
CREATE FUNCTION pg_temp.expire_agent_memory_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $trigger$
BEGIN
 UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
 WHERE token_hash=public.digest(repeat('d',64),'sha256');
 RETURN NEW;
END $trigger$;
CREATE TRIGGER expire_agent_memory_session BEFORE INSERT ON agent_memory.claim
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_agent_memory_session();
SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
 source jsonb:=retrieval.verified_generation_claim(repeat('d',64),
  '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
 ASSERT agent_memory.remember_claim(repeat('d',64),'48480000-0000-4000-8000-000000000049',
  '50500000-0000-4000-8000-000000000050',1::smallint,
  '64640000-0000-4000-8000-000000000004',30::smallint,source)='unauthenticated';
END $test$;
RESET ROLE;
DROP TRIGGER expire_agent_memory_session ON agent_memory.claim;
DO $test$
BEGIN
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim WHERE memory_id='64640000-0000-4000-8000-000000000004');
 ASSERT EXISTS(SELECT FROM identity.session WHERE token_hash=public.digest(repeat('d',64),'sha256')
  AND expires_at>clock_timestamp());
END $test$;

-- The composite source-job FK and membership FK own payload/fence cleanup.
SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
 source jsonb:=retrieval.verified_generation_claim(repeat('d',64),
  '48480000-0000-4000-8000-000000000049','50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
 ASSERT agent_memory.remember_claim(repeat('d',64),'48480000-0000-4000-8000-000000000049',
  '50500000-0000-4000-8000-000000000050',1::smallint,
  '64640000-0000-4000-8000-000000000005',90::smallint,source)='created';
END $test$;
RESET ROLE;
SAVEPOINT before_agent_memory_job_delete;
DELETE FROM retrieval.generation_job
WHERE tenant_id='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
 AND learner_id='11111111-1111-4111-8111-111111111111'
 AND receipt_id='50500000-0000-4000-8000-000000000050';
DO $test$
BEGIN
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim WHERE memory_id='64640000-0000-4000-8000-000000000005');
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim_tombstone
  WHERE learner_id='11111111-1111-4111-8111-111111111111'),
  'job deletion cascades both active payload and source-bound fences';
END $test$;
ROLLBACK TO SAVEPOINT before_agent_memory_job_delete;
DELETE FROM identity.membership
WHERE tenant_id='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
 AND user_id='11111111-1111-4111-8111-111111111111';
DO $test$
BEGIN
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim
  WHERE learner_id='11111111-1111-4111-8111-111111111111');
 ASSERT NOT EXISTS(SELECT FROM agent_memory.claim_tombstone
  WHERE learner_id='11111111-1111-4111-8111-111111111111');
END $test$;

ROLLBACK;

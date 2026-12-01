BEGIN;

CREATE SCHEMA agent_tools;

-- Receipts retain the tool version and authorized attempt without recording the
-- bearer lease, question, excerpt, session hash or any model input.
CREATE TABLE agent_tools.execution (
 job_id uuid NOT NULL REFERENCES retrieval.generation_job(job_id) ON DELETE CASCADE,
 attempt_no smallint NOT NULL CHECK(attempt_no BETWEEN 1 AND 2),
 tool_id text NOT NULL CHECK(tool_id ~ '^[a-z][a-z0-9_.]{0,127}$'),
 tool_version smallint NOT NULL CHECK(tool_version>0),
 source_count smallint NOT NULL CHECK(source_count BETWEEN 0 AND 4),
 authorization_xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
 authorized_at timestamptz NOT NULL,
 executed_at timestamptz CHECK(executed_at>=authorized_at),
 PRIMARY KEY(job_id,attempt_no,tool_id,tool_version)
);

-- Keep the original worker entry point and grant. The claim provides job and
-- model metadata. Only the versioned tool below returns the excerpts.
CREATE OR REPLACE FUNCTION retrieval.claim_generation()
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE peek record;job retrieval.generation_job%ROWTYPE;session_deadline timestamptz;
 model record;sources jsonb;claimed_digest text;lease uuid;now_at timestamptz;
 lease_deadline timestamptz;source_locale text;
BEGIN
 PERFORM retrieval.expire_generation_jobs();
 FOR peek IN SELECT candidate.job_id,candidate.tenant_id,candidate.learner_id,candidate.session_hash
  FROM retrieval.generation_job candidate
  WHERE candidate.state='queued' OR (candidate.state='leased' AND candidate.lease_expires_at<=clock_timestamp()
   AND candidate.attempts<2)
  ORDER BY candidate.created_at,candidate.job_id LIMIT 32
 LOOP
  session_deadline:=NULL;
  IF NOT pg_try_advisory_xact_lock_shared(examination.learner_policy_key(peek.learner_id)) THEN CONTINUE;END IF;
  SELECT session.expires_at INTO session_deadline FROM identity.session session
  WHERE session.token_hash=peek.session_hash AND session.tenant_id=peek.tenant_id
   AND session.user_id=peek.learner_id AND session.revoked_at IS NULL
   AND session.expires_at>clock_timestamp()+interval '35 seconds' FOR SHARE;
  SELECT candidate.* INTO job FROM retrieval.generation_job candidate WHERE candidate.job_id=peek.job_id
   AND (candidate.state='queued' OR (candidate.state='leased' AND candidate.lease_expires_at<=clock_timestamp()
    AND candidate.attempts<2)) FOR UPDATE SKIP LOCKED;
  IF NOT FOUND THEN CONTINUE;END IF;
  IF session_deadline IS NULL OR job.expires_at<=clock_timestamp()+interval '35 seconds'
   OR job.session_hash IS DISTINCT FROM peek.session_hash THEN
   UPDATE retrieval.generation_job target SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,failure='unavailable',finished_at=clock_timestamp()
   WHERE target.job_id=job.job_id;CONTINUE;
  END IF;
  IF NOT pg_try_advisory_xact_lock_shared(hashtextextended(
   jsonb_build_array(job.tenant_id,job.learner_id,job.evidence_id)::text,48)) THEN CONTINUE;END IF;
  IF EXISTS(SELECT FROM examination.active_strict_attempt(job.learner_id)) THEN
   UPDATE retrieval.generation_job target SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,failure='unavailable',finished_at=clock_timestamp()
   WHERE target.job_id=job.job_id;CONTINUE;
  END IF;
  SELECT registry.* INTO model FROM retrieval.generation_model registry
  WHERE registry.model_id=job.model_id AND registry.provider_model=job.provider_model
   AND registry.provider_digest=job.provider_digest AND registry.enabled FOR SHARE;
  IF NOT FOUND THEN
   UPDATE retrieval.generation_job target SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,failure='unavailable',finished_at=clock_timestamp()
   WHERE target.job_id=job.job_id;CONTINUE;
  END IF;
  PERFORM set_config('learning.tenant',job.tenant_id::text,true),set_config('learning.user',job.learner_id::text,true);
  sources:=retrieval.generation_public_sources(job.tenant_id,job.learner_id,job.evidence_id);
  IF sources IS NULL THEN
   UPDATE retrieval.generation_job target SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,failure='unavailable',finished_at=clock_timestamp()
   WHERE target.job_id=job.job_id;CONTINUE;
  END IF;
  SELECT evidence.locale INTO source_locale FROM retrieval.evidence_set evidence WHERE
   (evidence.tenant_id,evidence.learner_id,evidence.evidence_id)=(job.tenant_id,job.learner_id,job.evidence_id);
  IF NOT FOUND THEN CONTINUE;END IF;
  claimed_digest:=encode(public.digest(convert_to(sources::text,'UTF8'),'sha256'),'hex');
  now_at:=clock_timestamp();lease:=gen_random_uuid();
  IF session_deadline<=now_at+interval '35 seconds' OR job.expires_at<=now_at+interval '35 seconds'
  THEN CONTINUE;END IF;
  lease_deadline:=now_at+interval '45 seconds';
  BEGIN
   DELETE FROM examination.web_request_permit permit WHERE permit.id=job.lease_id
    AND permit.tenant_id=job.tenant_id AND permit.learner_id=job.learner_id
    AND permit.session_hash=job.session_hash AND permit.expires_at<=now_at;
   INSERT INTO examination.web_request_permit(id,tenant_id,learner_id,session_hash,issued_at,expires_at)
   VALUES(lease,job.tenant_id,job.learner_id,job.session_hash,now_at,lease_deadline);
   UPDATE retrieval.generation_job target SET state='leased',attempts=target.attempts+1,
    lease_id=lease,lease_expires_at=lease_deadline,context_digest=claimed_digest WHERE target.job_id=job.job_id;
   INSERT INTO agent_tools.execution(job_id,attempt_no,tool_id,tool_version,source_count,authorized_at)
   VALUES(job.job_id,job.attempts+1,'learning.read_approved_passages',1,jsonb_array_length(sources),now_at);
   now_at:=clock_timestamp();
   IF lease_deadline<=now_at+interval '40 seconds'
    OR session_deadline<=now_at+interval '35 seconds' OR job.expires_at<=now_at+interval '35 seconds'
   THEN RAISE EXCEPTION 'claim authority expired' USING ERRCODE='P0051';END IF;
  EXCEPTION WHEN SQLSTATE 'P0051' THEN CONTINUE;END;
  RETURN jsonb_build_object('job_id',job.job_id,'lease',lease,'question',job.question,
   'locale',source_locale,'model_id',job.model_id,'provider_model',job.provider_model,
   'provider_digest',job.provider_digest);
 END LOOP;
 RETURN NULL;
END $f$;

CREATE FUNCTION retrieval.read_generation_sources(requested_job uuid,requested_lease uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 peek record;job retrieval.generation_job%ROWTYPE;
 session_deadline timestamptz;permit_deadline timestamptz;
 sources jsonb;current_digest text;checked_at timestamptz;
BEGIN
 IF requested_job IS NULL OR requested_lease IS NULL THEN RETURN NULL;END IF;
 SELECT candidate.tenant_id,candidate.learner_id,candidate.session_hash INTO peek
 FROM retrieval.generation_job candidate
 WHERE candidate.job_id=requested_job AND candidate.state='leased'
  AND candidate.lease_id=requested_lease AND candidate.lease_expires_at>clock_timestamp();
 IF NOT FOUND THEN RETURN NULL;END IF;

 -- Lock order matches generation finish: policy, session, job, evidence, model, permit.
 IF NOT pg_try_advisory_xact_lock_shared(examination.learner_policy_key(peek.learner_id))
 THEN RETURN NULL;END IF;
 SELECT session.expires_at INTO session_deadline FROM identity.session session
 WHERE session.token_hash=peek.session_hash AND session.tenant_id=peek.tenant_id
  AND session.user_id=peek.learner_id AND session.revoked_at IS NULL
  AND session.expires_at>clock_timestamp() FOR SHARE;
 IF NOT FOUND THEN RETURN NULL;END IF;
 SELECT candidate.* INTO job FROM retrieval.generation_job candidate
 WHERE candidate.job_id=requested_job AND candidate.state='leased'
  AND candidate.lease_id=requested_lease AND candidate.lease_expires_at>clock_timestamp()
  AND candidate.session_hash=peek.session_hash AND candidate.expires_at>clock_timestamp()
  AND candidate.purpose='grounded-generation/1' AND candidate.consented_at<=clock_timestamp()
 FOR UPDATE SKIP LOCKED;
 IF NOT FOUND THEN RETURN NULL;END IF;
 IF NOT pg_try_advisory_xact_lock_shared(hashtextextended(
   jsonb_build_array(job.tenant_id,job.learner_id,job.evidence_id)::text,48))
  OR EXISTS(SELECT FROM examination.active_strict_attempt(job.learner_id))
 THEN RETURN NULL;END IF;
 PERFORM FROM retrieval.generation_model model
 WHERE model.model_id=job.model_id AND model.provider_model=job.provider_model
  AND model.provider_digest=job.provider_digest AND model.enabled FOR SHARE;
 IF NOT FOUND THEN RETURN NULL;END IF;
 SELECT permit.expires_at INTO permit_deadline FROM examination.web_request_permit permit
 WHERE permit.id=requested_lease AND permit.tenant_id=job.tenant_id
  AND permit.learner_id=job.learner_id AND permit.session_hash=job.session_hash
  AND permit.expires_at>clock_timestamp() FOR SHARE;
 IF NOT FOUND THEN RETURN NULL;END IF;
 -- A claimant cannot read excerpts and roll back the only audit record.
 IF NOT EXISTS(SELECT FROM agent_tools.execution execution
  WHERE execution.job_id=job.job_id AND execution.attempt_no=job.attempts
   AND execution.tool_id='learning.read_approved_passages' AND execution.tool_version=1
   AND execution.authorization_xid IS DISTINCT FROM pg_current_xact_id_if_assigned()
 ) THEN RETURN NULL;END IF;

 PERFORM set_config('learning.tenant',job.tenant_id::text,true),
  set_config('learning.user',job.learner_id::text,true);
 sources:=retrieval.generation_public_sources(job.tenant_id,job.learner_id,job.evidence_id);
 IF sources IS NULL THEN RETURN NULL;END IF;
 current_digest:=encode(public.digest(convert_to(sources::text,'UTF8'),'sha256'),'hex');
 IF current_digest IS DISTINCT FROM job.context_digest THEN RETURN NULL;END IF;

 BEGIN
  checked_at:=clock_timestamp();
  -- The worker uses this window for the tool transport and bounded inference.
  IF least(permit_deadline,job.lease_expires_at,session_deadline,job.expires_at)
     <=checked_at+interval '35 seconds'
  THEN RETURN NULL;END IF;
  UPDATE agent_tools.execution execution SET executed_at=coalesce(execution.executed_at,checked_at)
  WHERE execution.job_id=job.job_id AND execution.attempt_no=job.attempts
   AND execution.tool_id='learning.read_approved_passages' AND execution.tool_version=1
   AND execution.source_count=jsonb_array_length(sources);
  IF NOT FOUND THEN RETURN NULL;END IF;
  IF least(permit_deadline,job.lease_expires_at,session_deadline,job.expires_at)
     <=clock_timestamp()+interval '35 seconds'
  THEN RAISE EXCEPTION 'tool authority expired' USING ERRCODE='P0051';END IF;
  RETURN sources;
 EXCEPTION WHEN SQLSTATE 'P0051' THEN RETURN NULL;END;
END $f$;

CREATE OR REPLACE FUNCTION retrieval.finish_generation(requested_job uuid,requested_lease uuid,
 completion_outcome text,generated_answer jsonb)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE peek record;job retrieval.generation_job%ROWTYPE;session_deadline timestamptz;
 sources jsonb;current_digest text;live_model text;result text;
 now_at timestamptz:=clock_timestamp();valid_authority boolean:=true;
BEGIN
 IF requested_job IS NULL OR requested_lease IS NULL OR completion_outcome IS NULL
  OR completion_outcome NOT IN ('completed','provider_unavailable','invalid_output') THEN RETURN 'invalid';END IF;
 IF completion_outcome='completed' THEN
  IF generated_answer IS NULL OR jsonb_typeof(generated_answer)='null'
   OR pg_column_size(generated_answer)>32768 THEN RETURN 'invalid';END IF;
 ELSIF generated_answer IS NOT NULL THEN RETURN 'invalid';END IF;
 SELECT candidate.tenant_id,candidate.learner_id,candidate.session_hash INTO peek
 FROM retrieval.generation_job candidate WHERE candidate.job_id=requested_job;
 IF NOT FOUND THEN RETURN 'not_found';END IF;
 IF NOT pg_try_advisory_xact_lock_shared(examination.learner_policy_key(peek.learner_id)) THEN RETURN 'busy';END IF;
 SELECT session.expires_at INTO session_deadline FROM identity.session session
 WHERE session.token_hash=peek.session_hash AND session.tenant_id=peek.tenant_id
  AND session.user_id=peek.learner_id AND session.revoked_at IS NULL AND session.expires_at>now_at FOR SHARE;
 SELECT candidate.* INTO job FROM retrieval.generation_job candidate
 WHERE candidate.job_id=requested_job AND candidate.state='leased'
  AND candidate.lease_id=requested_lease AND candidate.lease_expires_at>now_at FOR UPDATE;
 IF NOT FOUND THEN RETURN 'lost';END IF;
 IF NOT pg_try_advisory_xact_lock_shared(hashtextextended(
  jsonb_build_array(job.tenant_id,job.learner_id,job.evidence_id)::text,48)) THEN RETURN 'busy';END IF;
 IF session_deadline IS NULL OR job.expires_at<=now_at OR job.session_hash IS DISTINCT FROM peek.session_hash
  OR EXISTS(SELECT FROM examination.active_strict_attempt(job.learner_id))
 THEN valid_authority:=false;END IF;
 SELECT registry.model_id INTO live_model FROM retrieval.generation_model registry WHERE
  registry.model_id=job.model_id AND registry.provider_model=job.provider_model
  AND registry.provider_digest=job.provider_digest AND registry.enabled FOR SHARE;
 IF live_model IS NULL THEN valid_authority:=false;END IF;
 PERFORM set_config('learning.tenant',job.tenant_id::text,true),set_config('learning.user',job.learner_id::text,true);
 sources:=retrieval.generation_public_sources(job.tenant_id,job.learner_id,job.evidence_id);
 IF sources IS NULL THEN valid_authority:=false;
 ELSE current_digest:=encode(public.digest(convert_to(sources::text,'UTF8'),'sha256'),'hex');
  IF current_digest IS DISTINCT FROM job.context_digest THEN valid_authority:=false;END IF;
 END IF;
 now_at:=clock_timestamp();
 IF job.lease_expires_at<=now_at THEN RETURN 'lost';END IF;
 IF session_deadline IS NULL OR session_deadline<=now_at OR job.expires_at<=now_at
 THEN valid_authority:=false;END IF;
 BEGIN
  -- Keep the permit if a live worker tries completion before authorized execution.
  IF NOT EXISTS(SELECT FROM examination.web_request_permit permit
   WHERE permit.id=requested_lease AND permit.tenant_id=job.tenant_id
    AND permit.learner_id=job.learner_id AND permit.session_hash=job.session_hash
    AND permit.expires_at>clock_timestamp()
   FOR SHARE) THEN valid_authority:=false;END IF;
  IF valid_authority AND completion_outcome='completed' AND NOT EXISTS(
   SELECT FROM agent_tools.execution execution
   WHERE execution.job_id=job.job_id AND execution.attempt_no=job.attempts
    AND execution.tool_id='learning.read_approved_passages' AND execution.tool_version=1
    AND execution.executed_at IS NOT NULL
  ) THEN RETURN 'invalid';END IF;
  DELETE FROM examination.web_request_permit permit WHERE permit.id=requested_lease
   AND permit.tenant_id=job.tenant_id AND permit.learner_id=job.learner_id
   AND permit.session_hash=job.session_hash
   AND permit.expires_at>clock_timestamp();
  IF NOT FOUND THEN valid_authority:=false;END IF;
  now_at:=clock_timestamp();
  IF job.lease_expires_at<=now_at OR session_deadline IS NULL OR session_deadline<=now_at
   OR job.expires_at<=now_at THEN RAISE EXCEPTION 'finish authority expired' USING ERRCODE='P0051';END IF;
  IF NOT valid_authority THEN
   UPDATE retrieval.generation_job target SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,answer=NULL,failure='unavailable',finished_at=now_at
   WHERE target.job_id=job.job_id;result:='failed';
  ELSIF completion_outcome='completed' THEN
   UPDATE retrieval.generation_job target SET state='completed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,answer=generated_answer,failure=NULL,finished_at=now_at
   WHERE target.job_id=job.job_id;result:='completed';
  ELSE
   UPDATE retrieval.generation_job target SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,answer=NULL,failure=completion_outcome,finished_at=now_at
   WHERE target.job_id=job.job_id;result:='failed';
  END IF;
  now_at:=clock_timestamp();
  IF job.lease_expires_at<=now_at OR session_deadline<=now_at OR job.expires_at<=now_at
  THEN RAISE EXCEPTION 'finish authority expired' USING ERRCODE='P0051';END IF;
  RETURN result;
 EXCEPTION WHEN SQLSTATE 'P0051' THEN RETURN 'lost';END;
END $f$;

REVOKE ALL ON SCHEMA agent_tools FROM PUBLIC;
REVOKE ALL ON TABLE agent_tools.execution FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.read_generation_sources(uuid,uuid) FROM PUBLIC;

COMMIT;

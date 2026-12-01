BEGIN;

CREATE TABLE retrieval.generation_model (
    model_id text PRIMARY KEY CHECK(length(model_id) BETWEEN 1 AND 128 AND model_id=btrim(model_id)),
    provider_model text NOT NULL CHECK(length(provider_model) BETWEEN 1 AND 256 AND provider_model=btrim(provider_model)),
    provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
    enabled boolean NOT NULL DEFAULT false
);

CREATE TABLE retrieval.generation_job (
    job_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,learner_id uuid NOT NULL,evidence_id uuid NOT NULL,receipt_id uuid NOT NULL,
    request_digest bytea NOT NULL CHECK(octet_length(request_digest)=32),
    purpose text NOT NULL DEFAULT 'grounded-generation/1' CHECK(purpose='grounded-generation/1'),
    consented_at timestamptz NOT NULL,
    model_id text NOT NULL REFERENCES retrieval.generation_model(model_id),
    provider_model text NOT NULL,provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
    state text NOT NULL CHECK(state IN ('queued','leased','completed','failed')),
    question text CHECK(question IS NULL OR (char_length(question) BETWEEN 1 AND 512 AND pg_catalog.pg_column_size(question)<=4096)),
    session_hash bytea CHECK(session_hash IS NULL OR octet_length(session_hash)=32),
    attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 2),
    lease_id uuid,lease_expires_at timestamptz,
    context_digest text CHECK(context_digest IS NULL OR context_digest ~ '^[0-9a-f]{64}$'),
    answer jsonb CHECK(answer IS NULL OR pg_catalog.pg_column_size(answer)<=32768),
    failure text CHECK(failure IS NULL OR failure IN ('provider_unavailable','invalid_output','unavailable','expired')),
    created_at timestamptz NOT NULL,expires_at timestamptz NOT NULL CHECK(expires_at>created_at),finished_at timestamptz,
    UNIQUE(tenant_id,learner_id,receipt_id),
    FOREIGN KEY(tenant_id,learner_id,evidence_id)
        REFERENCES retrieval.evidence_set(tenant_id,learner_id,evidence_id) ON DELETE CASCADE,
    CHECK(
      (state='queued' AND question IS NOT NULL AND session_hash IS NOT NULL AND attempts=0
       AND lease_id IS NULL AND lease_expires_at IS NULL AND context_digest IS NULL
       AND answer IS NULL AND failure IS NULL AND finished_at IS NULL)
      OR (state='leased' AND question IS NOT NULL AND session_hash IS NOT NULL AND attempts BETWEEN 1 AND 2
       AND lease_id IS NOT NULL AND lease_expires_at IS NOT NULL AND context_digest IS NOT NULL
       AND answer IS NULL AND failure IS NULL AND finished_at IS NULL)
      OR (state='completed' AND question IS NULL AND session_hash IS NULL AND lease_id IS NULL
       AND lease_expires_at IS NULL AND context_digest IS NOT NULL AND answer IS NOT NULL
       AND failure IS NULL AND finished_at IS NOT NULL)
      OR (state='failed' AND question IS NULL AND session_hash IS NULL AND lease_id IS NULL
       AND lease_expires_at IS NULL AND answer IS NULL AND failure IS NOT NULL AND finished_at IS NOT NULL)
    )
);
CREATE UNIQUE INDEX one_pending_generation_per_learner ON retrieval.generation_job(learner_id)
WHERE state IN ('queued','leased');
CREATE INDEX generation_jobs_ready ON retrieval.generation_job(state,lease_expires_at,created_at,job_id)
WHERE state IN ('queued','leased');
CREATE INDEX generation_jobs_expiry ON retrieval.generation_job(expires_at,job_id)
WHERE state IN ('queued','leased','failed');
CREATE INDEX generation_jobs_evidence_owner
ON retrieval.generation_job(tenant_id,learner_id,evidence_id);
CREATE TABLE retrieval.generation_tombstone(
 tenant_id uuid NOT NULL,learner_id uuid NOT NULL,receipt_id uuid NOT NULL,
 PRIMARY KEY(tenant_id,learner_id,receipt_id),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE
);

CREATE FUNCTION retrieval.reserve_generation_receipts()
RETURNS trigger LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 IF EXISTS(SELECT FROM identity.membership membership WHERE
  (membership.tenant_id,membership.user_id)=(OLD.tenant_id,OLD.learner_id)) THEN
  INSERT INTO retrieval.generation_tombstone(tenant_id,learner_id,receipt_id)
  SELECT job.tenant_id,job.learner_id,job.receipt_id FROM retrieval.generation_job job WHERE
   (job.tenant_id,job.learner_id,job.evidence_id)=(OLD.tenant_id,OLD.learner_id,OLD.evidence_id)
  ON CONFLICT DO NOTHING;
 END IF;
 RETURN OLD;
END $f$;
CREATE TRIGGER reserve_generation_receipts_before_evidence_delete
BEFORE DELETE ON retrieval.evidence_set FOR EACH ROW EXECUTE FUNCTION retrieval.reserve_generation_receipts();

CREATE FUNCTION retrieval.generation_job_document(owner_tenant uuid,owner_learner uuid,requested_job uuid)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE stored retrieval.generation_job%ROWTYPE; document jsonb;
BEGIN
 SELECT job.* INTO stored FROM retrieval.generation_job job
 WHERE (job.tenant_id,job.learner_id,job.job_id)=(owner_tenant,owner_learner,requested_job);
 IF NOT FOUND THEN RETURN NULL; END IF;
 document:=jsonb_build_object('id',stored.receipt_id,'evidence_id',stored.evidence_id,
  'state',CASE WHEN stored.state='leased' THEN 'running' ELSE stored.state END,
  'model_id',stored.model_id,'provider_digest',stored.provider_digest,
  'purpose',stored.purpose,'created_at',stored.created_at);
 IF stored.answer IS NOT NULL THEN document:=document||jsonb_build_object('answer',stored.answer);END IF;
 IF stored.failure IS NOT NULL THEN document:=document||jsonb_build_object('failure',stored.failure);END IF;
 RETURN document;
END $f$;

CREATE FUNCTION retrieval.claim_generation()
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
   now_at:=clock_timestamp();
   IF lease_deadline<=now_at+interval '40 seconds'
    OR session_deadline<=now_at+interval '35 seconds' OR job.expires_at<=now_at+interval '35 seconds'
   THEN RAISE EXCEPTION 'claim authority expired' USING ERRCODE='P0051';END IF;
  EXCEPTION WHEN SQLSTATE 'P0051' THEN CONTINUE;END;
  RETURN jsonb_build_object('job_id',job.job_id,'lease',lease,'question',job.question,
   'locale',source_locale,'model_id',job.model_id,'provider_model',job.provider_model,
   'provider_digest',job.provider_digest,'sources',sources);
 END LOOP;
 RETURN NULL;
END $f$;

CREATE FUNCTION retrieval.generation_public_sources(owner_tenant uuid,owner_learner uuid,requested_evidence uuid)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 WITH context AS MATERIALIZED(
  SELECT retrieval.current_evidence_context(owner_tenant,owner_learner,requested_evidence) value
 ), lessons AS (
  SELECT source.value,source.ordinality FROM context
  CROSS JOIN LATERAL jsonb_array_elements(context.value->'sources') WITH ORDINALITY source(value,ordinality)
  WHERE source.value->>'kind'='lesson' ORDER BY source.ordinality LIMIT 4
 )
 SELECT CASE WHEN (SELECT value FROM context) IS NULL THEN NULL::jsonb ELSE coalesce(jsonb_agg(
  jsonb_build_object('citation','S'||(value->>'rank'),'source_id',value->'source_id',
   'revision',value->'revision','content_hash',value->'content_hash','title',left(value->>'title',256),
   'excerpt',left(value->>'excerpt',1024)) ORDER BY ordinality),'[]'::jsonb) END FROM lessons
$f$;

CREATE FUNCTION retrieval.expire_generation_jobs()
RETURNS integer LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE candidate record; changed integer:=0; now_at timestamptz:=clock_timestamp();
BEGIN
 FOR candidate IN SELECT job.* FROM retrieval.generation_job job
  WHERE job.state IN ('queued','leased','failed') AND (job.expires_at<=now_at OR
    (job.state='leased' AND job.lease_expires_at<=now_at AND job.attempts>=2))
  ORDER BY job.expires_at,job.job_id FOR UPDATE SKIP LOCKED LIMIT 64
 LOOP
  IF candidate.expires_at<=now_at THEN
   INSERT INTO retrieval.generation_tombstone(tenant_id,learner_id,receipt_id)
   VALUES(candidate.tenant_id,candidate.learner_id,candidate.receipt_id) ON CONFLICT DO NOTHING;
   DELETE FROM retrieval.generation_job job WHERE job.job_id=candidate.job_id;
  ELSE
   UPDATE retrieval.generation_job job SET state='failed',question=NULL,session_hash=NULL,
    lease_id=NULL,lease_expires_at=NULL,context_digest=NULL,answer=NULL,failure='expired',finished_at=now_at
   WHERE job.job_id=candidate.job_id;
  END IF;
  changed:=changed+1;
 END LOOP;
 RETURN changed;
END $f$;

CREATE FUNCTION retrieval.enqueue_generation(session_token text,requested_evidence uuid,requested_receipt uuid,
 requested_question text,requested_model text,consent boolean)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;manifest jsonb;model record;existing retrieval.generation_job%ROWTYPE;
 normalized_question text;fingerprint bytea;made uuid;now_at timestamptz;document jsonb;
 sources jsonb;current_digest text;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN jsonb_build_object('status','unauthenticated');
 ELSIF auth.status='restricted' THEN RETURN jsonb_build_object('status','restricted');END IF;
 IF requested_evidence IS NULL OR requested_receipt IS NULL OR requested_model IS NULL
  OR length(requested_model) NOT BETWEEN 1 AND 128 OR consent IS DISTINCT FROM true
  OR requested_question IS NULL THEN RETURN jsonb_build_object('status','invalid');END IF;
 normalized_question:=btrim(requested_question,E' \t\n\r');
 IF char_length(normalized_question) NOT BETWEEN 1 AND 512 OR pg_column_size(normalized_question)>4096
 THEN RETURN jsonb_build_object('status','invalid');END IF;
 PERFORM pg_advisory_xact_lock_shared(hashtextextended(
  jsonb_build_array(auth.tenant_id,auth.learner_id,requested_evidence)::text,48));
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(auth.learner_id::text,50));
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF EXISTS(SELECT FROM retrieval.evidence_tombstone t WHERE
  (t.tenant_id,t.learner_id,t.evidence_id)=(auth.tenant_id,auth.learner_id,requested_evidence))
 THEN RETURN jsonb_build_object('status','gone');END IF;
 IF NOT EXISTS(SELECT FROM retrieval.evidence_set e WHERE
  (e.tenant_id,e.learner_id,e.evidence_id)=(auth.tenant_id,auth.learner_id,requested_evidence))
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 manifest:=retrieval.current_evidence_set(auth.tenant_id,auth.learner_id,requested_evidence);
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF manifest IS NULL THEN RETURN jsonb_build_object('status','stale');END IF;
 IF EXISTS(SELECT FROM retrieval.generation_tombstone t WHERE
  (t.tenant_id,t.learner_id,t.receipt_id)=(auth.tenant_id,auth.learner_id,requested_receipt))
 THEN RETURN jsonb_build_object('status','gone');END IF;
 fingerprint:=public.digest(convert_to(jsonb_build_array(requested_evidence,normalized_question,
  requested_model,'grounded-generation/1','ranked-prefix/1',true)::text,'UTF8'),'sha256');
 SELECT job.* INTO existing FROM retrieval.generation_job job WHERE
  (job.tenant_id,job.learner_id,job.receipt_id)=(auth.tenant_id,auth.learner_id,requested_receipt) FOR UPDATE;
 IF FOUND THEN
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
   s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
  IF existing.evidence_id<>requested_evidence OR existing.request_digest<>fingerprint
  THEN RETURN jsonb_build_object('status','conflict');END IF;
  IF existing.state IN ('queued','leased','failed') AND existing.expires_at<=clock_timestamp() THEN
   INSERT INTO retrieval.generation_tombstone(tenant_id,learner_id,receipt_id)
   VALUES(existing.tenant_id,existing.learner_id,existing.receipt_id) ON CONFLICT DO NOTHING;
   DELETE FROM retrieval.generation_job job WHERE job.job_id=existing.job_id;
   RETURN jsonb_build_object('status','gone');
  END IF;
  IF existing.state='completed' THEN
   sources:=retrieval.generation_public_sources(auth.tenant_id,auth.learner_id,requested_evidence);
   current_digest:=encode(public.digest(convert_to(sources::text,'UTF8'),'sha256'),'hex');
   IF sources IS NULL OR current_digest IS DISTINCT FROM existing.context_digest
   THEN RETURN jsonb_build_object('status','stale');END IF;
  END IF;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
   s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
  RETURN jsonb_build_object('status','replayed','job',retrieval.generation_job_document(
   auth.tenant_id,auth.learner_id,existing.job_id));
 END IF;
 SELECT m.* INTO model FROM retrieval.generation_model m
 WHERE m.model_id=requested_model AND m.enabled FOR SHARE;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF model.model_id IS NULL THEN RETURN jsonb_build_object('status','unavailable');END IF;
 IF EXISTS(SELECT FROM retrieval.generation_job job WHERE job.learner_id=auth.learner_id
  AND job.state IN ('queued','leased')) THEN RETURN jsonb_build_object('status','busy');END IF;
 BEGIN
  now_at:=clock_timestamp();
  INSERT INTO retrieval.generation_job(tenant_id,learner_id,evidence_id,receipt_id,request_digest,
   consented_at,model_id,provider_model,provider_digest,state,question,session_hash,created_at,expires_at)
  VALUES(auth.tenant_id,auth.learner_id,requested_evidence,requested_receipt,fingerprint,now_at,
   model.model_id,model.provider_model,model.provider_digest,'queued',normalized_question,
   public.digest(session_token,'sha256'),now_at,now_at+interval '10 minutes') RETURNING job_id INTO made;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
   s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0050';END IF;
  document:=retrieval.generation_job_document(auth.tenant_id,auth.learner_id,made);
  RETURN jsonb_build_object('status','accepted','job',document);
 EXCEPTION WHEN SQLSTATE 'P0050' THEN RETURN jsonb_build_object('status','unauthenticated');
  WHEN unique_violation THEN RETURN jsonb_build_object('status','busy');END;
END $f$;

CREATE FUNCTION retrieval.read_generation(session_token text,requested_evidence uuid,requested_receipt uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;stored retrieval.generation_job%ROWTYPE;manifest jsonb;
 sources jsonb;digest text;document jsonb;stored_found boolean;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status='unauthenticated' THEN RETURN jsonb_build_object('status','unauthenticated');
 ELSIF auth.status='restricted' THEN RETURN jsonb_build_object('status','restricted');END IF;
 IF requested_evidence IS NULL OR requested_receipt IS NULL THEN RETURN jsonb_build_object('status','invalid');END IF;
 PERFORM pg_advisory_xact_lock_shared(hashtextextended(
  jsonb_build_array(auth.tenant_id,auth.learner_id,requested_evidence)::text,48));
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF EXISTS(SELECT FROM retrieval.evidence_tombstone t WHERE
  (t.tenant_id,t.learner_id,t.evidence_id)=(auth.tenant_id,auth.learner_id,requested_evidence))
 THEN RETURN jsonb_build_object('status','gone');END IF;
 manifest:=retrieval.current_evidence_set(auth.tenant_id,auth.learner_id,requested_evidence);
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF manifest IS NULL THEN
  IF EXISTS(SELECT FROM retrieval.evidence_set e WHERE
   (e.tenant_id,e.learner_id,e.evidence_id)=(auth.tenant_id,auth.learner_id,requested_evidence))
  THEN RETURN jsonb_build_object('status','stale');ELSE RETURN jsonb_build_object('status','not_found');END IF;
 END IF;
 SELECT job.* INTO stored FROM retrieval.generation_job job WHERE
  (job.tenant_id,job.learner_id,job.evidence_id,job.receipt_id)=
  (auth.tenant_id,auth.learner_id,requested_evidence,requested_receipt) FOR UPDATE;
 stored_found:=FOUND;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF NOT stored_found THEN
  IF EXISTS(SELECT FROM retrieval.generation_tombstone tombstone WHERE
   (tombstone.tenant_id,tombstone.learner_id,tombstone.receipt_id)=
   (auth.tenant_id,auth.learner_id,requested_receipt))
  THEN RETURN jsonb_build_object('status','gone');END IF;
  RETURN jsonb_build_object('status','not_found');
 END IF;
 IF stored.state IN ('queued','leased','failed') AND stored.expires_at<=clock_timestamp() THEN
  INSERT INTO retrieval.generation_tombstone(tenant_id,learner_id,receipt_id)
  VALUES(stored.tenant_id,stored.learner_id,stored.receipt_id) ON CONFLICT DO NOTHING;
  DELETE FROM retrieval.generation_job job WHERE job.job_id=stored.job_id;
  RETURN jsonb_build_object('status','gone');
 END IF;
 IF stored.state='completed' THEN
  sources:=retrieval.generation_public_sources(auth.tenant_id,auth.learner_id,requested_evidence);
  digest:=encode(public.digest(convert_to(sources::text,'UTF8'),'sha256'),'hex');
 END IF;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s WHERE
  s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
  AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 IF stored.state='completed' AND (sources IS NULL OR digest IS DISTINCT FROM stored.context_digest)
 THEN RETURN jsonb_build_object('status','stale');END IF;
 document:=retrieval.generation_job_document(auth.tenant_id,auth.learner_id,stored.job_id);
 RETURN jsonb_build_object('status','found','job',document);
END $f$;

CREATE FUNCTION retrieval.finish_generation(requested_job uuid,requested_lease uuid,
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
 IF session_deadline IS NULL OR job.expires_at<=now_at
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
  DELETE FROM examination.web_request_permit permit WHERE permit.id=requested_lease
   AND permit.tenant_id=job.tenant_id AND permit.learner_id=job.learner_id
   AND permit.session_hash=job.session_hash;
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

REVOKE ALL ON retrieval.generation_model,retrieval.generation_job,retrieval.generation_tombstone FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.generation_job_document(uuid,uuid,uuid),
 retrieval.reserve_generation_receipts(),retrieval.generation_public_sources(uuid,uuid,uuid),
 retrieval.expire_generation_jobs(),
 retrieval.enqueue_generation(text,uuid,uuid,text,text,boolean),retrieval.read_generation(text,uuid,uuid),
 retrieval.claim_generation(),retrieval.finish_generation(uuid,uuid,text,jsonb) FROM PUBLIC;

COMMIT;

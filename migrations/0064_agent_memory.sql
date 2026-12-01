BEGIN;

CREATE SCHEMA agent_memory;
REVOKE ALL ON SCHEMA agent_memory FROM PUBLIC;

-- Include every provenance coordinate in the referenced key so a memory row
-- cannot be rebound to another owner's receipt or evidence set.
CREATE UNIQUE INDEX generation_job_agent_memory_source
ON retrieval.generation_job(job_id,tenant_id,learner_id,evidence_id,receipt_id);

CREATE TABLE agent_memory.claim(
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 memory_id uuid NOT NULL,
 evidence_id uuid NOT NULL,
 receipt_id uuid NOT NULL,
 job_id uuid NOT NULL,
 claim_ordinal smallint NOT NULL CHECK(claim_ordinal BETWEEN 1 AND 2),
 retention_days smallint NOT NULL CHECK(retention_days IN (7,30,90)),
 source_text text NOT NULL CHECK(length(btrim(source_text)) BETWEEN 1 AND 250),
 source_quote text NOT NULL CHECK(char_length(source_quote) BETWEEN 5 AND 200),
 source_title text NOT NULL CHECK(length(btrim(source_title)) BETWEEN 1 AND 256),
 source_id uuid NOT NULL,
 source_revision integer NOT NULL CHECK(source_revision>0),
 source_locale text NOT NULL CHECK(source_locale IN ('en-US','pt-BR')),
 source_content_hash text NOT NULL CHECK(source_content_hash ~ '^[0-9a-f]{64}$'),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 expires_at timestamptz NOT NULL,
 PRIMARY KEY(tenant_id,learner_id,memory_id),
 UNIQUE(job_id,claim_ordinal),
 FOREIGN KEY(tenant_id,learner_id)
  REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 FOREIGN KEY(tenant_id,learner_id,evidence_id)
  REFERENCES retrieval.evidence_set(tenant_id,learner_id,evidence_id) ON DELETE CASCADE,
 FOREIGN KEY(job_id,tenant_id,learner_id,evidence_id,receipt_id)
  REFERENCES retrieval.generation_job(job_id,tenant_id,learner_id,evidence_id,receipt_id)
  ON DELETE CASCADE,
 CHECK(expires_at>created_at)
);
CREATE INDEX agent_memory_claims_by_owner
ON agent_memory.claim(tenant_id,learner_id,created_at DESC,memory_id);
CREATE INDEX agent_memory_claims_by_expiry
ON agent_memory.claim(expires_at,job_id,claim_ordinal,memory_id);
ALTER TABLE agent_memory.claim ENABLE ROW LEVEL SECURITY;
CREATE POLICY own_agent_memory_claims ON agent_memory.claim USING(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

-- A forgotten or expired claim keeps no source payload. Its exact nonce stays
-- fenced while the source job exists; a fresh nonce can express new consent.
CREATE TABLE agent_memory.claim_tombstone(
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 memory_id uuid NOT NULL,
 job_id uuid NOT NULL,
 claim_ordinal smallint NOT NULL CHECK(claim_ordinal BETWEEN 1 AND 2),
 PRIMARY KEY(tenant_id,learner_id,memory_id),
 FOREIGN KEY(tenant_id,learner_id)
  REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 FOREIGN KEY(job_id,tenant_id,learner_id)
  REFERENCES retrieval.generation_job(job_id,tenant_id,learner_id) ON DELETE CASCADE
);
ALTER TABLE agent_memory.claim_tombstone ENABLE ROW LEVEL SECURITY;
CREATE POLICY own_agent_memory_tombstones ON agent_memory.claim_tombstone USING(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

CREATE FUNCTION agent_memory.remember_claim(
 session_token text,requested_evidence uuid,requested_receipt uuid,requested_ordinal smallint,
 requested_memory uuid,requested_retention smallint,expected_source jsonb
)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;resolved jsonb;source jsonb;source_job uuid;stored agent_memory.claim%ROWTYPE;
 active_slot agent_memory.claim%ROWTYPE;now_at timestamptz;outcome text;
BEGIN
 -- Write authority precedes every source, row, and normalized-owner lock.
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;
 IF requested_evidence IS NULL OR requested_receipt IS NULL OR requested_memory IS NULL
  OR requested_ordinal IS NULL OR requested_ordinal NOT BETWEEN 1 AND 2
  OR requested_retention IS NULL OR requested_retention NOT IN (7,30,90)
  OR expected_source IS NULL OR jsonb_typeof(expected_source) IS DISTINCT FROM 'object'
  OR pg_column_size(expected_source)>8192
 THEN RETURN 'invalid';END IF;
 IF (SELECT count(*) FROM jsonb_object_keys(expected_source))<>7
  OR jsonb_typeof(expected_source->'text') IS DISTINCT FROM 'string'
  OR jsonb_typeof(expected_source->'quote') IS DISTINCT FROM 'string'
  OR jsonb_typeof(expected_source->'title') IS DISTINCT FROM 'string'
  OR jsonb_typeof(expected_source->'source_id') IS DISTINCT FROM 'string'
  OR jsonb_typeof(expected_source->'revision') IS DISTINCT FROM 'number'
  OR jsonb_typeof(expected_source->'locale') IS DISTINCT FROM 'string'
  OR jsonb_typeof(expected_source->'content_hash') IS DISTINCT FROM 'string'
 THEN RETURN 'invalid';END IF;

 resolved:=retrieval.verified_generation_claim(
  session_token,requested_evidence,requested_receipt,requested_ordinal);
 IF resolved->>'status' IS DISTINCT FROM 'found' THEN RETURN resolved->>'status';END IF;
 source:=resolved->'source';
 IF source IS DISTINCT FROM expected_source THEN RETURN 'stale';END IF;
 SELECT job.job_id INTO source_job FROM retrieval.generation_job job
 WHERE (job.tenant_id,job.learner_id,job.evidence_id,job.receipt_id)=
  (auth.tenant_id,auth.learner_id,requested_evidence,requested_receipt)
  AND job.state='completed' FOR KEY SHARE;
 IF NOT FOUND THEN RETURN 'not_found';END IF;

 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(auth.learner_id::text,64));
  now_at:=clock_timestamp();
  IF auth.expires_at<=now_at OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>now_at AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0064';END IF;

  IF EXISTS(SELECT FROM agent_memory.claim_tombstone tombstone
   WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.memory_id)=
    (auth.tenant_id,auth.learner_id,requested_memory))
  THEN RETURN 'conflict';END IF;
  SELECT claim.* INTO stored FROM agent_memory.claim claim
  WHERE (claim.tenant_id,claim.learner_id,claim.memory_id)=
   (auth.tenant_id,auth.learner_id,requested_memory) FOR UPDATE;
  IF FOUND AND (stored.job_id<>source_job OR stored.claim_ordinal<>requested_ordinal) THEN
   RETURN 'conflict';
  ELSIF FOUND AND stored.expires_at<=now_at THEN
   INSERT INTO agent_memory.claim_tombstone(
    tenant_id,learner_id,memory_id,job_id,claim_ordinal)
   VALUES(stored.tenant_id,stored.learner_id,stored.memory_id,stored.job_id,stored.claim_ordinal)
   ON CONFLICT DO NOTHING;
   DELETE FROM agent_memory.claim claim WHERE
    (claim.tenant_id,claim.learner_id,claim.memory_id)=
    (stored.tenant_id,stored.learner_id,stored.memory_id);
   RETURN 'conflict';
  END IF;

  IF stored.memory_id IS NOT NULL THEN
   IF stored.evidence_id=requested_evidence AND stored.receipt_id=requested_receipt
    AND stored.job_id=source_job AND stored.claim_ordinal=requested_ordinal
    AND stored.retention_days=requested_retention
    AND stored.source_text=source->>'text' AND stored.source_quote=source->>'quote'
    AND stored.source_title=source->>'title' AND stored.source_id=(source->>'source_id')::uuid
    AND stored.source_revision=analytics.safe_u32(source->'revision')
    AND stored.source_locale=source->>'locale'
    AND stored.source_content_hash=source->>'content_hash'
   THEN RETURN 'replayed';ELSE RETURN 'conflict';END IF;
  END IF;
  SELECT claim.* INTO active_slot FROM agent_memory.claim claim
  WHERE claim.job_id=source_job AND claim.claim_ordinal=requested_ordinal FOR UPDATE;
  IF FOUND THEN
   IF active_slot.expires_at>now_at THEN RETURN 'conflict';END IF;
   INSERT INTO agent_memory.claim_tombstone(
    tenant_id,learner_id,memory_id,job_id,claim_ordinal)
   VALUES(active_slot.tenant_id,active_slot.learner_id,active_slot.memory_id,
          active_slot.job_id,active_slot.claim_ordinal) ON CONFLICT DO NOTHING;
   DELETE FROM agent_memory.claim claim WHERE claim.job_id=source_job
    AND claim.claim_ordinal=requested_ordinal;
  END IF;
  IF (SELECT count(*) FROM agent_memory.claim claim
      WHERE claim.learner_id=auth.learner_id AND claim.expires_at>now_at)>=24
  THEN RETURN 'quota';END IF;

  INSERT INTO agent_memory.claim(
   tenant_id,learner_id,memory_id,evidence_id,receipt_id,job_id,claim_ordinal,
   retention_days,source_text,source_quote,source_title,source_id,source_revision,
   source_locale,source_content_hash,created_at,expires_at)
  VALUES(auth.tenant_id,auth.learner_id,requested_memory,requested_evidence,
   requested_receipt,source_job,requested_ordinal,requested_retention,source->>'text',
   source->>'quote',source->>'title',(source->>'source_id')::uuid,
   analytics.safe_u32(source->'revision')::integer,source->>'locale',
   source->>'content_hash',now_at,now_at+make_interval(days=>requested_retention));
  outcome:='created';
  resolved:=retrieval.verified_generation_claim(
   session_token,requested_evidence,requested_receipt,requested_ordinal);
  IF resolved->>'status' IS DISTINCT FROM 'found' OR resolved->'source' IS DISTINCT FROM source
  THEN RAISE EXCEPTION 'source changed' USING ERRCODE='P0065';END IF;
  now_at:=clock_timestamp();
  IF auth.expires_at<=now_at OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>now_at AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0064';END IF;
 EXCEPTION
  WHEN SQLSTATE 'P0064' THEN RETURN 'unauthenticated';
  WHEN SQLSTATE 'P0065' THEN
   RETURN CASE WHEN resolved->>'status'='found' THEN 'stale' ELSE resolved->>'status' END;
  WHEN unique_violation THEN RETURN 'conflict';
 END;
 RETURN outcome;
END $f$;

CREATE FUNCTION agent_memory.forget_claim(session_token text,requested_memory uuid)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;stored agent_memory.claim%ROWTYPE;fence agent_memory.claim_tombstone%ROWTYPE;
 source_job uuid;now_at timestamptz;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;
 IF requested_memory IS NULL THEN RETURN 'invalid';END IF;

 SELECT claim.* INTO stored FROM agent_memory.claim claim
 WHERE (claim.tenant_id,claim.learner_id,claim.memory_id)=
  (auth.tenant_id,auth.learner_id,requested_memory);
 IF FOUND THEN source_job:=stored.job_id;
 ELSE
  SELECT tombstone.* INTO fence FROM agent_memory.claim_tombstone tombstone
  WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.memory_id)=
   (auth.tenant_id,auth.learner_id,requested_memory);
  IF NOT FOUND THEN RETURN 'not_found';END IF;
  source_job:=fence.job_id;
 END IF;
 PERFORM FROM retrieval.generation_job job WHERE job.job_id=source_job
  AND (job.tenant_id,job.learner_id)=(auth.tenant_id,auth.learner_id) FOR KEY SHARE;
 IF NOT FOUND THEN RETURN 'not_found';END IF;

 BEGIN
  PERFORM pg_advisory_xact_lock(hashtextextended(auth.learner_id::text,64));
  now_at:=clock_timestamp();
  IF auth.expires_at<=now_at OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>now_at AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0064';END IF;
  IF EXISTS(SELECT FROM agent_memory.claim_tombstone tombstone
   WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.memory_id)=
    (auth.tenant_id,auth.learner_id,requested_memory))
  THEN RETURN 'replayed';END IF;
  SELECT claim.* INTO stored FROM agent_memory.claim claim
  WHERE (claim.tenant_id,claim.learner_id,claim.memory_id)=
   (auth.tenant_id,auth.learner_id,requested_memory) FOR UPDATE;
  IF NOT FOUND THEN RETURN 'not_found';END IF;
  INSERT INTO agent_memory.claim_tombstone(
   tenant_id,learner_id,memory_id,job_id,claim_ordinal)
  VALUES(stored.tenant_id,stored.learner_id,stored.memory_id,stored.job_id,stored.claim_ordinal);
  DELETE FROM agent_memory.claim claim WHERE
   (claim.tenant_id,claim.learner_id,claim.memory_id)=
   (stored.tenant_id,stored.learner_id,stored.memory_id);
  now_at:=clock_timestamp();
  IF auth.expires_at<=now_at OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>now_at AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0064';END IF;
 EXCEPTION WHEN SQLSTATE 'P0064' THEN RETURN 'unauthenticated';END;
 RETURN 'deleted';
END $f$;

CREATE FUNCTION agent_memory.list_claims(session_token text)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;stored agent_memory.claim%ROWTYPE;current_claim agent_memory.claim%ROWTYPE;
 resolved jsonb;source jsonb;item jsonb;
 items jsonb:='[]'::jsonb;unavailable jsonb:='[]'::jsonb;now_at timestamptz:=clock_timestamp();
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status='unauthenticated' THEN RETURN jsonb_build_object('status','unauthenticated');
 ELSIF auth.status='restricted' THEN RETURN jsonb_build_object('status','restricted');END IF;
 FOR stored IN SELECT claim.* FROM agent_memory.claim claim
  WHERE (claim.tenant_id,claim.learner_id)=(auth.tenant_id,auth.learner_id)
   AND claim.created_at<=now_at AND claim.expires_at>now_at
  ORDER BY claim.job_id,claim.claim_ordinal LIMIT 24
 LOOP
  resolved:=retrieval.verified_generation_claim(
   session_token,stored.evidence_id,stored.receipt_id,stored.claim_ordinal);
  IF resolved->>'status' IN ('unauthenticated','restricted') THEN
   RETURN jsonb_build_object('status',resolved->>'status');
  END IF;
  SELECT claim.* INTO current_claim FROM agent_memory.claim claim
  WHERE (claim.tenant_id,claim.learner_id,claim.memory_id)=
    (stored.tenant_id,stored.learner_id,stored.memory_id)
   AND (claim.job_id,claim.evidence_id,claim.receipt_id,claim.claim_ordinal)=
    (stored.job_id,stored.evidence_id,stored.receipt_id,stored.claim_ordinal)
   AND (claim.created_at,claim.expires_at)=(stored.created_at,stored.expires_at)
   AND claim.created_at<=clock_timestamp() AND claim.expires_at>clock_timestamp()
   AND NOT EXISTS(SELECT FROM agent_memory.claim_tombstone tombstone
    WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.memory_id)=
     (claim.tenant_id,claim.learner_id,claim.memory_id));
  IF NOT FOUND THEN CONTINUE;END IF;
  source:=jsonb_build_object(
   'text',current_claim.source_text,'quote',current_claim.source_quote,
   'title',current_claim.source_title,'source_id',current_claim.source_id,
   'revision',current_claim.source_revision,'locale',current_claim.source_locale,
   'content_hash',current_claim.source_content_hash);
  IF resolved->>'status'='found' AND resolved->'source'=source THEN
   item:=jsonb_build_object(
    'id',current_claim.memory_id,'evidence_id',current_claim.evidence_id,
    'receipt_id',current_claim.receipt_id,'ordinal',current_claim.claim_ordinal,
    'created_at',current_claim.created_at,'expires_at',current_claim.expires_at,'source',source);
   items:=items||jsonb_build_array(item);
  ELSE
   unavailable:=unavailable||jsonb_build_array(jsonb_build_object(
    'id',current_claim.memory_id,'created_at',current_claim.created_at,
    'expires_at',current_claim.expires_at));
  END IF;
 END LOOP;
 now_at:=clock_timestamp();
 SELECT coalesce(jsonb_agg(candidate.value ORDER BY
   (candidate.value->>'created_at')::timestamptz DESC,candidate.value->>'id' DESC),'[]'::jsonb)
 INTO items FROM jsonb_array_elements(items) candidate(value)
 WHERE (candidate.value->>'created_at')::timestamptz<=now_at
  AND (candidate.value->>'expires_at')::timestamptz>now_at;
 SELECT coalesce(jsonb_agg(candidate.value ORDER BY
   (candidate.value->>'created_at')::timestamptz DESC,candidate.value->>'id' DESC),'[]'::jsonb)
 INTO unavailable FROM jsonb_array_elements(unavailable) candidate(value)
 WHERE (candidate.value->>'created_at')::timestamptz<=now_at
  AND (candidate.value->>'expires_at')::timestamptz>now_at;
 IF auth.expires_at<=now_at OR NOT EXISTS(SELECT FROM identity.session session
  WHERE session.token_hash=public.digest(session_token,'sha256')
   AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
   AND session.expires_at>now_at AND session.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 RETURN jsonb_build_object('status','found','items',items,'unavailable',unavailable);
END $f$;

CREATE FUNCTION agent_memory.focus_claim(
 session_token text,requested_memory uuid,requested_evidence uuid
)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;stored agent_memory.claim%ROWTYPE;current_claim agent_memory.claim%ROWTYPE;
 resolved jsonb;source jsonb;item jsonb;
 now_at timestamptz:=clock_timestamp();
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status='unauthenticated' THEN RETURN jsonb_build_object('status','unauthenticated');
 ELSIF auth.status='restricted' THEN RETURN jsonb_build_object('status','restricted');END IF;
 IF requested_memory IS NULL OR requested_evidence IS NULL
 THEN RETURN jsonb_build_object('status','invalid');END IF;
 SELECT claim.* INTO stored FROM agent_memory.claim claim
 WHERE (claim.tenant_id,claim.learner_id,claim.memory_id,claim.evidence_id)=
  (auth.tenant_id,auth.learner_id,requested_memory,requested_evidence);
 IF NOT FOUND OR stored.expires_at<=now_at
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 resolved:=retrieval.verified_generation_claim(
  session_token,stored.evidence_id,stored.receipt_id,stored.claim_ordinal);
 IF resolved->>'status' IS DISTINCT FROM 'found' THEN RETURN resolved;END IF;
 now_at:=clock_timestamp();
 SELECT claim.* INTO current_claim FROM agent_memory.claim claim
 WHERE (claim.tenant_id,claim.learner_id,claim.memory_id,claim.evidence_id)=
   (stored.tenant_id,stored.learner_id,stored.memory_id,stored.evidence_id)
  AND (claim.job_id,claim.receipt_id,claim.claim_ordinal)=
   (stored.job_id,stored.receipt_id,stored.claim_ordinal)
  AND (claim.created_at,claim.expires_at)=(stored.created_at,stored.expires_at)
  AND claim.created_at<=now_at AND claim.expires_at>now_at
  AND NOT EXISTS(SELECT FROM agent_memory.claim_tombstone tombstone
   WHERE (tombstone.tenant_id,tombstone.learner_id,tombstone.memory_id)=
    (claim.tenant_id,claim.learner_id,claim.memory_id));
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found');END IF;
 source:=jsonb_build_object(
  'text',current_claim.source_text,'quote',current_claim.source_quote,
  'title',current_claim.source_title,'source_id',current_claim.source_id,
  'revision',current_claim.source_revision,'locale',current_claim.source_locale,
  'content_hash',current_claim.source_content_hash);
 IF resolved->'source' IS DISTINCT FROM source
 THEN RETURN jsonb_build_object('status','stale');END IF;
 item:=jsonb_build_object(
  'id',current_claim.memory_id,'evidence_id',current_claim.evidence_id,
  'receipt_id',current_claim.receipt_id,'ordinal',current_claim.claim_ordinal,
  'created_at',current_claim.created_at,'expires_at',current_claim.expires_at,'source',source);
 now_at:=clock_timestamp();
 IF current_claim.created_at>now_at OR current_claim.expires_at<=now_at
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 IF auth.expires_at<=now_at OR NOT EXISTS(SELECT FROM identity.session session
  WHERE session.token_hash=public.digest(session_token,'sha256')
   AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
   AND session.expires_at>now_at AND session.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 RETURN jsonb_build_object('status','found','item',item);
END $f$;

CREATE FUNCTION agent_memory.expire_claims(requested_limit integer)
RETURNS integer LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 candidate record;stored agent_memory.claim%ROWTYPE;target integer;changed integer:=0;
 now_at timestamptz:=clock_timestamp();
BEGIN
 IF requested_limit IS NULL OR requested_limit<=0 THEN RETURN 0;END IF;
 target:=least(requested_limit,64);
 FOR candidate IN SELECT claim.tenant_id,claim.learner_id,claim.memory_id,claim.job_id
  FROM agent_memory.claim claim WHERE claim.expires_at<=now_at
  ORDER BY claim.expires_at,claim.memory_id LIMIT target*4
 LOOP
  EXIT WHEN changed>=target;
  PERFORM FROM retrieval.generation_job job
   WHERE job.job_id=candidate.job_id
    AND (job.tenant_id,job.learner_id)=(candidate.tenant_id,candidate.learner_id)
   FOR KEY SHARE SKIP LOCKED;
  IF NOT FOUND THEN CONTINUE;END IF;
  IF NOT pg_try_advisory_xact_lock(hashtextextended(candidate.learner_id::text,64))
  THEN CONTINUE;END IF;
  SELECT claim.* INTO stored FROM agent_memory.claim claim
  WHERE (claim.tenant_id,claim.learner_id,claim.memory_id)=
   (candidate.tenant_id,candidate.learner_id,candidate.memory_id)
   AND claim.expires_at<=now_at FOR UPDATE SKIP LOCKED;
  IF NOT FOUND THEN CONTINUE;END IF;
  INSERT INTO agent_memory.claim_tombstone(
   tenant_id,learner_id,memory_id,job_id,claim_ordinal)
  VALUES(stored.tenant_id,stored.learner_id,stored.memory_id,stored.job_id,stored.claim_ordinal)
  ON CONFLICT DO NOTHING;
  DELETE FROM agent_memory.claim claim WHERE
   (claim.tenant_id,claim.learner_id,claim.memory_id)=
   (stored.tenant_id,stored.learner_id,stored.memory_id);
  changed:=changed+1;
 END LOOP;
 RETURN changed;
END $f$;

REVOKE ALL ON agent_memory.claim,agent_memory.claim_tombstone FROM PUBLIC;
REVOKE ALL ON FUNCTION
 agent_memory.remember_claim(text,uuid,uuid,smallint,uuid,smallint,jsonb),
 agent_memory.list_claims(text),agent_memory.focus_claim(text,uuid,uuid),
 agent_memory.forget_claim(text,uuid),agent_memory.expire_claims(integer)
FROM PUBLIC;

COMMIT;

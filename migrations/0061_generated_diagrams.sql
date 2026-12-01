BEGIN;

-- The verified claim belongs to retrieval. Card and diagram confirmation both
-- consume this projection instead of maintaining their own grounding rules.
CREATE FUNCTION retrieval.verified_generation_claim(
 session_token text,requested_evidence uuid,requested_receipt uuid,requested_ordinal smallint
)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 document jsonb;answer jsonb;claims jsonb;claim jsonb;sources jsonb;public_source jsonb;
 auth record;claim_revision bigint;claim_start bigint;claim_end bigint;source_revision bigint;
 edition_locale text;
BEGIN
 -- Reuse the retrieval authority for evidence/strict/session/job locking and statuses.
 document:=retrieval.read_generation(session_token,requested_evidence,requested_receipt);
 IF document->>'status' IS DISTINCT FROM 'found' THEN RETURN document;END IF;
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status='unauthenticated' THEN RETURN jsonb_build_object('status','unauthenticated');
 ELSIF auth.status='restricted' THEN RETURN jsonb_build_object('status','restricted');END IF;
 IF requested_ordinal IS NULL OR requested_ordinal NOT BETWEEN 1 AND 2
 THEN RETURN jsonb_build_object('status','not_found');END IF;

 answer:=document->'job'->'answer';
 IF jsonb_typeof(answer) IS DISTINCT FROM 'object'
  OR jsonb_typeof(answer->'policy') IS DISTINCT FROM 'string'
  OR answer->>'policy' IS DISTINCT FROM 'grounded-draft/1'
  OR jsonb_typeof(answer->'status') IS DISTINCT FROM 'string'
  OR answer->>'status' IS DISTINCT FROM 'answered'
  OR jsonb_typeof(answer->'claims') IS DISTINCT FROM 'array'
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 claims:=answer->'claims';
 IF jsonb_array_length(claims) NOT BETWEEN 1 AND 2
  OR requested_ordinal>jsonb_array_length(claims)
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 claim:=claims->(requested_ordinal-1);
 IF jsonb_typeof(claim) IS DISTINCT FROM 'object'
  OR jsonb_typeof(claim->'text') IS DISTINCT FROM 'string'
  OR jsonb_typeof(claim->'quote') IS DISTINCT FROM 'string'
  OR jsonb_typeof(claim->'citation') IS DISTINCT FROM 'string'
  OR jsonb_typeof(claim->'source_id') IS DISTINCT FROM 'string'
  OR jsonb_typeof(claim->'revision') IS DISTINCT FROM 'number'
  OR jsonb_typeof(claim->'content_hash') IS DISTINCT FROM 'string'
  OR jsonb_typeof(claim->'start') IS DISTINCT FROM 'number'
  OR jsonb_typeof(claim->'end') IS DISTINCT FROM 'number'
  OR length(btrim(claim->>'text')) NOT BETWEEN 1 AND 250
  OR char_length(claim->>'quote') NOT BETWEEN 5 AND 200
  OR claim->>'content_hash' !~ '^[0-9a-f]{64}$'
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 claim_revision:=analytics.safe_u32(claim->'revision');
 claim_start:=analytics.safe_u32(claim->'start');claim_end:=analytics.safe_u32(claim->'end');
 IF claim_revision IS NULL OR claim_revision NOT BETWEEN 1 AND 2147483647
  OR claim_start IS NULL OR claim_end IS NULL OR claim_end<=claim_start
 THEN RETURN jsonb_build_object('status','not_found');END IF;

 sources:=retrieval.generation_public_sources(auth.tenant_id,auth.learner_id,requested_evidence);
 IF sources IS NULL THEN RETURN jsonb_build_object('status','stale');
 ELSIF jsonb_typeof(sources) IS DISTINCT FROM 'array' OR jsonb_array_length(sources)>4
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 SELECT candidate.value INTO public_source
 FROM jsonb_array_elements(sources) candidate(value)
 WHERE jsonb_typeof(candidate.value)='object'
  AND jsonb_typeof(candidate.value->'citation')='string'
  AND jsonb_typeof(candidate.value->'source_id')='string'
  AND jsonb_typeof(candidate.value->'revision')='number'
  AND jsonb_typeof(candidate.value->'content_hash')='string'
  AND jsonb_typeof(candidate.value->'title')='string'
  AND jsonb_typeof(candidate.value->'excerpt')='string'
  AND candidate.value->>'citation'=claim->>'citation'
  AND candidate.value->>'source_id'=claim->>'source_id'
  AND analytics.safe_u32(candidate.value->'revision')=claim_revision
  AND candidate.value->>'content_hash'=claim->>'content_hash' LIMIT 1;
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found');END IF;
 source_revision:=analytics.safe_u32(public_source->'revision');
 IF source_revision IS NULL OR source_revision NOT BETWEEN 1 AND 2147483647
  OR public_source->>'content_hash' !~ '^[0-9a-f]{64}$'
  OR char_length(public_source->>'title') NOT BETWEEN 1 AND 256
  OR char_length(public_source->>'excerpt') NOT BETWEEN 1 AND 1024
  OR claim_start>1023 OR claim_end>1024
 THEN RETURN jsonb_build_object('status','not_found');END IF;
 -- Keep the bounded numeric guard in a separate statement: SQL predicates may
 -- be reordered, so a hostile u32 must never reach an integer cast.
 IF claim_end>char_length(public_source->>'excerpt')
  OR substring(public_source->>'excerpt' FROM claim_start::integer+1
       FOR (claim_end-claim_start)::integer) IS DISTINCT FROM claim->>'quote'
 THEN RETURN jsonb_build_object('status','not_found');END IF;

 SELECT edition.locale INTO edition_locale FROM content.approved_edition edition
 WHERE edition.edition_id::text=public_source->>'source_id'
  AND edition.revision=source_revision AND edition.locale IN ('en-US','pt-BR')
  AND left(edition.title,256)=public_source->>'title'
  AND left(edition.body,1024)=public_source->>'excerpt'
  AND retrieval.lesson_embedding_input_hash(edition.title,edition.body)=public_source->>'content_hash';
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found');END IF;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session session
  WHERE session.token_hash=public.digest(session_token,'sha256')
   AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
   AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL)
 THEN RETURN jsonb_build_object('status','unauthenticated');END IF;
 RETURN jsonb_build_object('status','found','source',jsonb_build_object(
  'text',claim->>'text','quote',claim->>'quote','title',public_source->>'title',
  'source_id',public_source->>'source_id','revision',source_revision::integer,
  'content_hash',public_source->>'content_hash',
  'locale',edition_locale));
END $f$;

-- CREATE OR REPLACE retains the compatibility function's OID and grants.
CREATE OR REPLACE FUNCTION memory.generation_card_source(
 session_token text,requested_evidence uuid,requested_receipt uuid,requested_ordinal smallint
)
RETURNS jsonb LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
 SELECT retrieval.verified_generation_claim(
  session_token,requested_evidence,requested_receipt,requested_ordinal)
$f$;

-- Detachable provenance: evidence/job deletion removes this row only. The
-- learner-confirmed diagram revision remains in workspace.diagram_revision.
CREATE TABLE workspace.generated_diagram(
 tenant_id uuid NOT NULL,
 author_id uuid NOT NULL,
 edition_id uuid NOT NULL,
 provider text NOT NULL CHECK(provider IN ('excalidraw','drawio')),
 revision integer NOT NULL DEFAULT 1 CHECK(revision=1),
 request_nonce uuid NOT NULL,
 job_id uuid NOT NULL,
 claim_ordinal smallint NOT NULL CHECK(claim_ordinal BETWEEN 1 AND 2),
 source_text text NOT NULL CHECK(length(btrim(source_text)) BETWEEN 1 AND 250),
 source_quote text NOT NULL CHECK(char_length(source_quote) BETWEEN 5 AND 200),
 source_title text NOT NULL CHECK(length(btrim(source_title)) BETWEEN 1 AND 256),
 source_id uuid NOT NULL,
 source_revision integer NOT NULL CHECK(source_revision>0),
 source_content_hash text NOT NULL CHECK(source_content_hash ~ '^[0-9a-f]{64}$'),
 source_locale text NOT NULL CHECK(source_locale IN ('en-US','pt-BR')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(tenant_id,author_id,edition_id,provider,revision),
 UNIQUE(tenant_id,author_id,request_nonce,provider),
 CHECK(source_id=edition_id),
 FOREIGN KEY(tenant_id,author_id,edition_id,provider,revision)
  REFERENCES workspace.diagram_revision(tenant_id,author_id,edition_id,provider,revision)
  ON DELETE CASCADE,
 FOREIGN KEY(job_id,tenant_id,author_id)
  REFERENCES retrieval.generation_job(job_id,tenant_id,learner_id) ON DELETE CASCADE
);
CREATE INDEX generated_diagrams_by_job
ON workspace.generated_diagram(job_id,tenant_id,author_id);
ALTER TABLE workspace.generated_diagram ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.generated_diagram FORCE ROW LEVEL SECURITY;
CREATE POLICY own_generated_diagrams ON workspace.generated_diagram USING(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND author_id=nullif(current_setting('learning.user',true),'')::uuid
);

CREATE FUNCTION workspace.create_generation_diagram(
 session_token text,requested_evidence uuid,requested_receipt uuid,requested_ordinal smallint,
 requested_provider text,request_nonce uuid,expected_source jsonb,native_document text
)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;initial jsonb;resolved jsonb;source jsonb;existing workspace.diagram_revision%ROWTYPE;
 lineage workspace.generated_diagram%ROWTYPE;edition content.lesson%ROWTYPE;
 source_job uuid;inserted_provider text;outcome text;locked_program text;
BEGIN
 -- Acquire write authority before retrieval takes any evidence or job locks.
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;
 -- Native JSON/XML semantics are validated by the trusted Rust web boundary.
 -- PostgreSQL owns the provider vocabulary, revision slot and storage bound.
 IF requested_evidence IS NULL OR requested_receipt IS NULL OR requested_ordinal IS NULL
  OR requested_ordinal NOT BETWEEN 1 AND 2
  OR requested_provider IS NULL OR requested_provider NOT IN ('excalidraw','drawio')
  OR request_nonce IS NULL OR expected_source IS NULL
  OR jsonb_typeof(expected_source) IS DISTINCT FROM 'object'
  OR native_document IS NULL OR octet_length(native_document) NOT BETWEEN 1 AND 65536
 THEN RETURN 'invalid';END IF;
 BEGIN
  initial:=retrieval.verified_generation_claim(
   session_token,requested_evidence,requested_receipt,requested_ordinal);
  IF initial->>'status' IS DISTINCT FROM 'found' THEN RETURN initial->>'status';END IF;
  source:=initial->'source';
  IF source IS DISTINCT FROM expected_source THEN RETURN 'stale';END IF;

  -- Keep the exact generation job and selected publication stable. Lock order
  -- matches generated-card confirmation: job, listing, lesson, approval, slot.
  SELECT job.job_id INTO source_job FROM retrieval.generation_job job
  WHERE (job.tenant_id,job.learner_id,job.evidence_id,job.receipt_id)=
   (auth.tenant_id,auth.learner_id,requested_evidence,requested_receipt)
   AND job.state='completed' FOR KEY SHARE;
  IF NOT FOUND THEN RETURN 'not_found';END IF;
  SELECT program.program_id INTO locked_program
  FROM content.lesson lesson JOIN catalog.program program USING(program_id)
  WHERE lesson.edition_id::text=source->>'source_id'
   AND lesson.revision=analytics.safe_u32(source->'revision') AND program.listed
  FOR SHARE OF program;
  IF NOT FOUND THEN RETURN 'stale';END IF;
  SELECT lesson.* INTO edition FROM content.lesson lesson
  WHERE lesson.edition_id::text=source->>'source_id'
   AND lesson.revision=analytics.safe_u32(source->'revision')
   AND lesson.locale=source->>'locale' FOR SHARE;
  IF NOT FOUND OR edition.program_id<>locked_program THEN RETURN 'stale';END IF;
  PERFORM FROM content.approval approval
  WHERE (approval.program_id,approval.curriculum_version,approval.lesson_id,
         approval.locale,approval.revision)=
        (edition.program_id,edition.curriculum_version,edition.lesson_id,
         edition.locale,edition.revision) FOR SHARE;
  IF NOT FOUND THEN RETURN 'stale';END IF;

  BEGIN
   -- Normal editor writes do not know a private latch. The actual diagram PK
   -- therefore arbitrates generated/manual revision-1 races for every writer.
   INSERT INTO workspace.diagram_revision(
    tenant_id,author_id,edition_id,provider,revision,document)
   VALUES(auth.tenant_id,auth.learner_id,edition.edition_id,requested_provider,1,native_document)
   ON CONFLICT(tenant_id,author_id,edition_id,provider,revision) DO NOTHING
   RETURNING provider INTO inserted_provider;

   -- ON CONFLICT may have waited for a competing diagram insert. Re-resolve
   -- under the held authority/publication locks before accepting either result.
   resolved:=retrieval.verified_generation_claim(
    session_token,requested_evidence,requested_receipt,requested_ordinal);
   IF resolved->>'status' IS DISTINCT FROM 'found'
    OR resolved->'source' IS DISTINCT FROM source
    OR resolved->'source' IS DISTINCT FROM expected_source
   THEN RAISE EXCEPTION 'generation source changed' USING ERRCODE='P0062';END IF;

   SELECT stored.* INTO STRICT existing FROM workspace.diagram_revision stored
   WHERE (stored.tenant_id,stored.author_id,stored.edition_id,stored.provider,stored.revision)=
    (auth.tenant_id,auth.learner_id,edition.edition_id,requested_provider,1) FOR UPDATE;
   IF inserted_provider IS NOT NULL THEN
    INSERT INTO workspace.generated_diagram(
     tenant_id,author_id,edition_id,provider,revision,request_nonce,job_id,claim_ordinal,
     source_text,source_quote,source_title,source_id,source_revision,source_content_hash,source_locale)
    VALUES(auth.tenant_id,auth.learner_id,edition.edition_id,requested_provider,1,
     request_nonce,source_job,requested_ordinal,source->>'text',source->>'quote',source->>'title',
     edition.edition_id,edition.revision,source->>'content_hash',edition.locale);
    outcome:='created';
   ELSE
    SELECT stored.* INTO lineage FROM workspace.generated_diagram stored
    WHERE (stored.tenant_id,stored.author_id,stored.edition_id,stored.provider,stored.revision)=
     (auth.tenant_id,auth.learner_id,edition.edition_id,requested_provider,1) FOR UPDATE;
    IF FOUND AND existing.document=native_document AND lineage.request_nonce=request_nonce
     AND lineage.job_id=source_job AND lineage.claim_ordinal=requested_ordinal
     AND lineage.source_text=source->>'text' AND lineage.source_quote=source->>'quote'
     AND lineage.source_title=source->>'title' AND lineage.source_id=edition.edition_id
     AND lineage.source_revision=edition.revision
     AND lineage.source_content_hash=source->>'content_hash'
     AND lineage.source_locale=edition.locale
    THEN outcome:='replayed';ELSE outcome:='conflict';END IF;
   END IF;
  EXCEPTION
   WHEN SQLSTATE 'P0062' THEN
    outcome:=CASE WHEN resolved->>'status'='found' THEN 'stale' ELSE resolved->>'status' END;
   WHEN unique_violation THEN outcome:='conflict';
  END;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0061';END IF;
 EXCEPTION WHEN SQLSTATE 'P0061' THEN RETURN 'unauthenticated';END;
 RETURN outcome;
END $f$;

REVOKE ALL ON workspace.generated_diagram FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.verified_generation_claim(text,uuid,uuid,smallint),
 workspace.create_generation_diagram(text,uuid,uuid,smallint,text,uuid,jsonb,text) FROM PUBLIC;

COMMIT;

BEGIN;

CREATE UNIQUE INDEX card_owner_reference ON memory.card(id,tenant_id,learner_id);
CREATE UNIQUE INDEX generation_job_owner_reference
ON retrieval.generation_job(job_id,tenant_id,learner_id);

-- This is detachable provenance: deleting the draft/evidence removes only this
-- row, while the learner-confirmed lesson card and its reviews remain.
CREATE TABLE memory.generated_card(
 card_id uuid PRIMARY KEY,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 job_id uuid NOT NULL,
 claim_ordinal smallint NOT NULL CHECK(claim_ordinal BETWEEN 1 AND 2),
 source_text text NOT NULL CHECK(length(btrim(source_text)) BETWEEN 1 AND 250),
 source_quote text NOT NULL CHECK(char_length(source_quote) BETWEEN 5 AND 200),
 source_title text NOT NULL CHECK(length(btrim(source_title)) BETWEEN 1 AND 256),
 source_id uuid NOT NULL,
 source_revision integer NOT NULL CHECK(source_revision>0),
 source_content_hash text NOT NULL CHECK(source_content_hash ~ '^[0-9a-f]{64}$'),
 source_locale text NOT NULL CHECK(source_locale IN ('en-US','pt-BR')),
 policy text NOT NULL DEFAULT 'citation-cloze/1' CHECK(policy='citation-cloze/1'),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 FOREIGN KEY(card_id,tenant_id,learner_id)
  REFERENCES memory.card(id,tenant_id,learner_id) ON DELETE CASCADE,
 FOREIGN KEY(job_id,tenant_id,learner_id)
  REFERENCES retrieval.generation_job(job_id,tenant_id,learner_id) ON DELETE CASCADE
);
CREATE INDEX generated_cards_by_job
ON memory.generated_card(job_id,tenant_id,learner_id);
ALTER TABLE memory.generated_card ENABLE ROW LEVEL SECURITY;
ALTER TABLE memory.generated_card FORCE ROW LEVEL SECURITY;
CREATE POLICY own_generated_cards ON memory.generated_card USING(
 tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
 AND learner_id=nullif(current_setting('learning.user',true),'')::uuid
);

CREATE FUNCTION memory.generation_card_source(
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

CREATE FUNCTION memory.create_generation_card(
 session_token text,requested_evidence uuid,requested_receipt uuid,requested_ordinal smallint,
 requested_card uuid,card_question text,card_answer text,desired_retention smallint
)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 auth record;initial jsonb;resolved jsonb;source jsonb;existing memory.card%ROWTYPE;
 lineage memory.generated_card%ROWTYPE;edition content.lesson%ROWTYPE;
 source_job uuid;inserted_card uuid;target_retention real;outcome text;locked_program text;
BEGIN
 -- Write authority comes first, avoiding a learner-policy lock upgrade later.
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,true);
 IF auth.status='unauthenticated' THEN RETURN 'unauthenticated';
 ELSIF auth.status='restricted' THEN RETURN 'restricted';END IF;
 IF requested_evidence IS NULL OR requested_receipt IS NULL OR requested_ordinal IS NULL
  OR requested_ordinal NOT BETWEEN 1 AND 2 OR requested_card IS NULL
  OR card_question IS NULL OR card_answer IS NULL OR desired_retention IS NULL
  OR desired_retention NOT BETWEEN 70 AND 99
  OR length(btrim(card_question)) NOT BETWEEN 1 AND 8000
  OR length(btrim(card_answer)) NOT BETWEEN 1 AND 32000
 THEN RETURN 'invalid';END IF;
 target_retention:=desired_retention::real/100::real;
 BEGIN
  initial:=memory.generation_card_source(session_token,requested_evidence,requested_receipt,requested_ordinal);
  IF initial->>'status' IS DISTINCT FROM 'found' THEN RETURN initial->>'status';END IF;
  source:=initial->'source';
  SELECT job.job_id INTO source_job FROM retrieval.generation_job job
  WHERE (job.tenant_id,job.learner_id,job.evidence_id,job.receipt_id)=
   (auth.tenant_id,auth.learner_id,requested_evidence,requested_receipt)
   AND job.state='completed' FOR KEY SHARE;
  IF NOT FOUND THEN RETURN 'not_found';END IF;
  PERFORM pg_advisory_xact_lock(hashtextextended(requested_card::text,34));

  -- Freeze the listing, exact lesson and approval in that order. The second
  -- source resolution below observes changes that won before these locks.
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

  SELECT card.* INTO existing FROM memory.card card
  WHERE card.id=requested_card AND card.tenant_id=auth.tenant_id
   AND card.learner_id=auth.learner_id FOR UPDATE;
  IF FOUND THEN
   resolved:=memory.generation_card_source(session_token,requested_evidence,requested_receipt,requested_ordinal);
   IF resolved->>'status' IS DISTINCT FROM 'found' THEN RETURN resolved->>'status';END IF;
   IF resolved->'source' IS DISTINCT FROM source THEN RETURN 'stale';END IF;
   SELECT stored.* INTO lineage FROM memory.generated_card stored
   WHERE stored.card_id=existing.id FOR UPDATE;
   IF FOUND AND existing.edition_id=edition.edition_id AND existing.mistake_entry_id IS NULL
    AND existing.question=card_question AND existing.answer=card_answer
    AND existing.target=target_retention AND lineage.job_id=source_job
    AND lineage.claim_ordinal=requested_ordinal
    AND lineage.source_text=source->>'text' AND lineage.source_quote=source->>'quote'
    AND lineage.source_title=source->>'title' AND lineage.source_id=edition.edition_id
    AND lineage.source_revision=edition.revision
    AND lineage.source_content_hash=source->>'content_hash'
    AND lineage.source_locale=edition.locale
    AND lineage.policy='citation-cloze/1'
   THEN outcome:='replayed';ELSE outcome:='conflict';END IF;
  ELSE
   BEGIN
    INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,mistake_entry_id,question,answer,target)
    VALUES(requested_card,auth.tenant_id,auth.learner_id,edition.edition_id,NULL,
           card_question,card_answer,target_retention)
    ON CONFLICT(id) DO NOTHING RETURNING id INTO inserted_card;
    -- A raw competing insert can still wait. Recheck after that wait and roll
    -- our insert back if the source or authority changed.
    resolved:=memory.generation_card_source(session_token,requested_evidence,requested_receipt,requested_ordinal);
    IF resolved->>'status' IS DISTINCT FROM 'found' OR resolved->'source' IS DISTINCT FROM source
    THEN RAISE EXCEPTION 'generation source changed' USING ERRCODE='P0061';END IF;
    IF inserted_card IS NULL THEN outcome:='conflict';
    ELSE
     INSERT INTO memory.generated_card(card_id,tenant_id,learner_id,job_id,claim_ordinal,
      source_text,source_quote,source_title,source_id,source_revision,source_content_hash,
      source_locale,policy)
     VALUES(inserted_card,auth.tenant_id,auth.learner_id,source_job,requested_ordinal,
      source->>'text',source->>'quote',source->>'title',edition.edition_id,
      edition.revision,source->>'content_hash',edition.locale,'citation-cloze/1');
     outcome:='created';
    END IF;
   EXCEPTION WHEN SQLSTATE 'P0061' THEN
    outcome:=CASE WHEN resolved->>'status'='found' THEN 'stale' ELSE resolved->>'status' END;
   END;
  END IF;
  IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=auth.tenant_id AND session.user_id=auth.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL)
  THEN RAISE EXCEPTION 'expired' USING ERRCODE='P0060';END IF;
 EXCEPTION WHEN SQLSTATE 'P0060' THEN RETURN 'unauthenticated';END;
 RETURN outcome;
END $f$;

REVOKE ALL ON memory.generated_card FROM PUBLIC;
REVOKE ALL ON FUNCTION memory.generation_card_source(text,uuid,uuid,smallint),
 memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint) FROM PUBLIC;

COMMIT;

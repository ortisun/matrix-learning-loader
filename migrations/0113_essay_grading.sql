BEGIN;

-- ADR 0025: essay questions (discursivas) graded by a pinned model against
-- the board's criteria. Prompts follow the practice authoring rules: an
-- author role stores a revision, a different reviewer role approves it.
CREATE TABLE assessment.essay_prompt (
 prompt_id uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE,
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 objective_id text NOT NULL,
 essay_id text NOT NULL CHECK(essay_id ~ '^[a-z0-9][a-z0-9-]{0,63}$'),
 revision integer NOT NULL CHECK(revision>0),
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 document jsonb NOT NULL CHECK(jsonb_typeof(document)='object' AND octet_length(document::text)<=65536),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(program_id,curriculum_version,essay_id,revision,locale),
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version),
 CHECK(document->>'program'=program_id AND document->>'curriculum_version'=curriculum_version
  AND document->>'objective'=objective_id AND document->>'id'=essay_id
  AND (document->>'revision')::integer=revision AND document->>'locale'=locale
  AND jsonb_typeof(document->'criteria')='array'
  AND jsonb_array_length(document->'criteria') BETWEEN 1 AND 8)
);
CREATE TRIGGER essay_prompt_objective BEFORE INSERT ON assessment.essay_prompt
FOR EACH ROW EXECUTE FUNCTION assessment.check_item_objective();

CREATE TABLE assessment.essay_approval (
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 essay_id text NOT NULL,
 revision integer NOT NULL,
 locale text NOT NULL,
 reviewer text NOT NULL DEFAULT session_user,
 approved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 rationale text NOT NULL CHECK(length(btrim(rationale)) BETWEEN 1 AND 8192),
 PRIMARY KEY(program_id,curriculum_version,essay_id,revision,locale),
 FOREIGN KEY(program_id,curriculum_version,essay_id,revision,locale) REFERENCES assessment.essay_prompt
);
REVOKE ALL ON assessment.essay_prompt,assessment.essay_approval FROM PUBLIC;

-- The approved, latest revision of each essay per language.
CREATE VIEW assessment.approved_essay WITH (security_barrier=true) AS
SELECT DISTINCT ON (prompt.program_id,prompt.curriculum_version,prompt.essay_id,prompt.locale) prompt.*
FROM assessment.essay_prompt AS prompt
JOIN assessment.essay_approval USING(program_id,curriculum_version,essay_id,revision,locale)
ORDER BY prompt.program_id,prompt.curriculum_version,prompt.essay_id,prompt.locale,prompt.revision DESC;
REVOKE ALL ON assessment.approved_essay FROM PUBLIC;

-- A grading model is approved for the essay-grading prompt policy and pins
-- its provider snapshot, like laboratory drafting models (ADR 0012).
ALTER TABLE retrieval.generation_model_approval
 DROP CONSTRAINT generation_model_approval_prompt_policy_check,
 ADD CONSTRAINT generation_model_approval_prompt_policy_check
  CHECK(prompt_policy IN ('grounded-draft/1','laboratory-draft/1','essay-grading/1'));

CREATE TABLE assessment.essay_grading_model (
 model_id text PRIMARY KEY CHECK(length(model_id) BETWEEN 1 AND 128 AND model_id=btrim(model_id)),
 provider text NOT NULL CHECK(provider IN ('ollama','openai')),
 provider_model text NOT NULL,
 provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
 approval_id uuid NOT NULL UNIQUE,
 enabled boolean NOT NULL DEFAULT false,
 FOREIGN KEY(approval_id,provider_model,provider_digest)
  REFERENCES retrieval.generation_model_approval(approval_id,provider_model,provider_digest),
 CHECK(provider<>'openai' OR (
  provider_model ~ '^[a-z0-9][a-z0-9.-]*-[0-9]{4}-[0-9]{2}-[0-9]{2}$'
  AND provider_digest=encode(public.digest('openai-model:'||provider_model,'sha256'),'hex')))
);

CREATE FUNCTION assessment.protect_essay_grading_model()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'essay grading model identity is reserved' USING ERRCODE='23514';
 END IF;
 IF TG_OP='UPDATE' AND (NEW.model_id,NEW.provider,NEW.provider_model,NEW.provider_digest,NEW.approval_id)
  IS DISTINCT FROM (OLD.model_id,OLD.provider,OLD.provider_model,OLD.provider_digest,OLD.approval_id) THEN
  RAISE EXCEPTION 'essay grading model binding is immutable' USING ERRCODE='23514';
 END IF;
 IF NOT EXISTS(SELECT FROM retrieval.generation_model_approval AS approval
  WHERE approval.approval_id=NEW.approval_id AND approval.prompt_policy='essay-grading/1') THEN
  RAISE EXCEPTION 'essay grading requires an essay-grading approval'
   USING ERRCODE='23514',CONSTRAINT='essay_grading_model_policy';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER protect_essay_grading_model BEFORE INSERT OR UPDATE OR DELETE ON assessment.essay_grading_model
FOR EACH ROW EXECUTE FUNCTION assessment.protect_essay_grading_model();
REVOKE ALL ON assessment.essay_grading_model FROM PUBLIC;

-- A learner's answer and its grading job. The learner consents to sending the
-- answer to the named model; the grade is written only by the worker.
CREATE TABLE assessment.essay_answer (
 answer_id uuid PRIMARY KEY,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 prompt_id uuid NOT NULL REFERENCES assessment.essay_prompt(prompt_id),
 answer text NOT NULL CHECK(length(btrim(answer)) BETWEEN 1 AND 12000),
 model_id text NOT NULL REFERENCES assessment.essay_grading_model(model_id),
 provider text NOT NULL,
 provider_model text NOT NULL,
 provider_digest text NOT NULL,
 consented_at timestamptz NOT NULL,
 state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','leased','completed','failed')),
 attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 2),
 lease_id uuid,
 lease_expires_at timestamptz,
 grade jsonb CHECK(grade IS NULL OR (jsonb_typeof(grade)='object' AND octet_length(grade::text)<=32768)),
 failure text CHECK(failure IS NULL OR failure IN ('provider_unavailable','invalid_output')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 finished_at timestamptz,
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 CHECK((state='completed')=(grade IS NOT NULL)),
 CHECK((state='failed')=(failure IS NOT NULL)),
 CHECK((state='leased')=(lease_id IS NOT NULL AND lease_expires_at IS NOT NULL))
);
CREATE INDEX essay_answer_owner ON assessment.essay_answer(tenant_id,learner_id,created_at DESC);
CREATE INDEX essay_answer_queue ON assessment.essay_answer(created_at) WHERE state IN ('queued','leased');
REVOKE ALL ON assessment.essay_answer FROM PUBLIC;

-- Approved essays in a language, with the learner's latest answer to each.
CREATE FUNCTION assessment.essay_list(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' OR requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status','unauthenticated');
 END IF;
 RETURN jsonb_build_object('status','ok','essays',(SELECT coalesce(jsonb_agg(jsonb_build_object(
   'prompt',essay.prompt_id,'title',essay.document->>'title','program',listed.name,
   'max_lines',(essay.document->>'max_lines')::integer,
   'maximum',(SELECT sum((criterion->>'points')::integer) FROM jsonb_array_elements(essay.document->'criteria') AS c(criterion)),
   'last',(SELECT jsonb_build_object('state',answer.state,'score_tenths',
     (SELECT sum((graded->>'score_tenths')::integer) FROM jsonb_array_elements(answer.grade->'criteria') AS g(graded)),
     'created_at',answer.created_at)
    FROM assessment.essay_answer AS answer
    JOIN assessment.essay_prompt AS answered ON answered.prompt_id=answer.prompt_id
    WHERE (answer.tenant_id,answer.learner_id)=(authority.tenant_id,authority.learner_id)
     AND (answered.program_id,answered.curriculum_version,answered.essay_id,answered.locale)
      =(essay.program_id,essay.curriculum_version,essay.essay_id,essay.locale)
    ORDER BY answer.created_at DESC LIMIT 1))
  ORDER BY listed.name,essay.document->>'title'),'[]'::jsonb)
  FROM assessment.approved_essay AS essay
  JOIN catalog.public_program AS listed ON listed.program_id=essay.program_id
  WHERE essay.locale=requested_locale));
END
$function$;

-- One essay with its criteria and the learner's answers, newest first.
CREATE FUNCTION assessment.read_essay(session_token text,requested_prompt uuid,requested_model text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; essay assessment.essay_prompt%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status='restricted' THEN RETURN jsonb_build_object('status','restricted'); END IF;
 IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status','unauthenticated'); END IF;
 SELECT prompt.* INTO essay FROM assessment.essay_prompt AS prompt
 WHERE prompt.prompt_id=requested_prompt
  AND EXISTS(SELECT FROM assessment.approved_essay AS approved WHERE approved.prompt_id=prompt.prompt_id)
  AND EXISTS(SELECT FROM catalog.public_program AS listed WHERE listed.program_id=prompt.program_id);
 IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
 RETURN jsonb_build_object('status','ok','prompt',essay.prompt_id,'document',essay.document,
  'model',(SELECT jsonb_build_object('model',model.model_id,'provider',model.provider,'provider_model',model.provider_model)
   FROM assessment.essay_grading_model AS model WHERE model.model_id=requested_model AND model.enabled),
  'answers',(SELECT coalesce(jsonb_agg(jsonb_build_object('answer',answer.answer_id,'text',answer.answer,
    'state',answer.state,'grade',answer.grade,'failure',answer.failure,'provider_model',answer.provider_model,
    'created_at',answer.created_at) ORDER BY answer.created_at DESC),'[]'::jsonb)
   FROM (SELECT * FROM assessment.essay_answer AS own
    WHERE (own.tenant_id,own.learner_id)=(authority.tenant_id,authority.learner_id)
     AND own.prompt_id IN (SELECT other.prompt_id FROM assessment.essay_prompt AS other
      WHERE (other.program_id,other.curriculum_version,other.essay_id,other.locale)
       =(essay.program_id,essay.curriculum_version,essay.essay_id,essay.locale))
    ORDER BY own.created_at DESC LIMIT 5) AS answer));
END
$function$;

-- Queue an answer for grading. The server checks the answer's length against
-- the prompt; the request id makes a repeated submission harmless. A learner
-- has at most one answer waiting at a time.
CREATE FUNCTION assessment.submit_essay(session_token text,request_id uuid,requested_prompt uuid,
 submitted_answer text,requested_model text)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; existing assessment.essay_answer%ROWTYPE; model assessment.essay_grading_model%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF request_id IS NULL OR submitted_answer IS NULL
  OR length(btrim(submitted_answer)) NOT BETWEEN 1 AND 12000 THEN RETURN 'invalid'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(authority.learner_id::text,113));
 SELECT * INTO existing FROM assessment.essay_answer AS answer WHERE answer.answer_id=request_id;
 IF FOUND THEN
  RETURN CASE WHEN (existing.tenant_id,existing.learner_id)=(authority.tenant_id,authority.learner_id)
   AND existing.prompt_id=requested_prompt AND existing.answer=submitted_answer
   THEN 'replayed' ELSE 'conflict' END;
 END IF;
 IF NOT EXISTS(SELECT FROM assessment.approved_essay AS approved
  JOIN catalog.public_program AS listed ON listed.program_id=approved.program_id
  WHERE approved.prompt_id=requested_prompt) THEN RETURN 'not_found'; END IF;
 SELECT * INTO model FROM assessment.essay_grading_model AS candidate
 WHERE candidate.model_id=requested_model AND candidate.enabled;
 IF NOT FOUND THEN RETURN 'unavailable'; END IF;
 IF EXISTS(SELECT FROM assessment.essay_answer AS waiting
  WHERE (waiting.tenant_id,waiting.learner_id)=(authority.tenant_id,authority.learner_id)
   AND waiting.state IN ('queued','leased')) THEN RETURN 'busy'; END IF;
 INSERT INTO assessment.essay_answer(answer_id,tenant_id,learner_id,prompt_id,answer,model_id,provider,
  provider_model,provider_digest,consented_at)
 VALUES(request_id,authority.tenant_id,authority.learner_id,requested_prompt,submitted_answer,model.model_id,
  model.provider,model.provider_model,model.provider_digest,clock_timestamp());
 RETURN 'created';
END
$function$;

-- The worker claims the oldest waiting answer, or one whose lease lapsed,
-- with the prompt document and the pinned model.
CREATE FUNCTION assessment.claim_essay_grading()
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE claimed assessment.essay_answer%ROWTYPE; lease uuid:=gen_random_uuid();
BEGIN
 UPDATE assessment.essay_answer AS answer SET state='failed',failure='provider_unavailable',
  lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE answer.state='leased' AND answer.lease_expires_at<clock_timestamp() AND answer.attempts>=2;
 SELECT * INTO claimed FROM assessment.essay_answer AS answer
 WHERE (answer.state='queued' OR (answer.state='leased' AND answer.lease_expires_at<clock_timestamp()))
  AND answer.attempts<2
 ORDER BY answer.created_at FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND THEN RETURN NULL; END IF;
 UPDATE assessment.essay_answer SET state='leased',attempts=attempts+1,lease_id=lease,
  lease_expires_at=clock_timestamp()+interval '2 minutes'
 WHERE answer_id=claimed.answer_id;
 RETURN jsonb_build_object('answer_id',claimed.answer_id,'lease',lease,'answer',claimed.answer,
  'document',(SELECT prompt.document FROM assessment.essay_prompt AS prompt WHERE prompt.prompt_id=claimed.prompt_id),
  'provider',claimed.provider,'provider_model',claimed.provider_model,'provider_digest',claimed.provider_digest);
END
$function$;

-- Record the worker's result under its lease. The grade was validated by
-- learning_domain::essay; this checks its shape against the prompt again.
CREATE FUNCTION assessment.finish_essay_grading(requested_answer uuid,requested_lease uuid,
 outcome text,graded jsonb)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE target assessment.essay_answer%ROWTYPE; criteria jsonb;
BEGIN
 SELECT * INTO target FROM assessment.essay_answer AS answer
 WHERE answer.answer_id=requested_answer AND answer.lease_id=requested_lease AND answer.state='leased'
 FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 IF outcome='completed' THEN
  SELECT prompt.document->'criteria' INTO criteria FROM assessment.essay_prompt AS prompt
  WHERE prompt.prompt_id=target.prompt_id;
  IF graded IS NULL OR jsonb_typeof(graded->'criteria')<>'array'
   OR jsonb_array_length(graded->'criteria')<>jsonb_array_length(criteria)
   OR EXISTS(SELECT FROM jsonb_array_elements(graded->'criteria') WITH ORDINALITY AS g(item,position)
    JOIN jsonb_array_elements(criteria) WITH ORDINALITY AS c(rubric,ordinal) ON c.ordinal=g.position
    WHERE g.item->>'id' IS DISTINCT FROM c.rubric->>'id'
     OR jsonb_typeof(g.item->'score_tenths')<>'number'
     OR (g.item->>'score_tenths')::numeric NOT BETWEEN 0 AND (c.rubric->>'points')::numeric*10) THEN
   RETURN false;
  END IF;
  UPDATE assessment.essay_answer SET state='completed',grade=graded,lease_id=NULL,lease_expires_at=NULL,
   finished_at=clock_timestamp() WHERE answer_id=target.answer_id;
 ELSIF outcome IN ('provider_unavailable','invalid_output') THEN
  UPDATE assessment.essay_answer SET state=CASE WHEN outcome='provider_unavailable' AND target.attempts<2
    THEN 'queued' ELSE 'failed' END,
   failure=CASE WHEN outcome='provider_unavailable' AND target.attempts<2 THEN NULL ELSE outcome END,
   lease_id=NULL,lease_expires_at=NULL,
   finished_at=CASE WHEN outcome='provider_unavailable' AND target.attempts<2 THEN NULL ELSE clock_timestamp() END
  WHERE answer_id=target.answer_id;
 ELSE
  RETURN false;
 END IF;
 RETURN true;
END
$function$;

REVOKE ALL ON FUNCTION
 assessment.protect_essay_grading_model(),
 assessment.essay_list(text,text),
 assessment.read_essay(text,uuid,text),
 assessment.submit_essay(text,uuid,uuid,text,text),
 assessment.claim_essay_grading(),
 assessment.finish_essay_grading(uuid,uuid,text,jsonb)
FROM PUBLIC;

COMMIT;

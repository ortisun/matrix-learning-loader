BEGIN;

-- ADR 0033: "explain another way". A learner asks for a topic's published
-- lesson to be explained with an analogy, as a flow of steps or with a
-- worked example; a pinned, approved model answers from the lesson alone.
ALTER TABLE retrieval.generation_model_approval
 DROP CONSTRAINT generation_model_approval_prompt_policy_check,
 ADD CONSTRAINT generation_model_approval_prompt_policy_check
  CHECK(prompt_policy IN ('grounded-draft/1','laboratory-draft/1','essay-grading/1','conversation-partner/1',
   'topic-explainer/1'));

CREATE TABLE workspace.explainer_model (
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

CREATE FUNCTION workspace.protect_explainer_model()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'explainer model identity is reserved' USING ERRCODE='23514';
 END IF;
 IF TG_OP='UPDATE' AND (NEW.model_id,NEW.provider,NEW.provider_model,NEW.provider_digest,NEW.approval_id)
  IS DISTINCT FROM (OLD.model_id,OLD.provider,OLD.provider_model,OLD.provider_digest,OLD.approval_id) THEN
  RAISE EXCEPTION 'explainer model binding is immutable' USING ERRCODE='23514';
 END IF;
 IF NOT EXISTS(SELECT FROM retrieval.generation_model_approval AS approval
  WHERE approval.approval_id=NEW.approval_id AND approval.prompt_policy='topic-explainer/1') THEN
  RAISE EXCEPTION 'the topic explainer requires a topic-explainer approval'
   USING ERRCODE='23514',CONSTRAINT='explainer_model_policy';
 END IF;
 RETURN NEW;
END
$function$;
CREATE TRIGGER protect_explainer_model BEFORE INSERT OR UPDATE OR DELETE ON workspace.explainer_model
FOR EACH ROW EXECUTE FUNCTION workspace.protect_explainer_model();
REVOKE ALL ON workspace.explainer_model FROM PUBLIC;

-- One explanation per learner, lesson edition, style and language. It pins
-- its model when it is requested.
CREATE TABLE workspace.explanation (
 explanation_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 edition_id uuid NOT NULL REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
 style text NOT NULL CHECK(style IN ('analogy','diagram','example')),
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 model_id text NOT NULL REFERENCES workspace.explainer_model(model_id),
 provider text NOT NULL,
 provider_model text NOT NULL,
 provider_digest text NOT NULL,
 state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','leased','completed','failed')),
 attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 2),
 lease_id uuid,
 lease_expires_at timestamptz,
 result jsonb,
 failure text CHECK(failure IS NULL OR failure IN ('provider_unavailable','invalid_output')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 finished_at timestamptz,
 UNIQUE(tenant_id,learner_id,edition_id,style,locale),
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 CHECK((state='completed')=(result IS NOT NULL)),
 CHECK((state='failed')=(failure IS NOT NULL)),
 CHECK((state='leased')=(lease_id IS NOT NULL AND lease_expires_at IS NOT NULL))
);
CREATE INDEX explanation_queue ON workspace.explanation(created_at) WHERE state IN ('queued','leased');
REVOKE ALL ON workspace.explanation FROM PUBLIC;

-- The learner identity behind a session, or nothing.
CREATE FUNCTION workspace.explainer_learner(session_token text)
RETURNS TABLE(tenant_id uuid,learner_id uuid)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT s.tenant_id,s.user_id FROM identity.session AS s
 WHERE session_token IS NOT NULL AND octet_length(session_token)=64
  AND s.token_hash=public.digest(session_token,'sha256')
  AND s.revoked_at IS NULL AND s.expires_at>clock_timestamp()
$function$;
REVOKE ALL ON FUNCTION workspace.explainer_learner(text) FROM PUBLIC;

-- Ask for an explanation of a published lesson with the enabled model named
-- by the server. An existing request is returned; a failed one is queued
-- again with the current model.
CREATE FUNCTION workspace.request_explanation(session_token text,requested_edition uuid,
 requested_style text,requested_model text)
RETURNS TABLE(status text,explanation_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE learner record; lesson record; model workspace.explainer_model%ROWTYPE; existing workspace.explanation%ROWTYPE;
 created uuid;
BEGIN
 SELECT * INTO learner FROM workspace.explainer_learner(session_token);
 IF NOT FOUND THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 IF requested_style IS NULL OR requested_style NOT IN ('analogy','diagram','example') THEN
  RETURN QUERY SELECT 'invalid'::text,NULL::uuid; RETURN;
 END IF;
 SELECT published.edition_id,published.locale INTO lesson FROM content.published_lesson AS published
 WHERE published.edition_id=requested_edition;
 IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 SELECT * INTO model FROM workspace.explainer_model AS configured
 WHERE configured.model_id=requested_model AND configured.enabled;
 IF NOT FOUND THEN RETURN QUERY SELECT 'unavailable'::text,NULL::uuid; RETURN; END IF;
 SELECT * INTO existing FROM workspace.explanation AS asked
 WHERE (asked.tenant_id,asked.learner_id,asked.edition_id,asked.style,asked.locale)
  =(learner.tenant_id,learner.learner_id,lesson.edition_id,requested_style,lesson.locale)
 FOR UPDATE;
 IF FOUND THEN
  IF existing.state='failed' THEN
   UPDATE workspace.explanation SET state='queued',attempts=0,failure=NULL,finished_at=NULL,
    model_id=model.model_id,provider=model.provider,provider_model=model.provider_model,
    provider_digest=model.provider_digest,created_at=clock_timestamp()
   WHERE explanation.explanation_id=existing.explanation_id;
  END IF;
  RETURN QUERY SELECT 'ok'::text,existing.explanation_id; RETURN;
 END IF;
 INSERT INTO workspace.explanation(tenant_id,learner_id,edition_id,style,locale,model_id,provider,
  provider_model,provider_digest)
 VALUES(learner.tenant_id,learner.learner_id,lesson.edition_id,requested_style,lesson.locale,model.model_id,
  model.provider,model.provider_model,model.provider_digest)
 RETURNING explanation.explanation_id INTO created;
 RETURN QUERY SELECT 'ok'::text,created;
END
$function$;
REVOKE ALL ON FUNCTION workspace.request_explanation(text,uuid,text,text) FROM PUBLIC;

-- One of the learner's explanations with its lesson, or no row.
CREATE FUNCTION workspace.read_explanation(session_token text,requested_explanation uuid)
RETURNS TABLE(edition_id uuid,lesson_title text,style text,locale text,state text,result jsonb,failure text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT asked.edition_id,lesson.title,asked.style,asked.locale,asked.state,asked.result,asked.failure
 FROM workspace.explainer_learner(session_token) AS learner
 JOIN workspace.explanation AS asked
  ON (asked.tenant_id,asked.learner_id)=(learner.tenant_id,learner.learner_id)
 JOIN content.lesson AS lesson ON lesson.edition_id=asked.edition_id
 WHERE asked.explanation_id=requested_explanation
$function$;
REVOKE ALL ON FUNCTION workspace.read_explanation(text,uuid) FROM PUBLIC;

-- The worker claims the oldest waiting request, or one whose lease lapsed,
-- with the lesson text and the pinned model.
CREATE FUNCTION workspace.claim_explanation()
RETURNS TABLE(job jsonb)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE claimed workspace.explanation%ROWTYPE; lesson content.lesson%ROWTYPE; lease uuid:=gen_random_uuid();
BEGIN
 UPDATE workspace.explanation AS asked SET state='failed',failure='provider_unavailable',
  lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE asked.state='leased' AND asked.lease_expires_at<clock_timestamp() AND asked.attempts>=2;
 SELECT * INTO claimed FROM workspace.explanation AS asked
 WHERE (asked.state='queued' OR (asked.state='leased' AND asked.lease_expires_at<clock_timestamp()))
  AND asked.attempts<2
 ORDER BY asked.created_at FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND THEN RETURN; END IF;
 SELECT * INTO STRICT lesson FROM content.lesson AS source WHERE source.edition_id=claimed.edition_id;
 UPDATE workspace.explanation SET state='leased',attempts=attempts+1,lease_id=lease,
  lease_expires_at=clock_timestamp()+interval '5 minutes'
 WHERE explanation.explanation_id=claimed.explanation_id;
 RETURN QUERY SELECT jsonb_build_object('explanation',claimed.explanation_id,'lease',lease,
  'style',claimed.style,'locale',claimed.locale,'title',lesson.title,'lesson',lesson.body,
  'provider',claimed.provider,'provider_model',claimed.provider_model,'provider_digest',claimed.provider_digest);
END
$function$;
REVOKE ALL ON FUNCTION workspace.claim_explanation() FROM PUBLIC;

-- Record the outcome under its lease. learning_domain::explanation validated
-- the result; this checks its shape again.
CREATE FUNCTION workspace.finish_explanation(requested_explanation uuid,requested_lease uuid,outcome text,
 produced jsonb)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE target workspace.explanation%ROWTYPE;
BEGIN
 SELECT * INTO target FROM workspace.explanation AS asked
 WHERE asked.explanation_id=requested_explanation AND asked.lease_id=requested_lease AND asked.state='leased'
 FOR UPDATE;
 IF NOT FOUND THEN RETURN false; END IF;
 IF outcome='completed' THEN
  IF produced IS NULL OR jsonb_typeof(produced)<>'object'
   OR jsonb_typeof(produced->'title')<>'string' OR jsonb_typeof(produced->'check')<>'string'
   OR jsonb_typeof(produced->'paragraphs')<>'array'
   OR jsonb_array_length(produced->'paragraphs') NOT BETWEEN 1 AND 6
   OR jsonb_typeof(produced->'steps')<>'array' OR jsonb_array_length(produced->'steps')>8
   OR (target.style='diagram' AND jsonb_array_length(produced->'steps')<3) THEN
   RETURN false;
  END IF;
  UPDATE workspace.explanation SET state='completed',result=produced,lease_id=NULL,lease_expires_at=NULL,
   finished_at=clock_timestamp()
  WHERE explanation.explanation_id=target.explanation_id;
 ELSIF outcome='provider_unavailable' AND target.attempts<2 THEN
  UPDATE workspace.explanation SET state='queued',lease_id=NULL,lease_expires_at=NULL
  WHERE explanation.explanation_id=target.explanation_id;
 ELSIF outcome IN ('provider_unavailable','invalid_output') THEN
  UPDATE workspace.explanation SET state='failed',failure=outcome,lease_id=NULL,lease_expires_at=NULL,
   finished_at=clock_timestamp()
  WHERE explanation.explanation_id=target.explanation_id;
 ELSE
  RETURN false;
 END IF;
 RETURN true;
END
$function$;
REVOKE ALL ON FUNCTION workspace.finish_explanation(uuid,uuid,text,jsonb) FROM PUBLIC;

COMMIT;

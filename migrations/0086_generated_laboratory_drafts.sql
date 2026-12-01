BEGIN;

-- Agent-generated laboratory drafts. A catalog manager asks a separately
-- approved local model to propose an artifact-integrity exercise from one
-- approved lesson edition. The trusted worker composes and validates the
-- document in Rust. Confirmation later goes through the scenario studio, so
-- runtime qualification and independent review stay mandatory.

-- An approval covers one prompt policy. Grounded explanations and laboratory
-- drafts are evaluated separately, and neither registry may borrow the other's.
ALTER TABLE retrieval.generation_model_approval
 DROP CONSTRAINT generation_model_approval_prompt_policy_check,
 ADD CONSTRAINT generation_model_approval_prompt_policy_check
  CHECK(prompt_policy IN ('grounded-draft/1','laboratory-draft/1'));

CREATE FUNCTION retrieval.require_grounded_approval_policy()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF NEW.approval_id IS NOT NULL AND NOT EXISTS(
  SELECT FROM retrieval.generation_model_approval AS approval
  WHERE approval.approval_id=NEW.approval_id AND approval.prompt_policy='grounded-draft/1'
 ) THEN
  RAISE EXCEPTION 'grounded generation requires a grounded-draft approval'
   USING ERRCODE='23514',CONSTRAINT='generation_model_policy';
 END IF;
 RETURN NEW;
END
$function$;

CREATE TRIGGER generation_model_policy
BEFORE INSERT OR UPDATE OF approval_id ON retrieval.generation_model
FOR EACH ROW EXECUTE FUNCTION retrieval.require_grounded_approval_policy();

CREATE TABLE simulation.scenario_generation_model (
 model_id text PRIMARY KEY CHECK(length(model_id) BETWEEN 1 AND 128 AND model_id=btrim(model_id)),
 provider_model text NOT NULL,
 provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
 approval_id uuid NOT NULL UNIQUE,
 enabled boolean NOT NULL DEFAULT false,
 FOREIGN KEY(approval_id,provider_model,provider_digest)
  REFERENCES retrieval.generation_model_approval(approval_id,provider_model,provider_digest)
);

CREATE FUNCTION simulation.protect_scenario_generation_model()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'laboratory generation model identity is reserved' USING ERRCODE='23514';
 END IF;
 IF TG_OP='UPDATE' AND (NEW.model_id,NEW.provider_model,NEW.provider_digest,NEW.approval_id)
  IS DISTINCT FROM (OLD.model_id,OLD.provider_model,OLD.provider_digest,OLD.approval_id) THEN
  RAISE EXCEPTION 'laboratory generation model binding is immutable' USING ERRCODE='23514';
 END IF;
 IF NOT EXISTS(
  SELECT FROM retrieval.generation_model_approval AS approval
  WHERE approval.approval_id=NEW.approval_id AND approval.prompt_policy='laboratory-draft/1'
 ) THEN
  RAISE EXCEPTION 'laboratory generation requires a laboratory-draft approval'
   USING ERRCODE='23514',CONSTRAINT='scenario_generation_model_policy';
 END IF;
 RETURN NEW;
END
$function$;

CREATE TRIGGER scenario_generation_model_binding
BEFORE INSERT OR UPDATE OR DELETE ON simulation.scenario_generation_model
FOR EACH ROW EXECUTE FUNCTION simulation.protect_scenario_generation_model();

CREATE TABLE simulation.scenario_generation_job (
 request_id uuid PRIMARY KEY,
 program_id text NOT NULL,
 program_uuid uuid NOT NULL,
 edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
 curriculum_version text NOT NULL,
 objective_id text NOT NULL,
 locale text NOT NULL CHECK(locale IN ('en-US','pt-BR')),
 source_url text NOT NULL CHECK(source_url ~ '^https://' AND length(source_url)<=2048),
 scenario_code text NOT NULL UNIQUE CHECK(scenario_code ~ '^generated-[0-9a-f]{32}$'),
 actor_tenant_id uuid NOT NULL,
 actor_user_id uuid NOT NULL,
 consented_at timestamptz NOT NULL,
 model_id text NOT NULL REFERENCES simulation.scenario_generation_model(model_id),
 provider_model text NOT NULL,
 provider_digest text NOT NULL CHECK(provider_digest ~ '^[0-9a-f]{64}$'),
 state text NOT NULL DEFAULT 'queued' CHECK(state IN ('queued','leased','completed','failed')),
 attempts smallint NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 2),
 lease_id uuid,
 lease_expires_at timestamptz,
 document jsonb CHECK(document IS NULL OR pg_catalog.pg_column_size(document)<=131072),
 failure text CHECK(failure IS NULL OR failure IN ('provider_unavailable','invalid_output','unavailable','expired')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 expires_at timestamptz NOT NULL,
 finished_at timestamptz,
 CHECK(expires_at>created_at),
 CHECK((state='leased')=(lease_id IS NOT NULL AND lease_expires_at IS NOT NULL)),
 CHECK((state='completed')=(document IS NOT NULL)),
 CHECK((state='failed')=(failure IS NOT NULL)),
 CHECK((state IN ('completed','failed'))=(finished_at IS NOT NULL))
);

CREATE INDEX scenario_generation_pending
 ON simulation.scenario_generation_job(created_at,request_id) WHERE state IN ('queued','leased');
CREATE UNIQUE INDEX scenario_generation_one_pending_per_manager
 ON simulation.scenario_generation_job(actor_tenant_id,actor_user_id) WHERE state IN ('queued','leased');

CREATE FUNCTION simulation.author_request_scenario_generation(
 session_token text,program_uuid uuid,request_uuid uuid,requested_edition uuid,
 requested_model text,consent boolean
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; prior simulation.scenario_generation_job%ROWTYPE;
 lesson record; model simulation.scenario_generation_model%ROWTYPE; now_at timestamptz;
BEGIN
 SELECT * INTO STRICT authority FROM identity.lock_platform_catalog_manager(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF request_uuid IS NULL OR request_uuid='00000000-0000-0000-0000-000000000000'
  OR program_uuid IS NULL OR requested_edition IS NULL OR requested_model IS NULL THEN
  RETURN 'invalid';
 END IF;
 IF consent IS DISTINCT FROM true THEN RETURN 'consent_required'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(request_uuid::text,86));
 SELECT * INTO prior FROM simulation.scenario_generation_job AS job WHERE job.request_id=request_uuid;
 IF FOUND THEN
  RETURN CASE WHEN prior.program_uuid=program_uuid AND prior.edition_id=requested_edition
    AND prior.model_id=requested_model
    AND (prior.actor_tenant_id,prior.actor_user_id)=(authority.actor_tenant_id,authority.actor_user_id)
   THEN 'replayed' ELSE 'conflict' END;
 END IF;
 SELECT edition.edition_id,edition.program_id,edition.curriculum_version,edition.objective_id,
  edition.locale,edition.source_urls[1] AS source_url
 INTO lesson
 FROM content.lesson AS edition
 JOIN content.approval AS approval USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=edition.program_id
 WHERE edition.edition_id=requested_edition AND program.public_id=program_uuid
  AND edition.locale IN ('en-US','pt-BR')
 FOR SHARE OF edition,approval;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 IF lesson.source_url IS NULL OR lesson.source_url!~'^https://' THEN RETURN 'not_found'; END IF;
 SELECT configured.* INTO model FROM simulation.scenario_generation_model AS configured
 WHERE configured.model_id=requested_model AND configured.enabled FOR SHARE;
 IF NOT FOUND THEN RETURN 'unavailable'; END IF;
 IF EXISTS(SELECT FROM simulation.scenario_generation_job AS job
  WHERE (job.actor_tenant_id,job.actor_user_id)=(authority.actor_tenant_id,authority.actor_user_id)
   AND job.state IN ('queued','leased') AND job.expires_at>clock_timestamp()) THEN
  RETURN 'busy';
 END IF;
 -- An abandoned pending request must not block the manager's next one.
 UPDATE simulation.scenario_generation_job AS job
 SET state='failed',failure='expired',lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE (job.actor_tenant_id,job.actor_user_id)=(authority.actor_tenant_id,authority.actor_user_id)
  AND job.state IN ('queued','leased') AND job.expires_at<=clock_timestamp();
 now_at:=clock_timestamp();
 INSERT INTO simulation.scenario_generation_job(
  request_id,program_id,program_uuid,edition_id,curriculum_version,objective_id,locale,
  source_url,scenario_code,actor_tenant_id,actor_user_id,consented_at,model_id,
  provider_model,provider_digest,created_at,expires_at
 ) VALUES (
  request_uuid,lesson.program_id,program_uuid,lesson.edition_id,lesson.curriculum_version,
  lesson.objective_id,lesson.locale,lesson.source_url,
  'generated-'||replace(request_uuid::text,'-',''),
  authority.actor_tenant_id,authority.actor_user_id,now_at,model.model_id,
  model.provider_model,model.provider_digest,now_at,now_at+interval '10 minutes'
 );
 IF authority.expires_at<=clock_timestamp() THEN
  RAISE EXCEPTION 'laboratory generation session expired' USING ERRCODE='P0086';
 END IF;
 RETURN 'created';
EXCEPTION WHEN SQLSTATE 'P0086' THEN RETURN 'unauthenticated';
END
$function$;

CREATE FUNCTION simulation.author_scenario_generation(
 session_token text,program_uuid uuid,request_uuid uuid
)
RETURNS TABLE(state text,failure text,document text,model_id text,edition_id uuid,
 edition_title text,objective_id text,locale text,scenario_code text,created_at timestamptz)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM identity.lock_platform_catalog_manager(session_token,false);
 IF authority.status<>'authorized' THEN
  RAISE EXCEPTION 'laboratory generation is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN QUERY
 SELECT CASE WHEN job.state IN ('queued','leased') AND job.expires_at<=clock_timestamp()
   THEN 'failed' ELSE job.state END,
  CASE WHEN job.state IN ('queued','leased') AND job.expires_at<=clock_timestamp()
   THEN 'expired' ELSE job.failure END,
  job.document::text,job.model_id,job.edition_id,lesson.title,job.objective_id,job.locale,
  job.scenario_code,job.created_at
 FROM simulation.scenario_generation_job AS job
 JOIN content.lesson AS lesson ON lesson.edition_id=job.edition_id
 WHERE job.request_id=request_uuid AND job.program_uuid=author_scenario_generation.program_uuid
  AND (job.actor_tenant_id,job.actor_user_id)=(authority.actor_tenant_id,authority.actor_user_id);
END
$function$;

-- The worker claims one job at a time. The lesson must still be approved, the
-- model still enabled with the same pin, and the requester still a manager.
CREATE FUNCTION simulation.claim_scenario_generation()
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE job simulation.scenario_generation_job%ROWTYPE; lesson record; lease uuid:=gen_random_uuid();
BEGIN
 UPDATE simulation.scenario_generation_job AS expired
 SET state='failed',failure='expired',lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
 WHERE expired.request_id IN (
  SELECT candidate.request_id FROM simulation.scenario_generation_job AS candidate
  WHERE candidate.state IN ('queued','leased') AND candidate.expires_at<=clock_timestamp()
  ORDER BY candidate.created_at LIMIT 32 FOR UPDATE SKIP LOCKED
 );
 SELECT candidate.* INTO job FROM simulation.scenario_generation_job AS candidate
 WHERE (candidate.state='queued'
     OR (candidate.state='leased' AND candidate.lease_expires_at<=clock_timestamp()))
  AND candidate.expires_at>clock_timestamp()
 ORDER BY candidate.created_at,candidate.request_id LIMIT 1 FOR UPDATE SKIP LOCKED;
 IF NOT FOUND THEN RETURN NULL; END IF;
 SELECT edition.title,edition.body INTO lesson
 FROM content.lesson AS edition
 JOIN content.approval AS approval USING(program_id,curriculum_version,lesson_id,locale,revision)
 WHERE edition.edition_id=job.edition_id;
 IF NOT FOUND OR job.attempts>=2 OR NOT EXISTS(
   SELECT FROM simulation.scenario_generation_model AS model
   WHERE model.model_id=job.model_id AND model.enabled
    AND (model.provider_model,model.provider_digest)=(job.provider_model,job.provider_digest))
  OR NOT EXISTS(
   SELECT FROM identity.platform_catalog_manager AS manager
   WHERE (manager.tenant_id,manager.user_id)=(job.actor_tenant_id,job.actor_user_id)) THEN
  UPDATE simulation.scenario_generation_job AS stopped
  SET state='failed',failure='unavailable',lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE stopped.request_id=job.request_id;
  RETURN jsonb_build_object('request_id',job.request_id,'skipped',true);
 END IF;
 UPDATE simulation.scenario_generation_job AS claimed
 SET state='leased',attempts=claimed.attempts+1,lease_id=lease,
  lease_expires_at=least(claimed.expires_at,clock_timestamp()+interval '2 minutes')
 WHERE claimed.request_id=job.request_id;
 RETURN jsonb_build_object(
  'request_id',job.request_id,'lease',lease,'locale',job.locale,
  'objective',job.objective_id,'source',job.source_url,'code',job.scenario_code,
  'provider_model',job.provider_model,'provider_digest',job.provider_digest,
  'lesson_title',lesson.title,'lesson_body',left(lesson.body,6000)
 );
END
$function$;

CREATE FUNCTION simulation.finish_scenario_generation(
 requested_job uuid,requested_lease uuid,outcome text,composed jsonb
)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE job simulation.scenario_generation_job%ROWTYPE;
BEGIN
 SELECT current_job.* INTO job FROM simulation.scenario_generation_job AS current_job
 WHERE current_job.request_id=requested_job FOR UPDATE;
 IF NOT FOUND OR job.state<>'leased' OR job.lease_id IS DISTINCT FROM requested_lease
  OR job.lease_expires_at<=clock_timestamp() THEN
  RETURN false;
 END IF;
 IF outcome='completed' THEN
  -- Rust composed and validated the document. Bind it to the server scope.
  IF composed IS NULL OR jsonb_typeof(composed)<>'object'
   OR composed->>'id' IS DISTINCT FROM job.scenario_code
   OR composed->>'objective' IS DISTINCT FROM job.objective_id
   OR composed->>'source' IS DISTINCT FROM job.source_url
   OR composed->'version' IS DISTINCT FROM '1'::jsonb THEN
   RETURN false;
  END IF;
  UPDATE simulation.scenario_generation_job AS finished
  SET state='completed',document=composed,lease_id=NULL,lease_expires_at=NULL,
   finished_at=clock_timestamp()
  WHERE finished.request_id=job.request_id;
 ELSIF outcome='provider_unavailable' AND job.attempts<2 THEN
  UPDATE simulation.scenario_generation_job AS retried
  SET state='queued',lease_id=NULL,lease_expires_at=NULL
  WHERE retried.request_id=job.request_id;
 ELSIF outcome IN ('provider_unavailable','invalid_output') AND composed IS NULL THEN
  UPDATE simulation.scenario_generation_job AS failed
  SET state='failed',failure=outcome,lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE failed.request_id=job.request_id;
 ELSE
  RETURN false;
 END IF;
 RETURN true;
END
$function$;

REVOKE ALL ON simulation.scenario_generation_model,simulation.scenario_generation_job FROM PUBLIC;
REVOKE ALL ON FUNCTION retrieval.require_grounded_approval_policy(),
 simulation.protect_scenario_generation_model(),
 simulation.author_request_scenario_generation(text,uuid,uuid,uuid,text,boolean),
 simulation.author_scenario_generation(text,uuid,uuid),
 simulation.claim_scenario_generation(),
 simulation.finish_scenario_generation(uuid,uuid,text,jsonb)
FROM PUBLIC;

COMMIT;

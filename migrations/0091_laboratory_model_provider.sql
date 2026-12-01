BEGIN;

-- A laboratory drafting model names its provider (ADR 0012). The binding stays
-- immutable. An OpenAI entry pins a dated snapshot through a derived digest.
ALTER TABLE simulation.scenario_generation_model
 ADD COLUMN provider text NOT NULL DEFAULT 'ollama' CHECK(provider IN ('ollama','openai')),
 ADD CONSTRAINT scenario_generation_model_openai_snapshot CHECK(
  provider<>'openai' OR (
   provider_model ~ '^[a-z0-9][a-z0-9.-]*-[0-9]{4}-[0-9]{2}-[0-9]{2}$'
   AND provider_digest=encode(public.digest('openai-model:'||provider_model,'sha256'),'hex')
  ));

CREATE OR REPLACE FUNCTION simulation.protect_scenario_generation_model()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'laboratory generation model identity is reserved' USING ERRCODE='23514';
 END IF;
 IF TG_OP='UPDATE' AND (NEW.model_id,NEW.provider,NEW.provider_model,NEW.provider_digest,NEW.approval_id)
  IS DISTINCT FROM (OLD.model_id,OLD.provider,OLD.provider_model,OLD.provider_digest,OLD.approval_id) THEN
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

ALTER TABLE simulation.scenario_generation_job
 ADD COLUMN provider text NOT NULL DEFAULT 'ollama' CHECK(provider IN ('ollama','openai'));

-- The job records the provider of its pinned model at request time.
CREATE FUNCTION simulation.copy_scenario_generation_provider()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 SELECT model.provider INTO STRICT NEW.provider
 FROM simulation.scenario_generation_model AS model WHERE model.model_id=NEW.model_id;
 RETURN NEW;
END
$function$;

CREATE TRIGGER scenario_generation_provider
BEFORE INSERT ON simulation.scenario_generation_job
FOR EACH ROW EXECUTE FUNCTION simulation.copy_scenario_generation_provider();

CREATE OR REPLACE FUNCTION simulation.claim_scenario_generation()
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
 SELECT edition.edition_id INTO lesson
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
 -- Authorize exactly one registered tool for this attempt. The lesson text is
 -- released only by that tool, in a later transaction.
 INSERT INTO agent_tools.laboratory_execution(request_id,attempt_no,tool_id,tool_version,authorized_at)
 VALUES(job.request_id,job.attempts+1,'learning.read_approved_lesson',1,clock_timestamp());
 RETURN jsonb_build_object(
  'request_id',job.request_id,'lease',lease,'locale',job.locale,
  'objective',job.objective_id,'source',job.source_url,'code',job.scenario_code,
  'provider',job.provider,'provider_model',job.provider_model,'provider_digest',job.provider_digest
 );
END
$function$;

-- The request page names the provider and snapshot that will receive the lesson.
CREATE FUNCTION simulation.scenario_generation_model_label(requested_model text)
RETURNS TABLE(provider text,provider_model text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
 SELECT model.provider,model.provider_model FROM simulation.scenario_generation_model AS model
 WHERE model.model_id=requested_model AND model.enabled
$function$;

REVOKE ALL ON FUNCTION simulation.copy_scenario_generation_provider(),
 simulation.scenario_generation_model_label(text) FROM PUBLIC;

COMMIT;

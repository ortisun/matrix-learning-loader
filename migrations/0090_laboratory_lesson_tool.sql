BEGIN;

-- Laboratory drafts read their lesson through the registered
-- learning.read_approved_lesson tool, with an authorization record and an
-- execution receipt per attempt, like grounded generation.

CREATE TABLE agent_tools.laboratory_execution (
 request_id uuid NOT NULL REFERENCES simulation.scenario_generation_job(request_id) ON DELETE CASCADE,
 attempt_no smallint NOT NULL CHECK(attempt_no BETWEEN 1 AND 2),
 tool_id text NOT NULL CHECK(tool_id ~ '^[a-z][a-z0-9_.]{0,127}$'),
 tool_version smallint NOT NULL CHECK(tool_version>0),
 authorization_xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
 authorized_at timestamptz NOT NULL,
 executed_at timestamptz CHECK(executed_at>=authorized_at),
 PRIMARY KEY(request_id,attempt_no,tool_id,tool_version)
);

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
  'provider_model',job.provider_model,'provider_digest',job.provider_digest
 );
END
$function$;

-- The registered tool. NULL is a refusal. The authorization must come from an
-- earlier transaction, so a claimant cannot read the lesson and roll back the
-- only audit record.
CREATE FUNCTION simulation.read_scenario_generation_source(requested_job uuid,requested_lease uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE job simulation.scenario_generation_job%ROWTYPE; lesson record;
BEGIN
 IF requested_job IS NULL OR requested_lease IS NULL THEN RETURN NULL; END IF;
 SELECT candidate.* INTO job FROM simulation.scenario_generation_job AS candidate
 WHERE candidate.request_id=requested_job AND candidate.state='leased'
  AND candidate.lease_id=requested_lease AND candidate.lease_expires_at>clock_timestamp()
  AND candidate.expires_at>clock_timestamp()
 FOR UPDATE SKIP LOCKED;
 IF NOT FOUND THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT FROM agent_tools.laboratory_execution AS execution
  WHERE execution.request_id=job.request_id AND execution.attempt_no=job.attempts
   AND execution.tool_id='learning.read_approved_lesson' AND execution.tool_version=1
   AND execution.authorization_xid IS DISTINCT FROM pg_current_xact_id_if_assigned())
 THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT FROM simulation.scenario_generation_model AS model
   WHERE model.model_id=job.model_id AND model.enabled
    AND (model.provider_model,model.provider_digest)=(job.provider_model,job.provider_digest))
  OR NOT EXISTS(SELECT FROM identity.platform_catalog_manager AS manager
   WHERE (manager.tenant_id,manager.user_id)=(job.actor_tenant_id,job.actor_user_id)) THEN
  RETURN NULL;
 END IF;
 SELECT edition.title,left(edition.body,6000) AS excerpt INTO lesson
 FROM content.lesson AS edition
 JOIN content.approval AS approval USING(program_id,curriculum_version,lesson_id,locale,revision)
 WHERE edition.edition_id=job.edition_id
 FOR SHARE OF edition,approval;
 IF NOT FOUND OR btrim(lesson.title)='' OR btrim(lesson.excerpt)='' THEN RETURN NULL; END IF;
 UPDATE agent_tools.laboratory_execution AS execution
 SET executed_at=coalesce(execution.executed_at,clock_timestamp())
 WHERE execution.request_id=job.request_id AND execution.attempt_no=job.attempts
  AND execution.tool_id='learning.read_approved_lesson' AND execution.tool_version=1;
 RETURN jsonb_build_object('title',lesson.title,'excerpt',lesson.excerpt);
END
$function$;

CREATE OR REPLACE FUNCTION simulation.finish_scenario_generation(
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
  -- A draft is accepted only after the registered tool released its source.
  IF NOT EXISTS(SELECT FROM agent_tools.laboratory_execution AS execution
   WHERE execution.request_id=job.request_id AND execution.attempt_no=job.attempts
    AND execution.tool_id='learning.read_approved_lesson' AND execution.tool_version=1
    AND execution.executed_at IS NOT NULL) THEN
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
 ELSIF outcome IN ('provider_unavailable','invalid_output','unavailable') AND composed IS NULL THEN
  UPDATE simulation.scenario_generation_job AS failed
  SET state='failed',failure=outcome,lease_id=NULL,lease_expires_at=NULL,finished_at=clock_timestamp()
  WHERE failed.request_id=job.request_id;
 ELSE
  RETURN false;
 END IF;
 RETURN true;
END
$function$;

REVOKE ALL ON agent_tools.laboratory_execution FROM PUBLIC;
REVOKE ALL ON FUNCTION simulation.read_scenario_generation_source(uuid,uuid) FROM PUBLIC;

COMMIT;

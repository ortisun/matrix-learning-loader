BEGIN;

-- ADR 0018: kubernetes-task/v1 laboratories are scenarios published through
-- the same import, qualification and review pipeline as container scenarios.
-- The qualification contract is derived from the stored document's format.

-- Documents ------------------------------------------------------------------

ALTER FUNCTION simulation.valid_browser_scenario_document(jsonb,text)
 RENAME TO valid_container_scenario_document;

-- learning_domain::kubernetes_task::Task remains the nested validator; this
-- boundary pins the top-level shape and the fields that identify a revision.
CREATE FUNCTION simulation.valid_kubernetes_task_document(
 requested_document jsonb,requested_objective text
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF requested_document IS NULL
  OR jsonb_typeof(requested_document) IS DISTINCT FROM 'object'
  OR requested_objective IS NULL OR requested_objective=''
  OR octet_length(convert_to(requested_document::text,'UTF8'))>131072
  OR NOT requested_document ?& ARRAY[
   'format','id','version','program','objective','title','instructions',
   'source','ttl_seconds','cluster','setup','checks','solution'
  ]
  OR requested_document-ARRAY[
   'format','id','version','program','objective','title','instructions',
   'source','ttl_seconds','cluster','setup','checks','solution'
  ]<>'{}'::jsonb
  OR requested_document->>'format'<>'kubernetes-task/v1'
  OR jsonb_typeof(requested_document->'id') IS DISTINCT FROM 'string'
  OR requested_document->>'id' !~ '^[a-z0-9][a-z0-9-]{0,63}$'
  OR jsonb_typeof(requested_document->'version') IS DISTINCT FROM 'number'
  OR requested_document->>'version' !~ '^[0-9]{1,10}$'
  OR (requested_document->>'version')::numeric NOT BETWEEN 1 AND 4294967295
  OR jsonb_typeof(requested_document->'program') IS DISTINCT FROM 'string'
  OR requested_document->>'program' !~ '^[a-z0-9][a-z0-9-]{0,63}$'
  OR jsonb_typeof(requested_document->'objective') IS DISTINCT FROM 'string'
  OR requested_document->>'objective'<>requested_objective
  OR jsonb_typeof(requested_document->'title') IS DISTINCT FROM 'string'
  OR requested_document->>'title'<>btrim(requested_document->>'title')
  OR length(requested_document->>'title') NOT BETWEEN 1 AND 512
  OR requested_document->>'title' ~ '[[:cntrl:]]'
  OR jsonb_typeof(requested_document->'instructions') IS DISTINCT FROM 'string'
  OR length(btrim(requested_document->>'instructions'))=0
  OR jsonb_typeof(requested_document->'source') IS DISTINCT FROM 'string'
  OR requested_document->>'source' !~ '^https://[^[:space:]]+$'
  OR jsonb_typeof(requested_document->'ttl_seconds') IS DISTINCT FROM 'number'
  OR requested_document->>'ttl_seconds' !~ '^[0-9]{3,4}$'
  OR (requested_document->>'ttl_seconds')::integer NOT BETWEEN 300 AND 7200
  OR jsonb_typeof(requested_document->'cluster') IS DISTINCT FROM 'object'
  OR requested_document->'cluster'->>'access' NOT IN ('namespace','cluster-admin')
  OR jsonb_typeof(requested_document->'setup') IS DISTINCT FROM 'array'
  OR jsonb_typeof(requested_document->'solution') IS DISTINCT FROM 'array'
  OR jsonb_typeof(requested_document->'checks') IS DISTINCT FROM 'array'
  OR jsonb_array_length(requested_document->'checks') NOT BETWEEN 1 AND 32
 THEN RETURN false; END IF;
 RETURN true;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN
 RETURN false;
END
$function$;

CREATE FUNCTION simulation.valid_browser_scenario_document(
 requested_document jsonb,requested_objective text
)
RETURNS boolean LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT CASE
  WHEN jsonb_typeof(requested_document)='object'
   AND requested_document ? 'format'
  THEN coalesce(simulation.valid_kubernetes_task_document(
   requested_document,requested_objective
  ),false)
  ELSE coalesce(simulation.valid_container_scenario_document(
   requested_document,requested_objective
  ),false)
 END
$function$;

-- The scenario row's TTL is the attempt lifetime; for a task it must equal the
-- document's own ttl_seconds.
ALTER TABLE simulation.scenario ADD CONSTRAINT scenario_kubernetes_task_ttl CHECK(
 coalesce(specification->>'format','')<>'kubernetes-task/v1'
 OR ttl_seconds::text=specification->>'ttl_seconds'
);

-- Qualification evidence -------------------------------------------------------

CREATE FUNCTION simulation.scenario_qualification_contract(requested_document jsonb)
RETURNS text LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT CASE WHEN requested_document->>'format'='kubernetes-task/v1'
  THEN 'kubernetes-task/v1' ELSE 'container-artifact-integrity/v1' END
$function$;

-- The report of kind-task-lab verification: the untouched setup scores below
-- 50, the reference solution 100, and every evaluation lists the document's
-- checks in order with a score equal to the points of the passed checks.
CREATE FUNCTION simulation.valid_kubernetes_task_qualification_report(
 requested_document jsonb,requested_report jsonb
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 phase text;
 evaluation jsonb;
 item jsonb;
 expected jsonb;
 check_count integer;
 total integer;
 position integer;
BEGIN
 IF requested_document IS NULL OR requested_report IS NULL
  OR jsonb_typeof(requested_report) IS DISTINCT FROM 'object'
  OR jsonb_typeof(requested_document->'checks') IS DISTINCT FROM 'array'
  OR octet_length(convert_to(requested_report::text,'UTF8'))>65536
  OR NOT requested_report ?& ARRAY[
   'contract','evaluator','scenario','version','scenario_fingerprint',
   'node_image','setup','solution'
  ]
  OR requested_report-ARRAY[
   'contract','evaluator','scenario','version','scenario_fingerprint',
   'node_image','setup','solution'
  ]<>'{}'::jsonb
  OR requested_report->>'contract' IS DISTINCT FROM 'kubernetes-task/v1'
  OR requested_report->>'evaluator' IS DISTINCT FROM 'kubernetes-task/1'
  OR requested_report->'scenario' IS DISTINCT FROM requested_document->'id'
  OR requested_report->'version' IS DISTINCT FROM requested_document->'version'
  OR requested_report->>'scenario_fingerprint' IS DISTINCT FROM encode(
   public.digest(convert_to(requested_document::text,'UTF8'),'sha256'),'hex'
  )
  OR requested_report->>'node_image' IS DISTINCT FROM
   'kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5'
 THEN RETURN false; END IF;
 check_count:=jsonb_array_length(requested_document->'checks');
 FOREACH phase IN ARRAY ARRAY['setup','solution'] LOOP
  evaluation:=requested_report->phase;
  IF jsonb_typeof(evaluation) IS DISTINCT FROM 'object'
   OR NOT evaluation ?& ARRAY['score','checks']
   OR evaluation-ARRAY['score','checks']<>'{}'::jsonb
   OR jsonb_typeof(evaluation->'score') IS DISTINCT FROM 'number'
   OR jsonb_typeof(evaluation->'checks') IS DISTINCT FROM 'array'
   OR jsonb_array_length(evaluation->'checks')<>check_count
  THEN RETURN false; END IF;
  total:=0;
  FOR position IN 0..check_count-1 LOOP
   item:=evaluation->'checks'->position;
   expected:=requested_document->'checks'->position;
   IF jsonb_typeof(item) IS DISTINCT FROM 'object'
    OR NOT item ?& ARRAY['id','passed','points']
    OR item-ARRAY['id','passed','points']<>'{}'::jsonb
    OR item->'id' IS DISTINCT FROM expected->'id'
    OR item->'points' IS DISTINCT FROM expected->'points'
    OR jsonb_typeof(item->'passed') IS DISTINCT FROM 'boolean'
   THEN RETURN false; END IF;
   IF (item->>'passed')::boolean THEN
    total:=total+(item->>'points')::integer;
   END IF;
  END LOOP;
  IF evaluation->>'score'<>total::text THEN RETURN false; END IF;
 END LOOP;
 RETURN (requested_report->'setup'->>'score')::integer<50
  AND (requested_report->'solution'->>'score')::integer=100;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN
 RETURN false;
END
$function$;

ALTER FUNCTION simulation.valid_scenario_qualification_report(jsonb,jsonb)
 RENAME TO valid_container_scenario_qualification_report;

CREATE FUNCTION simulation.valid_scenario_qualification_report(
 requested_document jsonb,requested_report jsonb
)
RETURNS boolean LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT coalesce(CASE simulation.scenario_qualification_contract(requested_document)
  WHEN 'kubernetes-task/v1' THEN
   simulation.valid_kubernetes_task_qualification_report(requested_document,requested_report)
  ELSE
   simulation.valid_container_scenario_qualification_report(requested_document,requested_report)
 END,false)
$function$;

ALTER TABLE simulation.browser_scenario_qualification_event
 DROP CONSTRAINT browser_scenario_qualification_event_contract_check,
 ADD CONSTRAINT browser_scenario_qualification_event_contract_check
  CHECK(contract IN ('container-artifact-integrity/v1','kubernetes-task/v1'));

-- Contract-aware pipeline functions ------------------------------------------

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.check_browser_scenario_qualification_event()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE selected simulation.scenario%ROWTYPE; reviewed boolean; held boolean;
BEGIN
 SELECT scenario.* INTO selected
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=NEW.scenario_id
 FOR NO KEY UPDATE OF scenario;
 IF NOT FOUND THEN
  RAISE EXCEPTION 'invalid browser scenario qualification event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_qualification_event';
 END IF;
 SELECT EXISTS(
  SELECT FROM simulation.browser_scenario_review_event AS review
  WHERE review.scenario_id=selected.id
 ) INTO reviewed;
 SELECT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_hold AS hold
  JOIN simulation.browser_scenario_review_event AS review
   ON review.event_id=hold.review_event_id
  WHERE hold.scenario_id=selected.id
   AND hold.cancelled_at IS NULL
   AND hold.scenario_material_digest=simulation.scenario_material_digest(selected.id)
   AND review.scenario_id=selected.id
   AND review.material_digest=hold.scenario_material_digest
 ) INTO held;
 IF selected.approved OR (reviewed AND NOT held)
  OR NEW.scenario_material_digest IS DISTINCT FROM
     simulation.scenario_material_digest(selected.id)
  OR NOT simulation.valid_scenario_qualification_report(
   selected.specification,NEW.report
  )
 THEN
  RAISE EXCEPTION 'invalid browser scenario qualification event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_qualification_event';
 END IF;
 NEW.provider_fingerprint:=encode(
  public.digest(convert_to(selected.specification::text,'UTF8'),'sha256'),'hex'
 );
 NEW.contract:=simulation.scenario_qualification_contract(selected.specification);
 NEW.qualification_xid:=pg_current_xact_id();
 NEW.completed_at:=clock_timestamp();
 RETURN NEW;
END
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.guard_scenario_qualification_hold()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF TG_OP='UPDATE' THEN
  IF (NEW.scenario_id,NEW.review_event_id,NEW.scenario_material_digest,
      NEW.created_at) IS DISTINCT FROM
     (OLD.scenario_id,OLD.review_event_id,OLD.scenario_material_digest,
      OLD.created_at)
   OR OLD.cancelled_at IS NOT NULL OR NEW.cancelled_at IS NULL
   OR NEW.cancelled_at<OLD.created_at
   OR EXISTS(
    SELECT FROM simulation.scenario AS scenario
    WHERE scenario.id=OLD.scenario_id AND scenario.approved
   )
  THEN
   RAISE EXCEPTION 'browser scenario qualification holds are immutable'
    USING ERRCODE='55000';
  END IF;
  RETURN NEW;
 END IF;
 IF OLD.cancelled_at IS NOT NULL OR NOT EXISTS(
  SELECT FROM simulation.scenario AS scenario
  JOIN simulation.browser_scenario_qualification_event AS qualification
   ON qualification.scenario_id=scenario.id
  JOIN simulation.browser_scenario_review_event AS review
   ON review.event_id=OLD.review_event_id AND review.scenario_id=scenario.id
  WHERE scenario.id=OLD.scenario_id AND scenario.approved
   AND review.material_digest=OLD.scenario_material_digest
   AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
   AND qualification.scenario_material_digest=OLD.scenario_material_digest
   AND qualification.qualification_xid=pg_current_xact_id_if_assigned()
 ) THEN
  RAISE EXCEPTION 'browser scenario qualification hold requires reactivation'
   USING ERRCODE='55000';
 END IF;
 RETURN OLD;
END
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.check_browser_scenario_review_event()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authored simulation.browser_scenario_author_event%ROWTYPE;
BEGIN
 SELECT event.* INTO authored
 FROM simulation.browser_scenario_author_event AS event
 JOIN simulation.scenario AS scenario ON scenario.id=event.scenario_id
 WHERE event.scenario_id=NEW.scenario_id AND NOT scenario.approved
 FOR NO KEY UPDATE OF scenario;
 IF NOT FOUND OR authored.actor_user_id=NEW.actor_user_id
  OR NEW.material_digest IS DISTINCT FROM
     simulation.scenario_material_digest(NEW.scenario_id)
  OR NOT EXISTS(
   SELECT FROM simulation.browser_scenario_qualification_event AS qualification
   WHERE qualification.scenario_id=NEW.scenario_id
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
    AND qualification.scenario_material_digest=NEW.material_digest
  )
 THEN
  RAISE EXCEPTION 'invalid browser scenario review event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_event';
 END IF;
 RETURN NEW;
END
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.guard_browser_scenario_mutation()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authored simulation.browser_scenario_author_event%ROWTYPE;
BEGIN
 SELECT event.* INTO authored FROM simulation.browser_scenario_author_event AS event
 WHERE event.scenario_id=OLD.id;
 IF NOT FOUND THEN RETURN CASE WHEN TG_OP='DELETE' THEN OLD ELSE NEW END; END IF;
 IF TG_OP='DELETE' THEN
  RAISE EXCEPTION 'browser scenarios are immutable' USING ERRCODE='55000';
 END IF;
 IF NEW.id IS DISTINCT FROM authored.scenario_id
  OR NEW.program_id IS DISTINCT FROM authored.program_id
  OR NEW.curriculum_version IS DISTINCT FROM authored.curriculum_version
  OR NEW.objective_id IS DISTINCT FROM authored.objective_id
  OR NEW.specification IS DISTINCT FROM authored.document
  OR NEW.ttl_seconds IS DISTINCT FROM authored.ttl_seconds
 THEN
  RAISE EXCEPTION 'browser scenario revisions are immutable' USING ERRCODE='55000';
 END IF;
 IF NEW.approved AND NOT OLD.approved AND NOT (
  EXISTS(
   SELECT FROM simulation.browser_scenario_review_event AS review
   JOIN simulation.browser_scenario_qualification_event AS qualification
    ON qualification.scenario_id=review.scenario_id
   WHERE review.scenario_id=OLD.id
    AND review.material_digest=simulation.scenario_material_digest(OLD.id)
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
    AND qualification.scenario_material_digest=review.material_digest
    AND review.approval_xid=pg_current_xact_id_if_assigned()
  ) OR EXISTS(
   SELECT FROM simulation.browser_scenario_qualification_hold AS hold
   JOIN simulation.browser_scenario_review_event AS review
    ON review.event_id=hold.review_event_id
   JOIN simulation.browser_scenario_qualification_event AS qualification
    ON qualification.scenario_id=hold.scenario_id
   WHERE hold.scenario_id=OLD.id
    AND hold.cancelled_at IS NULL
    AND hold.scenario_material_digest=simulation.scenario_material_digest(OLD.id)
    AND review.scenario_id=OLD.id
    AND review.material_digest=hold.scenario_material_digest
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
    AND qualification.scenario_material_digest=hold.scenario_material_digest
    AND qualification.qualification_xid=pg_current_xact_id_if_assigned()
  )
 ) THEN
  RAISE EXCEPTION 'browser scenario approval requires review and qualification'
   USING ERRCODE='55000';
 END IF;
 RETURN NEW;
END
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.enforce_browser_scenario_review_commit()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF NOT EXISTS(
  SELECT FROM simulation.scenario AS scenario
  JOIN simulation.browser_scenario_qualification_event AS qualification
   ON qualification.scenario_id=scenario.id
  WHERE scenario.id=NEW.scenario_id AND scenario.approved
   AND simulation.scenario_material_digest(scenario.id)=NEW.material_digest
   AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
   AND qualification.scenario_material_digest=NEW.material_digest
 ) THEN
  RAISE EXCEPTION 'browser scenario review was not applied atomically'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_applied';
 END IF;
 RETURN NULL;
END
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.scenario_qualification_input(requested_scenario uuid)
RETURNS TABLE(document text,material_digest text)
LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT scenario.specification::text,
        simulation.scenario_material_digest(scenario.id)
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 LEFT JOIN simulation.browser_scenario_review_event AS review
  ON review.scenario_id=scenario.id
 LEFT JOIN simulation.browser_scenario_qualification_hold AS hold
  ON hold.scenario_id=scenario.id
 AND hold.review_event_id=review.event_id
 AND hold.scenario_material_digest=review.material_digest
 AND hold.cancelled_at IS NULL
 WHERE scenario.id=requested_scenario AND NOT scenario.approved
  AND NOT EXISTS(
   SELECT FROM simulation.browser_scenario_qualification_event AS qualification
   WHERE qualification.scenario_id=scenario.id
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
  )
  AND (review.scenario_id IS NULL OR hold.scenario_id IS NOT NULL)
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.record_scenario_qualification(
 requested_scenario uuid,requested_digest text,requested_report jsonb
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 selected simulation.scenario%ROWTYPE;
 prior simulation.browser_scenario_qualification_event%ROWTYPE;
 actual_digest text;
 has_review boolean;
 has_hold boolean;
BEGIN
 IF requested_scenario IS NULL OR requested_digest IS NULL
  OR requested_digest!~'^[0-9a-f]{64}$'
  OR requested_report IS NULL
  OR jsonb_typeof(requested_report) IS DISTINCT FROM 'object'
 THEN RETURN 'invalid'; END IF;

 SELECT scenario.* INTO selected
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario
 FOR UPDATE OF scenario;
 IF NOT FOUND THEN RETURN 'not_found'; END IF;
 actual_digest:=simulation.scenario_material_digest(selected.id);
 SELECT event.* INTO prior
 FROM simulation.browser_scenario_qualification_event AS event
 WHERE event.scenario_id=selected.id
  AND event.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1');
 IF FOUND THEN
  IF prior.scenario_material_digest=requested_digest
   AND prior.provider_fingerprint=requested_report->>'scenario_fingerprint'
   AND prior.contract=requested_report->>'contract'
   AND prior.report=requested_report
  THEN RETURN 'replayed'; ELSE RETURN 'conflict'; END IF;
 END IF;
 IF actual_digest IS DISTINCT FROM requested_digest THEN RETURN 'stale'; END IF;

 SELECT EXISTS(
  SELECT FROM simulation.browser_scenario_review_event AS review
  WHERE review.scenario_id=selected.id
 ) INTO has_review;
 SELECT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_hold AS hold
  JOIN simulation.browser_scenario_review_event AS review
   ON review.event_id=hold.review_event_id
  WHERE hold.scenario_id=selected.id
   AND hold.cancelled_at IS NULL
   AND hold.scenario_material_digest=actual_digest
   AND review.scenario_id=selected.id
   AND review.material_digest=actual_digest
 ) INTO has_hold;
 IF selected.approved OR (has_review AND NOT has_hold) THEN RETURN 'not_found'; END IF;
 IF NOT simulation.valid_scenario_qualification_report(
  selected.specification,requested_report
 ) THEN RETURN 'invalid'; END IF;

 INSERT INTO simulation.browser_scenario_qualification_event(
  scenario_id,scenario_material_digest,provider_fingerprint,contract,report
 ) VALUES (
  selected.id,actual_digest,requested_report->>'scenario_fingerprint',
  simulation.scenario_qualification_contract(selected.specification),requested_report
 );
 RETURN 'created';
END
$function$;

-- From 0079_scenario_qualification_queue.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.visible_scenario_qualification_status(
 session_token text,requested_scenario uuid
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 manager record;
 reviewer record;
 result text;
 authority_expires_at timestamptz;
BEGIN
 SELECT * INTO STRICT manager
 FROM identity.lock_platform_catalog_manager(session_token,false);
 IF manager.status='authorized' THEN
  authority_expires_at:=manager.expires_at;
 ELSE
  SELECT * INTO STRICT reviewer
  FROM identity.lock_platform_content_reviewer(session_token,false);
  IF reviewer.status<>'authorized' THEN RETURN NULL; END IF;
  authority_expires_at:=reviewer.expires_at;
 END IF;
 SELECT CASE
  WHEN review.scenario_id IS NOT NULL AND NOT scenario.approved
   AND hold.scenario_id IS NULL THEN 'withdrawn'
  WHEN qualification.scenario_id IS NOT NULL THEN 'passed'
  WHEN job.state='running' THEN 'running'
  WHEN job.state='retry' THEN 'retrying'
  WHEN job.state='failed' THEN 'failed'
  WHEN job.state='cancelled' THEN 'cancelled'
  WHEN hold.scenario_id IS NOT NULL THEN 'legacy_hold'
  ELSE 'pending'
 END INTO result
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 LEFT JOIN simulation.browser_scenario_review_event AS review
  ON review.scenario_id=scenario.id
 LEFT JOIN simulation.browser_scenario_qualification_hold AS hold
  ON hold.scenario_id=scenario.id
 AND hold.review_event_id=review.event_id
 AND hold.scenario_material_digest=review.material_digest
 AND hold.cancelled_at IS NULL
 LEFT JOIN simulation.browser_scenario_qualification_event AS qualification
  ON qualification.scenario_id=scenario.id
 AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
 AND qualification.scenario_material_digest=
     simulation.scenario_material_digest(scenario.id)
 LEFT JOIN simulation.browser_scenario_qualification_job AS job
  ON job.scenario_id=scenario.id AND job.material_digest=
     simulation.scenario_material_digest(scenario.id)
 WHERE scenario.id=requested_scenario;
 IF authority_expires_at<=clock_timestamp() THEN RETURN NULL; END IF;
 RETURN result;
END
$function$;

-- From 0078_scenario_qualification.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.approve_browser_scenario(
 session_token text,requested_scenario uuid,requested_digest text,
 requested_rationale text
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 authority record;
 selected simulation.scenario%ROWTYPE;
 authored simulation.browser_scenario_author_event%ROWTYPE;
 reviewed simulation.browser_scenario_review_event%ROWTYPE;
 actual_digest text;
 outcome text;
 authorization_failure text:='unauthenticated';
BEGIN
 SELECT * INTO STRICT authority
 FROM identity.lock_platform_content_reviewer(session_token,true);
 IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
 IF requested_scenario IS NULL OR requested_digest IS NULL
  OR requested_digest!~'^[0-9a-f]{64}$'
  OR requested_rationale IS NULL
  OR length(requested_rationale) NOT BETWEEN 1 AND 2000
  OR length(btrim(requested_rationale,E' \t\n\r'))=0
  OR translate(requested_rationale,E'\n\r\t','') ~ '[[:cntrl:]]'
 THEN RETURN 'invalid'; END IF;
 BEGIN
  SELECT scenario.* INTO selected FROM simulation.scenario AS scenario
  JOIN simulation.browser_scenario_author_event AS event
   ON event.scenario_id=scenario.id
  WHERE scenario.id=requested_scenario FOR UPDATE OF scenario;
  IF NOT FOUND THEN outcome:='not_found';
  ELSE
   SELECT event.* INTO STRICT authored
   FROM simulation.browser_scenario_author_event AS event
   WHERE event.scenario_id=selected.id;
   actual_digest:=simulation.scenario_material_digest(selected.id);
   SELECT event.* INTO reviewed
   FROM simulation.browser_scenario_review_event AS event
   WHERE event.scenario_id=selected.id;
   -- Historical exact replay is resolved before current qualification state.
   IF reviewed.scenario_id IS NOT NULL THEN
    IF reviewed.material_digest=requested_digest
     AND reviewed.rationale=requested_rationale
     AND reviewed.actor_tenant_id=authority.actor_tenant_id
     AND reviewed.actor_user_id=authority.actor_user_id
    THEN outcome:='replayed'; ELSE outcome:='conflict'; END IF;
   ELSIF selected.approved THEN outcome:='conflict';
   ELSIF actual_digest IS DISTINCT FROM requested_digest THEN outcome:='conflict';
   ELSIF authored.actor_user_id=authority.actor_user_id THEN outcome:='self_review';
   ELSIF NOT EXISTS(
    SELECT FROM simulation.browser_scenario_qualification_event AS qualification
    WHERE qualification.scenario_id=selected.id
     AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
     AND qualification.scenario_material_digest=actual_digest
   ) THEN outcome:='qualification_required';
   ELSE
    INSERT INTO simulation.browser_scenario_review_event(
     scenario_id,actor_tenant_id,actor_user_id,material_digest,rationale
    ) VALUES (
     selected.id,authority.actor_tenant_id,authority.actor_user_id,
     requested_digest,requested_rationale
    );
    UPDATE simulation.scenario AS scenario SET approved=true
    WHERE scenario.id=selected.id;
    outcome:='created';
   END IF;
  END IF;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS active_session
   WHERE active_session.token_hash=public.digest(session_token,'sha256')
    AND active_session.tenant_id=authority.actor_tenant_id
    AND active_session.user_id=authority.actor_user_id
    AND active_session.expires_at>clock_timestamp()
    AND active_session.revoked_at IS NULL
  ) THEN
   RAISE EXCEPTION 'scenario reviewer session expired' USING ERRCODE='P0077';
  END IF;
  IF NOT EXISTS(
   SELECT FROM identity.platform_content_reviewer AS reviewer
   WHERE reviewer.tenant_id=authority.actor_tenant_id
    AND reviewer.user_id=authority.actor_user_id
  ) THEN
   authorization_failure:='forbidden';
   RAISE EXCEPTION 'scenario reviewer authority revoked' USING ERRCODE='P0077';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0077' THEN RETURN authorization_failure;
 END;
 RETURN outcome;
END
$function$;

-- From 0079_scenario_qualification_queue.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.finish_scenario_qualification(
 requested_scenario uuid,requested_lease uuid,requested_report jsonb
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 selected_scenario simulation.scenario%ROWTYPE;
 selected_job simulation.browser_scenario_qualification_job%ROWTYPE;
 input record;
 now_at timestamptz;
 record_outcome text;
 timed_out boolean:=false;
BEGIN
 IF requested_scenario IS NULL OR requested_lease IS NULL
  OR requested_report IS NULL
  OR jsonb_typeof(requested_report) IS DISTINCT FROM 'object'
 THEN RETURN 'invalid'; END IF;

 -- Scenario before job is the global mutation order. Retirement and an admin
 -- qualification therefore cannot cross a worker acknowledgement.
 SELECT scenario.* INTO selected_scenario
 FROM simulation.scenario AS scenario
 JOIN simulation.browser_scenario_author_event AS authored
  ON authored.scenario_id=scenario.id
 WHERE scenario.id=requested_scenario FOR UPDATE OF scenario;
 IF NOT FOUND THEN RETURN 'lost'; END IF;
 SELECT job.* INTO selected_job
 FROM simulation.browser_scenario_qualification_job AS job
 WHERE job.scenario_id=requested_scenario FOR UPDATE;
 IF NOT FOUND THEN RETURN 'lost'; END IF;

 -- An exact acknowledgement retry is stable even after lease expiry and never
 -- mutates the already-completed evidence or job.
 IF selected_job.state='completed' THEN
  IF selected_job.acknowledged_lease_token=requested_lease AND EXISTS(
   SELECT FROM simulation.browser_scenario_qualification_event AS qualification
   WHERE qualification.scenario_id=requested_scenario
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1')
    AND qualification.scenario_material_digest=selected_job.material_digest
    AND qualification.report=requested_report
  ) THEN RETURN 'replayed';
  ELSIF selected_job.acknowledged_lease_token=requested_lease THEN RETURN 'invalid';
  ELSE RETURN 'lost';
  END IF;
 END IF;
 IF selected_job.state='cancelled' THEN RETURN 'cancelled'; END IF;
 IF selected_job.state<>'running'
  OR selected_job.lease_token IS DISTINCT FROM requested_lease
 THEN RETURN 'lost'; END IF;

 now_at:=clock_timestamp();
 IF selected_job.lease_expires_at<=now_at THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',now_at
  );
  RETURN 'lost';
 END IF;
 SELECT candidate.* INTO input
 FROM simulation.scenario_qualification_input(requested_scenario) AS candidate;
 IF NOT FOUND OR input.material_digest IS DISTINCT FROM selected_job.material_digest THEN
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=NULL,error_code=NULL,
   updated_at=now_at,finished_at=now_at
  WHERE job.scenario_id=requested_scenario;
  RETURN 'cancelled';
 END IF;
 IF NOT simulation.valid_scenario_qualification_report(
  selected_scenario.specification,requested_report
 ) THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'invalid_report',clock_timestamp()
  );
  RETURN 'invalid';
 END IF;

 -- The subtransaction makes the final lease check authoritative. If database
 -- validation or event triggers run beyond the lease, their writes roll back
 -- before this transaction records a timeout transition.
 IF selected_job.lease_expires_at<=clock_timestamp() THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',clock_timestamp()
  );
  RETURN 'lost';
 END IF;
 BEGIN
  UPDATE simulation.browser_scenario_qualification_job AS job
  SET finishing_xid=pg_current_xact_id()
  WHERE job.scenario_id=requested_scenario AND job.state='running'
   AND job.lease_token=requested_lease;
  record_outcome:=simulation.record_scenario_qualification(
   requested_scenario,selected_job.material_digest,requested_report
  );
  UPDATE simulation.browser_scenario_qualification_job AS job
  SET finishing_xid=NULL
  WHERE job.scenario_id=requested_scenario AND job.state='running'
   AND job.finishing_xid=pg_current_xact_id_if_assigned();
  IF selected_job.lease_expires_at<=clock_timestamp() THEN
   RAISE EXCEPTION 'scenario qualification lease expired'
    USING ERRCODE='P0079';
  END IF;
 EXCEPTION WHEN SQLSTATE 'P0079' THEN timed_out:=true;
 END;
 IF timed_out THEN
  PERFORM simulation.transition_scenario_qualification_failure(
   requested_scenario,'provider_timeout',clock_timestamp()
  );
  RETURN 'lost';
 END IF;
 IF record_outcome='created' THEN RETURN 'completed'; END IF;
 IF record_outcome='replayed' THEN
  now_at:=clock_timestamp();
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='completed',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=requested_lease,error_code=NULL,
   updated_at=now_at,finished_at=now_at
  WHERE job.scenario_id=requested_scenario;
  RETURN 'replayed';
 END IF;
 PERFORM simulation.transition_scenario_qualification_failure(
  requested_scenario,'invalid_report',clock_timestamp()
 );
 RETURN 'invalid';
END
$function$;

-- From 0079_scenario_qualification_queue.sql; only the qualification contract changed.
CREATE OR REPLACE FUNCTION simulation.claim_scenario_qualification(requested_scenario uuid)
RETURNS TABLE(scenario_id uuid,lease_token uuid,document text)
LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 expired record;
 selected simulation.browser_scenario_qualification_job%ROWTYPE;
 input record;
 scan_at timestamptz;
 claim_at timestamptz;
 token uuid;
BEGIN
 scan_at:=clock_timestamp();
 -- Reclaim a bounded batch. Each row is rechecked against a fresh clock after
 -- SKIP LOCKED has acquired it; attempt three becomes terminal failed.
 FOR expired IN
  SELECT job.scenario_id,job.lease_expires_at
  FROM simulation.browser_scenario_qualification_job AS job
  WHERE job.state='running' AND job.lease_expires_at<=scan_at
   AND (requested_scenario IS NULL OR job.scenario_id=requested_scenario)
  ORDER BY CASE WHEN requested_scenario IS NOT NULL
                 AND job.scenario_id=requested_scenario THEN 0 ELSE 1 END,
           job.lease_expires_at,job.scenario_id
  FOR UPDATE SKIP LOCKED LIMIT 64
 LOOP
  claim_at:=clock_timestamp();
  IF expired.lease_expires_at<=claim_at THEN
   PERFORM simulation.transition_scenario_qualification_failure(
    expired.scenario_id,'provider_timeout',claim_at
   );
  END IF;
 END LOOP;

 scan_at:=clock_timestamp();
 SELECT job.* INTO selected
 FROM simulation.browser_scenario_qualification_job AS job
 WHERE (requested_scenario IS NULL OR job.scenario_id=requested_scenario)
  AND job.state IN ('queued','retry')
  AND job.next_try_at<=scan_at AND job.attempts<3
 ORDER BY job.next_try_at,job.created_at,job.scenario_id
 FOR UPDATE SKIP LOCKED LIMIT 1;
 IF NOT FOUND THEN RETURN; END IF;
 claim_at:=clock_timestamp();
 IF selected.state NOT IN ('queued','retry')
  OR selected.next_try_at>claim_at OR selected.attempts>=3
 THEN RETURN; END IF;

 SELECT candidate.* INTO input
 FROM simulation.scenario_qualification_input(selected.scenario_id) AS candidate;
 IF NOT FOUND OR input.material_digest IS DISTINCT FROM selected.material_digest THEN
  UPDATE simulation.browser_scenario_qualification_job AS job SET
   state='cancelled',next_try_at=NULL,lease_token=NULL,lease_expires_at=NULL,
   finishing_xid=NULL,
   acknowledged_lease_token=NULL,error_code=NULL,
   updated_at=claim_at,finished_at=claim_at
  WHERE job.scenario_id=selected.scenario_id;
  RETURN;
 END IF;

 claim_at:=clock_timestamp();
 token:=gen_random_uuid();
 UPDATE simulation.browser_scenario_qualification_job AS job SET
  state='running',attempts=job.attempts+1,next_try_at=NULL,
  lease_token=token,lease_expires_at=claim_at+CASE
   WHEN input.document::jsonb->>'format'='kubernetes-task/v1'
   THEN interval '15 minutes' ELSE interval '6 minutes' END,
  acknowledged_lease_token=NULL,finishing_xid=NULL,error_code=NULL,
  updated_at=claim_at,finished_at=NULL
 WHERE job.scenario_id=selected.scenario_id;
 RETURN QUERY SELECT selected.scenario_id,token,input.document;
END
$function$;


-- Attempts ---------------------------------------------------------------------

-- Each format runs on exactly one provider. Until the kubernetes-task worker
-- exists, an approved task is hidden from lessons and cannot become a
-- container attempt.
ALTER TABLE simulation.attempt
 DROP CONSTRAINT attempt_execution_provider,
 ADD CONSTRAINT attempt_execution_provider
  CHECK(execution_provider IN ('container','kind-rbac','kubernetes-task')),
 DROP CONSTRAINT attempt_execution_provider_document,
 ADD CONSTRAINT attempt_execution_provider_document CHECK(
  execution_provider=CASE coalesce(specification->>'format','')
   WHEN 'kubernetes-scoped-role/v1' THEN 'kind-rbac'
   WHEN 'kubernetes-task/v1' THEN 'kubernetes-task'
   ELSE 'container' END
 );

CREATE OR REPLACE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,
       s.specification->>'instructions' AS instructions,
       encode(public.digest(s.specification::text,'sha256'),'hex') AS scenario_fingerprint
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved
 AND coalesce(s.specification->>'format','')
  NOT IN ('kubernetes-scoped-role/v1','kubernetes-task/v1');

REVOKE ALL ON FUNCTION
 simulation.valid_browser_scenario_document(jsonb,text),
 simulation.valid_container_scenario_document(jsonb,text),
 simulation.valid_kubernetes_task_document(jsonb,text),
 simulation.scenario_qualification_contract(jsonb),
 simulation.valid_kubernetes_task_qualification_report(jsonb,jsonb),
 simulation.valid_scenario_qualification_report(jsonb,jsonb)
FROM PUBLIC;

COMMIT;

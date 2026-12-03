BEGIN;

-- ADR 0019: kubernetes-exam/v1 mock exams are scenarios. They are imported,
-- qualified on their clusters and reviewed like tasks, then offered through
-- practical exam blueprints and run by the kubernetes-exam provider.

-- Documents ------------------------------------------------------------------

-- The embedded tasks are validated by the task validator; Rust validates the
-- weights, clusters and namespaces before import.
CREATE FUNCTION simulation.valid_kubernetes_exam_document(
 requested_document jsonb,requested_objective text
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE item jsonb;
BEGIN
 IF requested_document IS NULL
  OR jsonb_typeof(requested_document) IS DISTINCT FROM 'object'
  OR requested_objective IS NULL OR requested_objective=''
  OR octet_length(convert_to(requested_document::text,'UTF8'))>1048576
  OR NOT requested_document ?& ARRAY[
   'format','id','version','program','objective','title','instructions','source',
   'ttl_seconds','pass_percent','clusters','tasks'
  ]
  OR requested_document-ARRAY[
   'format','id','version','program','objective','title','instructions','source',
   'ttl_seconds','pass_percent','clusters','tasks'
  ]<>'{}'::jsonb
  OR requested_document->>'format'<>'kubernetes-exam/v1'
  OR requested_document->>'id' !~ '^[a-z0-9][a-z0-9-]{0,63}$'
  OR jsonb_typeof(requested_document->'version') IS DISTINCT FROM 'number'
  OR requested_document->>'version' !~ '^[0-9]{1,10}$'
  OR (requested_document->>'version')::numeric NOT BETWEEN 1 AND 4294967295
  OR requested_document->>'program' !~ '^[a-z0-9][a-z0-9-]{0,63}$'
  OR requested_document->>'objective' IS DISTINCT FROM requested_objective
  OR jsonb_typeof(requested_document->'title') IS DISTINCT FROM 'string'
  OR length(btrim(requested_document->>'title')) NOT BETWEEN 1 AND 512
  OR requested_document->>'title' ~ '[[:cntrl:]]'
  OR length(btrim(coalesce(requested_document->>'instructions','')))=0
  OR requested_document->>'source' !~ '^https://[^[:space:]]+$'
  OR jsonb_typeof(requested_document->'ttl_seconds') IS DISTINCT FROM 'number'
  OR requested_document->>'ttl_seconds' !~ '^[0-9]{3,4}$'
  OR (requested_document->>'ttl_seconds')::integer NOT BETWEEN 300 AND 7200
  OR requested_document->>'pass_percent' !~ '^[0-9]{1,3}$'
  OR (requested_document->>'pass_percent')::integer NOT BETWEEN 1 AND 100
  OR jsonb_typeof(requested_document->'clusters') IS DISTINCT FROM 'array'
  OR jsonb_array_length(requested_document->'clusters') NOT BETWEEN 1 AND 4
  OR jsonb_typeof(requested_document->'tasks') IS DISTINCT FROM 'array'
  OR jsonb_array_length(requested_document->'tasks') NOT BETWEEN 1 AND 25
 THEN RETURN false; END IF;
 FOR item IN SELECT value FROM jsonb_array_elements(requested_document->'tasks') LOOP
  IF jsonb_typeof(item) IS DISTINCT FROM 'object'
   OR item-ARRAY['context','weight','domain','task']<>'{}'::jsonb
   OR NOT item ?& ARRAY['context','weight','domain','task']
   OR NOT coalesce(simulation.valid_kubernetes_task_document(item->'task',item->'task'->>'objective'),false)
  THEN RETURN false; END IF;
 END LOOP;
 RETURN true;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation THEN
 RETURN false;
END
$function$;

CREATE OR REPLACE FUNCTION simulation.valid_browser_scenario_document(
 requested_document jsonb,requested_objective text
)
RETURNS boolean LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT CASE
  WHEN jsonb_typeof(requested_document)='object'
   AND requested_document->>'format'='kubernetes-exam/v1'
  THEN coalesce(simulation.valid_kubernetes_exam_document(
   requested_document,requested_objective
  ),false)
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

-- A composed exam is larger than a single scenario.
ALTER TABLE simulation.browser_scenario_author_event
 DROP CONSTRAINT browser_scenario_author_event_document_check,
 ADD CONSTRAINT browser_scenario_author_event_document_check CHECK(
  jsonb_typeof(document)='object'
  AND octet_length(convert_to(document::text,'UTF8'))<=
   CASE WHEN document->>'format'='kubernetes-exam/v1' THEN 1048576 ELSE 131072 END
 );

ALTER TABLE simulation.scenario
 DROP CONSTRAINT scenario_kubernetes_task_ttl,
 ADD CONSTRAINT scenario_kubernetes_task_ttl CHECK(
  coalesce(specification->>'format','') NOT IN ('kubernetes-task/v1','kubernetes-exam/v1')
  OR ttl_seconds::text=specification->>'ttl_seconds'
 );

-- Qualification evidence -------------------------------------------------------

CREATE OR REPLACE FUNCTION simulation.scenario_qualification_contract(requested_document jsonb)
RETURNS text LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT CASE requested_document->>'format'
  WHEN 'kubernetes-task/v1' THEN 'kubernetes-task/v1'
  WHEN 'kubernetes-exam/v1' THEN 'kubernetes-exam/v1'
  ELSE 'container-artifact-integrity/v1' END
$function$;

-- kind-task-lab verify-exam evidence: one entry per task in document order,
-- each held to the task rules (setup below 50, solution 100, checks and
-- points equal to the embedded task).
CREATE FUNCTION simulation.valid_kubernetes_exam_qualification_report(
 requested_document jsonb,requested_report jsonb
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE task_count integer; position integer; item jsonb; entry jsonb;
BEGIN
 IF requested_document IS NULL OR requested_report IS NULL
  OR jsonb_typeof(requested_report) IS DISTINCT FROM 'object'
  OR jsonb_typeof(requested_document->'tasks') IS DISTINCT FROM 'array'
  OR octet_length(convert_to(requested_report::text,'UTF8'))>65536
  OR NOT requested_report ?& ARRAY['contract','evaluator','scenario','version',
   'scenario_fingerprint','node_image','tasks']
  OR requested_report-ARRAY['contract','evaluator','scenario','version',
   'scenario_fingerprint','node_image','tasks']<>'{}'::jsonb
  OR requested_report->>'contract' IS DISTINCT FROM 'kubernetes-exam/v1'
  OR requested_report->>'evaluator' IS DISTINCT FROM 'kubernetes-exam/1'
  OR requested_report->'scenario' IS DISTINCT FROM requested_document->'id'
  OR requested_report->'version' IS DISTINCT FROM requested_document->'version'
  OR requested_report->>'scenario_fingerprint' IS DISTINCT FROM encode(
   public.digest(convert_to(requested_document::text,'UTF8'),'sha256'),'hex')
  OR jsonb_typeof(requested_report->'tasks') IS DISTINCT FROM 'array'
 THEN RETURN false; END IF;
 task_count:=jsonb_array_length(requested_document->'tasks');
 IF jsonb_array_length(requested_report->'tasks')<>task_count THEN RETURN false; END IF;
 FOR position IN 0..task_count-1 LOOP
  item:=requested_document->'tasks'->position;
  entry:=requested_report->'tasks'->position;
  IF jsonb_typeof(entry) IS DISTINCT FROM 'object'
   OR entry-ARRAY['task','context','setup','solution']<>'{}'::jsonb
   OR entry->'task' IS DISTINCT FROM item->'task'->'id'
   OR entry->'context' IS DISTINCT FROM item->'context'
   OR NOT simulation.valid_kubernetes_task_qualification_report(item->'task',jsonb_build_object(
    'contract','kubernetes-task/v1','evaluator','kubernetes-task/1',
    'scenario',item->'task'->'id','version',item->'task'->'version',
    'scenario_fingerprint',encode(public.digest(convert_to((item->'task')::text,'UTF8'),'sha256'),'hex'),
    'node_image',requested_report->'node_image',
    'setup',entry->'setup','solution',entry->'solution'))
  THEN RETURN false; END IF;
 END LOOP;
 RETURN true;
END
$function$;

CREATE OR REPLACE FUNCTION simulation.valid_scenario_qualification_report(
 requested_document jsonb,requested_report jsonb
)
RETURNS boolean LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT coalesce(CASE simulation.scenario_qualification_contract(requested_document)
  WHEN 'kubernetes-task/v1' THEN
   simulation.valid_kubernetes_task_qualification_report(requested_document,requested_report)
  WHEN 'kubernetes-exam/v1' THEN
   simulation.valid_kubernetes_exam_qualification_report(requested_document,requested_report)
  ELSE
   simulation.valid_container_scenario_qualification_report(requested_document,requested_report)
 END,false)
$function$;

ALTER TABLE simulation.browser_scenario_qualification_event
 DROP CONSTRAINT browser_scenario_qualification_event_contract_check,
 ADD CONSTRAINT browser_scenario_qualification_event_contract_check
  CHECK(contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1'));

-- Contract-aware pipeline functions ------------------------------------------

-- From 0102; adds the kubernetes-exam/v1 contract.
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

-- From 0102; adds the kubernetes-exam/v1 contract.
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
   AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
   AND qualification.scenario_material_digest=OLD.scenario_material_digest
   AND qualification.qualification_xid=pg_current_xact_id_if_assigned()
 ) THEN
  RAISE EXCEPTION 'browser scenario qualification hold requires reactivation'
   USING ERRCODE='55000';
 END IF;
 RETURN OLD;
END
$function$;

-- From 0102; adds the kubernetes-exam/v1 contract.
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
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
    AND qualification.scenario_material_digest=NEW.material_digest
  )
 THEN
  RAISE EXCEPTION 'invalid browser scenario review event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_event';
 END IF;
 RETURN NEW;
END
$function$;

-- From 0102; adds the kubernetes-exam/v1 contract.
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
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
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
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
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

-- From 0102; adds the kubernetes-exam/v1 contract.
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
   AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
   AND qualification.scenario_material_digest=NEW.material_digest
 ) THEN
  RAISE EXCEPTION 'browser scenario review was not applied atomically'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_applied';
 END IF;
 RETURN NULL;
END
$function$;

-- From 0102; adds the kubernetes-exam/v1 contract.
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
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
  )
  AND (review.scenario_id IS NULL OR hold.scenario_id IS NOT NULL)
$function$;

-- From 0102; adds the kubernetes-exam/v1 contract.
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
  AND event.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1');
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

-- From 0102; adds the kubernetes-exam/v1 contract.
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
 AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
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

-- From 0102; adds the kubernetes-exam/v1 contract.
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
     AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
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

-- From 0102; adds the kubernetes-exam/v1 contract.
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
    AND qualification.contract IN ('container-artifact-integrity/v1','kubernetes-task/v1','kubernetes-exam/v1')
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

-- From 0102; adds the kubernetes-exam/v1 contract.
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
  lease_token=token,lease_expires_at=claim_at+CASE input.document::jsonb->>'format'
   WHEN 'kubernetes-exam/v1' THEN interval '30 minutes'
   WHEN 'kubernetes-task/v1' THEN interval '15 minutes'
   ELSE interval '6 minutes' END,
  acknowledged_lease_token=NULL,finishing_xid=NULL,error_code=NULL,
  updated_at=claim_at,finished_at=NULL
 WHERE job.scenario_id=selected.scenario_id;
 RETURN QUERY SELECT selected.scenario_id,token,input.document;
END
$function$;

-- Attempts ---------------------------------------------------------------------

LOCK TABLE simulation.submission IN ACCESS EXCLUSIVE MODE;
LOCK TABLE simulation.attempt IN ACCESS EXCLUSIVE MODE;

ALTER TABLE simulation.attempt
 DROP CONSTRAINT attempt_execution_provider,
 ADD CONSTRAINT attempt_execution_provider
  CHECK(execution_provider IN ('container','kind-rbac','kubernetes-task','kubernetes-exam')),
 DROP CONSTRAINT attempt_execution_provider_document,
 ADD CONSTRAINT attempt_execution_provider_document CHECK(
  execution_provider=CASE coalesce(specification->>'format','')
   WHEN 'kubernetes-scoped-role/v1' THEN 'kind-rbac'
   WHEN 'kubernetes-task/v1' THEN 'kubernetes-task'
   WHEN 'kubernetes-exam/v1' THEN 'kubernetes-exam'
   ELSE 'container' END
 );
ALTER TABLE simulation.submission
 DROP CONSTRAINT submission_execution_provider_check,
 ADD CONSTRAINT submission_execution_provider_check
  CHECK(execution_provider IN ('container','kind-rbac','kubernetes-task','kubernetes-exam'));

-- Exams are taken through practical exam blueprints, not lesson laboratories.
CREATE OR REPLACE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,
       s.specification->>'instructions' AS instructions,
       encode(public.digest(s.specification::text,'sha256'),'hex') AS scenario_fingerprint
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved
 AND coalesce(s.specification->>'format','')
  NOT IN ('kubernetes-scoped-role/v1','kubernetes-exam/v1');

CREATE OR REPLACE FUNCTION simulation.request_lab(
 request_id uuid,edition uuid,scenario uuid
)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog AS $function$
DECLARE
 tenant uuid:=nullif(current_setting('learning.tenant',true),'')::uuid;
 learner uuid:=nullif(current_setting('learning.user',true),'')::uuid;
 inserted uuid;
BEGIN
 IF tenant IS NULL OR learner IS NULL OR NOT EXISTS(
  SELECT FROM identity.membership AS member
  WHERE member.tenant_id=tenant AND member.user_id=learner
 ) THEN
  RAISE EXCEPTION 'laboratory access is not authorized' USING ERRCODE='42501';
 END IF;
 PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(learner));
 PERFORM pg_advisory_xact_lock(hashtextextended(tenant::text||learner::text,17));
 IF NOT EXISTS(
  SELECT FROM identity.membership AS member
  WHERE member.tenant_id=tenant AND member.user_id=learner
 ) OR EXISTS(SELECT FROM examination.active_strict_attempt(learner)) THEN
  RAISE EXCEPTION 'laboratory access is not authorized' USING ERRCODE='42501';
 END IF;
 IF EXISTS(
  SELECT FROM simulation.my_attempt
  WHERE id=request_id AND edition_id=edition AND scenario_id=scenario
 ) THEN RETURN request_id; END IF;
 IF (SELECT count(*) FROM simulation.my_attempt
     WHERE state IN ('queued','provisioning','ready','capturing','assessing')
      AND expires_at>now())>=2 THEN
  RAISE EXCEPTION 'active laboratory quota reached' USING ERRCODE='P0001';
 END IF;
 INSERT INTO simulation.attempt(
  id,tenant_id,learner_id,edition_id,scenario_id,specification,expires_at,
  execution_provider
 )
 SELECT request_id,tenant,learner,edition,selected.id,
        selected.specification,now()+make_interval(secs=>selected.ttl_seconds),
        CASE selected.specification->>'format'
         WHEN 'kubernetes-task/v1' THEN 'kubernetes-task'
         WHEN 'kubernetes-exam/v1' THEN 'kubernetes-exam'
         ELSE 'container' END
 FROM simulation.scenario AS selected
 JOIN simulation.lesson_lab AS lab ON lab.id=selected.id
 WHERE selected.id=scenario AND lab.edition_id=edition AND selected.approved
 FOR SHARE OF selected
 RETURNING id INTO inserted;
 RETURN inserted;
END
$function$;

CREATE OR REPLACE FUNCTION examination.start_practical_attempt(session_token text,requested_blueprint uuid)
RETURNS TABLE(status text,attempt_id uuid)
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal_tenant uuid; principal_learner uuid; authority record; active record;
 initial_profile text; blueprint examination.practical_blueprint%ROWTYPE;
 existing_attempt uuid; created_attempt uuid; started_clock timestamptz; now_at timestamptz;
BEGIN
 IF session_token IS NULL OR octet_length(session_token)<>64
  OR session_token!~'^[0-9A-Fa-f]{64}$' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 SELECT session.tenant_id,session.user_id INTO principal_tenant,principal_learner
 FROM identity.session AS session
 WHERE session.token_hash=public.digest(session_token,'sha256')
  AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL;
 IF NOT FOUND THEN RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN; END IF;
 IF requested_blueprint IS NULL THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 -- The profile is immutable, so this unlocked read selects the policy lock mode.
 -- Closed-book admission excludes every admitted learner operation, as for theory.
 SELECT configured.access_profile INTO initial_profile
 FROM examination.practical_blueprint AS configured WHERE configured.id=requested_blueprint;
 IF initial_profile='strict-practical-closed-book/1' THEN
  PERFORM pg_advisory_xact_lock(examination.learner_policy_key(principal_learner));
 ELSE
  PERFORM pg_advisory_xact_lock_shared(examination.learner_policy_key(principal_learner));
 END IF;
 -- SHARE blocks session revocation/deletion for this transaction while staying
 -- compatible with terminal ticket/lease foreign-key KEY SHARE acquisition.
 SELECT * INTO STRICT authority FROM examination.lock_learner_session(session_token,false);
 IF authority.status<>'authenticated'
  OR (authority.tenant_id,authority.learner_id)
     IS DISTINCT FROM (principal_tenant,principal_learner) THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 -- An active closed-book attempt admits only a replay of itself.
 SELECT * INTO active FROM examination.active_strict_attempt(authority.learner_id);
 IF active.attempt_id IS NOT NULL AND (active.tenant_id<>authority.tenant_id OR NOT EXISTS(
  SELECT FROM simulation.attempt AS attempt
  WHERE attempt.id=active.attempt_id AND attempt.practical_blueprint_id=requested_blueprint
 )) THEN
  RETURN QUERY SELECT 'restricted'::text,NULL::uuid; RETURN;
 END IF;
 -- Match ordinary lab ordering: learner policy, exact membership quota, row.
 PERFORM pg_advisory_xact_lock(hashtextextended(
  authority.tenant_id::text||authority.learner_id::text,17));
 IF authority.expires_at<=clock_timestamp() THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 SELECT attempt.id INTO existing_attempt FROM simulation.attempt AS attempt
 WHERE attempt.practical_blueprint_id=requested_blueprint
  AND attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
 FOR UPDATE;
 IF FOUND THEN
  RETURN QUERY SELECT CASE WHEN authority.expires_at>clock_timestamp()
   THEN 'replayed' ELSE 'unauthenticated' END,existing_attempt;
  RETURN;
 END IF;
 -- Lock every current eligibility source before admission.  This is the locked
 -- form of practical_blueprint_is_eligible used by list.
 SELECT configured.* INTO blueprint
 FROM examination.practical_blueprint AS configured
 JOIN content.lesson AS lesson ON lesson.edition_id=configured.edition_id
 JOIN content.approval AS approval
  USING(program_id,curriculum_version,lesson_id,locale,revision)
 JOIN catalog.program AS program ON program.program_id=lesson.program_id
 JOIN simulation.scenario AS scenario
  ON scenario.id=configured.scenario_id
 AND scenario.program_id=lesson.program_id
 AND scenario.curriculum_version=lesson.curriculum_version
 AND scenario.objective_id=lesson.objective_id
 JOIN simulation.terminal_profile AS terminal
  ON terminal.scenario_fingerprint=configured.specification_hash
 WHERE configured.id=requested_blueprint AND configured.available
  AND program.listed AND scenario.approved
  AND configured.duration_seconds<=scenario.ttl_seconds
  AND configured.specification=scenario.specification
  AND configured.specification_hash=public.digest(scenario.specification::text,'sha256')
 FOR SHARE OF configured,lesson,approval,program,scenario,terminal;
 IF authority.expires_at<=clock_timestamp() THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END IF;
 IF NOT FOUND THEN RETURN QUERY SELECT 'not_found'::text,NULL::uuid; RETURN; END IF;
 IF blueprint.access_profile='strict-practical-closed-book/1' THEN
  -- A blueprint created after the unlocked read was admitted under a shared lock.
  IF initial_profile IS DISTINCT FROM blueprint.access_profile THEN
   RETURN QUERY SELECT 'busy'::text,NULL::uuid; RETURN;
  END IF;
  -- Start the clock only after admitted requests, other laboratories and live
  -- terminal writers have finished. None can begin while the exclusive policy
  -- lock is held, and each one rechecks the restriction after acquiring it.
  now_at:=clock_timestamp();
  DELETE FROM examination.web_request_permit AS permit
  WHERE permit.learner_id=authority.learner_id AND permit.expires_at<=now_at;
  IF EXISTS(SELECT FROM examination.web_request_permit AS permit
            WHERE permit.learner_id=authority.learner_id AND permit.expires_at>now_at)
   OR EXISTS(SELECT FROM simulation.attempt AS laboratory
             WHERE laboratory.learner_id=authority.learner_id AND laboratory.cleaned_at IS NULL)
   OR EXISTS(SELECT FROM simulation.terminal_lease AS lease
             JOIN simulation.attempt AS laboratory ON laboratory.id=lease.attempt_id
             WHERE laboratory.learner_id=authority.learner_id AND lease.expires_at>now_at)
  THEN
   RETURN QUERY SELECT 'busy'::text,NULL::uuid; RETURN;
  END IF;
 END IF;
 IF (SELECT count(*) FROM simulation.attempt AS attempt
  WHERE attempt.tenant_id=authority.tenant_id AND attempt.learner_id=authority.learner_id
   AND attempt.state IN ('queued','provisioning','ready','capturing','assessing')
   AND attempt.expires_at>clock_timestamp())>=2 THEN
  RETURN QUERY SELECT 'limit'::text,NULL::uuid; RETURN;
 END IF;
 BEGIN
  started_clock:=clock_timestamp();
  INSERT INTO simulation.attempt(
   id,tenant_id,learner_id,edition_id,scenario_id,specification,
   state,created_at,expires_at,practical_blueprint_id,execution_provider
  ) VALUES(
   gen_random_uuid(),authority.tenant_id,authority.learner_id,
   blueprint.edition_id,blueprint.scenario_id,blueprint.specification,
   'queued',started_clock,
   started_clock+make_interval(secs=>blueprint.duration_seconds),blueprint.id,
   CASE blueprint.specification->>'format' WHEN 'kubernetes-exam/v1' THEN 'kubernetes-exam'
    ELSE 'container' END
  ) RETURNING id INTO created_attempt;
  IF authority.expires_at<=clock_timestamp() OR NOT EXISTS(
   SELECT FROM identity.session AS session
   WHERE session.token_hash=public.digest(session_token,'sha256')
    AND session.tenant_id=authority.tenant_id AND session.user_id=authority.learner_id
    AND session.expires_at>clock_timestamp() AND session.revoked_at IS NULL
  ) THEN RAISE EXCEPTION 'learner session expired' USING ERRCODE='P0075'; END IF;
 EXCEPTION WHEN SQLSTATE 'P0075' THEN
  RETURN QUERY SELECT 'unauthenticated'::text,NULL::uuid; RETURN;
 END;
 RETURN QUERY SELECT 'created'::text,created_attempt;
END
$function$;

DROP TRIGGER allow_kubernetes_task_terminal ON simulation.scenario;
CREATE TRIGGER allow_kubernetes_task_terminal
AFTER INSERT OR UPDATE OF approved ON simulation.scenario
FOR EACH ROW WHEN (NEW.approved
 AND NEW.specification->>'format' IN ('kubernetes-task/v1','kubernetes-exam/v1'))
EXECUTE FUNCTION simulation.allow_kubernetes_task_terminal();

REVOKE ALL ON FUNCTION
 simulation.valid_kubernetes_exam_document(jsonb,text),
 simulation.valid_kubernetes_exam_qualification_report(jsonb,jsonb)
FROM PUBLIC;

COMMIT;

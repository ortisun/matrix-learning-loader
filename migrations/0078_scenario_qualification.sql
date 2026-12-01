BEGIN;

-- Acquire the admission authority before new foreign keys take locks on the
-- browser audit tables. This order cannot deadlock with a live review which
-- already holds the scenario row and is about to insert its audit event.
LOCK TABLE simulation.scenario IN ACCESS EXCLUSIVE MODE;

-- Runtime qualification is trusted worker evidence, separate from the human
-- review audit. Its fingerprint is derived from the exact canonical JSONB text
-- returned to the worker; reports never choose their own material.
CREATE TABLE simulation.browser_scenario_qualification_event (
 event_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 scenario_id uuid NOT NULL
  REFERENCES simulation.browser_scenario_author_event(scenario_id),
 scenario_material_digest text NOT NULL
  CHECK(scenario_material_digest~'^[0-9a-f]{64}$'),
 provider_fingerprint text NOT NULL
  CHECK(provider_fingerprint~'^[0-9a-f]{64}$'),
 contract text NOT NULL
  CHECK(contract='container-artifact-integrity/v1'),
 report jsonb NOT NULL CHECK(
  jsonb_typeof(report)='object'
  AND octet_length(convert_to(report::text,'UTF8'))<=65536
 ),
 qualification_xid xid8 NOT NULL DEFAULT pg_current_xact_id(),
 completed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(scenario_id,contract)
);

-- Rows in this table are the reversible upgrade hold. A reviewed row which
-- was already withdrawn before this migration has no hold and cannot re-enter
-- the qualification queue. The immutable review itself remains untouched.
CREATE TABLE simulation.browser_scenario_qualification_hold (
 scenario_id uuid PRIMARY KEY
  REFERENCES simulation.browser_scenario_author_event(scenario_id),
 review_event_id uuid NOT NULL UNIQUE
  REFERENCES simulation.browser_scenario_review_event(event_id),
 scenario_material_digest text NOT NULL
  CHECK(scenario_material_digest~'^[0-9a-f]{64}$'),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 cancelled_at timestamptz CHECK(
  cancelled_at IS NULL OR cancelled_at>=created_at
 )
);

CREATE FUNCTION simulation.valid_scenario_qualification_report(
 requested_document jsonb,requested_report jsonb
)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
DECLARE
 expected_maximum integer;
 expected_criterion_count integer;
 expected_partial integer;
 distinct_paths integer;
 case_count integer;
 maximum integer;
 variant_count integer;
 seed_count integer:=0;
 variant jsonb;
 seed jsonb;
 variant_id text;
 seen_variant_ids text[]:='{}'::text[];
 seen_seeds text[]:='{}'::text[];
BEGIN
 IF requested_document IS NULL
  OR jsonb_typeof(requested_document) IS DISTINCT FROM 'object'
  OR requested_report IS NULL
  OR jsonb_typeof(requested_report) IS DISTINCT FROM 'object'
  OR octet_length(convert_to(requested_report::text,'UTF8'))>65536
  OR (SELECT count(*) FROM jsonb_object_keys(requested_report))<>9
  OR NOT requested_report ?& ARRAY[
   'contract','evaluator','scenario','version','scenario_fingerprint',
   'image','case_count','maximum','variants'
  ]
  OR jsonb_typeof(requested_report->'contract') IS DISTINCT FROM 'string'
  OR requested_report->>'contract'<>'container-artifact-integrity/v1'
  OR jsonb_typeof(requested_report->'evaluator') IS DISTINCT FROM 'string'
  OR requested_report->>'evaluator'<>'artifact-integrity/1'
  OR jsonb_typeof(requested_report->'scenario') IS DISTINCT FROM 'string'
  OR requested_report->>'scenario' IS DISTINCT FROM requested_document->>'id'
  OR jsonb_typeof(requested_report->'version') IS DISTINCT FROM 'number'
  OR requested_report->>'version'!~'^[0-9]+$'
  OR length(requested_report->>'version')>10
  OR requested_report->>'version' IS DISTINCT FROM requested_document->>'version'
  OR jsonb_typeof(requested_report->'scenario_fingerprint')
     IS DISTINCT FROM 'string'
  OR requested_report->>'scenario_fingerprint' IS DISTINCT FROM encode(
   public.digest(convert_to(requested_document::text,'UTF8'),'sha256'),'hex'
  )
  OR jsonb_typeof(requested_report->'image') IS DISTINCT FROM 'string'
  OR requested_report->>'image'<>
   'alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf'
  OR jsonb_typeof(requested_report->'case_count') IS DISTINCT FROM 'number'
  OR requested_report->>'case_count'!~'^[0-9]+$'
  OR length(requested_report->>'case_count')>2
  OR jsonb_typeof(requested_report->'maximum') IS DISTINCT FROM 'number'
  OR requested_report->>'maximum'!~'^[0-9]+$'
  OR length(requested_report->>'maximum')>4
  OR jsonb_typeof(requested_report->'variants') IS DISTINCT FROM 'array'
 THEN RETURN false; END IF;

 case_count:=(requested_report->>'case_count')::integer;
 maximum:=(requested_report->>'maximum')::integer;
 variant_count:=jsonb_array_length(requested_report->'variants');
 IF case_count NOT BETWEEN 4 AND 40 OR maximum NOT BETWEEN 1 AND 3200
  OR variant_count NOT BETWEEN 1 AND 8
 THEN RETURN false; END IF;

 IF jsonb_typeof(requested_document->'criteria') IS DISTINCT FROM 'array'
 THEN RETURN false; END IF;
 SELECT count(*),sum((criterion->>'points')::integer),
        count(DISTINCT criterion->>'path'),
        sum((criterion->>'points')::integer) FILTER(
         WHERE criterion->>'path'=requested_document#>>'{criteria,0,path}'
        )
 INTO expected_criterion_count,expected_maximum,distinct_paths,expected_partial
 FROM jsonb_array_elements(requested_document->'criteria') AS entry(criterion)
 WHERE jsonb_typeof(criterion)='object'
  AND jsonb_typeof(criterion->'points')='number'
  AND criterion->>'points'~'^[0-9]+$'
  AND length(criterion->>'points')<=3
  AND (criterion->>'points')::integer BETWEEN 1 AND 100;
 IF expected_criterion_count IS DISTINCT FROM
    jsonb_array_length(requested_document->'criteria')
  OR expected_criterion_count NOT BETWEEN 1 AND 32
  OR expected_maximum IS DISTINCT FROM maximum
 THEN RETURN false; END IF;
 IF distinct_paths<=1 THEN expected_partial:=NULL; END IF;

 FOR variant IN
  SELECT value FROM jsonb_array_elements(requested_report->'variants')
 LOOP
  IF jsonb_typeof(variant) IS DISTINCT FROM 'object'
   OR (SELECT count(*) FROM jsonb_object_keys(variant))<>11
   OR NOT variant ?& ARRAY[
    'id','seeds','initial_score','incorrect_score','partial_score',
    'reference_score','alternative_score','isolation_verified',
    'trusted_input_protected','resource_limits_verified','cleanup_verified'
   ]
   OR jsonb_typeof(variant->'id') IS DISTINCT FROM 'string'
   OR length(variant->>'id') NOT BETWEEN 1 AND 80
   OR variant->>'id' IN ('.','..')
   OR variant->>'id'!~'^[A-Za-z0-9._-]+$'
   OR variant->>'id'=ANY(seen_variant_ids)
   OR jsonb_typeof(variant->'seeds') IS DISTINCT FROM 'array'
   OR jsonb_typeof(variant->'initial_score') IS DISTINCT FROM 'number'
   OR variant->>'initial_score'!~'^[0-9]+$'
   OR length(variant->>'initial_score')>4
   OR (variant->>'initial_score')::integer>=maximum
   OR jsonb_typeof(variant->'incorrect_score') IS DISTINCT FROM 'number'
   OR variant->>'incorrect_score'<>'0'
   OR jsonb_typeof(variant->'reference_score') IS DISTINCT FROM 'number'
   OR variant->>'reference_score'<>maximum::text
   OR jsonb_typeof(variant->'alternative_score') IS DISTINCT FROM 'number'
   OR variant->>'alternative_score'<>maximum::text
   OR jsonb_typeof(variant->'isolation_verified') IS DISTINCT FROM 'boolean'
   OR (variant->>'isolation_verified')::boolean IS NOT TRUE
   OR jsonb_typeof(variant->'trusted_input_protected') IS DISTINCT FROM 'boolean'
   OR (variant->>'trusted_input_protected')::boolean IS NOT TRUE
   OR jsonb_typeof(variant->'resource_limits_verified') IS DISTINCT FROM 'boolean'
   OR (variant->>'resource_limits_verified')::boolean IS NOT TRUE
   OR jsonb_typeof(variant->'cleanup_verified') IS DISTINCT FROM 'boolean'
   OR (variant->>'cleanup_verified')::boolean IS NOT TRUE
  THEN RETURN false; END IF;
  IF expected_partial IS NOT NULL THEN
   IF jsonb_typeof(variant->'partial_score')<>'number'
    OR variant->>'partial_score'<>expected_partial::text
    OR expected_partial NOT BETWEEN 1 AND maximum-1
    OR jsonb_array_length(variant->'seeds')<>5
   THEN RETURN false; END IF;
  ELSIF jsonb_typeof(variant->'partial_score')<>'null'
   OR jsonb_array_length(variant->'seeds')<>4
  THEN RETURN false;
  END IF;

  variant_id:=variant->>'id';
  seen_variant_ids:=array_append(seen_variant_ids,variant_id);
  FOR seed IN SELECT value FROM jsonb_array_elements(variant->'seeds') LOOP
   IF jsonb_typeof(seed) IS DISTINCT FROM 'string'
    OR seed#>>'{}' !~
       '^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$'
    OR seed#>>'{}'=ANY(seen_seeds)
   THEN RETURN false; END IF;
   seen_seeds:=array_append(seen_seeds,seed#>>'{}');
   seed_count:=seed_count+1;
  END LOOP;
 END LOOP;

 IF case_count<>seed_count THEN RETURN false; END IF;
 IF requested_document->'troubleshooting' IS NULL
  OR requested_document->'troubleshooting'='null'::jsonb THEN
  IF variant_count<>1 OR seen_variant_ids[1]<>'default'
   OR ((requested_report->'variants'->0)->>'initial_score')::integer<>0
  THEN RETURN false; END IF;
 ELSE
  IF jsonb_typeof(requested_document->'troubleshooting')<>'object'
   OR jsonb_typeof(requested_document#>'{troubleshooting,variants}')<>'array'
   OR jsonb_array_length(requested_document#>'{troubleshooting,variants}')
      <>variant_count
   OR EXISTS(
    SELECT FROM jsonb_array_elements(
     requested_document#>'{troubleshooting,variants}'
    ) WITH ORDINALITY AS authored(item,ordinal)
    JOIN jsonb_array_elements(requested_report->'variants')
     WITH ORDINALITY AS observed(item,ordinal) USING(ordinal)
    WHERE jsonb_typeof(authored.item)<>'object'
     OR jsonb_typeof(authored.item->'id')<>'string'
     OR jsonb_typeof(authored.item->'expected_initial_score')<>'number'
     OR authored.item->>'expected_initial_score'!~'^[0-9]+$'
     OR observed.item->>'id' IS DISTINCT FROM authored.item->>'id'
     OR observed.item->>'initial_score'
        IS DISTINCT FROM authored.item->>'expected_initial_score'
   )
  THEN RETURN false; END IF;
 END IF;
 RETURN true;
EXCEPTION WHEN numeric_value_out_of_range OR invalid_text_representation
 OR invalid_parameter_value THEN
 RETURN false;
END
$function$;

CREATE FUNCTION simulation.check_browser_scenario_qualification_event()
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
 NEW.contract:='container-artifact-integrity/v1';
 NEW.qualification_xid:=pg_current_xact_id();
 NEW.completed_at:=clock_timestamp();
 RETURN NEW;
END
$function$;

CREATE TRIGGER check_browser_scenario_qualification_event
BEFORE INSERT ON simulation.browser_scenario_qualification_event
FOR EACH ROW EXECUTE FUNCTION simulation.check_browser_scenario_qualification_event();

CREATE TRIGGER immutable_browser_scenario_qualification_event
BEFORE UPDATE OR DELETE ON simulation.browser_scenario_qualification_event
FOR EACH ROW EXECUTE FUNCTION simulation.reject_browser_scenario_event_mutation();

-- Capture only browser scenarios which were effectively approved at upgrade.
-- A reviewed row already set to false was deliberately withdrawn and receives
-- no hold.
INSERT INTO simulation.browser_scenario_qualification_hold(
 scenario_id,review_event_id,scenario_material_digest
)
SELECT scenario.id,review.event_id,review.material_digest
FROM simulation.scenario AS scenario
JOIN simulation.browser_scenario_author_event AS authored
 ON authored.scenario_id=scenario.id
JOIN simulation.browser_scenario_review_event AS review
 ON review.scenario_id=scenario.id
WHERE scenario.approved
 AND review.material_digest=simulation.scenario_material_digest(scenario.id);

UPDATE simulation.scenario AS scenario SET approved=false
FROM simulation.browser_scenario_qualification_hold AS hold
WHERE hold.scenario_id=scenario.id AND scenario.approved;

-- The event insert is the one authoritative reactivation path. Its AFTER
-- trigger can see the just-inserted txid-fenced evidence, then removes the hold
-- only after the canonical approval projection is true.
CREATE FUNCTION simulation.apply_browser_scenario_qualification()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 UPDATE simulation.scenario AS scenario SET approved=true
 FROM simulation.browser_scenario_qualification_hold AS hold
 JOIN simulation.browser_scenario_review_event AS review
  ON review.event_id=hold.review_event_id
 WHERE scenario.id=NEW.scenario_id AND hold.scenario_id=scenario.id
  AND hold.cancelled_at IS NULL
  AND hold.scenario_material_digest=NEW.scenario_material_digest
  AND review.scenario_id=scenario.id
  AND review.material_digest=NEW.scenario_material_digest;
 DELETE FROM simulation.browser_scenario_qualification_hold AS hold
 WHERE hold.scenario_id=NEW.scenario_id
  AND EXISTS(
   SELECT FROM simulation.scenario AS scenario
   WHERE scenario.id=hold.scenario_id AND scenario.approved
  );
 RETURN NULL;
END
$function$;

CREATE TRIGGER apply_browser_scenario_qualification
AFTER INSERT ON simulation.browser_scenario_qualification_event
FOR EACH ROW EXECUTE FUNCTION simulation.apply_browser_scenario_qualification();

CREATE FUNCTION simulation.guard_scenario_qualification_hold()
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
   AND qualification.contract='container-artifact-integrity/v1'
   AND qualification.scenario_material_digest=OLD.scenario_material_digest
   AND qualification.qualification_xid=pg_current_xact_id_if_assigned()
 ) THEN
  RAISE EXCEPTION 'browser scenario qualification hold requires reactivation'
   USING ERRCODE='55000';
 END IF;
 RETURN OLD;
END
$function$;

CREATE TRIGGER guard_scenario_qualification_hold
BEFORE UPDATE OR DELETE ON simulation.browser_scenario_qualification_hold
FOR EACH ROW EXECUTE FUNCTION simulation.guard_scenario_qualification_hold();

-- Upgrade holds project a formerly true approval as false. A deliberate
-- operator UPDATE to that already-false value is therefore meaningful: it
-- permanently cancels automatic restoration while retaining the hold audit.
CREATE FUNCTION simulation.cancel_browser_scenario_qualification_hold()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 UPDATE simulation.browser_scenario_qualification_hold AS hold
 SET cancelled_at=clock_timestamp()
 WHERE hold.scenario_id=NEW.id AND hold.cancelled_at IS NULL;
 RETURN NULL;
END
$function$;

CREATE TRIGGER cancel_browser_scenario_qualification_hold
AFTER UPDATE OF approved ON simulation.scenario
FOR EACH ROW WHEN (NOT OLD.approved AND NOT NEW.approved)
EXECUTE FUNCTION simulation.cancel_browser_scenario_qualification_hold();

-- Qualification is enforced at the review-event insertion boundary, not only
-- in the web procedure, so direct or future approval callers cannot bypass it.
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
    AND qualification.contract='container-artifact-integrity/v1'
    AND qualification.scenario_material_digest=NEW.material_digest
  )
 THEN
  RAISE EXCEPTION 'invalid browser scenario review event'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_event';
 END IF;
 RETURN NEW;
END
$function$;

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
    AND qualification.contract='container-artifact-integrity/v1'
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
    AND qualification.contract='container-artifact-integrity/v1'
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
   AND qualification.contract='container-artifact-integrity/v1'
   AND qualification.scenario_material_digest=NEW.material_digest
 ) THEN
  RAISE EXCEPTION 'browser scenario review was not applied atomically'
   USING ERRCODE='23514',CONSTRAINT='browser_scenario_review_applied';
 END IF;
 RETURN NULL;
END
$function$;

-- This is intentionally a narrow private projection. The worker never gets
-- table access and does not retain a transaction while running containers.
CREATE FUNCTION simulation.scenario_qualification_input(requested_scenario uuid)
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
    AND qualification.contract='container-artifact-integrity/v1'
  )
  AND (review.scenario_id IS NULL OR hold.scenario_id IS NOT NULL)
$function$;

CREATE FUNCTION simulation.record_scenario_qualification(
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
  AND event.contract='container-artifact-integrity/v1';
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
  'container-artifact-integrity/v1',requested_report
 );
 RETURN 'created';
END
$function$;

-- Studio readers see only a status, never the private runtime report. NULL
-- deliberately combines absent and forbidden resources.
CREATE FUNCTION simulation.visible_scenario_qualification_status(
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
 AND qualification.contract='container-artifact-integrity/v1'
 AND qualification.scenario_material_digest=
     simulation.scenario_material_digest(scenario.id)
 WHERE scenario.id=requested_scenario;
 IF authority_expires_at<=clock_timestamp() THEN RETURN NULL; END IF;
 RETURN result;
END
$function$;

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
     AND qualification.contract='container-artifact-integrity/v1'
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

REVOKE ALL ON simulation.browser_scenario_qualification_event,
 simulation.browser_scenario_qualification_hold FROM PUBLIC;
REVOKE ALL ON FUNCTION
 simulation.valid_scenario_qualification_report(jsonb,jsonb),
 simulation.check_browser_scenario_qualification_event(),
 simulation.apply_browser_scenario_qualification(),
 simulation.guard_scenario_qualification_hold(),
 simulation.cancel_browser_scenario_qualification_hold(),
 simulation.scenario_qualification_input(uuid),
 simulation.record_scenario_qualification(uuid,text,jsonb),
 simulation.visible_scenario_qualification_status(text,uuid)
FROM PUBLIC;

COMMIT;

BEGIN;

-- Compare each eligible strict-exam assignment with assignments of the same
-- immutable logical item that existed when that examination began. Revisions
-- and locales deliberately collapse to one logical item; no answer or result
-- is required for an earlier assignment to count.
CREATE FUNCTION analytics.strict_item_history_projection(
 owner_tenant uuid,owner_learner uuid,selected_program uuid,selected_version text,
 as_of timestamptz,window_days integer
)
RETURNS jsonb LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $f$
 WITH bounds AS (
  SELECT as_of AS upper_bound,
   as_of-make_interval(hours=>24*window_days) AS cutoff
 ),program AS (
  SELECT p.program_id FROM catalog.program p WHERE p.public_id=selected_program
 ),candidate_exam AS MATERIALIZED (
  SELECT a.id,a.started_at,a.result,a.locale,p.program_id
  FROM examination.attempt a
  JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN program p ON p.program_id=b.program_id
  CROSS JOIN bounds time_bounds
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND b.curriculum_version=selected_version
   AND a.state='submitted'
   AND a.access_profile='strict-theory-closed-book/1'
   AND a.submitted_at>=time_bounds.cutoff
   AND a.submitted_at<=time_bounds.upper_bound
   AND examination.valid_submission_result(a.id,a.result)
 ),candidate_assignment AS MATERIALIZED (
  SELECT exam.id attempt_id,exam.started_at,item.ordinal,item.selected_option,
   version.program_id,version.curriculum_version,
   version.objective_id,version.item_id,
   analytics.safe_u32(graded.value->'earned') earned
  FROM candidate_exam exam
  JOIN examination.attempt_item item ON item.attempt_id=exam.id
 -- An assignment participates only when its pinned UUID still resolves to the
 -- exact selected identity. Historical joins below use the same fail-closed rule.
  JOIN assessment.item_version version ON version.item_uuid=item.item_uuid
   AND version.program_id=exam.program_id
   AND version.curriculum_version=selected_version
   AND version.item_id=item.prompt_id
   AND version.revision=item.prompt_revision
   AND version.locale=exam.locale
  CROSS JOIN LATERAL(
   SELECT raw.value
   FROM jsonb_array_elements(exam.result->'items') raw(value)
   WHERE analytics.safe_u32(raw.value->'ordinal')=item.ordinal
   LIMIT 1
  ) graded
 ),marked AS (
  SELECT assignment.*,
   count(*) OVER(PARTITION BY assignment.attempt_id,assignment.program_id,
    assignment.curriculum_version,assignment.objective_id,assignment.item_id) duplicate_count
  FROM candidate_assignment assignment
 ),eligible AS (
  SELECT marked.* FROM marked
  WHERE marked.duplicate_count=1
   AND marked.earned IS NOT NULL AND marked.earned<=1
 ),classified AS MATERIALIZED (
  SELECT candidate.*,
   EXISTS(
    SELECT FROM assessment.attempt historical
    JOIN assessment.item_version provenance
      ON provenance.program_id=historical.program_id
     AND provenance.curriculum_version=historical.curriculum_version
     AND provenance.objective_id=historical.objective_id
     AND provenance.item_id=historical.item_id
     AND provenance.revision=historical.revision
     AND provenance.locale=historical.locale
    WHERE historical.tenant_id=owner_tenant
     AND historical.learner_id=owner_learner
     AND historical.started_at<=candidate.started_at
     AND provenance.program_id=candidate.program_id
     AND provenance.curriculum_version=candidate.curriculum_version
     AND provenance.objective_id=candidate.objective_id
     AND provenance.item_id=candidate.item_id
   ) OR EXISTS(
    SELECT FROM examination.attempt historical
    JOIN examination.attempt_item historical_item ON historical_item.attempt_id=historical.id
    JOIN assessment.item_version provenance ON provenance.item_uuid=historical_item.item_uuid
     AND provenance.item_id=historical_item.prompt_id
     AND provenance.revision=historical_item.prompt_revision
     AND provenance.locale=historical.locale
    WHERE historical.tenant_id=owner_tenant
     AND historical.learner_id=owner_learner
     AND historical.id<>candidate.attempt_id
     AND historical.started_at<=candidate.started_at
     AND provenance.program_id=candidate.program_id
     AND provenance.curriculum_version=candidate.curriculum_version
     AND provenance.objective_id=candidate.objective_id
     AND provenance.item_id=candidate.item_id
   ) has_earlier
  FROM eligible candidate
 ),summary AS (
  SELECT count(*) FILTER(WHERE NOT has_earlier) no_earlier_assigned,
   count(*) FILTER(WHERE NOT has_earlier AND selected_option IS NOT NULL) no_earlier_answered,
   count(*) FILTER(WHERE NOT has_earlier AND selected_option IS NOT NULL
    AND earned=1) no_earlier_correct,
   count(*) FILTER(WHERE has_earlier) earlier_assigned,
   count(*) FILTER(WHERE has_earlier AND selected_option IS NOT NULL) earlier_answered,
   count(*) FILTER(WHERE has_earlier AND selected_option IS NOT NULL
    AND earned=1) earlier_correct
  FROM classified
 ),duplicates AS (
  SELECT count(*) duplicate_excluded FROM marked WHERE duplicate_count>1
 )
 SELECT jsonb_build_object(
  'no_earlier',jsonb_build_object(
   'assigned',summary.no_earlier_assigned,
   'answered',summary.no_earlier_answered,
   'correct',summary.no_earlier_correct),
  'earlier',jsonb_build_object(
   'assigned',summary.earlier_assigned,
   'answered',summary.earlier_answered,
   'correct',summary.earlier_correct),
  'duplicate_excluded',duplicates.duplicate_excluded)
 FROM summary CROSS JOIN duplicates
$f$;

-- Preserve the existing authorized entry point and all prior returned fields.
-- Materializing the old projection keeps selection, cutoff and comparison on
-- one command snapshot; the final session-expiry recheck remains authoritative.
CREATE OR REPLACE FUNCTION analytics.readiness_input(
 session_token text,filter_program uuid,filter_version text
) RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;answer jsonb;as_of timestamptz;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN
  RAISE EXCEPTION 'examination readiness access is not authorized' USING ERRCODE='42501';
 END IF;
 IF (filter_program IS NULL)<>(filter_version IS NULL)
  OR (filter_version IS NOT NULL AND (length(btrim(filter_version))<1
   OR octet_length(filter_version)>4096 OR filter_version~'[[:cntrl:]]')) THEN
  RAISE EXCEPTION 'invalid examination readiness filter' USING ERRCODE='22023';
 END IF;
 as_of:=clock_timestamp();
 WITH base AS MATERIALIZED(
  SELECT analytics.readiness_projection(auth.tenant_id,auth.learner_id,
   filter_program,filter_version,as_of) value
 )
 SELECT CASE
  WHEN base.value IS NULL
   OR jsonb_typeof(base.value->'selected') IS DISTINCT FROM 'object' THEN base.value
  ELSE jsonb_set(base.value,'{selected,strict_item_history}',
   analytics.strict_item_history_projection(
    auth.tenant_id,auth.learner_id,
    (base.value#>>'{selected,target,program_id}')::uuid,
    base.value#>>'{selected,target,version}',as_of,
    (base.value#>>'{selected,window_days}')::integer),true)
  END INTO answer
 FROM base;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN RAISE EXCEPTION 'examination readiness access is not authorized' USING ERRCODE='42501';END IF;
 RETURN answer;
END $f$;

REVOKE ALL ON FUNCTION analytics.strict_item_history_projection(
 uuid,uuid,uuid,text,timestamptz,integer) FROM PUBLIC;

COMMIT;

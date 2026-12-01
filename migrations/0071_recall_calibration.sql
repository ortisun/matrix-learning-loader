BEGIN;

-- Export exact, privacy-preserving recall forecast aggregates. Statistical
-- calculations remain with the Rust consumer; PostgreSQL only validates and
-- groups immutable scheduler inputs and observed outcomes.
CREATE FUNCTION analytics.recall_calibration_projection(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,
 as_of timestamptz,window_days integer
)
RETURNS jsonb LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp SET timezone='UTC' AS $f$
 WITH bounds AS (
  SELECT as_of AS upper_bound,as_of-make_interval(hours=>24*window_days) AS cutoff
 ),scoped_cards AS (
  SELECT c.id,coalesce(l.program_id,e.program_id) program_id,
   coalesce(l.curriculum_version,e.curriculum_version) version
  FROM memory.card c LEFT JOIN content.lesson l ON l.edition_id=c.edition_id
  LEFT JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
 ),chosen_cards AS (
  SELECT c.id FROM scoped_cards c JOIN catalog.program p ON p.program_id=c.program_id
  WHERE filter_program IS NULL OR (p.public_id=filter_program AND c.version=filter_version)
 ),eligible AS (
  SELECT r.card_id,r.reviewed_at,r.scheduler,
   pg_catalog.encode(public.digest(pg_catalog.array_send(r.parameters),'sha256'),'hex')
    parameters_sha256,
   (r.rating>=2)::integer recalled,
   pg_catalog.round(r.predicted_recall::double precision::numeric*1000000)::integer
    prediction_ppm
  FROM memory.review r JOIN chosen_cards c ON c.id=r.card_id
  JOIN memory.review preceding
   ON preceding.card_id=r.card_id AND preceding.sequence=r.sequence-1
   AND preceding.reviewed_at<=r.reviewed_at
  CROSS JOIN bounds b
  WHERE r.sequence>=2 AND r.reviewed_at>=b.cutoff AND r.reviewed_at<=b.upper_bound
   AND r.elapsed_days>=1 AND r.predicted_recall BETWEEN 0::real AND 1::real
   AND r.elapsed_days=CASE WHEN pg_catalog.isfinite(preceding.reviewed_at)
    AND pg_catalog.isfinite(r.reviewed_at)
    THEN memory.elapsed_days(preceding.reviewed_at,r.reviewed_at) END
   AND r.scheduler~'^fsrs-rs/[0-9]{1,6}[.][0-9]{1,6}[.][0-9]{1,6}$'
   AND pg_catalog.array_ndims(r.parameters)=1
   AND pg_catalog.array_lower(r.parameters,1)=1
   AND pg_catalog.cardinality(r.parameters) BETWEEN 17 AND 64
   AND NOT EXISTS(
    SELECT FROM pg_catalog.unnest(r.parameters) parameter(value)
    WHERE parameter.value IS NULL
     OR parameter.value NOT BETWEEN (-1000000)::real AND 1000000::real
   )
 ),cohort_groups AS (
  SELECT scheduler,parameters_sha256,count(*) reviews,count(DISTINCT card_id) cards,
   max(reviewed_at) latest
  FROM eligible GROUP BY scheduler,parameters_sha256
 ),band_groups AS (
  SELECT scheduler,parameters_sha256,least(9,prediction_ppm/100000) decile,
   count(*) reviews,count(DISTINCT card_id) cards,sum(recalled) recalled,
   sum(prediction_ppm::numeric) prediction_sum_ppm,
   sum(prediction_ppm::numeric*prediction_ppm::numeric) prediction_square_sum_ppm2,
   sum(CASE WHEN recalled=1 THEN prediction_ppm::numeric ELSE 0::numeric END)
    recalled_prediction_sum_ppm
  FROM eligible
  GROUP BY scheduler,parameters_sha256,least(9,prediction_ppm/100000)
 ),totals AS (
  SELECT (SELECT count(*) FROM eligible) total_reviews,
   (SELECT count(*) FROM cohort_groups) total_cohorts
 ),limited_cohorts AS (
  SELECT * FROM cohort_groups
  ORDER BY latest DESC,scheduler COLLATE "C",parameters_sha256 COLLATE "C" LIMIT 4
 ),cohort_rows AS (
  SELECT coalesce(jsonb_agg(jsonb_build_object(
   'scheduler',cohort.scheduler,'parameters_sha256',cohort.parameters_sha256,
   'reviews',cohort.reviews,'cards',cohort.cards,'bands',cohort_bands.value)
   ORDER BY cohort.latest DESC,cohort.scheduler COLLATE "C",
    cohort.parameters_sha256 COLLATE "C"),'[]'::jsonb) value
  FROM limited_cohorts cohort CROSS JOIN LATERAL(
   SELECT jsonb_agg(jsonb_build_object(
    'decile',band.decile,'reviews',band.reviews,'cards',band.cards,
    'recalled',band.recalled,'prediction_sum_ppm',band.prediction_sum_ppm,
    'prediction_square_sum_ppm2',band.prediction_square_sum_ppm2,
    'recalled_prediction_sum_ppm',band.recalled_prediction_sum_ppm)
    ORDER BY band.decile) value
   FROM band_groups band
   WHERE band.scheduler=cohort.scheduler
    AND band.parameters_sha256=cohort.parameters_sha256
  ) cohort_bands
 )
 SELECT jsonb_build_object('total_reviews',totals.total_reviews,
  'total_cohorts',totals.total_cohorts,'cohorts',cohort_rows.value)
 FROM totals CROSS JOIN cohort_rows
$f$;

-- Keep the original public entry point, authorization semantics, filter
-- validation and expiry recheck. The new private projection receives the same
-- owner scope, as-of instant and rolling window as the existing projection.
CREATE OR REPLACE FUNCTION analytics.learner_evidence(
 session_token text,filter_program uuid,filter_version text,window_days integer
)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;answer jsonb;as_of timestamptz;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN
  RAISE EXCEPTION 'learner evidence access is not authorized' USING ERRCODE='42501';
 END IF;
 IF window_days IS NULL OR window_days NOT IN (7,30,90)
  OR (filter_program IS NULL)<>(filter_version IS NULL)
  OR (filter_version IS NOT NULL AND length(btrim(filter_version))<1) THEN
  RAISE EXCEPTION 'invalid learner evidence filter' USING ERRCODE='22023';
 END IF;
 as_of:=clock_timestamp();
 WITH base AS MATERIALIZED(
  SELECT analytics.evidence_projection(auth.tenant_id,auth.learner_id,filter_program,
   filter_version,as_of,window_days) value
 )
 SELECT base.value||jsonb_build_object('recall_calibration_input',
  analytics.recall_calibration_projection(auth.tenant_id,auth.learner_id,
   filter_program,filter_version,as_of,window_days)) INTO answer
 FROM base WHERE base.value IS NOT NULL;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
  WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL) THEN
  RAISE EXCEPTION 'learner evidence access is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN answer;
END $f$;

REVOKE ALL ON FUNCTION analytics.recall_calibration_projection(
 uuid,uuid,uuid,text,timestamptz,integer) FROM PUBLIC;

COMMIT;

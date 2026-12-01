BEGIN;

-- Readiness policy is administrative configuration. A new decision is a new
-- revision; old policy remains available for audit and must never be edited.
CREATE TABLE analytics.readiness_profile(
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 revision integer NOT NULL CHECK(revision>0),
 enabled boolean NOT NULL DEFAULT true,
 window_days integer NOT NULL CHECK(window_days BETWEEN 7 AND 365),
 coverage_minimum_percent smallint NOT NULL CHECK(coverage_minimum_percent BETWEEN 1 AND 100),
 practice_weight smallint NOT NULL CHECK(practice_weight BETWEEN 0 AND 100),
 exams_weight smallint NOT NULL CHECK(exams_weight BETWEEN 0 AND 100),
 practical_weight smallint NOT NULL CHECK(practical_weight BETWEEN 0 AND 100),
 recall_weight smallint NOT NULL CHECK(recall_weight BETWEEN 0 AND 100),
 practice_minimum_samples integer NOT NULL CHECK(practice_minimum_samples BETWEEN 0 AND 1000),
 exams_minimum_samples integer NOT NULL CHECK(exams_minimum_samples BETWEEN 0 AND 1000),
 practical_minimum_samples integer NOT NULL CHECK(practical_minimum_samples BETWEEN 0 AND 1000),
 recall_minimum_samples integer NOT NULL CHECK(recall_minimum_samples BETWEEN 0 AND 1000),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 created_by text NOT NULL DEFAULT session_user,
 PRIMARY KEY(program_id,curriculum_version,revision),
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version),
 CHECK(practice_weight+exams_weight+practical_weight+recall_weight=100),
 CHECK((practice_weight=0 AND practice_minimum_samples=0)
    OR (practice_weight>0 AND practice_minimum_samples BETWEEN 1 AND 1000)),
 CHECK((exams_weight=0 AND exams_minimum_samples=0)
    OR (exams_weight>0 AND exams_minimum_samples BETWEEN 1 AND 1000)),
 CHECK((practical_weight=0 AND practical_minimum_samples=0)
    OR (practical_weight>0 AND practical_minimum_samples BETWEEN 1 AND 1000)),
 CHECK((recall_weight=0 AND recall_minimum_samples=0)
    OR (recall_weight>0 AND recall_minimum_samples BETWEEN 1 AND 1000))
);

CREATE FUNCTION analytics.reject_readiness_profile_change()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $f$
BEGIN
 RAISE EXCEPTION 'readiness profiles are immutable; insert a new revision'
  USING ERRCODE='55000';
END $f$;

CREATE TRIGGER immutable_readiness_profile
BEFORE UPDATE OR DELETE ON analytics.readiness_profile
FOR EACH ROW EXECUTE FUNCTION analytics.reject_readiness_profile_change();

-- Accept only a sealed grade whose typed provenance still matches the exact
-- specification pinned on the attempt. Scenario catalog rows are mutable and
-- therefore deliberately do not participate in historical attribution.
CREATE FUNCTION analytics.valid_readiness_practical(specification jsonb,evidence jsonb,result jsonb)
RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path=pg_catalog,pg_temp AS $f$
 SELECT CASE
  WHEN jsonb_typeof(specification) IS DISTINCT FROM 'object'
    OR jsonb_typeof(specification->'id') IS DISTINCT FROM 'string'
    OR length(btrim(specification->>'id')) NOT BETWEEN 1 AND 512
    OR jsonb_typeof(specification->'version') IS DISTINCT FROM 'number'
    OR analytics.safe_u32(specification->'version') IS NULL
    OR analytics.safe_u32(specification->'version')=0
    OR jsonb_typeof(evidence) IS DISTINCT FROM 'object'
    OR jsonb_typeof(evidence->'fingerprint') IS DISTINCT FROM 'string'
    OR evidence->>'fingerprint'<>encode(public.digest(specification::text,'sha256'),'hex')
    OR jsonb_typeof(evidence->'version') IS DISTINCT FROM 'number'
    OR jsonb_typeof(evidence->'scenario') IS DISTINCT FROM 'string'
    OR evidence->>'version' IS DISTINCT FROM specification->>'version'
    OR evidence->>'scenario' IS DISTINCT FROM specification->>'id'
    OR jsonb_typeof(result) IS DISTINCT FROM 'object'
    OR jsonb_typeof(result->'version') IS DISTINCT FROM 'number'
    OR jsonb_typeof(result->'scenario') IS DISTINCT FROM 'string'
    OR result->>'version' IS DISTINCT FROM specification->>'version'
    OR result->>'scenario' IS DISTINCT FROM specification->>'id'
    OR jsonb_typeof(result->'evaluator') IS DISTINCT FROM 'string'
    OR length(result->>'evaluator') NOT BETWEEN 1 AND 128
    OR analytics.safe_u32(result->'score') IS NULL
    OR analytics.safe_u32(result->'maximum') IS NULL
    OR analytics.safe_u32(result->'maximum')=0
    OR analytics.safe_u32(result->'score')>analytics.safe_u32(result->'maximum')
    OR jsonb_typeof(result->'criteria') IS DISTINCT FROM 'array' THEN false
  WHEN jsonb_array_length(result->'criteria') NOT BETWEEN 1 AND 32 THEN false
  WHEN EXISTS(
   SELECT FROM jsonb_array_elements(result->'criteria') criterion(value)
   WHERE jsonb_typeof(value) IS DISTINCT FROM 'object'
    OR jsonb_typeof(value->'path') IS DISTINCT FROM 'string'
    OR octet_length(value->>'path') NOT BETWEEN 1 AND 1024
    OR value->>'path'<>btrim(value->>'path')
    OR analytics.safe_u32(value->'earned') IS NULL
    OR analytics.safe_u32(value->'possible') IS NULL
    OR analytics.safe_u32(value->'possible')=0
    OR analytics.safe_u32(value->'earned')>analytics.safe_u32(value->'possible')
  ) THEN false
  ELSE (SELECT coalesce(sum(analytics.safe_u32(value->'earned')),0)
        FROM jsonb_array_elements(result->'criteria'))=analytics.safe_u32(result->'score')
   AND (SELECT coalesce(sum(analytics.safe_u32(value->'possible')),0)
        FROM jsonb_array_elements(result->'criteria'))=analytics.safe_u32(result->'maximum')
 END
$f$;

CREATE FUNCTION analytics.readiness_projection(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,as_of timestamptz
) RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp AS $f$
DECLARE
 profile record;targets jsonb;cutoff timestamptz;
 practice jsonb;exams jsonb;practical jsonb;recall jsonb;
 assessed bigint;objective_total bigint;as_of_text text;
BEGIN
 as_of_text:=to_char(as_of AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS"Z"');
 WITH latest AS (
  SELECT DISTINCT ON (r.program_id,r.curriculum_version) r.*
  FROM analytics.readiness_profile r
  ORDER BY r.program_id,r.curriculum_version,r.revision DESC
 ),available AS (
  SELECT r.*,p.public_id,p.name FROM latest r
  JOIN catalog.program p ON p.program_id=r.program_id
  WHERE r.enabled AND p.listed
 )
 SELECT coalesce(jsonb_agg(jsonb_build_object(
   'program_id',a.public_id,'version',a.curriculum_version,'title',a.name)
   ORDER BY a.name COLLATE "C",a.curriculum_version COLLATE "C",a.public_id),'[]'::jsonb)
 INTO targets FROM available a;

 WITH latest AS (
  SELECT DISTINCT ON (r.program_id,r.curriculum_version) r.*
  FROM analytics.readiness_profile r
  ORDER BY r.program_id,r.curriculum_version,r.revision DESC
 )
 SELECT r.*,p.public_id,p.name INTO profile FROM latest r
 JOIN catalog.program p ON p.program_id=r.program_id
 WHERE r.enabled AND p.listed
  AND (filter_program IS NULL OR (p.public_id=filter_program AND r.curriculum_version=filter_version))
 ORDER BY p.name COLLATE "C",r.curriculum_version COLLATE "C",p.public_id LIMIT 1;
 IF NOT FOUND THEN
  IF filter_program IS NULL THEN
   RETURN jsonb_build_object('targets',targets,'selected',NULL,'as_of',as_of_text);
  END IF;
  RETURN NULL;
 END IF;
 cutoff:=as_of-make_interval(hours=>profile.window_days*24);

 WITH ranked AS (
  SELECT a.*,row_number() OVER(
   PARTITION BY a.objective_id,a.item_id ORDER BY a.started_at,a.id
  ) exposure
  FROM assessment.attempt a
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND a.program_id=profile.program_id AND a.curriculum_version=profile.curriculum_version
 ),samples AS (
  SELECT analytics.safe_u32(r.result->'score') earned,
   analytics.safe_u32(r.result->'maximum') possible
  FROM ranked a JOIN assessment.response r ON r.attempt_id=a.id
  WHERE a.exposure=1 AND r.responded_at BETWEEN cutoff AND as_of
 ),valid AS (
  SELECT earned,possible,(earned*10000/possible)::bigint ratio
  FROM samples WHERE earned IS NOT NULL AND possible IS NOT NULL AND possible>0 AND earned<=possible
 )
 SELECT jsonb_build_object('kind','practice','weight',profile.practice_weight,
  'minimum',profile.practice_minimum_samples,'samples',count(*),
  'earned',coalesce(sum(earned),0),'possible',coalesce(sum(possible),0),
  'low_bps',min(ratio),'high_bps',max(ratio)) INTO practice FROM valid;

 WITH valid AS (
  SELECT analytics.safe_u32(a.result->'score') earned,
   analytics.safe_u32(a.result->'maximum') possible
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND b.program_id=profile.program_id AND b.curriculum_version=profile.curriculum_version
   AND a.state='submitted' AND a.access_profile='strict-theory-closed-book/1'
   AND a.submitted_at BETWEEN cutoff AND as_of
   AND examination.valid_submission_result(a.id,a.result)
 ),samples AS (
  SELECT earned,possible,(earned*10000/possible)::bigint ratio FROM valid
  WHERE earned IS NOT NULL AND possible IS NOT NULL AND possible>0 AND earned<=possible
 )
 SELECT jsonb_build_object('kind','exams','weight',profile.exams_weight,
  'minimum',profile.exams_minimum_samples,'samples',count(*),
  'earned',coalesce(sum(earned),0),'possible',coalesce(sum(possible),0),
  'low_bps',min(ratio),'high_bps',max(ratio)) INTO exams FROM samples;

 WITH ranked AS (
  SELECT a.*,l.program_id,l.curriculum_version,l.objective_id,
   row_number() OVER(PARTITION BY a.scenario_id ORDER BY a.created_at,a.id) exposure
  FROM simulation.attempt a JOIN content.lesson l ON l.edition_id=a.edition_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
 ),valid AS (
  SELECT analytics.safe_u32(a.result->'score') earned,
   analytics.safe_u32(a.result->'maximum') possible
  FROM ranked a JOIN simulation.submission s ON s.attempt_id=a.id
  WHERE a.exposure=1 AND a.program_id=profile.program_id
   AND a.curriculum_version=profile.curriculum_version
   AND a.state='completed' AND s.sealed_at BETWEEN cutoff AND as_of
   AND analytics.valid_readiness_practical(a.specification,s.evidence,a.result)
 ),samples AS (
  SELECT earned,possible,(earned*10000/possible)::bigint ratio FROM valid
  WHERE earned IS NOT NULL AND possible IS NOT NULL AND possible>0 AND earned<=possible
 )
 SELECT jsonb_build_object('kind','practical','weight',profile.practical_weight,
  'minimum',profile.practical_minimum_samples,'samples',count(*),
  'earned',coalesce(sum(earned),0),'possible',coalesce(sum(possible),0),
  'low_bps',min(ratio),'high_bps',max(ratio)) INTO practical FROM samples;

 WITH scoped AS (
  SELECT c.id FROM memory.card c
  LEFT JOIN content.lesson l ON l.edition_id=c.edition_id
 LEFT JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
  AND e.tenant_id=c.tenant_id AND e.learner_id=c.learner_id
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
   AND coalesce(l.program_id,e.program_id)=profile.program_id
   AND coalesce(l.curriculum_version,e.curriculum_version)=profile.curriculum_version
 ),samples AS (
  SELECT CASE WHEN r.rating BETWEEN 2 AND 4 THEN 1::bigint ELSE 0::bigint END earned
  FROM scoped c JOIN LATERAL(
   SELECT review.rating FROM memory.review review WHERE review.card_id=c.id
    AND review.reviewed_at BETWEEN cutoff AND as_of
   ORDER BY review.reviewed_at DESC,review.sequence DESC LIMIT 1
  ) r ON true
 )
 SELECT jsonb_build_object('kind','recall','weight',profile.recall_weight,
  'minimum',profile.recall_minimum_samples,'samples',count(*),
  'earned',coalesce(sum(earned),0),'possible',count(*),
  'low_bps',min(earned*10000),'high_bps',max(earned*10000)) INTO recall FROM samples;

 WITH practice_ranked AS (
  SELECT a.*,row_number() OVER(
   PARTITION BY a.objective_id,a.item_id ORDER BY a.started_at,a.id
  ) exposure
  FROM assessment.attempt a
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND a.program_id=profile.program_id AND a.curriculum_version=profile.curriculum_version
 ),practice_objective AS (
  SELECT a.objective_id FROM practice_ranked a JOIN assessment.response r ON r.attempt_id=a.id
  WHERE a.exposure=1 AND r.responded_at BETWEEN cutoff AND as_of
   AND analytics.safe_u32(r.result->'score') IS NOT NULL
   AND analytics.safe_u32(r.result->'maximum')>0
   AND analytics.safe_u32(r.result->'score')<=analytics.safe_u32(r.result->'maximum')
 ),practical_ranked AS (
  SELECT a.id,a.scenario_id,l.objective_id,l.program_id,l.curriculum_version,row_number() OVER(
   PARTITION BY a.scenario_id ORDER BY a.created_at,a.id
  ) exposure
  FROM simulation.attempt a JOIN content.lesson l ON l.edition_id=a.edition_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
 ),practical_objective AS (
  SELECT a.objective_id FROM practical_ranked a JOIN simulation.attempt attempt ON attempt.id=a.id
  JOIN simulation.submission s ON s.attempt_id=a.id
  WHERE a.exposure=1 AND a.program_id=profile.program_id
   AND a.curriculum_version=profile.curriculum_version
   AND attempt.state='completed' AND s.sealed_at BETWEEN cutoff AND as_of
   AND analytics.valid_readiness_practical(attempt.specification,s.evidence,attempt.result)
   AND analytics.safe_u32(attempt.result->'score') IS NOT NULL
   AND analytics.safe_u32(attempt.result->'maximum')>0
   AND analytics.safe_u32(attempt.result->'score')<=analytics.safe_u32(attempt.result->'maximum')
 ),valid_exam AS (
  SELECT a.id FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND b.program_id=profile.program_id AND b.curriculum_version=profile.curriculum_version
   AND a.state='submitted' AND a.access_profile='strict-theory-closed-book/1'
   AND a.submitted_at BETWEEN cutoff AND as_of
   AND analytics.safe_u32(a.result->'score') IS NOT NULL
   AND analytics.safe_u32(a.result->'maximum')>0
   AND analytics.safe_u32(a.result->'score')<=analytics.safe_u32(a.result->'maximum')
   AND examination.valid_submission_result(a.id,a.result)
 ),exam_objective AS (
  SELECT v.objective_id FROM valid_exam a
  JOIN examination.attempt_item i ON i.attempt_id=a.id
  JOIN assessment.item_version v ON v.item_uuid=i.item_uuid
  JOIN examination.attempt exam ON exam.id=a.id
  CROSS JOIN LATERAL(
   SELECT item.value FROM jsonb_array_elements(exam.result->'items') item(value)
   WHERE analytics.safe_u32(item.value->'ordinal')=i.ordinal LIMIT 1
  ) graded
  WHERE i.selected_option IS NOT NULL AND jsonb_typeof(graded.value->'selected')='string'
   AND analytics.safe_u32(graded.value->'earned') IS NOT NULL
   AND analytics.safe_u32(graded.value->'earned')<=1
   AND v.program_id=profile.program_id AND v.curriculum_version=profile.curriculum_version
 ),covered AS (
  SELECT objective_id FROM practice_objective UNION
  SELECT objective_id FROM practical_objective UNION
  SELECT objective_id FROM exam_objective
 )
 SELECT count(DISTINCT c.objective_id) FILTER(WHERE EXISTS(
  SELECT FROM curriculum.objective o WHERE o.program_id=profile.program_id
   AND o.version=profile.curriculum_version AND o.objective_id=c.objective_id
  )),(
  SELECT count(DISTINCT o.objective_id) FROM curriculum.objective o
  WHERE o.program_id=profile.program_id AND o.version=profile.curriculum_version
 ) INTO assessed,objective_total FROM covered c;

 RETURN jsonb_build_object('targets',targets,'as_of',as_of_text,'selected',jsonb_build_object(
  'target',jsonb_build_object('program_id',profile.public_id,
   'version',profile.curriculum_version,'title',profile.name),
  'revision',profile.revision,'window_days',profile.window_days,
  'coverage',jsonb_build_object('assessed',assessed,'total',objective_total,
   'minimum_percent',profile.coverage_minimum_percent),
  'signals',jsonb_build_array(practice,exams,practical,recall)));
END $f$;

CREATE FUNCTION analytics.readiness_input(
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
 SELECT analytics.readiness_projection(auth.tenant_id,auth.learner_id,
  filter_program,filter_version,as_of) INTO answer;
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(
  SELECT FROM identity.session s WHERE s.token_hash=public.digest(session_token,'sha256')
   AND s.tenant_id=auth.tenant_id AND s.user_id=auth.learner_id
   AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL
 ) THEN RAISE EXCEPTION 'examination readiness access is not authorized' USING ERRCODE='42501';END IF;
 RETURN answer;
END $f$;

REVOKE ALL ON TABLE analytics.readiness_profile FROM PUBLIC;
REVOKE ALL ON FUNCTION analytics.reject_readiness_profile_change(),
 analytics.valid_readiness_practical(jsonb,jsonb,jsonb),
 analytics.readiness_projection(uuid,uuid,uuid,text,timestamptz),
 analytics.readiness_input(text,uuid,text) FROM PUBLIC;

COMMIT;

BEGIN;

-- Trend shapes share one normalized, owner-scoped evidence stream. The helper
-- remains private; only learner_evidence is granted to an application role.
CREATE FUNCTION analytics.evidence_trends_projection(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,
 as_of timestamptz,window_days integer
)
RETURNS TABLE(practice jsonb,exam jsonb,practical jsonb,recall jsonb,daily jsonb,objectives jsonb)
LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp SET timezone='UTC' AS $f$
 WITH bounds AS (
  SELECT as_of AS upper_bound,
   as_of-make_interval(hours=>24*window_days) AS cutoff,
   (as_of-make_interval(hours=>24*window_days))
    +(as_of-(as_of-make_interval(hours=>24*window_days)))/2 AS midpoint
 ),scoped_cards AS (
  SELECT c.id,c.created_at,coalesce(l.program_id,e.program_id) program_id,
   coalesce(l.curriculum_version,e.curriculum_version) version
  FROM memory.card c LEFT JOIN content.lesson l ON l.edition_id=c.edition_id
  LEFT JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
 ),chosen_cards AS (
  SELECT c.* FROM scoped_cards c JOIN catalog.program p ON p.program_id=c.program_id
  WHERE filter_program IS NULL OR (p.public_id=filter_program AND c.version=filter_version)
 ),review_events AS (
  SELECT r.reviewed_at,r.rating FROM memory.review r
  JOIN chosen_cards c ON c.id=r.card_id CROSS JOIN bounds b
  WHERE r.reviewed_at>=b.cutoff AND r.reviewed_at<=b.upper_bound
 ),latest_cards AS (
  SELECT c.id,c.created_at,r.due_at FROM chosen_cards c LEFT JOIN LATERAL(
   SELECT review.due_at FROM memory.review review WHERE review.card_id=c.id
   ORDER BY review.sequence DESC LIMIT 1
  ) r ON true
 ),recall_summary AS (
  SELECT jsonb_build_object(
   'reviews',(SELECT count(*) FROM review_events),
   'again',(SELECT count(*) FROM review_events WHERE rating=1),
   'due',(SELECT count(*) FROM latest_cards c CROSS JOIN bounds b
          WHERE coalesce(c.due_at,c.created_at)<=b.upper_bound)
  ) value
 ),practice_grade AS (
  SELECT r.responded_at happened,a.id source_id,p.program_id internal_program,p.public_id program_id,
   p.name program_title,a.curriculum_version version,a.objective_id,'practice'::text kind,
   analytics.safe_u32(r.result->'score') earned,
   analytics.safe_u32(r.result->'maximum') possible
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN catalog.program p ON p.program_id=a.program_id CROSS JOIN bounds b
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND r.responded_at>=b.cutoff AND r.responded_at<=b.upper_bound
   AND analytics.safe_u32(r.result->'score') IS NOT NULL
   AND analytics.safe_u32(r.result->'maximum') IS NOT NULL
   AND analytics.safe_u32(r.result->'maximum')>0
   AND analytics.safe_u32(r.result->'score')<=analytics.safe_u32(r.result->'maximum')
   AND (filter_program IS NULL OR (p.public_id=filter_program
    AND a.curriculum_version=filter_version))
 ),exam_grade AS (
  SELECT a.submitted_at happened,a.id source_id,p.program_id internal_program,p.public_id program_id,
   p.name program_title,b.curriculum_version version,NULL::text objective_id,'exam'::text kind,
   analytics.safe_u32(a.result->'score') earned,
   analytics.safe_u32(a.result->'maximum') possible
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id
  CROSS JOIN bounds time_bounds
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
   AND a.submitted_at>=time_bounds.cutoff AND a.submitted_at<=time_bounds.upper_bound
   AND analytics.safe_u32(a.result->'score') IS NOT NULL
   AND analytics.safe_u32(a.result->'maximum') IS NOT NULL
   AND analytics.safe_u32(a.result->'maximum')>0
   AND analytics.safe_u32(a.result->'score')<=analytics.safe_u32(a.result->'maximum')
   AND (filter_program IS NULL OR (p.public_id=filter_program
    AND b.curriculum_version=filter_version))
 ),practical_grade AS (
  SELECT s.sealed_at happened,a.id source_id,p.program_id internal_program,p.public_id program_id,
   p.name program_title,l.curriculum_version version,l.objective_id,'lab'::text kind,
   analytics.safe_u32(a.result->'score') earned,
   analytics.safe_u32(a.result->'maximum') possible
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id
  JOIN catalog.program p ON p.program_id=l.program_id CROSS JOIN bounds b
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
   AND s.sealed_at>=b.cutoff AND s.sealed_at<=b.upper_bound
   AND analytics.safe_u32(a.result->'score') IS NOT NULL
   AND analytics.safe_u32(a.result->'maximum') IS NOT NULL
   AND analytics.safe_u32(a.result->'maximum')>0
   AND analytics.safe_u32(a.result->'score')<=analytics.safe_u32(a.result->'maximum')
   AND (filter_program IS NULL OR (p.public_id=filter_program
    AND l.curriculum_version=filter_version))
 ),daily_grade AS (
  SELECT * FROM practice_grade UNION ALL
  SELECT * FROM exam_grade UNION ALL
  SELECT * FROM practical_grade
 ),grade_summary AS (
  SELECT jsonb_build_object('attempts',count(*) FILTER(WHERE kind='practice'),
    'earned',coalesce(sum(earned) FILTER(WHERE kind='practice'),0),
    'possible',coalesce(sum(possible) FILTER(WHERE kind='practice'),0)) practice,
   jsonb_build_object('attempts',count(*) FILTER(WHERE kind='exam'),
    'earned',coalesce(sum(earned) FILTER(WHERE kind='exam'),0),
    'possible',coalesce(sum(possible) FILTER(WHERE kind='exam'),0)) exam,
   jsonb_build_object('attempts',count(*) FILTER(WHERE kind='lab'),
    'earned',coalesce(sum(earned) FILTER(WHERE kind='lab'),0),
    'possible',coalesce(sum(possible) FILTER(WHERE kind='lab'),0)) practical
  FROM daily_grade
 ),exam_objective_evidence AS (
  SELECT g.happened,g.source_id,g.internal_program,g.program_id,g.program_title,g.version,
   v.objective_id,'exam'::text kind,
   analytics.safe_u32(graded.value->'earned') earned,1::bigint possible
  FROM exam_grade g JOIN examination.attempt a ON a.id=g.source_id
  JOIN examination.blueprint b ON b.id=a.blueprint_id AND b.program_id=g.internal_program
   AND b.curriculum_version=g.version
  JOIN examination.attempt_item i ON i.attempt_id=a.id
  JOIN assessment.item_version v ON v.item_uuid=i.item_uuid
   AND v.program_id=b.program_id AND v.curriculum_version=b.curriculum_version
  CROSS JOIN LATERAL(
   SELECT raw.value FROM jsonb_array_elements(CASE WHEN jsonb_typeof(a.result->'items')='array'
    THEN a.result->'items' ELSE '[]'::jsonb END) raw(value)
   WHERE analytics.safe_u32(raw.value->'ordinal')=i.ordinal LIMIT 1
  ) graded
  WHERE examination.valid_submission_result(a.id,a.result)
   AND i.selected_option IS NOT NULL AND jsonb_typeof(graded.value->'selected')='string'
   AND analytics.safe_u32(graded.value->'earned') IS NOT NULL
   AND analytics.safe_u32(graded.value->'earned')<=1
 ),practical_objective_evidence AS (
  SELECT g.* FROM practical_grade g JOIN simulation.attempt a ON a.id=g.source_id
  JOIN simulation.submission s ON s.attempt_id=a.id
  WHERE analytics.valid_readiness_practical(a.specification,s.evidence,a.result)
 ),objective_evidence AS (
  SELECT * FROM practice_grade UNION ALL
  SELECT * FROM exam_objective_evidence UNION ALL
  SELECT * FROM practical_objective_evidence
 ),days AS (
  SELECT generated.value::date bucket_date FROM bounds b CROSS JOIN LATERAL generate_series(
   (b.cutoff AT TIME ZONE 'UTC')::date::timestamp,
   (b.upper_bound AT TIME ZONE 'UTC')::date::timestamp,interval '1 day'
  ) generated(value)
 ),daily_evidence AS (
  SELECT (e.happened AT TIME ZONE 'UTC')::date bucket_date,e.kind,count(*) attempts,
   coalesce(sum(e.earned),0) earned,coalesce(sum(e.possible),0) possible
  FROM daily_grade e GROUP BY (e.happened AT TIME ZONE 'UTC')::date,e.kind
 ),daily_recall AS (
  SELECT (r.reviewed_at AT TIME ZONE 'UTC')::date bucket_date,count(*) reviews,
   count(*) FILTER(WHERE r.rating=1) again
  FROM review_events r
  GROUP BY (r.reviewed_at AT TIME ZONE 'UTC')::date
 ),daily_rows AS (
  SELECT coalesce(jsonb_agg(jsonb_build_object(
   'date',to_char(d.bucket_date,'YYYY-MM-DD'),
   'practice',jsonb_build_object('attempts',coalesce(practice.attempts,0),
    'earned',coalesce(practice.earned,0),'possible',coalesce(practice.possible,0)),
   'exam',jsonb_build_object('attempts',coalesce(exam.attempts,0),
    'earned',coalesce(exam.earned,0),'possible',coalesce(exam.possible,0)),
   'practical',jsonb_build_object('attempts',coalesce(lab.attempts,0),
    'earned',coalesce(lab.earned,0),'possible',coalesce(lab.possible,0)),
   'reviews',coalesce(reviews.reviews,0),'again',coalesce(reviews.again,0)
  ) ORDER BY d.bucket_date),'[]'::jsonb) value
  FROM days d LEFT JOIN daily_evidence practice
   ON practice.bucket_date=d.bucket_date AND practice.kind='practice'
  LEFT JOIN daily_evidence exam ON exam.bucket_date=d.bucket_date AND exam.kind='exam'
  LEFT JOIN daily_evidence lab ON lab.bucket_date=d.bucket_date AND lab.kind='lab'
  LEFT JOIN daily_recall reviews ON reviews.bucket_date=d.bucket_date
 ),objective_groups AS (
  SELECT e.internal_program,e.program_id,e.program_title,e.version,e.objective_id,e.kind,
   count(*) FILTER(WHERE e.happened<b.midpoint) earlier_attempts,
   coalesce(sum(e.earned) FILTER(WHERE e.happened<b.midpoint),0) earlier_earned,
   coalesce(sum(e.possible) FILTER(WHERE e.happened<b.midpoint),0) earlier_possible,
   count(*) FILTER(WHERE e.happened>=b.midpoint) recent_attempts,
   coalesce(sum(e.earned) FILTER(WHERE e.happened>=b.midpoint),0) recent_earned,
   coalesce(sum(e.possible) FILTER(WHERE e.happened>=b.midpoint),0) recent_possible,
   max(e.happened) latest
  FROM objective_evidence e CROSS JOIN bounds b
  GROUP BY e.internal_program,e.program_id,e.program_title,e.version,e.objective_id,e.kind
 ),objective_total AS (
  SELECT count(*) total FROM objective_groups
 ),objective_limited AS (
  SELECT * FROM objective_groups
  ORDER BY latest DESC,program_title COLLATE "C",version COLLATE "C",program_id,
   objective_id COLLATE "C",kind COLLATE "C" LIMIT 24
 ),objective_rows AS (
  SELECT coalesce(jsonb_agg(
   jsonb_build_object('program_id',g.program_id,'version',g.version,
    'program_title',g.program_title,'objective_id',g.objective_id,'kind',g.kind,
    'earlier',jsonb_build_object('attempts',g.earlier_attempts,
     'earned',g.earlier_earned,'possible',g.earlier_possible),
    'recent',jsonb_build_object('attempts',g.recent_attempts,
     'earned',g.recent_earned,'possible',g.recent_possible))
   ||CASE WHEN objective.competency IS NULL THEN '{}'::jsonb
          ELSE jsonb_build_object('objective_title',objective.competency) END
   ORDER BY g.latest DESC,g.program_title COLLATE "C",g.version COLLATE "C",g.program_id,
    g.objective_id COLLATE "C",g.kind COLLATE "C"),'[]'::jsonb) value
  FROM objective_limited g LEFT JOIN LATERAL(
   SELECT o.competency FROM curriculum.objective o
   WHERE o.program_id=g.internal_program AND o.version=g.version
    AND o.objective_id=g.objective_id
   ORDER BY o.competency COLLATE "C" LIMIT 1
  ) objective ON true
 )
 SELECT grade_summary.practice,grade_summary.exam,grade_summary.practical,
  recall_summary.value,daily_rows.value,
  jsonb_build_object('total',objective_total.total,'rows',objective_rows.value)
 FROM grade_summary CROSS JOIN recall_summary CROSS JOIN daily_rows
 CROSS JOIN objective_total CROSS JOIN objective_rows
$f$;

-- Preserve the original dashboard contract while adding daily and objective
-- trend shapes. A UTC function time zone makes every rolling day exactly 24h.
CREATE OR REPLACE FUNCTION analytics.evidence_projection(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,
 as_of timestamptz,window_days integer
)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp SET timezone='UTC' AS $f$
DECLARE cutoff timestamptz;scopes jsonb;practice jsonb;exam jsonb;practical jsonb;
 recall jsonb;recent jsonb;recurring jsonb;daily jsonb;objectives jsonb;answer jsonb;
BEGIN
 SELECT coalesce(jsonb_agg(jsonb_build_object('program_id',s.program_id,'version',s.version,'title',s.title)
  ORDER BY s.title COLLATE "C",s.version COLLATE "C",s.program_id),'[]'::jsonb)
 INTO scopes FROM analytics.owned_scopes(owner_tenant,owner_learner) s;
 IF filter_program IS NOT NULL AND NOT EXISTS(
  SELECT FROM analytics.owned_scopes(owner_tenant,owner_learner) s
  WHERE s.program_id=filter_program AND s.version=filter_version
 ) THEN
  RETURN NULL;
 END IF;
 cutoff:=as_of-make_interval(hours=>24*window_days);
 SELECT trends.practice,trends.exam,trends.practical,trends.recall,trends.daily,trends.objectives
 INTO practice,exam,practical,recall,daily,objectives
 FROM analytics.evidence_trends_projection(owner_tenant,owner_learner,filter_program,
  filter_version,as_of,window_days) trends;

 WITH events AS (
  SELECT 'practice'::text kind,a.id,a.locale,i.stem title,r.responded_at happened,
   analytics.safe_u32(r.result->'score') earned,analytics.safe_u32(r.result->'maximum') possible,
   p.public_id program,a.curriculum_version version
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN assessment.item_version i USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
  JOIN catalog.program p ON p.program_id=a.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
  UNION ALL
  SELECT 'exam',a.id,a.locale,a.title,a.submitted_at,analytics.safe_u32(a.result->'score'),
   analytics.safe_u32(a.result->'maximum'),p.public_id,b.curriculum_version
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
  UNION ALL
  SELECT 'lab',a.id,l.locale,a.specification->>'title',s.sealed_at,analytics.safe_u32(a.result->'score'),
   analytics.safe_u32(a.result->'maximum'),p.public_id,l.curriculum_version
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id JOIN catalog.program p ON p.program_id=l.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
 ),valid AS (
  SELECT * FROM events WHERE happened>=cutoff AND happened<=as_of
   AND earned IS NOT NULL AND possible IS NOT NULL AND possible>0 AND earned<=possible
   AND (filter_program IS NULL OR (program=filter_program AND version=filter_version))
  ORDER BY happened DESC,kind,id LIMIT 8
 )
 SELECT coalesce(jsonb_agg(jsonb_build_object('kind',kind,'id',id,'locale',locale,'title',title,
  'date',to_char(happened AT TIME ZONE 'UTC','YYYY-MM-DD'),'earned',earned,'possible',possible)
  ORDER BY happened DESC,kind,id),'[]'::jsonb) INTO recent FROM valid;

 WITH events AS (
  SELECT 'practice'::text kind,jsonb_build_array(a.program_id,a.curriculum_version,a.objective_id,a.item_id,a.revision,a.locale,i.policy)::text group_key,
   a.id,r.responded_at happened,a.locale,i.stem title,a.objective_id objective,NULL::text detail,NULL::integer ordinal,
   analytics.safe_u32(r.result->'score')<analytics.safe_u32(r.result->'maximum') missed,
   p.public_id program,a.curriculum_version version
  FROM assessment.attempt a JOIN assessment.response r ON r.attempt_id=a.id
  JOIN assessment.item_version i USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
  JOIN catalog.program p ON p.program_id=a.program_id
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner
   AND analytics.safe_u32(r.result->'score') IS NOT NULL AND analytics.safe_u32(r.result->'maximum') IS NOT NULL
   AND analytics.safe_u32(r.result->'maximum')>0
   AND analytics.safe_u32(r.result->'score')<=analytics.safe_u32(r.result->'maximum')
  UNION ALL
  SELECT 'exam',jsonb_build_array(b.program_id,b.curriculum_version,s.item_uuid,s.prompt_revision,a.locale,a.scoring_policy,a.access_profile)::text,
   a.id,a.submitted_at,a.locale,s.stem,v.objective_id,NULL::text,s.ordinal,
   analytics.safe_u32(item.value->'earned')<1,p.public_id,b.curriculum_version
  FROM examination.attempt a JOIN examination.blueprint b ON b.id=a.blueprint_id
  JOIN catalog.program p ON p.program_id=b.program_id JOIN examination.attempt_item s ON s.attempt_id=a.id
  JOIN assessment.item_version v ON v.item_uuid=s.item_uuid
  CROSS JOIN LATERAL(SELECT value FROM jsonb_array_elements(
   CASE WHEN jsonb_typeof(a.result->'items')='array' THEN a.result->'items' ELSE '[]'::jsonb END
  ) raw(value) WHERE analytics.safe_u32(value->'ordinal')=s.ordinal LIMIT 1) item
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='submitted'
   AND jsonb_typeof(item.value->'selected')='string'
   AND analytics.safe_u32(item.value->'earned') IS NOT NULL AND analytics.safe_u32(item.value->'earned')<=1
  UNION ALL
  SELECT 'lab',jsonb_build_array(l.program_id,l.curriculum_version,l.objective_id,a.scenario_id,
    s.evidence->>'fingerprint',a.result->>'evaluator',criterion.ordinality,
    criterion.value->>'path',analytics.safe_u32(criterion.value->'possible'))::text,
   a.id,s.sealed_at,l.locale,a.specification->>'title',l.objective_id,criterion.value->>'path',criterion.ordinality::integer,
   analytics.safe_u32(criterion.value->'earned')<analytics.safe_u32(criterion.value->'possible'),p.public_id,l.curriculum_version
  FROM simulation.attempt a JOIN simulation.submission s ON s.attempt_id=a.id
  JOIN content.lesson l ON l.edition_id=a.edition_id JOIN catalog.program p ON p.program_id=l.program_id
  CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(a.result->'criteria')='array' THEN a.result->'criteria' ELSE '[]' END)
   WITH ORDINALITY criterion(value,ordinality)
  WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.state='completed'
   AND jsonb_typeof(criterion.value->'path')='string'
   AND octet_length(criterion.value->>'path') BETWEEN 1 AND 1024
   AND criterion.value->>'path'=btrim(criterion.value->>'path')
   AND jsonb_typeof(s.evidence->'fingerprint')='string' AND s.evidence->>'fingerprint'~'^[0-9a-f]{64}$'
   AND jsonb_typeof(a.result->'evaluator')='string' AND length(a.result->>'evaluator') BETWEEN 1 AND 128
   AND analytics.safe_u32(criterion.value->'earned') IS NOT NULL
   AND analytics.safe_u32(criterion.value->'possible') IS NOT NULL
   AND analytics.safe_u32(criterion.value->'possible')>0
   AND analytics.safe_u32(criterion.value->'earned')<=analytics.safe_u32(criterion.value->'possible')
 ),filtered AS (
  SELECT * FROM events WHERE missed IS NOT NULL AND happened>=cutoff AND happened<=as_of
   AND (filter_program IS NULL OR (program=filter_program AND version=filter_version))
 ),grouped AS (
  SELECT kind,group_key,count(*) attempts,count(*) FILTER(WHERE missed) misses,
   (array_agg(id ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] id,
   (array_agg(locale ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] locale,
   (array_agg(title ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] title,
   (array_agg(happened ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] happened,
   (array_agg(objective ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] objective,
   (array_agg(detail ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] detail,
   (array_agg(ordinal ORDER BY happened DESC,id DESC) FILTER(WHERE missed))[1] ordinal
  FROM filtered GROUP BY kind,group_key HAVING count(*) FILTER(WHERE missed)>=2
 ),limited AS (
  SELECT * FROM grouped ORDER BY misses DESC,attempts DESC,happened DESC,kind,group_key LIMIT 8
 )
 SELECT coalesce(jsonb_agg(jsonb_build_object('kind',kind,'id',id,'locale',locale,'title',title,
  'date',to_char(happened AT TIME ZONE 'UTC','YYYY-MM-DD'),'objective',objective,'detail',detail,
  'ordinal',ordinal,'misses',misses,'attempts',attempts)
  ORDER BY misses DESC,attempts DESC,happened DESC,kind,group_key),'[]'::jsonb) INTO recurring FROM limited;

 answer:=jsonb_build_object('scopes',scopes,'practice',practice,'exam',exam,'practical',practical,
  'recall',recall,'recent',recent,'recurring',recurring,'daily',daily,'objectives',objectives);
 RETURN answer;
END $f$;

REVOKE ALL ON FUNCTION analytics.evidence_trends_projection(
 uuid,uuid,uuid,text,timestamptz,integer) FROM PUBLIC;

COMMIT;

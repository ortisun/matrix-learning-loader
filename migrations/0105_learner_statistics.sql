BEGIN;

-- The graded events behind learner evidence, statistics and trends. A row
-- counts toward daily and program totals (practice, whole exams, labs) and/or
-- toward objective results (practice, exam items, labs with a valid practical
-- result). Events in [from_time, to_time] only.
CREATE FUNCTION analytics.graded_events(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,
 from_time timestamptz,to_time timestamptz
)
RETURNS TABLE(happened timestamptz,source_id uuid,internal_program text,program_id uuid,
 program_title text,version text,objective_id text,kind text,earned bigint,possible bigint,
 daily boolean,objective boolean)
LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp SET timezone='UTC' AS $f$
 WITH bounds AS (
  SELECT to_time AS upper_bound,from_time AS cutoff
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
 )
 SELECT happened,source_id,internal_program,program_id,program_title,version,objective_id,kind,earned,possible,true,true FROM practice_grade
 UNION ALL SELECT happened,source_id,internal_program,program_id,program_title,version,objective_id,kind,earned,possible,true,false FROM exam_grade
 UNION ALL SELECT happened,source_id,internal_program,program_id,program_title,version,objective_id,kind,earned,possible,false,true FROM exam_objective_evidence
 UNION ALL SELECT g.happened,g.source_id,g.internal_program,g.program_id,g.program_title,
  g.version,g.objective_id,g.kind,g.earned,g.possible,true,
  EXISTS(SELECT FROM practical_objective_evidence o WHERE o.source_id=g.source_id)
 FROM practical_grade g
$f$;

CREATE OR REPLACE FUNCTION analytics.evidence_trends_projection(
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
 ),graded AS MATERIALIZED (
  SELECT g.* FROM bounds b CROSS JOIN LATERAL analytics.graded_events(owner_tenant,owner_learner,
   filter_program,filter_version,b.cutoff,b.upper_bound) g
 ),daily_grade AS (
  SELECT happened,source_id,internal_program,program_id,program_title,version,objective_id,kind,earned,possible FROM graded WHERE daily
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
 ),objective_evidence AS (
  SELECT happened,source_id,internal_program,program_id,program_title,version,objective_id,kind,earned,possible FROM graded WHERE objective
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


-- Statistics of one program for the learner's statistics page: counts of the
-- period and the previous one, review maturity and the 14-day forecast,
-- highlights and notes, weekly study time and results, per-domain results and
-- mistakes by category. Graded results come from analytics.graded_events.
CREATE FUNCTION analytics.statistics_projection(
 owner_tenant uuid,owner_learner uuid,filter_program uuid,filter_version text,
 as_of timestamptz,window_days integer,requested_locale text
)
RETURNS jsonb LANGUAGE sql STABLE SECURITY INVOKER
SET search_path=pg_catalog,pg_temp SET timezone='UTC' AS $f$
 WITH program AS (
  SELECT p.program_id FROM catalog.program p WHERE p.public_id=filter_program
 ),bounds AS (
  SELECT as_of AS upper_bound,as_of-make_interval(days=>window_days) AS cutoff,
   as_of-make_interval(days=>2*window_days) AS previous_cutoff,
   greatest(4,ceil(window_days/7.0))::integer AS weeks
 ),graded AS MATERIALIZED (
  SELECT g.* FROM bounds b CROSS JOIN LATERAL analytics.graded_events(owner_tenant,owner_learner,
   filter_program,filter_version,
   least(b.previous_cutoff,b.upper_bound-make_interval(days=>7*b.weeks)),b.upper_bound) g
 ),tasks AS (
  -- A task is one practice answer, one exam item or one laboratory.
  SELECT g.*,g.happened>=b.cutoff AS current,
   g.happened>=b.previous_cutoff AND g.happened<b.cutoff AS previous
  FROM graded g CROSS JOIN bounds b WHERE g.objective AND g.possible>0
 ),task_summary AS (
  SELECT jsonb_build_object(
   'current',jsonb_build_object('solved',count(*) FILTER(WHERE current),
    'accuracy_bps',round(10000*avg(earned::numeric/possible) FILTER(WHERE current))),
   'previous',jsonb_build_object('solved',count(*) FILTER(WHERE previous),
    'accuracy_bps',round(10000*avg(earned::numeric/possible) FILTER(WHERE previous)))
  ) value FROM tasks
 ),exams AS (
  SELECT jsonb_build_object(
   'theory',(SELECT count(*) FROM graded g CROSS JOIN bounds b
    WHERE g.kind='exam' AND g.daily AND g.happened>=b.cutoff),
   'practical',(SELECT count(*) FROM simulation.attempt a JOIN content.lesson l ON l.edition_id=a.edition_id
    JOIN program p ON p.program_id=l.program_id CROSS JOIN bounds b
    WHERE a.tenant_id=owner_tenant AND a.learner_id=owner_learner AND a.practical_blueprint_id IS NOT NULL
     AND l.curriculum_version=filter_version AND a.state='completed' AND a.created_at>=b.cutoff)
  ) value
 ),cards AS (
  SELECT c.id FROM memory.card c LEFT JOIN content.lesson l ON l.edition_id=c.edition_id
  LEFT JOIN workspace.mistake_entry e ON e.entry_id=c.mistake_entry_id
  JOIN program p ON p.program_id=coalesce(l.program_id,e.program_id)
  WHERE c.tenant_id=owner_tenant AND c.learner_id=owner_learner
   AND coalesce(l.curriculum_version,e.curriculum_version)=filter_version
 ),latest AS (
  SELECT c.id,r.interval_days,coalesce(r.due_at,card.created_at) due_at
  FROM cards c JOIN memory.card card ON card.id=c.id LEFT JOIN LATERAL(
   SELECT review.interval_days,review.due_at FROM memory.review review
   WHERE review.card_id=c.id ORDER BY review.sequence DESC LIMIT 1
  ) r ON true
 ),review_summary AS (
  SELECT jsonb_build_object(
   'reviews',(SELECT count(*) FROM memory.review r JOIN cards c ON c.id=r.card_id CROSS JOIN bounds b
    WHERE r.reviewed_at>=b.cutoff AND r.reviewed_at<=b.upper_bound),
   'again',(SELECT count(*) FROM memory.review r JOIN cards c ON c.id=r.card_id CROSS JOIN bounds b
    WHERE r.reviewed_at>=b.cutoff AND r.reviewed_at<=b.upper_bound AND r.rating=1),
   'mature',(SELECT count(*) FROM latest WHERE interval_days>=21),
   'average_interval_tenths',(SELECT round(10*avg(interval_days)) FROM latest WHERE interval_days IS NOT NULL),
   'forecast',(SELECT jsonb_agg((SELECT count(*) FROM latest l
      WHERE (l.due_at AT TIME ZONE 'UTC')::date<=(b.upper_bound AT TIME ZONE 'UTC')::date+day
       AND (day=0 OR (l.due_at AT TIME ZONE 'UTC')::date=(b.upper_bound AT TIME ZONE 'UTC')::date+day))
     ORDER BY day)
    FROM bounds b CROSS JOIN generate_series(0,13) day)
  ) value
 ),writing AS (
  SELECT jsonb_build_object(
   'highlights',count(*),'highlight_cards',count(*) FILTER(WHERE h.card_id IS NOT NULL),
   'notes',(SELECT count(*) FROM workspace.note n JOIN content.lesson l ON l.edition_id=n.edition_id
    JOIN program p ON p.program_id=l.program_id
    WHERE n.tenant_id=owner_tenant AND n.author_id=owner_learner AND l.curriculum_version=filter_version)
  ) value
  FROM workspace.highlight h JOIN content.lesson l ON l.edition_id=h.edition_id
  JOIN program p ON p.program_id=l.program_id
  WHERE h.tenant_id=owner_tenant AND h.learner_id=owner_learner AND l.curriculum_version=filter_version
 ),week_starts AS (
  SELECT (date_trunc('week',b.upper_bound) - make_interval(days=>7*n))::date week
  FROM bounds b CROSS JOIN generate_series(0,(SELECT weeks FROM bounds)-1) n
 ),weekly AS (
  SELECT coalesce(jsonb_agg(jsonb_build_object('week',to_char(w.week,'YYYY-MM-DD'),
   'seconds',(SELECT coalesce(sum(t.seconds),0) FROM workspace.study_time t JOIN program p ON p.program_id=t.program_id
    WHERE t.tenant_id=owner_tenant AND t.learner_id=owner_learner AND t.curriculum_version=filter_version
     AND t.study_day>=w.week AND t.study_day<w.week+7),
   'tasks',(SELECT count(*) FROM tasks k WHERE (k.happened AT TIME ZONE 'UTC')::date>=w.week
     AND (k.happened AT TIME ZONE 'UTC')::date<w.week+7),
   'accuracy_bps',(SELECT round(10000*avg(k.earned::numeric/k.possible)) FROM tasks k
     WHERE (k.happened AT TIME ZONE 'UTC')::date>=w.week AND (k.happened AT TIME ZONE 'UTC')::date<w.week+7)
  ) ORDER BY w.week),'[]'::jsonb) value FROM week_starts w
 ),domains AS (
  SELECT d->>'id' domain_id,coalesce(d->'title'->>requested_locale,d->'title'->>'en-US',d->>'id') title,
   analytics.safe_u32(d->'source_weight') weight,ordinality
  FROM curriculum.inventory i JOIN program p ON p.program_id=i.program_id
  CROSS JOIN LATERAL jsonb_array_elements(i.document->'domains') WITH ORDINALITY AS domain(d,ordinality)
  WHERE i.version=filter_version
 ),domain_tasks AS (
  SELECT o.domain_id,k.* FROM tasks k JOIN program p ON p.program_id=k.internal_program
  JOIN curriculum.objective o ON o.program_id=k.internal_program AND o.version=k.version
   AND o.objective_id=k.objective_id
 ),domain_rows AS (
  SELECT coalesce(jsonb_agg(jsonb_build_object('domain',d.domain_id,'title',d.title,'weight',d.weight,
   'tasks',(SELECT count(*) FROM domain_tasks t WHERE t.domain_id=d.domain_id AND t.current),
   'accuracy_bps',(SELECT round(10000*avg(t.earned::numeric/t.possible)) FROM domain_tasks t
    WHERE t.domain_id=d.domain_id AND t.current),
   'weeks',(SELECT jsonb_agg((SELECT round(10000*avg(t.earned::numeric/t.possible)) FROM domain_tasks t
      WHERE t.domain_id=d.domain_id AND (t.happened AT TIME ZONE 'UTC')::date>=w.week
       AND (t.happened AT TIME ZONE 'UTC')::date<w.week+7) ORDER BY w.week) FROM week_starts w)
  ) ORDER BY d.ordinality),'[]'::jsonb) value FROM domains d
 ),mistakes AS (
  SELECT coalesce(jsonb_agg(jsonb_build_object('category',m.category,'count',m.total)
   ORDER BY m.total DESC,m.category),'[]'::jsonb) value
  FROM (SELECT e.category,count(*) total FROM workspace.mistake_entry e JOIN program p ON p.program_id=e.program_id
   CROSS JOIN bounds b
   WHERE e.tenant_id=owner_tenant AND e.learner_id=owner_learner AND e.curriculum_version=filter_version
    AND e.saved_at>=b.cutoff GROUP BY e.category) m
 )
 SELECT jsonb_build_object('window_days',window_days,'tasks',task_summary.value,'exams',exams.value,
  'reviews',review_summary.value,'writing',writing.value,'weeks',weekly.value,
  'domains',domain_rows.value,'mistakes',mistakes.value)
 FROM task_summary CROSS JOIN exams CROSS JOIN review_summary CROSS JOIN writing
 CROSS JOIN weekly CROSS JOIN domain_rows CROSS JOIN mistakes
$f$;

CREATE FUNCTION analytics.learner_statistics(
 session_token text,filter_program uuid,filter_version text,window_days integer,requested_locale text
)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $f$
DECLARE auth record;answer jsonb;
BEGIN
 SELECT * INTO STRICT auth FROM workspace.mistake_authority(session_token,false);
 IF auth.status<>'authorized' THEN
  RAISE EXCEPTION 'learner statistics access is not authorized' USING ERRCODE='42501';
 END IF;
 IF window_days IS NULL OR window_days NOT IN (7,30,90)
  OR filter_program IS NULL OR filter_version IS NULL OR length(btrim(filter_version))<1
  OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RAISE EXCEPTION 'invalid learner statistics filter' USING ERRCODE='22023';
 END IF;
 answer:=analytics.statistics_projection(auth.tenant_id,auth.learner_id,filter_program,
  filter_version,clock_timestamp(),window_days,requested_locale);
 IF auth.expires_at<=clock_timestamp() OR NOT EXISTS(SELECT FROM identity.session s
  WHERE s.token_hash=public.digest(session_token,'sha256') AND s.tenant_id=auth.tenant_id
   AND s.user_id=auth.learner_id AND s.expires_at>clock_timestamp() AND s.revoked_at IS NULL) THEN
  RAISE EXCEPTION 'learner statistics access is not authorized' USING ERRCODE='42501';
 END IF;
 RETURN answer;
END $f$;

REVOKE ALL ON FUNCTION
 analytics.graded_events(uuid,uuid,uuid,text,timestamptz,timestamptz),
 analytics.statistics_projection(uuid,uuid,uuid,text,timestamptz,integer,text),
 analytics.learner_statistics(text,uuid,text,integer,text)
FROM PUBLIC;

COMMIT;

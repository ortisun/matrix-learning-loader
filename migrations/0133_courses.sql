BEGIN;

-- Courses (ADR 0035). A course is a listed program: its curriculum modules in
-- inventory order, each with the published lessons of the locale ordered by
-- objective, and the exam it prepares for, when there is one. A valid session
-- adds the learner's own enrolment (workspace.learner_track) and completed
-- lessons. Without one, or during a strict exam, the answer is the public
-- catalog and carries no learner data.
CREATE FUNCTION workspace.courses(session_token text,requested_locale text,requested_program uuid DEFAULT NULL)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; learner_tenant uuid; learner uuid; answer jsonb;
BEGIN
 IF requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status','unavailable');
 END IF;
 IF session_token IS NOT NULL THEN
  SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
  IF authority.status='authorized' THEN
   learner_tenant:=authority.tenant_id; learner:=authority.learner_id;
  END IF;
 END IF;
 WITH course AS (
  SELECT listed.program_id,listed.public_id,listed.name,chosen.version,chosen.document,
   enrolment.track_id,enrolment.exam_date,enrolment.weekly_hours
  FROM catalog.public_program AS listed
  LEFT JOIN LATERAL (
   SELECT track.track_id,track.curriculum_version,track.exam_date,track.weekly_hours
   FROM workspace.learner_track AS track
   WHERE (track.tenant_id,track.learner_id)=(learner_tenant,learner)
    AND track.program_id=listed.program_id AND track.archived_at IS NULL
   ORDER BY track.created_at DESC LIMIT 1
  ) AS enrolment ON true
  LEFT JOIN LATERAL (
   SELECT inventory.version,inventory.document FROM curriculum.inventory AS inventory
   WHERE inventory.program_id=listed.program_id
   ORDER BY (inventory.version IS NOT DISTINCT FROM enrolment.curriculum_version) DESC,
    EXISTS(SELECT FROM content.published_lesson AS lesson WHERE lesson.program_id=inventory.program_id
     AND lesson.curriculum_version=inventory.version AND lesson.locale=requested_locale) DESC,
    inventory.imported_at DESC,inventory.version DESC
   LIMIT 1
  ) AS chosen ON true
  WHERE requested_program IS NULL OR listed.public_id=requested_program
 ),module AS (
  SELECT course.program_id,course.version,domains.position,domains.entry,
   coalesce(nullif(btrim(domains.entry->'title'->>requested_locale),''),
    nullif(btrim(domains.entry->'title'->>'en-US'),'')) AS title
  FROM course
  CROSS JOIN LATERAL jsonb_array_elements(course.document->'domains')
   WITH ORDINALITY AS domains(entry,position)
 ),lesson AS (
  SELECT module.program_id,module.position AS module_position,published.edition_id,published.lesson_id,published.title,
   done.lesson_id IS NOT NULL AS completed,
   objectives.position AS objective_position
  FROM module
  CROSS JOIN LATERAL jsonb_array_elements(module.entry->'objectives')
   WITH ORDINALITY AS objectives(entry,position)
  JOIN content.published_lesson AS published
   ON published.program_id=module.program_id AND published.curriculum_version=module.version
    AND published.objective_id=objectives.entry->>'id' AND published.locale=requested_locale
  LEFT JOIN workspace.lesson_completion AS done
   ON (done.tenant_id,done.learner_id)=(learner_tenant,learner)
    AND done.program_id=published.program_id AND done.curriculum_version=published.curriculum_version
    AND done.lesson_id=published.lesson_id
 ),outline AS (
  SELECT module.program_id,jsonb_agg(jsonb_build_object(
    'id',module.entry->>'id','position',module.position,'title',module.title,
    'weight',CASE WHEN jsonb_typeof(module.entry->'source_weight')='number'
     THEN (module.entry->>'source_weight')::numeric END,
    'lessons',listed.lessons) ORDER BY module.position) AS modules
  FROM module
  JOIN (
   SELECT lesson.program_id,lesson.module_position,jsonb_agg(jsonb_build_object(
     'edition',lesson.edition_id,'lesson',lesson.lesson_id,'title',lesson.title,'completed',lesson.completed)
     ORDER BY lesson.objective_position,lesson.lesson_id) AS lessons
   FROM lesson GROUP BY lesson.program_id,lesson.module_position
  ) AS listed ON listed.program_id=module.program_id AND listed.module_position=module.position
  GROUP BY module.program_id
 )
 SELECT jsonb_build_object('status','ok','signed_in',learner IS NOT NULL,
  'courses',coalesce(jsonb_agg(jsonb_build_object(
   'program',course.public_id,'key',course.program_id,'title',course.name,'version',course.version,
   'exam',coalesce(course.document->'exam','{}'::jsonb),
   'enrolment',CASE WHEN course.track_id IS NOT NULL THEN jsonb_build_object(
     'track',course.track_id,'exam_date',course.exam_date,
     'days_left',course.exam_date-current_date,'weekly_hours',course.weekly_hours) END,
   'modules',coalesce(outline.modules,'[]'::jsonb)
  ) ORDER BY course.name,course.program_id),'[]'::jsonb))
 INTO answer
 FROM course LEFT JOIN outline ON outline.program_id=course.program_id;
 RETURN answer;
END
$function$;

REVOKE ALL ON FUNCTION workspace.courses(text,text,uuid) FROM PUBLIC;

COMMIT;

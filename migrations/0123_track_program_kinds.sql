BEGIN;

-- The programs a new track can follow carry the kind the track would get
-- (workspace.save_track: true/false exams are public-service exams), so the
-- Trilhas form offers certifications and concursos separately.
CREATE OR REPLACE FUNCTION workspace.learner_tracks(session_token text,requested_locale text)
RETURNS jsonb LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; answer jsonb;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,false);
 IF authority.status<>'authorized' OR requested_locale NOT IN ('en-US','pt-BR') THEN
  RETURN jsonb_build_object('status',CASE WHEN authority.status='restricted'
   THEN 'restricted' ELSE 'unavailable' END);
 END IF;
 WITH tracks AS (
  SELECT track.*,program.public_id,program.name,inventory.document
  FROM workspace.learner_track AS track
  JOIN catalog.program AS program ON program.program_id=track.program_id
  JOIN curriculum.inventory AS inventory
   ON inventory.program_id=track.program_id AND inventory.version=track.curriculum_version
  WHERE (track.tenant_id,track.learner_id)=(authority.tenant_id,authority.learner_id)
   AND track.archived_at IS NULL
 ),objectives AS (
  SELECT track.track_id,objective->>'id' AS objective_id,
   (domain_position*1000+objective_position) AS position
  FROM tracks AS track
  CROSS JOIN LATERAL jsonb_array_elements(track.document->'domains')
   WITH ORDINALITY AS domains(domain,domain_position)
  CROSS JOIN LATERAL jsonb_array_elements(domains.domain->'objectives')
   WITH ORDINALITY AS objectives(objective,objective_position)
 ),lessons AS (
  SELECT track.track_id,lesson.edition_id,lesson.lesson_id,lesson.title,objective.position,
   EXISTS(SELECT FROM workspace.lesson_completion AS done
    WHERE (done.tenant_id,done.learner_id)=(authority.tenant_id,authority.learner_id)
     AND done.program_id=track.program_id AND done.curriculum_version=track.curriculum_version
     AND done.lesson_id=lesson.lesson_id) AS completed
  FROM tracks AS track
  JOIN content.published_lesson AS lesson
   ON lesson.program_id=track.program_id AND lesson.curriculum_version=track.curriculum_version
    AND lesson.locale=requested_locale
  LEFT JOIN objectives AS objective
   ON objective.track_id=track.track_id AND objective.objective_id=lesson.objective_id
 )
 SELECT jsonb_build_object('status','ok','tracks',coalesce(jsonb_agg(jsonb_build_object(
  'track',track.track_id,'kind',track.kind,'program',track.public_id,'title',track.name,
  'version',track.curriculum_version,'exam_date',track.exam_date,
  'days_left',track.exam_date-current_date,'weekly_hours',track.weekly_hours,
  'exam',coalesce(track.document->'exam','{}'::jsonb),
  'focus',EXISTS(SELECT FROM study_planner.preference AS plan
   WHERE (plan.tenant_id,plan.learner_id)=(authority.tenant_id,authority.learner_id)
    AND plan.program_id=track.program_id AND plan.curriculum_version=track.curriculum_version),
  'lessons',(SELECT count(*) FROM lessons WHERE lessons.track_id=track.track_id),
  'completed',(SELECT count(*) FROM lessons WHERE lessons.track_id=track.track_id AND completed),
  'next',(SELECT jsonb_build_object('edition',lessons.edition_id,'title',lessons.title)
   FROM lessons WHERE lessons.track_id=track.track_id AND NOT completed
   ORDER BY lessons.position NULLS LAST,lessons.lesson_id LIMIT 1)
 ) ORDER BY track.exam_date NULLS LAST,track.created_at),'[]'::jsonb),
  'programs',(SELECT coalesce(jsonb_agg(jsonb_build_object('program',listed.public_id,
    'title',listed.name,'version',inventory.version,
    'kind',CASE WHEN inventory.document->'exam'->>'format'='true-false' THEN 'concurso'
     ELSE 'certification' END) ORDER BY listed.name,inventory.version DESC),'[]'::jsonb)
   FROM catalog.public_program AS listed
   JOIN curriculum.inventory AS inventory ON inventory.program_id=listed.program_id))
 INTO answer FROM tracks AS track;
 RETURN answer;
END
$function$;

REVOKE ALL ON FUNCTION workspace.learner_tracks(text,text) FROM PUBLIC;

COMMIT;

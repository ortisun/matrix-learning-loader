BEGIN;

-- The order a package declares decides the whole course (ADR 0035). A module
-- takes the place of its first listed lesson, and inside it the lessons follow
-- the list. The curriculum's own order, which is that of the exam outline,
-- serves the lessons and modules the list leaves out, and they come last.
CREATE OR REPLACE FUNCTION workspace.courses(session_token text,requested_locale text,requested_program uuid DEFAULT NULL)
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
   objectives.position AS objective_position,published.reading_position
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
 ),listed AS (
  SELECT lesson.program_id,lesson.module_position,
   row_number() OVER (PARTITION BY lesson.program_id
    ORDER BY min(lesson.reading_position) NULLS LAST,lesson.module_position) AS place,
   jsonb_agg(jsonb_build_object(
    'edition',lesson.edition_id,'lesson',lesson.lesson_id,'title',lesson.title,'completed',lesson.completed)
    ORDER BY lesson.reading_position NULLS LAST,lesson.objective_position,lesson.lesson_id) AS lessons
  FROM lesson GROUP BY lesson.program_id,lesson.module_position
 ),outline AS (
  SELECT module.program_id,jsonb_agg(jsonb_build_object(
    'id',module.entry->>'id','position',listed.place,'title',module.title,
    'weight',CASE WHEN jsonb_typeof(module.entry->'source_weight')='number'
     THEN (module.entry->>'source_weight')::numeric END,
    'lessons',listed.lessons) ORDER BY listed.place) AS modules
  FROM module
  JOIN listed ON listed.program_id=module.program_id AND listed.module_position=module.position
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

CREATE OR REPLACE FUNCTION workspace.lesson_outline(session_token text, requested_edition uuid)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal record; here record; outline jsonb;
BEGIN
    SELECT session.tenant_id, session.user_id INTO principal FROM identity.session AS session
    WHERE session_token ~ '^[0-9a-f]{64}$' AND session.token_hash=public.digest(session_token,'sha256')
      AND session.revoked_at IS NULL AND session.expires_at>clock_timestamp();
    IF NOT FOUND THEN RETURN NULL; END IF;
    SELECT edition.program_id, edition.curriculum_version, edition.lesson_id, edition.locale,
           program.public_id, program.name
    INTO here
    FROM content.approved_edition AS edition
    JOIN catalog.public_program AS program USING (program_id)
    WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN NULL; END IF;

    WITH module AS (
        SELECT entry->>'id' AS domain_id, position AS domain_position,
               coalesce(nullif(btrim(entry->'title'->>here.locale), ''),
                        nullif(btrim(entry->'title'->>'en-US'), '')) AS title,
               CASE WHEN jsonb_typeof(entry->'source_weight')='number'
                    THEN (entry->>'source_weight')::numeric END AS weight,
               entry->'objectives' AS objectives
        FROM curriculum.inventory AS inventory
        CROSS JOIN LATERAL jsonb_array_elements(inventory.document->'domains') WITH ORDINALITY AS d(entry, position)
        WHERE inventory.program_id=here.program_id AND inventory.version=here.curriculum_version
    ), objective AS (
        SELECT module.domain_id, module.domain_position, item->>'id' AS objective_id,
               position AS objective_position
        FROM module
        CROSS JOIN LATERAL jsonb_array_elements(module.objectives) WITH ORDINALITY AS o(item, position)
    ), studied AS (
        SELECT spent.lesson_id, sum(spent.seconds)::bigint AS seconds
        FROM workspace.study_time AS spent
        WHERE (spent.tenant_id, spent.learner_id)=(principal.tenant_id, principal.user_id)
          AND spent.program_id=here.program_id AND spent.curriculum_version=here.curriculum_version
        GROUP BY spent.lesson_id
    ), lesson AS (
        SELECT objective.domain_id, objective.domain_position,
               published.edition_id, published.lesson_id, published.title, published.reading_position,
               coalesce(studied.seconds, 0) AS seconds,
               row_number() OVER (PARTITION BY objective.domain_id
                   ORDER BY published.reading_position NULLS LAST, objective.objective_position,
                            published.lesson_id) AS ordinal
        FROM content.published_lesson AS published
        JOIN objective ON objective.objective_id=published.objective_id
        LEFT JOIN studied ON studied.lesson_id=published.lesson_id
        WHERE published.program_id=here.program_id
          AND published.curriculum_version=here.curriculum_version
          AND published.locale=here.locale
    ), listed AS (
        SELECT lesson.domain_id,
               row_number() OVER (ORDER BY min(lesson.reading_position) NULLS LAST,
                                           lesson.domain_position) AS place,
               jsonb_agg(jsonb_build_object(
                   'edition', lesson.edition_id::text,
                   'lesson', lesson.lesson_id,
                   'title', lesson.title,
                   'seconds', lesson.seconds) ORDER BY lesson.ordinal) AS lessons
        FROM lesson GROUP BY lesson.domain_id, lesson.domain_position
    )
    SELECT jsonb_build_object(
        'program', here.public_id::text,
        'program_name', here.name,
        'version', here.curriculum_version,
        'lesson', here.lesson_id,
        'modules', coalesce(jsonb_agg(jsonb_build_object(
            'id', module.domain_id,
            'position', listed.place,
            'title', module.title,
            'weight', module.weight,
            'lessons', listed.lessons
        ) ORDER BY listed.place), '[]'::jsonb)
    ) INTO outline
    FROM module JOIN listed USING (domain_id);
    RETURN outline;
END
$function$;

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
  SELECT track.track_id,objective->>'id' AS objective_id,domain_position,objective_position
  FROM tracks AS track
  CROSS JOIN LATERAL jsonb_array_elements(track.document->'domains')
   WITH ORDINALITY AS domains(domain,domain_position)
  CROSS JOIN LATERAL jsonb_array_elements(domains.domain->'objectives')
   WITH ORDINALITY AS objectives(objective,objective_position)
 ),lessons AS (
  SELECT track.track_id,lesson.edition_id,lesson.lesson_id,lesson.title,
   objective.domain_position,objective.objective_position,lesson.reading_position,
   min(lesson.reading_position) OVER (PARTITION BY track.track_id,objective.domain_position) AS module_place,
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
   ORDER BY lessons.module_place NULLS LAST,lessons.domain_position NULLS LAST,
    lessons.reading_position NULLS LAST,lessons.objective_position,lessons.lesson_id LIMIT 1)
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

COMMIT;

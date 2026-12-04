BEGIN;

-- ADR 0020: a learner's explicit goals. Each active track names one program
-- and curriculum version, an optional exam date and weekly hours.
CREATE TABLE workspace.learner_track (
 track_id uuid PRIMARY KEY,
 tenant_id uuid NOT NULL,
 learner_id uuid NOT NULL,
 kind text NOT NULL CHECK(kind IN ('certification')),
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 exam_date date,
 weekly_hours smallint CHECK(weekly_hours BETWEEN 1 AND 80),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 archived_at timestamptz,
 FOREIGN KEY(tenant_id,learner_id) REFERENCES identity.membership(tenant_id,user_id) ON DELETE CASCADE,
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version)
);
CREATE UNIQUE INDEX learner_track_active
 ON workspace.learner_track(tenant_id,learner_id,program_id,curriculum_version)
 WHERE archived_at IS NULL;
REVOKE ALL ON workspace.learner_track FROM PUBLIC;

-- Create the track of a listed program, or update the active one. The
-- request id makes a repeated form submission harmless.
CREATE FUNCTION workspace.save_track(
 session_token text,request_id uuid,program_uuid uuid,requested_version text,
 requested_exam_date date,requested_weekly_hours integer
)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; program text; existing workspace.learner_track%ROWTYPE;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 IF request_id IS NULL OR program_uuid IS NULL OR requested_version IS NULL
  OR (requested_weekly_hours IS NOT NULL AND requested_weekly_hours NOT BETWEEN 1 AND 80)
  OR (requested_exam_date IS NOT NULL
      AND requested_exam_date NOT BETWEEN current_date-1 AND current_date+3650) THEN
  RETURN 'invalid';
 END IF;
 SELECT listed.program_id INTO program FROM catalog.public_program AS listed
 WHERE listed.public_id=program_uuid;
 IF program IS NULL OR NOT EXISTS(SELECT FROM curriculum.inventory AS inventory
  WHERE inventory.program_id=program AND inventory.version=requested_version) THEN
  RETURN 'not_found';
 END IF;
 IF EXISTS(SELECT FROM workspace.learner_track AS track WHERE track.track_id=request_id
  AND (track.tenant_id,track.learner_id)<>(authority.tenant_id,authority.learner_id)) THEN
  RETURN 'conflict';
 END IF;
 SELECT * INTO existing FROM workspace.learner_track AS track
 WHERE (track.tenant_id,track.learner_id)=(authority.tenant_id,authority.learner_id)
  AND track.program_id=program AND track.curriculum_version=requested_version
  AND track.archived_at IS NULL
 FOR UPDATE;
 IF FOUND THEN
  IF existing.exam_date IS NOT DISTINCT FROM requested_exam_date
   AND existing.weekly_hours IS NOT DISTINCT FROM requested_weekly_hours::smallint THEN
   RETURN 'replayed';
  END IF;
  UPDATE workspace.learner_track SET exam_date=requested_exam_date,
   weekly_hours=requested_weekly_hours,updated_at=clock_timestamp()
  WHERE track_id=existing.track_id;
  RETURN 'updated';
 END IF;
 INSERT INTO workspace.learner_track(track_id,tenant_id,learner_id,kind,program_id,
  curriculum_version,exam_date,weekly_hours)
 VALUES(request_id,authority.tenant_id,authority.learner_id,'certification',program,
  requested_version,requested_exam_date,requested_weekly_hours)
 ON CONFLICT(track_id) DO NOTHING;
 RETURN 'created';
END
$function$;

CREATE FUNCTION workspace.archive_track(session_token text,requested_track uuid)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
 SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token,true);
 IF authority.status='restricted' THEN RETURN 'restricted'; END IF;
 IF authority.status<>'authorized' THEN RETURN 'unauthenticated'; END IF;
 UPDATE workspace.learner_track SET archived_at=coalesce(archived_at,clock_timestamp())
 WHERE track_id=requested_track AND (tenant_id,learner_id)=(authority.tenant_id,authority.learner_id);
 RETURN CASE WHEN FOUND THEN 'archived' ELSE 'not_found' END;
END
$function$;

-- The learner's active tracks with what the Trilhas page shows: the exam
-- facts of the inventory, lessons published and completed in the locale,
-- the next lesson in curriculum order and whether the track is the study
-- plan's focus. Readiness is evaluated by the server, as on the home page.
CREATE FUNCTION workspace.learner_tracks(session_token text,requested_locale text)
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
    'title',listed.name,'version',inventory.version) ORDER BY listed.name,inventory.version DESC),'[]'::jsonb)
   FROM catalog.public_program AS listed
   JOIN curriculum.inventory AS inventory ON inventory.program_id=listed.program_id))
 INTO answer FROM tracks AS track;
 RETURN answer;
END
$function$;

REVOKE ALL ON FUNCTION
 workspace.save_track(text,uuid,uuid,text,date,integer),
 workspace.archive_track(text,uuid),
 workspace.learner_tracks(text,text)
FROM PUBLIC;

COMMIT;

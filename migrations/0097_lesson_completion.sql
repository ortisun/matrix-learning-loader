BEGIN;

-- A learner's declaration that a lesson is done (ADR 0013). It covers every
-- revision and language of the lesson and can be undone. It is study
-- evidence, not competency: readiness and prerequisites do not read it.
CREATE TABLE workspace.lesson_completion (
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    lesson_id text NOT NULL,
    -- The edition on which the learner last marked the lesson.
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
    completed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id, learner_id, program_id, curriculum_version, lesson_id),
    FOREIGN KEY (tenant_id, learner_id) REFERENCES identity.membership(tenant_id, user_id) ON DELETE CASCADE
);

-- Mark (completed = true) or unmark a lesson. A strict examination blocks it.
CREATE FUNCTION workspace.set_lesson_completion(session_token text, requested_edition uuid, completed boolean)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; lesson record; stored timestamptz;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, true);
    IF authority.status<>'authorized' THEN
        RETURN jsonb_build_object('status', authority.status);
    END IF;
    IF completed IS NULL THEN RETURN jsonb_build_object('status','invalid'); END IF;
    SELECT edition.program_id, edition.curriculum_version, edition.lesson_id INTO lesson
    FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    IF completed THEN
        INSERT INTO workspace.lesson_completion AS mark
            (tenant_id, learner_id, program_id, curriculum_version, lesson_id, edition_id)
        VALUES (authority.tenant_id, authority.learner_id, lesson.program_id, lesson.curriculum_version,
                lesson.lesson_id, requested_edition)
        ON CONFLICT (tenant_id, learner_id, program_id, curriculum_version, lesson_id)
        DO UPDATE SET edition_id=excluded.edition_id
        RETURNING mark.completed_at INTO stored;
    ELSE
        DELETE FROM workspace.lesson_completion AS mark
        WHERE (mark.tenant_id, mark.learner_id, mark.program_id, mark.curriculum_version, mark.lesson_id)
            =(authority.tenant_id, authority.learner_id, lesson.program_id, lesson.curriculum_version, lesson.lesson_id);
    END IF;
    RETURN jsonb_build_object('status','ok','completed',completed,'completed_at',stored);
END
$function$;

-- Every completed lesson of the learner, by public program id. Small enough to
-- read whole for the course outline and the home.
CREATE FUNCTION workspace.completed_lessons(session_token text)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE principal record;
BEGIN
    SELECT session.tenant_id, session.user_id INTO principal FROM identity.session AS session
    WHERE session_token ~ '^[0-9a-f]{64}$' AND session.token_hash=public.digest(session_token,'sha256')
      AND session.revoked_at IS NULL AND session.expires_at>clock_timestamp();
    IF NOT FOUND THEN RETURN NULL; END IF;
    RETURN coalesce((
        SELECT jsonb_agg(jsonb_build_object(
            'program', program.public_id::text, 'version', mark.curriculum_version,
            'lesson', mark.lesson_id, 'completed_at', mark.completed_at)
            ORDER BY mark.completed_at)
        FROM workspace.lesson_completion AS mark
        JOIN catalog.public_program AS program USING (program_id)
        WHERE (mark.tenant_id, mark.learner_id)=(principal.tenant_id, principal.user_id)), '[]'::jsonb);
END
$function$;

REVOKE ALL ON workspace.lesson_completion FROM PUBLIC;
REVOKE ALL ON FUNCTION workspace.set_lesson_completion(text,uuid,boolean),
    workspace.completed_lessons(text) FROM PUBLIC;

COMMIT;

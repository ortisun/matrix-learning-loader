BEGIN;

-- Learner highlights on lesson text. A highlight is anchored by a text quote
-- (the exact passage plus up to 64 characters of context on each side), so it
-- survives re-rendering and usually a new revision of the lesson. It belongs to
-- the lesson identity and locale, not to one edition.
CREATE TABLE workspace.highlight (
    highlight_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    learner_id uuid NOT NULL,
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    lesson_id text NOT NULL,
    objective_id text NOT NULL,
    locale text NOT NULL,
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id) ON DELETE CASCADE,
    quote text NOT NULL CHECK (length(quote) BETWEEN 1 AND 2000 AND quote=btrim(quote)),
    prefix text NOT NULL DEFAULT '' CHECK (length(prefix)<=64),
    suffix text NOT NULL DEFAULT '' CHECK (length(suffix)<=64),
    color text NOT NULL CHECK (color IN ('yellow','green','blue','pink')),
    note text CHECK (note IS NULL OR length(note) BETWEEN 1 AND 4000),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    review_count integer NOT NULL DEFAULT 0 CHECK (review_count>=0),
    last_reviewed_at timestamptz,
    FOREIGN KEY (tenant_id, learner_id) REFERENCES identity.membership(tenant_id, user_id) ON DELETE CASCADE
);
CREATE INDEX highlight_lesson
    ON workspace.highlight(tenant_id, learner_id, program_id, curriculum_version, lesson_id, locale);
CREATE INDEX highlight_recent ON workspace.highlight(tenant_id, learner_id, created_at DESC);

-- One JSON shape for every highlight the learner sees. The link points to the
-- newest approved edition of the lesson in the highlight's language.
CREATE FUNCTION workspace.highlight_json(mark workspace.highlight)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    SELECT jsonb_build_object(
        'id', mark.highlight_id, 'quote', mark.quote, 'prefix', mark.prefix, 'suffix', mark.suffix,
        'color', mark.color, 'note', mark.note,
        'created_at', to_char(mark.created_at AT TIME ZONE 'UTC','YYYY-MM-DD'),
        'review_count', mark.review_count,
        'objective', mark.objective_id,
        'edition', coalesce(latest.edition_id, mark.edition_id),
        'lesson_title', coalesce(latest.title, origin.title),
        'program', program.name,
        'program_id', program.public_id
    )
    FROM content.lesson AS origin
    LEFT JOIN content.published_lesson AS latest
        ON (latest.program_id, latest.curriculum_version, latest.lesson_id, latest.locale)
         = (mark.program_id, mark.curriculum_version, mark.lesson_id, mark.locale)
    LEFT JOIN catalog.public_program AS program ON program.program_id=mark.program_id
    WHERE origin.edition_id=mark.edition_id
$function$;

-- Highlight due for resurfacing: never reviewed, or reviewed longer ago than
-- 1, 2, 4 ... 128 days depending on how often it was reviewed.
CREATE FUNCTION workspace.highlight_due(mark workspace.highlight)
RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,pg_temp AS $function$
    SELECT mark.last_reviewed_at IS NULL
        OR mark.last_reviewed_at + make_interval(days => (2 ^ greatest(0, least(mark.review_count-1, 7)))::integer)
           <= clock_timestamp()
$function$;

CREATE FUNCTION workspace.clean_highlight_note(note text)
RETURNS text LANGUAGE sql IMMUTABLE SET search_path=pg_catalog,pg_temp AS $function$
    SELECT nullif(btrim(note), '')
$function$;

-- Create a highlight on an approved edition.
-- Returns {status: created|restricted|unauthenticated|not_found|invalid, highlight}.
CREATE FUNCTION workspace.save_highlight(
    session_token text, requested_edition uuid, passage text, before_text text, after_text text,
    requested_color text, requested_note text
)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; lesson record; made workspace.highlight;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, true);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    SELECT edition.* INTO lesson FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    passage:=btrim(passage);
    requested_note:=workspace.clean_highlight_note(requested_note);
    IF passage IS NULL OR length(passage) NOT BETWEEN 1 AND 2000
       OR length(coalesce(before_text,''))>64 OR length(coalesce(after_text,''))>64
       OR requested_color IS NULL OR requested_color NOT IN ('yellow','green','blue','pink')
       OR length(coalesce(requested_note,''))>4000 THEN
        RETURN jsonb_build_object('status','invalid');
    END IF;
    IF (SELECT count(*) FROM workspace.highlight AS mark
        WHERE (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id))>=5000 THEN
        RETURN jsonb_build_object('status','invalid');
    END IF;
    INSERT INTO workspace.highlight(tenant_id,learner_id,program_id,curriculum_version,lesson_id,objective_id,
        locale,edition_id,quote,prefix,suffix,color,note)
    VALUES(authority.tenant_id,authority.learner_id,lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
        lesson.objective_id,lesson.locale,lesson.edition_id,passage,coalesce(before_text,''),
        coalesce(after_text,''),requested_color,requested_note)
    RETURNING * INTO made;
    RETURN jsonb_build_object('status','created','highlight',workspace.highlight_json(made));
END
$function$;

-- Change colour and note (NULL colour keeps it), mark as reviewed, or remove.
-- Returns {status: updated|reviewed|removed|restricted|unauthenticated|not_found|invalid, highlight}.
CREATE FUNCTION workspace.change_highlight(
    session_token text, requested_highlight uuid, action text, requested_color text, requested_note text
)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; changed workspace.highlight;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, true);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    requested_note:=workspace.clean_highlight_note(requested_note);
    IF action='remove' THEN
        DELETE FROM workspace.highlight AS mark
        WHERE mark.highlight_id=requested_highlight
          AND (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id);
        RETURN jsonb_build_object('status', CASE WHEN FOUND THEN 'removed' ELSE 'not_found' END);
    ELSIF action='review' THEN
        UPDATE workspace.highlight AS mark
        SET review_count=mark.review_count+1, last_reviewed_at=clock_timestamp()
        WHERE mark.highlight_id=requested_highlight
          AND (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id)
        RETURNING * INTO changed;
    ELSIF action='update' THEN
        IF requested_color IS NOT NULL AND requested_color NOT IN ('yellow','green','blue','pink')
           OR length(coalesce(requested_note,''))>4000 THEN
            RETURN jsonb_build_object('status','invalid');
        END IF;
        UPDATE workspace.highlight AS mark
        SET color=coalesce(requested_color, mark.color), note=requested_note, updated_at=clock_timestamp()
        WHERE mark.highlight_id=requested_highlight
          AND (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id)
        RETURNING * INTO changed;
    ELSE
        RETURN jsonb_build_object('status','invalid');
    END IF;
    IF changed.highlight_id IS NULL THEN RETURN jsonb_build_object('status','not_found'); END IF;
    RETURN jsonb_build_object('status', CASE WHEN action='review' THEN 'reviewed' ELSE 'updated' END,
        'highlight', workspace.highlight_json(changed));
END
$function$;

-- Highlights of the lesson behind an edition, in that edition's language.
CREATE FUNCTION workspace.lesson_highlights(session_token text, requested_edition uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; lesson record;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, false);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    SELECT edition.* INTO lesson FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    RETURN jsonb_build_object('status','ok','highlights', coalesce((
        SELECT jsonb_agg(workspace.highlight_json(mark) ORDER BY mark.created_at)
        FROM workspace.highlight AS mark
        WHERE (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id)
          AND (mark.program_id, mark.curriculum_version, mark.lesson_id, mark.locale)
            = (lesson.program_id, lesson.curriculum_version, lesson.lesson_id, lesson.locale)
    ), '[]'::jsonb));
END
$function$;

-- Every highlight of the learner, newest first, optionally filtered by colour,
-- text, or only those due for review. Also returns the due count.
CREATE FUNCTION workspace.highlight_library(
    session_token text, requested_color text, search text, due_only boolean, row_limit integer
)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; pattern text;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, false);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    pattern:=CASE WHEN nullif(btrim(search),'') IS NULL THEN NULL
        ELSE '%'||replace(replace(replace(left(btrim(search),200),'\','\\'),'%','\%'),'_','\_')||'%' END;
    RETURN jsonb_build_object('status','ok',
        'total', (SELECT count(*) FROM workspace.highlight AS mark
            WHERE (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id)),
        'due', (SELECT count(*) FROM workspace.highlight AS mark
            WHERE (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id)
              AND workspace.highlight_due(mark)),
        'highlights', coalesce((
            SELECT jsonb_agg(workspace.highlight_json(picked) ORDER BY
                CASE WHEN due_only THEN picked.last_reviewed_at END ASC NULLS FIRST, picked.created_at DESC)
            FROM (
                SELECT mark.* FROM workspace.highlight AS mark
                WHERE (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id)
                  AND (requested_color IS NULL OR mark.color=requested_color)
                  AND (pattern IS NULL OR mark.quote ILIKE pattern OR mark.note ILIKE pattern)
                  AND (NOT coalesce(due_only,false) OR workspace.highlight_due(mark))
                ORDER BY CASE WHEN due_only THEN mark.last_reviewed_at END ASC NULLS FIRST, mark.created_at DESC
                LIMIT greatest(1, least(coalesce(row_limit,500), 1000))
            ) AS picked
        ), '[]'::jsonb));
END
$function$;

-- One highlight of the learner, for prefilling a flashcard.
CREATE FUNCTION workspace.read_highlight(session_token text, requested_highlight uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; found_mark workspace.highlight;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, false);
    IF authority.status<>'authorized' THEN RETURN NULL; END IF;
    SELECT * INTO found_mark FROM workspace.highlight AS mark
    WHERE mark.highlight_id=requested_highlight
      AND (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id);
    IF NOT FOUND THEN RETURN NULL; END IF;
    RETURN workspace.highlight_json(found_mark);
END
$function$;

REVOKE ALL ON workspace.highlight FROM PUBLIC;
REVOKE ALL ON FUNCTION workspace.highlight_json(workspace.highlight), workspace.highlight_due(workspace.highlight),
    workspace.clean_highlight_note(text),
    workspace.save_highlight(text,uuid,text,text,text,text,text),
    workspace.change_highlight(text,uuid,text,text,text),
    workspace.lesson_highlights(text,uuid),
    workspace.highlight_library(text,text,text,boolean,integer),
    workspace.read_highlight(text,uuid) FROM PUBLIC;

COMMIT;

BEGIN;

-- Course outline for a lesson page. Modules are the domains of the pinned
-- curriculum inventory, in inventory order; lessons are the published lessons
-- of the page's locale, ordered by their objective's position in the inventory
-- and then by lesson identifier. A domain may carry display titles per locale
-- in the inventory document ("title": {"en-US": ..., "pt-BR": ...}); without
-- one the interface derives a label from the domain identifier.
--
-- The learner's active study seconds per lesson come from workspace.study_time,
-- so the outline can show which lessons were started. It does not claim that a
-- lesson was completed.
CREATE FUNCTION workspace.lesson_outline(session_token text, requested_edition uuid)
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
        SELECT objective.domain_id, published.edition_id, published.lesson_id, published.title,
               coalesce(studied.seconds, 0) AS seconds,
               row_number() OVER (PARTITION BY objective.domain_id
                   ORDER BY objective.objective_position, published.lesson_id) AS ordinal
        FROM content.published_lesson AS published
        JOIN objective ON objective.objective_id=published.objective_id
        LEFT JOIN studied ON studied.lesson_id=published.lesson_id
        WHERE published.program_id=here.program_id
          AND published.curriculum_version=here.curriculum_version
          AND published.locale=here.locale
    )
    SELECT jsonb_build_object(
        'program', here.public_id::text,
        'program_name', here.name,
        'version', here.curriculum_version,
        'lesson', here.lesson_id,
        'modules', coalesce(jsonb_agg(jsonb_build_object(
            'id', module.domain_id,
            'position', module.domain_position,
            'title', module.title,
            'weight', module.weight,
            'lessons', (SELECT jsonb_agg(jsonb_build_object(
                    'edition', lesson.edition_id::text,
                    'lesson', lesson.lesson_id,
                    'title', lesson.title,
                    'seconds', lesson.seconds) ORDER BY lesson.ordinal)
                FROM lesson WHERE lesson.domain_id=module.domain_id)
        ) ORDER BY module.domain_position) FILTER (
            WHERE EXISTS (SELECT FROM lesson WHERE lesson.domain_id=module.domain_id)), '[]'::jsonb)
    ) INTO outline
    FROM module;
    RETURN outline;
END
$function$;

REVOKE ALL ON FUNCTION workspace.lesson_outline(text,uuid) FROM PUBLIC;

COMMIT;

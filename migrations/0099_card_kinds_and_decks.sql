BEGIN;

-- A card is either basic (recall the answer) or a command (type it during
-- review before revealing the answer). memory.schedule expands the card
-- columns of migration 0010, so readers take the kind from memory.card.
ALTER TABLE memory.card
    ADD COLUMN kind text NOT NULL DEFAULT 'basic' CHECK (kind IN ('basic','command'));

-- Decks group the learner's cards by the curriculum domain of the lesson they
-- came from; cards made from the error notebook (the only cards without a
-- lesson edition) form the "mistakes" deck.
-- Returns every deck with its due and total counts, and each card's deck key,
-- so the review page can filter its queue. Keys are "<public program id>:<domain id>".
CREATE FUNCTION memory.card_decks(session_token text, requested_locale text)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    IF requested_locale IS NULL OR requested_locale NOT IN ('en-US','pt-BR') THEN
        RETURN jsonb_build_object('status','invalid');
    END IF;
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, false);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    RETURN (
        WITH owned AS (
            SELECT card.id, card.edition_id, card.due_at<=clock_timestamp() AS due
            FROM memory.schedule AS card
            WHERE (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)
        ), placed AS (
            SELECT owned.id, owned.due,
                   CASE WHEN owned.edition_id IS NULL THEN 'mistakes'
                        ELSE program.public_id::text||':'||objective.domain_id END AS deck,
                   CASE WHEN owned.edition_id IS NULL THEN NULL ELSE lesson.program_id END AS program_id,
                   lesson.curriculum_version, objective.domain_id, program.name AS program_name
            FROM owned
            LEFT JOIN content.lesson AS lesson ON lesson.edition_id=owned.edition_id
            LEFT JOIN curriculum.objective AS objective
              ON (objective.program_id, objective.version, objective.objective_id)
               =(lesson.program_id, lesson.curriculum_version, lesson.objective_id)
            LEFT JOIN catalog.program AS program ON program.program_id=lesson.program_id
            WHERE owned.edition_id IS NULL OR objective.domain_id IS NOT NULL
        ), titled AS (
            SELECT placed.deck, placed.program_name, placed.domain_id,
                   (SELECT coalesce(nullif(btrim(entry->'title'->>requested_locale), ''),
                                    nullif(btrim(entry->'title'->>'en-US'), ''))
                    FROM curriculum.inventory AS inventory
                    CROSS JOIN LATERAL jsonb_array_elements(inventory.document->'domains') AS d(entry)
                    WHERE inventory.program_id=placed.program_id AND inventory.version=placed.curriculum_version
                      AND entry->>'id'=placed.domain_id) AS title,
                   count(*) FILTER (WHERE placed.due) AS due, count(*) AS total
            FROM placed
            GROUP BY placed.deck, placed.program_name, placed.domain_id, placed.program_id, placed.curriculum_version
        )
        SELECT jsonb_build_object(
            'status', 'ok',
            'decks', coalesce((SELECT jsonb_agg(jsonb_build_object(
                    'key', titled.deck, 'program', titled.program_name, 'domain', titled.domain_id,
                    'title', titled.title, 'due', titled.due, 'total', titled.total)
                    ORDER BY titled.deck='mistakes', titled.program_name, titled.domain_id) FROM titled), '[]'::jsonb),
            'cards', coalesce((SELECT jsonb_object_agg(placed.id::text, placed.deck) FROM placed), '{}'::jsonb))
    );
END
$function$;

REVOKE ALL ON FUNCTION memory.card_decks(text,text) FROM PUBLIC;

COMMIT;

BEGIN;

-- A highlight can point to the flashcard made from it, so the lesson and the
-- "Highlights and notes" page show whether it became a card and whether that
-- card is due. Deleting the card clears the link.
ALTER TABLE workspace.highlight
    ADD COLUMN card_id uuid REFERENCES memory.card(id) ON DELETE SET NULL;

CREATE OR REPLACE FUNCTION workspace.highlight_json(mark workspace.highlight)
RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
    SELECT jsonb_build_object(
        'id', mark.highlight_id, 'quote', mark.quote, 'prefix', mark.prefix, 'suffix', mark.suffix,
        'category', mark.category, 'style', mark.style, 'section', mark.section, 'position', mark.position,
        'note', mark.note,
        'created_at', to_char(mark.created_at AT TIME ZONE 'UTC','YYYY-MM-DD'),
        'age_days', (clock_timestamp() AT TIME ZONE 'UTC')::date - (mark.created_at AT TIME ZONE 'UTC')::date,
        'review_count', mark.review_count,
        'objective', mark.objective_id,
        'edition', coalesce(latest.edition_id, mark.edition_id),
        'lesson_title', coalesce(latest.title, origin.title),
        'program', program.name,
        'program_id', program.public_id,
        'card', (SELECT jsonb_build_object(
                    'id', card.id,
                    'due', card.due_at<=clock_timestamp(),
                    'due_on', to_char(card.due_at AT TIME ZONE 'UTC','YYYY-MM-DD'),
                    'reviews', card.reviews)
                 FROM memory.schedule AS card
                 WHERE card.id=mark.card_id
                   AND (card.tenant_id, card.learner_id)=(mark.tenant_id, mark.learner_id))
    )
    FROM content.lesson AS origin
    LEFT JOIN content.published_lesson AS latest
        ON (latest.program_id, latest.curriculum_version, latest.lesson_id, latest.locale)
         = (mark.program_id, mark.curriculum_version, mark.lesson_id, mark.locale)
    LEFT JOIN catalog.public_program AS program ON program.program_id=mark.program_id
    WHERE origin.edition_id=mark.edition_id
$function$;

-- Link one of the learner's highlights to one of their cards.
CREATE FUNCTION workspace.link_highlight_card(session_token text, requested_highlight uuid, requested_card uuid)
RETURNS text LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, true);
    IF authority.status<>'authorized' THEN RETURN authority.status; END IF;
    IF requested_highlight IS NULL OR requested_card IS NULL THEN RETURN 'invalid'; END IF;
    IF NOT EXISTS (SELECT FROM memory.card AS card WHERE card.id=requested_card
                   AND (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)) THEN
        RETURN 'not_found';
    END IF;
    UPDATE workspace.highlight AS mark SET card_id=requested_card
    WHERE mark.highlight_id=requested_highlight
      AND (mark.tenant_id, mark.learner_id)=(authority.tenant_id, authority.learner_id);
    IF NOT FOUND THEN RETURN 'not_found'; END IF;
    RETURN 'ok';
END
$function$;

REVOKE ALL ON FUNCTION workspace.link_highlight_card(text,uuid,uuid) FROM PUBLIC;

COMMIT;

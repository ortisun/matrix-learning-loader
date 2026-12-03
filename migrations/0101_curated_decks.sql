BEGIN;

-- Curated flashcard decks (ADR 0016): immutable revisions approved by a
-- reviewer, published per program, curriculum version, deck and language.
CREATE TABLE content.deck_version (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    objective_id text NOT NULL,
    deck_id text NOT NULL CHECK (deck_id ~ '^[a-z0-9][a-z0-9-]{0,63}$'),
    revision integer NOT NULL CHECK (revision > 0),
    locale text NOT NULL CHECK (locale IN ('en-US','pt-BR')),
    title text NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 160),
    -- [{"id","front","back","references":[...]}], validated by catalog-check.
    cards jsonb NOT NULL CHECK (jsonb_typeof(cards)='array' AND jsonb_array_length(cards) BETWEEN 1 AND 60),
    imported_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (program_id, curriculum_version, deck_id, locale, revision),
    FOREIGN KEY (program_id, curriculum_version) REFERENCES curriculum.inventory
);
CREATE TRIGGER check_objective BEFORE INSERT OR UPDATE ON content.deck_version
FOR EACH ROW EXECUTE FUNCTION content.check_objective();

CREATE TABLE content.deck_approval (
    program_id text NOT NULL,
    curriculum_version text NOT NULL,
    deck_id text NOT NULL,
    locale text NOT NULL,
    revision integer NOT NULL,
    reviewer text NOT NULL DEFAULT session_user,
    approved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    rationale text NOT NULL CHECK (btrim(rationale) <> ''),
    PRIMARY KEY (program_id, curriculum_version, deck_id, locale, revision),
    FOREIGN KEY (program_id, curriculum_version, deck_id, locale, revision) REFERENCES content.deck_version
);

CREATE VIEW content.published_deck WITH (security_barrier=true) AS
SELECT DISTINCT ON (deck.program_id, deck.curriculum_version, deck.deck_id, deck.locale) deck.*
FROM content.deck_version AS deck
JOIN content.deck_approval USING (program_id, curriculum_version, deck_id, locale, revision)
JOIN catalog.program AS program USING (program_id)
WHERE program.listed
ORDER BY deck.program_id, deck.curriculum_version, deck.deck_id, deck.locale, deck.revision DESC;

-- Store a draft; replaying identical material is accepted.
CREATE FUNCTION content.store_deck_draft(
    program text, curriculum text, objective text, deck text, revision integer,
    locale text, title text, cards jsonb
)
RETURNS text LANGUAGE plpgsql SECURITY INVOKER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE inserted integer; existing record;
BEGIN
    BEGIN
        INSERT INTO content.deck_version(program_id, curriculum_version, objective_id, deck_id, revision, locale, title, cards)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT ON CONSTRAINT deck_version_pkey DO NOTHING;
        GET DIAGNOSTICS inserted = ROW_COUNT;
    EXCEPTION WHEN check_violation OR foreign_key_violation OR not_null_violation OR raise_exception THEN
        RETURN 'invalid';
    END;
    IF inserted = 1 THEN RETURN 'created'; END IF;
    SELECT stored.objective_id, stored.title, stored.cards INTO existing
    FROM content.deck_version AS stored
    WHERE (stored.program_id, stored.curriculum_version, stored.deck_id, stored.locale, stored.revision)
        = ($1, $2, $4, $6, $5);
    IF existing.objective_id=$3 AND existing.title=$7 AND existing.cards=$8 THEN RETURN 'replayed'; END IF;
    RETURN 'conflict';
END
$function$;

-- A learner's copy of a curated card keeps its source, so adding a deck again
-- only adds cards that are new.
ALTER TABLE memory.card ADD COLUMN source_card text
    CHECK (source_card IS NULL OR source_card ~ '^[a-z0-9-]+/[a-z0-9.-]+/[a-z0-9-]+/[a-z0-9-]+$');
CREATE UNIQUE INDEX card_source_once ON memory.card(tenant_id, learner_id, source_card)
WHERE source_card IS NOT NULL;

-- Published decks for a lesson's objective and language, with how many of
-- their cards the learner already has.
CREATE FUNCTION memory.lesson_decks(session_token text, requested_edition uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; lesson record;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, false);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    SELECT edition.program_id, edition.curriculum_version, edition.objective_id, edition.locale INTO lesson
    FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    RETURN jsonb_build_object('status','ok','decks', coalesce((
        SELECT jsonb_agg(jsonb_build_object(
            'deck', deck.deck_id, 'title', deck.title, 'revision', deck.revision,
            'cards', jsonb_array_length(deck.cards),
            'added', (SELECT count(*) FROM memory.card AS card
                      WHERE (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)
                        AND card.source_card IN (
                            SELECT deck.program_id||'/'||deck.curriculum_version||'/'||deck.deck_id||'/'||(item->>'id')
                            FROM jsonb_array_elements(deck.cards) AS item))
        ) ORDER BY deck.title)
        FROM content.published_deck AS deck
        WHERE (deck.program_id, deck.curriculum_version, deck.objective_id, deck.locale)
            = (lesson.program_id, lesson.curriculum_version, lesson.objective_id, lesson.locale)), '[]'::jsonb));
END
$function$;

-- Copy a published deck's cards into the learner's reviews.
CREATE FUNCTION memory.adopt_deck(session_token text, requested_edition uuid, requested_deck text)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
DECLARE authority record; lesson record; deck record; added integer;
BEGIN
    SELECT * INTO STRICT authority FROM workspace.mistake_authority(session_token, true);
    IF authority.status<>'authorized' THEN RETURN jsonb_build_object('status', authority.status); END IF;
    SELECT edition.program_id, edition.curriculum_version, edition.objective_id, edition.locale INTO lesson
    FROM content.approved_edition AS edition WHERE edition.edition_id=requested_edition;
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    SELECT * INTO deck FROM content.published_deck AS published
    WHERE (published.program_id, published.curriculum_version, published.objective_id, published.locale, published.deck_id)
        = (lesson.program_id, lesson.curriculum_version, lesson.objective_id, lesson.locale, requested_deck);
    IF NOT FOUND THEN RETURN jsonb_build_object('status','not_found'); END IF;
    INSERT INTO memory.card(id, tenant_id, learner_id, edition_id, question, answer, target, source_card)
    SELECT gen_random_uuid(), authority.tenant_id, authority.learner_id, requested_edition,
           item->>'front', item->>'back', 0.9,
           deck.program_id||'/'||deck.curriculum_version||'/'||deck.deck_id||'/'||(item->>'id')
    FROM jsonb_array_elements(deck.cards) AS item
    ON CONFLICT (tenant_id, learner_id, source_card) WHERE source_card IS NOT NULL DO NOTHING;
    GET DIAGNOSTICS added = ROW_COUNT;
    RETURN jsonb_build_object('status','ok','added',added,'cards',jsonb_array_length(deck.cards));
END
$function$;

REVOKE ALL ON content.deck_version, content.deck_approval, content.published_deck FROM PUBLIC;
REVOKE ALL ON FUNCTION content.store_deck_draft(text,text,text,text,integer,text,text,jsonb),
    memory.lesson_decks(text,uuid), memory.adopt_deck(text,uuid,text) FROM PUBLIC;

COMMIT;

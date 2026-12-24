-- Private study goals use the notebook as the only document store.
BEGIN;
CREATE TABLE workspace.personal_topic (
    topic_id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    learner_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    title text NOT NULL CHECK (title=btrim(title) AND length(title) BETWEEN 1 AND 120),
    goal text NOT NULL CHECK (goal=btrim(goal) AND length(goal) BETWEEN 1 AND 512),
    created_at timestamptz NOT NULL DEFAULT now(),
    archived_at timestamptz,
    UNIQUE (tenant_id,learner_id,topic_id),
    FOREIGN KEY (tenant_id,learner_id) REFERENCES identity.membership ON DELETE CASCADE
);
CREATE TABLE workspace.topic_source (
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    learner_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    topic_id uuid NOT NULL,
    note_id uuid NOT NULL,
    PRIMARY KEY (tenant_id,learner_id,topic_id,note_id),
    FOREIGN KEY (tenant_id,learner_id,topic_id)
        REFERENCES workspace.personal_topic(tenant_id,learner_id,topic_id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id,learner_id,note_id)
        REFERENCES workspace.note(tenant_id,author_id,note_id) ON DELETE CASCADE
);
ALTER TABLE workspace.personal_topic ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.personal_topic FORCE ROW LEVEL SECURITY;
ALTER TABLE workspace.topic_source ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.topic_source FORCE ROW LEVEL SECURITY;
CREATE POLICY personal_topics ON workspace.personal_topic USING (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid AND
    learner_id=nullif(current_setting('learning.user',true),'')::uuid);
CREATE POLICY personal_sources ON workspace.topic_source USING (
    tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid AND
    learner_id=nullif(current_setting('learning.user',true),'')::uuid);

ALTER TABLE memory.card
    ADD COLUMN topic_id uuid,
    ADD COLUMN note_id uuid,
    ADD COLUMN note_revision integer,
    ADD COLUMN passage_start integer,
    DROP CONSTRAINT card_exact_source,
    ADD CONSTRAINT card_exact_source CHECK
        (num_nonnulls(edition_id,mistake_entry_id,conversation_turn_id,topic_id)=1),
    ADD CONSTRAINT card_passage CHECK (
        (topic_id IS NULL AND num_nonnulls(note_id,note_revision,passage_start)=0) OR
        (topic_id IS NOT NULL AND note_id IS NOT NULL AND note_revision IS NOT NULL
         AND note_revision>0 AND passage_start IS NOT NULL AND passage_start>=0)),
    ADD FOREIGN KEY (tenant_id,learner_id,topic_id,note_id)
        REFERENCES workspace.topic_source ON DELETE CASCADE;

CREATE OR REPLACE FUNCTION memory.card_decks(session_token text, requested_locale text)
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
            SELECT card.id, card.edition_id, original.topic_id, card.due_at<=clock_timestamp() AS due
            FROM memory.schedule AS card JOIN memory.card AS original USING (id)
            WHERE (card.tenant_id, card.learner_id)=(authority.tenant_id, authority.learner_id)
        ), placed AS (
            SELECT owned.id, owned.due,
                   CASE WHEN owned.topic_id IS NOT NULL THEN 'topic:'||owned.topic_id::text
                        WHEN owned.edition_id IS NULL THEN 'mistakes'
                        ELSE program.public_id::text||':'||objective.domain_id END AS deck,
                   CASE WHEN owned.edition_id IS NULL THEN NULL ELSE lesson.program_id END AS program_id,
                   lesson.curriculum_version, objective.domain_id, coalesce(topic.title,program.name) AS program_name
            FROM owned
            LEFT JOIN workspace.personal_topic AS topic USING (topic_id)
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

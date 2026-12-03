BEGIN;

-- The notebook (ADR 0015) lists every personal document. Standalone Markdown
-- notes already exist as workspace.note rows without a lesson edition; they
-- gain a title, tags and an update time. Lesson notes keep their lesson as
-- context and may get a title too.
CREATE FUNCTION workspace.valid_note_tags(tags text[])
RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE SET search_path=pg_catalog AS $function$
    SELECT cardinality(tags) <= 12
       AND array_position(tags, NULL) IS NULL
       AND coalesce((SELECT bool_and(tag ~ '^[a-z0-9][a-z0-9-]{0,39}$') FROM unnest(tags) AS tag), true)
$function$;

ALTER TABLE workspace.note
    ADD COLUMN title text CHECK (title IS NULL OR (title=btrim(title) AND length(title) BETWEEN 1 AND 160)),
    ADD COLUMN tags text[] NOT NULL DEFAULT '{}' CHECK (workspace.valid_note_tags(tags)),
    ADD COLUMN updated_at timestamptz NOT NULL DEFAULT clock_timestamp();

CREATE FUNCTION workspace.touch_note() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $function$
BEGIN
    NEW.updated_at := clock_timestamp();
    RETURN NEW;
END
$function$;
CREATE TRIGGER touch_before_edit BEFORE UPDATE ON workspace.note
FOR EACH ROW EXECUTE FUNCTION workspace.touch_note();

CREATE INDEX note_owner_updated ON workspace.note(tenant_id, author_id, updated_at DESC);
CREATE INDEX note_tags ON workspace.note USING gin(tags);

COMMIT;

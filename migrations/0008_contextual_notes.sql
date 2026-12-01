ALTER TABLE workspace.note
    ADD COLUMN edition_id uuid REFERENCES content.lesson(edition_id),
    ADD COLUMN revision integer NOT NULL DEFAULT 1 CHECK (revision > 0),
    ADD CONSTRAINT one_personal_note_per_edition UNIQUE (tenant_id, author_id, edition_id);

CREATE TABLE workspace.note_revision (
    note_id uuid NOT NULL REFERENCES workspace.note ON DELETE CASCADE,
    revision integer NOT NULL,
    body text NOT NULL,
    PRIMARY KEY (note_id, revision)
);
ALTER TABLE workspace.note_revision ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.note_revision FORCE ROW LEVEL SECURITY;
CREATE POLICY read_own_revisions ON workspace.note_revision FOR SELECT USING (
    EXISTS (SELECT FROM workspace.note n WHERE n.note_id = note_revision.note_id)
);
CREATE POLICY archive_own_revisions ON workspace.note_revision FOR INSERT WITH CHECK (
    EXISTS (SELECT FROM workspace.note n WHERE n.note_id = note_revision.note_id)
);

CREATE FUNCTION workspace.archive_note() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog AS $$
BEGIN
    INSERT INTO workspace.note_revision VALUES (OLD.note_id,OLD.revision,OLD.body);
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END;
$$;
CREATE TRIGGER archive_before_edit BEFORE UPDATE OF body ON workspace.note
FOR EACH ROW EXECUTE FUNCTION workspace.archive_note();

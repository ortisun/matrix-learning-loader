BEGIN;

-- Standalone drawings (ADR 0028): an Excalidraw or Draw.io document in the
-- notebook, not tied to a lesson. The drawing row names it and moves its
-- update time; each save adds a revision, as workspace.diagram_revision does
-- for lesson drawings.
CREATE TABLE workspace.drawing (
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    author_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    drawing_id uuid NOT NULL,
    provider text NOT NULL CHECK (provider IN ('excalidraw','drawio')),
    title text CHECK (title IS NULL OR (title=btrim(title) AND length(title) BETWEEN 1 AND 160)),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id,author_id,drawing_id),
    FOREIGN KEY (tenant_id,author_id) REFERENCES identity.membership ON DELETE CASCADE
);
CREATE TRIGGER touch_before_edit BEFORE UPDATE ON workspace.drawing
FOR EACH ROW EXECUTE FUNCTION workspace.touch_note();
CREATE INDEX drawing_owner_updated ON workspace.drawing(tenant_id, author_id, updated_at DESC);

CREATE TABLE workspace.drawing_revision (
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    author_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    drawing_id uuid NOT NULL,
    revision integer NOT NULL CHECK (revision > 0),
    document text NOT NULL CHECK (octet_length(document) BETWEEN 1 AND 4194304),
    saved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (tenant_id,author_id,drawing_id,revision),
    FOREIGN KEY (tenant_id,author_id,drawing_id) REFERENCES workspace.drawing ON DELETE CASCADE
);

ALTER TABLE workspace.drawing ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.drawing FORCE ROW LEVEL SECURITY;
CREATE POLICY personal_drawings ON workspace.drawing USING (
    tenant_id = nullif(current_setting('learning.tenant',true),'')::uuid AND
    author_id = nullif(current_setting('learning.user',true),'')::uuid
);
ALTER TABLE workspace.drawing_revision ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.drawing_revision FORCE ROW LEVEL SECURITY;
CREATE POLICY personal_drawing_revisions ON workspace.drawing_revision USING (
    tenant_id = nullif(current_setting('learning.tenant',true),'')::uuid AND
    author_id = nullif(current_setting('learning.user',true),'')::uuid
);

COMMIT;

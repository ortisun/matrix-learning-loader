CREATE TABLE workspace.diagram_revision (
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    author_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
    provider text NOT NULL CHECK (provider IN ('excalidraw','drawio')),
    revision integer NOT NULL CHECK (revision > 0),
    document text NOT NULL CHECK (octet_length(document) BETWEEN 1 AND 4194304),
    saved_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id,author_id,edition_id,provider,revision),
    FOREIGN KEY (tenant_id,author_id) REFERENCES identity.membership ON DELETE CASCADE
);
ALTER TABLE workspace.diagram_revision ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.diagram_revision FORCE ROW LEVEL SECURITY;
CREATE POLICY personal_diagrams ON workspace.diagram_revision USING (
    tenant_id = nullif(current_setting('learning.tenant',true),'')::uuid AND
    author_id = nullif(current_setting('learning.user',true),'')::uuid
);

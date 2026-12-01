CREATE SCHEMA workspace;
CREATE TABLE workspace.note (
    note_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    author_id uuid NOT NULL,
    body text NOT NULL CHECK (length(body) BETWEEN 1 AND 65536),
    FOREIGN KEY (tenant_id, author_id) REFERENCES identity.membership ON DELETE CASCADE
);
ALTER TABLE workspace.note ENABLE ROW LEVEL SECURITY;
ALTER TABLE workspace.note FORCE ROW LEVEL SECURITY;
CREATE POLICY personal_notes ON workspace.note USING (
    tenant_id = nullif(current_setting('learning.tenant', true), '')::uuid AND
    author_id = nullif(current_setting('learning.user', true), '')::uuid
);

CREATE SCHEMA curriculum;
CREATE TABLE curriculum.inventory (
    program_id text NOT NULL REFERENCES catalog.program,
    version text NOT NULL,
    document jsonb NOT NULL,
    imported_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (program_id, version),
    CHECK (document->>'program' = program_id AND document->>'version' = version)
);
CREATE VIEW curriculum.objective AS
SELECT i.program_id, i.version, d->>'id' AS domain_id, o->>'id' AS objective_id,
       o->>'competency' AS competency
FROM curriculum.inventory i
CROSS JOIN LATERAL jsonb_array_elements(i.document->'domains') d
CROSS JOIN LATERAL jsonb_array_elements(d->'objectives') o;

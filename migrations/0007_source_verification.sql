CREATE SCHEMA sources;
CREATE TABLE sources.reference (
    source_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    url text NOT NULL UNIQUE,
    publisher text NOT NULL CHECK (btrim(publisher) <> ''),
    approved_hash bytea NOT NULL CHECK (octet_length(approved_hash)=32),
    last_checked_at timestamptz,
    last_observed_hash bytea CHECK (octet_length(last_observed_hash)=32)
);
CREATE TABLE sources.verification (
    source_id uuid PRIMARY KEY REFERENCES sources.reference ON DELETE CASCADE,
    due_at timestamptz NOT NULL DEFAULT now(),
    lease uuid,
    attempts integer NOT NULL DEFAULT 0,
    last_error text
);
CREATE TABLE sources.review (
    review_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id uuid NOT NULL REFERENCES sources.reference,
    observed_hash bytea NOT NULL CHECK (octet_length(observed_hash)=32),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (source_id,observed_hash)
);
CREATE VIEW sources.affected_lesson AS
SELECT r.review_id, l.edition_id FROM sources.review r JOIN sources.reference s USING (source_id)
JOIN content.lesson l ON s.url = ANY(l.source_urls);

SELECT cron.schedule('matrix-source-verification','15 * * * *',
    $$INSERT INTO sources.verification(source_id) SELECT source_id FROM sources.reference
      WHERE last_checked_at IS NULL OR last_checked_at < now()-interval '1 day'
      ON CONFLICT DO NOTHING$$);

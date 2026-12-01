CREATE SCHEMA memory;
CREATE TABLE memory.card (
    id uuid PRIMARY KEY,
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    learner_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    edition_id uuid NOT NULL REFERENCES content.lesson(edition_id),
    question text NOT NULL CHECK (length(btrim(question)) BETWEEN 1 AND 8000),
    answer text NOT NULL CHECK (length(btrim(answer)) BETWEEN 1 AND 32000),
    target real NOT NULL CHECK (target BETWEEN 0.70 AND 0.99),
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id,learner_id) REFERENCES identity.membership ON DELETE CASCADE
);
CREATE INDEX card_owner ON memory.card (tenant_id,learner_id,created_at);
ALTER TABLE memory.card ENABLE ROW LEVEL SECURITY;
ALTER TABLE memory.card FORCE ROW LEVEL SECURITY;
CREATE POLICY own_cards ON memory.card USING (
    tenant_id=nullif(current_setting('learning.tenant', true),'')::uuid AND
    learner_id=nullif(current_setting('learning.user', true),'')::uuid
);

CREATE TABLE memory.review (
    card_id uuid NOT NULL REFERENCES memory.card ON DELETE CASCADE,
    sequence integer NOT NULL CHECK(sequence>0),
    rating smallint NOT NULL CHECK(rating BETWEEN 1 AND 4),
    reviewed_at timestamptz NOT NULL DEFAULT now(),
    elapsed_days integer NOT NULL CHECK(elapsed_days>=0),
    target real NOT NULL,
    predicted_recall real,
    stability real NOT NULL,
    stability_fast real NOT NULL,
    difficulty real NOT NULL,
    interval_days integer NOT NULL CHECK(interval_days>=1),
    due_at timestamptz NOT NULL,
    scheduler text NOT NULL,
    parameters real[] NOT NULL,
    PRIMARY KEY(card_id,sequence)
);
ALTER TABLE memory.review ENABLE ROW LEVEL SECURITY;
ALTER TABLE memory.review FORCE ROW LEVEL SECURITY;
CREATE POLICY own_reviews ON memory.review USING (
    EXISTS (SELECT FROM memory.card c WHERE c.id=review.card_id)
);
CREATE VIEW memory.schedule WITH (security_invoker=true) AS
SELECT c.*,coalesce(r.sequence,0) AS reviews,coalesce(r.due_at,c.created_at) AS due_at,
       r.reviewed_at,r.difficulty,r.stability,r.stability_fast
FROM memory.card c LEFT JOIN LATERAL (
    SELECT * FROM memory.review WHERE card_id=c.id ORDER BY sequence DESC LIMIT 1
) r ON true;

-- Elapsed days use complete 24-hour periods, independent of database timezone and DST.
CREATE FUNCTION memory.elapsed_days(previous timestamptz, reviewed timestamptz)
RETURNS integer LANGUAGE sql IMMUTABLE PARALLEL SAFE
RETURN greatest(0, floor(extract(epoch FROM reviewed - previous)/86400)::integer);

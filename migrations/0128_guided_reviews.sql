BEGIN;

-- Only reviews submitted from a guided session belong to its summary.
-- The existing own_reviews policy scopes these rows to their card owner.
ALTER TABLE memory.review ADD COLUMN guided_session uuid;
CREATE INDEX review_guided_session ON memory.review (guided_session)
    WHERE guided_session IS NOT NULL;

COMMIT;

BEGIN;

-- A learner's review techniques. Once chosen, the desired retention replaces
-- each card's own target when the scheduler sets the next interval, so one
-- choice applies to every deck; NULL keeps the card targets. Interleaving mixes lessons in due order; without it the
-- queue finishes one lesson's due cards before the next. Elaboration adds a
-- prompt to explain why the revealed answer is true. The Pomodoro clock is
-- kept here so it survives the page load after each rating: it runs since
-- pomodoro_started_at, shifted forward by every pause, and is frozen while
-- pomodoro_paused_at is set.
CREATE TABLE memory.review_preference (
    tenant_id uuid NOT NULL DEFAULT current_setting('learning.tenant')::uuid,
    learner_id uuid NOT NULL DEFAULT current_setting('learning.user')::uuid,
    desired_retention smallint CHECK(desired_retention IN (85,90,95)),
    interleave boolean NOT NULL DEFAULT true,
    elaboration boolean NOT NULL DEFAULT false,
    pomodoro_started_at timestamptz,
    pomodoro_paused_at timestamptz,
    CHECK(pomodoro_paused_at IS NULL OR
          (pomodoro_started_at IS NOT NULL AND pomodoro_paused_at>=pomodoro_started_at)),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id,learner_id),
    FOREIGN KEY (tenant_id,learner_id) REFERENCES identity.membership ON DELETE CASCADE
);
ALTER TABLE memory.review_preference ENABLE ROW LEVEL SECURITY;
ALTER TABLE memory.review_preference FORCE ROW LEVEL SECURITY;
CREATE POLICY own_review_preference ON memory.review_preference USING (
    tenant_id=nullif(current_setting('learning.tenant', true),'')::uuid AND
    learner_id=nullif(current_setting('learning.user', true),'')::uuid
);
REVOKE ALL ON memory.review_preference FROM PUBLIC;

COMMIT;

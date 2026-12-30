-- Reads the questions of one lesson through its own objective. The former join
-- sorted every approved question of the platform each time a lesson opened.
-- OFFSET 0 keeps the lookup inside the lateral query, so the objective of the
-- edition reaches the index of assessment.item_version.
BEGIN;

CREATE OR REPLACE VIEW assessment.lesson_prompt WITH (security_barrier = true) AS
SELECT edition.edition_id, prompt.program_id, prompt.curriculum_version, prompt.objective_id,
       prompt.item_id, prompt.revision, prompt.locale, prompt.stem, prompt.options, prompt.policy,
       prompt.authoritative_references, prompt.approved_at, own.position
FROM content.approved_edition edition
CROSS JOIN LATERAL (
    SELECT approved.* FROM assessment.approved_prompt approved
    WHERE approved.program_id = edition.program_id
      AND approved.curriculum_version = edition.curriculum_version
      AND approved.objective_id = edition.objective_id
      AND approved.locale = edition.locale
    OFFSET 0
) prompt
LEFT JOIN assessment.lesson_item own
    ON own.program_id = edition.program_id AND own.curriculum_version = edition.curriculum_version
   AND own.objective_id = edition.objective_id AND own.lesson_id = edition.lesson_id
   AND own.item_id = prompt.item_id
WHERE own.item_id IS NOT NULL
   OR NOT EXISTS (
        SELECT FROM assessment.lesson_item listed
        WHERE listed.program_id = edition.program_id
          AND listed.curriculum_version = edition.curriculum_version
          AND listed.objective_id = edition.objective_id
   );

COMMIT;

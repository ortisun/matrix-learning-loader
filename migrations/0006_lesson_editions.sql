ALTER TABLE content.lesson ADD COLUMN edition_id uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE;

-- A reader bookmark identifies one approved edition, even after a later revision ships.
CREATE VIEW content.approved_edition WITH (security_barrier=true) AS
SELECT l.* FROM content.lesson l
JOIN content.approval USING (program_id,curriculum_version,lesson_id,locale,revision)
JOIN catalog.program p USING (program_id)
WHERE p.listed;

CREATE OR REPLACE VIEW content.published_lesson WITH (security_barrier=true) AS
SELECT DISTINCT ON (program_id,curriculum_version,lesson_id,locale) *
FROM content.approved_edition
ORDER BY program_id,curriculum_version,lesson_id,locale,revision DESC;

ALTER TABLE catalog.program ADD COLUMN public_id uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE;

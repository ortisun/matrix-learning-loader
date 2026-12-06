BEGIN;

-- Existing attempts retain their original questions and results.
UPDATE examination.blueprint SET available=false
WHERE id='c5ff2ffd-a97c-5089-8f16-dc7d80287978'
  AND program_id='aws-security-specialty' AND available;

COMMIT;

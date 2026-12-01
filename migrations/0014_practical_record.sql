-- Owner-scoped longitudinal practical results. The sealed evidence payload stays private: only
-- its typed scenario provenance is projected, never captured artifact bytes.
CREATE VIEW simulation.my_practical_evidence WITH (security_barrier=true) AS
SELECT a.id AS attempt_id,
       a.edition_id,
       l.lesson_id,
       l.program_id,
       l.curriculum_version,
       l.objective_id,
       a.scenario_id,
       s.evidence->>'scenario' AS scenario,
       s.evidence->>'version' AS scenario_version,
       s.evidence->>'fingerprint' AS scenario_fingerprint,
       a.result->>'evaluator' AS evaluator,
       s.sealed_at,
       a.result
FROM simulation.attempt a
JOIN simulation.submission s ON s.attempt_id=a.id
JOIN content.lesson l ON l.edition_id=a.edition_id
WHERE a.state='completed'
  AND a.tenant_id=nullif(current_setting('learning.tenant',true),'')::uuid
  AND a.learner_id=nullif(current_setting('learning.user',true),'')::uuid;

-- Match the digest used by the worker when it loads specification::text.
CREATE OR REPLACE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,s.specification->>'instructions' AS instructions,
       encode(public.digest(s.specification::text,'sha256'),'hex') AS scenario_fingerprint
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved;

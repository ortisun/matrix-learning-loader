BEGIN;

-- The lesson page presents each laboratory of its topic with what it opens
-- (a Kubernetes cluster or a container terminal), its nodes and its time
-- limit, so the view gains the scenario format, the cluster's node count and
-- the time to live. The existing columns keep their order.
CREATE OR REPLACE VIEW simulation.lesson_lab AS
SELECT e.edition_id,s.id,s.specification->>'title' AS title,
       s.specification->>'instructions' AS instructions,
       encode(public.digest(s.specification::text,'sha256'),'hex') AS scenario_fingerprint,
       s.specification->>'format' AS format,
       (s.specification->'cluster'->>'nodes')::integer AS nodes,
       s.ttl_seconds
FROM content.approved_edition e
JOIN simulation.scenario s USING(program_id,curriculum_version,objective_id)
WHERE s.approved
 AND coalesce(s.specification->>'format','')
  NOT IN ('kubernetes-scoped-role/v1','kubernetes-exam/v1');

COMMIT;

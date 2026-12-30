BEGIN;

-- Which lesson a laboratory practises (ADR 0035). A topic can hold several
-- lessons, and a laboratory follows only some of them. A package lists them in
-- `lesson-labs.json`. A laboratory no list names keeps following every lesson
-- of its topic, which is right when the topic has one lesson.
CREATE TABLE simulation.lesson_lab_link (
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 lesson_id text NOT NULL,
 lab_id text NOT NULL,
 PRIMARY KEY(program_id,curriculum_version,lab_id,lesson_id),
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version) ON DELETE CASCADE
);
REVOKE ALL ON simulation.lesson_lab_link FROM PUBLIC;

-- Replaces the whole map of one curriculum version. Every lesson and
-- laboratory named must already be stored under one objective.
CREATE FUNCTION simulation.store_lesson_labs(program text,curriculum text,lessons jsonb)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF program IS NULL OR curriculum IS NULL OR jsonb_typeof(lessons) IS DISTINCT FROM 'object'
  OR NOT EXISTS(SELECT FROM curriculum.inventory AS inventory
   WHERE (inventory.program_id,inventory.version)=(program,curriculum)) THEN RETURN 'invalid'; END IF;
 IF EXISTS(SELECT FROM jsonb_each(lessons) AS entry WHERE jsonb_typeof(entry.value) IS DISTINCT FROM 'array') THEN
  RETURN 'invalid';
 END IF;
 IF EXISTS(
  SELECT FROM jsonb_each(lessons) AS entry
  CROSS JOIN LATERAL jsonb_array_elements_text(entry.value) AS named(lab_id)
  WHERE NOT EXISTS(SELECT FROM content.lesson AS lesson
   JOIN simulation.scenario AS lab USING(program_id,curriculum_version,objective_id)
   WHERE (lesson.program_id,lesson.curriculum_version,lesson.lesson_id,lab.specification->>'id')
    =(program,curriculum,entry.key,named.lab_id))
 ) THEN RETURN 'unknown'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(program||':'||curriculum,139));
 DELETE FROM simulation.lesson_lab_link AS stored
 WHERE (stored.program_id,stored.curriculum_version)=(program,curriculum);
 INSERT INTO simulation.lesson_lab_link(program_id,curriculum_version,lesson_id,lab_id)
 SELECT DISTINCT program,curriculum,entry.key,named.lab_id
 FROM jsonb_each(lessons) AS entry
 CROSS JOIN LATERAL jsonb_array_elements_text(entry.value) AS named(lab_id);
 RETURN 'stored';
END
$function$;
REVOKE ALL ON FUNCTION simulation.store_lesson_labs(text,text,jsonb) FROM PUBLIC;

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
  NOT IN ('kubernetes-scoped-role/v1','kubernetes-exam/v1')
 AND (NOT EXISTS(SELECT FROM simulation.lesson_lab_link AS link
   WHERE (link.program_id,link.curriculum_version,link.lab_id)
    =(s.program_id,s.curriculum_version,s.specification->>'id'))
  OR EXISTS(SELECT FROM simulation.lesson_lab_link AS link
   WHERE (link.program_id,link.curriculum_version,link.lab_id,link.lesson_id)
    =(s.program_id,s.curriculum_version,s.specification->>'id',e.lesson_id)));

COMMIT;

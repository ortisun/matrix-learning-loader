BEGIN;

-- Which questions belong to a lesson (ADR 0035). An objective can hold
-- several lessons, so the questions of its topic are listed per lesson in the
-- package's `lesson-questions.json`, in the order the lesson shows them. Once
-- an objective has a list, its lessons show only what is listed. Without any
-- list every lesson shows the objective's questions, which is enough for a
-- package with one lesson per objective.
CREATE TABLE assessment.lesson_item (
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 objective_id text NOT NULL,
 lesson_id text NOT NULL,
 item_id text NOT NULL,
 position integer NOT NULL CHECK(position>0),
 PRIMARY KEY(program_id,curriculum_version,lesson_id,item_id),
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version) ON DELETE CASCADE
);
CREATE INDEX lesson_item_by_objective ON assessment.lesson_item(program_id,curriculum_version,objective_id);
REVOKE ALL ON assessment.lesson_item FROM PUBLIC;

-- Replaces the whole map of one curriculum version. Every lesson and question
-- named must already be stored under one objective.
CREATE FUNCTION assessment.store_lesson_items(program text,curriculum text,lessons jsonb)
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
  CROSS JOIN LATERAL jsonb_array_elements_text(entry.value) AS named(item_id)
  WHERE NOT EXISTS(SELECT FROM content.lesson AS lesson
   JOIN assessment.item_version AS item USING(program_id,curriculum_version,objective_id)
   WHERE (lesson.program_id,lesson.curriculum_version,lesson.lesson_id,item.item_id)
    =(program,curriculum,entry.key,named.item_id))
 ) THEN RETURN 'unknown'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(program||':'||curriculum,134));
 DELETE FROM assessment.lesson_item AS stored WHERE (stored.program_id,stored.curriculum_version)=(program,curriculum);
 INSERT INTO assessment.lesson_item(program_id,curriculum_version,objective_id,lesson_id,item_id,position)
 SELECT DISTINCT ON (entry.key,named.item_id) program,curriculum,lesson.objective_id,entry.key,named.item_id,named.position
 FROM jsonb_each(lessons) AS entry
 CROSS JOIN LATERAL jsonb_array_elements_text(entry.value) WITH ORDINALITY AS named(item_id,position)
 JOIN content.lesson AS lesson
  ON (lesson.program_id,lesson.curriculum_version,lesson.lesson_id)=(program,curriculum,entry.key)
 JOIN assessment.item_version AS item
  ON (item.program_id,item.curriculum_version,item.objective_id,item.item_id)
   =(lesson.program_id,lesson.curriculum_version,lesson.objective_id,named.item_id)
 ORDER BY entry.key,named.item_id,lesson.revision DESC,named.position;
 RETURN 'stored';
END
$function$;
REVOKE ALL ON FUNCTION assessment.store_lesson_items(text,text,jsonb) FROM PUBLIC;

CREATE VIEW assessment.lesson_prompt WITH (security_barrier=true) AS
SELECT edition.edition_id,prompt.program_id,prompt.curriculum_version,prompt.objective_id,prompt.item_id,
 prompt.revision,prompt.locale,prompt.stem,prompt.options,prompt.policy,prompt.authoritative_references,
 prompt.approved_at,own.position
FROM content.approved_edition AS edition
JOIN assessment.approved_prompt AS prompt USING(program_id,curriculum_version,objective_id,locale)
LEFT JOIN assessment.lesson_item AS own
 ON (own.program_id,own.curriculum_version,own.objective_id,own.lesson_id,own.item_id)
  =(edition.program_id,edition.curriculum_version,edition.objective_id,edition.lesson_id,prompt.item_id)
WHERE own.item_id IS NOT NULL OR NOT EXISTS(SELECT FROM assessment.lesson_item AS listed
 WHERE (listed.program_id,listed.curriculum_version,listed.objective_id)
  =(edition.program_id,edition.curriculum_version,edition.objective_id));
REVOKE ALL ON assessment.lesson_prompt FROM PUBLIC;

COMMIT;

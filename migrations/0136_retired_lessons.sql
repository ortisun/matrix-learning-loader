BEGIN;

-- A lesson that another lesson replaces (ADR 0035). Its editions stay approved,
-- so notes, highlights and links to them keep opening. The course, search and
-- the study plan stop offering it, because they read content.published_lesson.
CREATE TABLE content.retired_lesson (
 program_id text NOT NULL,
 curriculum_version text NOT NULL,
 lesson_id text NOT NULL,
 replaced_by text NOT NULL,
 PRIMARY KEY(program_id,curriculum_version,lesson_id),
 CHECK(replaced_by<>lesson_id),
 FOREIGN KEY(program_id,curriculum_version) REFERENCES curriculum.inventory(program_id,version) ON DELETE CASCADE
);
REVOKE ALL ON content.retired_lesson FROM PUBLIC;

CREATE OR REPLACE VIEW content.published_lesson WITH (security_barrier=true) AS
SELECT DISTINCT ON (edition.program_id,edition.curriculum_version,edition.lesson_id,edition.locale)
 edition.program_id,edition.curriculum_version,edition.objective_id,edition.lesson_id,edition.revision,
 edition.locale,edition.title,edition.body,edition.source_urls,edition.edition_id,
 listed.position AS reading_position
FROM content.approved_edition AS edition
LEFT JOIN content.lesson_order AS listed
 ON (listed.program_id,listed.curriculum_version,listed.lesson_id)
  =(edition.program_id,edition.curriculum_version,edition.lesson_id)
WHERE NOT EXISTS(SELECT FROM content.retired_lesson AS retired
 WHERE (retired.program_id,retired.curriculum_version,retired.lesson_id)
  =(edition.program_id,edition.curriculum_version,edition.lesson_id))
ORDER BY edition.program_id,edition.curriculum_version,edition.lesson_id,edition.locale,edition.revision DESC;

-- Replaces the whole list of one curriculum version: {"old lesson": "new lesson"}.
-- The new lesson must be approved in every locale the old one has, so nobody
-- loses a lesson without gaining one.
CREATE FUNCTION content.store_retired_lessons(program text,curriculum text,lessons jsonb)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,pg_temp AS $function$
BEGIN
 IF program IS NULL OR curriculum IS NULL OR jsonb_typeof(lessons) IS DISTINCT FROM 'object'
  OR NOT EXISTS(SELECT FROM curriculum.inventory AS inventory
   WHERE (inventory.program_id,inventory.version)=(program,curriculum))
 THEN RETURN 'invalid'; END IF;
 IF EXISTS(SELECT FROM jsonb_each(lessons) AS entry
  WHERE jsonb_typeof(entry.value) IS DISTINCT FROM 'string' OR lessons ? (entry.value#>>'{}'))
 THEN RETURN 'invalid'; END IF;
 IF EXISTS(
  SELECT FROM jsonb_each_text(lessons) AS named(lesson_id,replaced_by)
  WHERE NOT EXISTS(SELECT FROM content.lesson AS lesson
    WHERE (lesson.program_id,lesson.curriculum_version,lesson.lesson_id)=(program,curriculum,named.lesson_id))
   OR NOT EXISTS(SELECT FROM content.approved_edition AS replacement
    WHERE (replacement.program_id,replacement.curriculum_version,replacement.lesson_id)=(program,curriculum,named.replaced_by))
   OR EXISTS(SELECT FROM content.approved_edition AS old
    WHERE (old.program_id,old.curriculum_version,old.lesson_id)=(program,curriculum,named.lesson_id)
     AND NOT EXISTS(SELECT FROM content.approved_edition AS replacement
      WHERE (replacement.program_id,replacement.curriculum_version,replacement.lesson_id,replacement.locale)
       =(program,curriculum,named.replaced_by,old.locale)))
 ) THEN RETURN 'unknown'; END IF;
 PERFORM pg_advisory_xact_lock(hashtextextended(program||':'||curriculum,136));
 DELETE FROM content.retired_lesson AS stored WHERE (stored.program_id,stored.curriculum_version)=(program,curriculum);
 INSERT INTO content.retired_lesson(program_id,curriculum_version,lesson_id,replaced_by)
 SELECT program,curriculum,named.lesson_id,named.replaced_by
 FROM jsonb_each_text(lessons) AS named(lesson_id,replaced_by);
 RETURN 'stored';
END
$function$;
REVOKE ALL ON FUNCTION content.store_retired_lessons(text,text,jsonb) FROM PUBLIC;

COMMIT;

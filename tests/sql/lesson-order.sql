\set ON_ERROR_STOP on
-- ADR 0035: the lessons of a topic follow the order its package declares, and
-- a replaced lesson leaves the course.
BEGIN;
INSERT INTO catalog.program(program_id,name,listed) VALUES('lesson-order','Lesson order fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES('lesson-order','1','{
 "program":"lesson-order","version":"1","domains":[{"id":"d","title":{"en-US":"Module"},"objectives":[
  {"id":"one","competency":"One"},{"id":"two","competency":"Two"}]},
 {"id":"e","title":{"en-US":"Last in the outline"},"objectives":[{"id":"three","competency":"Three"}]}]}');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
SELECT 'lesson-order','1',objective,lesson,1,'en-US',lesson,'Body',ARRAY['https://example.test/source']
FROM (VALUES('one','a'),('one','b'),('one','c'),('two','d'),('three','e')) AS l(objective,lesson);
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
SELECT program_id,curriculum_version,lesson_id,revision,locale,'Synthetic lesson'
FROM content.lesson WHERE program_id='lesson-order';

CREATE FUNCTION pg_temp.course() RETURNS text LANGUAGE sql AS $$
 SELECT string_agg(lessons,' ' ORDER BY place)
 FROM catalog.public_program AS program
 CROSS JOIN LATERAL jsonb_array_elements(workspace.courses(NULL,'en-US',program.public_id)
  #>'{courses,0,modules}') WITH ORDINALITY AS modules(module,place)
 CROSS JOIN LATERAL (SELECT string_agg(lesson->>'lesson',',' ORDER BY nth) AS lessons
  FROM jsonb_array_elements(module->'lessons') WITH ORDINALITY AS listed(lesson,nth)) AS joined
 WHERE program.program_id='lesson-order'
$$;

DO $test$
BEGIN
 ASSERT pg_temp.course()='a,b,c,d e','no order: the outline, by id inside each topic';
 ASSERT content.store_lesson_order('lesson-order','1','["d","c","a"]')='stored';
 ASSERT pg_temp.course()='d,c,a,b e','the list decides across topics, and an unlisted lesson comes last';

 ASSERT content.store_lesson_order('lesson-order','1','["a","missing"]')='unknown';
 ASSERT content.store_lesson_order('lesson-order','1','["a","a"]')='invalid','a lesson is listed once';
 ASSERT content.store_lesson_order('lesson-order','1','{"a":1}')='invalid';
 ASSERT content.store_lesson_order('lesson-order','2','[]')='invalid';
 ASSERT pg_temp.course()='d,c,a,b e','a refused order changes nothing';

 ASSERT content.store_lesson_order('lesson-order','1','["b"]')='stored';
 ASSERT pg_temp.course()='b,a,c,d e','a new order replaces the old one';
 ASSERT content.store_lesson_order('lesson-order','1','["e","b"]')='stored';
 ASSERT pg_temp.course()='e b,a,c,d','a module takes the place of its first listed lesson';
 ASSERT content.store_lesson_order('lesson-order','1','["b"]')='stored';

 ASSERT content.store_retired_lessons('lesson-order','1','{"a":"c"}')='stored';
 ASSERT pg_temp.course()='b,c,d e','a retired lesson leaves the course';
 ASSERT EXISTS(SELECT FROM content.approved_edition WHERE program_id='lesson-order' AND lesson_id='a'),
  'and its page keeps opening';
 ASSERT content.store_retired_lessons('lesson-order','1','{"a":"missing"}')='unknown';
 ASSERT content.store_retired_lessons('lesson-order','1','{"missing":"a"}')='unknown';
 ASSERT content.store_retired_lessons('lesson-order','1','{"a":"b","b":"c"}')='invalid','the replacement is not retired itself';
 ASSERT content.store_retired_lessons('lesson-order','1','["a"]')='invalid';
 ASSERT content.store_retired_lessons('lesson-order','2','{}')='invalid';
 ASSERT pg_temp.course()='b,c,d e','a refused list changes nothing';
 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('lesson-order','1','one','a',1,'pt-BR','a','Corpo',ARRAY['https://example.test/source']);
 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
 VALUES('lesson-order','1','a',1,'pt-BR','Synthetic lesson');
 ASSERT content.store_retired_lessons('lesson-order','1','{"a":"c"}')='unknown','the replacement covers every locale';
 ASSERT content.store_retired_lessons('lesson-order','1','{}')='stored';
 ASSERT pg_temp.course()='b,a,c,d e','an empty list brings the lesson back';

 ASSERT NOT EXISTS(SELECT FROM information_schema.role_table_grants
  WHERE grantee='PUBLIC' AND table_schema='content' AND table_name IN ('lesson_order','retired_lesson','published_lesson'));
END
$test$;
ROLLBACK;

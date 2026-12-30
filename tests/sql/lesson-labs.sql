\set ON_ERROR_STOP on
-- ADR 0035: a laboratory follows the lessons its package lists for it.
BEGIN;
INSERT INTO catalog.program(program_id,name,listed) VALUES('lesson-labs','Lesson labs fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES('lesson-labs','1','{
 "program":"lesson-labs","version":"1","domains":[{"id":"d","objectives":[
  {"id":"one","competency":"One"},{"id":"two","competency":"Two"}]}]}');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
SELECT 'lesson-labs','1',objective,lesson,1,'en-US',lesson,'Body',ARRAY['https://example.test/source']
FROM (VALUES('one','a'),('one','b'),('two','c')) AS l(objective,lesson);
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
SELECT program_id,curriculum_version,lesson_id,revision,locale,'Synthetic lesson'
FROM content.lesson WHERE program_id='lesson-labs';
INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
SELECT gen_random_uuid(),'lesson-labs','1',objective,jsonb_build_object('id',lab,'title',lab,'instructions','Do it'),1800,true
FROM (VALUES('one','x'),('one','y'),('two','z')) AS l(objective,lab);

CREATE FUNCTION pg_temp.labs(lesson text) RETURNS text LANGUAGE sql AS $$
 SELECT coalesce(string_agg(lab.title,',' ORDER BY lab.title),'')
 FROM content.approved_edition AS edition JOIN simulation.lesson_lab AS lab USING(edition_id)
 WHERE (edition.program_id,edition.lesson_id)=('lesson-labs',lesson)
$$;

DO $test$
BEGIN
 ASSERT pg_temp.labs('a')='x,y' AND pg_temp.labs('b')='x,y','no list: every lesson of the topic';
 ASSERT simulation.store_lesson_labs('lesson-labs','1','{"a":["x"]}')='stored';
 ASSERT pg_temp.labs('a')='x,y','a listed lab, and one nobody lists';
 ASSERT pg_temp.labs('b')='y','a listed lab leaves the other lessons of the topic';
 ASSERT pg_temp.labs('c')='z','another topic is not affected';

 ASSERT simulation.store_lesson_labs('lesson-labs','1','{"a":["z"]}')='unknown','the lab has another topic';
 ASSERT simulation.store_lesson_labs('lesson-labs','1','{"missing":["x"]}')='unknown';
 ASSERT simulation.store_lesson_labs('lesson-labs','1','{"a":"x"}')='invalid';
 ASSERT simulation.store_lesson_labs('lesson-labs','2','{}')='invalid';
 ASSERT pg_temp.labs('b')='y','a refused list changes nothing';

 ASSERT simulation.store_lesson_labs('lesson-labs','1','{"a":["x"],"b":["x","y"]}')='stored';
 ASSERT pg_temp.labs('a')='x' AND pg_temp.labs('b')='x,y','a new list replaces the old one';
 ASSERT NOT EXISTS(SELECT FROM information_schema.role_table_grants
  WHERE grantee='PUBLIC' AND table_schema='simulation' AND table_name IN ('lesson_lab_link','lesson_lab'));
END
$test$;
ROLLBACK;

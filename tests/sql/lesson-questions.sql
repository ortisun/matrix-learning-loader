\set ON_ERROR_STOP on
-- ADR 0035: a lesson shows the questions listed for it. An objective without
-- any list keeps offering all of its questions to every lesson.
BEGIN;
INSERT INTO catalog.program(program_id,name,listed) VALUES('lesson-questions','Lesson questions fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES('lesson-questions','1','{
 "program":"lesson-questions","version":"1","domains":[{"id":"d","objectives":[
  {"id":"listed","competency":"Listed"},{"id":"open","competency":"Open"}]}]}');

INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
SELECT 'lesson-questions','1',objective,lesson,1,'en-US',lesson,'Body',ARRAY['https://example.test/source']
FROM (VALUES('listed','first'),('listed','second'),('listed','bare'),('open','alone')) AS l(objective,lesson);
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,revision,locale,rationale)
SELECT program_id,curriculum_version,lesson_id,revision,locale,'Synthetic lesson'
FROM content.lesson WHERE program_id='lesson-questions';

INSERT INTO assessment.item_version(program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references)
SELECT 'lesson-questions','1',objective,item,1,'en-US',item,
 '[{"id":"a","text":"A"},{"id":"b","text":"B"}]'::jsonb,'single-choice-exact/1',ARRAY['https://example.test/source']
FROM (VALUES('listed','q1'),('listed','q2'),('listed','q3'),('open','q4')) AS q(objective,item);
INSERT INTO assessment.item_key(program_id,curriculum_version,objective_id,item_id,revision,locale,correct_option_id,correct_feedback,incorrect_feedback)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'a','Right','Wrong'
FROM assessment.item_version WHERE program_id='lesson-questions';
INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,rationale)
SELECT program_id,curriculum_version,objective_id,item_id,revision,locale,'Synthetic question'
FROM assessment.item_version WHERE program_id='lesson-questions';

CREATE FUNCTION pg_temp.shown(lesson text) RETURNS text LANGUAGE sql AS $$
 SELECT coalesce(string_agg(prompt.item_id,',' ORDER BY prompt.position,prompt.item_id),'')
 FROM assessment.lesson_prompt AS prompt JOIN content.approved_edition AS edition USING(edition_id)
 WHERE (edition.program_id,edition.lesson_id)=('lesson-questions',lesson)
$$;

DO $test$
BEGIN
 ASSERT pg_temp.shown('first')='q1,q2,q3' AND pg_temp.shown('bare')='q1,q2,q3','no list: the whole topic';

 ASSERT assessment.store_lesson_items('lesson-questions','1','{"first":["q3","q1"],"second":["q1"]}')='stored';
 ASSERT pg_temp.shown('first')='q3,q1','the listed order is kept';
 ASSERT pg_temp.shown('second')='q1','two lessons may share a question';
 ASSERT pg_temp.shown('bare')='','a listed topic shows only what is listed';
 ASSERT pg_temp.shown('alone')='q4','another topic is not affected';

 ASSERT assessment.store_lesson_items('lesson-questions','1','{"first":["q4"]}')='unknown','the question has another topic';
 ASSERT assessment.store_lesson_items('lesson-questions','1','{"missing":["q1"]}')='unknown';
 ASSERT assessment.store_lesson_items('lesson-questions','1','{"first":"q1"}')='invalid';
 ASSERT assessment.store_lesson_items('lesson-questions','2','{}')='invalid';
 ASSERT pg_temp.shown('first')='q3,q1','a refused map changes nothing';

 ASSERT assessment.store_lesson_items('lesson-questions','1','{"second":["q2"]}')='stored';
 ASSERT pg_temp.shown('first')='' AND pg_temp.shown('second')='q2','a new map replaces the old one';
 ASSERT NOT EXISTS(SELECT FROM information_schema.role_table_grants
  WHERE grantee='PUBLIC' AND table_schema='assessment' AND table_name IN ('lesson_item','lesson_prompt'));
END
$test$;
ROLLBACK;

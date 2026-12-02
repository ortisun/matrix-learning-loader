\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.la_learner', :'learner_token', true) AS learner_token \gset
SELECT set_config('test.la_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.la_reviewer', :'reviewer_token', true) AS reviewer_token \gset

DO $test$
DECLARE draft uuid; approved uuid; svg bytea:=convert_to('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>','UTF8');
BEGIN
 ASSERT has_function_privilege('web_test','content.read_lesson_asset(text,uuid,text)','EXECUTE');
 ASSERT NOT has_function_privilege('web_test','content.attach_lesson_asset(uuid,text,text,bytea)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','content.asset','SELECT');

 INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls)
 VALUES('cks','1.37','cluster-hardening-1','qa-figure',1,'en-US','Figure fixture','![A](asset:fig.svg)',ARRAY['https://kubernetes.io/docs/']),
       ('cks','1.37','cluster-hardening-1','qa-figure',2,'en-US','Figure fixture','![A](asset:fig.svg)',ARRAY['https://kubernetes.io/docs/']);
 SELECT edition_id INTO STRICT approved FROM content.lesson WHERE lesson_id='qa-figure' AND revision=1;
 SELECT edition_id INTO STRICT draft FROM content.lesson WHERE lesson_id='qa-figure' AND revision=2;

 ASSERT content.attach_lesson_asset(approved,'fig.svg','image/svg+xml',svg)='created';
 ASSERT content.attach_lesson_asset(approved,'fig.svg','image/svg+xml',svg)='replayed';
 ASSERT content.attach_lesson_asset(approved,'fig.svg','image/svg+xml',svg||'x'::bytea)='conflict';
 ASSERT content.attach_lesson_asset(approved,'../x.svg','image/svg+xml',svg)='invalid';
 ASSERT content.attach_lesson_asset(approved,'fig.png','image/png',svg)='invalid';
 ASSERT content.attach_lesson_asset(approved,'big.svg','image/svg+xml',convert_to(repeat('a',262145),'UTF8'))='invalid';
 ASSERT content.attach_lesson_asset(draft,'fig.svg','image/svg+xml',svg)='created';
 ASSERT (SELECT count(*) FROM content.asset WHERE sha256=encode(digest(svg,'sha256'),'hex'))=1,
  'identical bytes are stored once';

 INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,rationale)
 VALUES('cks','1.37','qa-figure','en-US',1,'Figure fixture');
 ASSERT content.attach_lesson_asset(approved,'late.svg','image/svg+xml',svg)='approved',
  'an approved edition cannot gain figures';
 BEGIN
  UPDATE content.lesson_asset SET name='renamed.svg' WHERE edition_id=approved;
  RAISE EXCEPTION 'figure mapping was mutable' USING ERRCODE='P0192';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;
 PERFORM set_config('test.la_approved',approved::text,true);
 PERFORM set_config('test.la_draft',draft::text,true);
END $test$;

SET LOCAL ROLE web_test;
DO $test$
DECLARE approved uuid:=current_setting('test.la_approved')::uuid; draft uuid:=current_setting('test.la_draft')::uuid;
BEGIN
 ASSERT (SELECT media_type='image/svg+xml' FROM content.read_lesson_asset(current_setting('test.la_learner'),approved,'fig.svg'));
 ASSERT NOT EXISTS(SELECT FROM content.read_lesson_asset(current_setting('test.la_learner'),draft,'fig.svg')),
  'a learner must not read a draft figure';
 ASSERT EXISTS(SELECT FROM content.read_lesson_asset(current_setting('test.la_manager'),draft,'fig.svg'));
 ASSERT EXISTS(SELECT FROM content.read_lesson_asset(current_setting('test.la_reviewer'),draft,'fig.svg'));
 ASSERT NOT EXISTS(SELECT FROM content.read_lesson_asset('short',approved,'fig.svg'));
 ASSERT NOT EXISTS(SELECT FROM content.read_lesson_asset(current_setting('test.la_learner'),approved,'missing.svg'));
END $test$;
RESET ROLE;

ROLLBACK;

\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.blueprint_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.blueprint_learner', :'learner_token', true) AS learner_token \gset

DO $test$
DECLARE
 manager_token text:=current_setting('test.blueprint_manager');
 learner_token text:=current_setting('test.blueprint_learner');
 program_uuid uuid;
 first_item uuid;second_item uuid;unapproved_item uuid;
 blueprint_uuid uuid:=gen_random_uuid();publish_request uuid:=gen_random_uuid();
 withdraw_request uuid:=gen_random_uuid();created_attempt uuid;stored record;
BEGIN
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks' AND listed;
 SELECT item_uuid INTO STRICT first_item FROM assessment.item_version
  WHERE program_id='cks' AND item_id='qa-timed-exam-1' AND locale='pt-BR';
 SELECT item_uuid INTO STRICT second_item FROM assessment.item_version
  WHERE program_id='cks' AND item_id='qa-timed-exam-2' AND locale='pt-BR';
 SELECT v.item_uuid INTO STRICT unapproved_item FROM assessment.item_version v
 LEFT JOIN assessment.approval a USING(program_id,curriculum_version,objective_id,item_id,revision,locale)
 WHERE v.program_id='cks' AND v.curriculum_version='1.37' AND v.locale='pt-BR' AND a.program_id IS NULL
 LIMIT 1;

 ASSERT NOT has_table_privilege('web_test','examination.blueprint','SELECT,INSERT,UPDATE,DELETE');
 ASSERT NOT has_table_privilege('web_test','examination.blueprint_visibility_event','SELECT,INSERT,UPDATE,DELETE');
 ASSERT NOT has_function_privilege('web_test',
  'examination.store_blueprint_draft(uuid,text,text,text,text,integer,smallint,jsonb)','EXECUTE');
 ASSERT NOT has_function_privilege('exam_grader_test','examination.author_blueprints(text,uuid)','EXECUTE');

 SET LOCAL ROLE web_test;
 BEGIN
  PERFORM examination.author_blueprints(learner_token,program_uuid);
  RAISE EXCEPTION 'an ordinary learner read authored blueprints';
 EXCEPTION WHEN insufficient_privilege THEN NULL;END;
 ASSERT examination.author_create_blueprint(learner_token,program_uuid,blueprint_uuid,'1.37','pt-BR',
  'Synthetic blueprint studio',900,'strict-theory-closed-book/1',7250::smallint,
  ARRAY[second_item,first_item])='forbidden';
 ASSERT examination.author_create_blueprint(manager_token,program_uuid,gen_random_uuid(),'1.37','pt-BR',
  'Unapproved question',900,'timed-practice/1',NULL,ARRAY[unapproved_item])='invalid';
 ASSERT examination.author_create_blueprint(manager_token,program_uuid,gen_random_uuid(),'1.37','en-US',
  'Wrong locale',900,'timed-practice/1',NULL,ARRAY[first_item])='invalid';
 ASSERT examination.author_create_blueprint(manager_token,program_uuid,gen_random_uuid(),'1.37','pt-BR',
  'Duplicate question',900,'timed-practice/1',NULL,ARRAY[first_item,first_item])='invalid';
 ASSERT examination.author_create_blueprint(manager_token,program_uuid,blueprint_uuid,'1.37','pt-BR',
  'Synthetic blueprint studio',900,'strict-theory-closed-book/1',7250::smallint,
  ARRAY[second_item,first_item])='created';
 ASSERT examination.author_create_blueprint(manager_token,program_uuid,blueprint_uuid,'1.37','pt-BR',
  'Synthetic blueprint studio',900,'strict-theory-closed-book/1',7250::smallint,
  ARRAY[second_item,first_item])='replayed';
 ASSERT examination.author_create_blueprint(manager_token,program_uuid,blueprint_uuid,'1.37','pt-BR',
  'Synthetic blueprint studio',900,'strict-theory-closed-book/1',7250::smallint,
  ARRAY[first_item,second_item])='conflict';
 ASSERT EXISTS (SELECT FROM examination.author_blueprints(manager_token,program_uuid)
  WHERE blueprint_id=blueprint_uuid AND item_count=2);
 SELECT * INTO STRICT stored FROM examination.author_blueprint(manager_token,program_uuid,blueprint_uuid);
 ASSERT stored.visibility_version=0 AND NOT stored.ever_released AND NOT stored.available
  AND stored.duration_seconds=900 AND stored.objective_minimum_bps=7250
  AND stored.access_profile='strict-theory-closed-book/1' AND stored.item_count=2;
 ASSERT (SELECT array_agg(item_uuid ORDER BY ordinal) FROM
  examination.author_blueprint_items(manager_token,program_uuid,blueprint_uuid))=ARRAY[second_item,first_item];
 ASSERT NOT EXISTS (SELECT FROM examination.author_blueprint(manager_token,gen_random_uuid(),blueprint_uuid));
 ASSERT NOT EXISTS (SELECT FROM examination.author_blueprint_candidates(manager_token,program_uuid,'1.37','pt-BR')
  WHERE item_uuid=unapproved_item);
 ASSERT NOT EXISTS (SELECT FROM examination.list_blueprints_with_profile(learner_token,'pt-BR')
  WHERE blueprint_id=blueprint_uuid);
 ASSERT examination.author_set_blueprint_availability(learner_token,program_uuid,blueprint_uuid,0,
  publish_request,true,'Synthetic independent publishing decision')='forbidden';
 RESET ROLE;

 -- An approval can change after composition. The draft request still replays,
 -- but publication must use the currently approved question revisions.
 BEGIN
  DELETE FROM assessment.approval a USING assessment.item_version v
  WHERE v.item_uuid=second_item
   AND (a.program_id,a.curriculum_version,a.objective_id,a.item_id,a.revision,a.locale)
     =(v.program_id,v.curriculum_version,v.objective_id,v.item_id,v.revision,v.locale);
  SET LOCAL ROLE web_test;
  ASSERT examination.author_create_blueprint(manager_token,program_uuid,blueprint_uuid,'1.37','pt-BR',
   'Synthetic blueprint studio',900,'strict-theory-closed-book/1',7250::smallint,
   ARRAY[second_item,first_item])='replayed';
  ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,0,
   publish_request,true,'Synthetic independent publishing decision')='needs_approval';
  RESET ROLE;
  RAISE EXCEPTION 'restore the approval fixture' USING ERRCODE='P0174';
 EXCEPTION WHEN SQLSTATE 'P0174' THEN NULL;END;

 UPDATE catalog.program SET listed=false WHERE public_id=program_uuid;
 SET LOCAL ROLE web_test;
 ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,0,
  publish_request,true,'Synthetic independent publishing decision')='program_unlisted';
 RESET ROLE;
 UPDATE catalog.program SET listed=true WHERE public_id=program_uuid;

 SET LOCAL ROLE web_test;
 ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,0,
  publish_request,true,'Synthetic independent publishing decision')='changed';
 ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,0,
  publish_request,true,'Synthetic independent publishing decision')='replayed';
 ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,0,
  publish_request,false,'Synthetic independent publishing decision')='conflict';
 ASSERT EXISTS (SELECT FROM examination.list_blueprints_with_profile(learner_token,'pt-BR')
  WHERE blueprint_id=blueprint_uuid);
 SELECT attempt_id INTO STRICT created_attempt FROM examination.start_attempt(learner_token,blueprint_uuid)
  WHERE status='created';
 ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,1,
  withdraw_request,false,'Synthetic withdrawal decision')='changed';
 ASSERT examination.author_set_blueprint_availability(manager_token,program_uuid,blueprint_uuid,0,
  gen_random_uuid(),true,'A stale page cannot relist the blueprint')='stale';
 SELECT * INTO STRICT stored FROM examination.author_blueprint(manager_token,program_uuid,blueprint_uuid);
 ASSERT stored.visibility_version=2 AND stored.ever_released AND NOT stored.available;
 ASSERT (SELECT status FROM examination.start_attempt(learner_token,blueprint_uuid))='replayed';
 ASSERT (SELECT status FROM examination.start_attempt(manager_token,blueprint_uuid))='not_found';
 ASSERT EXISTS (SELECT FROM examination.read_attempt_with_profile(learner_token,created_attempt));
 RESET ROLE;

 ASSERT (SELECT count(*) FROM examination.browser_blueprint_author_event
  WHERE blueprint_id=blueprint_uuid AND item_uuids=ARRAY[second_item,first_item])=1;
 ASSERT (SELECT array_agg(new_available ORDER BY visibility_version)
  FROM examination.blueprint_visibility_event WHERE blueprint_id=blueprint_uuid)=ARRAY[true,false];
 BEGIN
  UPDATE examination.blueprint_visibility_event SET rationale='Altered publication record'
   WHERE request_id=publish_request;
  RAISE EXCEPTION 'the publishing audit accepted a retrospective edit';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;END;

 BEGIN
  UPDATE examination.blueprint SET title='Unexpected replacement' WHERE id=blueprint_uuid;
  RAISE EXCEPTION 'withdrawal allowed a released blueprint to be edited';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;END;

 UPDATE examination.blueprint SET available=true WHERE id=blueprint_uuid;
 ASSERT (SELECT visibility_version FROM examination.blueprint WHERE id=blueprint_uuid)=3;
END
$test$;

ROLLBACK;

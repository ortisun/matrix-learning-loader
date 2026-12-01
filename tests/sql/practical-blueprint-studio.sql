\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.pbs_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.pbs_learner', :'learner_token', true) AS learner_token \gset

DO $test$
DECLARE
 manager_token text:=current_setting('test.pbs_manager');
 learner_token text:=current_setting('test.pbs_learner');
 manager record; program_uuid uuid; edition uuid; scenario_uuid uuid; fingerprint text;
 blueprint uuid:=gen_random_uuid(); unlisted_blueprint uuid:=gen_random_uuid();
 closed_book_blueprint uuid:=gen_random_uuid();
 publish_request uuid:=gen_random_uuid(); withdraw_request uuid:=gen_random_uuid();
 owned_attempt_uuid uuid; stored record; candidate record;
BEGIN
 SELECT * INTO STRICT manager FROM identity.resolve_session(manager_token);
 ASSERT EXISTS(SELECT FROM identity.platform_catalog_manager m
  WHERE (m.tenant_id,m.user_id)=(manager.tenant_id,manager.user_id));
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
 SELECT lesson.edition_id INTO STRICT edition
 FROM content.approved_edition lesson
 WHERE lesson.program_id='cks' AND lesson.curriculum_version='1.37'
  AND lesson.lesson_id='qa-reader' AND lesson.locale='pt-BR';
 SELECT source.id,encode(digest(source.specification::text,'sha256'),'hex')
 INTO STRICT scenario_uuid,fingerprint FROM simulation.scenario source
 WHERE source.approved AND source.program_id='cks' AND source.curriculum_version='1.37'
  AND source.objective_id='cluster-hardening-1'
  AND source.specification->>'id'='qa-integrity';
 ASSERT EXISTS(SELECT FROM simulation.terminal_profile profile
  WHERE profile.scenario_fingerprint=decode(fingerprint,'hex'));

 ASSERT has_function_privilege('web_test',
  'examination.author_practical_blueprints(text,uuid)','EXECUTE');
 ASSERT has_function_privilege('web_test',
  'examination.author_create_practical_blueprint(text,uuid,uuid,text,text,uuid,uuid,text,text,integer)','EXECUTE');
 ASSERT has_function_privilege('web_test',
  'examination.author_set_practical_blueprint_availability(text,uuid,uuid,bigint,uuid,boolean,text)','EXECUTE');
 ASSERT has_function_privilege('web_test',
  'examination.author_create_practical_blueprint_with_profile(text,uuid,uuid,text,text,uuid,uuid,text,text,integer,text)','EXECUTE');
 ASSERT has_function_privilege('web_test',
  'examination.author_practical_blueprints_with_profile(text,uuid)','EXECUTE');
 ASSERT has_function_privilege('web_test',
  'examination.author_practical_blueprint_with_profile(text,uuid,uuid)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test',
  'examination.browser_practical_blueprint_author_event','SELECT,INSERT,UPDATE,DELETE');
 ASSERT NOT has_table_privilege('web_test',
  'examination.practical_blueprint_visibility_event','SELECT,INSERT,UPDATE,DELETE');
 ASSERT NOT has_table_privilege('web_test','examination.practical_blueprint','SELECT,INSERT,UPDATE,DELETE');
 ASSERT NOT has_function_privilege('web_test',
  'examination.lock_practical_blueprint_input(uuid,uuid,boolean)','EXECUTE');
 ASSERT NOT has_function_privilege('exam_grader_test',
  'examination.author_practical_blueprints(text,uuid)','EXECUTE');

 SET LOCAL ROLE web_test;
 BEGIN
  PERFORM examination.author_practical_blueprints(learner_token,program_uuid);
  RAISE EXCEPTION 'ordinary learner read the practical author register';
 EXCEPTION WHEN insufficient_privilege THEN NULL; END;
 ASSERT examination.author_create_practical_blueprint(
  learner_token,program_uuid,blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Synthetic practical studio',60)='forbidden';
 ASSERT examination.author_create_practical_blueprint_with_profile(
  manager_token,program_uuid,gen_random_uuid(),'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Theory profile',60,'strict-theory-closed-book/1')='invalid';
 ASSERT examination.author_create_practical_blueprint_with_profile(
  manager_token,program_uuid,gen_random_uuid(),'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Missing profile',60,NULL)='invalid';
 ASSERT examination.author_create_practical_blueprint(
  'short',program_uuid,blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Synthetic practical studio',60)='unauthenticated';
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,gen_random_uuid(),'1.37','pt-BR',edition,scenario_uuid,
  repeat('A',64),'Invalid fingerprint',60)='invalid';
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,gen_random_uuid(),'1.37','pt-BR',edition,scenario_uuid,
  repeat('0',64),'Wrong fingerprint',60)='needs_approval';
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,gen_random_uuid(),'1.37','en-US',edition,scenario_uuid,
  fingerprint,'Wrong exact scope',60)='not_found';

 SELECT * INTO STRICT candidate FROM examination.author_practical_blueprint_candidates(
  manager_token,program_uuid,'1.37','pt-BR') c
 WHERE c.edition_id=edition AND c.scenario_id=scenario_uuid;
 ASSERT candidate.edition_title='Synthetic reading fixture'
  AND candidate.objective_id='cluster-hardening-1'
  AND candidate.scenario_title='Synthetic practical assessment'
  AND candidate.scenario_fingerprint=fingerprint AND candidate.ttl_seconds=120;

 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Synthetic practical studio',60)='created';
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Synthetic practical studio',60)='replayed';
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Changed replay',60)='conflict';
 SELECT * INTO STRICT stored FROM examination.author_practical_blueprint(
  manager_token,program_uuid,blueprint);
 ASSERT stored.blueprint_id=blueprint AND stored.curriculum_version='1.37'
  AND stored.language='pt-BR' AND stored.edition_id=edition
  AND stored.edition_title='Synthetic reading fixture' AND stored.edition_revision=1
  AND stored.objective_id='cluster-hardening-1' AND stored.scenario_id=scenario_uuid
  AND stored.scenario_title='Synthetic practical assessment'
  AND stored.scenario_fingerprint=fingerprint AND stored.duration_seconds=60
  AND NOT stored.available AND NOT stored.ever_released
  AND stored.visibility_version=0 AND stored.eligible AND stored.last_rationale IS NULL;
 ASSERT (SELECT access_profile='timed-practice/1' FROM examination.author_practical_blueprint_with_profile(
  manager_token,program_uuid,blueprint)),'the original entry point creates timed practice';

 -- A closed-book draft records its profile in the author event and the pinned
 -- blueprint. Replay compares it like every other identity field.
 ASSERT examination.author_create_practical_blueprint_with_profile(
  manager_token,program_uuid,closed_book_blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Closed-book practical studio',60,'strict-practical-closed-book/1')='created';
 ASSERT examination.author_create_practical_blueprint_with_profile(
  manager_token,program_uuid,closed_book_blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Closed-book practical studio',60,'strict-practical-closed-book/1')='replayed';
 ASSERT examination.author_create_practical_blueprint_with_profile(
  manager_token,program_uuid,closed_book_blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Closed-book practical studio',60,'timed-practice/1')='conflict';
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,closed_book_blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
  'Closed-book practical studio',60)='conflict';
 ASSERT (SELECT access_profile='strict-practical-closed-book/1'
  FROM examination.author_practical_blueprint_with_profile(manager_token,program_uuid,closed_book_blueprint));
 ASSERT (SELECT array_agg(access_profile ORDER BY access_profile)
  FROM examination.author_practical_blueprints_with_profile(manager_token,program_uuid)
  WHERE blueprint_id IN (blueprint,closed_book_blueprint))
  =ARRAY['strict-practical-closed-book/1','timed-practice/1'];
 ASSERT (SELECT count(*) FROM examination.author_practical_blueprints_with_profile(manager_token,program_uuid))
  =(SELECT count(*) FROM examination.author_practical_blueprints(manager_token,program_uuid));
 ASSERT EXISTS(SELECT FROM examination.author_practical_blueprints(manager_token,program_uuid)
  WHERE blueprint_id=blueprint);
 ASSERT NOT EXISTS(SELECT FROM examination.author_practical_blueprint(
  manager_token,gen_random_uuid(),blueprint));
 ASSERT NOT EXISTS(SELECT FROM examination.list_practical_blueprints(learner_token,'pt-BR')
  WHERE blueprint_id=blueprint);
 RESET ROLE;

 ASSERT (SELECT specification_hash=decode(fingerprint,'hex')
  AND specification=(SELECT specification FROM simulation.scenario WHERE id=scenario_uuid)
  FROM examination.practical_blueprint WHERE id=blueprint);
 ASSERT (SELECT count(*)=1 FROM examination.browser_practical_blueprint_author_event
  WHERE request_id=blueprint AND blueprint_id=blueprint
   AND actor_tenant_id=manager.tenant_id AND actor_user_id=manager.user_id);
 ASSERT (SELECT event.access_profile='strict-practical-closed-book/1'
   AND configured.access_profile='strict-practical-closed-book/1'
  FROM examination.browser_practical_blueprint_author_event AS event
  JOIN examination.practical_blueprint AS configured ON configured.id=event.blueprint_id
  WHERE event.request_id=closed_book_blueprint);
 BEGIN
  UPDATE examination.browser_practical_blueprint_author_event
  SET access_profile='timed-practice/1' WHERE request_id=closed_book_blueprint;
  RAISE EXCEPTION 'author profile accepted mutation';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;

 -- Replay is exact request history, even if current source eligibility changes.
 BEGIN
  UPDATE simulation.scenario SET specification=specification||'{"mutated":true}' WHERE id=scenario_uuid;
  SET LOCAL ROLE web_test;
  ASSERT examination.author_create_practical_blueprint(
   manager_token,program_uuid,blueprint,'1.37','pt-BR',edition,scenario_uuid,fingerprint,
   'Synthetic practical studio',60)='replayed';
  ASSERT NOT (SELECT eligible FROM examination.author_practical_blueprint(
   manager_token,program_uuid,blueprint));
  ASSERT examination.author_set_practical_blueprint_availability(
   manager_token,program_uuid,blueprint,0,publish_request,true,
   'Reviewed exact source for release')='needs_approval';
  RESET ROLE;
  RAISE EXCEPTION 'restore exact scenario fixture' USING ERRCODE='P0176';
 EXCEPTION WHEN SQLSTATE 'P0176' THEN NULL; END;

 -- Catalog listing is not source eligibility: drafts are allowed while unlisted,
 -- but a release decision has a separate listing gate.
 UPDATE catalog.program SET listed=false WHERE public_id=program_uuid;
 SET LOCAL ROLE web_test;
 ASSERT EXISTS(SELECT FROM examination.author_practical_blueprint_candidates(
  manager_token,program_uuid,'1.37','pt-BR')
  WHERE edition_id=edition AND scenario_id=scenario_uuid);
 ASSERT examination.author_create_practical_blueprint(
  manager_token,program_uuid,unlisted_blueprint,'1.37','pt-BR',edition,scenario_uuid,
  fingerprint,'Unlisted course draft',60)='created';
 ASSERT (SELECT eligible FROM examination.author_practical_blueprint(
  manager_token,program_uuid,unlisted_blueprint));
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,0,publish_request,true,
  'Reviewed exact source for release')='program_unlisted';
 RESET ROLE;
 UPDATE catalog.program SET listed=true WHERE public_id=program_uuid;

 SET LOCAL ROLE web_test;
 ASSERT examination.author_set_practical_blueprint_availability(
  learner_token,program_uuid,blueprint,0,publish_request,true,
  'Reviewed exact source for release')='forbidden';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,0,gen_random_uuid(),true,' ')='invalid';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,0,publish_request,true,
  'Reviewed exact source for release')='changed';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,0,publish_request,true,
  'Reviewed exact source for release')='replayed';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,0,publish_request,false,
  'Reviewed exact source for release')='conflict';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,1,gen_random_uuid(),true,
  'Already available')='no_change';
 ASSERT EXISTS(SELECT FROM examination.list_practical_blueprints(learner_token,'pt-BR')
  WHERE blueprint_id=blueprint AND attempt_id IS NULL);
 SELECT attempt_id INTO STRICT owned_attempt_uuid FROM examination.start_practical_attempt(
  learner_token,blueprint) WHERE status='created';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,1,withdraw_request,false,
  'Withdraw after learner start')='changed';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,1,gen_random_uuid(),false,
  'Stale concurrent withdrawal')='stale';
 ASSERT examination.author_set_practical_blueprint_availability(
  manager_token,program_uuid,blueprint,0,publish_request,true,
  'Reviewed exact source for release')='replayed';
 SELECT * INTO STRICT stored FROM examination.author_practical_blueprint(
  manager_token,program_uuid,blueprint);
 ASSERT stored.visibility_version=2 AND stored.ever_released AND NOT stored.available
  AND stored.eligible AND stored.last_rationale='Withdraw after learner start';
 ASSERT (SELECT status FROM examination.start_practical_attempt(learner_token,blueprint))='replayed';
 ASSERT (SELECT status FROM examination.start_practical_attempt(manager_token,blueprint))='not_found';
 ASSERT EXISTS(SELECT FROM examination.read_practical_attempt(learner_token,owned_attempt_uuid));
 RESET ROLE;

 ASSERT (SELECT array_agg(new_available ORDER BY visibility_version)
  FROM examination.practical_blueprint_visibility_event
  WHERE blueprint_id=blueprint)=ARRAY[true,false];
 ASSERT (SELECT array_agg(rationale ORDER BY visibility_version)
  FROM examination.practical_blueprint_visibility_event
  WHERE blueprint_id=blueprint)=ARRAY['Reviewed exact source for release','Withdraw after learner start'];
 BEGIN
  UPDATE examination.practical_blueprint_visibility_event
  SET rationale='Retrospective change' WHERE request_id=withdraw_request;
  RAISE EXCEPTION 'visibility audit accepted mutation';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;
 BEGIN
  UPDATE examination.browser_practical_blueprint_author_event
  SET title='Retrospective change' WHERE request_id=blueprint;
  RAISE EXCEPTION 'author audit accepted mutation';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;
 BEGIN
  UPDATE examination.practical_blueprint SET title='Retrospective change' WHERE id=blueprint;
  RAISE EXCEPTION 'practical blueprint identity accepted mutation';
 EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL; END;
 UPDATE examination.practical_blueprint SET available=false WHERE id=blueprint;
 ASSERT (SELECT visibility_version=2 FROM examination.practical_blueprint WHERE id=blueprint);
END $test$;

ROLLBACK;

\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE qualification_upgrade_test NOLOGIN;
GRANT USAGE ON SCHEMA simulation TO qualification_upgrade_test;
GRANT EXECUTE ON FUNCTION simulation.scenario_qualification_input(uuid),
 simulation.record_scenario_qualification(uuid,text,jsonb)
TO qualification_upgrade_test;
CREATE ROLE qualification_upgrade_operator NOLOGIN;
GRANT USAGE ON SCHEMA simulation TO qualification_upgrade_operator;
GRANT SELECT(id),UPDATE(approved) ON simulation.scenario
TO qualification_upgrade_operator;

DO $assertions$
DECLARE
 active uuid := '78000000-0000-4000-8000-000000000031';
 withdrawn uuid := '78000000-0000-4000-8000-000000000032';
 cancelled uuid := '78000000-0000-4000-8000-000000000033';
 blueprint uuid := '78000000-0000-4000-8000-000000000041';
 historical_attempt uuid;
 input record;
 active_report jsonb;
 cancelled_input record;
 cancelled_report jsonb;
 withdrawn_document jsonb;
 withdrawn_digest text;
 withdrawn_report jsonb;
BEGIN
 ASSERT NOT has_table_privilege(
  'qualification_upgrade_test','simulation.scenario','SELECT,INSERT,UPDATE,DELETE'
 );
 ASSERT NOT has_table_privilege(
  'qualification_upgrade_test','simulation.browser_scenario_qualification_event',
  'SELECT,INSERT,UPDATE,DELETE'
 );
 ASSERT NOT has_table_privilege(
  'qualification_upgrade_test','simulation.browser_scenario_qualification_hold',
  'SELECT,INSERT,UPDATE,DELETE'
 );
 ASSERT NOT has_table_privilege(
  'qualification_upgrade_operator','simulation.browser_scenario_qualification_event',
  'SELECT,INSERT,UPDATE,DELETE'
 );
 ASSERT NOT has_table_privilege(
  'qualification_upgrade_operator','simulation.browser_scenario_qualification_hold',
  'SELECT,INSERT,UPDATE,DELETE'
 );

 SELECT id INTO STRICT historical_attempt
 FROM simulation.attempt WHERE practical_blueprint_id=blueprint
  AND learner_id='78000000-0000-4000-8000-000000000013';
 ASSERT NOT (SELECT approved FROM simulation.scenario WHERE id=active),
  '0078 must put an old public browser approval on qualification hold';
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_hold
  WHERE scenario_id=active)=1;
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_hold
  WHERE scenario_id=cancelled)=1;
 ASSERT (SELECT cancelled_at IS NULL
  FROM simulation.browser_scenario_qualification_hold WHERE scenario_id=cancelled),
  'the pending legacy hold must begin active';
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_review_event
  WHERE scenario_id=active)=1,
  'the immutable human review must survive the qualification cutover';
 ASSERT simulation.visible_scenario_qualification_status(repeat('81',32),active)
  ='legacy_hold';
 ASSERT simulation.visible_scenario_qualification_status(repeat('82',32),active)
  ='legacy_hold';
 ASSERT simulation.visible_scenario_qualification_status(repeat('81',32),cancelled)
  ='legacy_hold';
 ASSERT NOT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=active);
 ASSERT NOT examination.practical_blueprint_is_eligible(blueprint);

 -- Existing review and learner ownership replay before current eligibility.
 ASSERT simulation.approve_browser_scenario(
  repeat('82',32),active,simulation.scenario_material_digest(active),
  'Legacy exact review retained during qualification.'
 )='replayed';
 ASSERT NOT (SELECT approved FROM simulation.scenario WHERE id=active),
  'historical review replay must not bypass the qualification hold';
 ASSERT (SELECT attempt_id FROM examination.start_practical_attempt(
  repeat('83',32),blueprint
 ) WHERE status='replayed')=historical_attempt;
 ASSERT EXISTS(
  SELECT FROM examination.read_practical_attempt(repeat('83',32),historical_attempt)
 ), 'the held scenario must not strand its already admitted attempt';
 ASSERT (SELECT status FROM examination.start_practical_attempt(
  repeat('84',32),blueprint
 ))='not_found', 'qualification hold must block new practical admission';

 SET LOCAL ROLE qualification_upgrade_test;
 SELECT * INTO STRICT input FROM simulation.scenario_qualification_input(active);
 active_report:=jsonb_build_object(
  'contract','container-artifact-integrity/v1',
  'evaluator','artifact-integrity/1',
  'scenario',(input.document::jsonb)->>'id',
  'version',((input.document::jsonb)->>'version')::integer,
  'scenario_fingerprint',encode(
   public.digest(convert_to(input.document,'UTF8'),'sha256'),'hex'
  ),
  'image','alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf',
  'case_count',5,'maximum',100,
  'variants',jsonb_build_array(jsonb_build_object(
   'id','default',
   'seeds','["11111111-1111-4111-8111-111111111111",
             "22222222-2222-4222-8222-222222222222",
             "33333333-3333-4333-8333-333333333333",
             "44444444-4444-4444-8444-444444444444",
             "55555555-5555-4555-8555-555555555555"]'::jsonb,
   'initial_score',0,'incorrect_score',0,'partial_score',70,
   'reference_score',100,'alternative_score',100,
   'isolation_verified',true,'trusted_input_protected',true,
   'resource_limits_verified',true,'cleanup_verified',true
  ))
 );
 ASSERT simulation.record_scenario_qualification(
  active,input.material_digest,active_report
 )='created';
 RESET ROLE;

 ASSERT (SELECT approved FROM simulation.scenario WHERE id=active),
  'an exact trusted pass must reactivate the held review';
 ASSERT NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_hold WHERE scenario_id=active
 );
 ASSERT simulation.visible_scenario_qualification_status(repeat('81',32),active)
  ='passed';
 ASSERT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=active);
 ASSERT examination.practical_blueprint_is_eligible(blueprint);
 ASSERT (SELECT status FROM examination.start_practical_attempt(
  repeat('84',32),blueprint
 ))='created', 'exact qualification must permit new practical admission';

 -- The worker may have read an exact held input when an operator retires it.
 -- That explicit false-to-false update cancels the hold and fences completion.
 SET LOCAL ROLE qualification_upgrade_test;
 SELECT * INTO STRICT cancelled_input
 FROM simulation.scenario_qualification_input(cancelled);
 cancelled_report:=jsonb_build_object(
  'contract','container-artifact-integrity/v1',
  'evaluator','artifact-integrity/1',
  'scenario',(cancelled_input.document::jsonb)->>'id',
  'version',((cancelled_input.document::jsonb)->>'version')::integer,
  'scenario_fingerprint',encode(
   public.digest(convert_to(cancelled_input.document,'UTF8'),'sha256'),'hex'
  ),
  'image','alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf',
  'case_count',5,'maximum',100,
  'variants',active_report->'variants'
 );
 RESET ROLE;
 SET LOCAL ROLE qualification_upgrade_operator;
 UPDATE simulation.scenario SET approved=false WHERE id=cancelled;
 RESET ROLE;
 SET LOCAL ROLE qualification_upgrade_test;
 ASSERT NOT EXISTS(
  SELECT FROM simulation.scenario_qualification_input(cancelled)
 );
 ASSERT simulation.record_scenario_qualification(
  cancelled,cancelled_input.material_digest,cancelled_report
 )='not_found', 'operator cancellation must fence an in-flight qualification result';
 RESET ROLE;
 ASSERT NOT (SELECT approved FROM simulation.scenario WHERE id=cancelled);
 ASSERT (SELECT cancelled_at IS NOT NULL
  FROM simulation.browser_scenario_qualification_hold WHERE scenario_id=cancelled),
  'operator retirement must leave an auditable cancelled hold';
 ASSERT simulation.visible_scenario_qualification_status(repeat('81',32),cancelled)
  ='withdrawn';
 ASSERT NOT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=cancelled);
 ASSERT NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_event WHERE scenario_id=cancelled
 );

 -- A review retired before 0078 never receives a hold and cannot be revived by
 -- a syntactically valid report constructed for its exact immutable recipe.
 ASSERT NOT (SELECT approved FROM simulation.scenario WHERE id=withdrawn);
 ASSERT NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_hold WHERE scenario_id=withdrawn
 );
 ASSERT simulation.visible_scenario_qualification_status(repeat('81',32),withdrawn)
  ='withdrawn';
 SELECT specification,simulation.scenario_material_digest(id)
 INTO STRICT withdrawn_document,withdrawn_digest
 FROM simulation.scenario WHERE id=withdrawn;
 withdrawn_report:=jsonb_build_object(
  'contract','container-artifact-integrity/v1',
  'evaluator','artifact-integrity/1',
  'scenario',withdrawn_document->>'id',
  'version',(withdrawn_document->>'version')::integer,
  'scenario_fingerprint',encode(
   public.digest(convert_to(withdrawn_document::text,'UTF8'),'sha256'),'hex'
  ),
  'image','alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf',
  'case_count',5,'maximum',100,
  'variants',active_report->'variants'
 );
 SET LOCAL ROLE qualification_upgrade_test;
 ASSERT NOT EXISTS(
  SELECT FROM simulation.scenario_qualification_input(withdrawn)
 );
 ASSERT simulation.record_scenario_qualification(
  withdrawn,withdrawn_digest,withdrawn_report
 )='not_found';
 RESET ROLE;
 ASSERT NOT (SELECT approved FROM simulation.scenario WHERE id=withdrawn);
 ASSERT NOT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=withdrawn);
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_event
  WHERE scenario_id=withdrawn)=0;
END
$assertions$;

ROLLBACK;

\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.queue_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.queue_reviewer', :'reviewer_token', true) AS reviewer_token \gset
SELECT set_config('test.queue_learner', :'learner_token', true) AS learner_token \gset

CREATE ROLE scenario_queue_operator NOLOGIN;
GRANT USAGE ON SCHEMA simulation TO scenario_queue_operator;
GRANT SELECT(id),UPDATE(approved) ON simulation.scenario TO scenario_queue_operator;

CREATE FUNCTION pg_temp.qualification_report(document text)
RETURNS jsonb LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 SELECT jsonb_build_object(
  'contract','container-artifact-integrity/v1',
  'evaluator','artifact-integrity/1',
  'scenario',(document::jsonb)->>'id',
  'version',((document::jsonb)->>'version')::integer,
  'scenario_fingerprint',encode(
   public.digest(convert_to(document,'UTF8'),'sha256'),'hex'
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
 )
$function$;

DO $test$
DECLARE
 manager_token text:=current_setting('test.queue_manager');
 reviewer_token text:=current_setting('test.queue_reviewer');
 learner_token text:=current_setting('test.queue_learner');
 program_uuid uuid;
 success uuid:='79000000-0000-4000-8000-000000000001';
 expired uuid:='79000000-0000-4000-8000-000000000002';
 failure uuid:='79000000-0000-4000-8000-000000000003';
 cancelled uuid:='79000000-0000-4000-8000-000000000004';
 rollback_case uuid:='79000000-0000-4000-8000-000000000005';
 base_document jsonb:='{
  "id":"queue-passive-integrity","version":1,"objective":"cluster-hardening-1",
  "title":"Queue a passive release artifact",
  "instructions":"Compare trusted plain-text release manifests. Never execute either candidate.",
  "source":"https://kubernetes.io/docs/tasks/tools/install-kubectl-linux/#verify-the-binary",
  "files":[
   {"name":"candidate-a.txt","text":"release metadata v1\n"},
   {"name":"candidate-b.txt","text":"release metadata v2\n"}
  ],
  "reference_from":"candidate-b.txt","reference_file":"reference.sha256",
  "criteria":[
   {"path":"release","kind":"matching_bytes","points":70},
   {"path":"checksum","kind":"recorded_digest","points":30}
  ]
 }';
 success_document jsonb;
 expired_document jsonb;
 failure_document jsonb;
 cancelled_document jsonb;
 rollback_document jsonb;
 first_claim record;
 recovered_claim record;
 report jsonb;
BEGIN
 SELECT public_id INTO STRICT program_uuid
 FROM catalog.program WHERE program_id='cks';
 success_document:=jsonb_set(base_document,'{id}','"queue-success-integrity"');
 expired_document:=jsonb_set(base_document,'{id}','"queue-expired-integrity"');
 failure_document:=jsonb_set(base_document,'{id}','"queue-failure-integrity"');
 cancelled_document:=jsonb_set(base_document,'{id}','"queue-cancelled-integrity"');
 rollback_document:=jsonb_set(base_document,'{id}','"queue-rollback-integrity"');

 ASSERT has_function_privilege(
  'qualification_test','simulation.claim_scenario_qualification(uuid)','EXECUTE'
 );
 ASSERT has_function_privilege(
  'qualification_test','simulation.finish_scenario_qualification(uuid,uuid,jsonb)','EXECUTE'
 );
 ASSERT has_function_privilege(
  'qualification_test','simulation.fail_scenario_qualification(uuid,uuid,text)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'qualification_test','simulation.scenario_qualification_input(uuid)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'qualification_test','simulation.record_scenario_qualification(uuid,text,jsonb)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'web_test','simulation.claim_scenario_qualification(uuid)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'web_test','simulation.finish_scenario_qualification(uuid,uuid,jsonb)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'web_test','simulation.fail_scenario_qualification(uuid,uuid,text)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'public','simulation.claim_scenario_qualification(uuid)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'public','simulation.finish_scenario_qualification(uuid,uuid,jsonb)','EXECUTE'
 );
 ASSERT NOT has_function_privilege(
  'public','simulation.fail_scenario_qualification(uuid,uuid,text)','EXECUTE'
 );
 ASSERT NOT has_table_privilege(
  'qualification_test','simulation.browser_scenario_qualification_job',
  'SELECT,INSERT,UPDATE,DELETE'
 );
 ASSERT NOT has_table_privilege(
  'web_test','simulation.browser_scenario_qualification_job',
  'SELECT,INSERT,UPDATE,DELETE'
 );

 SET LOCAL ROLE web_test;
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,success,'1.37','cluster-hardening-1',120,success_document
 )='created';
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,success,'1.37','cluster-hardening-1',120,success_document
 )='replayed';
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,expired,'1.37','cluster-hardening-1',120,expired_document
 )='created';
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,failure,'1.37','cluster-hardening-1',120,failure_document
 )='created';
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,cancelled,'1.37','cluster-hardening-1',120,cancelled_document
 )='created';
 ASSERT simulation.visible_scenario_qualification_status(manager_token,success)='pending';
 ASSERT simulation.visible_scenario_qualification_status(reviewer_token,success)='pending';
 ASSERT simulation.visible_scenario_qualification_status(learner_token,success) IS NULL;
 RESET ROLE;
 ASSERT (SELECT count(*) FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id=success)=1, 'exact author replay must not duplicate a queue job';
 ASSERT (SELECT state='queued' AND attempts=0 AND lease_token IS NULL
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=success);

 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim
 FROM simulation.claim_scenario_qualification(success);
 ASSERT first_claim.scenario_id=success
  AND first_claim.lease_token IS NOT NULL
  AND first_claim.document::jsonb=success_document;
 RESET ROLE;
 ASSERT (SELECT state='running' AND attempts=1
          AND lease_token=first_claim.lease_token
          AND lease_expires_at BETWEEN clock_timestamp()+interval '5 minutes 50 seconds'
                                   AND clock_timestamp()+interval '6 minutes 10 seconds'
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=success),
  'claim must issue one bounded six-minute lease';
 ASSERT (SELECT (backlog.ready_count,backlog.waiting_count,backlog.in_flight_count)=(
   count(*) FILTER (WHERE (job.state IN ('queued','retry') AND job.next_try_at<=backlog.observed_at)
                       OR (job.state='running' AND job.lease_expires_at<=backlog.observed_at)),
   count(*) FILTER (WHERE job.state IN ('queued','retry') AND job.next_try_at>backlog.observed_at),
   count(*) FILTER (WHERE job.state='running' AND job.lease_expires_at>backlog.observed_at))
  FROM telemetry.worker_queue_backlog() AS backlog
  CROSS JOIN simulation.browser_scenario_qualification_job AS job
  WHERE backlog.workload='scenario_qualification'
  GROUP BY backlog.ready_count,backlog.waiting_count,backlog.in_flight_count),
  'the queue report must classify qualification jobs like the worker';
 report:=pg_temp.qualification_report(first_claim.document);
 SET LOCAL ROLE qualification_test;
 ASSERT simulation.finish_scenario_qualification(
  success,gen_random_uuid(),report
 )='lost';
 ASSERT simulation.finish_scenario_qualification(
  success,first_claim.lease_token,report
 )='completed';
 ASSERT simulation.finish_scenario_qualification(
  success,first_claim.lease_token,report
 )='replayed';
 ASSERT NOT EXISTS(SELECT FROM simulation.claim_scenario_qualification(success));
 RESET ROLE;
 SET LOCAL ROLE web_test;
 ASSERT simulation.visible_scenario_qualification_status(manager_token,success)='passed';
 ASSERT simulation.visible_scenario_qualification_status(reviewer_token,success)='passed';
 ASSERT simulation.visible_scenario_qualification_status(learner_token,success) IS NULL;
 RESET ROLE;

 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim
 FROM simulation.claim_scenario_qualification(expired);
 RESET ROLE;
 ASSERT (SELECT attempts=1 FROM simulation.browser_scenario_qualification_job
  WHERE scenario_id=expired);
 UPDATE simulation.browser_scenario_qualification_job
 SET lease_expires_at=clock_timestamp()-interval '1 second'
 WHERE scenario_id=expired;
 SET LOCAL ROLE qualification_test;
 ASSERT NOT EXISTS(
  SELECT FROM simulation.claim_scenario_qualification(expired)
 ), 'an expired lease must enter bounded delayed retry before recovery';
 RESET ROLE;
 ASSERT (SELECT state='retry' AND attempts=1 AND error_code='provider_timeout'
          AND next_try_at>clock_timestamp()
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=expired);
 ASSERT (SELECT (backlog.ready_count,backlog.waiting_count,backlog.in_flight_count)=(
   count(*) FILTER (WHERE (job.state IN ('queued','retry') AND job.next_try_at<=backlog.observed_at)
                       OR (job.state='running' AND job.lease_expires_at<=backlog.observed_at)),
   count(*) FILTER (WHERE job.state IN ('queued','retry') AND job.next_try_at>backlog.observed_at),
   count(*) FILTER (WHERE job.state='running' AND job.lease_expires_at>backlog.observed_at))
  FROM telemetry.worker_queue_backlog() AS backlog
  CROSS JOIN simulation.browser_scenario_qualification_job AS job
  WHERE backlog.workload='scenario_qualification'
  GROUP BY backlog.ready_count,backlog.waiting_count,backlog.in_flight_count),
  'the queue report must classify qualification jobs like the worker';
 UPDATE simulation.browser_scenario_qualification_job
 SET next_try_at=clock_timestamp()-interval '1 second'
 WHERE scenario_id=expired;
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT recovered_claim
 FROM simulation.claim_scenario_qualification(expired);
 ASSERT recovered_claim.lease_token<>first_claim.lease_token;
 report:=pg_temp.qualification_report(recovered_claim.document);
 ASSERT simulation.finish_scenario_qualification(
  expired,first_claim.lease_token,report
 )='lost', 'an expired lease token must be fenced after recovery';
 ASSERT simulation.finish_scenario_qualification(
  expired,recovered_claim.lease_token,report
 )='completed';
 ASSERT simulation.finish_scenario_qualification(
  expired,recovered_claim.lease_token,report
 )='replayed';
 RESET ROLE;
 ASSERT (SELECT state='completed' AND attempts=2
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=expired);

 -- Invalid provider output consumes an attempt, uses the same delayed retry
 -- policy as transport failure, and cannot later be completed by its old token.
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim
 FROM simulation.claim_scenario_qualification(failure);
 report:=pg_temp.qualification_report(first_claim.document);
 ASSERT simulation.finish_scenario_qualification(
  failure,first_claim.lease_token,jsonb_set(report,'{scenario}','"wrong-scope"')
 )='invalid';
 ASSERT simulation.finish_scenario_qualification(
  failure,first_claim.lease_token,report
 )='lost';
 RESET ROLE;
 ASSERT (SELECT state='retry' AND attempts=1 AND error_code='invalid_report'
          AND next_try_at BETWEEN updated_at+interval '14 seconds'
                              AND updated_at+interval '16 seconds'
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=failure);
 SET LOCAL ROLE web_test;
 ASSERT simulation.visible_scenario_qualification_status(manager_token,failure)='retrying';
 ASSERT simulation.visible_scenario_qualification_status(reviewer_token,failure)='retrying';
 RESET ROLE;
 SET LOCAL ROLE qualification_test;
 ASSERT NOT EXISTS(SELECT FROM simulation.claim_scenario_qualification(failure));
 RESET ROLE;
 UPDATE simulation.browser_scenario_qualification_job
 SET next_try_at=clock_timestamp()-interval '1 second' WHERE scenario_id=failure;
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim
 FROM simulation.claim_scenario_qualification(failure);
 ASSERT simulation.fail_scenario_qualification(
  failure,first_claim.lease_token,'unbounded-provider-error'
 )='invalid';
 ASSERT simulation.fail_scenario_qualification(
  failure,first_claim.lease_token,'provider_failed'
 )='retry';
 ASSERT simulation.fail_scenario_qualification(
  failure,first_claim.lease_token,'provider_failed'
 )='lost';
 RESET ROLE;
 ASSERT (SELECT state='retry' AND attempts=2 AND error_code='provider_failed'
          AND next_try_at BETWEEN updated_at+interval '29 seconds'
                              AND updated_at+interval '31 seconds'
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=failure);
 UPDATE simulation.browser_scenario_qualification_job
 SET next_try_at=clock_timestamp()-interval '1 second' WHERE scenario_id=failure;
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim
 FROM simulation.claim_scenario_qualification(failure);
 ASSERT simulation.fail_scenario_qualification(
  failure,first_claim.lease_token,'provider_timeout'
 )='failed';
 ASSERT NOT EXISTS(SELECT FROM simulation.claim_scenario_qualification(failure));
 RESET ROLE;
 ASSERT (SELECT state='failed' AND attempts=3 AND error_code='provider_timeout'
          AND next_try_at IS NULL AND finished_at IS NOT NULL
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=failure);
 SET LOCAL ROLE web_test;
 ASSERT simulation.visible_scenario_qualification_status(manager_token,failure)='failed';
 ASSERT simulation.visible_scenario_qualification_status(learner_token,failure) IS NULL;
 RESET ROLE;

 -- Explicit operator retirement wins over an in-flight worker and both worker
 -- completion paths report cancellation without restoring the draft.
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim
 FROM simulation.claim_scenario_qualification(cancelled);
 report:=pg_temp.qualification_report(first_claim.document);
 RESET ROLE;
 SET LOCAL ROLE scenario_queue_operator;
 UPDATE simulation.scenario SET approved=false WHERE id=cancelled;
 RESET ROLE;
 SET LOCAL ROLE qualification_test;
 ASSERT simulation.finish_scenario_qualification(
  cancelled,first_claim.lease_token,report
 )='cancelled';
 ASSERT simulation.fail_scenario_qualification(
  cancelled,first_claim.lease_token,'provider_failed'
 )='cancelled';
 ASSERT NOT EXISTS(SELECT FROM simulation.claim_scenario_qualification(cancelled));
 RESET ROLE;
 ASSERT (SELECT state='cancelled' AND finished_at IS NOT NULL
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=cancelled);
 SET LOCAL ROLE web_test;
 ASSERT simulation.visible_scenario_qualification_status(manager_token,cancelled)='cancelled';
 ASSERT simulation.visible_scenario_qualification_status(reviewer_token,cancelled)='cancelled';
 ASSERT simulation.visible_scenario_qualification_status(learner_token,cancelled) IS NULL;
 RESET ROLE;

 -- Qualification completion is transactionally coupled to the immutable event
 -- and queue. A rolled-back completion retains the live lease for one retry.
 SET LOCAL ROLE web_test;
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,rollback_case,'1.37','cluster-hardening-1',120,rollback_document
 )='created';
 RESET ROLE;
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT first_claim FROM simulation.claim_scenario_qualification(NULL);
 ASSERT first_claim.scenario_id=rollback_case,
  'a null requested scenario must claim the next available job';
 report:=pg_temp.qualification_report(first_claim.document);
 BEGIN
  ASSERT simulation.finish_scenario_qualification(
   rollback_case,first_claim.lease_token,report
  )='completed';
  RAISE EXCEPTION 'roll back synthetic qualification completion' USING ERRCODE='P0079';
 EXCEPTION WHEN SQLSTATE 'P0079' THEN NULL;
 END;
 RESET ROLE;
 ASSERT (SELECT state='running' AND lease_token=first_claim.lease_token
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=rollback_case);
 ASSERT NOT EXISTS(
  SELECT FROM simulation.browser_scenario_qualification_event
  WHERE scenario_id=rollback_case
 ), 'rolled-back completion must not leave qualification evidence';
 SET LOCAL ROLE qualification_test;
 ASSERT simulation.finish_scenario_qualification(
  rollback_case,first_claim.lease_token,report
 )='completed';
 RESET ROLE;
END
$test$;

ROLLBACK;

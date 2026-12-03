\set ON_ERROR_STOP on
-- ADR 0018: a kubernetes-task/v1 scenario is imported, qualified with
-- kind-task-lab evidence and approved, which allows its terminal.
BEGIN;
SELECT set_config('test.task_manager', :'manager_token', true) AS manager_token \gset
SELECT set_config('test.task_reviewer', :'reviewer_token', true) AS reviewer_token \gset

CREATE FUNCTION pg_temp.task_report(document text,setup_passed boolean[],solution_passed boolean[])
RETURNS jsonb LANGUAGE sql IMMUTABLE
SET search_path=pg_catalog,pg_temp AS $function$
 WITH checks AS (
  SELECT ordinality-1 AS position,item
  FROM jsonb_array_elements((document::jsonb)->'checks') WITH ORDINALITY AS c(item,ordinality)
 ), phases AS (
  SELECT phase,passed FROM (VALUES ('setup',setup_passed),('solution',solution_passed)) AS p(phase,passed)
 )
 SELECT jsonb_build_object(
  'contract','kubernetes-task/v1',
  'evaluator','kubernetes-task/1',
  'scenario',(document::jsonb)->'id',
  'version',(document::jsonb)->'version',
  'scenario_fingerprint',encode(public.digest(convert_to(document,'UTF8'),'sha256'),'hex'),
  'node_image','kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5'
 )||jsonb_object_agg(phases.phase,(
  SELECT jsonb_build_object(
   'score',coalesce(sum((item->>'points')::integer) FILTER (WHERE phases.passed[position+1]),0),
   'checks',jsonb_agg(jsonb_build_object(
    'id',item->'id','passed',phases.passed[position+1],'points',item->'points'
   ) ORDER BY position)
  ) FROM checks
 ))
 FROM phases
$function$;

DO $test$
DECLARE
 manager_token text:=current_setting('test.task_manager');
 reviewer_token text:=current_setting('test.task_reviewer');
 program_uuid uuid;
 task uuid:='01020000-0000-4000-8000-000000000001';
 mismatched uuid:='01020000-0000-4000-8000-000000000002';
 extra uuid:='01020000-0000-4000-8000-000000000003';
 document jsonb:='{
  "format":"kubernetes-task/v1","id":"sql-scale-web","version":1,"program":"cks",
  "objective":"cluster-hardening-1","title":"Scale the web Deployment",
  "instructions":"Scale web in task-lab to three ready replicas.",
  "source":"https://kubernetes.io/docs/concepts/workloads/controllers/deployment/",
  "ttl_seconds":1800,"cluster":{"nodes":1,"access":"namespace"},
  "setup":[{"kubectl":["create","namespace","task-lab"]}],
  "checks":[
   {"id":"replicas","description":"three replicas","points":70,"type":"jsonpath",
    "resource":"deployment/web","namespace":"task-lab","path":"{.spec.replicas}","equals":"3"},
   {"id":"ready","description":"ready","points":30,"type":"ready",
    "resource":"deployment/web","namespace":"task-lab"}
  ],
  "solution":[{"kubectl":["-n","task-lab","scale","deployment/web","--replicas=3"]}]
 }';
 claim record;
 digest text;
 rejected boolean:=false;
BEGIN
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';

 SET LOCAL ROLE web_test;
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,task,'1.37','cluster-hardening-1',1800,document
 )='created';
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,extra,'1.37','cluster-hardening-1',1800,
  jsonb_set(document,'{id}','"sql-extra-key"')||'{"files":[]}'
 )<>'created', 'a task document must have exactly the format keys';
 BEGIN
  PERFORM simulation.author_store_scenario(
   manager_token,program_uuid,mismatched,'1.37','cluster-hardening-1',600,
   jsonb_set(document,'{id}','"sql-mismatched-ttl"')
  );
 EXCEPTION WHEN check_violation THEN rejected:=true;
 END;
 RESET ROLE;
 ASSERT rejected OR NOT EXISTS(SELECT FROM simulation.scenario WHERE id=mismatched),
  'the scenario TTL must equal the task ttl_seconds';
 ASSERT simulation.scenario_qualification_contract(document)='kubernetes-task/v1';

 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT claim FROM simulation.claim_scenario_qualification(task);
 RESET ROLE;
 ASSERT (SELECT lease_expires_at BETWEEN clock_timestamp()+interval '14 minutes 50 seconds'
                                     AND clock_timestamp()+interval '15 minutes 10 seconds'
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=task),
  'a kubernetes task gets the longer qualification lease';

 -- A setup that already passes is not a task.
 SET LOCAL ROLE qualification_test;
 ASSERT simulation.finish_scenario_qualification(
  task,claim.lease_token,pg_temp.task_report(claim.document,ARRAY[true,false],ARRAY[true,true])
 )='invalid';
 RESET ROLE;
 ASSERT NOT simulation.valid_scenario_qualification_report(
  document,pg_temp.task_report(claim.document,ARRAY[false,false],ARRAY[true,false])
 ), 'the reference solution must score 100';
 ASSERT NOT simulation.valid_scenario_qualification_report(
  document,jsonb_set(pg_temp.task_report(claim.document,ARRAY[false,false],ARRAY[true,true]),
   '{solution,checks,0,points}','40')
 ), 'reported points must equal the document';
 ASSERT NOT simulation.valid_scenario_qualification_report(
  document,jsonb_set(pg_temp.task_report(claim.document,ARRAY[false,false],ARRAY[true,true]),
   '{setup,score}','10')
 ), 'a score must equal the points of its passed checks';
 ASSERT NOT simulation.valid_scenario_qualification_report(
  document,jsonb_set(pg_temp.task_report(claim.document,ARRAY[false,false],ARRAY[true,true]),
   '{contract}','"container-artifact-integrity/v1"')
 ), 'the contract comes from the document format';

 UPDATE simulation.browser_scenario_qualification_job SET next_try_at=clock_timestamp()
 WHERE scenario_id=task;
 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT claim FROM simulation.claim_scenario_qualification(task);
 ASSERT simulation.finish_scenario_qualification(
  task,claim.lease_token,pg_temp.task_report(claim.document,ARRAY[false,true],ARRAY[true,true])
 )='completed';
 RESET ROLE;
 ASSERT (SELECT contract='kubernetes-task/v1'
  FROM simulation.browser_scenario_qualification_event WHERE scenario_id=task);

 digest:=simulation.scenario_material_digest(task);
 SET LOCAL ROLE web_test;
 ASSERT simulation.visible_scenario_qualification_status(manager_token,task)='passed';
 ASSERT simulation.approve_browser_scenario(
  reviewer_token,task,digest,'The task was verified on a disposable cluster.'
 )='created';
 RESET ROLE;
 ASSERT (SELECT approved FROM simulation.scenario WHERE id=task);
 ASSERT EXISTS(SELECT FROM simulation.terminal_profile
  WHERE scenario_fingerprint=public.digest(document::text,'sha256')),
  'approving a task allows terminals for its exact document';
 ASSERT (SELECT pg_get_constraintdef(oid) LIKE '%kubernetes-task%'
  FROM pg_constraint WHERE conname='attempt_execution_provider_document'),
  'a kubernetes task can only run on its own provider';
END
$test$;

-- ADR 0019: an exam embeds tasks and is qualified with one entry per task.
DO $exam$
DECLARE
 manager_token text:=current_setting('test.task_manager');
 reviewer_token text:=current_setting('test.task_reviewer');
 program_uuid uuid;
 exam_id uuid:='01060000-0000-4000-8000-000000000001';
 task jsonb;
 exam jsonb;
 claim record;
 evaluation jsonb;
 report jsonb;
 digest text;
BEGIN
 SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='cks';
 SELECT specification INTO STRICT task FROM simulation.scenario
 WHERE id='01020000-0000-4000-8000-000000000001';
 exam:=jsonb_build_object('format','kubernetes-exam/v1','id','sql-mock-exam','version',1,
  'program','cks','objective','cluster-hardening-1','title','SQL mock exam',
  'instructions','Solve each task in its context.',
  'source','https://kubernetes.io/docs/','ttl_seconds',1800,'pass_percent',66,
  'clusters',jsonb_build_array(jsonb_build_object('context','k8s-c1','nodes',1,'access','namespace')),
  'tasks',jsonb_build_array(jsonb_build_object('context','k8s-c1','weight',100,'domain','setup','task',task)));

 SET LOCAL ROLE web_test;
 ASSERT simulation.author_store_scenario(
  manager_token,program_uuid,exam_id,'1.37','cluster-hardening-1',1800,exam
 )='created';
 RESET ROLE;
 ASSERT simulation.scenario_qualification_contract(exam)='kubernetes-exam/v1';
 ASSERT NOT simulation.valid_browser_scenario_document(
  jsonb_set(exam,'{tasks,0,task,checks}','[]'),'cluster-hardening-1'),
  'every embedded task must be a valid task';

 SET LOCAL ROLE qualification_test;
 SELECT * INTO STRICT claim FROM simulation.claim_scenario_qualification(exam_id);
 RESET ROLE;
 ASSERT (SELECT lease_expires_at>clock_timestamp()+interval '29 minutes'
  FROM simulation.browser_scenario_qualification_job WHERE scenario_id=exam_id),
  'an exam gets the longest qualification lease';
 evaluation:=pg_temp.task_report((claim.document::jsonb->'tasks'->0->'task')::text,
  ARRAY[false,true],ARRAY[true,true]);
 report:=jsonb_build_object('contract','kubernetes-exam/v1','evaluator','kubernetes-exam/1',
  'scenario','sql-mock-exam','version',1,
  'scenario_fingerprint',encode(public.digest(convert_to(claim.document,'UTF8'),'sha256'),'hex'),
  'node_image',evaluation->'node_image',
  'tasks',jsonb_build_array(jsonb_build_object('task',task->'id','context','k8s-c1',
   'setup',evaluation->'setup','solution',evaluation->'solution')));
 ASSERT NOT simulation.valid_scenario_qualification_report(claim.document::jsonb,
  jsonb_set(report,'{tasks,0,solution,score}','70')), 'every task must reach 100';
 ASSERT NOT simulation.valid_scenario_qualification_report(claim.document::jsonb,
  jsonb_set(report,'{tasks,0,context}','"k8s-c2"')), 'tasks keep their cluster';
 SET LOCAL ROLE qualification_test;
 ASSERT simulation.finish_scenario_qualification(exam_id,claim.lease_token,report)='completed';
 RESET ROLE;
 digest:=simulation.scenario_material_digest(exam_id);
 SET LOCAL ROLE web_test;
 ASSERT simulation.approve_browser_scenario(reviewer_token,exam_id,
  digest,'Verified on its clusters.')='created';
 RESET ROLE;
 ASSERT EXISTS(SELECT FROM simulation.terminal_profile
  WHERE scenario_fingerprint=public.digest(exam::text,'sha256')),
  'approving an exam allows its terminal';
 ASSERT NOT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=exam_id),
  'exams are offered through practical blueprints, not lessons';
END
$exam$;
ROLLBACK;

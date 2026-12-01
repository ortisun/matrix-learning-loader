\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('test.autosave_owner', :'owner_token', true) AS owner_token \gset
SELECT set_config('test.autosave_foreign', :'foreign_token', true) AS foreign_token \gset

DO $test$
DECLARE
 owner_token text:=current_setting('test.autosave_owner');
 foreign_token text:=current_setting('test.autosave_foreign');
 blueprint uuid:='90000000-0000-4000-8000-000000000028';
 attempt_id_value uuid;
 saved record;
BEGIN
 ASSERT NOT EXISTS(
  SELECT FROM pg_proc function
  CROSS JOIN LATERAL aclexplode(
   coalesce(function.proacl,acldefault('f',function.proowner))) privilege
  WHERE function.oid=
    'examination.autosave_answer(text,uuid,integer,integer,text,boolean)'::regprocedure
   AND privilege.grantee=0 AND privilege.privilege_type='EXECUTE'
 );
 ASSERT has_function_privilege('web_test',
  'examination.autosave_answer(text,uuid,integer,integer,text,boolean)','EXECUTE');
 ASSERT NOT has_function_privilege('exam_grader_test',
  'examination.autosave_answer(text,uuid,integer,integer,text,boolean)','EXECUTE');
 ASSERT NOT has_table_privilege('web_test','examination.attempt_item','SELECT');

 SET LOCAL ROLE web_test;
 SELECT attempt_id INTO STRICT attempt_id_value
 FROM examination.start_attempt(owner_token,blueprint) WHERE status='created';

 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,0,'least',false);
 ASSERT saved.status='saved' AND saved.revision=1;

 -- An identical retry is a replay even when its expected revision is stale.
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,0,'least',false);
 ASSERT saved.status='replayed' AND saved.revision=1;
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,1,'least',false);
 ASSERT saved.status='replayed' AND saved.revision=1;

 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,0,'all',false);
 ASSERT saved.status='stale' AND saved.revision IS NULL;

 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,1,'least',true);
 ASSERT saved.status='saved' AND saved.revision=2;

 -- Returning to an older state is not proof that an old request caused it.
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,2,'all',true);
 ASSERT saved.status='saved' AND saved.revision=3;
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,3,'least',true);
 ASSERT saved.status='saved' AND saved.revision=4;
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,1,'least',true);
 ASSERT saved.status='stale' AND saved.revision IS NULL;

 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  foreign_token,attempt_id_value,1,4,'least',true);
 ASSERT saved.status='not_found' AND saved.revision IS NULL;

 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  'short',attempt_id_value,1,4,'least',true);
 ASSERT saved.status='unauthenticated' AND saved.revision IS NULL;
 RESET ROLE;

 ALTER TABLE examination.attempt DISABLE TRIGGER protect_attempt_snapshot;
 UPDATE examination.attempt SET started_at=clock_timestamp()-interval '11 minutes',
  deadline_at=clock_timestamp()-interval '1 minute' WHERE id=attempt_id_value;
 ALTER TABLE examination.attempt ENABLE TRIGGER protect_attempt_snapshot;

 SET LOCAL ROLE web_test;
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,4,'all',false);
 ASSERT saved.status='expired' AND saved.revision IS NULL;
 RESET ROLE;

 UPDATE examination.attempt SET state='submitted',result='{}'::jsonb,
  submitted_at=clock_timestamp() WHERE id=attempt_id_value;

 SET LOCAL ROLE web_test;
 SELECT * INTO STRICT saved FROM examination.autosave_answer(
  owner_token,attempt_id_value,1,4,'all',false);
 ASSERT saved.status='submitted' AND saved.revision IS NULL;
 RESET ROLE;
END
$test$;

ROLLBACK;

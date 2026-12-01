\set ON_ERROR_STOP on
BEGIN;

CREATE ROLE worker_queue_reporter_test NOLOGIN;
CREATE ROLE worker_queue_sampler_test NOLOGIN;
CREATE ROLE worker_queue_maintenance_test NOLOGIN;

GRANT USAGE ON SCHEMA telemetry TO
    worker_queue_reporter_test,worker_queue_sampler_test,worker_queue_maintenance_test;
GRANT EXECUTE ON FUNCTION telemetry.worker_queue_backlog()
    TO worker_queue_reporter_test;
GRANT SELECT ON telemetry.worker_queue_sample TO worker_queue_reporter_test;
GRANT EXECUTE ON FUNCTION telemetry.capture_worker_queue_sample()
    TO worker_queue_sampler_test;
GRANT EXECUTE ON FUNCTION telemetry.purge_worker_queue_samples(integer)
    TO worker_queue_maintenance_test;

DO $test$
BEGIN
    ASSERT NOT has_schema_privilege('public','telemetry','USAGE');
    ASSERT NOT has_table_privilege('public','telemetry.worker_queue_sample','SELECT');
    ASSERT NOT has_table_privilege('public','telemetry.worker_queue_sample','INSERT');
    ASSERT NOT has_table_privilege('public','telemetry.worker_queue_sample','UPDATE');
    ASSERT NOT has_table_privilege('public','telemetry.worker_queue_sample','DELETE');
    ASSERT NOT has_function_privilege('public','telemetry.worker_queue_backlog()','EXECUTE');
    ASSERT NOT has_function_privilege('public','telemetry.capture_worker_queue_sample()','EXECUTE');
    ASSERT NOT has_function_privilege('public','telemetry.purge_worker_queue_samples(integer)','EXECUTE');

    ASSERT has_function_privilege('worker_queue_reporter_test',
        'telemetry.worker_queue_backlog()','EXECUTE');
    ASSERT has_table_privilege('worker_queue_reporter_test',
        'telemetry.worker_queue_sample','SELECT');
    ASSERT NOT has_table_privilege('worker_queue_reporter_test',
        'telemetry.worker_queue_sample','INSERT');
    ASSERT NOT has_table_privilege('worker_queue_reporter_test',
        'telemetry.worker_queue_sample','UPDATE');
    ASSERT NOT has_table_privilege('worker_queue_reporter_test',
        'telemetry.worker_queue_sample','DELETE');
    ASSERT NOT has_function_privilege('worker_queue_reporter_test',
        'telemetry.capture_worker_queue_sample()','EXECUTE');
    ASSERT NOT has_function_privilege('worker_queue_reporter_test',
        'telemetry.purge_worker_queue_samples(integer)','EXECUTE');

    ASSERT has_function_privilege('worker_queue_sampler_test',
        'telemetry.capture_worker_queue_sample()','EXECUTE');
    ASSERT NOT has_function_privilege('worker_queue_sampler_test',
        'telemetry.worker_queue_backlog()','EXECUTE');
    ASSERT NOT has_table_privilege('worker_queue_sampler_test',
        'telemetry.worker_queue_sample','SELECT');
    ASSERT NOT has_table_privilege('worker_queue_sampler_test',
        'telemetry.worker_queue_sample','INSERT');
    ASSERT NOT has_table_privilege('worker_queue_sampler_test',
        'telemetry.worker_queue_sample','UPDATE');
    ASSERT NOT has_table_privilege('worker_queue_sampler_test',
        'telemetry.worker_queue_sample','DELETE');
END
$test$;

-- One listed curriculum supplies laboratory foreign keys and current public
-- lessons for embedding telemetry. No fixture URL is fetched.
INSERT INTO catalog.program(program_id,name,listed)
VALUES('queue-telemetry-fixture','Worker queue telemetry fixture',true);

INSERT INTO curriculum.inventory(program_id,version,document)
VALUES(
    'queue-telemetry-fixture','1',
    '{"program":"queue-telemetry-fixture","version":"1","domains":[{"id":"operations","objectives":[{"id":"queue","competency":"Observe worker queues"}]}]}'
);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES
    ('queue-telemetry-fixture','1','queue','embedding-ready',1,'en-US',
     'RAW_SECRET_EMBEDDING_READY','Synthetic fixture body',
     ARRAY['https://raw-secret.invalid/embedding-ready'],'67000000-0000-4000-8000-000000000001'),
    ('queue-telemetry-fixture','1','queue','embedding-waiting',1,'en-US',
     'RAW_SECRET_EMBEDDING_WAITING','Synthetic fixture body',
     ARRAY['https://raw-secret.invalid/embedding-waiting'],'67000000-0000-4000-8000-000000000002'),
    ('queue-telemetry-fixture','1','queue','embedding-exhausted',1,'en-US',
     'RAW_SECRET_EMBEDDING_EXHAUSTED','Synthetic fixture body',
     ARRAY['https://raw-secret.invalid/embedding-exhausted'],'67000000-0000-4000-8000-000000000003'),
    ('queue-telemetry-fixture','1','queue','embedding-stored',1,'en-US',
     'RAW_SECRET_EMBEDDING_STORED','Synthetic fixture body',
     ARRAY['https://raw-secret.invalid/embedding-stored'],'67000000-0000-4000-8000-000000000004'),
    ('queue-telemetry-fixture','1','queue','embedding-stale-retry',1,'en-US',
     'RAW_SECRET_EMBEDDING_STALE_RETRY','Synthetic fixture body',
     ARRAY['https://raw-secret.invalid/embedding-stale-retry'],'67000000-0000-4000-8000-000000000005'),
    ('queue-telemetry-fixture','1','queue','laboratory',1,'en-US',
     'RAW_SECRET_LAB_LESSON','Synthetic fixture body',
     ARRAY['https://raw-secret.invalid/laboratory'],'67000000-0000-4000-8000-000000000006');

INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,approved_at,rationale
)
SELECT program_id,curriculum_version,lesson_id,locale,revision,
       'queue-telemetry-reviewer',statement_timestamp()-interval '10 minutes',
       'Synthetic worker telemetry fixture'
FROM content.lesson
WHERE program_id='queue-telemetry-fixture' AND lesson_id<>'laboratory';

INSERT INTO retrieval.embedding_model(
    id,provider,provider_model,provider_digest,dimensions,modality,distance,
    normalization,preprocessing_version
) VALUES(
    'queue-telemetry-model','fixture-provider','fixture-model',repeat('6',64),
    3,'text','cosine','unit','queue-telemetry/1'
);

INSERT INTO retrieval.lesson_embedding_retry(
    model_id,edition_id,revision,input_hash,failure_count,deferred_at,next_attempt_at
)
SELECT 'queue-telemetry-model',lesson.edition_id,lesson.revision,
       retrieval.lesson_embedding_input_hash(lesson.title,lesson.body),1,
       statement_timestamp()-interval '1 second',statement_timestamp()+interval '180 seconds'
FROM content.lesson lesson WHERE lesson.lesson_id='embedding-waiting';

INSERT INTO retrieval.lesson_embedding_retry(
    model_id,edition_id,revision,input_hash,failure_count,deferred_at,next_attempt_at
)
SELECT 'queue-telemetry-model',lesson.edition_id,lesson.revision,
       retrieval.lesson_embedding_input_hash(lesson.title,lesson.body),8,
       statement_timestamp()-interval '120 seconds',statement_timestamp()-interval '60 seconds'
FROM content.lesson lesson WHERE lesson.lesson_id='embedding-exhausted';

-- An obsolete input hash must not delay the current public lesson input.
INSERT INTO retrieval.lesson_embedding_retry(
    model_id,edition_id,revision,input_hash,failure_count,deferred_at,next_attempt_at
)
SELECT 'queue-telemetry-model',lesson.edition_id,lesson.revision,repeat('0',64),4,
       statement_timestamp()-interval '1 second',statement_timestamp()+interval '300 seconds'
FROM content.lesson lesson WHERE lesson.lesson_id='embedding-stale-retry';

INSERT INTO retrieval.lesson_embedding(model_id,edition_id,revision,input_hash,embedding)
SELECT 'queue-telemetry-model',lesson.edition_id,lesson.revision,
       retrieval.lesson_embedding_input_hash(lesson.title,lesson.body),'[1,0,0]'::vector
FROM content.lesson lesson WHERE lesson.lesson_id='embedding-stored';

INSERT INTO sources.reference(source_id,url,publisher,approved_hash)
SELECT md5('queue-source-'||n)::uuid,'https://raw-secret.invalid/source-'||n,
       'RAW_SECRET_SOURCE_PUBLISHER_'||n,digest('queue-source-'||n,'sha256')
FROM generate_series(1,5) AS fixture(n);

INSERT INTO sources.verification(source_id,due_at,lease,attempts,last_error) VALUES
    (md5('queue-source-1')::uuid,statement_timestamp()-interval '600 seconds',NULL,0,'RAW_SECRET_READY_ERROR'),
    (md5('queue-source-2')::uuid,statement_timestamp()+interval '240 seconds',NULL,1,'RAW_SECRET_WAIT_ERROR'),
    (md5('queue-source-3')::uuid,statement_timestamp()+interval '300 seconds',md5('live-source-lease')::uuid,5,'RAW_SECRET_LIVE_LEASE_ERROR'),
    (md5('queue-source-4')::uuid,statement_timestamp()-interval '90 seconds',NULL,5,'RAW_SECRET_EXHAUSTED_ERROR'),
    (md5('queue-source-5')::uuid,statement_timestamp()-interval '120 seconds',md5('stale-source-lease')::uuid,2,'RAW_SECRET_STALE_LEASE_ERROR');

INSERT INTO identity.membership(tenant_id,user_id)
SELECT '67000000-0000-4000-8000-000000000100'::uuid,md5('queue-learner-'||n)::uuid
FROM generate_series(1,12) AS fixture(n);

INSERT INTO retrieval.evidence_set(
    tenant_id,learner_id,evidence_id,locale,channels,ranking_policy,captured_count
)
SELECT '67000000-0000-4000-8000-000000000100'::uuid,
       md5('queue-learner-'||n)::uuid,md5('queue-evidence-'||n)::uuid,
       'en-US','{}','{"method":"reciprocal_rank_fusion","constant":60}',0
FROM generate_series(1,6) AS fixture(n);

INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest,enabled)
VALUES('queue-generation-model','RAW_SECRET_PROVIDER_MODEL',repeat('7',64),false);

INSERT INTO retrieval.generation_job(
    job_id,tenant_id,learner_id,evidence_id,receipt_id,request_digest,consented_at,
    model_id,provider_model,provider_digest,state,question,session_hash,attempts,
    lease_id,lease_expires_at,context_digest,created_at,expires_at
)
SELECT md5('queue-generation-'||n)::uuid,
       '67000000-0000-4000-8000-000000000100',md5('queue-learner-'||n)::uuid,
       md5('queue-evidence-'||n)::uuid,md5('queue-receipt-'||n)::uuid,
       digest('queue-generation-'||n,'sha256'),statement_timestamp()-interval '10 minutes',
       'queue-generation-model','RAW_SECRET_PROVIDER_MODEL',repeat('7',64),state,
       'RAW_SECRET_GENERATION_QUESTION_'||n,digest('queue-session-'||n,'sha256'),attempts,
       CASE WHEN state='leased' THEN md5('queue-lease-'||n)::uuid END,
       lease_expires_at,CASE WHEN state='leased' THEN repeat(n::text,64) END,
       created_at,expires_at
FROM (VALUES
    (1,'queued',0,NULL::timestamptz,statement_timestamp()-interval '420 seconds',statement_timestamp()+interval '1 hour'),
    (2,'queued',0,NULL::timestamptz,statement_timestamp()-interval '300 seconds',statement_timestamp()-interval '1 second'),
    (3,'queued',0,NULL::timestamptz,statement_timestamp()-interval '240 seconds',statement_timestamp()+interval '30 seconds'),
    (4,'leased',1,statement_timestamp()+interval '120 seconds',statement_timestamp()-interval '180 seconds',statement_timestamp()+interval '1 hour'),
    (5,'leased',1,statement_timestamp()-interval '180 seconds',statement_timestamp()-interval '360 seconds',statement_timestamp()+interval '1 hour'),
    (6,'leased',2,statement_timestamp()-interval '60 seconds',statement_timestamp()-interval '210 seconds',statement_timestamp()+interval '1 hour')
) AS fixture(n,state,attempts,lease_expires_at,created_at,expires_at);

INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds)
VALUES('67000000-0000-4000-8000-000000000200','queue-telemetry-fixture','1',
       'en-US','RAW_SECRET_EXAM_TITLE',3600);

INSERT INTO examination.attempt(
    id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
    scoring_policy,started_at,deadline_at,state,prepared_xid,
    deadline_finalization_status,deadline_finalization_retries,
    deadline_finalization_next_try,deadline_finalization_error
) VALUES
    (md5('queue-exam-1')::uuid,'67000000-0000-4000-8000-000000000200','67000000-0000-4000-8000-000000000100',md5('queue-learner-7')::uuid,'RAW_SECRET_EXAM_READY','en-US',3600,'fixed-single-choice-sum/1',statement_timestamp()-interval '1 hour',statement_timestamp()-interval '360 seconds','active',NULL,'pending',0,'-infinity',NULL),
    (md5('queue-exam-2')::uuid,'67000000-0000-4000-8000-000000000200','67000000-0000-4000-8000-000000000100',md5('queue-learner-8')::uuid,'RAW_SECRET_EXAM_WAITING','en-US',3600,'fixed-single-choice-sum/1',statement_timestamp()-interval '1 hour',statement_timestamp()-interval '300 seconds','active',NULL,'deferred',1,statement_timestamp()+interval '240 seconds','invalid_result'),
    (md5('queue-exam-3')::uuid,'67000000-0000-4000-8000-000000000200','67000000-0000-4000-8000-000000000100',md5('queue-learner-9')::uuid,'RAW_SECRET_EXAM_QUARANTINED','en-US',3600,'fixed-single-choice-sum/1',statement_timestamp()-interval '1 hour',statement_timestamp()-interval '240 seconds','active',NULL,'quarantined',5,'infinity','invalid_snapshot'),
    (md5('queue-exam-4')::uuid,'67000000-0000-4000-8000-000000000200','67000000-0000-4000-8000-000000000100',md5('queue-learner-10')::uuid,'RAW_SECRET_EXAM_COMMITTED_CLAIM','en-US',3600,'fixed-single-choice-sum/1',statement_timestamp()-interval '1 hour',statement_timestamp()-interval '120 seconds','active',pg_current_xact_id(),'pending',0,'-infinity',NULL),
    (md5('queue-exam-5')::uuid,'67000000-0000-4000-8000-000000000200','67000000-0000-4000-8000-000000000100',md5('queue-learner-11')::uuid,'RAW_SECRET_EXAM_NOT_DUE','en-US',3600,'fixed-single-choice-sum/1',statement_timestamp(),statement_timestamp()+interval '1 hour','active',NULL,'pending',0,'-infinity',NULL);

INSERT INTO simulation.scenario(
    id,program_id,curriculum_version,objective_id,specification,ttl_seconds
) VALUES('67000000-0000-4000-8000-000000000300','queue-telemetry-fixture','1','queue',
    '{"title":"RAW_SECRET_LAB_TITLE","instructions":"RAW_SECRET_LAB_INSTRUCTIONS"}',3600);

INSERT INTO simulation.attempt(
    id,tenant_id,learner_id,edition_id,scenario_id,specification,state,
    created_at,expires_at,result,retries,next_try,cleaned_at,
    submission_requested_at,terminal_io_until
)
SELECT md5('queue-lab-'||n)::uuid,'67000000-0000-4000-8000-000000000100',
       md5('queue-learner-12')::uuid,'67000000-0000-4000-8000-000000000006',
       '67000000-0000-4000-8000-000000000300',
       jsonb_build_object('title','RAW_SECRET_LAB_'||n),state,
       statement_timestamp()-interval '10 minutes',expires_at,
       CASE WHEN state='completed' THEN '{}'::jsonb END,retries,next_try,cleaned_at,
       CASE WHEN state IN ('capturing','assessing') THEN statement_timestamp()-interval '3 minutes' END,
       terminal_io_until
FROM (VALUES
    (1,'queued',statement_timestamp()+interval '1 hour',0,statement_timestamp()-interval '300 seconds',NULL::timestamptz,NULL::timestamptz),
    (2,'provisioning',statement_timestamp()+interval '1 hour',1,statement_timestamp()+interval '180 seconds',NULL::timestamptz,NULL::timestamptz),
    (3,'capturing',statement_timestamp()+interval '10 minutes',0,statement_timestamp()-interval '1 second',NULL::timestamptz,statement_timestamp()+interval '120 seconds'),
    (4,'capturing',statement_timestamp()+interval '10 minutes',0,statement_timestamp()-interval '100 seconds',NULL::timestamptz,NULL::timestamptz),
    (5,'assessing',statement_timestamp()-interval '60 seconds',1,statement_timestamp()-interval '30 seconds',NULL::timestamptz,NULL::timestamptz),
    (6,'assessing',statement_timestamp()+interval '10 minutes',1,statement_timestamp()-interval '240 seconds',statement_timestamp()-interval '1 minute',NULL::timestamptz),
    (7,'completed',statement_timestamp()+interval '10 minutes',0,statement_timestamp()-interval '200 seconds',NULL::timestamptz,NULL::timestamptz),
    (8,'expired',statement_timestamp()-interval '10 seconds',2,statement_timestamp()+interval '180 seconds',NULL::timestamptz,NULL::timestamptz),
    (9,'failed',statement_timestamp()+interval '10 minutes',5,statement_timestamp()-interval '400 seconds',NULL::timestamptz,NULL::timestamptz),
    (10,'ready',statement_timestamp()-interval '90 seconds',0,statement_timestamp()-interval '250 seconds',NULL::timestamptz,NULL::timestamptz),
    (11,'ready',statement_timestamp()+interval '10 minutes',0,statement_timestamp()-interval '500 seconds',NULL::timestamptz,NULL::timestamptz),
    (12,'failed',statement_timestamp()+interval '10 minutes',5,statement_timestamp()-interval '500 seconds',statement_timestamp()-interval '1 minute',NULL::timestamptz)
) AS fixture(n,state,expires_at,retries,next_try,cleaned_at,terminal_io_until);

INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
VALUES
    (md5('queue-lab-5')::uuid,'{"sentinel":"RAW_SECRET_EVIDENCE_EXPIRED"}',statement_timestamp()-interval '2 minutes'),
    (md5('queue-lab-6')::uuid,'{"sentinel":"RAW_SECRET_EVIDENCE_CLEANED"}',statement_timestamp()-interval '2 minutes');

-- Laboratory drafts: one ready, one leased, one expired and one out of retries.
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES (md5('queue-lab-model')::uuid,'local/queue-lab:1',repeat('e',64),'laboratory-draft/1',
    repeat('1',64),repeat('2',64),repeat('3',64),repeat('4',64),'Synthetic reviewer');
INSERT INTO simulation.scenario_generation_model(model_id,provider_model,provider_digest,approval_id,enabled)
VALUES ('queue-lab-model','local/queue-lab:1',repeat('e',64),md5('queue-lab-model')::uuid,true);
INSERT INTO simulation.scenario_generation_job(
    request_id,program_id,program_uuid,edition_id,curriculum_version,objective_id,locale,
    source_url,scenario_code,actor_tenant_id,actor_user_id,consented_at,model_id,
    provider_model,provider_digest,state,attempts,lease_id,lease_expires_at,created_at,expires_at
)
SELECT md5(fixture.name)::uuid,'queue-telemetry-fixture',md5('queue-lab-program')::uuid,
    '67000000-0000-4000-8000-000000000001','1','queue','en-US',
    'https://raw-secret.invalid/laboratory','generated-'||md5(fixture.name),
    md5(fixture.name||'-tenant')::uuid,md5(fixture.name||'-user')::uuid,
    statement_timestamp()-fixture.age,'queue-lab-model','local/queue-lab:1',repeat('e',64),
    fixture.state,fixture.attempts,
    CASE WHEN fixture.state='leased' THEN md5(fixture.name||'-lease')::uuid END,
    CASE WHEN fixture.state='leased' THEN statement_timestamp()+interval '1 minute' END,
    statement_timestamp()-fixture.age,statement_timestamp()-fixture.age+interval '10 minutes'
FROM (VALUES
    ('queue-lab-draft-1','queued',0,interval '3 minutes'),
    ('queue-lab-draft-2','leased',1,interval '1 minute'),
    ('queue-lab-draft-3','queued',0,interval '11 minutes'),
    ('queue-lab-draft-4','queued',2,interval '2 minutes')
) AS fixture(name,state,attempts,age);

SET LOCAL ROLE worker_queue_reporter_test;
DO $test$
DECLARE snapshot_text text;
BEGIN
    ASSERT (SELECT count(*)=8 FROM telemetry.worker_queue_backlog());
    ASSERT (SELECT count(DISTINCT observed_at)=1 FROM telemetry.worker_queue_backlog());
    ASSERT (SELECT array_agg(workload ORDER BY workload)=ARRAY[
        'embedding_retry','examination_deadline','grounded_generation',
        'laboratory_cleanup','laboratory_generation','laboratory_work',
        'scenario_qualification','source_verification'
    ]::text[] FROM telemetry.worker_queue_backlog());
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(1,0,1,2)
            AND oldest_ready_seconds BETWEEN 180 AND 185
            FROM telemetry.worker_queue_backlog() WHERE workload='laboratory_generation');
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(0,0,0,0)
            AND oldest_ready_seconds IS NULL
            FROM telemetry.worker_queue_backlog() WHERE workload='scenario_qualification');

    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(2,1,1,1)
            AND oldest_ready_seconds BETWEEN 600 AND 605
            FROM telemetry.worker_queue_backlog() WHERE workload='source_verification');
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(2,0,1,3)
            AND oldest_ready_seconds BETWEEN 420 AND 425
            FROM telemetry.worker_queue_backlog() WHERE workload='grounded_generation');
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(2,1,0,1)
            AND oldest_ready_seconds BETWEEN 360 AND 365
            FROM telemetry.worker_queue_backlog() WHERE workload='examination_deadline');
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(4,2,0,0)
            AND oldest_ready_seconds BETWEEN 300 AND 305
            FROM telemetry.worker_queue_backlog() WHERE workload='laboratory_work');
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(3,1,0,0)
            AND oldest_ready_seconds BETWEEN 400 AND 405
            FROM telemetry.worker_queue_backlog() WHERE workload='laboratory_cleanup');
    ASSERT (SELECT (ready_count,waiting_count,in_flight_count,blocked_count)=(1,1,0,0)
            AND oldest_ready_seconds BETWEEN 60 AND 65
            FROM telemetry.worker_queue_backlog() WHERE workload='embedding_retry');

    SELECT jsonb_agg(to_jsonb(backlog))::text INTO STRICT snapshot_text
    FROM telemetry.worker_queue_backlog() backlog;
    ASSERT snapshot_text NOT LIKE '%RAW_SECRET%';
    ASSERT snapshot_text NOT LIKE '%raw-secret.invalid%';
END
$test$;
RESET ROLE;

SET LOCAL ROLE worker_queue_sampler_test;
DO $test$
BEGIN
    ASSERT telemetry.capture_worker_queue_sample()=8;
    ASSERT telemetry.capture_worker_queue_sample()=0;
    BEGIN
        INSERT INTO telemetry.worker_queue_sample(
            bucket_at,observed_at,workload,ready_count,waiting_count,
            in_flight_count,blocked_count,oldest_ready_seconds
        ) VALUES(statement_timestamp(),statement_timestamp(),'source_verification',0,0,0,0,NULL);
        RAISE EXCEPTION 'sampler inserted raw telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

SET LOCAL ROLE worker_queue_reporter_test;
DO $test$
BEGIN
    ASSERT (SELECT count(*)=8 FROM telemetry.worker_queue_sample);
    ASSERT (SELECT count(DISTINCT bucket_at)=1 AND count(DISTINCT observed_at)=1
            FROM telemetry.worker_queue_sample);
    ASSERT (SELECT ready_count=2 AND waiting_count=1 AND in_flight_count=1
                   AND blocked_count=1
            FROM telemetry.worker_queue_sample WHERE workload='source_verification');
    BEGIN
        PERFORM telemetry.capture_worker_queue_sample();
        RAISE EXCEPTION 'reporter captured telemetry';
    EXCEPTION WHEN insufficient_privilege THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- Move every ready example out of its queue. Waiting, live and blocked examples
-- remain, proving that snapshots follow authoritative state transitions.
DELETE FROM sources.verification
WHERE source_id IN (md5('queue-source-1')::uuid,md5('queue-source-5')::uuid);

UPDATE retrieval.generation_job
SET state='failed',question=NULL,session_hash=NULL,lease_id=NULL,
    lease_expires_at=NULL,context_digest=NULL,
    failure='provider_unavailable',finished_at=statement_timestamp()
WHERE job_id IN (md5('queue-generation-1')::uuid,md5('queue-generation-5')::uuid);

UPDATE simulation.scenario_generation_job
SET state='failed',failure='provider_unavailable',finished_at=statement_timestamp()
WHERE request_id=md5('queue-lab-draft-1')::uuid;

UPDATE examination.attempt
SET state='submitted',result='{}',submitted_at=statement_timestamp()
WHERE id IN (md5('queue-exam-1')::uuid,md5('queue-exam-4')::uuid);

UPDATE simulation.attempt
SET state='ready',expires_at=statement_timestamp()+interval '10 minutes'
WHERE id IN (md5('queue-lab-1')::uuid,md5('queue-lab-4')::uuid);
UPDATE simulation.attempt
SET state='completed',result='{}',cleaned_at=statement_timestamp()
WHERE id IN (md5('queue-lab-5')::uuid,md5('queue-lab-6')::uuid);
UPDATE simulation.attempt SET cleaned_at=statement_timestamp()
WHERE id IN (md5('queue-lab-7')::uuid,md5('queue-lab-9')::uuid,md5('queue-lab-10')::uuid);

INSERT INTO retrieval.lesson_embedding(model_id,edition_id,revision,input_hash,embedding)
SELECT retry.model_id,retry.edition_id,retry.revision,retry.input_hash,'[1,0,0]'::vector
FROM retrieval.lesson_embedding_retry retry
WHERE retry.model_id='queue-telemetry-model' AND retry.failure_count=8;

SET LOCAL ROLE worker_queue_reporter_test;
DO $test$
BEGIN
    ASSERT (SELECT bool_and(ready_count=0) FROM telemetry.worker_queue_backlog());
    ASSERT (SELECT bool_and(oldest_ready_seconds IS NULL) FROM telemetry.worker_queue_backlog());
    ASSERT (SELECT (waiting_count,in_flight_count,blocked_count)=(1,1,1)
            FROM telemetry.worker_queue_backlog() WHERE workload='source_verification');
    ASSERT (SELECT (waiting_count,in_flight_count,blocked_count)=(0,1,3)
            FROM telemetry.worker_queue_backlog() WHERE workload='grounded_generation');
    ASSERT (SELECT (waiting_count,in_flight_count,blocked_count)=(1,0,1)
            FROM telemetry.worker_queue_backlog() WHERE workload='examination_deadline');
    ASSERT (SELECT waiting_count=2
            FROM telemetry.worker_queue_backlog() WHERE workload='laboratory_work');
    ASSERT (SELECT waiting_count=1
            FROM telemetry.worker_queue_backlog() WHERE workload='laboratory_cleanup');
    ASSERT (SELECT waiting_count=1
            FROM telemetry.worker_queue_backlog() WHERE workload='embedding_retry');
    ASSERT (SELECT (waiting_count,in_flight_count,blocked_count)=(0,1,2)
            FROM telemetry.worker_queue_backlog() WHERE workload='laboratory_generation');
    ASSERT (SELECT sum(ready_count+waiting_count+in_flight_count+blocked_count)=16
            FROM telemetry.worker_queue_backlog());
END
$test$;
RESET ROLE;

-- Retention is strict and large requested batches remain capped at 1,000.
INSERT INTO telemetry.worker_queue_sample(
    bucket_at,observed_at,workload,ready_count,waiting_count,
    in_flight_count,blocked_count,oldest_ready_seconds
)
SELECT date_bin(interval '1 minute',statement_timestamp()-interval '8 days'-n*interval '1 minute',
                timestamptz '2000-01-01 00:00:00+00'),
       date_bin(interval '1 minute',statement_timestamp()-interval '8 days'-n*interval '1 minute',
                timestamptz '2000-01-01 00:00:00+00'),
       'source_verification',0,0,0,0,NULL
FROM generate_series(1,1002) AS fixture(n);

SET LOCAL ROLE worker_queue_maintenance_test;
DO $test$
BEGIN
    ASSERT telemetry.purge_worker_queue_samples(NULL)=0;
    ASSERT telemetry.purge_worker_queue_samples(0)=0;
    ASSERT telemetry.purge_worker_queue_samples(5000)=1000;
    ASSERT telemetry.purge_worker_queue_samples(5000)=2;
    ASSERT telemetry.purge_worker_queue_samples(5000)=0;
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT (SELECT count(*)=8 FROM telemetry.worker_queue_sample);
END
$test$;

ROLLBACK;

\set ON_ERROR_STOP on
BEGIN;

DO $test$
BEGIN
    ASSERT NOT has_function_privilege(
        'app_recovery_reader','retrieval.library_generations(text,uuid)','EXECUTE'
    ), 'the library projection must not inherit public execution';
END
$test$;

GRANT EXECUTE ON FUNCTION retrieval.library_generations(text,uuid)
TO app_recovery_reader;

DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    foreign_token constant text:=repeat('e',64);
    strict_token constant text:=repeat('f',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    completed_receipt constant uuid:='50500000-0000-4000-8000-000000000050';
    pending_receipt constant uuid:='50500000-0000-4000-8000-000000000051';
    document jsonb;
    stamp timestamptz;
BEGIN
    SET LOCAL ROLE app_recovery_reader;
    ASSERT retrieval.library_generations('invalid',evidence)
        ='{"status":"unauthenticated"}'::jsonb;
    ASSERT retrieval.library_generations(strict_token,evidence)
        ='{"status":"restricted"}'::jsonb;
    ASSERT retrieval.library_generations(owner_token,NULL)
        ='{"status":"invalid"}'::jsonb;
    ASSERT retrieval.library_generations(foreign_token,evidence)
        ='{"status":"not_found"}'::jsonb,
        'another owner must not learn that evidence or jobs exist';

    document:=retrieval.library_generations(owner_token,evidence);
    ASSERT document->>'status'='found'
        AND pg_catalog.jsonb_array_length(document->'jobs')=2;
    ASSERT NOT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        CROSS JOIN LATERAL pg_catalog.jsonb_object_keys(job) field
        WHERE field NOT IN ('id','state','model_id','created_at')
    ), 'history must not expose question, answer, failure or internal state';
    RESET ROLE;

    UPDATE retrieval.generation_job job
    SET state='leased',attempts=1,lease_id=gen_random_uuid(),
        lease_expires_at=clock_timestamp()+interval '45 seconds',
        context_digest=repeat('a',64)
    WHERE job.receipt_id=pending_receipt;
    SET LOCAL ROLE app_recovery_reader;
    document:=retrieval.library_generations(owner_token,evidence);
    ASSERT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        WHERE job->>'id'=pending_receipt::text AND job->>'state'='running'
    ), 'leased is a private state and must project as running';
    RESET ROLE;

    UPDATE retrieval.generation_job job
    SET created_at=clock_timestamp()-interval '20 minutes',
        expires_at=clock_timestamp()-interval '10 minutes'
    WHERE job.receipt_id IN (completed_receipt,pending_receipt);
    SET LOCAL ROLE app_recovery_reader;
    document:=retrieval.library_generations(owner_token,evidence);
    ASSERT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        WHERE job->>'id'=completed_receipt::text AND job->>'state'='completed'
    ), 'completed history remains durable after the pending authorization deadline';
    ASSERT NOT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        WHERE job->>'id'=pending_receipt::text
    ), 'expired pending work must be hidden without cleanup';
    RESET ROLE;

    UPDATE retrieval.generation_job job
    SET state='failed',question=NULL,session_hash=NULL,lease_id=NULL,
        lease_expires_at=NULL,context_digest=NULL,answer=NULL,
        failure='invalid_output',finished_at=clock_timestamp(),
        created_at=clock_timestamp(),expires_at=clock_timestamp()+interval '10 minutes'
    WHERE job.receipt_id=pending_receipt;
    SET LOCAL ROLE app_recovery_reader;
    document:=retrieval.library_generations(owner_token,evidence);
    ASSERT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        WHERE job->>'id'=pending_receipt::text AND job->>'state'='failed'
    );
    RESET ROLE;

    UPDATE retrieval.generation_job job
    SET created_at=clock_timestamp()-interval '20 minutes',
        expires_at=clock_timestamp()-interval '10 minutes'
    WHERE job.receipt_id=pending_receipt;
    SET LOCAL ROLE app_recovery_reader;
    document:=retrieval.library_generations(owner_token,evidence);
    ASSERT NOT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        WHERE job->>'id'=pending_receipt::text
    ), 'expired failed work must be hidden without mutation';
    RESET ROLE;
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_job job
        WHERE job.receipt_id=pending_receipt AND job.state='failed'
    ), 'the history read must not perform maintenance';

    stamp:=clock_timestamp();
    INSERT INTO retrieval.generation_job(
        tenant_id,learner_id,evidence_id,receipt_id,request_digest,
        consented_at,model_id,provider_model,provider_digest,state,
        context_digest,answer,created_at,expires_at,finished_at
    )
    SELECT 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
           '11111111-1111-4111-8111-111111111111',evidence,
           ('51510000-0000-4000-8000-'||lpad(number::text,12,'0'))::uuid,
           public.digest(number::text,'sha256'),stamp,
           'recovery-generation','qwen2.5:0.5b',
           'a8b0c51577010a279d933d14c2a8ab4b268079d44c5c8830c0a93900f1827c67',
           'completed',repeat('b',64),
           '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb,
           stamp,stamp+interval '10 minutes',stamp
    FROM pg_catalog.generate_series(61,72) number;

    SET LOCAL ROLE app_recovery_reader;
    document:=retrieval.library_generations(owner_token,evidence);
    ASSERT pg_catalog.jsonb_array_length(document->'jobs')=10,
        'history is bounded to ten jobs';
    ASSERT document->'jobs'->0->>'id'='51510000-0000-4000-8000-000000000072'
        AND document->'jobs'->9->>'id'='51510000-0000-4000-8000-000000000063',
        'equal timestamps use descending receipt UUID as a stable tie break';
    ASSERT NOT EXISTS (
        SELECT FROM pg_catalog.jsonb_array_elements(document->'jobs') job
        WHERE (SELECT count(*) FROM pg_catalog.jsonb_object_keys(job))<>4
           OR NOT job ?& ARRAY['id','state','model_id','created_at']
    ), 'each row must use the exact public field allowlist';
    RESET ROLE;

    UPDATE catalog.program SET listed=false WHERE program_id='recovery';
    SET LOCAL ROLE app_recovery_reader;
    ASSERT retrieval.library_generations(owner_token,evidence)
        ='{"status":"stale"}'::jsonb;
    RESET ROLE;
    UPDATE catalog.program SET listed=true WHERE program_id='recovery';

    DELETE FROM retrieval.generation_job job
    WHERE (job.tenant_id,job.learner_id,job.evidence_id)=
          ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
           '11111111-1111-4111-8111-111111111111',evidence);
    SET LOCAL ROLE app_recovery_reader;
    ASSERT retrieval.library_generations(owner_token,evidence)
        ='{"status":"found","jobs":[]}'::jsonb;
    RESET ROLE;

    ASSERT retrieval.delete_evidence_set(owner_token,evidence)='deleted';
    SET LOCAL ROLE app_recovery_reader;
    ASSERT retrieval.library_generations(owner_token,evidence)
        ='{"status":"gone"}'::jsonb;
    RESET ROLE;
END
$test$;

ROLLBACK;

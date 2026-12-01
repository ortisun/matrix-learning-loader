\set ON_ERROR_STOP on
SELECT pg_current_xact_id()::text AS committed_xid \gset
SELECT set_config('learning.fixture_authorization_xid',:'committed_xid',false);
BEGIN;

DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    foreign_token constant text:=repeat('e',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    strict_blueprint constant uuid:='90000000-2222-4000-8000-000000000029';
    invalid_receipt constant uuid:='50500000-0000-4000-8000-000000000001';
    completed_receipt constant uuid:='50500000-0000-4000-8000-000000000002';
    expired_receipt constant uuid:='50500000-0000-4000-8000-000000000003';
    withdrawn_receipt constant uuid:='50500000-0000-4000-8000-000000000004';
    accepted jsonb;
    claimed jsonb;
    reclaimed jsonb;
    sources jsonb;
    replayed_sources jsonb;
    document jsonb;
    internal_job uuid;
    first_lease uuid;
    second_lease uuid;
    exam_status text;
    changed integer;
BEGIN
    ASSERT NOT has_table_privilege('generation_web_smoke','retrieval.generation_job',
        'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER'),
        'web generation role must not have raw job access';
    ASSERT NOT has_table_privilege('generation_worker_smoke','retrieval.evidence_item','SELECT'),
        'worker must receive projected public sources, not raw evidence';
    ASSERT NOT has_table_privilege('generation_worker_smoke','agent_tools.execution','SELECT')
        AND NOT has_table_privilege('generation_web_smoke','agent_tools.execution','SELECT'),
        'tool execution receipts must not be raw worker or web data';
    ASSERT NOT has_schema_privilege('generation_worker_smoke','agent_tools','USAGE')
        AND NOT has_schema_privilege('generation_web_smoke','agent_tools','USAGE'),
        'agent tool internals must remain outside both role search surfaces';
    ASSERT NOT has_function_privilege('generation_web_smoke',
        'retrieval.claim_generation()','EXECUTE'),
        'web role must not claim generation jobs';
    ASSERT NOT has_function_privilege('generation_web_smoke',
        'retrieval.read_generation_sources(uuid,uuid)','EXECUTE')
        AND has_function_privilege('generation_worker_smoke',
        'retrieval.read_generation_sources(uuid,uuid)','EXECUTE'),
        'only the generation worker may invoke the approved-passage tool';
    ASSERT NOT has_function_privilege('generation_web_smoke',
        'retrieval.finish_generation(uuid,uuid,text,jsonb)','EXECUTE')
        AND NOT has_function_privilege('generation_worker_smoke',
        'retrieval.enqueue_generation(text,uuid,uuid,text,text,boolean)','EXECUTE')
        AND NOT has_function_privilege('generation_worker_smoke',
        'retrieval.read_generation(text,uuid,uuid)','EXECUTE'),
        'web and worker roles must expose only their respective use-case operations';

    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,invalid_receipt,'Qual é o conteúdo complementar?',
        'generation-verification',false
    )->>'status'='invalid', 'generation requires explicit affirmative consent';
    ASSERT retrieval.read_generation(foreign_token,evidence,invalid_receipt)
        ='{"status":"not_found"}'::jsonb,
        'a foreign owner must not learn whether a receipt exists';

    accepted:=retrieval.enqueue_generation(
        owner_token,evidence,invalid_receipt,'Qual é o conteúdo complementar?',
        'generation-verification',true
    );
    ASSERT accepted->>'status'='accepted';
    ASSERT accepted->'job'->>'id'=invalid_receipt::text
        AND accepted->'job'->>'evidence_id'=evidence::text
        AND accepted->'job'->>'state'='queued'
        AND accepted->'job'->>'model_id'='generation-verification';
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,invalid_receipt,'Qual é o conteúdo complementar?',
        'generation-verification',true
    )->>'status'='replayed', 'an exact accepted request must be idempotent';
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,invalid_receipt,'Uma pergunta materialmente diferente',
        'generation-verification',true
    )->>'status'='conflict', 'a receipt cannot be rebound to another question';
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,completed_receipt,'Segunda pergunta',
        'generation-verification',true
    )->>'status'='busy', 'one learner may have only one pending generation';
    ASSERT retrieval.read_generation(foreign_token,evidence,invalid_receipt)
        ='{"status":"not_found"}'::jsonb,
        'foreign reads must not disclose an accepted owner receipt';

    RESET ROLE;
    SET LOCAL ROLE generation_worker_smoke;
    claimed:=retrieval.claim_generation();
    ASSERT claimed IS NOT NULL, 'worker must claim the accepted job';
    ASSERT claimed->>'question'='Qual é o conteúdo complementar?'
        AND claimed->>'locale'='pt-BR'
        AND claimed->>'model_id'='generation-verification';
    ASSERT NOT claimed ? 'sources'
        AND claimed::text NOT LIKE '%Conteúdo sintético complementar.%',
        'claim metadata must not embed source excerpts';
    ASSERT NOT claimed::text LIKE '%Nota privada%'
        AND NOT claimed::text LIKE '%44444444-4444-4444-8444-444444444444%',
        'private note source and content must not enter the worker claim';
    internal_job:=(claimed->>'job_id')::uuid;
    first_lease:=(claimed->>'lease')::uuid;
    ASSERT retrieval.read_generation_sources(internal_job,gen_random_uuid()) IS NULL,
        'a wrong lease must not invoke the approved-passage tool';
    RESET ROLE;
    ASSERT (SELECT count(*)=1 AND count(execution.executed_at)=0
        FROM agent_tools.execution execution WHERE execution.job_id=internal_job),
        'a wrong lease must not create or execute another receipt';
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.read_generation_sources(internal_job,first_lease) IS NULL,
        'claim and source read in one transaction must not expose excerpts';

    RESET ROLE;
    UPDATE agent_tools.execution execution
    SET authorization_xid=current_setting('learning.fixture_authorization_xid')::xid8
    WHERE execution.job_id=internal_job AND execution.attempt_no=1;
    SELECT status INTO STRICT exam_status
    FROM examination.start_attempt(owner_token,strict_blueprint);
    ASSERT exam_status='busy',
        'a live generation permit must block starting a strict examination';

    UPDATE examination.web_request_permit permit
    SET expires_at=clock_timestamp()+interval '10 seconds'
    WHERE permit.id=first_lease;
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.read_generation_sources(internal_job,first_lease) IS NULL,
        'the tool must preserve enough live authority for the inference budget';
    RESET ROLE;
    DELETE FROM examination.web_request_permit permit WHERE permit.id=first_lease;
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.read_generation_sources(internal_job,first_lease) IS NULL,
        'the tool must reject a lease whose web-request permit is missing';
    RESET ROLE;
    ASSERT (SELECT count(*)=1 AND count(execution.executed_at)=0
        FROM agent_tools.execution execution WHERE execution.job_id=internal_job),
        'a missing permit must not execute its authorization receipt';

    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.finish_generation(
        internal_job,gen_random_uuid(),'invalid_output',NULL
    )='lost', 'a wrong lease cannot finalize another worker claim';
    ASSERT retrieval.finish_generation(
        internal_job,first_lease,'invalid_output',NULL
    )='failed';
    RESET ROLE;
    ASSERT (SELECT state='failed' AND failure='unavailable'
        AND question IS NULL AND session_hash IS NULL
        AND lease_id IS NULL AND lease_expires_at IS NULL
        FROM retrieval.generation_job WHERE job_id=internal_job),
        'missing permit authority must fail and scrub all lease material';
    ASSERT NOT EXISTS (
        SELECT FROM examination.web_request_permit permit WHERE permit.id=first_lease
    ), 'finishing must release the exact generation permit';

    SET LOCAL ROLE generation_web_smoke;
    accepted:=retrieval.enqueue_generation(
        owner_token,evidence,completed_receipt,'Qual é o conteúdo complementar?',
        'generation-verification',true
    );
    ASSERT accepted->>'status'='accepted';
    RESET ROLE;
    SET LOCAL ROLE generation_worker_smoke;
    claimed:=retrieval.claim_generation();
    ASSERT claimed IS NOT NULL;
    ASSERT NOT claimed ? 'sources';
    internal_job:=(claimed->>'job_id')::uuid;
    first_lease:=(claimed->>'lease')::uuid;
    ASSERT retrieval.finish_generation(
        internal_job,first_lease,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb
    )='invalid', 'valid completion authority still requires its exact tool receipt';
    RESET ROLE;

    -- Simulate a worker restart after its lease elapsed. The second claim fences
    -- the old worker even if it later returns a syntactically valid result.
    UPDATE retrieval.generation_job job
    SET lease_expires_at=clock_timestamp()-interval '1 second'
    WHERE job.job_id=internal_job;
    SET LOCAL ROLE generation_worker_smoke;
    reclaimed:=retrieval.claim_generation();
    ASSERT reclaimed->>'job_id'=internal_job::text;
    ASSERT NOT reclaimed ? 'sources';
    second_lease:=(reclaimed->>'lease')::uuid;
    ASSERT second_lease<>first_lease;
    ASSERT retrieval.read_generation_sources(internal_job,first_lease) IS NULL,
        'a superseded lease must not read approved passages';
    ASSERT retrieval.read_generation_sources(internal_job,second_lease) IS NULL,
        'a reclaimed lease requires a committed claim authorization';
    RESET ROLE;
    UPDATE agent_tools.execution execution
    SET authorization_xid=current_setting('learning.fixture_authorization_xid')::xid8
    WHERE execution.job_id=internal_job AND execution.attempt_no=2;
    SET LOCAL ROLE generation_worker_smoke;
    sources:=retrieval.read_generation_sources(internal_job,second_lease);
    ASSERT jsonb_array_length(sources)=1 AND jsonb_array_length(sources)<=4,
        'the typed tool must project only bounded public lesson evidence';
    ASSERT sources->0->>'source_id'='48480000-0000-4000-8000-000000000048'
        AND sources->0->>'citation'='S2'
        AND sources->0->>'excerpt'='Conteúdo sintético complementar.';
    ASSERT NOT EXISTS (
        SELECT FROM jsonb_object_keys(sources->0) key
        WHERE key NOT IN ('citation','source_id','revision','content_hash','title','excerpt')
    ), 'the typed tool must expose only the frozen public source fields';
    replayed_sources:=retrieval.read_generation_sources(internal_job,second_lease);
    ASSERT replayed_sources=sources, 'tool replay must return the stable source projection';
    RESET ROLE;
    ASSERT (
        SELECT count(*)=1
            AND min(execution.attempt_no)=2
            AND min(execution.tool_id)='learning.read_approved_passages'
            AND min(execution.tool_version)=1
            AND min(execution.source_count)=1
        FROM agent_tools.execution execution
        WHERE execution.job_id=internal_job AND execution.attempt_no=2
    ), 'tool replay must retain one metadata-only execution receipt for the active attempt';
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.finish_generation(
        internal_job,first_lease,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb
    )='lost', 'the replaced lease must remain fenced';
    ASSERT retrieval.finish_generation(
        internal_job,second_lease,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb
    )='completed';
    RESET ROLE;
    ASSERT (SELECT state='completed' AND question IS NULL AND session_hash IS NULL
        AND lease_id IS NULL AND answer->>'policy'='grounded-draft/1'
        FROM retrieval.generation_job WHERE job_id=internal_job),
        'completed generation must retain only the bounded result and provenance';

    UPDATE retrieval.generation_job job SET created_at=job.created_at-interval '20 minutes',
        expires_at=clock_timestamp()-interval '1 minute'
    WHERE job.job_id=internal_job;
    PERFORM retrieval.expire_generation_jobs();

    SET LOCAL ROLE generation_web_smoke;
    document:=retrieval.read_generation(owner_token,evidence,completed_receipt);
    ASSERT document->>'status'='found'
        AND document->'job'->>'state'='completed'
        AND document->'job'->'answer'->>'status'='insufficient_evidence',
        'the pending authorization deadline must not purge an already completed answer';
    ASSERT retrieval.read_generation(foreign_token,evidence,completed_receipt)
        ='{"status":"not_found"}'::jsonb;
    RESET ROLE;

    UPDATE catalog.program SET listed=false WHERE program_id='recovery';
    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.read_generation(owner_token,evidence,completed_receipt)
        ='{"status":"stale"}'::jsonb,
        'withdrawing a source must make an old generated result unavailable immediately';
    RESET ROLE;
    UPDATE catalog.program SET listed=true WHERE program_id='recovery';

    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,withdrawn_receipt,'Pergunta sobre uma aula',
        'generation-verification',true
    )->>'status'='accepted';
    RESET ROLE;
    SET LOCAL ROLE generation_worker_smoke;
    claimed:=retrieval.claim_generation();
    ASSERT claimed IS NOT NULL;
    ASSERT NOT claimed ? 'sources';
    internal_job:=(claimed->>'job_id')::uuid;
    first_lease:=(claimed->>'lease')::uuid;
    RESET ROLE;
    UPDATE agent_tools.execution execution
    SET authorization_xid=current_setting('learning.fixture_authorization_xid')::xid8
    WHERE execution.job_id=internal_job AND execution.attempt_no=1;
    UPDATE catalog.program SET listed=false WHERE program_id='recovery';
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.read_generation_sources(internal_job,first_lease) IS NULL,
        'withdrawing an approved source must revoke the typed tool before publication';
    ASSERT retrieval.finish_generation(
        internal_job,first_lease,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb
    )='failed', 'withdrawing a source during inference must block publication';
    RESET ROLE;
    ASSERT (SELECT state='failed' AND answer IS NULL AND question IS NULL
        FROM retrieval.generation_job WHERE job_id=internal_job);
    UPDATE catalog.program SET listed=true WHERE program_id='recovery';

    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,expired_receipt,'Pergunta que expirará',
        'generation-verification',true
    )->>'status'='accepted';
    RESET ROLE;
    UPDATE retrieval.generation_job job
    SET created_at=job.created_at-interval '20 minutes',
        expires_at=clock_timestamp()-interval '1 minute'
    WHERE job.receipt_id=expired_receipt;
    ASSERT retrieval.expire_generation_jobs()=1,
        'database maintenance must expire work independently of model-worker polling';
    SET LOCAL ROLE generation_worker_smoke;
    claimed:=retrieval.claim_generation();
    ASSERT claimed IS NULL, 'expired queued work must never be returned to a worker';
    RESET ROLE;
    SELECT count(*) INTO changed FROM retrieval.generation_job job
    WHERE job.receipt_id=expired_receipt;
    ASSERT changed=0;
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_tombstone tombstone
        WHERE tombstone.receipt_id=expired_receipt
    ), 'expiry cleanup must leave a replay fence';
    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,expired_receipt,'Pergunta que expirará',
        'generation-verification',true
    )->>'status'='gone', 'cleanup must fence a delayed retry';
    ASSERT retrieval.read_generation(owner_token,evidence,expired_receipt)
        ='{"status":"gone"}'::jsonb, 'owner can distinguish an expired receipt';
    RESET ROLE;
END
$test$;

ROLLBACK;

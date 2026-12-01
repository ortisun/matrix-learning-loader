#!/usr/bin/env bash
# Proves the generation approval upgrade against a disposable PostgreSQL 17.12 instance.
set -euo pipefail

cd "$(dirname "$0")/../.."

container="matrix-generation-approval-$(uuidgen | tr '[:upper:]' '[:lower:]')"
cleanup() {
    docker rm -fv "$container" >/dev/null 2>&1 || true
}
trap cleanup EXIT

password=$(openssl rand -hex 24)
docker run -d --network none --name "$container" -e POSTGRES_PASSWORD="$password" \
    matrix-learning-postgres:17.12 \
    postgres -c shared_preload_libraries=pg_cron,pg_stat_statements \
    -c cron.use_background_workers=on >/dev/null

db() {
    docker exec -i "$container" psql -XqAt -v ON_ERROR_STOP=1 \
        -U postgres -d postgres "$@"
}

ready=false
for ((attempt=0; attempt<80; attempt++)); do
    if [[ $(db -c "SELECT (SELECT count(*) FROM pg_extension)=10" 2>/dev/null) == t ]]; then
        ready=true
        break
    fi
    sleep 0.25
done
if [[ $ready != true ]]; then
    echo 'Disposable PostgreSQL did not become ready.' >&2
    exit 1
fi

for ((version=1; version<=51; version++)); do
    printf -v prefix '%04d_' "$version"
    migrations=(migrations/"$prefix"*.sql)
    if [[ ${#migrations[@]} != 1 || ! -f ${migrations[0]} ]]; then
        echo "Expected exactly one migration for $prefix" >&2
        exit 1
    fi
    db < "${migrations[0]}" >/dev/null
done

# Build the historical fixture against 0051. The application recovery seed
# follows the newest migration and may require columns introduced later.
db <<'SQL'
INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111'),
    ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
    (digest(repeat('d',64),'sha256'),'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
        '11111111-1111-4111-8111-111111111111','2099-01-01'),
    (digest(repeat('e',64),'sha256'),'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb',
        '22222222-2222-4222-8222-222222222222','2099-01-01');
INSERT INTO catalog.program(program_id,name,listed)
VALUES ('recovery','Historical upgrade fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES ('recovery','1.0','{"program":"recovery","version":"1.0","domains":[
    {"id":"source","objectives":[{"id":"approved-reference","competency":"Identify an approved reference."}]}
]}');
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id)
VALUES ('recovery','1.0','approved-reference','historical-reference',1,'pt-BR','Referência de restauração',
    'Conteúdo sintético complementar.',ARRAY['https://example.invalid/recovery'],'48480000-0000-4000-8000-000000000048');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES ('recovery','1.0','historical-reference','pt-BR',1,'historical-reviewer','Synthetic approval fixture');
DO $evidence$
DECLARE item jsonb;
BEGIN
    SELECT jsonb_build_object('kind',source.kind,'source_id',source.source_id,
        'revision',source.revision,
        'content_hash',retrieval.lesson_embedding_input_hash(source.title,source.body),
        'channel_ranks','[{"channel":"lexical","rank":1}]'::jsonb,'graph_path',NULL)
    INTO STRICT item FROM retrieval.authorized_source source
    WHERE source.kind='lesson' AND source.source_id='48480000-0000-4000-8000-000000000048';
    ASSERT retrieval.save_evidence_set(repeat('d',64),'48480000-0000-4000-8000-000000000049',
        jsonb_build_object('locale','pt-BR','program','recovery','curriculum','1.0',
            'channels','{"lexical":true,"graph":false,"semantic":false}'::jsonb,
            'embedding_model_id',NULL,'embedding_model_digest',NULL,'items',jsonb_build_array(item)))
        ->>'status'='created';
END
$evidence$;

INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest,enabled)
VALUES ('legacy-generation','qwen2.5:0.5b',repeat('a',64),true);

DO $legacy$
DECLARE
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    second_evidence constant uuid:='52510000-0000-4000-8000-000000000004';
    completed constant uuid:='52510000-0000-4000-8000-000000000001';
    queued constant uuid:='52510000-0000-4000-8000-000000000002';
    leased constant uuid:='52510000-0000-4000-8000-000000000003';
    claimed jsonb;
    source jsonb;
    answer jsonb;
BEGIN
    ASSERT retrieval.enqueue_generation(
        repeat('d',64),evidence,completed,'Qual é o conteúdo complementar?',
        'legacy-generation',true
    )->>'status'='accepted';
    claimed:=retrieval.claim_generation();
    ASSERT claimed->>'model_id'='legacy-generation';
    source:=claimed->'sources'->0;
    answer:=jsonb_build_object(
        'policy','grounded-draft/1','status','answered','claims',
        jsonb_build_array(jsonb_build_object(
            'text','O conteúdo é sintético e complementar.',
            'citation',source->>'citation','quote',source->>'excerpt',
            'source_id',source->>'source_id','revision',source->'revision',
            'content_hash',source->>'content_hash','start',0,
            'end',char_length(source->>'excerpt')
        ))
    );
    ASSERT retrieval.finish_generation(
        (claimed->>'job_id')::uuid,(claimed->>'lease')::uuid,'completed',answer
    )='completed';
    ASSERT retrieval.save_evidence_set(repeat('e',64),second_evidence,
        '{"locale":"pt-BR","program":null,"curriculum":null,
          "channels":{"lexical":true,"graph":false,"semantic":false},
          "embedding_model_id":null,"embedding_model_digest":null,"items":[]}')
        ->>'status'='created';
    ASSERT retrieval.enqueue_generation(
        repeat('e',64),second_evidence,leased,'Qual fonte pode ser consultada?',
        'legacy-generation',true
    )->>'status'='accepted';
    claimed:=retrieval.claim_generation();
    ASSERT claimed->>'model_id'='legacy-generation' AND claimed->'sources'='[]'::jsonb;
    ASSERT retrieval.enqueue_generation(
        repeat('d',64),evidence,queued,'Qual fonte pode ser consultada?',
        'legacy-generation',true
    )->>'status'='accepted';
END
$legacy$;
SQL

db < migrations/0052_generation_model_approval.sql >/dev/null

db <<'SQL'
CREATE ROLE generation_web_smoke NOLOGIN;
CREATE ROLE generation_worker_smoke NOLOGIN;
GRANT USAGE ON SCHEMA retrieval TO generation_web_smoke,generation_worker_smoke;
GRANT EXECUTE ON FUNCTION retrieval.enqueue_generation(text,uuid,uuid,text,text,boolean),
    retrieval.read_generation(text,uuid,uuid) TO generation_web_smoke;
GRANT EXECUTE ON FUNCTION retrieval.claim_generation(),
    retrieval.finish_generation(uuid,uuid,text,jsonb) TO generation_worker_smoke;

INSERT INTO retrieval.generation_model_approval(
    approval_id,provider_model,provider_digest,prompt_policy,prompt_sha256,
    dataset_sha256,capture_sha256,report_sha256,reviewer
) VALUES (
    '52520000-0000-4000-8000-000000000052','qwen2.5:0.5b',repeat('b',64),
    'grounded-draft/1',repeat('c',64),repeat('d',64),repeat('e',64),repeat('f',64),
    'Synthetic approval reviewer'
);

DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    legacy_completed constant uuid:='52510000-0000-4000-8000-000000000001';
    legacy_queued constant uuid:='52510000-0000-4000-8000-000000000002';
    legacy_leased constant uuid:='52510000-0000-4000-8000-000000000003';
    approval constant uuid:='52520000-0000-4000-8000-000000000052';
    approved_receipt constant uuid:='52520000-0000-4000-8000-000000000001';
    rejected_receipt constant uuid:='52520000-0000-4000-8000-000000000002';
    accepted jsonb;
    claimed jsonb;
    document jsonb;
    claimed_job_id uuid;
    claimed_lease_id uuid;
    untrusted_role text;
    private_table text;
BEGIN
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_model model
        WHERE model.model_id='legacy-generation' AND NOT model.enabled
          AND model.retired AND model.approval_id IS NULL
    ), 'the pre-approval registry must migrate disabled and permanently retired';
    ASSERT NOT retrieval.generation_model_available('legacy-generation');

    SET LOCAL ROLE generation_web_smoke;
    document:=retrieval.read_generation(owner_token,evidence,legacy_completed);
    ASSERT document->>'status'='found'
       AND document->'job'->>'state'='completed'
       AND document->'job'->'answer'->>'policy'='grounded-draft/1',
       'a completed historical receipt must survive the approval upgrade';
    document:=retrieval.read_generation(owner_token,evidence,legacy_queued);
    ASSERT document->>'status'='found' AND document->'job'->>'state'='queued',
       'queued legacy work must remain visible until the worker rejects its retired pin';

    RESET ROLE;
    SELECT job_id,lease_id INTO STRICT claimed_job_id,claimed_lease_id
    FROM retrieval.generation_job WHERE receipt_id=legacy_leased AND state='leased';
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.finish_generation(claimed_job_id,claimed_lease_id,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb
    )='failed', 'a lease already active during migration must fail publication';
    ASSERT retrieval.claim_generation() IS NULL,
       'a retired legacy model must never be returned to a worker';
    RESET ROLE;
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_job job
        WHERE job.receipt_id=legacy_queued AND job.state='failed'
          AND job.failure='unavailable' AND job.question IS NULL
          AND job.session_hash IS NULL AND job.answer IS NULL
    ), 'claiming must fail and scrub queued work tied to a retired model';
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_job job
        WHERE job.receipt_id=legacy_completed AND job.state='completed'
    ), 'rejecting queued legacy work must not alter historical results';

    BEGIN
        INSERT INTO retrieval.generation_model(
            model_id,provider_model,provider_digest,enabled
        ) VALUES ('unapproved-enabled','qwen2.5:0.5b',repeat('1',64),true);
        RAISE EXCEPTION 'an enabled model without an approval was accepted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    INSERT INTO retrieval.generation_model(
        model_id,provider_model,provider_digest,enabled
    ) VALUES ('unapproved-disabled','qwen2.5:0.5b',repeat('2',64),false);
    BEGIN
        UPDATE retrieval.generation_model SET enabled=true
        WHERE model_id='unapproved-disabled';
        RAISE EXCEPTION 'an unapproved disabled model was enabled';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    DELETE FROM retrieval.generation_model WHERE model_id='unapproved-disabled';

    BEGIN
        INSERT INTO retrieval.generation_model(
            model_id,provider_model,provider_digest,approval_id,enabled
        ) VALUES ('mismatched-pin','qwen2.5:0.5b',repeat('3',64),approval,false);
        RAISE EXCEPTION 'an approval was accepted for a different provider digest';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    BEGIN
        INSERT INTO retrieval.generation_model(
            model_id,provider_model,provider_digest,approval_id,enabled
        ) VALUES ('mismatched-provider','different:1',repeat('b',64),approval,false);
        RAISE EXCEPTION 'an approval was accepted for a different provider model';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    INSERT INTO retrieval.generation_model(
        model_id,provider_model,provider_digest,approval_id,enabled
    ) VALUES ('approved-generation','qwen2.5:0.5b',repeat('b',64),approval,false);
    ASSERT NOT retrieval.generation_model_available('approved-generation');
    UPDATE retrieval.generation_model SET enabled=true
    WHERE model_id='approved-generation';
    ASSERT retrieval.generation_model_available('approved-generation'),
       'an exact approved nonretired pin must be available after enablement';

    BEGIN
        INSERT INTO retrieval.generation_model(
            model_id,provider_model,provider_digest,approval_id,enabled
        ) VALUES ('shared-approval','qwen2.5:0.5b',repeat('b',64),approval,false);
        RAISE EXCEPTION 'one approval was shared across registry identities';
    EXCEPTION WHEN unique_violation THEN NULL;
    END;
    BEGIN
        UPDATE retrieval.generation_model_approval SET reviewer='Changed reviewer'
        WHERE approval_id=approval;
        RAISE EXCEPTION 'an approval record was updated';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        DELETE FROM retrieval.generation_model_approval WHERE approval_id=approval;
        RAISE EXCEPTION 'an approval record was deleted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    SET LOCAL ROLE generation_web_smoke;
    accepted:=retrieval.enqueue_generation(
        owner_token,evidence,approved_receipt,'Qual conteúdo foi aprovado?',
        'approved-generation',true
    );
    ASSERT accepted->>'status'='accepted'
       AND accepted->'job'->>'state'='queued'
       AND accepted->'job'->>'model_id'='approved-generation',
       'an approved model must accept new owner-scoped work';
    RESET ROLE;

    SET LOCAL ROLE generation_worker_smoke;
    claimed:=retrieval.claim_generation();
    ASSERT claimed->>'model_id'='approved-generation'
       AND claimed->>'provider_model'='qwen2.5:0.5b'
       AND claimed->>'provider_digest'=repeat('b',64),
       'the worker must receive the exact approved provider pin';
    claimed_job_id:=(claimed->>'job_id')::uuid;
    claimed_lease_id:=(claimed->>'lease')::uuid;
    RESET ROLE;

    UPDATE retrieval.generation_model SET enabled=false
    WHERE model_id='approved-generation';
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_model model
        WHERE model.model_id='approved-generation' AND NOT model.enabled AND model.retired
    ), 'disabling an approved registry must retire its identity';
    ASSERT NOT retrieval.generation_model_available('approved-generation');

    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.finish_generation(
        claimed_job_id,claimed_lease_id,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb
    )='failed', 'revocation while leased must prevent publishing the result';
    RESET ROLE;
    ASSERT EXISTS (
        SELECT FROM retrieval.generation_job job
        WHERE job.job_id=claimed_job_id AND job.state='failed' AND job.failure='unavailable'
          AND job.answer IS NULL AND job.question IS NULL AND job.session_hash IS NULL
    ), 'a revoked leased job must be terminal and scrubbed';

    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.enqueue_generation(
        owner_token,evidence,rejected_receipt,'Outra pergunta aprovada?',
        'approved-generation',true
    )->>'status'='unavailable', 'a retired model must reject new owner work';
    RESET ROLE;

    BEGIN
        UPDATE retrieval.generation_model SET enabled=true
        WHERE model_id='approved-generation';
        RAISE EXCEPTION 'a retired model identity was reactivated';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        DELETE FROM retrieval.generation_model WHERE model_id='approved-generation';
        RAISE EXCEPTION 'a retired model identity was deleted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        UPDATE retrieval.generation_model SET enabled=true
        WHERE model_id='legacy-generation';
        RAISE EXCEPTION 'a migrated legacy model identity was reactivated';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        DELETE FROM retrieval.generation_model WHERE model_id='legacy-generation';
        RAISE EXCEPTION 'a migrated legacy model identity was deleted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    FOREACH untrusted_role IN ARRAY ARRAY[
        'generation_web_smoke','generation_worker_smoke'
    ]::text[] LOOP
        FOREACH private_table IN ARRAY ARRAY[
            'retrieval.generation_model_approval','retrieval.generation_model',
            'retrieval.generation_job','retrieval.generation_tombstone',
            'retrieval.evidence_set','retrieval.evidence_item'
        ]::text[] LOOP
            ASSERT NOT (
                has_table_privilege(untrusted_role,private_table,'SELECT')
                OR has_table_privilege(untrusted_role,private_table,'INSERT')
                OR has_table_privilege(untrusted_role,private_table,'UPDATE')
                OR has_table_privilege(untrusted_role,private_table,'DELETE')
                OR has_table_privilege(untrusted_role,private_table,'TRUNCATE')
                OR has_table_privilege(untrusted_role,private_table,'REFERENCES')
                OR has_table_privilege(untrusted_role,private_table,'TRIGGER')
            ), format('%s has raw privileges on %s',untrusted_role,private_table);
        END LOOP;
    END LOOP;
    ASSERT NOT has_function_privilege(
        'generation_web_smoke','retrieval.generation_model_available(text)','EXECUTE'
    ) AND NOT has_function_privilege(
        'generation_web_smoke','retrieval.claim_generation()','EXECUTE'
    ) AND NOT has_function_privilege(
        'generation_worker_smoke',
        'retrieval.enqueue_generation(text,uuid,uuid,text,text,boolean)','EXECUTE'
    ), 'web and worker roles must retain only their narrow operations';
    ASSERT NOT EXISTS (
        SELECT FROM pg_roles role
        WHERE role.rolname IN ('generation_web_smoke','generation_worker_smoke')
          AND (role.rolsuper OR role.rolcreaterole OR role.rolcreatedb OR role.rolbypassrls)
    ), 'smoke roles must not hold administrative grant capabilities';
END
$test$;
SQL

echo 'Generation approval migration, retirement fencing, history and least privilege passed.'

# Keep a lease issued by the last pre-tool contract across the 0059 upgrade.
db <<'SQL'
INSERT INTO retrieval.generation_model_approval(
    approval_id,provider_model,provider_digest,prompt_policy,prompt_sha256,
    dataset_sha256,capture_sha256,report_sha256,reviewer
) VALUES ('52520000-0000-4000-8000-000000000059','qwen2.5:0.5b',repeat('c',64),
    'grounded-draft/1',repeat('d',64),repeat('e',64),repeat('f',64),repeat('a',64),'Synthetic tool upgrade reviewer');
INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest,enabled,approval_id)
VALUES ('tool-upgrade-generation','qwen2.5:0.5b',repeat('c',64),true,
    '52520000-0000-4000-8000-000000000059');
DO $legacy_tool$
DECLARE claim jsonb;
BEGIN
    ASSERT retrieval.enqueue_generation(repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '59590000-0000-4000-8000-000000000001','Qual trecho foi aprovado?',
        'tool-upgrade-generation',true)->>'status'='accepted';
    claim:=retrieval.claim_generation();
    ASSERT claim->>'model_id'='tool-upgrade-generation' AND jsonb_array_length(claim->'sources')=1;
END
$legacy_tool$;
SQL
for ((version=53; version<=59; version++)); do
    printf -v prefix '%04d_' "$version"
    migrations=(migrations/"$prefix"*.sql)
    if [[ ${#migrations[@]} != 1 || ! -f ${migrations[0]} ]]; then
        echo "Expected exactly one migration for $prefix" >&2
        exit 1
    fi
    db < "${migrations[0]}" >/dev/null
done
db <<'SQL'
DO $grant$
BEGIN
    ASSERT NOT has_function_privilege('generation_worker_smoke',
        'retrieval.read_generation_sources(uuid,uuid)','EXECUTE');
END
$grant$;
GRANT EXECUTE ON FUNCTION retrieval.read_generation_sources(uuid,uuid) TO generation_worker_smoke;
DO $old_lease$
DECLARE old_job uuid;old_lease uuid;
BEGIN
    SELECT job_id,lease_id INTO STRICT old_job,old_lease
    FROM retrieval.generation_job WHERE receipt_id='59590000-0000-4000-8000-000000000001';
    SET LOCAL ROLE generation_worker_smoke;
    ASSERT retrieval.read_generation_sources(old_job,old_lease) IS NULL;
    ASSERT retrieval.finish_generation(old_job,old_lease,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb)='invalid';
    RESET ROLE;
    ASSERT EXISTS(SELECT FROM examination.web_request_permit WHERE id=old_lease AND expires_at>clock_timestamp());
    ASSERT NOT EXISTS(SELECT FROM agent_tools.execution WHERE job_id=old_job);
    UPDATE examination.web_request_permit SET issued_at=clock_timestamp()-interval '1 minute',
        expires_at=clock_timestamp()-interval '1 second' WHERE id=old_lease;
    UPDATE retrieval.generation_job SET lease_expires_at=clock_timestamp()-interval '1 second'
    WHERE job_id=old_job;
END
$old_lease$;
SET ROLE generation_worker_smoke;
WITH claimed AS MATERIALIZED (SELECT retrieval.claim_generation() job)
SELECT job::text AS committed_claim,
       retrieval.read_generation_sources((job->>'job_id')::uuid,(job->>'lease')::uuid) IS NULL AS commit_required
FROM claimed \gset
SELECT set_config('fixture.claim', :'committed_claim', false) AS claim_configured \gset
SELECT set_config('fixture.commit_required', :'commit_required', false) AS guard_configured \gset
DO $reclaimed$
DECLARE job jsonb:=current_setting('fixture.claim')::jsonb; sources jsonb;
BEGIN
    ASSERT current_setting('fixture.commit_required')::boolean AND NOT job ? 'sources';
    sources:=retrieval.read_generation_sources((job->>'job_id')::uuid,(job->>'lease')::uuid);
    ASSERT sources->0->>'excerpt'='Conteúdo sintético complementar.';
    ASSERT retrieval.finish_generation((job->>'job_id')::uuid,(job->>'lease')::uuid,'completed',
        '{"policy":"grounded-draft/1","status":"insufficient_evidence","claims":[]}'::jsonb)='completed';
END
$reclaimed$;
RESET ROLE;
DO $history$
BEGIN
    ASSERT EXISTS(SELECT FROM agent_tools.execution execution
        JOIN retrieval.generation_job job USING(job_id)
        WHERE job.receipt_id='59590000-0000-4000-8000-000000000001'
          AND job.attempts=2 AND execution.attempt_no=2 AND execution.executed_at IS NOT NULL);
    SET LOCAL ROLE generation_web_smoke;
    ASSERT retrieval.read_generation(repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '52510000-0000-4000-8000-000000000001')->'job'->>'state'='completed';
    RESET ROLE;
END
$history$;
SQL
echo 'Agent tool upgrade preserved history, fenced legacy work, and audited a reclaimed lease.'

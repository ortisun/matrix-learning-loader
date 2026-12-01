\set ON_ERROR_STOP on
BEGIN;
GRANT EXECUTE ON FUNCTION retrieval.read_generation(text,uuid,uuid) TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION memory.generation_card_source(text,uuid,uuid,smallint),
    memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint)
    TO app_recovery_reader;
CREATE ROLE app_recovery_generation NOLOGIN;
GRANT USAGE ON SCHEMA retrieval TO app_recovery_generation;
GRANT EXECUTE ON FUNCTION retrieval.claim_generation(),
    retrieval.read_generation_sources(uuid,uuid),
    retrieval.finish_generation(uuid,uuid,text,jsonb) TO app_recovery_generation;
INSERT INTO retrieval.generation_model_approval(approval_id,provider_model,provider_digest,
    prompt_policy,prompt_sha256,dataset_sha256,capture_sha256,report_sha256,reviewer)
VALUES ('52520000-0000-4000-8000-000000000053','qwen2.5:0.5b',
        'a8b0c51577010a279d933d14c2a8ab4b268079d44c5c8830c0a93900f1827c67','grounded-draft/1',
        repeat('a',64),repeat('b',64),repeat('c',64),repeat('d',64),'Synthetic recovery fixture');
INSERT INTO retrieval.generation_model(model_id,provider_model,provider_digest,enabled,approval_id)
VALUES ('recovery-generation','qwen2.5:0.5b',
        'a8b0c51577010a279d933d14c2a8ab4b268079d44c5c8830c0a93900f1827c67',true,
        '52520000-0000-4000-8000-000000000053');
DO $enqueue$
BEGIN
    ASSERT retrieval.enqueue_generation(repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050','Qual é o conteúdo complementar?',
        'recovery-generation',true)->>'status'='accepted';
END
$enqueue$;
COMMIT;

SET ROLE app_recovery_generation;
SELECT retrieval.claim_generation()::text AS claim \gset
SELECT set_config('fixture.claim', :'claim', false);
DO $test$
DECLARE
    job jsonb:=current_setting('fixture.claim')::jsonb;
    source jsonb;
    draft jsonb;
BEGIN
    ASSERT NOT job ? 'sources';
    source:=retrieval.read_generation_sources((job->>'job_id')::uuid,(job->>'lease')::uuid)->0;
    ASSERT source->>'citation'='S2';
    draft:=jsonb_build_object('policy','grounded-draft/1','status','answered','claims',
        jsonb_build_array(jsonb_build_object('text','O conteúdo é sintético e complementar.',
            'citation',source->>'citation','quote',source->>'excerpt','source_id',source->>'source_id',
            'revision',source->'revision','content_hash',source->>'content_hash','start',0,
            'end',char_length(source->>'excerpt'))));
    ASSERT retrieval.finish_generation((job->>'job_id')::uuid,(job->>'lease')::uuid,
        'completed',draft)='completed';
END
$test$;
RESET fixture.claim;
RESET ROLE;
DO $confirm_card$
BEGIN
    ASSERT memory.create_generation_card(
        repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,
        '60000000-0060-4060-8060-000000000060','Complete a referência de restauração.',
        'complementar',91::smallint
    )='created';
END
$confirm_card$;
INSERT INTO memory.review(card_id,sequence,rating,elapsed_days,target,stability,stability_fast,
    difficulty,interval_days,due_at,scheduler,parameters)
VALUES ('60000000-0060-4060-8060-000000000060',1,3,0,.91,1,1,5,1,
    '2099-01-02','recovery-fixture',ARRAY[0.1]::real[]);
DO $enqueue$
BEGIN
    ASSERT retrieval.enqueue_generation(repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000051','Qual fonte pode ser consultada?',
        'recovery-generation',true)->>'status'='accepted';
END
$enqueue$;

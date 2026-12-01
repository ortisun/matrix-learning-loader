\set ON_ERROR_STOP on
BEGIN;

DO $test$
BEGIN
    ASSERT NOT has_function_privilege('public',
        'memory.generation_card_source(text,uuid,uuid,smallint)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint)','EXECUTE');
    ASSERT has_function_privilege('app_recovery_reader',
        'memory.generation_card_source(text,uuid,uuid,smallint)','EXECUTE');
    ASSERT has_function_privilege('app_recovery_reader',
        'memory.create_generation_card(text,uuid,uuid,smallint,uuid,text,text,smallint)','EXECUTE');
    ASSERT NOT has_table_privilege('app_recovery_reader','memory.generated_card',
        'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER'),
        'generated lineage is not a raw web grant';
END
$test$;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    foreign_token constant text:=repeat('e',64);
    strict_token constant text:=repeat('f',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    completed_receipt constant uuid:='50500000-0000-4000-8000-000000000050';
    pending_receipt constant uuid:='50500000-0000-4000-8000-000000000051';
    card constant uuid:='60600000-0000-4000-8000-000000000060';
    ordinary_card constant uuid:='60600000-0000-4000-8000-000000000061';
    visual_card constant uuid:='55555555-0055-4555-8555-555555555555';
    source jsonb;
BEGIN
    source:=memory.generation_card_source(owner_token,evidence,completed_receipt,1::smallint);
    ASSERT source->'source'->>'content_hash' ~ '^[0-9a-f]{64}$';
    ASSERT source #- '{source,content_hash}'=jsonb_build_object('status','found','source',jsonb_build_object(
        'text','O conteúdo é sintético e complementar.',
        'quote','Conteúdo sintético complementar.',
        'title','Referência de restauração',
        'source_id','48480000-0000-4000-8000-000000000048',
        'revision',1,
        'locale','pt-BR')),
        'only the editable claim and verified source projection are returned';
    ASSERT memory.generation_card_source(owner_token,evidence,completed_receipt,2::smallint)
        ='{"status":"not_found"}'::jsonb;
    ASSERT memory.generation_card_source(owner_token,evidence,completed_receipt,3::smallint)
        ='{"status":"not_found"}'::jsonb;
    ASSERT memory.generation_card_source(owner_token,evidence,pending_receipt,1::smallint)
        ='{"status":"not_found"}'::jsonb,
        'an unanswered generation has no card source';
    ASSERT memory.generation_card_source(foreign_token,evidence,completed_receipt,1::smallint)
        ='{"status":"not_found"}'::jsonb,
        'foreign learners cannot discover generation claims';
    ASSERT memory.generation_card_source(strict_token,evidence,completed_receipt,1::smallint)
        ='{"status":"restricted"}'::jsonb;

    ASSERT memory.create_generation_card(owner_token,evidence,completed_receipt,1::smallint,card,
        'Qual conteúdo devo recordar?','Conteúdo sintético complementar.',92::smallint)='created';
    ASSERT memory.create_generation_card(owner_token,evidence,completed_receipt,1::smallint,card,
        'Qual conteúdo devo recordar?','Conteúdo sintético complementar.',92::smallint)='replayed';
    ASSERT memory.create_generation_card(owner_token,evidence,completed_receipt,1::smallint,card,
        'Pergunta alterada','Conteúdo sintético complementar.',92::smallint)='conflict';
    ASSERT memory.create_generation_card(foreign_token,evidence,completed_receipt,1::smallint,
        gen_random_uuid(),'Estrangeira','Não deve existir',92::smallint)='not_found';
    ASSERT memory.create_generation_card(strict_token,evidence,completed_receipt,1::smallint,
        gen_random_uuid(),'Bloqueada','Não deve existir',92::smallint)='restricted';
    ASSERT memory.create_generation_card(owner_token,evidence,completed_receipt,3::smallint,
        gen_random_uuid(),'Inválida','Não deve existir',92::smallint)='invalid';
    ASSERT memory.create_generation_card(owner_token,evidence,pending_receipt,1::smallint,
        gen_random_uuid(),'Sem resposta','Não deve existir',92::smallint)='not_found';

    RESET ROLE;
    INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target)
    VALUES(ordinary_card,'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
        '11111111-1111-4111-8111-111111111111','48480000-0000-4000-8000-000000000048',
        'Cartão comum','Sem linhagem gerada',0.92);
    SET LOCAL ROLE app_recovery_reader;
    ASSERT memory.create_generation_card(owner_token,evidence,completed_receipt,1::smallint,
        ordinary_card,'Cartão comum','Sem linhagem gerada',92::smallint)='conflict',
        'an ordinary card id cannot be rebound';
    ASSERT memory.create_generation_card(owner_token,evidence,completed_receipt,1::smallint,
        visual_card,'Qual cor está oculta?','Vermelho',91::smallint)='conflict',
        'a foreign visual-card id still conflicts globally';
END
$test$;
RESET ROLE;

DO $test$
DECLARE requested_card constant uuid:='60600000-0000-4000-8000-000000000060';
BEGIN
    ASSERT (SELECT edition_id='48480000-0000-4000-8000-000000000048'
        AND mistake_entry_id IS NULL AND target=0.92::real
        FROM memory.card stored WHERE stored.id=requested_card),
        'the confirmed card is an ordinary pinned lesson card';
    ASSERT (SELECT claim_ordinal=1 AND source_id='48480000-0000-4000-8000-000000000048'
        AND source_revision=1 AND source_locale='pt-BR'
        AND source_content_hash ~ '^[0-9a-f]{64}$'
        AND source_text='O conteúdo é sintético e complementar.'
        AND source_quote='Conteúdo sintético complementar.'
        AND policy='citation-cloze/1'
        FROM memory.generated_card stored WHERE stored.card_id=requested_card),
        'lineage stores the verified source snapshot and policy';
    INSERT INTO memory.review(card_id,sequence,rating,elapsed_days,target,predicted_recall,
        stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
    VALUES(requested_card,1,3,0,0.92,NULL,1,1,5,1,'2099-01-02','fixture',ARRAY[0.1]::real[]);
END
$test$;

DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    receipt constant uuid:='50500000-0000-4000-8000-000000000050';
    original_answer jsonb;
BEGIN
    SELECT answer INTO STRICT original_answer FROM retrieval.generation_job
    WHERE receipt_id=receipt;
    UPDATE retrieval.generation_job SET answer=jsonb_set(original_answer,
        '{claims,0,quote}','"texto adulterado"'::jsonb) WHERE receipt_id=receipt;
    SET LOCAL ROLE app_recovery_reader;
    ASSERT memory.generation_card_source(owner_token,evidence,receipt,1::smallint)
        ='{"status":"not_found"}'::jsonb,
        'a claim that no longer matches its canonical source fails closed';
    RESET ROLE;
    UPDATE retrieval.generation_job SET answer=jsonb_set(original_answer,
        '{claims,0,end}','4294967295'::jsonb) WHERE receipt_id=receipt;
    SET LOCAL ROLE app_recovery_reader;
    ASSERT memory.generation_card_source(owner_token,evidence,receipt,1::smallint)
        ='{"status":"not_found"}'::jsonb,
        'a valid u32 outside the bounded excerpt cannot overflow an integer cast';
    RESET ROLE;
    UPDATE retrieval.generation_job SET answer=original_answer WHERE receipt_id=receipt;

    UPDATE catalog.program SET listed=false WHERE program_id='recovery';
    SET LOCAL ROLE app_recovery_reader;
    ASSERT memory.generation_card_source(owner_token,evidence,receipt,1::smallint)
        ='{"status":"stale"}'::jsonb;
    ASSERT memory.create_generation_card(owner_token,evidence,receipt,1::smallint,
        gen_random_uuid(),'Fonte retirada','Não deve existir',90::smallint)='stale';
    RESET ROLE;
    UPDATE catalog.program SET listed=true WHERE program_id='recovery';
END
$test$;

CREATE FUNCTION pg_temp.expire_generation_card_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $trigger$
BEGIN
    UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
    WHERE token_hash=public.digest(repeat('d',64),'sha256');
    RETURN NEW;
END
$trigger$;
CREATE TRIGGER expire_generation_card_session
BEFORE INSERT ON memory.generated_card
FOR EACH ROW WHEN (NEW.card_id='60600000-0000-4000-8000-000000000062')
EXECUTE FUNCTION pg_temp.expire_generation_card_session();

SET LOCAL ROLE app_recovery_reader;
DO $test$
BEGIN
    ASSERT memory.create_generation_card(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,
        '60600000-0000-4000-8000-000000000062',
        'Sessão expirando','Não deve ser persistido',90::smallint)='unauthenticated';
END
$test$;
RESET ROLE;
DO $test$
BEGIN
    ASSERT NOT EXISTS(SELECT FROM memory.card
        WHERE id='60600000-0000-4000-8000-000000000062');
    ASSERT NOT EXISTS(SELECT FROM memory.generated_card
        WHERE card_id='60600000-0000-4000-8000-000000000062'),
        'late authentication failure rolls both inserts back';
END
$test$;

DO $test$
BEGIN
    ASSERT retrieval.delete_evidence_set(repeat('d',64),
        '48480000-0000-4000-8000-000000000049')='deleted';
END
$test$;
DO $test$
BEGIN
    ASSERT NOT EXISTS(SELECT FROM memory.generated_card
        WHERE card_id='60600000-0000-4000-8000-000000000060'),
        'generation deletion detaches lineage';
    ASSERT EXISTS(SELECT FROM memory.card
        WHERE id='60600000-0000-4000-8000-000000000060');
    ASSERT EXISTS(SELECT FROM memory.review
        WHERE card_id='60600000-0000-4000-8000-000000000060' AND sequence=1),
        'the learner-confirmed card and FSRS history survive source cleanup';
END
$test$;
SET LOCAL ROLE app_recovery_reader;
DO $test$
BEGIN
    ASSERT memory.generation_card_source(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)
        ='{"status":"gone"}'::jsonb;
END
$test$;
RESET ROLE;

ROLLBACK;

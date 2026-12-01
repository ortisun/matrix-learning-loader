\set ON_ERROR_STOP on
BEGIN;

DO $test$
BEGIN
    ASSERT NOT has_function_privilege('public',
        'content.generated_lesson_source(text,uuid,uuid,smallint)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'content.create_generated_lesson(text,uuid,uuid,smallint,uuid,jsonb,text,text,text)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'content.lesson_generation_provenance(text,uuid,uuid)','EXECUTE');
    ASSERT NOT has_table_privilege('app_recovery_reader','content.generated_lesson_origin',
        'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER');
    ASSERT NOT EXISTS(
        SELECT FROM information_schema.columns
        WHERE table_schema='content' AND table_name='generated_lesson_origin'
          AND column_name IN ('question','lesson_title','lesson_body')
    ), 'private prompts and duplicate lesson material are not provenance';
END
$test$;

GRANT EXECUTE ON FUNCTION
    content.generated_lesson_source(text,uuid,uuid,smallint),
    content.create_generated_lesson(text,uuid,uuid,smallint,uuid,jsonb,text,text,text),
    content.lesson_generation_provenance(text,uuid,uuid),
    content.approve_browser_edition(text,uuid,uuid,text,text),
    content.author_store_lesson(text,uuid,text,text,text,integer,text,text,text,text[]),
    retrieval.delete_evidence_set(text,uuid)
TO app_recovery_reader;

CREATE ROLE generated_lesson_raw_author NOLOGIN;
GRANT USAGE ON SCHEMA content,curriculum TO generated_lesson_raw_author;
GRANT SELECT ON curriculum.objective TO generated_lesson_raw_author;
GRANT INSERT ON content.lesson TO generated_lesson_raw_author;
GRANT SELECT ON content.lesson TO generated_lesson_raw_author;
GRANT UPDATE(title) ON content.lesson TO generated_lesson_raw_author;

CREATE ROLE generated_lesson_raw_reviewer NOLOGIN;
GRANT USAGE ON SCHEMA content TO generated_lesson_raw_reviewer;
GRANT INSERT ON content.approval TO generated_lesson_raw_reviewer;

SELECT set_config('test.generated_program',public_id::text,true)
FROM catalog.program WHERE program_id='recovery';

SET LOCAL ROLE generated_lesson_raw_author;
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls
) VALUES (
    'recovery','1.0','restore-private-state','ordinary-raw-family',1,'en-US',
    'Ordinary raw lesson','Legacy least-privilege authoring remains available.',
    ARRAY['https://example.invalid/ordinary']
);
UPDATE content.lesson SET title='Ordinary raw lesson revised'
WHERE program_id='recovery' AND curriculum_version='1.0'
  AND lesson_id='ordinary-raw-family' AND locale='en-US' AND revision=1;
RESET ROLE;

SET LOCAL ROLE generated_lesson_raw_reviewer;
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
    'recovery','1.0','ordinary-raw-family','en-US',1,
    'legacy-raw-reviewer','Ordinary legacy review remains valid'
);
SET CONSTRAINTS ALL IMMEDIATE;
SET CONSTRAINTS ALL DEFERRED;
RESET ROLE;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    strict_token constant text:=repeat('f',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    receipt constant uuid:='50500000-0000-4000-8000-000000000050';
    source_document jsonb;
    selected_source jsonb;
    program_public uuid:=current_setting('test.generated_program')::uuid;
BEGIN
    source_document:=content.generated_lesson_source(
        owner_token,evidence,receipt,1::smallint
    );
    ASSERT source_document->>'status'='found';
    selected_source:=source_document->'source';
    ASSERT (SELECT array_agg(key ORDER BY key) FROM jsonb_object_keys(selected_source) key)=
        ARRAY['content_hash','curriculum','locale','model_digest','model_id','objective',
              'program_id','program_name','quote','revision','source_id','source_urls',
              'text','title']::text[];
    ASSERT selected_source->>'text'='O conteúdo é sintético e complementar.'
       AND selected_source->>'quote'='Conteúdo sintético complementar.'
       AND selected_source->>'title'='Referência de restauração'
       AND selected_source->>'source_id'='48480000-0000-4000-8000-000000000048'
       AND selected_source->>'revision'='1'
       AND selected_source->>'locale'='pt-BR'
       AND selected_source->>'content_hash' ~ '^[0-9a-f]{64}$'
       AND selected_source->>'model_id'='recovery-generation'
       AND selected_source->>'model_digest'=
           'a8b0c51577010a279d933d14c2a8ab4b268079d44c5c8830c0a93900f1827c67'
       AND (selected_source->>'program_id')::uuid=program_public
       AND selected_source->>'program_name'='Recovery qualification'
       AND selected_source->>'curriculum'='1.0'
       AND selected_source->>'objective'='restore-private-state'
       AND selected_source->'source_urls'=
           '["https://example.invalid/recovery"]'::jsonb;
    ASSERT NOT source_document ? 'question' AND NOT source_document ? 'job'
       AND NOT selected_source ? 'excerpt' AND NOT selected_source ? 'citation';
    ASSERT content.generated_lesson_source(owner_token,evidence,receipt,2::smallint)
        ='{"status":"not_found"}'::jsonb;
    ASSERT content.generated_lesson_source(strict_token,evidence,receipt,1::smallint)
        ='{"status":"restricted"}'::jsonb;
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    DELETE FROM identity.platform_catalog_manager
    WHERE tenant_id='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
      AND user_id='11111111-1111-4111-8111-111111111111';
    SET LOCAL ROLE app_recovery_reader;
    ASSERT content.generated_lesson_source(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)
        ='{"status":"forbidden"}'::jsonb;
    RESET ROLE;
    INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
        ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
         '11111111-1111-4111-8111-111111111111');
END
$test$;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    token constant text:=repeat('d',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    receipt constant uuid:='50500000-0000-4000-8000-000000000050';
    nonce constant uuid:='62620000-0000-4000-8000-000000000062';
    source jsonb:=content.generated_lesson_source(
        token,evidence,receipt,1::smallint)->'source';
    made record;
    replay record;
BEGIN
    SELECT * INTO STRICT made FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,nonce,source,
        'generated-editorial','Generated editorial',
        'A grounded generated editorial lesson.'
    );
    ASSERT made.status='created' AND made.edition_id IS NOT NULL;
    PERFORM set_config('test.generated_edition',made.edition_id::text,true);

    SELECT * INTO STRICT replay FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,nonce,source,
        'generated-editorial','Generated editorial',
        'A grounded generated editorial lesson.'
    );
    ASSERT replay.status='replayed' AND replay.edition_id=made.edition_id;
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,nonce,source,
        'generated-editorial','Changed title',
        'A grounded generated editorial lesson.'))='conflict';
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,nonce,source,
        'different-family','Generated editorial',
        'A grounded generated editorial lesson.'))='conflict';
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,gen_random_uuid(),source,
        'generated-editorial','Generated editorial',
        'A grounded generated editorial lesson.'))='conflict';
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,gen_random_uuid(),
        source||'{"title":"changed"}'::jsonb,'another-family','Title','Body'))='stale';
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,gen_random_uuid(),source,
        repeat('x',97),'Title','Body'))='invalid';
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,gen_random_uuid(),source,
        'another-family',repeat('x',201),'Body'))='invalid';
    ASSERT (SELECT status FROM content.create_generated_lesson(
        token,evidence,receipt,1::smallint,gen_random_uuid(),source,
        'another-family','Title',repeat('x',61441)))='invalid';
END
$test$;
RESET ROLE;

DO $test$
DECLARE origin content.generated_lesson_origin%ROWTYPE;
BEGIN
    SELECT stored.* INTO STRICT origin FROM content.generated_lesson_origin stored
    WHERE stored.origin_edition_id=current_setting('test.generated_edition')::uuid;
    ASSERT origin.actor_tenant_id='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
       AND origin.actor_user_id='11111111-1111-4111-8111-111111111111'
       AND origin.request_nonce='62620000-0000-4000-8000-000000000062'
       AND origin.evidence_id='48480000-0000-4000-8000-000000000049'
       AND origin.receipt_id='50500000-0000-4000-8000-000000000050'
       AND origin.claim_ordinal=1
       AND origin.program_id='recovery' AND origin.curriculum_version='1.0'
       AND origin.objective_id='restore-private-state'
       AND origin.lesson_id='generated-editorial' AND origin.locale='pt-BR'
       AND origin.source_id='48480000-0000-4000-8000-000000000048'
       AND origin.source_revision=1 AND origin.source_locale='pt-BR'
       AND origin.model_id='recovery-generation';
    ASSERT EXISTS(
        SELECT FROM content.authoring_event event
        WHERE event.edition_id=origin.origin_edition_id
          AND event.actor_tenant_id=origin.actor_tenant_id
          AND event.actor_user_id=origin.actor_user_id
    ), 'generated creation keeps the normal author event';
END
$test$;

INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
     '11111111-1111-4111-8111-111111111111');

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    program_public uuid:=current_setting('test.generated_program')::uuid;
    edition uuid:=current_setting('test.generated_edition')::uuid;
    manager_snapshot jsonb;
    reviewer_snapshot jsonb;
    detail record;
BEGIN
    manager_snapshot:=content.lesson_generation_provenance(
        repeat('d',64),program_public,edition);
    reviewer_snapshot:=content.lesson_generation_provenance(
        repeat('e',64),program_public,edition);
    ASSERT manager_snapshot=reviewer_snapshot;
    ASSERT (SELECT array_agg(key ORDER BY key) FROM jsonb_object_keys(manager_snapshot) key)=
        ARRAY['content_hash','locale','model_digest','model_id','ordinal','quote',
              'receipt_id','revision','source_id','text','title']::text[];
    ASSERT manager_snapshot->>'receipt_id'='50500000-0000-4000-8000-000000000050'
       AND manager_snapshot->>'ordinal'='1';
    ASSERT content.lesson_generation_provenance(
        repeat('f',64),program_public,edition) IS NULL;
    ASSERT content.lesson_generation_provenance(
        repeat('e',64),gen_random_uuid(),edition) IS NULL;

    SELECT * INTO STRICT detail FROM content.reviewer_edition(
        repeat('d',64),program_public,edition);
    ASSERT detail.own_draft;
    ASSERT content.approve_browser_edition(
        repeat('d',64),program_public,edition,detail.material_digest,
        'Origin author cannot review')='self_review';

    SELECT * INTO STRICT detail FROM content.reviewer_edition(
        repeat('e',64),program_public,edition);
    ASSERT NOT detail.own_draft;
END
$test$;
RESET ROLE;

SET LOCAL ROLE generated_lesson_raw_reviewer;
DO $test$
BEGIN
    BEGIN
        INSERT INTO content.approval(
            program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
        ) VALUES (
            'recovery','1.0','generated-editorial','pt-BR',1,
            'legacy-raw-reviewer','Raw generated approval must fail'
        );
        SET CONSTRAINTS ALL IMMEDIATE;
        RAISE EXCEPTION 'raw generated approval unexpectedly succeeded';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
END
$test$;
SET CONSTRAINTS ALL DEFERRED;
RESET ROLE;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    program_public uuid:=current_setting('test.generated_program')::uuid;
    edition uuid:=current_setting('test.generated_edition')::uuid;
    digest text;
BEGIN
    SELECT material_digest INTO STRICT digest FROM content.reviewer_edition(
        repeat('e',64),program_public,edition);
    ASSERT content.approve_browser_edition(
        repeat('e',64),program_public,edition,digest,
        'Independent generated lesson review')='created';
END
$test$;
SET CONSTRAINTS ALL IMMEDIATE;
SET CONSTRAINTS ALL DEFERRED;
RESET ROLE;

SET LOCAL ROLE generated_lesson_raw_author;
DO $test$
BEGIN
    BEGIN
        UPDATE content.lesson SET title='Mutated generated material'
        WHERE edition_id=current_setting('test.generated_edition')::uuid;
        RAISE EXCEPTION 'generated material update unexpectedly succeeded';
    EXCEPTION WHEN object_not_in_prerequisite_state THEN NULL;
    END;
END
$test$;
RESET ROLE;

-- A later revision has a different current author. The origin author still may
-- not review it, and raw approval remains blocked until an independent browser
-- event exists.
INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
     '62620000-0000-4000-8000-000000000099');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at) VALUES
    (digest(repeat('7',64),'sha256'),
     'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
     '62620000-0000-4000-8000-000000000099','2099-01-01');
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
     '62620000-0000-4000-8000-000000000099');

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    program_public uuid:=current_setting('test.generated_program')::uuid;
    made record;
    detail record;
BEGIN
    SELECT * INTO STRICT made FROM content.author_store_lesson(
        repeat('7',64),program_public,'1.0','restore-private-state',
        'generated-editorial',2,'pt-BR','Generated editorial revision 2',
        'A separately authored follow-up revision.',
        ARRAY['https://example.invalid/recovery']
    );
    ASSERT made.status='created';
    PERFORM set_config('test.generated_descendant',made.edition_id::text,true);
    SELECT * INTO STRICT detail FROM content.reviewer_edition(
        repeat('d',64),program_public,made.edition_id);
    ASSERT detail.own_draft,
        'the generated origin author remains an author of every descendant';
    ASSERT content.approve_browser_edition(
        repeat('d',64),program_public,made.edition_id,detail.material_digest,
        'Origin author cannot review descendant')='self_review';
END
$test$;
RESET ROLE;

SET LOCAL ROLE generated_lesson_raw_reviewer;
DO $test$
BEGIN
    BEGIN
        INSERT INTO content.approval(
            program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
        ) VALUES (
            'recovery','1.0','generated-editorial','pt-BR',2,
            'legacy-raw-reviewer','Raw descendant approval must fail'
        );
        SET CONSTRAINTS ALL IMMEDIATE;
        RAISE EXCEPTION 'raw generated descendant approval unexpectedly succeeded';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
END
$test$;
SET CONSTRAINTS ALL DEFERRED;
RESET ROLE;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    program_public uuid:=current_setting('test.generated_program')::uuid;
    edition uuid:=current_setting('test.generated_descendant')::uuid;
    digest text;
BEGIN
    ASSERT content.lesson_generation_provenance(
        repeat('e',64),program_public,edition) IS NOT NULL;
    SELECT material_digest INTO STRICT digest FROM content.reviewer_edition(
        repeat('e',64),program_public,edition);
    ASSERT content.approve_browser_edition(
        repeat('e',64),program_public,edition,digest,
        'Independent descendant review')='created';
END
$test$;
SET CONSTRAINTS ALL IMMEDIATE;
SET CONSTRAINTS ALL DEFERRED;
RESET ROLE;

SET LOCAL ROLE generated_lesson_raw_author;
INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls
) VALUES (
    'recovery','1.0','restore-private-state','generated-editorial',3,'pt-BR',
    'Unattributed raw descendant','A raw descendant has no human author event.',
    ARRAY['https://example.invalid/recovery']
);
SELECT set_config('test.generated_raw_descendant',edition_id::text,true)
FROM content.lesson
WHERE program_id='recovery' AND curriculum_version='1.0'
  AND lesson_id='generated-editorial' AND locale='pt-BR' AND revision=3;
RESET ROLE;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    program_public uuid:=current_setting('test.generated_program')::uuid;
    raw_edition uuid;
    digest text;
BEGIN
    raw_edition:=current_setting('test.generated_raw_descendant')::uuid;
    SELECT material_digest INTO STRICT digest FROM content.reviewer_edition(
        repeat('e',64),program_public,raw_edition);
    ASSERT content.approve_browser_edition(
        repeat('e',64),program_public,raw_edition,digest,
        'An unattributed edition cannot be independently reviewed')='conflict';
END
$test$;
RESET ROLE;

SET LOCAL ROLE generated_lesson_raw_reviewer;
DO $test$
BEGIN
    BEGIN
        INSERT INTO content.approval(
            program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
        ) VALUES (
            'recovery','1.0','generated-editorial','pt-BR',3,
            'legacy-raw-reviewer','Unattributed raw review must fail'
        );
        SET CONSTRAINTS ALL IMMEDIATE;
        RAISE EXCEPTION 'unattributed raw approval unexpectedly succeeded';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
END
$test$;
SET CONSTRAINTS ALL DEFERRED;
RESET ROLE;

CREATE FUNCTION pg_temp.stale_generated_lesson_source()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $trigger$
BEGIN
    IF NEW.lesson_id='stale-generated' THEN
        UPDATE catalog.program SET listed=false WHERE program_id='recovery';
    END IF;
    RETURN NEW;
END
$trigger$;
CREATE TRIGGER stale_generated_lesson_source
BEFORE INSERT ON content.generated_lesson_origin
FOR EACH ROW EXECUTE FUNCTION pg_temp.stale_generated_lesson_source();

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE source jsonb:=content.generated_lesson_source(repeat('d',64),
    '48480000-0000-4000-8000-000000000049',
    '50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
    ASSERT (SELECT status FROM content.create_generated_lesson(
        repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,
        '62620000-0000-4000-8000-000000000063',source,
        'stale-generated','Stale generated','Must roll back.'))='stale';
END
$test$;
RESET ROLE;
DROP TRIGGER stale_generated_lesson_source ON content.generated_lesson_origin;
DO $test$
BEGIN
    ASSERT (SELECT listed FROM catalog.program WHERE program_id='recovery');
    ASSERT NOT EXISTS(SELECT FROM content.lesson WHERE lesson_id='stale-generated');
END
$test$;

CREATE FUNCTION pg_temp.expire_generated_lesson_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $trigger$
BEGIN
    IF NEW.lesson_id='expiry-generated' THEN
        UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
        WHERE token_hash=public.digest(repeat('d',64),'sha256');
    END IF;
    RETURN NEW;
END
$trigger$;
CREATE TRIGGER expire_generated_lesson_session
BEFORE INSERT ON content.generated_lesson_origin
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_generated_lesson_session();

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE source jsonb:=content.generated_lesson_source(repeat('d',64),
    '48480000-0000-4000-8000-000000000049',
    '50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
    ASSERT (SELECT status FROM content.create_generated_lesson(
        repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,
        '62620000-0000-4000-8000-000000000064',source,
        'expiry-generated','Expiry generated','Must roll back.'))='unauthenticated';
END
$test$;
RESET ROLE;
DROP TRIGGER expire_generated_lesson_session ON content.generated_lesson_origin;
DO $test$
BEGIN
    ASSERT NOT EXISTS(SELECT FROM content.lesson WHERE lesson_id='expiry-generated');
    ASSERT EXISTS(SELECT FROM identity.session
        WHERE token_hash=public.digest(repeat('d',64),'sha256')
          AND expires_at>clock_timestamp());
END
$test$;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    source jsonb:=content.generated_lesson_source(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
    ASSERT retrieval.delete_evidence_set(repeat('d',64),
        '48480000-0000-4000-8000-000000000049')='deleted';
    ASSERT content.generated_lesson_source(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)
        ='{"status":"gone"}'::jsonb;
    ASSERT (SELECT status FROM content.create_generated_lesson(
        repeat('d',64),'48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,
        '62620000-0000-4000-8000-000000000062',source,
        'generated-editorial','Generated editorial',
        'A grounded generated editorial lesson.'))='gone';
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT EXISTS(SELECT FROM content.generated_lesson_origin
        WHERE origin_edition_id=current_setting('test.generated_edition')::uuid);
    ASSERT EXISTS(SELECT FROM content.lesson
        WHERE edition_id=current_setting('test.generated_edition')::uuid
          AND title='Generated editorial');
    ASSERT EXISTS(SELECT FROM content.authoring_event
        WHERE edition_id=current_setting('test.generated_edition')::uuid);
END
$test$;

SET LOCAL ROLE app_recovery_reader;
DO $test$
BEGIN
    ASSERT content.lesson_generation_provenance(
        repeat('e',64),current_setting('test.generated_program')::uuid,
        current_setting('test.generated_edition')::uuid) IS NOT NULL,
        'durable editorial provenance survives generation cleanup';
END
$test$;
RESET ROLE;

ROLLBACK;

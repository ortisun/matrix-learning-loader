\set ON_ERROR_STOP on
BEGIN;

DO $test$
BEGIN
    ASSERT NOT has_function_privilege('public',
        'retrieval.verified_generation_claim(text,uuid,uuid,smallint)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'workspace.create_generation_diagram(text,uuid,uuid,smallint,text,uuid,jsonb,text)','EXECUTE');
    ASSERT NOT has_table_privilege('app_recovery_reader','workspace.generated_diagram',
        'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER'),
        'generated diagram lineage is not a raw web grant';
END
$test$;

GRANT EXECUTE ON FUNCTION retrieval.verified_generation_claim(text,uuid,uuid,smallint),
    workspace.create_generation_diagram(text,uuid,uuid,smallint,text,uuid,jsonb,text)
    TO app_recovery_reader;

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    foreign_token constant text:=repeat('e',64);
    strict_token constant text:=repeat('f',64);
    evidence constant uuid:='48480000-0000-4000-8000-000000000049';
    receipt constant uuid:='50500000-0000-4000-8000-000000000050';
    nonce constant uuid:='61610000-0000-4000-8000-000000000061';
    source jsonb;
    document constant text:='{"type":"excalidraw","version":2,"elements":[],"appState":{}}';
BEGIN
    source:=retrieval.verified_generation_claim(owner_token,evidence,receipt,1::smallint);
    ASSERT source=memory.generation_card_source(owner_token,evidence,receipt,1::smallint),
        'the compatibility wrapper preserves the canonical projection';
    ASSERT source #- '{source,content_hash}'=jsonb_build_object('status','found','source',
        jsonb_build_object('text','O conteúdo é sintético e complementar.',
            'quote','Conteúdo sintético complementar.','title','Referência de restauração',
            'source_id','48480000-0000-4000-8000-000000000048','revision',1,
            'locale','pt-BR'));
    ASSERT retrieval.verified_generation_claim(foreign_token,evidence,receipt,1::smallint)
        ='{"status":"not_found"}'::jsonb;
    ASSERT retrieval.verified_generation_claim(strict_token,evidence,receipt,1::smallint)
        ='{"status":"restricted"}'::jsonb;

    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'excalidraw',nonce,source->'source',document)='created';
    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'excalidraw',nonce,source->'source',document)='replayed';
    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'excalidraw',nonce,source->'source',document||' ')='conflict';
    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'excalidraw','61610000-0000-4000-8000-000000000062',source->'source',document)='conflict';
    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'draw.io',gen_random_uuid(),source->'source',document)='invalid';
    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'drawio',gen_random_uuid(),source->'source'||'{"title":"changed"}',document)='stale';
    ASSERT workspace.create_generation_diagram(owner_token,evidence,receipt,1::smallint,
        'drawio',gen_random_uuid(),source->'source',repeat('x',65537))='invalid';
    ASSERT workspace.create_generation_diagram(foreign_token,evidence,receipt,1::smallint,
        'drawio',gen_random_uuid(),source->'source',document)='not_found';
    ASSERT workspace.create_generation_diagram(strict_token,evidence,receipt,1::smallint,
        'drawio',gen_random_uuid(),source->'source',document)='restricted';
END
$test$;
RESET ROLE;

DO $test$
BEGIN
    ASSERT (SELECT revision=1 AND provider='excalidraw'
        AND document='{"type":"excalidraw","version":2,"elements":[],"appState":{}}'
        FROM workspace.diagram_revision
        WHERE (tenant_id,author_id,edition_id,provider,revision)=
              ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
               '11111111-1111-4111-8111-111111111111',
               '48480000-0000-4000-8000-000000000048','excalidraw',1));
    ASSERT (SELECT request_nonce='61610000-0000-4000-8000-000000000061'
        AND claim_ordinal=1 AND source_id=edition_id AND source_revision=1
        AND source_locale='pt-BR' AND source_content_hash ~ '^[0-9a-f]{64}$'
        FROM workspace.generated_diagram
        WHERE (tenant_id,author_id,edition_id,provider,revision)=
              ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
               '11111111-1111-4111-8111-111111111111',
               '48480000-0000-4000-8000-000000000048','excalidraw',1)),
        'lineage pins the request, claim, source, provider, edition and revision 1';
END
$test$;

CREATE FUNCTION pg_temp.stale_generated_diagram_source()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $trigger$
BEGIN
    IF NEW.edition_id='48480000-0000-4000-8000-000000000048' AND NEW.provider='drawio' THEN
        UPDATE catalog.program SET listed=false WHERE program_id='recovery';
    END IF;
    RETURN NEW;
END
$trigger$;
CREATE TRIGGER stale_generated_diagram_source
BEFORE INSERT ON workspace.diagram_revision
FOR EACH ROW EXECUTE FUNCTION pg_temp.stale_generated_diagram_source();

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    source jsonb:=retrieval.verified_generation_claim(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
    ASSERT workspace.create_generation_diagram(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,'drawio',
        '61610000-0000-4000-8000-000000000063',source,
        '<mxfile><diagram/></mxfile>')='stale';
END
$test$;
RESET ROLE;
DROP TRIGGER stale_generated_diagram_source ON workspace.diagram_revision;
DO $test$
BEGIN
    ASSERT (SELECT listed FROM catalog.program WHERE program_id='recovery'),
        'source invalidation and the candidate revision roll back atomically';
    ASSERT NOT EXISTS(SELECT FROM workspace.diagram_revision
        WHERE edition_id='48480000-0000-4000-8000-000000000048'
          AND provider='drawio' AND revision=1);
END
$test$;

CREATE FUNCTION pg_temp.expire_generated_diagram_session()
RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog,pg_temp AS $trigger$
BEGIN
    IF NEW.request_nonce='61610000-0000-4000-8000-000000000064' THEN
        UPDATE identity.session SET expires_at=clock_timestamp()-interval '1 second'
        WHERE token_hash=public.digest(repeat('d',64),'sha256');
    END IF;
    RETURN NEW;
END
$trigger$;
CREATE TRIGGER expire_generated_diagram_session
BEFORE INSERT ON workspace.generated_diagram
FOR EACH ROW EXECUTE FUNCTION pg_temp.expire_generated_diagram_session();

SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    source jsonb:=retrieval.verified_generation_claim(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
    ASSERT workspace.create_generation_diagram(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,'drawio',
        '61610000-0000-4000-8000-000000000064',source,
        '<mxfile><diagram/></mxfile>')='unauthenticated';
END
$test$;
RESET ROLE;
DO $test$
BEGIN
    ASSERT NOT EXISTS(SELECT FROM workspace.diagram_revision
        WHERE edition_id='48480000-0000-4000-8000-000000000048'
          AND provider='drawio' AND revision=1),
        'late session expiry rolls back both revision and lineage';
    ASSERT EXISTS(SELECT FROM identity.session
        WHERE token_hash=public.digest(repeat('d',64),'sha256')
          AND expires_at>clock_timestamp()),
        'the expiry test hook rolls back with the rejected write';
END
$test$;

INSERT INTO workspace.diagram_revision(tenant_id,author_id,edition_id,provider,revision,document)
VALUES('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111',
    '48480000-0000-4000-8000-000000000048','drawio',1,
    '<mxfile><diagram id="manual"/></mxfile>');
SET LOCAL ROLE app_recovery_reader;
DO $test$
DECLARE
    source jsonb:=retrieval.verified_generation_claim(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint)->'source';
BEGIN
    ASSERT workspace.create_generation_diagram(repeat('d',64),
        '48480000-0000-4000-8000-000000000049',
        '50500000-0000-4000-8000-000000000050',1::smallint,'drawio',
        '61610000-0000-4000-8000-000000000065',source,
        '<mxfile><diagram id="manual"/></mxfile>')='conflict',
        'an occupied manual revision-1 slot cannot be rebound as generated';
END
$test$;
RESET ROLE;

INSERT INTO workspace.diagram_revision(tenant_id,author_id,edition_id,provider,revision,document)
VALUES('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111',
    '48480000-0000-4000-8000-000000000048','excalidraw',2,
    '{"type":"manual-revision"}');
DO $test$
BEGIN
    ASSERT retrieval.delete_evidence_set(repeat('d',64),
        '48480000-0000-4000-8000-000000000049')='deleted';
    ASSERT NOT EXISTS(SELECT FROM workspace.generated_diagram
        WHERE edition_id='48480000-0000-4000-8000-000000000048'),
        'generation cleanup detaches lineage';
    ASSERT (SELECT count(*)=2 FROM workspace.diagram_revision
        WHERE tenant_id='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
          AND author_id='11111111-1111-4111-8111-111111111111'
          AND edition_id='48480000-0000-4000-8000-000000000048'
          AND provider='excalidraw' AND revision IN (1,2)),
        'confirmed generated content and manual revisions survive source cleanup';
    ASSERT EXISTS(SELECT FROM workspace.diagram_revision
        WHERE tenant_id='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'
          AND author_id='11111111-1111-4111-8111-111111111111'
          AND edition_id='48480000-0000-4000-8000-000000000048'
          AND provider='drawio' AND revision=1
          AND document='<mxfile><diagram id="manual"/></mxfile>'),
        'an occupied manual provider slot also survives source cleanup';
END
$test$;

ROLLBACK;

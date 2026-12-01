\set ON_ERROR_STOP on
BEGIN;

DO $test$
BEGIN
    ASSERT NOT has_function_privilege('public',
        'agent_tools.consent_mcp_lessons(text,uuid,text)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'agent_tools.revoke_mcp_lessons(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'agent_tools.authorize_mcp_lesson_delivery(text,uuid[])','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'agent_tools.list_mcp_lessons(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('public',
        'agent_tools.read_mcp_lesson(text,uuid)','EXECUTE');
END
$test$;

CREATE ROLE mcp_consent_smoke NOLOGIN;
CREATE ROLE mcp_runtime_smoke NOLOGIN;
GRANT USAGE ON SCHEMA agent_tools TO mcp_consent_smoke,mcp_runtime_smoke;
GRANT EXECUTE ON FUNCTION
    agent_tools.consent_mcp_lessons(text,uuid,text),
    agent_tools.revoke_mcp_lessons(text,uuid)
TO mcp_consent_smoke;
GRANT EXECUTE ON FUNCTION
    agent_tools.authorize_mcp_lesson_delivery(text,uuid[]),
    agent_tools.list_mcp_lessons(text,uuid),
    agent_tools.read_mcp_lesson(text,uuid)
TO mcp_runtime_smoke;

DO $test$
BEGIN
    ASSERT NOT has_table_privilege('mcp_consent_smoke',
        'agent_tools.mcp_lesson_grant','SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER');
    ASSERT NOT has_table_privilege('mcp_runtime_smoke',
        'agent_tools.mcp_lesson_grant','SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER');
    ASSERT NOT has_table_privilege('mcp_consent_smoke',
        'agent_tools.available_mcp_lesson','SELECT');
    ASSERT NOT has_table_privilege('mcp_runtime_smoke',
        'agent_tools.available_mcp_lesson','SELECT');
    ASSERT NOT has_function_privilege('mcp_consent_smoke',
        'agent_tools.list_mcp_lessons(text,uuid)','EXECUTE');
    ASSERT NOT has_function_privilege('mcp_runtime_smoke',
        'agent_tools.consent_mcp_lessons(text,uuid,text)','EXECUTE');
END
$test$;

DO $fixture$
DECLARE deadline timestamptz:=clock_timestamp()+interval '5 minutes';
BEGIN
    INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
    VALUES (digest(repeat('8',64),'sha256'),
            'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
            '11111111-1111-4111-8111-111111111111',deadline);
    PERFORM set_config('test.mcp_short_session_expiry',deadline::text,true);
END
$fixture$;

INSERT INTO catalog.program(program_id,name,listed,public_id)
VALUES ('mcp-fixture','MCP lesson fixture',true,
        '63000000-0000-4000-8000-000000000063');
INSERT INTO curriculum.inventory(program_id,version,document)
VALUES ('mcp-fixture','1.0',
        '{"program":"mcp-fixture","version":"1.0","domains":[{"id":"mcp","objectives":[{"id":"read-lessons","competency":"Read explicitly consented lessons"}]}]}'::jsonb);

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
)
SELECT 'mcp-fixture','1.0','read-lessons',
       'page-'||lpad(sequence::text,2,'0'),1,'pt-BR',
       'Aula '||lpad(sequence::text,2,'0'),
       'Material MCP publicado '||sequence||'.',
       ARRAY['https://example.invalid/mcp/'||sequence],
       ('63100000-0000-4000-8000-'||lpad(sequence::text,12,'0'))::uuid
FROM generate_series(1,21) sequence;
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
       lesson.locale,lesson.revision,'mcp-fixture','Published MCP fixture'
FROM content.lesson lesson
WHERE lesson.program_id='mcp-fixture' AND lesson.lesson_id LIKE 'page-%';

INSERT INTO content.lesson(
    program_id,curriculum_version,objective_id,lesson_id,revision,locale,
    title,body,source_urls,edition_id
) VALUES
 ('mcp-fixture','1.0','read-lessons','english-only',1,'en-US',
  'English lesson','English scoped body.',ARRAY['https://example.invalid/mcp/en'],
  '63100000-0000-4000-8000-000000000100'),
 ('mcp-fixture','1.0','read-lessons','draft',1,'pt-BR',
  'Rascunho','Material ainda não aprovado.',ARRAY['https://example.invalid/mcp/draft'],
  '63100000-0000-4000-8000-000000000200'),
 ('mcp-fixture','1.0','read-lessons','superseded',1,'pt-BR',
  'Edição antiga','Material substituído.',ARRAY['https://example.invalid/mcp/old'],
  '63100000-0000-4000-8000-000000000201'),
 ('mcp-fixture','1.0','read-lessons','superseded',2,'pt-BR',
  'Edição atual','Material atual.',ARRAY['https://example.invalid/mcp/current'],
  '63100000-0000-4000-8000-000000000202'),
 ('mcp-fixture','1.0','read-lessons','withdrawn',1,'pt-BR',
  'Retirada','Material retirado.',ARRAY['https://example.invalid/mcp/withdrawn'],
  '63100000-0000-4000-8000-000000000203'),
 ('mcp-fixture','1.0','read-lessons','oversized-body',1,'pt-BR',
  'Corpo grande',repeat('x',61441),ARRAY['https://example.invalid/mcp/large'],
  '63100000-0000-4000-8000-000000000204'),
 ('mcp-fixture','1.0','read-lessons','oversized-title',1,'pt-BR',
  repeat('t',257),'Material válido.',ARRAY['https://example.invalid/mcp/title'],
  '63100000-0000-4000-8000-000000000205'),
 ('mcp-fixture','1.0','read-lessons','insecure-source',1,'pt-BR',
  'Fonte insegura','Material válido.',ARRAY['http://example.invalid/mcp/source'],
  '63100000-0000-4000-8000-000000000206'),
 ('mcp-fixture','1.0','read-lessons','too-many-sources',1,'pt-BR',
  'Fontes demais','Material válido.',
  ARRAY(SELECT 'https://example.invalid/mcp/source/'||ordinal FROM generate_series(1,21) ordinal),
  '63100000-0000-4000-8000-000000000207'),
 ('mcp-fixture','1.0','read-lessons','oversized-source',1,'pt-BR',
  'Fonte grande','Material válido.',ARRAY['https://example.invalid/'||repeat('x',2025)],
  '63100000-0000-4000-8000-000000000208'),
 ('mcp-fixture','1.0','read-lessons','control-source',1,'pt-BR',
  'Fonte de controle','Material válido.',ARRAY[E'https://example.invalid/mcp/line\nbreak'],
  '63100000-0000-4000-8000-000000000209'),
 ('mcp-fixture','1.0','read-lessons','padded-source',1,'pt-BR',
  'Fonte com espaço','Material válido.',ARRAY[' https://example.invalid/mcp/padded'],
  '63100000-0000-4000-8000-000000000210');
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
       lesson.locale,lesson.revision,'mcp-fixture','MCP eligibility fixture'
FROM content.lesson lesson
WHERE lesson.program_id='mcp-fixture' AND lesson.lesson_id NOT IN ('draft','page-01')
ON CONFLICT DO NOTHING;
INSERT INTO content.approval(
    program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
)
SELECT lesson.program_id,lesson.curriculum_version,lesson.lesson_id,
       lesson.locale,lesson.revision,'mcp-fixture','MCP eligibility fixture'
FROM content.lesson lesson
WHERE lesson.program_id='mcp-fixture' AND lesson.lesson_id='page-01'
ON CONFLICT DO NOTHING;
DELETE FROM content.approval
WHERE program_id='mcp-fixture' AND lesson_id='withdrawn';

SET LOCAL ROLE mcp_consent_smoke;
DO $test$
DECLARE
    owner_token constant text:=repeat('d',64);
    program_uuid constant uuid:='63000000-0000-4000-8000-000000000063';
    consent jsonb;
BEGIN
    ASSERT agent_tools.consent_mcp_lessons(owner_token,program_uuid,'es-ES')
        ='{"status":"invalid"}'::jsonb;
    ASSERT agent_tools.consent_mcp_lessons(owner_token,gen_random_uuid(),'pt-BR')
        ='{"status":"not_found"}'::jsonb;
    ASSERT agent_tools.consent_mcp_lessons(repeat('0',64),program_uuid,'pt-BR')
        ='{"status":"unauthenticated"}'::jsonb;
    ASSERT agent_tools.consent_mcp_lessons(repeat('f',64),program_uuid,'pt-BR')
        ='{"status":"restricted"}'::jsonb;

    consent:=agent_tools.consent_mcp_lessons(
        repeat('8',64),program_uuid,'en-US'
    );
    ASSERT consent->>'status'='created'
       AND (consent->>'expires_at')::timestamptz=
           current_setting('test.mcp_short_session_expiry')::timestamptz,
       'the capability deadline is clipped to its originating browser session';

    consent:=agent_tools.consent_mcp_lessons(owner_token,program_uuid,'pt-BR');
    ASSERT consent->>'status'='created'
       AND consent->>'token' ~ '^[0-9a-f]{64}$'
       AND consent->>'token'<>owner_token
       AND (consent->>'grant_id')::uuid IS NOT NULL
       AND (consent->>'program_id')::uuid=program_uuid
       AND consent->>'locale'='pt-BR'
       AND (consent->>'expires_at')::timestamptz>clock_timestamp()
       AND (consent->>'expires_at')::timestamptz<=clock_timestamp()+interval '15 minutes';
    ASSERT (SELECT array_agg(key ORDER BY key) FROM jsonb_object_keys(consent) key)=
        ARRAY['expires_at','grant_id','locale','program_id','status','token']::text[];
    PERFORM set_config('test.mcp_grant',consent->>'grant_id',true),
            set_config('test.mcp_token',consent->>'token',true);
END
$test$;
RESET ROLE;

SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
DECLARE
    token text:=current_setting('test.mcp_token');
    first_page jsonb;
    second_page jsonb;
    lesson jsonb;
BEGIN
    ASSERT agent_tools.authorize_mcp_lesson_delivery(token),
        'a live credential with more than two seconds remaining is releasable';
    ASSERT agent_tools.authorize_mcp_lesson_delivery(
        token,ARRAY['63100000-0000-4000-8000-000000000001'::uuid]
    ), 'the release guard locks one exact current edition';
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(token,NULL);
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        token,ARRAY[
            '63100000-0000-4000-8000-000000000001'::uuid,
            '63100000-0000-4000-8000-000000000001'::uuid
        ]
    ), 'duplicate release IDs are invalid';
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        token,ARRAY(SELECT gen_random_uuid() FROM generate_series(1,21))
    ), 'a release frame cannot exceed the page bound';
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        token,ARRAY['63100000-0000-4000-8000-000000000100'::uuid]
    ), 'the release guard enforces locale scope';
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        token,ARRAY['63100000-0000-4000-8000-000000000200'::uuid]
    ), 'the release guard rejects unpublished material';
    first_page:=agent_tools.list_mcp_lessons(token,NULL);
    ASSERT jsonb_array_length(first_page->'resources')=20
       AND first_page->>'next_cursor' IS NOT NULL;
    second_page:=agent_tools.list_mcp_lessons(
        token,(first_page->>'next_cursor')::uuid
    );
    ASSERT jsonb_array_length(second_page->'resources')=2
       AND second_page->'next_cursor'='null'::jsonb,
       'the stable UUID keyset returns exactly the remaining current editions';
    ASSERT NOT EXISTS(
        SELECT FROM jsonb_array_elements(first_page->'resources') resource
        WHERE (resource->>'edition_id')::uuid>
              (first_page->>'next_cursor')::uuid
    );

    lesson:=agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000001'
    );
    ASSERT lesson->>'edition_id'='63100000-0000-4000-8000-000000000001'
       AND lesson->>'program_id'='63000000-0000-4000-8000-000000000063'
       AND lesson->>'curriculum'='1.0'
       AND lesson->>'locale'='pt-BR'
       AND lesson->>'title'='Aula 01'
       AND lesson->>'body'='Material MCP publicado 1.'
       AND lesson->>'revision'='1'
       AND lesson->'sources'='["https://example.invalid/mcp/1"]'::jsonb;
    ASSERT (SELECT array_agg(key ORDER BY key) FROM jsonb_object_keys(lesson) key)=
        ARRAY['body','curriculum','edition_id','locale','program_id','revision','sources','title']::text[];

    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000100') IS NULL,
        'a credential is bound to its exact locale';
    ASSERT agent_tools.read_mcp_lesson(
        token,'33333333-3333-4333-8333-333333333333') IS NULL,
        'a credential is bound to one exact public program';
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000200') IS NULL,
        'draft editions are unavailable';
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000201') IS NULL,
        'a superseded approved revision is unavailable';
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000202')->>'revision'='2';
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000203') IS NULL,
        'withdrawing approval removes an edition';
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000204') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000205') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000206') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000207') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000208') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000209') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000210') IS NULL;
    ASSERT agent_tools.read_mcp_lesson(token,gen_random_uuid()) IS NULL;
END
$test$;
RESET ROLE;

-- Current publication is part of the grant scope, not only an issuance check.
UPDATE catalog.program SET listed=false WHERE program_id='mcp-fixture';
SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
DECLARE token text:=current_setting('test.mcp_token');
BEGIN
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(token);
    ASSERT agent_tools.list_mcp_lessons(token,NULL) IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000001') IS NULL;
END
$test$;
RESET ROLE;
UPDATE catalog.program SET listed=true WHERE program_id='mcp-fixture';

SET LOCAL ROLE mcp_consent_smoke;
DO $test$
BEGIN
    ASSERT agent_tools.revoke_mcp_lessons(
        repeat('e',64),current_setting('test.mcp_grant')::uuid
    )='not_found', 'another tenant and user cannot discover or revoke a grant';
END
$test$;
RESET ROLE;

-- A strict examination in another membership of the same learner blocks a
-- previously issued credential without disclosing that membership's attempt.
INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('63630000-0000-4000-8000-000000000001',
     '11111111-1111-4111-8111-111111111111');
INSERT INTO examination.attempt(
    id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
    scoring_policy,access_profile,started_at,deadline_at,state
) VALUES (
    '63630000-0000-4000-8000-000000000002',
    '90000000-2222-4000-8000-000000000029',
    '63630000-0000-4000-8000-000000000001',
    '11111111-1111-4111-8111-111111111111',
    'Other membership strict exam','pt-BR',600,'fixed-single-choice-sum/1',
    'strict-theory-closed-book/1',clock_timestamp(),
    clock_timestamp()+interval '10 minutes','active'
);
SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
DECLARE token text:=current_setting('test.mcp_token');
BEGIN
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(token);
    ASSERT agent_tools.list_mcp_lessons(token,NULL) IS NULL;
    ASSERT agent_tools.read_mcp_lesson(
        token,'63100000-0000-4000-8000-000000000001') IS NULL;
END
$test$;
RESET ROLE;
SET LOCAL ROLE mcp_consent_smoke;
DO $test$
DECLARE grant_id uuid:=current_setting('test.mcp_grant')::uuid;
BEGIN
    ASSERT agent_tools.revoke_mcp_lessons(repeat('d',64),grant_id)='revoked';
    ASSERT agent_tools.revoke_mcp_lessons(repeat('d',64),grant_id)='revoked',
        'revocation replay remains stable during a strict examination';
END
$test$;
RESET ROLE;
DELETE FROM examination.attempt
WHERE id='63630000-0000-4000-8000-000000000002';
DELETE FROM identity.membership
WHERE tenant_id='63630000-0000-4000-8000-000000000001'
  AND user_id='11111111-1111-4111-8111-111111111111';

-- An alternate active browser session of the exact owner may revoke, but it
-- cannot substitute for the issuing session while a capability is being used.
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
VALUES (digest(repeat('c',64),'sha256'),
        'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
        '11111111-1111-4111-8111-111111111111','2099-01-01');
SET LOCAL ROLE mcp_consent_smoke;
DO $test$
DECLARE consent jsonb;
BEGIN
    consent:=agent_tools.consent_mcp_lessons(
        repeat('d',64),'63000000-0000-4000-8000-000000000063','pt-BR');
    ASSERT consent->>'status'='created';
    PERFORM set_config('test.mcp_origin_grant',consent->>'grant_id',true),
            set_config('test.mcp_origin_token',consent->>'token',true);
END
$test$;
RESET ROLE;
UPDATE identity.session SET revoked_at=clock_timestamp()
WHERE token_hash=digest(repeat('d',64),'sha256');
SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
BEGIN
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        current_setting('test.mcp_origin_token'));
    ASSERT agent_tools.list_mcp_lessons(
        current_setting('test.mcp_origin_token'),NULL) IS NULL;
END
$test$;
RESET ROLE;
SET LOCAL ROLE mcp_consent_smoke;
DO $test$
BEGIN
    ASSERT agent_tools.revoke_mcp_lessons(
        repeat('c',64),current_setting('test.mcp_origin_grant')::uuid
    )='revoked', 'another active session of the exact owner may revoke';
END
$test$;
RESET ROLE;
UPDATE identity.session SET revoked_at=NULL
WHERE token_hash=digest(repeat('d',64),'sha256');

-- Grant expiry is checked independently from browser-session expiry.
SET LOCAL ROLE mcp_consent_smoke;
DO $test$
DECLARE consent jsonb;
BEGIN
    consent:=agent_tools.consent_mcp_lessons(
        repeat('d',64),'63000000-0000-4000-8000-000000000063','pt-BR');
    PERFORM set_config('test.mcp_expired_grant',consent->>'grant_id',true),
            set_config('test.mcp_expired_token',consent->>'token',true);
END
$test$;
RESET ROLE;
UPDATE agent_tools.mcp_lesson_grant
SET issued_at=clock_timestamp()-interval '10 minutes',
    expires_at=clock_timestamp()-interval '1 minute'
WHERE grant_id=current_setting('test.mcp_expired_grant')::uuid;
SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
BEGIN
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        current_setting('test.mcp_expired_token'));
    ASSERT agent_tools.list_mcp_lessons(
        current_setting('test.mcp_expired_token'),NULL) IS NULL;
END
$test$;
RESET ROLE;

-- The release guard reserves a two-second authority window for the bounded
-- stdout flush even though ordinary credential validity has not elapsed yet.
SET LOCAL ROLE mcp_consent_smoke;
DO $test$
DECLARE consent jsonb;
BEGIN
    consent:=agent_tools.consent_mcp_lessons(
        repeat('d',64),'63000000-0000-4000-8000-000000000063','pt-BR');
    PERFORM set_config('test.mcp_release_grant',consent->>'grant_id',true),
            set_config('test.mcp_release_token',consent->>'token',true);
END
$test$;
RESET ROLE;
UPDATE agent_tools.mcp_lesson_grant
SET expires_at=clock_timestamp()+interval '1 second'
WHERE grant_id=current_setting('test.mcp_release_grant')::uuid;
SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
BEGIN
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        current_setting('test.mcp_release_token'));
END
$test$;
RESET ROLE;

-- Deleting a membership removes both its originating session and credential.
INSERT INTO identity.membership(tenant_id,user_id) VALUES
    ('63630000-0000-4000-8000-000000000010',
     '63630000-0000-4000-8000-000000000011');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at)
VALUES (digest(repeat('b',64),'sha256'),
        '63630000-0000-4000-8000-000000000010',
        '63630000-0000-4000-8000-000000000011','2099-01-01');
SET LOCAL ROLE mcp_consent_smoke;
DO $test$
DECLARE consent jsonb;
BEGIN
    consent:=agent_tools.consent_mcp_lessons(
        repeat('b',64),'63000000-0000-4000-8000-000000000063','en-US');
    ASSERT consent->>'status'='created';
    PERFORM set_config('test.mcp_cascade_grant',consent->>'grant_id',true),
            set_config('test.mcp_cascade_token',consent->>'token',true);
END
$test$;
RESET ROLE;
DELETE FROM identity.membership
WHERE tenant_id='63630000-0000-4000-8000-000000000010'
  AND user_id='63630000-0000-4000-8000-000000000011';
DO $test$
BEGIN
    ASSERT NOT EXISTS(
        SELECT FROM agent_tools.mcp_lesson_grant
        WHERE grant_id=current_setting('test.mcp_cascade_grant')::uuid
    );
END
$test$;
SET LOCAL ROLE mcp_runtime_smoke;
DO $test$
BEGIN
    ASSERT NOT agent_tools.authorize_mcp_lesson_delivery(
        current_setting('test.mcp_cascade_token'));
END
$test$;
RESET ROLE;

ROLLBACK;

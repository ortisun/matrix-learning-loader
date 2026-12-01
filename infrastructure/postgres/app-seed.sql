BEGIN;

INSERT INTO identity.membership VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111'),
    ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222');
INSERT INTO identity.session VALUES
    (digest('owner-a-session','sha256'),'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111','2099-01-01',NULL),
    (digest('owner-b-session','sha256'),'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222','2099-01-01',NULL);

INSERT INTO catalog.program VALUES ('recovery','Recovery qualification',true);
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111');
INSERT INTO identity.session VALUES
    (digest(repeat('d',64),'sha256'),'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111','2099-01-01',NULL);
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) VALUES
    ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222');
INSERT INTO identity.session VALUES
    (digest(repeat('e',64),'sha256'),'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222','2099-01-01',NULL);
DO $$ BEGIN
    ASSERT catalog.admin_create_program(repeat('d',64),'recovery-draft','Recovery draft')='created';
END $$;
DO $$
DECLARE
    draft_id uuid;
    lesson_status text;
BEGIN
    SELECT public_id INTO STRICT draft_id FROM catalog.program WHERE program_id='recovery-draft';
    ASSERT curriculum.author_store_inventory(
        repeat('d',64),draft_id,'browser-1',
        '{"program":"recovery-draft","version":"browser-1","domains":[{"id":"editorial","objectives":[{"id":"preserve-drafts","competency":"Recover unpublished material"}]}]}'
    )='created';
    SELECT status INTO STRICT lesson_status FROM content.author_store_lesson(
        repeat('d',64),draft_id,'browser-1','preserve-drafts','restore-editorial',1,'en-US',
        'Restoring editorial work','Recover the exact draft before editing a new revision.',
        ARRAY['https://example.invalid/editorial']
    );
    ASSERT lesson_status='created';
END $$;
DO $$
DECLARE
    draft_id uuid;
    edition uuid;
    material text;
    version bigint;
BEGIN
    SELECT public_id INTO STRICT draft_id FROM catalog.program WHERE program_id='recovery-draft';
    SELECT edition_id INTO STRICT edition FROM content.author_store_lesson(
        repeat('d',64),draft_id,'browser-1','preserve-drafts','restore-publication',1,'en-US',
        'Review before release','Keep the reviewed lesson and separate listing history.',
        ARRAY['https://example.invalid/editorial']
    ) WHERE status='created';
    SELECT material_digest INTO STRICT material FROM content.reviewer_edition(repeat('e',64),draft_id,edition);
    ASSERT content.approve_browser_edition(repeat('e',64),draft_id,edition,material,'Recovery review')='created';
    SELECT listing_version INTO STRICT version FROM catalog.browser_listing(repeat('d',64),draft_id);
    ASSERT catalog.set_browser_listing(repeat('d',64),draft_id,version,'44444444-8888-4444-8888-444444444441',true,'Recovery publication')='changed';
    SELECT listing_version INTO STRICT version FROM catalog.browser_listing(repeat('d',64),draft_id);
    ASSERT catalog.set_browser_listing(repeat('d',64),draft_id,version,'44444444-8888-4444-8888-444444444442',false,'Recovery withdrawal')='changed';
END $$;
DO $$
DECLARE
    draft_id uuid;
    question_id uuid;
    expected_digest text;
BEGIN
    SELECT public_id INTO STRICT draft_id FROM catalog.program WHERE program_id='recovery-draft';
    SELECT item_uuid INTO STRICT question_id FROM assessment.author_store_question(
        repeat('d',64),draft_id,'browser-1','preserve-drafts','restore-question',1,'en-US',
        '{"stem":"Which data should a test restore?","options":[{"id":"a","text":"Records and their original versions"},{"id":"b","text":"Browser history"}],"references":["https://example.invalid/editorial"],"correct_option_id":"a","correct_feedback":"The canonical record and version must survive.","incorrect_feedback":"Browser history is outside the database."}'
    ) WHERE status='created';
    SELECT digest INTO STRICT expected_digest FROM assessment.reviewer_question(repeat('e',64),draft_id,question_id);
    ASSERT assessment.approve_browser_question(repeat('e',64),draft_id,question_id,expected_digest,'Recovery question review')='created';
END $$;
INSERT INTO curriculum.inventory(program_id,version,document) VALUES (
    'recovery','1.0',
    '{"program":"recovery","version":"1.0","domains":[{"id":"operations","objectives":[
      {"id":"restore-private-state","competency":"Recover private learner state"},
      {"id":"verify-backup","competency":"Verify a backup before restoration"}]}]}'
);
DO $$
DECLARE
    program uuid;
    review_material jsonb;
    draft jsonb:='[{"objective_id":"restore-private-state","requires":[
        {"objective_id":"verify-backup","source":"https://example.invalid/recovery",
         "rationale":"Verify that the backup is usable before restoring it."}]},
      {"objective_id":"verify-backup","requires":[]}]';
BEGIN
    SELECT public_id INTO STRICT program FROM catalog.program WHERE program_id='recovery';
    ASSERT curriculum.author_store_prerequisites(repeat('d',64),program,'1.0',1,draft)='created';
    review_material:=curriculum.reviewer_prerequisites(repeat('e',64),program,'1.0',1);
    ASSERT review_material->>'status'='found';
    ASSERT curriculum.approve_prerequisites(repeat('e',64),program,'1.0',1,
        review_material->>'digest','Synthetic prerequisite recovery')='created';
END $$;
INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id)
VALUES ('recovery','1.0','restore-private-state','physical-restore',1,'pt-BR','Recuperação física','Conteúdo privado recuperável.',ARRAY['https://example.invalid/recovery'],'33333333-3333-4333-8333-333333333333');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES ('recovery','1.0','physical-restore','pt-BR',1,'recovery-fixture','Recovery drill fixture');

DO $scenario_fixture$
DECLARE program_uuid uuid; material_digest text;
    scenario_uuid constant uuid := '77000000-0077-4077-8077-000000000077';
    queued_uuid constant uuid := '79000000-0079-4079-8079-000000000079';
    adopted_uuid constant uuid := '80000000-0080-4080-8080-000000000080';
    invalid_legacy_uuid constant uuid := '80000000-0080-4080-8080-000000000081';
    recipe constant jsonb := '{"id":"recovery-studio-artifact","version":1,"objective":"verify-backup","title":"Compare the backup manifest","instructions":"Stage the approved plain-text manifest.","source":"https://example.invalid/recovery","files":[{"name":"manifest","text":"backup manifest v1"}],"reference_from":"manifest","reference_file":"reference.sha256","criteria":[{"path":"release","kind":"matching_bytes","points":100}]}';
    legacy_recipe constant jsonb := recipe||'{"id":"recovery-adopted-artifact"}'::jsonb;
    integer_recipe constant jsonb := recipe||'{"id":"recovery-invalid-adoption"}'::jsonb;
BEGIN
    SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='recovery';
    ASSERT simulation.author_store_scenario(repeat('d',64),program_uuid,scenario_uuid,
        '1.0','verify-backup',180,recipe)='created';
    SELECT digest INTO STRICT material_digest FROM simulation.reviewer_scenario(repeat('e',64),scenario_uuid);
    -- Synthetic evidence verifies WAL restoration. The browser drill runs Docker.
    ASSERT simulation.record_scenario_qualification(scenario_uuid,material_digest,jsonb_build_object(
        'contract','container-artifact-integrity/v1','evaluator','artifact-integrity/1',
        'scenario','recovery-studio-artifact','version',1,'case_count',4,'maximum',100,
        'scenario_fingerprint',encode(public.digest(recipe::text,'sha256'),'hex'),
        'image','alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf',
        'variants','[{"id":"default","seeds":["78000000-0078-4078-8078-000000000001",
            "78000000-0078-4078-8078-000000000002","78000000-0078-4078-8078-000000000003",
            "78000000-0078-4078-8078-000000000004"],"initial_score":0,"incorrect_score":0,
            "partial_score":null,"reference_score":100,"alternative_score":100,
            "isolation_verified":true,"trusted_input_protected":true,"resource_limits_verified":true,
            "cleanup_verified":true}]'::jsonb))='created';
    ASSERT simulation.approve_browser_scenario(repeat('e',64),scenario_uuid,material_digest,
        'Verify artifact scoring before approval')='created';
    ASSERT simulation.author_store_scenario(repeat('d',64),program_uuid,queued_uuid,
        '1.0','verify-backup',180,recipe||jsonb_build_object('id','recovery-queued-artifact'))='created';
    INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
    VALUES(adopted_uuid,'recovery','1.0','verify-backup',legacy_recipe,180,true);
    ASSERT simulation.adopt_legacy_scenario(repeat('d',64),program_uuid,adopted_uuid,
        '1.0',180,legacy_recipe)='created';
    -- JSONB equality ignores numeric scale. The locked recipe still has to
    -- satisfy the provider's integer revision format without normalization.
    INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
    VALUES(invalid_legacy_uuid,'recovery','1.0','verify-backup',integer_recipe||'{"version":1.0}',180,true);
    ASSERT simulation.adopt_legacy_scenario(repeat('d',64),program_uuid,invalid_legacy_uuid,
        '1.0',180,integer_recipe)='invalid';
    ASSERT (SELECT approved FROM simulation.scenario WHERE id=invalid_legacy_uuid);
    ASSERT NOT EXISTS(SELECT FROM simulation.browser_scenario_author_event WHERE scenario_id=invalid_legacy_uuid);
    DELETE FROM simulation.scenario WHERE id=invalid_legacy_uuid;
END
$scenario_fixture$;

INSERT INTO workspace.note(note_id,tenant_id,author_id,edition_id,body)
VALUES
    ('44444444-4444-4444-8444-444444444444','aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111','33333333-3333-4333-8333-333333333333','owner-a-draft'),
    ('55555555-5555-4555-8555-555555555555','bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222','33333333-3333-4333-8333-333333333333','owner-b-private');
UPDATE workspace.note SET body='owner-a-final' WHERE note_id='44444444-4444-4444-8444-444444444444';
INSERT INTO workspace.diagram_revision(tenant_id,author_id,edition_id,provider,revision,document)
VALUES ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111','33333333-3333-4333-8333-333333333333','excalidraw',1,'{"type":"recovery-fixture"}');

INSERT INTO memory.card(id,tenant_id,learner_id,edition_id,question,answer,target)
VALUES ('66666666-6666-4666-8666-666666666666','aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111','33333333-3333-4333-8333-333333333333','What must recovery preserve?','Private state and ownership.',0.90);
INSERT INTO memory.review(card_id,sequence,rating,reviewed_at,elapsed_days,target,predicted_recall,
    stability,stability_fast,difficulty,interval_days,due_at,scheduler,parameters)
VALUES ('66666666-6666-4666-8666-666666666666',1,3,now()-interval '72 hours',
    0,0.90,NULL,1,1,5,1,'2099-01-02','fsrs-rs/7.0.0',array_fill(0.1::real,ARRAY[34])),
   ('66666666-6666-4666-8666-666666666666',2,3,now()-interval '24 hours',
    2,0.90,0.8,2,1,5,2,'2099-01-02','fsrs-rs/7.0.0',array_fill(0.1::real,ARRAY[34]));

INSERT INTO sources.reference(source_id,url,publisher,approved_hash)
VALUES ('77777777-7777-4777-8777-777777777777','https://example.invalid/recovery','Recovery fixture',digest('approved source','sha256'));
INSERT INTO sources.verification(source_id,due_at,lease,attempts)
VALUES ('77777777-7777-4777-8777-777777777777','2000-01-01',NULL,0);

INSERT INTO simulation.scenario(id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved)
VALUES ('88888888-8888-4888-8888-888888888888','recovery','1.0','restore-private-state',
    '{"id":"recovery-lab","version":1,"title":"Recovery lab","instructions":"Preserve evidence."}',300,true);
INSERT INTO simulation.attempt(id,tenant_id,learner_id,edition_id,scenario_id,specification,state,expires_at,result,cleaned_at)
VALUES ('99999999-9999-4999-8999-999999999999','aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','11111111-1111-4111-8111-111111111111','33333333-3333-4333-8333-333333333333','88888888-8888-4888-8888-888888888888',
    '{"id":"recovery-lab","version":1,"title":"Recovery lab","instructions":"Preserve evidence."}','completed','2099-01-01',
    '{"scenario":"recovery-lab","version":1,"evaluator":"recovery/1","score":70,"maximum":100,"criteria":[{"path":"proof","earned":70,"possible":100}]}',now()),
    ('aaaaaaaa-9999-4999-8999-999999999999','bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','22222222-2222-4222-8222-222222222222','33333333-3333-4333-8333-333333333333','88888888-8888-4888-8888-888888888888',
    '{"id":"recovery-lab","version":1,"title":"Recovery lab","instructions":"Preserve evidence."}','queued','2099-01-01',NULL,NULL);
UPDATE simulation.attempt SET terminal_io_until='2026-11-29 11:59:59.500000+00'
WHERE id='99999999-9999-4999-8999-999999999999';
INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
SELECT id,jsonb_build_object(
    'format','artifact-integrity/submission-v1',
    'scenario','recovery-lab',
    'version',1,
    'fingerprint',encode(digest(specification::text,'sha256'),'hex'),
    'artifacts',jsonb_build_array(jsonb_build_object(
        'path','proof','state',jsonb_build_object(
            'status','captured',
            'sha256','c1cda26362828b69266512052b97cb3729e3b052e4ade47c0a1e3383defe73c7',
            'bytes',jsonb_build_array(112,114,111,111,102)
        )
    ))
),'2026-11-29 12:00:00+00'
FROM simulation.attempt WHERE id='99999999-9999-4999-8999-999999999999';
INSERT INTO identity.membership(tenant_id,user_id)
VALUES ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','75757575-0075-4075-8075-000000000075');
INSERT INTO identity.session VALUES (digest(repeat('75',32),'sha256'),
    'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','75757575-0075-4075-8075-000000000075','2099-01-01',NULL);
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest(specification::text,'sha256') FROM simulation.scenario
WHERE id='88888888-8888-4888-8888-888888888888';
DO $practical_fixture$
DECLARE owned_attempt uuid; program_uuid uuid; fingerprint text;
BEGIN
    SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='recovery';
    SELECT encode(digest(specification::text,'sha256'),'hex') INTO STRICT fingerprint
    FROM simulation.scenario WHERE id='88888888-8888-4888-8888-888888888888';
    ASSERT examination.author_create_practical_blueprint(repeat('d',64),program_uuid,
        '75000000-0075-4075-8075-000000000075','1.0','pt-BR','33333333-3333-4333-8333-333333333333',
        '88888888-8888-4888-8888-888888888888',fingerprint,'Simulado prático recuperável',180)='created';
    ASSERT examination.author_set_practical_blueprint_availability(repeat('d',64),program_uuid,
        '75000000-0075-4075-8075-000000000075',0,'76000000-1076-4076-8076-000000000076',true,
        'Synthetic practical publication for recovery')='changed';
    SELECT started.attempt_id INTO STRICT owned_attempt
    FROM examination.start_practical_attempt(repeat('75',32),'75000000-0075-4075-8075-000000000075') started
    WHERE started.status='created';
    UPDATE simulation.attempt SET state='ready' WHERE id=owned_attempt;
    ASSERT examination.submit_practical_attempt(repeat('75',32),owned_attempt)='submitted';

    -- The browser drill exercises physical sealing and scoring. This fixture
    -- checks recovery from exactly the same committed database state.
    INSERT INTO simulation.submission(attempt_id,evidence,sealed_at)
    SELECT owned_attempt,evidence,clock_timestamp() FROM simulation.submission
    WHERE attempt_id='99999999-9999-4999-8999-999999999999';
    UPDATE simulation.attempt SET state='assessing' WHERE id=owned_attempt;
    UPDATE simulation.attempt SET state='completed',cleaned_at=clock_timestamp(),result=(
        SELECT result FROM simulation.attempt WHERE id='99999999-9999-4999-8999-999999999999'
    ) WHERE id=owned_attempt;
END
$practical_fixture$;
DO $$
DECLARE captured uuid; original_revision integer;
BEGIN
    SELECT entry_id INTO STRICT captured FROM workspace.capture_lab_mistake(
        repeat('d',64),'99999999-9999-4999-8999-999999999999') WHERE status='created';
    SELECT revision INTO STRICT original_revision FROM workspace.read_mistake_with_practical(repeat('d',64),captured);
    ASSERT workspace.save_mistake(repeat('d',64),captured,original_revision,'procedure',
        'Rever a evidência antes de entregar.')='saved';
END $$;

INSERT INTO assessment.item_version(
    program_id,curriculum_version,objective_id,item_id,revision,locale,stem,options,policy,authoritative_references
)
VALUES ('recovery','1.0','restore-private-state','recovery-question',1,'pt-BR','O que a restauração deve preservar?',
        '[{"id":"owner","text":"Titularidade"},{"id":"history","text":"Histórico local do navegador"}]',
        'single-choice-exact/1',ARRAY['https://example.invalid/recovery']);
INSERT INTO assessment.item_key VALUES ('recovery','1.0','restore-private-state','recovery-question',1,'pt-BR',
    'owner','A titularidade faz parte do estado privado.','A titularidade deve sobreviver à restauração.');
INSERT INTO assessment.approval(program_id,curriculum_version,objective_id,item_id,revision,locale,reviewer,rationale)
VALUES ('recovery','1.0','restore-private-state','recovery-question',1,'pt-BR','recovery-fixture','Recovery drill fixture');
DO $$
DECLARE program_uuid uuid;question_uuid uuid;
BEGIN
    SELECT public_id INTO STRICT program_uuid FROM catalog.program WHERE program_id='recovery';
    SELECT item_uuid INTO STRICT question_uuid FROM assessment.item_version
    WHERE program_id='recovery' AND item_id='recovery-question';
    ASSERT examination.author_create_blueprint(repeat('d',64),program_uuid,
        '74000000-0074-4074-8074-000000000074','1.0','pt-BR','Simulado do estúdio recuperável',
        920,'strict-theory-closed-book/1',7250::smallint,ARRAY[question_uuid])='created';
    ASSERT examination.author_set_blueprint_availability(repeat('d',64),program_uuid,
        '74000000-0074-4074-8074-000000000074',0,'74000000-1074-4074-8074-000000000074',true,
        'Synthetic studio publication for recovery')='changed';
END $$;
INSERT INTO assessment.attempt(
    id,tenant_id,learner_id,edition_id,program_id,curriculum_version,objective_id,item_id,revision,locale
)
VALUES ('99999999-2222-4999-8999-999999999999','aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
    '11111111-1111-4111-8111-111111111111','33333333-3333-4333-8333-333333333333',
    'recovery','1.0','restore-private-state','recovery-question',1,'pt-BR');
INSERT INTO assessment.attempt(
    id,tenant_id,learner_id,edition_id,program_id,curriculum_version,objective_id,item_id,revision,locale
)
VALUES ('99999999-3333-4999-8999-999999999999','aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
    '11111111-1111-4111-8111-111111111111','33333333-3333-4333-8333-333333333333',
    'recovery','1.0','restore-private-state','recovery-question',1,'pt-BR');
INSERT INTO assessment.response(attempt_id,answer,result)
VALUES ('99999999-3333-4999-8999-999999999999','{"choice_id":"history"}',
    '{"policy":"single-choice-exact/1","prompt_id":"recovery-question","selected_option_id":"history","correct_option_id":"owner",
        "score":0,"maximum":1,"feedback":{"outcome":"incorrect","message":"A titularidade deve sobreviver à restauração."}}');
DO $$
DECLARE captured uuid; original_revision integer;
BEGIN
    SELECT entry_id INTO STRICT captured FROM workspace.capture_mistake(
        repeat('d',64),'practice','99999999-3333-4999-8999-999999999999',1) WHERE status='created';
    SELECT revision INTO STRICT original_revision FROM workspace.read_mistake(repeat('d',64),captured);
    ASSERT workspace.save_mistake(repeat('d',64),captured,original_revision,'interpretation',
        'Rever quais registros pertencem à aplicação.')='saved';
    ASSERT memory.create_mistake_card(repeat('d',64),captured,'66666666-3333-4666-8666-666666666666',
        'O que preservar ao recuperar o estado privado?',
        'A titularidade e o histórico das revisões.',90::smallint)='created';
END $$;

INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds)
VALUES ('90000000-2222-4000-8000-000000000028','recovery','1.0','pt-BR','Simulado recuperável',600);
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT '90000000-2222-4000-8000-000000000028',1,item_uuid
FROM assessment.item_version WHERE program_id='recovery' AND item_id='recovery-question';
UPDATE examination.blueprint SET available=true WHERE id='90000000-2222-4000-8000-000000000028';
DO $$
DECLARE
    completed uuid;
    pending uuid;
BEGIN
    SELECT attempt_id INTO STRICT completed
    FROM examination.start_attempt(repeat('d',64),'90000000-2222-4000-8000-000000000028') WHERE status='created';
    SELECT attempt_id INTO STRICT pending
    FROM examination.start_attempt(repeat('e',64),'90000000-2222-4000-8000-000000000028') WHERE status='created';
    ASSERT examination.save_answer(repeat('d',64),completed,1,0,'owner',false)='saved';
    ASSERT examination.save_answer(repeat('e',64),pending,1,0,'history',true)='saved';
    ASSERT (SELECT status FROM examination.prepare_submission(repeat('d',64),completed))='ready';
    ASSERT examination.finish_submission(repeat('d',64),completed,
        '{"score":1,"maximum":1,"items":[{"ordinal":1,"stem":"O que a restauração deve preservar?","selected":"Titularidade","correct":"Titularidade","earned":1,"feedback":"A titularidade faz parte do estado privado."}]}'
    )='submitted';
END $$;

INSERT INTO identity.membership VALUES
    ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','33333333-3333-4333-8333-333333333333'),
    ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','33333333-3333-4333-8333-333333333333');
INSERT INTO identity.session VALUES
    (digest(repeat('f',64),'sha256'),'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa','33333333-3333-4333-8333-333333333333','2099-01-01',NULL),
    (digest(repeat('a',64),'sha256'),'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb','33333333-3333-4333-8333-333333333333','2099-01-01',NULL);
INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds,access_profile)
VALUES ('90000000-2222-4000-8000-000000000029','recovery','1.0','pt-BR','Simulado estrito recuperável',600,'strict-theory-closed-book/1');
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT '90000000-2222-4000-8000-000000000029',1,item_uuid
FROM assessment.item_version WHERE program_id='recovery' AND item_id='recovery-question';
UPDATE examination.blueprint SET available=true WHERE id='90000000-2222-4000-8000-000000000029';
DO $$
DECLARE strict_attempt uuid;
BEGIN
    SELECT attempt_id INTO STRICT strict_attempt
    FROM examination.start_attempt(repeat('f',64),'90000000-2222-4000-8000-000000000029') WHERE status='created';
    ASSERT (SELECT status='saved' AND revision=1 FROM
        examination.autosave_answer(repeat('f',64),strict_attempt,1,0,'owner',true));
    ASSERT (SELECT status='replayed' AND revision=1 FROM
        examination.autosave_answer(repeat('f',64),strict_attempt,1,0,'owner',true));
END $$;

INSERT INTO examination.blueprint(id,program_id,curriculum_version,locale,title,duration_seconds)
VALUES ('90000000-2222-4000-8000-000000000031','recovery','1.0','pt-BR','Correção automática recuperável',600);
INSERT INTO examination.blueprint_item(blueprint_id,ordinal,item_uuid)
SELECT '90000000-2222-4000-8000-000000000031',1,item_uuid
FROM assessment.item_version WHERE program_id='recovery' AND item_id='recovery-question';
UPDATE examination.blueprint SET available=true WHERE id='90000000-2222-4000-8000-000000000031';
DO $$
DECLARE
    sealed uuid;
    due uuid;
    claim record;
BEGIN
    SELECT attempt_id INTO STRICT sealed FROM examination.start_attempt(
        repeat('d',64),'90000000-2222-4000-8000-000000000031') WHERE status='created';
    SELECT attempt_id INTO STRICT due FROM examination.start_attempt(
        repeat('e',64),'90000000-2222-4000-8000-000000000031') WHERE status='created';
    ASSERT examination.save_answer(repeat('d',64),sealed,1,0,'owner',false)='saved';
    ASSERT examination.save_answer(repeat('e',64),due,1,0,'history',true)='saved';
    ALTER TABLE examination.attempt DISABLE TRIGGER protect_attempt_snapshot;
    UPDATE examination.attempt SET started_at=clock_timestamp()-interval '12 minutes',
        deadline_at=clock_timestamp()-interval '2 minutes' WHERE id=sealed;
    UPDATE examination.attempt SET started_at=clock_timestamp()-interval '11 minutes',
        deadline_at=clock_timestamp()-interval '1 minute' WHERE id=due;
    ALTER TABLE examination.attempt ENABLE TRIGGER protect_attempt_snapshot;
    SELECT * INTO STRICT claim FROM examination.claim_expired_attempt();
    ASSERT claim.attempt_id=sealed AND claim.inputs->0->>'selected'='owner';
    ASSERT examination.finish_expired_attempt(sealed,
        '{"score":1,"maximum":1,"items":[{"ordinal":1,"stem":"O que a restauração deve preservar?","selected":"Titularidade","correct":"Titularidade","earned":1,"feedback":"A titularidade faz parte do estado privado."}]}')='submitted';
END $$;

DO $$
DECLARE program uuid;
BEGIN
    SELECT public_id INTO STRICT program FROM catalog.program WHERE program_id='recovery';
    ASSERT study_planner.save_calendar(repeat('d',64),'America/Sao_Paulo',ARRAY[30,30,30,30,30,30,30],0)='saved';
    ASSERT study_planner.save_calendar_plan(repeat('d',64),program,'1.0',30,
        to_char(((clock_timestamp() AT TIME ZONE 'America/Sao_Paulo')::date+30),'YYYY-MM-DD'),0,
        '60000000-0000-4000-8000-000000000036',7,15,'pt-BR',1)='saved';
    ASSERT (SELECT activity_source FROM study_planner.day_plan
        WHERE id='60000000-0000-4000-8000-000000000036')='99999999-3333-4999-8999-999999999999';
END $$;

-- Commit a comparable full-credit result after planning. Recovery must retain
-- the original plan while the reading projection suggests the remaining lab.
INSERT INTO assessment.response(attempt_id,answer,result,responded_at)
VALUES ('99999999-2222-4999-8999-999999999999','{"choice_id":"owner"}',
    '{"policy":"single-choice-exact/1","prompt_id":"recovery-question","selected_option_id":"owner","correct_option_id":"owner",
        "score":1,"maximum":1,"feedback":{"outcome":"correct","message":"A titularidade faz parte do estado privado."}}',clock_timestamp());

-- A committed historical strict result uses the same logical item as the
-- learner's earlier practice and open simulation.
INSERT INTO examination.attempt(id,blueprint_id,tenant_id,learner_id,title,locale,duration_seconds,
    scoring_policy,access_profile,started_at,deadline_at,state,result,submitted_at)
SELECT '72000000-0072-4072-8072-000000000072','90000000-2222-4000-8000-000000000029',
    a.tenant_id,a.learner_id,'Simulado estrito concluído','pt-BR',600,a.scoring_policy,
    'strict-theory-closed-book/1',statement_timestamp(),statement_timestamp()+interval '10 minutes',
    'submitted',a.result,statement_timestamp()
FROM examination.attempt a
WHERE a.blueprint_id='90000000-2222-4000-8000-000000000028' AND a.state='submitted';

INSERT INTO examination.attempt_item(attempt_id,ordinal,item_uuid,prompt_id,prompt_revision,stem,
    options,correct_option_id,correct_feedback,incorrect_feedback,selected_option,answer_revision)
SELECT '72000000-0072-4072-8072-000000000072',i.ordinal,i.item_uuid,i.prompt_id,i.prompt_revision,i.stem,
    i.options,i.correct_option_id,i.correct_feedback,i.incorrect_feedback,i.selected_option,i.answer_revision
FROM examination.attempt_item i JOIN examination.attempt a ON a.id=i.attempt_id
WHERE a.blueprint_id='90000000-2222-4000-8000-000000000028' AND a.state='submitted';

INSERT INTO analytics.readiness_profile (
    program_id,curriculum_version,revision,window_days,coverage_minimum_percent,
    practice_weight,exams_weight,practical_weight,recall_weight,
    practice_minimum_samples,exams_minimum_samples,practical_minimum_samples,recall_minimum_samples
)
VALUES ('recovery','1.0',1,30,50,30,0,70,0,1,0,1,0);

DO $$ BEGIN
    CREATE ROLE app_recovery_reader NOLOGIN;
EXCEPTION WHEN duplicate_object THEN NULL;
END $$;
GRANT USAGE ON SCHEMA workspace,memory,simulation,assessment TO app_recovery_reader;
GRANT USAGE ON SCHEMA analytics TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION analytics.learner_evidence(text,uuid,text,integer),
    analytics.readiness_input(text,uuid,text) TO app_recovery_reader;
GRANT USAGE ON SCHEMA study_planner TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION study_planner.read_daily_plan(text,text),
    study_planner.read_daily_batch(text,uuid),study_planner.read_calendar(text) TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION workspace.list_mistakes(text,uuid),workspace.read_mistake(text,uuid),
    workspace.read_mistake_with_practical(text,uuid)
    TO app_recovery_reader;
GRANT USAGE ON SCHEMA catalog,curriculum,content TO app_recovery_reader;
GRANT USAGE ON SCHEMA retrieval TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION retrieval.read_evidence_set(text,uuid),
    retrieval.read_evidence_context(text,uuid) TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION curriculum.reviewer_prerequisites(text,uuid,text,integer) TO app_recovery_reader;
GRANT SELECT ON catalog.public_program TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION catalog.can_manage_programs(text),catalog.admin_programs(text,text,integer)
    TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION curriculum.author_curricula(text,uuid),content.author_lessons(text,uuid),
    content.author_lesson(text,uuid,uuid),content.reviewer_edition(text,uuid,uuid),
    catalog.browser_listing(text,uuid) TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION assessment.author_question(text,uuid,uuid),assessment.reviewer_question(text,uuid,uuid)
    TO app_recovery_reader;
GRANT USAGE ON SCHEMA examination TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION examination.list_blueprints(text,text),examination.read_attempt(text,uuid),
    examination.read_attempt_with_profile(text,uuid),examination.read_attempt_with_completion(text,uuid),
    examination.begin_web_request(text,text,uuid)
    TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION examination.author_blueprint(text,uuid,uuid),
    examination.author_blueprint_items(text,uuid,uuid) TO app_recovery_reader;
GRANT SELECT ON workspace.note,workspace.note_revision,workspace.diagram_revision TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION workspace.read_personal_note_graph(text,uuid,uuid,integer) TO app_recovery_reader;
GRANT SELECT ON memory.card,memory.review,memory.schedule TO app_recovery_reader;
GRANT SELECT (card_id,width,height,description) ON memory.visual_card TO app_recovery_reader;
GRANT EXECUTE ON FUNCTION memory.read_visual_face(text,uuid,boolean) TO app_recovery_reader;
GRANT SELECT ON simulation.my_attempt,simulation.my_practical_evidence TO app_recovery_reader;
GRANT SELECT ON assessment.my_result TO app_recovery_reader;

CREATE ROLE app_recovery_deadline NOLOGIN;
GRANT USAGE ON SCHEMA examination TO app_recovery_deadline;
GRANT EXECUTE ON FUNCTION examination.claim_expired_attempt(),
    examination.finish_expired_attempt(uuid,jsonb),examination.defer_expired_attempt(uuid,text)
    TO app_recovery_deadline;

INSERT INTO content.lesson(program_id,curriculum_version,objective_id,lesson_id,revision,locale,title,body,source_urls,edition_id)
VALUES('recovery','1.0','restore-private-state','physical-restore-reference',1,'pt-BR','Referência de restauração',
       'Conteúdo sintético complementar.',ARRAY['https://example.invalid/recovery'],'48480000-0000-4000-8000-000000000048');
INSERT INTO content.approval(program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale)
VALUES('recovery','1.0','physical-restore-reference','pt-BR',1,'recovery-fixture','Synthetic retrieval evidence fixture');
SELECT refreshed FROM retrieval.refresh_context_if_dirty();
DO $$
DECLARE
    captured jsonb;
    note_source jsonb;
    graph_source jsonb;
BEGIN
    SELECT jsonb_build_object(
        'kind',source.kind,'source_id',source.source_id,'revision',source.revision,
        'content_hash',retrieval.lesson_embedding_input_hash(source.title,source.body),
        'channel_ranks','[{"channel":"lexical","rank":1}]'::jsonb,'graph_path',NULL)
    INTO STRICT note_source
    FROM retrieval.authorized_source source
    WHERE source.source_id='44444444-4444-4444-8444-444444444444' AND source.kind='note';

    SELECT jsonb_build_object(
        'kind','lesson','source_id',source.source_id,'revision',source.revision,
        'content_hash',retrieval.lesson_embedding_input_hash(source.title,source.body),
        'channel_ranks','[{"channel":"graph","rank":1}]'::jsonb,'graph_path',paths.graph_path)
    INTO STRICT graph_source
    FROM retrieval.related_edition_paths(
        ARRAY['33333333-3333-4333-8333-333333333333'::uuid],'pt-BR',10) paths
    JOIN retrieval.authorized_source source
      ON source.source_id=paths.edition_id AND source.kind='lesson' AND source.revision=paths.revision
    WHERE paths.edition_id='48480000-0000-4000-8000-000000000048';

    captured:=retrieval.save_evidence_set(repeat('d',64),'48480000-0000-4000-8000-000000000049',
        jsonb_build_object('locale','pt-BR','program','recovery','curriculum','1.0',
            'channels','{"lexical":true,"graph":true,"semantic":false}'::jsonb,
            'embedding_model_id',NULL,'embedding_model_digest',NULL,
            'items',jsonb_build_array(note_source,graph_source)));
    ASSERT captured->>'status'='created';
END $$;

INSERT INTO identity.membership (tenant_id,user_id)
VALUES ('cccccccc-cccc-4ccc-8ccc-cccccccccccc','33333333-3333-4333-8333-333333333334');
INSERT INTO identity.session (token_hash,tenant_id,user_id,expires_at)
VALUES (digest(repeat('9',64),'sha256'),'cccccccc-cccc-4ccc-8ccc-cccccccccccc',
        '33333333-3333-4333-8333-333333333334','2099-01-01');
DO $$ BEGIN
    -- Two 2×1 PNGs containing the original and the opaque masked pixel.
    ASSERT memory.create_visual_card(repeat('9',64),'33333333-3333-4333-8333-333333333333',
        '55555555-0055-4555-8555-555555555555','pt-BR','Qual cor está oculta?',
        'Vermelho','91'::smallint,'Duas cores lado a lado.',2,1,0,0,1,1,
        decode('89504e470d0a1a0a0000000d49484452000000020000000108020000007b40e8dd0000000f49444154789c63b86d6923915e070008ca024e830191180000000049454e44ae426082','hex'),
        decode('89504e470d0a1a0a0000000d49484452000000020000000108020000007b40e8dd0000000f49444154789c63d0b3f29248af030004f901b0cb3b99760000000049454e44ae426082','hex'))='created';
END $$;

INSERT INTO workspace.note (note_id,tenant_id,author_id,edition_id,body)
VALUES
 ('56000000-0000-4000-8000-000000000001','cccccccc-cccc-4ccc-8ccc-cccccccccccc',
  '33333333-3333-4333-8333-333333333334','33333333-3333-4333-8333-333333333333','owned-source-body'),
 ('56000000-0000-4000-8000-000000000002','cccccccc-cccc-4ccc-8ccc-cccccccccccc',
  '33333333-3333-4333-8333-333333333334','48480000-0000-4000-8000-000000000048','owned-target-body');
DO $$ BEGIN
    ASSERT workspace.create_personal_note_link(repeat('9',64),
        '56000000-0000-4000-8000-000000000001','56000000-0000-4000-8000-000000000002','explains')='created';
END $$;

COMMIT;

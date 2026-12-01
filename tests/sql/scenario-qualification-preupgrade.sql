\set ON_ERROR_STOP on

-- Build public and retired browser-scenario histories using only the 0077
-- contract. The upgrade harness applies 0078 after this file commits.
INSERT INTO identity.membership(tenant_id,user_id) VALUES
 ('78000000-0000-4000-8000-000000000001','78000000-0000-4000-8000-000000000011'),
 ('78000000-0000-4000-8000-000000000001','78000000-0000-4000-8000-000000000012'),
 ('78000000-0000-4000-8000-000000000001','78000000-0000-4000-8000-000000000013'),
 ('78000000-0000-4000-8000-000000000001','78000000-0000-4000-8000-000000000014');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at) VALUES
 (digest(repeat('81',32),'sha256'),'78000000-0000-4000-8000-000000000001',
  '78000000-0000-4000-8000-000000000011','2099-01-01',NULL),
 (digest(repeat('82',32),'sha256'),'78000000-0000-4000-8000-000000000001',
  '78000000-0000-4000-8000-000000000012','2099-01-01',NULL),
 (digest(repeat('83',32),'sha256'),'78000000-0000-4000-8000-000000000001',
  '78000000-0000-4000-8000-000000000013','2099-01-01',NULL),
 (digest(repeat('84',32),'sha256'),'78000000-0000-4000-8000-000000000001',
  '78000000-0000-4000-8000-000000000014','2099-01-01',NULL);
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
 ('78000000-0000-4000-8000-000000000001','78000000-0000-4000-8000-000000000011');
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) VALUES
 ('78000000-0000-4000-8000-000000000001','78000000-0000-4000-8000-000000000012');

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('qualification-upgrade','Scenario qualification upgrade',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES (
 'qualification-upgrade','1',
 '{"program":"qualification-upgrade","version":"1","domains":[{"id":"supply-chain","objectives":[{"id":"verify-integrity","competency":"Verify passive release provenance"}]}]}'
);
INSERT INTO content.lesson(
 program_id,curriculum_version,objective_id,lesson_id,revision,locale,
 title,body,source_urls,edition_id
) VALUES (
 'qualification-upgrade','1','verify-integrity','integrity',1,'en-US',
 'Passive integrity','Compare trusted provenance without executing artifacts.',
 ARRAY['https://example.invalid/qualification-upgrade'],
 '78000000-0000-4000-8000-000000000021'
);
INSERT INTO content.approval(
 program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
 'qualification-upgrade','1','integrity','en-US',1,
 'qualification-upgrade-fixture','Trusted upgrade fixture'
);

DO $fixture$
DECLARE
 program_uuid uuid;
 active uuid := '78000000-0000-4000-8000-000000000031';
 withdrawn uuid := '78000000-0000-4000-8000-000000000032';
 cancelled uuid := '78000000-0000-4000-8000-000000000033';
 active_document jsonb := '{
  "id":"upgrade-passive-integrity","version":1,"objective":"verify-integrity",
  "title":"Verify a passive release artifact",
  "instructions":"Compare the plain-text manifests with trusted provenance. Do not execute either candidate.",
  "source":"https://example.invalid/releases/provenance",
  "files":[
   {"name":"candidate-a.txt","text":"release metadata v1\n"},
   {"name":"candidate-b.txt","text":"release metadata v2\n"}
  ],
  "reference_from":"candidate-b.txt","reference_file":"reference.sha256",
  "criteria":[
   {"path":"release","kind":"matching_bytes","points":70},
   {"path":"checksum","kind":"recorded_digest","points":30}
  ]
 }';
 withdrawn_document jsonb;
 cancelled_document jsonb;
 active_digest text;
 withdrawn_digest text;
 cancelled_digest text;
 created_attempt uuid;
BEGIN
 SELECT public_id INTO STRICT program_uuid
 FROM catalog.program WHERE program_id='qualification-upgrade';
 withdrawn_document:=jsonb_set(
  jsonb_set(active_document,'{id}','"upgrade-withdrawn-integrity"'),
  '{title}','"Previously withdrawn passive artifact"'
 );
 cancelled_document:=jsonb_set(
  jsonb_set(active_document,'{id}','"upgrade-cancelled-integrity"'),
  '{title}','"Qualification cancelled passive artifact"'
 );

 ASSERT simulation.author_store_scenario(
  repeat('81',32),program_uuid,active,'1','verify-integrity',3600,active_document
 )='created';
 ASSERT simulation.author_store_scenario(
  repeat('81',32),program_uuid,withdrawn,'1','verify-integrity',3600,withdrawn_document
 )='created';
 ASSERT simulation.author_store_scenario(
  repeat('81',32),program_uuid,cancelled,'1','verify-integrity',3600,cancelled_document
 )='created';
 active_digest:=simulation.scenario_material_digest(active);
 withdrawn_digest:=simulation.scenario_material_digest(withdrawn);
 cancelled_digest:=simulation.scenario_material_digest(cancelled);
 ASSERT simulation.approve_browser_scenario(
  repeat('82',32),active,active_digest,'Legacy exact review retained during qualification.'
 )='created';
 ASSERT simulation.approve_browser_scenario(
  repeat('82',32),withdrawn,withdrawn_digest,'Legacy review retired before qualification.'
 )='created';
 ASSERT simulation.approve_browser_scenario(
  repeat('82',32),cancelled,cancelled_digest,'Legacy review cancelled while qualification runs.'
 )='created';
 SET CONSTRAINTS simulation.browser_scenario_review_applied IMMEDIATE;

 INSERT INTO simulation.terminal_profile(scenario_fingerprint)
 SELECT public.digest(specification::text,'sha256')
 FROM simulation.scenario WHERE id IN (active,withdrawn,cancelled);
 INSERT INTO examination.practical_blueprint(
  id,edition_id,scenario_id,title,duration_seconds,available
 ) VALUES (
  '78000000-0000-4000-8000-000000000041',
  '78000000-0000-4000-8000-000000000021',active,
  'Legacy qualified practical',1800,true
 );
 SELECT attempt_id INTO STRICT created_attempt
 FROM examination.start_practical_attempt(
  repeat('83',32),'78000000-0000-4000-8000-000000000041'
 ) WHERE status='created';

 UPDATE simulation.scenario SET approved=false WHERE id=withdrawn;
 ASSERT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=active);
 ASSERT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=cancelled);
 ASSERT NOT EXISTS(SELECT FROM simulation.lesson_lab WHERE id=withdrawn);
 ASSERT (SELECT attempt_id FROM examination.start_practical_attempt(
  repeat('83',32),'78000000-0000-4000-8000-000000000041'
 ) WHERE status='replayed')=created_attempt;
END
$fixture$;

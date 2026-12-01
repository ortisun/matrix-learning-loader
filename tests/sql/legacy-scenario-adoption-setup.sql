\set ON_ERROR_STOP on

CREATE ROLE legacy_adoption_manager LOGIN PASSWORD :'pw';
CREATE ROLE legacy_adoption_denied LOGIN PASSWORD :'pw';
CREATE ROLE legacy_adoption_reviewer LOGIN PASSWORD :'pw';
CREATE ROLE legacy_adoption_learner LOGIN PASSWORD :'pw';
CREATE ROLE legacy_adoption_worker LOGIN PASSWORD :'pw';

GRANT USAGE ON SCHEMA simulation TO legacy_adoption_manager,
 legacy_adoption_denied,legacy_adoption_reviewer,
 legacy_adoption_learner,legacy_adoption_worker;
GRANT USAGE ON SCHEMA examination TO legacy_adoption_learner;
GRANT EXECUTE ON FUNCTION
 simulation.adopt_legacy_scenario(text,uuid,uuid,text,integer,jsonb)
TO legacy_adoption_manager;
GRANT EXECUTE ON FUNCTION simulation.reviewer_scenario(text,uuid),
 simulation.approve_browser_scenario(text,uuid,text,text)
TO legacy_adoption_reviewer;
GRANT SELECT ON simulation.lesson_lab TO legacy_adoption_learner;
GRANT EXECUTE ON FUNCTION simulation.request_lab(uuid,uuid,uuid),
 examination.start_practical_attempt(text,uuid),
 examination.list_practical_blueprints(text,text)
TO legacy_adoption_learner;
GRANT EXECUTE ON FUNCTION simulation.claim_scenario_qualification(uuid),
 simulation.finish_scenario_qualification(uuid,uuid,jsonb),
 simulation.fail_scenario_qualification(uuid,uuid,text)
TO legacy_adoption_worker;

INSERT INTO identity.membership(tenant_id,user_id) VALUES
 ('8b000000-0000-4000-8000-000000000001','8b000000-0000-4000-8000-000000000011'),
 ('8b000000-0000-4000-8000-000000000001','8b000000-0000-4000-8000-000000000012'),
 ('8b000000-0000-4000-8000-000000000001','8b000000-0000-4000-8000-000000000013'),
 ('8b000000-0000-4000-8000-000000000001','8b000000-0000-4000-8000-000000000014');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at)
VALUES
 (digest(:'manager_token','sha256'),'8b000000-0000-4000-8000-000000000001',
  '8b000000-0000-4000-8000-000000000011',clock_timestamp()+interval '1 hour',NULL),
 (digest(:'reviewer_token','sha256'),'8b000000-0000-4000-8000-000000000001',
  '8b000000-0000-4000-8000-000000000012',clock_timestamp()+interval '1 hour',NULL),
 (digest(:'learner_token','sha256'),'8b000000-0000-4000-8000-000000000001',
  '8b000000-0000-4000-8000-000000000013',clock_timestamp()+interval '1 hour',NULL),
 (digest(:'other_learner_token','sha256'),'8b000000-0000-4000-8000-000000000001',
  '8b000000-0000-4000-8000-000000000014',clock_timestamp()+interval '1 hour',NULL);
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id)
VALUES ('8b000000-0000-4000-8000-000000000001','8b000000-0000-4000-8000-000000000011');
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id)
VALUES ('8b000000-0000-4000-8000-000000000001','8b000000-0000-4000-8000-000000000012');

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('cks','Legacy scenario adoption fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES (
 'cks','1.37',
 '{"program":"cks","version":"1.37","domains":[{"id":"cluster-setup","objectives":[{"id":"setup-5","competency":"Verify platform binaries before installation"}]}]}'
);
INSERT INTO content.lesson(
 program_id,curriculum_version,objective_id,lesson_id,revision,locale,
 title,body,source_urls,edition_id
) VALUES (
 'cks','1.37','setup-5','legacy-binary-integrity',1,'en-US',
 'Verify a legacy binary before installation',
 'Compare defensive artifact provenance without executing candidate files.',
 ARRAY['https://kubernetes.io/docs/tasks/tools/install-kubectl-linux/#verify-the-binary'],
 '8b000000-0000-4000-8000-000000000021'
);
INSERT INTO content.approval(
 program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
 'cks','1.37','legacy-binary-integrity','en-US',1,
 'legacy-adoption-fixture','Approved legacy lesson projection'
);

SELECT set_config('legacy_adoption.document', :'document', false)
 AS legacy_document_setting \gset
SELECT set_config('legacy_adoption.race_document', :'race_document', false)
 AS race_document_setting \gset
SELECT set_config('legacy_adoption.numeric_document', :'numeric_document', false)
 AS numeric_document_setting \gset
INSERT INTO simulation.scenario(
 id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved
) VALUES
 ('8b000000-0000-4000-8000-000000000031','cks','1.37','setup-5',
  current_setting('legacy_adoption.document')::jsonb,900,true),
 ('8b000000-0000-4000-8000-000000000032','cks','1.37','setup-5',
  current_setting('legacy_adoption.race_document')::jsonb,900,true),
 ('8b000000-0000-4000-8000-000000000033','cks','1.37','setup-5',
  current_setting('legacy_adoption.numeric_document')::jsonb,900,true);
INSERT INTO simulation.terminal_profile(scenario_fingerprint)
SELECT digest(specification::text,'sha256') FROM simulation.scenario
WHERE id='8b000000-0000-4000-8000-000000000031';
INSERT INTO examination.practical_blueprint(
 id,edition_id,scenario_id,title,duration_seconds,available,
 specification,specification_hash
) VALUES (
 '8b000000-0000-4000-8000-000000000041',
 '8b000000-0000-4000-8000-000000000021',
 '8b000000-0000-4000-8000-000000000031',
 'Legacy binary integrity practical',300,true,'{}',decode(repeat('00',32),'hex')
);

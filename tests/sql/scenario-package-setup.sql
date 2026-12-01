\set ON_ERROR_STOP on

CREATE ROLE scenario_package_importer LOGIN PASSWORD :'pw';
CREATE ROLE scenario_package_denied LOGIN PASSWORD :'pw';
CREATE ROLE scenario_package_reviewer LOGIN PASSWORD :'pw';
CREATE ROLE scenario_package_learner LOGIN PASSWORD :'pw';
CREATE ROLE scenario_package_worker LOGIN PASSWORD :'pw';

GRANT USAGE ON SCHEMA simulation TO scenario_package_importer,
 scenario_package_denied,scenario_package_reviewer,
 scenario_package_learner,scenario_package_worker;
GRANT EXECUTE ON FUNCTION
 simulation.author_store_scenario(text,uuid,uuid,text,text,integer,jsonb)
TO scenario_package_importer;
GRANT EXECUTE ON FUNCTION simulation.reviewer_scenario(text,uuid),
 simulation.approve_browser_scenario(text,uuid,text,text)
TO scenario_package_reviewer;
GRANT SELECT ON simulation.lesson_lab TO scenario_package_learner;
GRANT EXECUTE ON FUNCTION simulation.claim_scenario_qualification(uuid),
 simulation.finish_scenario_qualification(uuid,uuid,jsonb),
 simulation.fail_scenario_qualification(uuid,uuid,text)
TO scenario_package_worker;

INSERT INTO identity.membership(tenant_id,user_id) VALUES
 ('8a000000-0000-4000-8000-000000000001','8a000000-0000-4000-8000-000000000011'),
 ('8a000000-0000-4000-8000-000000000001','8a000000-0000-4000-8000-000000000012'),
 ('8a000000-0000-4000-8000-000000000001','8a000000-0000-4000-8000-000000000013');
INSERT INTO identity.session(
 token_hash,tenant_id,user_id,expires_at,revoked_at
) VALUES
 (digest(:'manager_token','sha256'),'8a000000-0000-4000-8000-000000000001',
  '8a000000-0000-4000-8000-000000000011',clock_timestamp()+interval '1 hour',NULL),
 (digest(:'reviewer_token','sha256'),'8a000000-0000-4000-8000-000000000001',
  '8a000000-0000-4000-8000-000000000012',clock_timestamp()+interval '1 hour',NULL),
 (digest(:'learner_token','sha256'),'8a000000-0000-4000-8000-000000000001',
  '8a000000-0000-4000-8000-000000000013',clock_timestamp()+interval '1 hour',NULL);
INSERT INTO identity.platform_catalog_manager(tenant_id,user_id) VALUES
 ('8a000000-0000-4000-8000-000000000001','8a000000-0000-4000-8000-000000000011');
INSERT INTO identity.platform_content_reviewer(tenant_id,user_id) VALUES
 ('8a000000-0000-4000-8000-000000000001','8a000000-0000-4000-8000-000000000012');

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('cks','Scenario package fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES (
 'cks','1.37',
 '{"program":"cks","version":"1.37","domains":[{"id":"cluster-setup","objectives":[{"id":"setup-5","competency":"Verify platform binaries before installation"}]}]}'
);
INSERT INTO content.lesson(
 program_id,curriculum_version,objective_id,lesson_id,revision,locale,
 title,body,source_urls,edition_id
) VALUES (
 'cks','1.37','setup-5','binary-integrity',1,'en-US',
 'Verify binaries before installation',
 'Compare defensive artifact provenance without executing candidate files.',
 ARRAY['https://kubernetes.io/docs/tasks/tools/install-kubectl-linux/#verify-the-binary'],
 '8a000000-0000-4000-8000-000000000021'
);
INSERT INTO content.approval(
 program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
 'cks','1.37','binary-integrity','en-US',1,
 'scenario-package-fixture','Approved lesson projection for package verification'
);

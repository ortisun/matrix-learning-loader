\set ON_ERROR_STOP on

CREATE ROLE kind_durable_registration LOGIN PASSWORD :'pw';
CREATE ROLE kind_durable_capture LOGIN PASSWORD :'pw';
CREATE ROLE kind_durable_grade LOGIN PASSWORD :'pw';
CREATE ROLE kind_durable_reader LOGIN PASSWORD :'pw';
CREATE ROLE kind_durable_denied LOGIN PASSWORD :'pw';
CREATE ROLE kind_durable_legacy LOGIN PASSWORD :'pw';

GRANT USAGE ON SCHEMA simulation TO
 kind_durable_registration,kind_durable_capture,kind_durable_grade,
 kind_durable_reader,kind_durable_denied,kind_durable_legacy;
GRANT EXECUTE ON FUNCTION
 simulation.request_supervised_kubernetes_lab(text,uuid,uuid,uuid,jsonb)
TO kind_durable_registration;
GRANT EXECUTE ON FUNCTION simulation.claim_supervised_kubernetes_capture(),
 simulation.seal_supervised_kubernetes_lab(uuid,uuid,jsonb),
 simulation.defer_supervised_kubernetes_capture(uuid,uuid)
TO kind_durable_capture;
GRANT EXECUTE ON FUNCTION simulation.claim_supervised_kubernetes_grade(),
 simulation.complete_supervised_kubernetes_lab(uuid,uuid,jsonb),
 simulation.defer_supervised_kubernetes_grade(uuid,uuid)
TO kind_durable_grade;
GRANT SELECT ON simulation.my_practical_evidence TO kind_durable_reader;
-- Model the narrow privilege retained by a pre-0081 capture adapter. The
-- provider tag FK and Kind insert guard must make this grant insufficient.
GRANT INSERT ON simulation.submission TO kind_durable_legacy;

INSERT INTO identity.membership(tenant_id,user_id) VALUES
 ('81000000-0000-4000-8000-000000000001','81000000-0000-4000-8000-000000000011'),
 ('81000000-0000-4000-8000-000000000001','81000000-0000-4000-8000-000000000012');
INSERT INTO identity.session(token_hash,tenant_id,user_id,expires_at,revoked_at)
VALUES
 (digest(:'learner_token','sha256'),'81000000-0000-4000-8000-000000000001',
  '81000000-0000-4000-8000-000000000011',clock_timestamp()+interval '2 hours',NULL),
 (digest(:'other_token','sha256'),'81000000-0000-4000-8000-000000000001',
  '81000000-0000-4000-8000-000000000012',clock_timestamp()+interval '2 hours',NULL);

INSERT INTO catalog.program(program_id,name,listed)
VALUES ('cks','Supervised Kubernetes durability fixture',true);
INSERT INTO curriculum.inventory(program_id,version,document) VALUES (
 'cks','1.37',
 '{"program":"cks","version":"1.37","domains":[{"id":"cluster-hardening","objectives":[{"id":"cluster-hardening-1","competency":"Use namespace-scoped Kubernetes RBAC"}]}]}'
);
INSERT INTO content.lesson(
 program_id,curriculum_version,objective_id,lesson_id,revision,locale,
 title,body,source_urls,edition_id
) VALUES (
 'cks','1.37','cluster-hardening-1','namespace-configmap-reader',1,'en-US',
 'Namespace-scoped ConfigMap access',
 'Practice a defensive, namespace-scoped Role without granting neighboring access.',
 ARRAY['https://kubernetes.io/docs/reference/access-authn-authz/rbac/#role-and-clusterrole'],
 '81000000-0000-4000-8000-000000000021'
);
INSERT INTO content.approval(
 program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
 'cks','1.37','namespace-configmap-reader','en-US',1,
 'kind-durability-fixture','Approved defensive lesson projection'
);

SELECT set_config('kind_durable.scenario', :'scenario_document', false)
 AS scenario_document_setting \gset
INSERT INTO simulation.scenario(
 id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved
) VALUES
 ('81000000-0000-4000-8000-000000000031','cks','1.37','cluster-hardening-1',
  current_setting('kind_durable.scenario')::jsonb,900,false),
 ('81000000-0000-4000-8000-000000000032','cks','1.37','cluster-hardening-1',
  current_setting('kind_durable.scenario')::jsonb,900,true);
INSERT INTO simulation.supervised_kubernetes_profile(scenario_id,scenario_fingerprint)
SELECT id,digest(specification::text,'sha256')
FROM simulation.scenario
WHERE id='81000000-0000-4000-8000-000000000031';

DO $assertions$
BEGIN
 IF EXISTS (
  SELECT FROM simulation.lesson_lab
  WHERE id IN (
   '81000000-0000-4000-8000-000000000031'::uuid,
   '81000000-0000-4000-8000-000000000032'::uuid
  )
 ) THEN
  RAISE EXCEPTION 'supervised Kubernetes scenarios leaked into ordinary lesson labs';
 END IF;
 IF NOT EXISTS (
  SELECT FROM simulation.supervised_kubernetes_profile p
  JOIN simulation.scenario s ON s.id=p.scenario_id
  WHERE p.scenario_id='81000000-0000-4000-8000-000000000031'
   AND p.scenario_fingerprint=digest(s.specification::text,'sha256')
 ) THEN
  RAISE EXCEPTION 'operator profile does not pin the exact scenario revision';
 END IF;
 IF has_table_privilege('kind_durable_registration',
      'simulation.supervised_kubernetes_policy','SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_capture',
      'simulation.supervised_kubernetes_policy','SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_grade',
      'simulation.supervised_kubernetes_policy','SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_registration',
      'simulation.supervised_kubernetes_profile','SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_capture','simulation.submission',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_grade','simulation.submission',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_reader','simulation.submission',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_durable_reader','simulation.attempt',
      'SELECT,INSERT,UPDATE,DELETE')
 THEN
  RAISE EXCEPTION 'a limited role can read private supervised storage';
 END IF;
 IF has_function_privilege('kind_durable_registration',
      'simulation.claim_supervised_kubernetes_capture()','EXECUTE')
  OR has_function_privilege('kind_durable_capture',
      'simulation.claim_supervised_kubernetes_grade()','EXECUTE')
  OR has_function_privilege('kind_durable_grade',
      'simulation.claim_supervised_kubernetes_capture()','EXECUTE')
  OR has_function_privilege('kind_durable_denied',
      'simulation.request_supervised_kubernetes_lab(text,uuid,uuid,uuid,jsonb)','EXECUTE')
 THEN
  RAISE EXCEPTION 'supervised Kubernetes role grants are not stage-scoped';
 END IF;
END
$assertions$;

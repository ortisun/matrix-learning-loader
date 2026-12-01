\set ON_ERROR_STOP on

GRANT EXECUTE ON FUNCTION simulation.browser_kubernetes_labs(text,uuid),
 simulation.submit_browser_kubernetes_lab(text,uuid,uuid,uuid,jsonb)
TO web_test;

CREATE ROLE kind_browser_capture LOGIN PASSWORD :'pw';
CREATE ROLE kind_browser_grade LOGIN PASSWORD :'pw';
GRANT USAGE ON SCHEMA simulation TO kind_browser_capture,kind_browser_grade;
GRANT EXECUTE ON FUNCTION simulation.claim_supervised_kubernetes_capture(),
 simulation.seal_supervised_kubernetes_lab(uuid,uuid,jsonb),
 simulation.defer_supervised_kubernetes_capture(uuid,uuid)
TO kind_browser_capture;
GRANT EXECUTE ON FUNCTION simulation.claim_supervised_kubernetes_grade(),
 simulation.complete_supervised_kubernetes_lab(uuid,uuid,jsonb),
 simulation.defer_supervised_kubernetes_grade(uuid,uuid)
TO kind_browser_grade;

INSERT INTO content.lesson(
 program_id,curriculum_version,objective_id,lesson_id,revision,locale,
 title,body,source_urls,edition_id
) VALUES (
 'cks','1.37','cluster-hardening-1','kind-browser-rbac',1,'pt-BR',
 'RBAC de namespace supervisionado',
 'Conceda somente as operações necessárias no namespace de trabalho e preserve o isolamento do namespace vizinho.',
 ARRAY['https://kubernetes.io/docs/reference/access-authn-authz/rbac/#role-and-clusterrole'],
 :'edition'::uuid
);
INSERT INTO content.approval(
 program_id,curriculum_version,lesson_id,locale,revision,reviewer,rationale
) VALUES (
 'cks','1.37','kind-browser-rbac','pt-BR',1,
 'kubernetes-browser-fixture','Aula defensiva para o fluxo supervisionado de RBAC'
);

SELECT set_config('kind_browser.scenario', :'scenario_document', false)
 AS scenario_document_setting \gset
INSERT INTO simulation.scenario(
 id,program_id,curriculum_version,objective_id,specification,ttl_seconds,approved
) VALUES (
 :'scenario'::uuid,'cks','1.37','cluster-hardening-1',
 current_setting('kind_browser.scenario')::jsonb,900,false
);
INSERT INTO simulation.supervised_kubernetes_profile(
 scenario_id,scenario_fingerprint
)
SELECT id,digest(specification::text,'sha256')
FROM simulation.scenario
WHERE id=:'scenario'::uuid;
INSERT INTO simulation.browser_kubernetes_enrollment(
 tenant_id,learner_id,edition_id,scenario_id,scenario_fingerprint
)
SELECT active.tenant_id,active.user_id,:'edition'::uuid,profile.scenario_id,
       profile.scenario_fingerprint
FROM identity.resolve_session(:'learner_token') AS active
JOIN simulation.supervised_kubernetes_profile AS profile
 ON profile.scenario_id=:'scenario'::uuid;

SELECT set_config('kind_browser.edition', :'edition', false)
 AS edition_setting \gset
SELECT set_config('kind_browser.scenario_id', :'scenario', false)
 AS scenario_setting \gset
DO $assertions$
BEGIN
 IF (SELECT count(*) FROM simulation.browser_kubernetes_enrollment
     WHERE edition_id=current_setting('kind_browser.edition')::uuid
      AND scenario_id=current_setting('kind_browser.scenario_id')::uuid)<>1 THEN
  RAISE EXCEPTION 'browser Kubernetes fixture did not create one enrollment';
 END IF;
 IF NOT EXISTS(
  SELECT FROM simulation.browser_kubernetes_enrollment AS enrollment
  JOIN simulation.supervised_kubernetes_profile AS profile
   USING(scenario_id,scenario_fingerprint)
  JOIN simulation.scenario AS scenario ON scenario.id=enrollment.scenario_id
  WHERE enrollment.edition_id=current_setting('kind_browser.edition')::uuid
   AND enrollment.scenario_id=current_setting('kind_browser.scenario_id')::uuid
   AND NOT scenario.approved
   AND profile.scenario_fingerprint=digest(scenario.specification::text,'sha256')
 ) THEN
  RAISE EXCEPTION 'browser enrollment is not pinned to the exact draft capability';
 END IF;
 IF has_table_privilege('web_test','simulation.browser_kubernetes_enrollment',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('web_test','simulation.supervised_kubernetes_profile',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('web_test','simulation.supervised_kubernetes_policy',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_browser_capture','simulation.attempt',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_browser_capture','simulation.submission',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_browser_grade','simulation.attempt',
      'SELECT,INSERT,UPDATE,DELETE')
  OR has_table_privilege('kind_browser_grade','simulation.submission',
      'SELECT,INSERT,UPDATE,DELETE')
 THEN
  RAISE EXCEPTION 'browser or worker role can access private Kubernetes storage';
 END IF;
 IF has_function_privilege('kind_browser_capture',
      'simulation.claim_supervised_kubernetes_grade()','EXECUTE')
  OR has_function_privilege('kind_browser_grade',
      'simulation.claim_supervised_kubernetes_capture()','EXECUTE')
  OR has_function_privilege('web_test',
      'simulation.claim_supervised_kubernetes_capture()','EXECUTE')
  OR has_function_privilege('web_test',
      'simulation.request_supervised_kubernetes_lab(text,uuid,uuid,uuid,jsonb)',
      'EXECUTE')
 THEN
  RAISE EXCEPTION 'browser Kubernetes function grants are not least privilege';
 END IF;
END
$assertions$;

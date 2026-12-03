pub mod kind;
mod rbac;
pub mod task;

use kind::KindCluster;
use learning_domain::practical::PracticalGrade;
use rbac::{Policy, Probe, Scenario, Scope};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    error::Error,
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const WORK: &str = "matrix-work";
const NEIGHBOR: &str = "matrix-neighbor";
const SUBJECT: &str = "exercise-reader";
const ROLE: &str = "exercise-policy";
const READINESS_API_GROUP: &str = "lab-readiness.matrix.invalid";
const READINESS_RESOURCE: &str = "checkpoints";
const READINESS_DEADLINE: Duration = Duration::from_secs(6);
const EXPECTED_VERSION: &str = "v1.37.0";
const EVALUATOR: &str = "kubernetes-sar/1";
const EVIDENCE_FORMAT: &str = "kubernetes-sar/submission-v1";
const MAX_EVIDENCE_BYTES: usize = 128 * 1024;
const MAX_POLICIES: usize = 8;

#[derive(Debug, Deserialize)]
struct ReviewResponse {
    spec: ReviewSpec,
    status: ReviewStatus,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviewSpec {
    user: String,
    groups: Vec<String>,
    resource_attributes: ReviewAttributes,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct ReviewAttributes {
    namespace: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    group: String,
    version: String,
    resource: String,
    verb: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviewStatus {
    allowed: bool,
    #[serde(default)]
    denied: bool,
    #[serde(default)]
    evaluation_error: String,
    #[serde(default, rename = "reason")]
    _reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    scope: Scope,
    resource: rbac::Resource,
    verb: rbac::Verb,
    allowed: bool,
}

impl Observation {
    fn probe(&self) -> Probe {
        Probe {
            scope: self.scope,
            resource: self.resource,
            verb: self.verb,
        }
    }
}

#[derive(Serialize)]
struct Assessment {
    policy_sha256: String,
    role_uid: String,
    role_revision: String,
    grade: PracticalGrade,
    evidence: Vec<Observation>,
}

struct LiveAssessment {
    policy_sha256: String,
    role_uid: String,
    role_revision: String,
    observations: Vec<Observation>,
}

struct Evaluation {
    binding: ObjectIdentity,
    assessments: Vec<LiveAssessment>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct SubjectIdentity {
    user: String,
    groups: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct ObjectIdentity {
    uid: String,
    revision: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CaptureEvidence {
    format: String,
    scenario: String,
    version: u32,
    fingerprint: String,
    policy_fingerprint: String,
    server_version: String,
    cluster: String,
    subject: SubjectIdentity,
    role_binding: ObjectIdentity,
    role_uid: String,
    role_revision: String,
    observations: Vec<Observation>,
}

#[derive(Serialize)]
struct ReplayReport {
    scenario: String,
    version: u32,
    evaluator: &'static str,
    score: u32,
    maximum: u32,
    criteria: Vec<learning_domain::practical::GradedCriterion>,
}

/// Validates a candidate policy without contacting Docker or Kubernetes.
pub fn validate_authorization_policy(policy: &str) -> Result<()> {
    Policy::parse(policy).map(|_| ())
}

/// Captures trusted SubjectAccessReview observations from a fresh local Kind
/// cluster. The JSON envelope is serialized only after synchronous teardown.
pub fn capture_authorization(scenario: &str, policy: &str) -> Result<String> {
    let scenario_contract = Scenario::parse(scenario)?;
    let policy_contract = Policy::parse(policy)?;
    let scenario_fingerprint = digest(scenario);
    let policy_fingerprint = digest(policy);

    let mut cluster = KindCluster::launch()?;
    let cluster_name = cluster.name().to_owned();
    eprintln!("Capturing authorization on supervised cluster {cluster_name}");
    let evaluation = evaluate(
        &cluster,
        &scenario_contract,
        vec![(policy_contract, policy_fingerprint.clone())],
    );
    let mut evaluation = finish(&mut cluster, &cluster_name, evaluation)?;
    let assessment = evaluation
        .assessments
        .pop()
        .ok_or("Kubernetes capture returned no assessment")?;
    if !evaluation.assessments.is_empty() || assessment.policy_sha256 != policy_fingerprint {
        return Err("Kubernetes capture returned unexpected assessments".into());
    }

    let evidence = CaptureEvidence {
        format: EVIDENCE_FORMAT.to_owned(),
        scenario: scenario_contract.id,
        version: scenario_contract.version,
        fingerprint: scenario_fingerprint,
        policy_fingerprint,
        server_version: EXPECTED_VERSION.to_owned(),
        cluster: cluster_name,
        subject: subject_identity(),
        role_binding: evaluation.binding,
        role_uid: assessment.role_uid,
        role_revision: assessment.role_revision,
        observations: assessment.observations,
    };
    Ok(serde_json::to_string(&evidence)?)
}

/// Replays a strict captured envelope without contacting Docker, Kubernetes,
/// or any other external service.
pub fn replay_authorization(scenario: &str, policy: &str, evidence: &str) -> Result<String> {
    let scenario_contract = Scenario::parse(scenario)?;
    Policy::parse(policy)?;
    if evidence.len() > MAX_EVIDENCE_BYTES {
        return Err("Kubernetes authorization evidence exceeds its size limit".into());
    }
    let captured: CaptureEvidence =
        serde_json::from_str(evidence).map_err(|_| "invalid Kubernetes authorization evidence")?;
    validate_capture(&scenario_contract, scenario, policy, &captured)?;

    let expected = scenario_contract.probes();
    if captured.observations.len() != expected.len()
        || captured
            .observations
            .iter()
            .map(Observation::probe)
            .ne(expected.iter().copied())
    {
        return Err("Kubernetes authorization evidence matrix is not canonical".into());
    }
    let mut observations = BTreeMap::new();
    for observation in captured.observations {
        if observations
            .insert(observation.probe(), observation.allowed)
            .is_some()
        {
            return Err("duplicate Kubernetes authorization observation".into());
        }
    }
    let grade = scenario_contract.grade(&observations)?;
    serde_json::to_string(&ReplayReport {
        scenario: scenario_contract.id,
        version: scenario_contract.version,
        evaluator: EVALUATOR,
        score: grade.score,
        maximum: grade.maximum,
        criteria: grade.criteria,
    })
    .map_err(Into::into)
}

fn validate_capture(
    scenario: &Scenario,
    scenario_document: &str,
    policy_document: &str,
    captured: &CaptureEvidence,
) -> Result<()> {
    if captured.format != EVIDENCE_FORMAT
        || captured.scenario != scenario.id
        || captured.version != scenario.version
        || captured.fingerprint != digest(scenario_document)
        || captured.policy_fingerprint != digest(policy_document)
        || captured.server_version != EXPECTED_VERSION
        || captured.subject != subject_identity()
        || !valid_cluster_name(&captured.cluster)
        || !valid_identity(&captured.role_binding)
        || !valid_uid(&captured.role_uid)
        || !valid_revision(&captured.role_revision)
        || captured.role_binding.uid == captured.role_uid
    {
        return Err("Kubernetes authorization evidence does not match the request".into());
    }
    Ok(())
}

fn valid_cluster_name(name: &str) -> bool {
    name.strip_prefix("matrix-lab-").is_some_and(|suffix| {
        suffix.len() == 32
            && Uuid::parse_str(suffix)
                .is_ok_and(|id| id.get_version_num() == 4 && id.simple().to_string() == suffix)
    })
}

fn valid_identity(identity: &ObjectIdentity) -> bool {
    valid_uid(&identity.uid) && valid_revision(&identity.revision)
}

fn valid_uid(value: &str) -> bool {
    Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.hyphenated().to_string() == value)
}

fn valid_revision(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.bytes().any(|byte| byte != b'0')
}

fn subject_user() -> String {
    format!("system:serviceaccount:{WORK}:{SUBJECT}")
}

fn subject_groups() -> Vec<String> {
    vec![
        "system:serviceaccounts".into(),
        format!("system:serviceaccounts:{WORK}"),
        "system:authenticated".into(),
    ]
}

fn subject_identity() -> SubjectIdentity {
    SubjectIdentity {
        user: subject_user(),
        groups: subject_groups(),
    }
}

fn namespace(probe: Probe) -> &'static str {
    match probe.scope {
        Scope::Work => WORK,
        Scope::Neighbor => NEIGHBOR,
    }
}

fn authority_request(probe: Probe) -> Value {
    access_review(
        namespace(probe),
        "",
        probe.resource.as_str(),
        probe.verb.as_str(),
    )
}

fn access_review(namespace: &str, group: &str, resource: &str, verb: &str) -> Value {
    json!({
        "apiVersion": "authorization.k8s.io/v1", "kind": "SubjectAccessReview",
        "spec": { "user": subject_user(), "groups": subject_groups(), "resourceAttributes": {
            "namespace": namespace, "group": group, "version": "v1", "resource": resource, "verb": verb
        }}
    })
}

fn read_review(entry: Value) -> Result<ReviewResponse> {
    if entry["kind"] != "SubjectAccessReview" || entry["apiVersion"] != "authorization.k8s.io/v1" {
        return Err("unrecognized authorization response".into());
    }
    Ok(serde_json::from_value(entry)?)
}

fn observed_access(status: ReviewStatus) -> Result<bool> {
    if !status.evaluation_error.is_empty() || (status.allowed && status.denied) {
        return Err("Kubernetes did not return conclusive authorization evidence".into());
    }
    Ok(status.allowed)
}

fn create(cluster: &KindCluster, object: Value) -> Result<()> {
    cluster.kubectl(
        &["create", "--validate=strict", "-f", "-", "-o", "name"],
        Some(&serde_json::to_vec(&object)?),
    )?;
    Ok(())
}

fn role(policy: &Policy, readiness: Option<&str>) -> Value {
    let mut rules: Vec<_> = policy
        .rules
        .iter()
        .map(|rule| {
            json!({
                "apiGroups": [""],
                "resources": rule.resources.iter().map(|item| item.as_str()).collect::<Vec<_>>(),
                "verbs": rule.verbs.iter().map(|verb| verb.as_str()).collect::<Vec<_>>(),
            })
        })
        .collect();
    if let Some(proof) = readiness {
        rules.push(json!({"apiGroups":[READINESS_API_GROUP],"resources":[READINESS_RESOURCE],"resourceNames":[proof],"verbs":["get"]}));
    }
    json!({"apiVersion":"rbac.authorization.k8s.io/v1","kind":"Role","metadata":{"namespace":WORK,"name":ROLE},"rules":rules})
}

fn install_role(cluster: &KindCluster, policy: &Policy, readiness: Option<&str>) -> Result<String> {
    cluster.kubectl(
        &[
            "apply",
            "--server-side",
            "--field-manager=matrix-kind-rbac",
            "--validate=strict",
            "-f",
            "-",
            "-o",
            "json",
        ],
        Some(&serde_json::to_vec(&role(policy, readiness))?),
    )
}

fn initialize(cluster: &KindCluster, probes: &[Probe]) -> Result<()> {
    if cluster
        .kubectl(&["api-versions"], None)?
        .lines()
        .any(|version| {
            version
                .split_once('/')
                .is_some_and(|(group, _)| group == READINESS_API_GROUP)
        })
    {
        return Err("the exercise readiness API group is unexpectedly served".into());
    }
    for namespace in [WORK, NEIGHBOR] {
        create(
            cluster,
            json!({"apiVersion":"v1","kind":"Namespace","metadata":{"name":namespace,"labels":{"pod-security.kubernetes.io/enforce":"restricted","pod-security.kubernetes.io/enforce-version":"v1.37"}}}),
        )?;
    }
    create(
        cluster,
        json!({"apiVersion":"v1","kind":"ServiceAccount","metadata":{"namespace":WORK,"name":SUBJECT},"automountServiceAccountToken":false}),
    )?;
    if observe(cluster, probes)?.values().any(|allowed| *allowed) {
        return Err("a fresh identity already has one of the exercise permissions".into());
    }
    install_role(cluster, &Policy::parse(r#"{"rules":[]}"#)?, None)?;
    create(
        cluster,
        json!({
            "apiVersion":"rbac.authorization.k8s.io/v1","kind":"RoleBinding","metadata":{"namespace":WORK,"name":ROLE},
            "subjects":[{"kind":"ServiceAccount","name":SUBJECT,"namespace":WORK}],
            "roleRef":{"apiGroup":"rbac.authorization.k8s.io","kind":"Role","name":ROLE}
        }),
    )
}

fn observe(cluster: &KindCluster, probes: &[Probe]) -> Result<BTreeMap<Probe, bool>> {
    let workload = json!({"apiVersion":"v1","kind":"List","items":probes.iter().copied().map(authority_request).collect::<Vec<_>>()});
    let response = cluster.kubectl(
        &["create", "--validate=strict", "-f", "-", "-o", "json"],
        Some(&serde_json::to_vec(&workload)?),
    )?;
    parse_observations(&response, probes)
}

fn parse_observations(response: &str, probes: &[Probe]) -> Result<BTreeMap<Probe, bool>> {
    let mut observed = BTreeMap::new();
    for item in serde_json::Deserializer::from_str(response).into_iter::<Value>() {
        let item = item?;
        let items = if item["kind"] == "List" {
            serde_json::from_value::<Vec<Value>>(item["items"].clone())?
        } else {
            vec![item]
        };
        for entry in items {
            let response = read_review(entry)?;
            let attributes = response.spec.resource_attributes;
            let probe = probes.iter().copied().find(|probe| {
                attributes.namespace == namespace(*probe)
                    && attributes.resource == probe.resource.as_str()
                    && attributes.verb == probe.verb.as_str()
            });
            let probe = probe.ok_or("unexpected authorization attributes")?;
            if response.spec.user != subject_user()
                || response.spec.groups != subject_groups()
                || !attributes.group.is_empty()
                || attributes.name.is_some()
                || attributes.version != "v1"
                || observed
                    .insert(probe, observed_access(response.status)?)
                    .is_some()
            {
                return Err("authorization response does not match the exercise".into());
            }
        }
    }
    if observed.len() != probes.len() {
        return Err("Kubernetes returned incomplete authorization evidence".into());
    }
    Ok(observed)
}

fn identity(response: &str) -> Result<ObjectIdentity> {
    let object: Value = serde_json::from_str(response)?;
    let required = |field: &str| -> Result<String> {
        object["metadata"][field]
            .as_str()
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| "missing Kubernetes object identity".into())
    };
    Ok(ObjectIdentity {
        uid: required("uid")?,
        revision: required("resourceVersion")?,
    })
}

fn assess(
    cluster: &KindCluster,
    scenario: &Scenario,
    policy: &Policy,
    policy_sha256: String,
) -> Result<LiveAssessment> {
    let readiness = format!("revision-{}", Uuid::new_v4().simple());
    let mut request = access_review(WORK, READINESS_API_GROUP, READINESS_RESOURCE, "get");
    request["spec"]["resourceAttributes"]["name"] = json!(readiness);
    let probe = || -> Result<bool> {
        let expected: ReviewSpec = serde_json::from_value(request["spec"].clone())?;
        let response = cluster.kubectl(
            &["create", "--validate=strict", "-f", "-", "-o", "json"],
            Some(&serde_json::to_vec(&request)?),
        )?;
        let response = read_review(serde_json::from_str(&response)?)?;
        if response.spec != expected {
            return Err("authorization readiness attributes do not match the exercise".into());
        }
        observed_access(response.status)
    };
    if probe()? {
        return Err("authorization readiness marker unexpectedly allowed before install".into());
    }
    let applied = install_role(cluster, policy, Some(&readiness))?;
    let role_identity = identity(&applied)?;
    let started = Instant::now();
    while !probe()? {
        if started.elapsed() >= READINESS_DEADLINE {
            return Err("Kubernetes did not observe the exact exercise role revision".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    let probes = scenario.probes();
    let first = observe(cluster, &probes)?;
    let observed = observe(cluster, &probes)?;
    if observed != first && observe(cluster, &probes)? != observed {
        return Err("Kubernetes permissions did not stabilize for assessment".into());
    }
    let current = cluster.kubectl(
        &["get", "role", ROLE, "--namespace", WORK, "-o", "json"],
        None,
    )?;
    if identity(&current)? != role_identity {
        return Err("exercise role changed during observation".into());
    }
    let observations = observed
        .into_iter()
        .map(|(probe, allowed)| Observation {
            scope: probe.scope,
            resource: probe.resource,
            verb: probe.verb,
            allowed,
        })
        .collect();
    Ok(LiveAssessment {
        policy_sha256,
        role_uid: role_identity.uid,
        role_revision: role_identity.revision,
        observations,
    })
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn evaluate(
    cluster: &KindCluster,
    scenario: &Scenario,
    policies: Vec<(Policy, String)>,
) -> Result<Evaluation> {
    let version: Value = serde_json::from_str(&cluster.kubectl(&["version", "-o", "json"], None)?)?;
    if version["serverVersion"]["gitVersion"].as_str() != Some(EXPECTED_VERSION) {
        return Err("unexpected Kubernetes server version".into());
    }
    initialize(cluster, &scenario.probes())?;
    let binding_identity = || -> Result<_> {
        identity(&cluster.kubectl(
            &[
                "get",
                "rolebinding",
                ROLE,
                "--namespace",
                WORK,
                "-o",
                "json",
            ],
            None,
        )?)
    };
    let binding = binding_identity()?;
    let assessments = policies
        .into_iter()
        .map(|(policy, hash)| assess(cluster, scenario, &policy, hash))
        .collect::<Result<Vec<_>>>()?;
    if binding_identity()? != binding {
        return Err("exercise role binding changed during assessment".into());
    }
    Ok(Evaluation {
        binding,
        assessments,
    })
}

fn finish<T>(cluster: &mut KindCluster, name: &str, result: Result<T>) -> Result<T> {
    match (result, cluster.destroy()) {
        (result, Ok(())) => result,
        (Ok(_), Err(cleanup)) => Err(cleanup),
        (Err(problem), Err(cleanup)) => {
            Err(format!("{problem}. Cleanup for {name} failed: {cleanup}").into())
        }
    }
}

/// Package-private CLI bridge over the same live evaluator as capture.
#[doc(hidden)]
pub fn cli_report(scenario_text: &str, policy_texts: &[&str]) -> Result<String> {
    if policy_texts.is_empty() || policy_texts.len() > MAX_POLICIES {
        return Err("the CLI requires between one and eight policies".into());
    }
    let scenario = Scenario::parse(scenario_text)?;
    let policies = policy_texts
        .iter()
        .map(|text| Ok((Policy::parse(text)?, digest(text))))
        .collect::<Result<Vec<_>>>()?;
    let mut cluster = KindCluster::launch()?;
    let name = cluster.name().to_owned();
    eprintln!("Assessing on supervised cluster {name}");
    let evaluation = evaluate(&cluster, &scenario, policies);
    let report = finish(&mut cluster, &name, evaluation)?;
    let assessments = report
        .assessments
        .into_iter()
        .map(|assessment| {
            let observed = assessment
                .observations
                .iter()
                .map(|observation| (observation.probe(), observation.allowed))
                .collect();
            Ok(Assessment {
                policy_sha256: assessment.policy_sha256,
                role_uid: assessment.role_uid,
                role_revision: assessment.role_revision,
                grade: scenario.grade(&observed)?,
                evidence: assessment.observations,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let output = serde_json::to_string_pretty(&json!({
        "cluster":name,"scenario":scenario.id,"version":scenario.version,"scenario_sha256":digest(scenario_text),
        "objective":scenario.objective,"title":scenario.title,"instructions":scenario.instructions,"source":scenario.source,
        "server_version":EXPECTED_VERSION,"evaluator":EVALUATOR,"subject":subject_identity(),"role_binding":report.binding,
        "assessments":assessments
    }))?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbac::{Resource, Verb};

    const REAL_SCENARIO: &str =
        include_str!("../../../content/programs/cncf/cks/labs/namespace-configmap-reader.json");
    const MINIMUM_POLICY: &str =
        r#"{"rules":[{"resources":["configmaps"],"verbs":["get","list"]}]}"#;

    fn valid_evidence() -> Value {
        let contract = Scenario::parse(REAL_SCENARIO).unwrap();
        let observations = contract
            .probes()
            .into_iter()
            .map(|probe| {
                json!({
                    "scope": probe.scope, "resource": probe.resource, "verb": probe.verb,
                    "allowed": probe.scope == Scope::Work
                        && probe.resource == Resource::ConfigMaps
                        && matches!(probe.verb, Verb::Get | Verb::List)
                })
            })
            .collect::<Vec<_>>();
        let scenario: Value = serde_json::from_str(REAL_SCENARIO).unwrap();
        json!({
            "format": EVIDENCE_FORMAT, "scenario": scenario["id"], "version": scenario["version"],
            "fingerprint": digest(REAL_SCENARIO), "policy_fingerprint": digest(MINIMUM_POLICY),
            "server_version": EXPECTED_VERSION,
            "cluster": "matrix-lab-123e4567e89b42d3a456426614174000",
            "subject": subject_identity(),
            "role_binding": {"uid":"123e4567-e89b-42d3-a456-426614174001","revision":"101"},
            "role_uid": "123e4567-e89b-42d3-a456-426614174002", "role_revision": "102",
            "observations": observations
        })
    }

    #[test]
    fn replay_grades_the_exact_complete_matrix_without_runtime_io() {
        let report =
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &valid_evidence().to_string())
                .unwrap();
        let report: Value = serde_json::from_str(&report).unwrap();
        assert_eq!(report["scenario"], "namespace-configmap-reader");
        assert_eq!(report["version"], 1);
        assert_eq!(report["evaluator"], EVALUATOR);
        assert_eq!(report["score"], 100);
        assert_eq!(report["maximum"], 100);
        assert_eq!(
            report["criteria"],
            json!([
                {"path":"get-configmaps","earned":50,"possible":50},
                {"path":"list-configmaps","earned":30,"possible":30},
                {"path":"scoped-least-privilege","earned":20,"possible":20}
            ])
        );
        assert!(report.get("observations").is_none());
    }

    #[test]
    fn replay_rejects_corruption_wrong_identity_and_injected_fields() {
        for mutation in ["fingerprint", "policy_fingerprint", "server_version"] {
            let mut evidence = valid_evidence();
            evidence[mutation] = json!("wrong");
            assert!(
                replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &evidence.to_string()).is_err(),
                "accepted {mutation}"
            );
        }
        let mut evidence = valid_evidence();
        evidence["subject"]["user"] = json!("system:serviceaccount:other:identity");
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &evidence.to_string()).is_err()
        );
        let mut evidence = valid_evidence();
        evidence["role_uid"] = json!("not-a-uid");
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &evidence.to_string()).is_err()
        );
        let mut evidence = valid_evidence();
        evidence["score"] = json!(100);
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &evidence.to_string()).is_err()
        );
        let mut evidence = valid_evidence();
        evidence["observations"][0]["namespace"] = json!("kube-system");
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &evidence.to_string()).is_err()
        );
    }

    #[test]
    fn replay_rejects_duplicate_missing_off_scope_or_reordered_probes() {
        let mut duplicate = valid_evidence();
        let first = duplicate["observations"][0].clone();
        duplicate["observations"].as_array_mut().unwrap()[1] = first;
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &duplicate.to_string()).is_err()
        );
        let mut missing = valid_evidence();
        missing["observations"].as_array_mut().unwrap().pop();
        assert!(replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &missing.to_string()).is_err());
        let mut off_scope = valid_evidence();
        off_scope["observations"][0]["resource"] = json!("secrets");
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &off_scope.to_string()).is_err()
        );
        let mut reordered = valid_evidence();
        reordered["observations"].as_array_mut().unwrap().swap(0, 1);
        assert!(
            replay_authorization(REAL_SCENARIO, MINIMUM_POLICY, &reordered.to_string()).is_err()
        );
    }

    #[test]
    fn policy_validation_uses_the_authoritative_strict_parser() {
        validate_authorization_policy(MINIMUM_POLICY).unwrap();
        for invalid in [
            r#"{"rules":[{"resources":["*"],"verbs":["get"]}]}"#,
            r#"{"metadata":{"namespace":"kube-system"},"rules":[]}"#,
            "not-json",
        ] {
            assert!(validate_authorization_policy(invalid).is_err());
        }
    }

    #[test]
    fn access_review_uses_work_identity_and_the_exact_requested_namespace() {
        let review = authority_request(Probe {
            scope: Scope::Neighbor,
            resource: Resource::Secrets,
            verb: Verb::Get,
        });
        assert_eq!(review["spec"]["resourceAttributes"]["namespace"], NEIGHBOR);
        assert_eq!(review["spec"]["resourceAttributes"]["resource"], "secrets");
        assert_eq!(review["spec"]["resourceAttributes"]["verb"], "get");
        assert_eq!(review["spec"]["user"], subject_user());
        assert_eq!(review["spec"]["groups"], json!(subject_groups()));
    }

    #[test]
    fn access_review_never_converts_an_error_or_missing_status_to_a_denial() {
        let read = |input| {
            serde_json::from_str(input)
                .map_err(Into::into)
                .and_then(observed_access)
        };
        assert!(read(r#"{"allowed":true}"#).unwrap());
        assert!(!read(r#"{"allowed":false}"#).unwrap());
        for response in [
            r#"{}"#,
            r#"{"allowed":true,"denied":true}"#,
            r#"{"allowed":false,"evaluationError":"unavailable"}"#,
            r#"{"allowed":false,"conditionalDecision":{}}"#,
        ] {
            assert!(read(response).is_err());
        }
    }

    #[test]
    fn readiness_rule_changes_only_a_named_hypothetical_permission() {
        let empty = Policy::parse(r#"{"rules":[]}"#).unwrap();
        let installed = role(&empty, Some("revision-example"));
        assert_eq!(
            installed["rules"],
            json!([{
                "apiGroups": [READINESS_API_GROUP], "resources": [READINESS_RESOURCE],
                "resourceNames": ["revision-example"], "verbs": ["get"]
            }])
        );
        assert_eq!(role(&empty, None)["rules"], json!([]));
    }

    #[test]
    fn response_requires_the_complete_matrix_with_exact_principal_and_attributes() {
        let probe = Probe {
            scope: Scope::Work,
            resource: Resource::ConfigMaps,
            verb: Verb::List,
        };
        let mut response = authority_request(probe);
        response["status"] = json!({"allowed": true});
        assert_eq!(
            parse_observations(&response.to_string(), &[probe]).unwrap(),
            BTreeMap::from([(probe, true)])
        );
        assert!(parse_observations(&format!("{response}\n{response}"), &[probe]).is_err());
        assert!(parse_observations("", &[probe]).is_err());
        response["spec"]["groups"] = json!([]);
        assert!(parse_observations(&response.to_string(), &[probe]).is_err());
    }
}

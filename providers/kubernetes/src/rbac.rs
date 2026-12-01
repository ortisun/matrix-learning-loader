use learning_domain::practical::{GradedCriterion, PracticalGrade};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};
use url::Url;

pub(crate) type DynError = Box<dyn Error>;

const SCENARIO_FORMAT: &str = "kubernetes-scoped-role/v1";
const MAX_SCENARIO_BYTES: usize = 128 * 1024;
const MAX_POLICY_BYTES: usize = 32 * 1024;
const MAX_CRITERIA: usize = 8;
const MAX_CHECKS_PER_CRITERION: usize = 24;
const MAX_PROBES: usize = 24;
const MAX_RULES: usize = 8;
const MAX_ID_BYTES: usize = 128;
const MAX_OBJECTIVE_BYTES: usize = 4096;
const MAX_TITLE_CHARS: usize = 512;
const MAX_INSTRUCTIONS_BYTES: usize = 32 * 1024;
const MAX_SOURCE_BYTES: usize = 2048;

#[derive(Debug)]
struct ContractError(&'static str);

impl fmt::Display for ContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl Error for ContractError {}

fn error(message: &'static str) -> DynError {
    Box::new(ContractError(message))
}

fn parse_document<T: DeserializeOwned>(
    document: &str,
    maximum_bytes: usize,
    malformed: &'static str,
) -> Result<T, DynError> {
    if document.len() > maximum_bytes {
        return Err(error("document exceeds its size limit"));
    }
    serde_json::from_str(document).map_err(|_| error(malformed))
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(crate) enum Scope {
    #[serde(rename = "work")]
    Work,
    #[serde(rename = "neighbor")]
    Neighbor,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(crate) enum Resource {
    #[serde(rename = "configmaps")]
    ConfigMaps,
    #[serde(rename = "secrets")]
    Secrets,
    #[serde(rename = "pods")]
    Pods,
}

impl Resource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ConfigMaps => "configmaps",
            Self::Secrets => "secrets",
            Self::Pods => "pods",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub(crate) enum Verb {
    #[serde(rename = "get")]
    Get,
    #[serde(rename = "list")]
    List,
    #[serde(rename = "watch")]
    Watch,
    #[serde(rename = "create")]
    Create,
}

impl Verb {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::List => "list",
            Self::Watch => "watch",
            Self::Create => "create",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Probe {
    pub(crate) scope: Scope,
    pub(crate) resource: Resource,
    pub(crate) verb: Verb,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scenario {
    #[serde(rename = "format")]
    format: String,
    pub(crate) id: String,
    pub(crate) version: u32,
    pub(crate) objective: String,
    pub(crate) title: String,
    pub(crate) instructions: String,
    pub(crate) source: String,
    criteria: Vec<Criterion>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Criterion {
    id: String,
    points: u32,
    checks: Vec<Check>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    scope: Scope,
    resource: Resource,
    verb: Verb,
    allowed: bool,
}

impl Check {
    fn probe(self) -> Probe {
        Probe {
            scope: self.scope,
            resource: self.resource,
            verb: self.verb,
        }
    }
}

impl Scenario {
    pub(crate) fn parse(document: &str) -> Result<Self, DynError> {
        let scenario: Self = parse_document(
            document,
            MAX_SCENARIO_BYTES,
            "invalid Kubernetes RBAC scenario",
        )?;
        scenario.validate()?;
        Ok(scenario)
    }

    fn validate(&self) -> Result<(), DynError> {
        if self.format != SCENARIO_FORMAT
            || self.version == 0
            || !valid_id(&self.id)
            || !valid_text(&self.objective, MAX_OBJECTIVE_BYTES)
            || !valid_title(&self.title)
            || !valid_text(&self.instructions, MAX_INSTRUCTIONS_BYTES)
            || !valid_https_reference(&self.source)
            || self.criteria.is_empty()
            || self.criteria.len() > MAX_CRITERIA
        {
            return Err(error("invalid Kubernetes RBAC scenario metadata"));
        }

        let mut criterion_ids = BTreeSet::new();
        let mut expectations = BTreeMap::new();
        let mut maximum = 0_u32;
        for criterion in &self.criteria {
            if !valid_id(&criterion.id)
                || !criterion_ids.insert(criterion.id.as_str())
                || criterion.points == 0
                || criterion.checks.is_empty()
                || criterion.checks.len() > MAX_CHECKS_PER_CRITERION
            {
                return Err(error("invalid Kubernetes RBAC criterion"));
            }
            maximum = maximum
                .checked_add(criterion.points)
                .ok_or_else(|| error("Kubernetes RBAC rubric total overflow"))?;
            for check in &criterion.checks {
                let probe = check.probe();
                if expectations
                    .insert(probe, check.allowed)
                    .is_some_and(|expected| expected != check.allowed)
                {
                    return Err(error("conflicting Kubernetes RBAC checks"));
                }
            }
        }
        if maximum == 0 || expectations.is_empty() || expectations.len() > MAX_PROBES {
            return Err(error("invalid Kubernetes RBAC rubric"));
        }
        Ok(())
    }

    pub(crate) fn probes(&self) -> Vec<Probe> {
        self.criteria
            .iter()
            .flat_map(|criterion| criterion.checks.iter().map(|check| check.probe()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub(crate) fn grade(
        &self,
        observations: &BTreeMap<Probe, bool>,
    ) -> Result<PracticalGrade, DynError> {
        let probes = self.probes();
        if observations.len() != probes.len()
            || observations.keys().copied().ne(probes.iter().copied())
        {
            return Err(error("incomplete or unexpected Kubernetes RBAC evidence"));
        }

        let mut grade = PracticalGrade {
            score: 0,
            maximum: 0,
            criteria: Vec::with_capacity(self.criteria.len()),
        };
        for criterion in &self.criteria {
            let passed = criterion
                .checks
                .iter()
                .all(|check| observations.get(&check.probe()).copied() == Some(check.allowed));
            let earned = if passed { criterion.points } else { 0 };
            grade.maximum = grade
                .maximum
                .checked_add(criterion.points)
                .ok_or_else(|| error("Kubernetes RBAC rubric total overflow"))?;
            grade.score = grade
                .score
                .checked_add(earned)
                .ok_or_else(|| error("Kubernetes RBAC score overflow"))?;
            grade.criteria.push(GradedCriterion {
                path: criterion.id.clone(),
                earned,
                possible: criterion.points,
            });
        }
        Ok(grade)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Policy {
    pub(crate) rules: Vec<Rule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub(crate) resources: Vec<Resource>,
    pub(crate) verbs: Vec<Verb>,
}

impl Policy {
    pub(crate) fn parse(document: &str) -> Result<Self, DynError> {
        let policy: Self =
            parse_document(document, MAX_POLICY_BYTES, "invalid Kubernetes RBAC policy")?;
        if policy.rules.len() > MAX_RULES {
            return Err(error("Kubernetes RBAC policy has too many rules"));
        }
        for rule in &policy.rules {
            if rule.resources.is_empty()
                || rule.resources.len() > 3
                || rule.verbs.is_empty()
                || rule.verbs.len() > 4
                || rule
                    .resources
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .len()
                    != rule.resources.len()
                || rule.verbs.iter().copied().collect::<BTreeSet<_>>().len() != rule.verbs.len()
            {
                return Err(error("invalid Kubernetes RBAC policy rule"));
            }
        }
        Ok(policy)
    }
}

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn valid_text(value: &str, maximum_bytes: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= maximum_bytes
        && value
            .chars()
            .all(|character| !character.is_control() || matches!(character, '\n' | '\r' | '\t'))
}

fn valid_title(value: &str) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= MAX_TITLE_CHARS
        && !value.chars().any(char::is_control)
}

fn valid_https_reference(value: &str) -> bool {
    value.len() <= MAX_SOURCE_BYTES
        && !value.contains('\0')
        && Url::parse(value).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const REAL_SCENARIO: &str =
        include_str!("../../../content/programs/cncf/cks/labs/namespace-configmap-reader.json");

    fn scenario_document() -> String {
        json!({
            "format": "kubernetes-scoped-role/v1",
            "id": "inspect-workload-metadata",
            "version": 1,
            "objective": "limit-rbac-scope",
            "title": "Grant only the required workload reads",
            "instructions": "Create a Role that reads the required metadata without crossing namespaces.",
            "source": "https://kubernetes.io/docs/reference/access-authn-authz/rbac/",
            "criteria": [
                {
                    "id": "work-configmaps",
                    "points": 60,
                    "checks": [
                        {"scope": "work", "resource": "configmaps", "verb": "get", "allowed": true},
                        {"scope": "work", "resource": "configmaps", "verb": "list", "allowed": true},
                        {"scope": "neighbor", "resource": "secrets", "verb": "get", "allowed": false}
                    ]
                },
                {
                    "id": "neighbor-isolation",
                    "points": 40,
                    "checks": [
                        {"scope": "neighbor", "resource": "secrets", "verb": "get", "allowed": false},
                        {"scope": "neighbor", "resource": "pods", "verb": "watch", "allowed": false}
                    ]
                }
            ]
        })
        .to_string()
    }

    #[test]
    fn parses_the_strict_scenario_and_derives_unique_stable_probes() {
        let scenario = Scenario::parse(&scenario_document()).unwrap();

        assert_eq!(scenario.id, "inspect-workload-metadata");
        assert_eq!(scenario.version, 1);
        assert_eq!(scenario.objective, "limit-rbac-scope");
        assert_eq!(scenario.title, "Grant only the required workload reads");
        assert!(scenario.instructions.starts_with("Create a Role"));
        assert!(scenario.source.starts_with("https://kubernetes.io/"));
        assert_eq!(
            scenario.probes(),
            vec![
                Probe {
                    scope: Scope::Work,
                    resource: Resource::ConfigMaps,
                    verb: Verb::Get,
                },
                Probe {
                    scope: Scope::Work,
                    resource: Resource::ConfigMaps,
                    verb: Verb::List,
                },
                Probe {
                    scope: Scope::Neighbor,
                    resource: Resource::Secrets,
                    verb: Verb::Get,
                },
                Probe {
                    scope: Scope::Neighbor,
                    resource: Resource::Pods,
                    verb: Verb::Watch,
                },
            ]
        );
        assert_eq!(
            serde_json::to_string(&Probe {
                scope: Scope::Neighbor,
                resource: Resource::Secrets,
                verb: Verb::Watch,
            })
            .unwrap(),
            r#"{"scope":"neighbor","resource":"secrets","verb":"watch"}"#
        );
    }

    #[test]
    fn grades_each_criterion_only_when_every_expected_decision_matches() {
        let scenario = Scenario::parse(&scenario_document()).unwrap();
        let mut observations = BTreeMap::from([
            (
                Probe {
                    scope: Scope::Work,
                    resource: Resource::ConfigMaps,
                    verb: Verb::Get,
                },
                true,
            ),
            (
                Probe {
                    scope: Scope::Work,
                    resource: Resource::ConfigMaps,
                    verb: Verb::List,
                },
                true,
            ),
            (
                Probe {
                    scope: Scope::Neighbor,
                    resource: Resource::Secrets,
                    verb: Verb::Get,
                },
                false,
            ),
            (
                Probe {
                    scope: Scope::Neighbor,
                    resource: Resource::Pods,
                    verb: Verb::Watch,
                },
                false,
            ),
        ]);

        let passed = scenario.grade(&observations).unwrap();
        assert_eq!(passed.score, 100);
        assert_eq!(passed.maximum, 100);
        assert_eq!(passed.criteria.len(), 2);
        assert_eq!(passed.criteria[0].path, "work-configmaps");
        assert_eq!(passed.criteria[0].earned, 60);
        assert_eq!(passed.criteria[1].path, "neighbor-isolation");
        assert_eq!(passed.criteria[1].earned, 40);

        observations.insert(
            Probe {
                scope: Scope::Neighbor,
                resource: Resource::Secrets,
                verb: Verb::Get,
            },
            true,
        );
        let denied_isolation = scenario.grade(&observations).unwrap();
        assert_eq!(denied_isolation.score, 0);
        assert_eq!(denied_isolation.maximum, 100);
        assert!(
            denied_isolation
                .criteria
                .iter()
                .all(|criterion| criterion.earned == 0)
        );
    }

    #[test]
    fn real_scenario_requires_the_complete_matrix_and_grades_the_minimum_grant() {
        let scenario = Scenario::parse(REAL_SCENARIO).unwrap();
        let probes = scenario.probes();
        assert_eq!(probes.len(), 24);

        let mut observations: BTreeMap<_, _> =
            probes.into_iter().map(|probe| (probe, false)).collect();
        observations.insert(
            Probe {
                scope: Scope::Work,
                resource: Resource::ConfigMaps,
                verb: Verb::Get,
            },
            true,
        );
        observations.insert(
            Probe {
                scope: Scope::Work,
                resource: Resource::ConfigMaps,
                verb: Verb::List,
            },
            true,
        );

        let grade = scenario.grade(&observations).unwrap();
        assert_eq!(grade.score, 100);
        assert_eq!(grade.maximum, 100);
        assert_eq!(
            grade
                .criteria
                .iter()
                .map(|criterion| (criterion.path.as_str(), criterion.earned))
                .collect::<Vec<_>>(),
            vec![
                ("get-configmaps", 50),
                ("list-configmaps", 30),
                ("scoped-least-privilege", 20),
            ]
        );
    }

    #[test]
    fn rejects_partial_or_unexpected_probe_evidence() {
        let scenario = Scenario::parse(&scenario_document()).unwrap();
        let probes = scenario.probes();
        let mut observations: BTreeMap<_, _> =
            probes.iter().copied().map(|probe| (probe, false)).collect();
        observations.remove(&probes[0]);
        assert!(scenario.grade(&observations).is_err());

        observations.insert(probes[0], false);
        observations.insert(
            Probe {
                scope: Scope::Work,
                resource: Resource::Pods,
                verb: Verb::Create,
            },
            false,
        );
        assert!(scenario.grade(&observations).is_err());
    }

    #[test]
    fn rejects_conflicting_checks_unknown_fields_and_unsafe_metadata() {
        let mut document: serde_json::Value = serde_json::from_str(&scenario_document()).unwrap();
        document["criteria"][1]["checks"][0]["allowed"] = json!(true);
        assert!(Scenario::parse(&document.to_string()).is_err());

        let mut document: serde_json::Value = serde_json::from_str(&scenario_document()).unwrap();
        document["namespace"] = json!("kube-system");
        assert!(Scenario::parse(&document.to_string()).is_err());

        let mut document: serde_json::Value = serde_json::from_str(&scenario_document()).unwrap();
        document["source"] = json!("https://user:password@example.invalid/reference");
        assert!(Scenario::parse(&document.to_string()).is_err());

        let mut document: serde_json::Value = serde_json::from_str(&scenario_document()).unwrap();
        document["criteria"] = json!([]);
        assert!(Scenario::parse(&document.to_string()).is_err());
    }

    #[test]
    fn enforces_scenario_collection_limits() {
        let mut document: serde_json::Value = serde_json::from_str(&scenario_document()).unwrap();
        let criterion = document["criteria"][0].clone();
        document["criteria"] = serde_json::Value::Array(vec![criterion; 9]);
        assert!(Scenario::parse(&document.to_string()).is_err());

        let mut document: serde_json::Value = serde_json::from_str(&scenario_document()).unwrap();
        let check = document["criteria"][0]["checks"][0].clone();
        document["criteria"][0]["checks"] = serde_json::Value::Array(vec![check; 25]);
        assert!(Scenario::parse(&document.to_string()).is_err());
    }

    #[test]
    fn parses_empty_grouped_and_split_policies_without_normalizing_authored_rules() {
        let empty = Policy::parse(r#"{"rules":[]}"#).unwrap();
        assert!(empty.rules.is_empty());

        let grouped = Policy::parse(
            r#"{"rules":[{"resources":["configmaps","pods"],"verbs":["get","list"]}]}"#,
        )
        .unwrap();
        assert_eq!(grouped.rules.len(), 1);
        assert_eq!(
            grouped.rules[0].resources,
            vec![Resource::ConfigMaps, Resource::Pods]
        );
        assert_eq!(grouped.rules[0].verbs, vec![Verb::Get, Verb::List]);

        let split = Policy::parse(
            r#"{"rules":[
                {"resources":["configmaps"],"verbs":["get"]},
                {"resources":["pods"],"verbs":["list"]}
            ]}"#,
        )
        .unwrap();
        assert_eq!(split.rules.len(), 2);
        assert_eq!(Resource::ConfigMaps.as_str(), "configmaps");
        assert_eq!(Resource::Secrets.as_str(), "secrets");
        assert_eq!(Resource::Pods.as_str(), "pods");
        assert_eq!(Verb::Get.as_str(), "get");
        assert_eq!(Verb::List.as_str(), "list");
        assert_eq!(Verb::Watch.as_str(), "watch");
        assert_eq!(Verb::Create.as_str(), "create");
    }

    #[test]
    fn rejects_duplicate_wildcard_or_injected_policy_authority() {
        for invalid in [
            r#"{"rules":[{"resources":["pods","pods"],"verbs":["get"]}]}"#,
            r#"{"rules":[{"resources":["pods"],"verbs":["get","get"]}]}"#,
            r#"{"rules":[{"resources":["*"],"verbs":["get"]}]}"#,
            r#"{"rules":[{"resources":["pods"],"verbs":["*"]}]}"#,
            r#"{"rules":[{"apiGroups":["rbac.authorization.k8s.io"],"resources":["pods"],"verbs":["get"]}]}"#,
            r#"{"namespace":"kube-system","rules":[]}"#,
            r#"{"roleRef":{"name":"cluster-admin"},"rules":[]}"#,
            r#"{"rules":[{"resources":[],"verbs":["get"]}]}"#,
        ] {
            assert!(Policy::parse(invalid).is_err(), "accepted {invalid}");
        }

        let too_many_rules = json!({
            "rules": (0..9).map(|_| json!({"resources": ["pods"], "verbs": ["get"]})).collect::<Vec<_>>()
        });
        assert!(Policy::parse(&too_many_rules.to_string()).is_err());
    }
}

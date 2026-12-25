//! Kubernetes task laboratories (`kubernetes-task/v1`, ADR 0017): the file
//! format, its validation and the score of a set of check results. Running a
//! task against a cluster belongs to the Kubernetes provider.

use crate::authoring::is_https_reference;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const FORMAT: &str = "kubernetes-task/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// The learner's kubeconfig is limited to the namespaces created in setup.
    Namespace,
    ClusterAdmin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub nodes: u8,
    pub access: Access,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Node {
    ControlPlane,
    Worker,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeShell {
    pub node: Node,
    pub script: String,
}

/// One setup or solution step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// A YAML document stream applied with `kubectl apply -f -`.
    Apply(String),
    /// `kubectl` arguments.
    Kubectl(Vec<String>),
    /// A root shell script on a kind node.
    NodeShell(NodeShell),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Probe {
    Jsonpath {
        resource: String,
        #[serde(default)]
        namespace: Option<String>,
        path: String,
        #[serde(default)]
        equals: Option<String>,
        #[serde(default)]
        contains: Option<String>,
        #[serde(default)]
        matches: Option<String>,
    },
    Exists {
        resource: String,
        #[serde(default)]
        namespace: Option<String>,
    },
    Absent {
        resource: String,
        #[serde(default)]
        namespace: Option<String>,
    },
    Ready {
        resource: String,
        namespace: String,
    },
    CanI {
        #[serde(rename = "as")]
        subject: String,
        verb: String,
        resource: String,
        #[serde(default)]
        namespace: Option<String>,
        expect: bool,
    },
    Exec {
        namespace: String,
        image: String,
        command: Vec<String>,
        expect_exit: i32,
        #[serde(default)]
        stdout_contains: Option<String>,
    },
    ServiceStopped {
        node: Node,
        service: String,
    },
    NodeFile {
        node: Node,
        path: String,
        exists: bool,
        #[serde(default)]
        contains: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub id: String,
    pub description: String,
    pub points: u32,
    #[serde(flatten)]
    pub probe: Probe,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub format: String,
    pub id: String,
    pub version: u32,
    pub program: String,
    pub objective: String,
    pub title: String,
    pub instructions: String,
    pub source: String,
    pub ttl_seconds: u32,
    pub cluster: Cluster,
    pub setup: Vec<Step>,
    pub checks: Vec<Check>,
    pub solution: Vec<Step>,
}

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A DNS-1123 label, as used for namespaces.
pub fn dns_label(value: &str) -> bool {
    (1..=63).contains(&value.len())
        && value.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `kind/name` or `kind.group/name`, as `kubectl get` accepts.
fn resource(value: &str) -> bool {
    let Some((kind, name)) = value.split_once('/') else {
        return false;
    };
    !kind.is_empty()
        && kind
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
        && !name.is_empty()
        && name.len() <= 253
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

/// Only `registry.k8s.io/…` and `docker.io/library/…` images with an explicit tag.
pub fn allowed_image(image: &str) -> bool {
    let trusted = image.starts_with("registry.k8s.io/") || image.starts_with("docker.io/library/");
    let tagged = image.rsplit('/').next().is_some_and(|last| {
        last.split_once(':')
            .is_some_and(|(name, tag)| !name.is_empty() && !tag.is_empty() && tag != "latest")
    });
    trusted && tagged && !image.contains(char::is_whitespace)
}

fn text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.contains('\0')
}

fn step_valid(step: &Step) -> bool {
    match step {
        Step::Apply(yaml) => text(yaml, 64 * 1024),
        Step::Kubectl(args) => {
            !args.is_empty()
                && args.len() <= 40
                && args.iter().all(|arg| text(arg, 4096))
                && !args
                    .iter()
                    .any(|arg| arg == "--kubeconfig" || arg.starts_with("--kubeconfig="))
        }
        Step::NodeShell(shell) => text(&shell.script, 16 * 1024),
    }
}

fn probe_valid(probe: &Probe) -> bool {
    let namespace_ok = |namespace: &Option<String>| namespace.as_deref().is_none_or(dns_label);
    match probe {
        Probe::Jsonpath {
            resource: target,
            namespace,
            path,
            equals,
            contains,
            matches,
        } => {
            resource(target)
                && namespace_ok(namespace)
                && path.starts_with('{')
                && path.ends_with('}')
                && text(path, 512)
                && [equals, contains, matches]
                    .iter()
                    .filter(|value| value.is_some())
                    .count()
                    == 1
        }
        Probe::Exists {
            resource: target,
            namespace,
        }
        | Probe::Absent {
            resource: target,
            namespace,
        } => resource(target) && namespace_ok(namespace),
        Probe::Ready {
            resource: target,
            namespace,
        } => {
            resource(target)
                && dns_label(namespace)
                && ["deployment/", "statefulset/", "daemonset/", "pod/"]
                    .iter()
                    .any(|kind| target.starts_with(kind))
        }
        Probe::CanI {
            subject,
            verb,
            resource: target,
            namespace,
            ..
        } => text(subject, 256) && identifier(verb) && text(target, 253) && namespace_ok(namespace),
        Probe::Exec {
            namespace,
            image,
            command,
            stdout_contains,
            ..
        } => {
            dns_label(namespace)
                && allowed_image(image)
                && !command.is_empty()
                && command.len() <= 20
                && command.iter().all(|arg| text(arg, 1024))
                && stdout_contains
                    .as_deref()
                    .is_none_or(|value| text(value, 512))
        }
        Probe::ServiceStopped { service, .. } => identifier(service),
        Probe::NodeFile { path, contains, .. } => {
            path.starts_with('/')
                && text(path, 512)
                && !path.contains("..")
                && contains.as_deref().is_none_or(|value| text(value, 512))
        }
    }
}

impl Task {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.format != FORMAT {
            return Err("unsupported task format");
        }
        if !identifier(&self.id)
            || self.version < 1
            || !identifier(&self.program)
            || !identifier(&self.objective)
        {
            return Err("a task needs kebab-case identifiers and a positive version");
        }
        if !text(&self.title, 160)
            || !text(&self.instructions, 4000)
            || !is_https_reference(&self.source)
        {
            return Err("a task needs a title, instructions and an HTTPS source");
        }
        if !(300..=7200).contains(&self.ttl_seconds) || !(1..=2).contains(&self.cluster.nodes) {
            return Err("a task lives 5 to 120 minutes on one or two nodes");
        }
        if self.setup.len() > 30 || self.solution.is_empty() || self.solution.len() > 30 {
            return Err("a task has at most 30 setup steps and 1 to 30 solution steps");
        }
        if !self.setup.iter().chain(&self.solution).all(step_valid) {
            return Err("a setup or solution step is invalid");
        }
        if self.cluster.nodes == 1
            && self.setup.iter().chain(&self.solution).any(|step| {
                matches!(
                    step,
                    Step::NodeShell(NodeShell {
                        node: Node::Worker,
                        ..
                    })
                )
            })
        {
            return Err("a single-node cluster has no worker node");
        }
        if self.checks.is_empty() || self.checks.len() > 20 {
            return Err("a task has 1 to 20 checks");
        }
        let mut ids = HashSet::new();
        for check in &self.checks {
            if !identifier(&check.id)
                || !ids.insert(check.id.as_str())
                || !text(&check.description, 300)
                || check.points == 0
            {
                return Err("each check needs a unique ID, a description and points");
            }
            if !probe_valid(&check.probe) {
                return Err("a check is invalid");
            }
        }
        if self.checks.iter().map(|check| check.points).sum::<u32>() != 100 {
            return Err("check points must total 100");
        }
        Ok(())
    }

    /// Points earned for the checks that passed.
    /// The namespaces this task names in its steps and checks: the
    /// `namespace:` fields and `kind: Namespace` documents of applied YAML,
    /// `-n`/`--namespace` and `create namespace` in kubectl arguments, and
    /// probe namespaces. Two tasks that share a cluster must not share one.
    pub fn namespaces(&self) -> std::collections::BTreeSet<String> {
        let mut names = std::collections::BTreeSet::new();
        for step in self.setup.iter().chain(&self.solution) {
            match step {
                Step::Apply(yaml) => {
                    for document in yaml.split("\n---") {
                        let lines: Vec<&str> = document.lines().collect();
                        let is_namespace =
                            lines.iter().any(|line| line.trim() == "kind: Namespace");
                        for line in &lines {
                            let trimmed = line.trim();
                            if let Some(value) = trimmed.strip_prefix("namespace:") {
                                names.insert(value.trim().trim_matches('"').to_owned());
                            } else if is_namespace && line.starts_with("  name:") {
                                names.insert(
                                    trimmed["name:".len()..].trim().trim_matches('"').to_owned(),
                                );
                            }
                        }
                    }
                }
                Step::Kubectl(args) => {
                    for (index, arg) in args.iter().enumerate() {
                        let next = args.get(index + 1);
                        if arg == "-n" || arg == "--namespace" {
                            names.extend(next.cloned());
                        } else if let Some(value) = arg.strip_prefix("--namespace=") {
                            names.insert(value.to_owned());
                        } else if (arg == "namespace" || arg == "ns")
                            && index > 0
                            && args[index - 1] == "create"
                        {
                            names.extend(next.cloned());
                        }
                    }
                }
                Step::NodeShell(_) => {}
            }
        }
        for check in &self.checks {
            let namespace = match &check.probe {
                Probe::Jsonpath { namespace, .. }
                | Probe::Exists { namespace, .. }
                | Probe::Absent { namespace, .. }
                | Probe::CanI { namespace, .. } => namespace.clone(),
                Probe::Ready { namespace, .. } | Probe::Exec { namespace, .. } => {
                    Some(namespace.clone())
                }
                Probe::NodeFile { .. } | Probe::ServiceStopped { .. } => None,
            };
            names.extend(namespace);
        }
        names.retain(|name| dns_label(name));
        names
    }

    pub fn score(&self, passed: &[&str]) -> u32 {
        self.checks
            .iter()
            .filter(|check| passed.contains(&check.id.as_str()))
            .map(|check| check.points)
            .sum()
    }
}

/// Quote one shell word only when it needs quoting.
fn shell_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '/' | '=' | ':' | ',' | '@' | '%' | '+')
        });
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// A solution as a script the learner can read and type, shown after an
/// attempt is graded.
pub fn solution_script(steps: &[Step]) -> String {
    steps
        .iter()
        .map(|step| match step {
            Step::Kubectl(arguments) => std::iter::once("kubectl".to_owned())
                .chain(arguments.iter().map(|argument| shell_word(argument)))
                .collect::<Vec<_>>()
                .join(" "),
            Step::Apply(manifest) => {
                format!("kubectl apply -f - <<'EOF'\n{}\nEOF", manifest.trim_end())
            }
            Step::NodeShell(shell) => format!(
                "# {} node\n{}",
                match shell.node {
                    Node::ControlPlane => "control-plane",
                    Node::Worker => "worker",
                },
                shell.script.trim_end()
            ),
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solutions_render_as_a_readable_script() {
        let script = solution_script(&[
            Step::Kubectl(vec![
                "-n".into(),
                "rollout-lab".into(),
                "patch".into(),
                "deployment".into(),
                "web".into(),
                "-p".into(),
                "{\"spec\":{\"replicas\":2}}".into(),
            ]),
            Step::Apply("apiVersion: v1\nkind: Namespace\nmetadata:\n  name: shop\n".into()),
            Step::NodeShell(NodeShell {
                node: Node::ControlPlane,
                script: "echo it's done".into(),
            }),
        ]);
        assert_eq!(
            script,
            "kubectl -n rollout-lab patch deployment web -p '{\"spec\":{\"replicas\":2}}'\n\n\
             kubectl apply -f - <<'EOF'\napiVersion: v1\nkind: Namespace\nmetadata:\n  name: shop\nEOF\n\n\
             # control-plane node\necho it's done"
        );
        assert_eq!(shell_word("it's"), "'it'\\''s'");
    }

    #[test]
    fn a_task_names_the_namespaces_it_uses() {
        let task: Task = serde_json::from_str(TASK).unwrap();
        let names = task.namespaces();
        assert!(names.contains("dns-lab"), "{names:?}");
        assert!(!names.contains("default"));
    }

    const TASK: &str = r#"{
      "format": "kubernetes-task/v1", "id": "cka-scale-web", "version": 1, "program": "cka",
      "objective": "workloads-1", "title": "Scale a Deployment",
      "instructions": "Scale web in dns-lab to three replicas.",
      "source": "https://kubernetes.io/docs/concepts/workloads/controllers/deployment/",
      "ttl_seconds": 1800, "cluster": {"nodes": 1, "access": "namespace"},
      "setup": [
        {"apply": "apiVersion: v1\nkind: Namespace\nmetadata:\n  name: dns-lab\n"},
        {"kubectl": ["-n", "dns-lab", "create", "deployment", "web", "--image=registry.k8s.io/e2e-test-images/agnhost:2.53"]}
      ],
      "checks": [
        {"id": "replicas", "description": "web runs three replicas", "points": 40, "type": "jsonpath",
         "resource": "deployment/web", "namespace": "dns-lab", "path": "{.spec.replicas}", "equals": "3"},
        {"id": "ready", "description": "all replicas are ready", "points": 30, "type": "ready",
         "resource": "deployment/web", "namespace": "dns-lab"},
        {"id": "reader", "description": "the viewer cannot delete pods", "points": 30, "type": "can_i",
         "as": "system:serviceaccount:dns-lab:viewer", "verb": "delete", "resource": "pods", "namespace": "dns-lab", "expect": false}
      ],
      "solution": [{"kubectl": ["-n", "dns-lab", "scale", "deployment/web", "--replicas=3"]}]
    }"#;

    fn task() -> Task {
        serde_json::from_str(TASK).unwrap()
    }

    #[test]
    fn the_guide_example_is_valid_and_scores() {
        let task = task();
        assert_eq!(task.validate(), Ok(()));
        assert_eq!(task.score(&["replicas", "ready"]), 70);
        assert_eq!(task.score(&[]), 0);
        assert!(matches!(task.setup[0], Step::Apply(_)));
    }

    #[test]
    fn invalid_tasks_are_rejected() {
        let mut points = task();
        points.checks[0].points = 41;
        assert_eq!(points.validate(), Err("check points must total 100"));
        let mut worker = task();
        worker.setup.push(Step::NodeShell(NodeShell {
            node: Node::Worker,
            script: "true".into(),
        }));
        assert!(worker.validate().is_err());
        let mut kubeconfig = task();
        kubeconfig.solution = vec![Step::Kubectl(vec![
            "--kubeconfig=/tmp/x".into(),
            "get".into(),
            "pods".into(),
        ])];
        assert!(kubeconfig.validate().is_err());
        let mut two_expectations = task();
        if let Probe::Jsonpath { contains, .. } = &mut two_expectations.checks[0].probe {
            *contains = Some("3".into());
        }
        assert!(two_expectations.validate().is_err());
        assert!(
            serde_json::from_str::<Task>(
                &TASK.replace("\"ttl_seconds\"", "\"extra\": 1, \"ttl_seconds\"")
            )
            .is_err()
        );
    }

    #[test]
    fn disabling_a_running_service_earns_only_partial_credit() {
        let service: Task = serde_json::from_str(include_str!(
            "../../../content/programs/cncf/cks/labs/cks-disable-unneeded-service.json"
        ))
        .unwrap();
        assert_eq!(service.score(&["disabled", "unit-kept"]), 60);
        assert!(service.checks.iter().any(|check| check.id == "stopped"
            && matches!(&check.probe, Probe::ServiceStopped { service, node: Node::ControlPlane } if service == "legacy-ftp")));
        assert!(!probe_valid(&Probe::ServiceStopped {
            node: Node::ControlPlane,
            service: "invalid name".into()
        }));
    }

    #[test]
    fn every_task_in_the_content_packages_is_valid() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let example = manifest.join("../../providers/kubernetes/examples/scale-web.task.json");
        let task: Task = serde_json::from_str(&std::fs::read_to_string(example).unwrap()).unwrap();
        assert_eq!(task.validate(), Ok(()));
        let root = manifest.join("../../content/programs");
        for vendor in std::fs::read_dir(&root).unwrap() {
            for program in std::fs::read_dir(vendor.unwrap().path()).unwrap() {
                let labs = program.unwrap().path().join("labs");
                let Ok(entries) = std::fs::read_dir(&labs) else {
                    continue;
                };
                for entry in entries {
                    let path = entry.unwrap().path();
                    let text = std::fs::read_to_string(&path).unwrap();
                    if !text.contains(FORMAT) {
                        continue;
                    }
                    let task: Task = serde_json::from_str(&text)
                        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                    assert_eq!(task.validate(), Ok(()), "{}", path.display());
                }
            }
        }
    }

    #[test]
    fn images_must_be_trusted_and_pinned() {
        assert!(allowed_image(
            "registry.k8s.io/e2e-test-images/agnhost:2.53"
        ));
        assert!(allowed_image("docker.io/library/busybox:1.37"));
        assert!(!allowed_image("docker.io/library/busybox"));
        assert!(!allowed_image("docker.io/library/busybox:latest"));
        assert!(!allowed_image("quay.io/example/tool:1.0"));
        assert!(dns_label("dns-lab") && !dns_label("-bad") && !dns_label("Bad"));
    }
}

//! `kubernetes-task/v1` laboratories on a disposable kind cluster (ADR 0017):
//! run setup and solution steps and observe each check. Scoring belongs to
//! `learning_domain::kubernetes_task`.

use crate::kind::{self, KindCluster};
use learning_domain::kubernetes_exam::Exam;
use learning_domain::kubernetes_task::{Access, Node, Probe, Step, Task};
use serde::Serialize;
use std::{error::Error, time::Duration};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const STEP_TIMEOUT: Duration = Duration::from_secs(90);
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const WAIT_TIMEOUT: Duration = Duration::from_secs(100);

#[derive(Debug, Serialize)]
pub struct CheckResult {
    pub id: String,
    pub passed: bool,
    pub points: u32,
}

#[derive(Debug, Serialize)]
pub struct Evaluation {
    pub score: u32,
    pub checks: Vec<CheckResult>,
}

#[derive(Debug, Serialize)]
pub struct VerifyReport {
    pub task: String,
    pub version: u32,
    pub setup: Evaluation,
    pub solution: Evaluation,
}

fn run_step(cluster: &KindCluster, step: &Step) -> Result<()> {
    let (ok, _) = match step {
        Step::Apply(yaml) => {
            cluster.kubectl_status(&["apply", "-f", "-"], Some(yaml.as_bytes()), STEP_TIMEOUT)?
        }
        Step::Kubectl(args) => {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            cluster.kubectl_status(&args, None, STEP_TIMEOUT)?
        }
        Step::NodeShell(shell) => {
            cluster.node_shell(shell.node == Node::Worker, &shell.script, STEP_TIMEOUT)?
        }
    };
    if ok {
        Ok(())
    } else {
        Err("a setup or solution step failed".into())
    }
}

fn with_namespace<'a>(args: &mut Vec<&'a str>, namespace: &'a Option<String>) {
    if let Some(namespace) = namespace {
        args.extend(["-n", namespace.as_str()]);
    }
}

// A denied AccessReview prints "no" (optionally followed by a reason)
// and exits non-zero. Transport and API errors are not access decisions.
fn permission(ok: bool, stdout: &str) -> Result<bool> {
    match (ok, stdout.trim()) {
        (true, "yes") => Ok(true),
        (false, answer) if answer == "no" || answer.starts_with("no - ") => Ok(false),
        _ => Err("kubectl returned no reliable authorization decision".into()),
    }
}

fn process_exit(read: bool, status: &str, expected: i32) -> Result<bool> {
    let exit = status
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|_| read)
        .ok_or("probe container did not report an exit code")?;
    Ok(i32::from(exit) == expected)
}

fn observe(cluster: &KindCluster, probe: &Probe, attempt: usize) -> Result<bool> {
    Ok(match probe {
        Probe::Jsonpath {
            resource,
            namespace,
            path,
            equals,
            contains,
            matches,
        } => {
            let output = format!("jsonpath={path}");
            let mut args = vec!["get", resource.as_str()];
            with_namespace(&mut args, namespace);
            args.extend(["-o", output.as_str()]);
            let (ok, stdout) = cluster.kubectl_status(&args, None, CHECK_TIMEOUT)?;
            let value = stdout.trim();
            ok && match (equals, contains, matches) {
                (Some(expected), _, _) => value == expected,
                (_, Some(part), _) => value.contains(part.as_str()),
                (_, _, Some(pattern)) => {
                    regex::Regex::new(pattern).is_ok_and(|regex| regex.is_match(value))
                }
                _ => false,
            }
        }
        Probe::Exists {
            resource,
            namespace,
        }
        | Probe::Absent {
            resource,
            namespace,
        } => {
            let mut args = vec!["get", resource.as_str()];
            with_namespace(&mut args, namespace);
            args.extend(["--ignore-not-found", "-o", "name"]);
            let (ok, name) = cluster.kubectl_status(&args, None, CHECK_TIMEOUT)?;
            if !ok {
                return Err("could not observe the requested resource".into());
            }
            name.trim().is_empty() == matches!(probe, Probe::Absent { .. })
        }
        Probe::Ready {
            resource,
            namespace,
        } => {
            let timeout = format!("--timeout={}s", WAIT_TIMEOUT.as_secs() - 10);
            let args: Vec<&str> = if resource.starts_with("pod/") {
                vec![
                    "wait",
                    "--for=condition=Ready",
                    resource,
                    "-n",
                    namespace,
                    &timeout,
                ]
            } else {
                vec!["rollout", "status", resource, "-n", namespace, &timeout]
            };
            cluster.kubectl_status(&args, None, WAIT_TIMEOUT)?.0
        }
        Probe::CanI {
            subject,
            verb,
            resource,
            namespace,
            expect,
        } => {
            let as_subject = format!("--as={subject}");
            let mut args = vec![
                "auth",
                "can-i",
                verb.as_str(),
                resource.as_str(),
                as_subject.as_str(),
            ];
            with_namespace(&mut args, namespace);
            let (ok, stdout) = cluster.kubectl_status(&args, None, CHECK_TIMEOUT)?;
            permission(ok, &stdout)? == *expect
        }
        Probe::Exec {
            namespace,
            image,
            command,
            expect_exit,
            stdout_contains,
        } => {
            // A retried evaluation must not collide with a leftover Pod.
            let suffix = uuid::Uuid::new_v4().simple().to_string();
            let name = format!("matrix-check-{attempt}-{}", &suffix[..8]);
            let image = format!("--image={image}");
            let mut args = vec![
                "run",
                name.as_str(),
                "-n",
                namespace,
                image.as_str(),
                "--restart=Never",
                "-i",
                "--quiet",
                "--pod-running-timeout=60s",
                "--command",
                "--",
            ];
            args.extend(command.iter().map(String::as_str));
            // Keep the Pod until its own process status has been read. A
            // nonzero kubectl exit alone can also mean the Pod never ran.
            let run = cluster.kubectl_status(&args, Some(b""), WAIT_TIMEOUT);
            let status = cluster.kubectl_status(
                &["get", "pod", &name, "-n", namespace, "-o",
                  &format!("jsonpath={{.status.containerStatuses[?(@.name=='{name}')].state.terminated.exitCode}}")],
                None, CHECK_TIMEOUT,
            );
            let (deleted, _) = cluster.kubectl_status(
                &[
                    "delete",
                    "pod",
                    &name,
                    "-n",
                    namespace,
                    "--ignore-not-found",
                    "--wait=false",
                ],
                None,
                CHECK_TIMEOUT,
            )?;
            if !deleted {
                return Err("could not clean up the probe Pod".into());
            }
            let (_, stdout) = run?;
            let (read, status) = status?;
            process_exit(read, &status, *expect_exit)?
                && stdout_contains
                    .as_deref()
                    .is_none_or(|part| stdout.contains(part))
        }
        Probe::ServiceStopped { node, service } => {
            let script =
                format!("systemctl show --property=ActiveState --value -- {service}.service");
            let (ok, state) = cluster.node_shell(*node == Node::Worker, &script, CHECK_TIMEOUT)?;
            if !ok || state.trim().is_empty() {
                return Err("could not observe service state".into());
            }
            state.trim() == "inactive"
        }
        Probe::NodeFile {
            node,
            path,
            exists,
            contains,
        } => {
            let quoted = format!("'{}'", path.replace('\'', "'\\''"));
            if !exists {
                let script =
                    format!("if test -e {quoted}; then echo present; else echo absent; fi");
                let (ok, state) =
                    cluster.node_shell(*node == Node::Worker, &script, CHECK_TIMEOUT)?;
                return match (ok, state.trim()) {
                    (true, "absent") => Ok(true),
                    (true, "present") => Ok(false),
                    _ => Err("could not observe node file".into()),
                };
            }
            let script = match contains {
                Some(_) => format!("cat {quoted}"),
                None => format!("test -e {quoted}"),
            };
            let (ok, stdout) = cluster.node_shell(*node == Node::Worker, &script, CHECK_TIMEOUT)?;
            ok && contains.as_deref().is_none_or(|part| stdout.contains(part))
        }
    })
}

/// Observe every check and score the result.
pub(crate) fn evaluate(cluster: &KindCluster, task: &Task) -> Result<Evaluation> {
    // Grading can run separately from provisioning on a stored task.
    task.validate()?;
    let mut checks = Vec::new();
    for (index, check) in task.checks.iter().enumerate() {
        let passed = observe(cluster, &check.probe, index)?;
        checks.push(CheckResult {
            id: check.id.clone(),
            passed,
            points: check.points,
        });
    }
    let passed: Vec<&str> = checks
        .iter()
        .filter(|check| check.passed)
        .map(|check| check.id.as_str())
        .collect();
    Ok(Evaluation {
        score: task.score(&passed),
        checks,
    })
}

/// Author verification: the untouched setup scores below 50 and the reference
/// solution reaches 100 on a fresh cluster, which is always deleted.
pub fn verify(task: &Task) -> Result<VerifyReport> {
    task.validate()?;
    let mut cluster = KindCluster::launch_with_workers(task.cluster.nodes.saturating_sub(1))?;
    let outcome = (|| -> Result<VerifyReport> {
        for step in &task.setup {
            run_step(&cluster, step)?;
        }
        let setup = evaluate(&cluster, task)?;
        for step in &task.solution {
            run_step(&cluster, step)?;
        }
        let solution = evaluate(&cluster, task)?;
        Ok(VerifyReport {
            task: task.id.clone(),
            version: task.version,
            setup,
            solution,
        })
    })();
    let cleanup = cluster.destroy();
    let report = outcome?;
    cleanup?;
    if report.setup.score >= 50 {
        return Err(format!(
            "the untouched setup scores {} (must be below 50)",
            report.setup.score
        )
        .into());
    }
    if report.solution.score != 100 {
        return Err(format!(
            "the reference solution scores {} (must be 100)",
            report.solution.score
        )
        .into());
    }
    Ok(report)
}

// Exams (ADR 0019) ----------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct TaskVerification {
    pub task: String,
    pub context: String,
    pub setup: Evaluation,
    pub solution: Evaluation,
}

#[derive(Debug, Serialize)]
pub struct ExamVerifyReport {
    pub exam: String,
    pub version: u32,
    pub tasks: Vec<TaskVerification>,
}

/// Verify a whole exam on fresh clusters sharing one network: every setup
/// runs before any check, each untouched task scores below 50, and after all
/// reference solutions every task scores 100. Clusters and network are always
/// removed.
pub fn verify_exam(exam: &Exam) -> Result<ExamVerifyReport> {
    exam.validate()?;
    let network = format!("matrix-kv-{}", &Uuid::new_v4().simple().to_string()[..12]);
    let mut clusters: Vec<(String, KindCluster)> = Vec::new();
    let outcome = (|| -> Result<ExamVerifyReport> {
        for cluster in &exam.clusters {
            let launched = KindCluster::launch_shared(cluster.nodes.saturating_sub(1), &network)?;
            clusters.push((cluster.context.clone(), launched));
        }
        let on = |context: &str| {
            clusters
                .iter()
                .find(|(name, _)| name == context)
                .map(|(_, cluster)| cluster)
                .ok_or("a task names an unknown cluster")
        };
        for item in &exam.tasks {
            for step in &item.task.setup {
                run_step(on(&item.context)?, step)?;
            }
        }
        let mut setups = Vec::new();
        for item in &exam.tasks {
            setups.push(evaluate(on(&item.context)?, &item.task)?);
        }
        for item in &exam.tasks {
            for step in &item.task.solution {
                run_step(on(&item.context)?, step)?;
            }
        }
        let mut tasks = Vec::new();
        for (item, setup) in exam.tasks.iter().zip(setups) {
            tasks.push(TaskVerification {
                task: item.task.id.clone(),
                context: item.context.clone(),
                setup,
                solution: evaluate(on(&item.context)?, &item.task)?,
            });
        }
        Ok(ExamVerifyReport {
            exam: exam.id.clone(),
            version: exam.version,
            tasks,
        })
    })();
    let mut cleanup = Ok(());
    for (_, cluster) in &mut clusters {
        if let Err(error) = cluster.destroy() {
            cleanup = Err(error);
        }
    }
    drop(clusters);
    let network_cleanup = kind::remove_shared_network(&network);
    let report = outcome?;
    cleanup?;
    network_cleanup?;
    for task in &report.tasks {
        if task.setup.score >= 50 {
            return Err(format!(
                "task {} scores {} untouched (must be below 50)",
                task.task, task.setup.score
            )
            .into());
        }
        if task.solution.score != 100 {
            return Err(format!(
                "task {} scores {} with every solution applied (must be 100)",
                task.task, task.solution.score
            )
            .into());
        }
    }
    Ok(report)
}

// Learner attempts (ADR 0018) ---------------------------------------------------

const LEARNER_NAMESPACE: &str = "matrix-learner";
const LEARNER: &str = "learner";
const SETUP_MARKER_NAME: &str = "matrix-setup-complete";
const SETUP_MARKER: &str = "configmap/matrix-setup-complete";
/// Namespaces that exist before any setup step runs on a kind cluster.
const SYSTEM_NAMESPACES: [&str; 6] = [
    "default",
    "kube-system",
    "kube-public",
    "kube-node-lease",
    "local-path-storage",
    LEARNER_NAMESPACE,
];

/// What a provisioned attempt hands to its terminal.
#[derive(Debug)]
pub struct Provisioned {
    /// The Docker network shared by the cluster nodes and the terminal.
    pub network: String,
    /// A kubeconfig for the learner's ServiceAccount, valid on that network.
    pub kubeconfig: String,
}

/// Create the attempt's cluster (or adopt it after a worker restart), run
/// the setup once, and issue the learner a restricted ServiceAccount token.
///
/// With `access: namespace` the learner may edit only the namespaces the
/// setup created, and those namespaces enforce the `baseline` Pod Security
/// level, which forbids privileged Pods, host namespaces and `hostPath`.
/// `access: cluster-admin` is refused unless `trusted` is set.
pub fn provision(
    task: &Task,
    attempt: Uuid,
    ttl_seconds: u32,
    trusted: bool,
) -> Result<Provisioned> {
    task.validate()?;
    if task.cluster.access == Access::ClusterAdmin && !trusted {
        return Err("cluster-admin tasks require trusted learners".into());
    }
    let cluster = KindCluster::provision_attempt(attempt, task.cluster.nodes.saturating_sub(1))?;
    let context = prepare(&cluster, &[task], task.cluster.access, ttl_seconds)?;
    let network = cluster
        .network()
        .ok_or("an attempt cluster needs its own network")?
        .to_owned();
    Ok(Provisioned {
        network,
        kubeconfig: learner_kubeconfig(&[LearnerContext {
            name: cluster.name().to_owned(),
            ..context
        }]),
    })
}

/// Create (or adopt) one cluster per exam context on the attempt's network,
/// run each task's setup on its cluster once, and issue a learner token per
/// cluster. The kubeconfig has one context per cluster, named as in the exam.
pub fn provision_exam(
    exam: &Exam,
    attempt: Uuid,
    ttl_seconds: u32,
    trusted: bool,
) -> Result<Provisioned> {
    exam.validate()?;
    if !trusted
        && exam
            .clusters
            .iter()
            .any(|cluster| cluster.access == Access::ClusterAdmin)
    {
        return Err("cluster-admin exams require trusted learners".into());
    }
    let mut contexts = Vec::new();
    for cluster in &exam.clusters {
        let placement = kind::Placement::exam(attempt, &cluster.context);
        let launched = KindCluster::provision_placed(&placement, cluster.nodes.saturating_sub(1))?;
        let tasks: Vec<&Task> = exam
            .tasks
            .iter()
            .filter(|item| item.context == cluster.context)
            .map(|item| &item.task)
            .collect();
        let context = prepare(&launched, &tasks, cluster.access, ttl_seconds)?;
        contexts.push(LearnerContext {
            name: cluster.context.clone(),
            ..context
        });
    }
    Ok(Provisioned {
        network: kind::attempt_cluster_name(attempt),
        kubeconfig: learner_kubeconfig(&contexts),
    })
}

/// Observe every exam task on its cluster with the administrator kubeconfig.
pub fn grade_exam(exam: &Exam, attempt: Uuid) -> Result<Vec<Evaluation>> {
    let mut clusters = Vec::new();
    for cluster in &exam.clusters {
        let placement = kind::Placement::exam(attempt, &cluster.context);
        clusters.push((
            cluster.context.as_str(),
            KindCluster::adopt_placed(&placement, cluster.nodes.saturating_sub(1))?,
        ));
    }
    exam.tasks
        .iter()
        .map(|item| {
            let cluster = clusters
                .iter()
                .find(|(context, _)| *context == item.context)
                .map(|(_, cluster)| cluster)
                .ok_or("an exam task names an unknown cluster")?;
            evaluate(cluster, &item.task)
        })
        .collect()
}

/// Delete an exam attempt's clusters and network; safe to repeat.
pub fn remove_exam(exam: &Exam, attempt: Uuid) -> Result<()> {
    for cluster in &exam.clusters {
        kind::delete_placed(&kind::Placement::exam(attempt, &cluster.context))?;
    }
    kind::remove_shared_network(&kind::attempt_cluster_name(attempt))
}

/// A cluster's address and the learner's credentials on it.
struct LearnerContext {
    name: String,
    server: String,
    authority: String,
    token: String,
}

/// Run the setups of `tasks` once on `cluster`, grant the learner access and
/// issue a token valid for `ttl_seconds`.
fn prepare(
    cluster: &KindCluster,
    tasks: &[&Task],
    access: Access,
    ttl_seconds: u32,
) -> Result<LearnerContext> {
    let (done, _) = cluster.kubectl_status(
        &["get", SETUP_MARKER, "-n", LEARNER_NAMESPACE],
        None,
        CHECK_TIMEOUT,
    )?;
    if !done {
        for task in tasks {
            for step in &task.setup {
                run_step(cluster, step)?;
            }
        }
        grant_learner(cluster, access)?;
        let marker = [
            "create",
            "configmap",
            SETUP_MARKER_NAME,
            "-n",
            LEARNER_NAMESPACE,
        ];
        run_step(cluster, &Step::Kubectl(marker.map(str::to_owned).to_vec()))?;
    }
    let duration = format!("--duration={}s", ttl_seconds.clamp(600, 7200));
    let (ok, token) = cluster.kubectl_status(
        &[
            "create",
            "token",
            LEARNER,
            "-n",
            LEARNER_NAMESPACE,
            &duration,
        ],
        None,
        CHECK_TIMEOUT,
    )?;
    if !ok || token.trim().is_empty() {
        return Err("could not issue the learner token".into());
    }
    let (server, authority) = cluster.internal_endpoint()?;
    Ok(LearnerContext {
        name: cluster.name().to_owned(),
        server,
        authority,
        token: token.trim().to_owned(),
    })
}

fn grant_learner(cluster: &KindCluster, access: Access) -> Result<()> {
    let manifest = format!(
        "apiVersion: v1\nkind: Namespace\nmetadata:\n  name: {LEARNER_NAMESPACE}\n---\n\
         apiVersion: v1\nkind: ServiceAccount\nmetadata:\n  name: {LEARNER}\n  namespace: {LEARNER_NAMESPACE}\n"
    );
    run_step(cluster, &Step::Apply(manifest))?;
    let subject = format!("--serviceaccount={LEARNER_NAMESPACE}:{LEARNER}");
    if access == Access::ClusterAdmin {
        let (ok, _) = cluster.kubectl_status(
            &[
                "create",
                "clusterrolebinding",
                "matrix-learner",
                "--clusterrole=cluster-admin",
                &subject,
            ],
            None,
            STEP_TIMEOUT,
        )?;
        return if ok {
            Ok(())
        } else {
            Err("could not grant cluster-admin".into())
        };
    }
    let (ok, names) = cluster.kubectl_status(
        &[
            "get",
            "namespaces",
            "-o",
            "jsonpath={.items[*].metadata.name}",
        ],
        None,
        CHECK_TIMEOUT,
    )?;
    if !ok {
        return Err("could not list namespaces".into());
    }
    let namespaces = learner_namespaces(&names);
    if namespaces.is_empty() {
        return Err("a namespace task must create at least one namespace".into());
    }
    for namespace in namespaces {
        for args in [
            vec![
                "label",
                "namespace",
                namespace,
                "--overwrite",
                "pod-security.kubernetes.io/enforce=baseline",
            ],
            vec![
                "create",
                "rolebinding",
                "matrix-learner-edit",
                "-n",
                namespace,
                "--clusterrole=edit",
                subject.as_str(),
            ],
        ] {
            let (ok, _) = cluster.kubectl_status(&args, None, STEP_TIMEOUT)?;
            if !ok {
                return Err("could not grant the learner a namespace".into());
            }
        }
    }
    Ok(())
}

fn learner_namespaces(names: &str) -> Vec<&str> {
    names
        .split_whitespace()
        .filter(|name| !SYSTEM_NAMESPACES.contains(name))
        .collect()
}

/// One cluster, context and user per entry; the first context is current.
fn learner_kubeconfig(contexts: &[LearnerContext]) -> String {
    let mut clusters = String::new();
    let mut entries = String::new();
    let mut users = String::new();
    for context in contexts {
        let name = &context.name;
        clusters.push_str(&format!(
            "- name: {name}\n  cluster:\n    server: {}\n    certificate-authority-data: {}\n",
            context.server, context.authority
        ));
        entries.push_str(&format!(
            "- name: {name}\n  context:\n    cluster: {name}\n    user: {name}-{LEARNER}\n"
        ));
        users.push_str(&format!(
            "- name: {name}-{LEARNER}\n  user:\n    token: {}\n",
            context.token
        ));
    }
    let current = contexts.first().map_or("", |context| context.name.as_str());
    format!(
        "apiVersion: v1\nkind: Config\nclusters:\n{clusters}contexts:\n{entries}current-context: {current}\nusers:\n{users}"
    )
}

/// Observe the checks of a running attempt with the administrator
/// kubeconfig, never the learner's.
pub fn grade(task: &Task, attempt: Uuid) -> Result<Evaluation> {
    let cluster = KindCluster::adopt(attempt, task.cluster.nodes.saturating_sub(1))?;
    evaluate(&cluster, task)
}

/// Delete an attempt's cluster and network; safe to repeat.
pub fn remove(attempt: Uuid) -> Result<()> {
    kind::delete_attempt_cluster(attempt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_requires_an_explicit_decision() {
        assert!(permission(true, "yes\n").unwrap());
        assert!(!permission(false, "no\n").unwrap());
        assert!(!permission(false, "no - denied by policy").unwrap());
        assert!(permission(false, "").is_err());
        assert!(permission(false, "yes").is_err());
        assert!(permission(true, "invalid").is_err());
    }

    #[test]
    fn failed_pod_launch_cannot_satisfy_a_negative_check() {
        assert!(process_exit(false, "", 1).is_err());
        assert!(process_exit(true, "", 1).is_err());
        assert!(!process_exit(true, "2", 1).unwrap());
        assert!(process_exit(true, "1", 1).unwrap());
        assert!(process_exit(true, "0", 0).unwrap());
    }

    #[test]
    fn learners_get_only_the_namespaces_created_by_setup() {
        let names = "default kube-node-lease kube-public kube-system local-path-storage matrix-learner rollout-lab web";
        assert_eq!(learner_namespaces(names), vec!["rollout-lab", "web"]);
    }

    #[test]
    fn learner_kubeconfig_points_at_the_internal_api_with_a_token() {
        let config = learner_kubeconfig(&[LearnerContext {
            name: "matrix-kt-1".into(),
            server: "https://matrix-kt-1-control-plane:6443".into(),
            authority: "Q0E=".into(),
            token: "abc".into(),
        }]);
        assert!(config.contains("server: https://matrix-kt-1-control-plane:6443\n"));
        assert!(config.contains("certificate-authority-data: Q0E=\n"));
        assert!(config.contains("    token: abc\n"));
        assert!(!config.contains("client-key"));
    }

    #[test]
    fn exam_kubeconfigs_have_a_context_per_cluster() {
        let context = |name: &str| LearnerContext {
            name: name.into(),
            server: format!("https://{name}-control-plane:6443"),
            authority: "Q0E=".into(),
            token: format!("token-{name}"),
        };
        let config = learner_kubeconfig(&[context("k8s-c1"), context("k8s-c2")]);
        assert!(config.contains("current-context: k8s-c1\n"));
        assert!(config.contains(
            "- name: k8s-c2\n  context:\n    cluster: k8s-c2\n    user: k8s-c2-learner\n"
        ));
        assert!(config.contains("- name: k8s-c2-learner\n  user:\n    token: token-k8s-c2\n"));
        assert_eq!(config.matches("certificate-authority-data").count(), 2);
    }
}

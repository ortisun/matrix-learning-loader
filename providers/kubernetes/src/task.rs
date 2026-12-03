//! `kubernetes-task/v1` laboratories on a disposable kind cluster (ADR 0017):
//! run setup and solution steps and observe each check. Scoring belongs to
//! `learning_domain::kubernetes_task`.

use crate::kind::KindCluster;
use learning_domain::kubernetes_task::{Node, Probe, Step, Task};
use serde::Serialize;
use std::{error::Error, time::Duration};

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
            let (ok, _) = cluster.kubectl_status(&args, None, CHECK_TIMEOUT)?;
            ok == matches!(probe, Probe::Exists { .. })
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
            let (_, stdout) = cluster.kubectl_status(&args, None, CHECK_TIMEOUT)?;
            (stdout.trim() == "yes") == *expect
        }
        Probe::Exec {
            namespace,
            image,
            command,
            expect_exit,
            stdout_contains,
        } => {
            let name = format!("matrix-check-{attempt}");
            let image = format!("--image={image}");
            let mut args = vec![
                "run",
                name.as_str(),
                "-n",
                namespace,
                image.as_str(),
                "--restart=Never",
                "--rm",
                "-i",
                "--quiet",
                "--pod-running-timeout=60s",
                "--command",
                "--",
            ];
            args.extend(command.iter().map(String::as_str));
            let (ok, stdout) = cluster.kubectl_status(&args, Some(b""), WAIT_TIMEOUT)?;
            let exit_matches = if *expect_exit == 0 { ok } else { !ok };
            exit_matches
                && stdout_contains
                    .as_deref()
                    .is_none_or(|part| stdout.contains(part))
        }
        Probe::NodeFile {
            node,
            path,
            exists,
            contains,
        } => {
            let quoted = format!("'{}'", path.replace('\'', "'\\''"));
            let script = match contains {
                Some(_) => format!("cat {quoted}"),
                None => format!("test -e {quoted}"),
            };
            let (ok, stdout) = cluster.node_shell(*node == Node::Worker, &script, CHECK_TIMEOUT)?;
            if *exists {
                ok && contains.as_deref().is_none_or(|part| stdout.contains(part))
            } else {
                !ok
            }
        }
    })
}

/// Observe every check and score the result.
pub(crate) fn evaluate(cluster: &KindCluster, task: &Task) -> Result<Evaluation> {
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

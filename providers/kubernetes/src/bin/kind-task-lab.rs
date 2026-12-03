//! Kubernetes task laboratories on kind (ADR 0017, ADR 0018):
//!
//! - `kind-task-lab verify TASK_JSON` verifies a task on a disposable cluster.
//! - `kind-task-lab verify-exam EXAM_MANIFEST_JSON` verifies a whole exam on its clusters.
//! - `kind-task-lab provision TASK_JSON ATTEMPT_UUID` creates or adopts an
//!   attempt cluster and prints the learner kubeconfig.
//! - `kind-task-lab grade TASK_JSON ATTEMPT_UUID` evaluates an attempt.
//! - `kind-task-lab remove ATTEMPT_UUID` deletes an attempt cluster.

use learning_domain::kubernetes_task::Task;
use std::{error::Error, fs, io::Write};
use uuid::Uuid;

const USAGE: &str = "usage: kind-task-lab verify TASK_JSON | verify-exam EXAM_MANIFEST_JSON | provision TASK_JSON ATTEMPT_UUID | grade TASK_JSON ATTEMPT_UUID | remove ATTEMPT_UUID";

fn load(path: &str) -> Result<Task, Box<dyn Error>> {
    let text = fs::read_to_string(path)?;
    if text.len() > 256 * 1024 {
        return Err("task file exceeds 256 KiB".into());
    }
    Ok(serde_json::from_str(&text)?)
}

fn run() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let output = match arguments.as_slice() {
        ["verify", path] => {
            serde_json::to_string_pretty(&kind_rbac_lab::task::verify(&load(path)?)?)?
        }
        ["verify-exam", path] => {
            let text = fs::read_to_string(path)?;
            if text.len() > 1024 * 1024 {
                return Err("exam file exceeds 1 MiB".into());
            }
            let manifest: learning_domain::kubernetes_exam::ExamManifest =
                serde_json::from_str(&text)?;
            let directory = std::path::Path::new(path)
                .parent()
                .ok_or("the exam manifest has no folder")?
                .to_owned();
            let exam = learning_domain::kubernetes_exam::compose(manifest, |file| {
                load(&directory.join(file).to_string_lossy())
            })?;
            serde_json::to_string_pretty(&kind_rbac_lab::task::verify_exam(&exam)?)?
        }
        ["provision", path, attempt] => {
            let task = load(path)?;
            let trusted = std::env::var("MATRIX_KIND_TRUSTED_LEARNERS").as_deref() == Ok("1");
            let provisioned = kind_rbac_lab::task::provision(
                &task,
                Uuid::parse_str(attempt)?,
                task.ttl_seconds,
                trusted,
            )?;
            eprintln!("network: {}", provisioned.network);
            provisioned.kubeconfig
        }
        ["grade", path, attempt] => serde_json::to_string_pretty(&kind_rbac_lab::task::grade(
            &load(path)?,
            Uuid::parse_str(attempt)?,
        )?)?,
        ["remove", attempt] => {
            kind_rbac_lab::task::remove(Uuid::parse_str(attempt)?)?;
            String::new()
        }
        _ => return Err(USAGE.into()),
    };
    writeln!(std::io::stdout().lock(), "{output}")?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("kind-task-lab failed: {error}");
        std::process::exit(1);
    }
}

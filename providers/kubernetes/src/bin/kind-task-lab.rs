//! Verify a `kubernetes-task/v1` laboratory on a disposable kind cluster:
//! `kind-task-lab verify TASK_JSON`.

use std::{error::Error, fs, io::Write};

fn run() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let usage = "usage: kind-task-lab verify TASK_JSON";
    if arguments.next().as_deref() != Some("verify") {
        return Err(usage.into());
    }
    let path = arguments.next().ok_or(usage)?;
    if arguments.next().is_some() {
        return Err(usage.into());
    }
    let text = fs::read_to_string(path)?;
    if text.len() > 256 * 1024 {
        return Err("task file exceeds 256 KiB".into());
    }
    let task: learning_domain::kubernetes_task::Task = serde_json::from_str(&text)?;
    let report = kind_rbac_lab::task::verify(&task)?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::to_string_pretty(&report)?
    )?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("Kubernetes task verification failed: {error}");
        std::process::exit(1);
    }
}

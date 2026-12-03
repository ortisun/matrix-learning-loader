//! The terminal of a `kubernetes-task/v1` attempt (ADR 0018): a kubectl
//! container with the container profile's limits, attached only to the
//! attempt's kind network, holding the learner's kubeconfig on a tmpfs.

use super::Result;
use crate::terminal_metadata::{
    KUBECTL_IMAGE, KUBECTL_OWNER, Profile, VerifiedTerminalRuntime, verify_profile,
};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const WRITER: &str = "65534:65534";

fn name(attempt: Uuid) -> String {
    format!("matrix-kterm-{attempt}")
}

fn exists(name: &str) -> Result<bool> {
    let output = Command::new("docker")
        .args([
            "container",
            "ls",
            "-a",
            "--filter",
            &format!("name=^/{name}$"),
            "--format",
            "{{.Names}}",
        ])
        .output()?;
    if !output.status.success() {
        return Err("container engine unavailable".into());
    }
    Ok(String::from_utf8(output.stdout)?
        .lines()
        .any(|line| line == name))
}

/// Create or reuse the attempt's terminal, write the kubeconfig and verify
/// the complete runtime posture before it is registered for learners.
pub fn ensure(
    attempt: Uuid,
    fingerprint: &str,
    deadline: u64,
    kubeconfig: &str,
) -> Result<VerifiedTerminalRuntime> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let ttl = deadline.saturating_sub(now);
    if !(1..=7201).contains(&ttl) {
        return Err("runtime deadline outside allowed interval".into());
    }
    let name = name(attempt);
    if !exists(&name)? {
        create(attempt, &name, fingerprint, deadline, ttl)?;
    }
    if !Command::new("docker")
        .args(["start", &name])
        .output()?
        .status
        .success()
    {
        return Err("could not start the kubectl terminal".into());
    }
    write_kubeconfig(&name, kubeconfig)?;
    let inspected = crate::terminal_metadata::inspect_container(&name)?;
    verify_profile(
        &inspected,
        Profile::KubernetesTask,
        attempt,
        fingerprint,
        deadline,
    )
}

fn create(attempt: Uuid, name: &str, fingerprint: &str, deadline: u64, ttl: u64) -> Result<()> {
    let created = Command::new("docker")
        .args([
            "create",
            "--pull=never",
            "--rm",
            "--label",
            KUBECTL_OWNER,
            "--label",
            &format!("learning.platform.scenario={fingerprint}"),
            "--label",
            &format!("learning.platform.attempt={attempt}"),
            "--label",
            &format!("learning.platform.expires_unix={deadline}"),
            "--name",
            name,
            "--network",
            &Profile::KubernetesTask.network(attempt),
            "--read-only",
            "--user",
            WRITER,
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--memory",
            "256m",
            "--memory-swap",
            "256m",
            "--cpus",
            "0.5",
            "--pids-limit",
            "64",
            "--ulimit",
            "nofile=128:128",
            "--mount",
            r#"type=volume,dst=/work,volume-nocopy,volume-driver=local,volume-opt=type=tmpfs,volume-opt=device=tmpfs,"volume-opt=o=size=8m,noexec,nosuid,nodev,mode=0700,uid=10001,gid=10001""#,
            "--tmpfs",
            "/input:rw,noexec,nosuid,nodev,size=4m,mode=0755,uid=65534,gid=65534",
            "--shm-size",
            "1m",
            "--log-driver",
            "none",
            "--workdir",
            "/work",
            KUBECTL_IMAGE,
            "/bin/sleep",
            &ttl.to_string(),
        ])
        .output()?;
    if !created.status.success() {
        return Err(format!(
            "kubectl terminal creation failed: {}",
            String::from_utf8_lossy(&created.stderr)
        )
        .into());
    }
    Ok(())
}

fn write_kubeconfig(name: &str, kubeconfig: &str) -> Result<()> {
    let script = "set -eu; umask 022; cat > /input/.kubeconfig.tmp; mv -f /input/.kubeconfig.tmp /input/kubeconfig";
    let mut child = Command::new("docker")
        .args([
            "exec", "-i", "--user", WRITER, name, "/bin/sh", "-c", script,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let write = child
        .stdin
        .take()
        .ok_or("kubectl terminal input unavailable")?
        .write_all(kubeconfig.as_bytes());
    let status = child.wait()?;
    write?;
    if !status.success() {
        return Err("could not write the learner kubeconfig".into());
    }
    Ok(())
}

/// Remove the attempt's terminal if it exists; repeating it is safe.
pub fn remove(attempt: Uuid) -> Result<()> {
    let name = name(attempt);
    if !exists(&name)? {
        return Ok(());
    }
    let owner = Command::new("docker")
        .args([
            "inspect",
            "--type",
            "container",
            "-f",
            r#"{{index .Config.Labels "learning.platform.provider"}}"#,
            &name,
        ])
        .output()?;
    if String::from_utf8(owner.stdout)?.trim() != "kubernetes-task-v1" {
        return Err("refusing to remove a container this profile does not own".into());
    }
    if !Command::new("docker")
        .args(["rm", "-fv", &name])
        .output()?
        .status
        .success()
    {
        return Err("could not remove the kubectl terminal".into());
    }
    Ok(())
}

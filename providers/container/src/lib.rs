pub mod authoring;
pub mod generated;
pub mod kubectl_terminal;
#[cfg(test)]
mod lfcs_tests;
pub mod pty;
mod qualification;
mod terminal_metadata;
mod troubleshooting;
pub use qualification::{
    QUALIFICATION_CONTRACT, QualificationReport, VariantQualificationReport, qualify_scenario,
};
pub use terminal_metadata::{KUBECTL_IMAGE, VerifiedTerminalRuntime};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    io::{Read, Write},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
const IMAGE: &str =
    "alpine@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf";
const OWNER: &str = "learning.platform.provider=container-v1";
const STUDENT: &str = "10001:10001";
const FIXTURE_WRITER: &str = "65534:65534";
const INITIAL_WORK_READY: &str = ".matrix-initial-work-ready";
const INITIAL_WORK_LOCK: &str = ".matrix-initial-work-lock";
const LAB_BYTES: u64 = 8 * 1024 * 1024;
pub const SUBMISSION_FORMAT: &str = "artifact-integrity/submission-v1";
pub const ARTIFACT_INTEGRITY_EVALUATOR: &str = "artifact-integrity/1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    #[serde(skip)]
    fingerprint: String,
    pub id: String,
    pub version: u32,
    pub objective: String,
    pub title: String,
    pub instructions: String,
    pub source: String,
    files: Vec<Fixture>,
    reference_from: String,
    reference_file: String,
    criteria: Vec<Criterion>,
    troubleshooting: Option<troubleshooting::Troubleshooting>,
}
#[derive(Deserialize)]
struct Fixture {
    name: String,
    text: String,
}
#[derive(Deserialize)]
struct Criterion {
    path: String,
    kind: Check,
    expected: Option<String>,
    points: u32,
}
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Check {
    MatchingBytes,
    RecordedDigest,
    ExactText,
    PrivateFile,
}
#[derive(Serialize)]
pub struct Evidence {
    pub path: String,
    kind: Check,
    pub earned: u32,
    pub possible: u32,
}
#[derive(Serialize)]
pub struct Assessment {
    pub scenario: String,
    pub version: u32,
    pub evaluator: &'static str,
    pub score: u32,
    pub maximum: u32,
    pub criteria: Vec<Evidence>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SubmissionEvidence {
    pub format: String,
    pub scenario: String,
    pub version: u32,
    pub fingerprint: String,
    pub artifacts: Vec<SubmissionArtifact>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SubmissionArtifact {
    pub path: String,
    pub state: SubmissionArtifactState,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum SubmissionArtifactState {
    Missing,
    Rejected,
    Captured {
        sha256: String,
        bytes: Vec<u8>,
        // Pre-permission snapshots can replay byte checks, but cannot prove a mode.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<u32>,
    },
}

fn filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        && name != "."
        && name != ".."
}
impl Scenario {
    pub fn load(text: &str) -> Result<Self> {
        let mut s: Self = serde_json::from_str(text)?;
        s.fingerprint = format!("{:x}", Sha256::digest(text.as_bytes()));
        let mut names = std::collections::HashSet::new();
        if s.version == 0
            || !filename(&s.id)
            || !filename(&s.reference_file)
            || s.files.is_empty()
            || s.files.len() > 32
            || s.files.iter().any(|f| {
                !filename(&f.name)
                    || f.text.len() > 65536
                    || f.name == s.reference_file
                    || !names.insert(&f.name)
            })
            || !s.files.iter().any(|f| f.name == s.reference_from)
            || s.criteria.is_empty()
            || s.criteria.len() > 32
            || s.criteria.iter().any(|c| {
                !filename(&c.path)
                    || c.points == 0
                    || c.points > 100
                    || match c.kind {
                        Check::ExactText => c
                            .expected
                            .as_ref()
                            .is_none_or(|text| text.len() > 65536 || text.contains('\0')),
                        _ => c.expected.is_some(),
                    }
            })
        {
            return Err("invalid scenario definition".into());
        }
        if let Some(troubleshooting) = &s.troubleshooting {
            let reserved = [INITIAL_WORK_READY, INITIAL_WORK_LOCK];
            if reserved.contains(&s.reference_file.as_str())
                || names.iter().any(|name| reserved.contains(&name.as_str()))
            {
                return Err("file name is reserved by troubleshooting initialization".into());
            }
            troubleshooting.validate(&s)?;
        }
        Ok(s)
    }
    fn reference(&self) -> String {
        let bytes = &self
            .files
            .iter()
            .find(|f| f.name == self.reference_from)
            .expect("validated reference")
            .text;
        format!("{:x}", Sha256::digest(bytes.as_bytes()))
    }
    fn criterion_paths(&self) -> impl Iterator<Item = &str> {
        let mut seen = std::collections::HashSet::new();
        self.criteria
            .iter()
            .map(|criterion| criterion.path.as_str())
            .filter(move |path| seen.insert(*path))
    }
    /// Validate and score a captured submission without consulting its runtime container.
    pub fn evaluate(&self, submission: &SubmissionEvidence) -> Result<Assessment> {
        if submission.format != SUBMISSION_FORMAT
            || submission.scenario != self.id
            || submission.version != self.version
            || submission.fingerprint != self.fingerprint
        {
            return Err("submission provenance mismatch".into());
        }
        let paths: Vec<&str> = self.criterion_paths().collect();
        if submission.artifacts.len() != paths.len()
            || submission
                .artifacts
                .iter()
                .zip(paths)
                .any(|(artifact, path)| artifact.path != path)
        {
            return Err("submission paths mismatch".into());
        }
        let mut total = 0_u64;
        for artifact in &submission.artifacts {
            if let SubmissionArtifactState::Captured { sha256, bytes, .. } = &artifact.state {
                total = total
                    .checked_add(bytes.len() as u64)
                    .filter(|size| *size <= LAB_BYTES)
                    .ok_or("submission evidence too large")?;
                if *sha256 != format!("{:x}", Sha256::digest(bytes)) {
                    return Err("submission digest mismatch".into());
                }
            }
        }
        let reference = self.reference();
        let mut result = Assessment {
            scenario: self.id.clone(),
            version: self.version,
            evaluator: ARTIFACT_INTEGRITY_EVALUATOR,
            score: 0,
            maximum: 0,
            criteria: Vec::new(),
        };
        for criterion in &self.criteria {
            let artifact = submission
                .artifacts
                .iter()
                .find(|artifact| artifact.path == criterion.path)
                .expect("validated submission paths");
            let passed = match &artifact.state {
                SubmissionArtifactState::Captured {
                    sha256,
                    bytes,
                    mode,
                } => match criterion.kind {
                    Check::MatchingBytes => sha256 == &reference,
                    Check::ExactText => {
                        criterion.expected.as_deref().map(str::as_bytes) == Some(bytes.as_slice())
                    }
                    Check::PrivateFile => *mode == Some(0o600),
                    Check::RecordedDigest => std::str::from_utf8(bytes)
                        .is_ok_and(|value| value.trim().eq_ignore_ascii_case(&reference)),
                },
                SubmissionArtifactState::Missing | SubmissionArtifactState::Rejected => false,
            };
            let earned = if passed { criterion.points } else { 0 };
            result.maximum += criterion.points;
            result.score += earned;
            result.criteria.push(Evidence {
                path: match criterion.kind {
                    Check::PrivateFile => format!("{} (0600)", criterion.path),
                    _ => criterion.path.clone(),
                },
                kind: criterion.kind,
                earned,
                possible: criterion.points,
            });
        }
        Ok(result)
    }
}
pub struct Container {
    pub id: Uuid,
}

#[derive(Clone, Copy)]
enum FixtureTarget {
    Input,
    InitialWork,
    ReadinessMarker,
}

impl Container {
    fn name(&self) -> String {
        format!("matrix-lab-{}", self.id)
    }
    pub fn provision(s: &Scenario, id: Uuid, ttl: u32) -> Result<Self> {
        Ok(Self::provision_with_deadline(s, id, ttl)?.0)
    }

    fn provision_with_deadline(s: &Scenario, id: Uuid, ttl: u32) -> Result<(Self, u64)> {
        if !(5..=7200).contains(&ttl) {
            return Err("TTL must be 5 to 7200 seconds".into());
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let deadline = now + u64::from(ttl);
        let lab = Self::create(s, id, deadline, ttl)?;
        if let Err(error) = lab.initialize(s) {
            let _ = lab.destroy();
            return Err(error);
        }
        Ok((lab, deadline))
    }

    fn create(s: &Scenario, id: Uuid, deadline: u64, ttl: u32) -> Result<Self> {
        let lab = Self { id };
        let name = lab.name();
        let created = Command::new("docker")
            .args([
                "create",
                "--pull=never",
                "--rm",
                "--label",
                OWNER,
                "--label",
                &format!("learning.platform.scenario={}", s.fingerprint),
                "--label",
                &format!("learning.platform.attempt={id}"),
                "--label",
                &format!("learning.platform.expires_unix={deadline}"),
                "--name",
                &name,
                "--network",
                "none",
                "--read-only",
                "--user",
                FIXTURE_WRITER,
                "--cap-drop",
                "ALL",
                "--security-opt",
                "no-new-privileges",
                "--memory",
                "64m",
                "--memory-swap",
                "64m",
                "--cpus",
                "0.5",
                "--pids-limit",
                "32",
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
                IMAGE,
                "/bin/sleep",
                &ttl.to_string(),
            ])
            .output()?;
        if !created.status.success() {
            return Err(format!(
                "container creation failed: {}",
                String::from_utf8_lossy(&created.stderr)
            )
            .into());
        }
        Ok(lab)
    }
    /// Reconcile an interrupted create/start sequence before learner access is granted.
    pub fn ensure(s: &Scenario, id: Uuid, deadline: u64) -> Result<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let ttl = deadline.saturating_sub(now);
        if !(1..=7201).contains(&ttl) {
            return Err("runtime deadline outside allowed interval".into());
        }
        let lab = Self { id };
        if !lab.exists()? {
            let lab = Self::create(s, id, deadline, ttl as u32)?;
            // The durable attempt still owns a created runtime after a
            // provisioning error. Another worker may already be reconciling it.
            lab.initialize(s)?;
            return Ok(lab);
        }
        if lab.owned()? != s.fingerprint {
            return Err("runtime specification mismatch".into());
        }
        let metadata = Command::new("docker")
            .args(["inspect", "--type", "container", "--format",
                r#"{{index .Config.Labels "learning.platform.attempt"}} {{index .Config.Labels "learning.platform.expires_unix"}}"#,
                &lab.name()])
            .output()?;
        if !metadata.status.success()
            || String::from_utf8(metadata.stdout)?.trim() != format!("{id} {deadline}")
        {
            return Err("runtime identity or deadline mismatch".into());
        }
        lab.initialize(s)?;
        Ok(lab)
    }
    fn exists(&self) -> Result<bool> {
        let output = Command::new("docker")
            .args([
                "container",
                "ls",
                "-a",
                "--filter",
                &format!("name=^/{}$", self.name()),
                "--format",
                "{{.Names}}",
            ])
            .output()?;
        if !output.status.success() {
            return Err("container engine unavailable".into());
        }
        Ok(String::from_utf8(output.stdout)?
            .lines()
            .any(|name| name == self.name()))
    }
    pub fn cleanup(&self) -> Result<()> {
        if self.exists()? {
            self.destroy()?;
        }
        Ok(())
    }
    /// Freeze guest execution before collecting all criteria from the same state.
    pub fn seal(&self) -> Result<()> {
        self.owned()?;
        let output = Command::new("docker")
            .args(["inspect", "-f", "{{.State.Paused}}", &self.name()])
            .output()?;
        if !output.status.success() {
            return Err("runtime inspection failed".into());
        }
        if output.stdout == b"true\n" {
            return Ok(());
        }
        if !Command::new("docker")
            .args(["pause", &self.name()])
            .output()?
            .status
            .success()
        {
            return Err("could not seal submission".into());
        }
        Ok(())
    }
    fn initialize(&self, s: &Scenario) -> Result<()> {
        if !Command::new("docker")
            .args(["start", &self.name()])
            .output()?
            .status
            .success()
        {
            return Err("container start failed".into());
        }
        let variant = s
            .troubleshooting
            .as_ref()
            .map(|setup| setup.variant(self.id));
        let mut readiness = None;
        if let Some(variant) = variant {
            let identity = format!("{}/{}/{}", s.fingerprint, self.id, variant.id);
            let proof = format!("{:x}\n", Sha256::digest(identity.as_bytes()));
            if self.initial_work_ready(&proof)? {
                return Ok(());
            }
            self.create_initial_work_lock()?;
            readiness = Some((variant, proof));
        }
        let digest = s.reference();
        for (name, data) in s
            .files
            .iter()
            .map(|f| (&f.name, &f.text))
            .chain(std::iter::once((&s.reference_file, &digest)))
        {
            self.write_fixture(FixtureTarget::Input, name, data.as_bytes())?;
        }
        if let Some((variant, proof)) = readiness {
            for artifact in &variant.initial_work {
                self.write_fixture(
                    FixtureTarget::InitialWork,
                    &artifact.path,
                    &artifact.material(s),
                )?;
            }
            let initial = self.capture(s)?;
            for artifact in &initial.artifacts {
                let expected = variant
                    .initial_work
                    .iter()
                    .find(|planned| planned.path == artifact.path);
                match (&artifact.state, expected) {
                    (SubmissionArtifactState::Captured { bytes, .. }, Some(planned))
                        if *bytes == planned.material(s) => {}
                    (SubmissionArtifactState::Missing, None) => {}
                    _ if self.initial_work_ready(&proof)? => return Ok(()),
                    _ => return Err("troubleshooting initial state failed verification".into()),
                }
            }
            self.write_fixture(
                FixtureTarget::ReadinessMarker,
                INITIAL_WORK_READY,
                proof.as_bytes(),
            )?;
            if !self.initial_work_ready(&proof)? {
                return Err("troubleshooting initialization still incomplete".into());
            }
        }
        Ok(())
    }
    fn create_initial_work_lock(&self) -> Result<()> {
        // Open an existing inode without truncating or replacing it across retries.
        let status = Command::new("docker")
            .args([
                "exec",
                "--user",
                FIXTURE_WRITER,
                "-w",
                "/input",
                &self.name(),
                "/bin/sh",
                "-c",
                "umask 022; : >> \"$1\"",
                "readiness",
                INITIAL_WORK_LOCK,
            ])
            .status()?;
        if !status.success() {
            return Err("troubleshooting initialization lock unavailable".into());
        }
        Ok(())
    }
    fn initial_work_ready(&self, proof: &str) -> Result<bool> {
        let output = Command::new("docker")
            .args([
                "exec",
                "--user",
                FIXTURE_WRITER,
                "-w",
                "/input",
                &self.name(),
                "/bin/sh",
                "-c",
                "test -f \"$1\" || exit 3; exec cat -- \"$1\"",
                "readiness",
                INITIAL_WORK_READY,
            ])
            .output()?;
        match output.status.code() {
            Some(0) if output.stdout == proof.as_bytes() => Ok(true),
            Some(3) if output.stderr.is_empty() && output.stdout.is_empty() => Ok(false),
            _ => Err("troubleshooting initialization state unavailable".into()),
        }
    }
    fn write_fixture(&self, target: FixtureTarget, name: &str, data: &[u8]) -> Result<()> {
        let (directory, user, coordination) = match target {
            FixtureTarget::Input => ("/input", FIXTURE_WRITER, "input"),
            FixtureTarget::InitialWork => ("/work", STUDENT, "initial-work"),
            FixtureTarget::ReadinessMarker => ("/input", FIXTURE_WRITER, "readiness"),
        };
        // Work writes and readiness publication share a protected lock inside
        // the guest. A delayed exec rechecks readiness before moving a file.
        // The scratch hash also rules out publication of a truncated stream.
        let script = r#"set -eu
            scratch=$(mktemp .matrix-fixture.XXXXXX)
            trap 'rm -f -- "$scratch"' EXIT
            cat > "$scratch"
            actual=$(sha256sum "$scratch")
            test "${actual%% *}" = "$3"
            if [ "$2" != input ]; then
                exec 9<"/input/$4"
                flock -xn 9
                if test -f "/input/$5"; then exit 0; fi
            fi
            chmod 0644 "$scratch"
            mv -fT -- "$scratch" "$1""#;
        let digest = format!("{:x}", Sha256::digest(data));
        let mut child = Command::new("docker")
            .args([
                "exec",
                "-i",
                "--user",
                user,
                "-w",
                directory,
                &self.name(),
                "/bin/sh",
                "-c",
                script,
                "fixture",
                name,
                coordination,
                &digest,
                INITIAL_WORK_LOCK,
                INITIAL_WORK_READY,
            ])
            .stdin(Stdio::piped())
            .spawn()?;
        let write = child.stdin.take().unwrap().write_all(data);
        let status = child.wait()?;
        write?;
        if !status.success() {
            return Err("fixture initialization failed".into());
        }
        Ok(())
    }
    fn owned(&self) -> Result<String> {
        let out=Command::new("docker").args(["inspect","--type","container","-f",r#"{{index .Config.Labels "learning.platform.provider"}} {{index .Config.Labels "learning.platform.scenario"}}"#,&self.name()]).output()?;
        let text = String::from_utf8(out.stdout)?;
        Ok(text
            .trim()
            .strip_prefix("container-v1 ")
            .filter(|_| out.status.success())
            .ok_or("unknown or expired lab")?
            .to_owned())
    }
    pub fn terminal(&self, interactive: bool) -> Result<()> {
        self.owned()?;
        let status = Command::new("docker")
            .args([
                "exec",
                if interactive { "-it" } else { "-i" },
                "--user",
                STUDENT,
                "-w",
                "/work",
                &self.name(),
                "/bin/sh",
            ])
            .status()?;
        if !status.success() {
            return Err("terminal exited unsuccessfully".into());
        }
        Ok(())
    }
    fn artifact(
        &self,
        name: &str,
        remaining: u64,
        capture_mode: bool,
    ) -> Result<SubmissionArtifactState> {
        // Stream the Docker archive without extracting learner-owned paths on the host.
        let mut child = Command::new("docker")
            .args(["cp", &format!("{}:/work/{name}", self.name()), "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut bytes = Vec::new();
        let size = child
            .stdout
            .take()
            .unwrap()
            .take(remaining + 65537)
            .read_to_end(&mut bytes)?;
        if size as u64 > remaining + 65536 {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(SubmissionArtifactState::Rejected);
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            let msg = String::from_utf8_lossy(&out.stderr);
            if msg.contains("Could not find the file") || msg.contains("no such file or directory")
            {
                return Ok(SubmissionArtifactState::Missing);
            }
            return Err("artifact inspection unavailable".into());
        }
        let mut archive = tar::Archive::new(bytes.as_slice());
        let mut entries = archive.entries()?;
        let Some(first) = entries.next() else {
            return Ok(SubmissionArtifactState::Rejected);
        };
        let (content, mode) = {
            let mut entry = first?;
            if !entry.header().entry_type().is_file()
                || entry.size() > remaining
                || entry.path()?.as_ref() != std::path::Path::new(name)
            {
                return Ok(SubmissionArtifactState::Rejected);
            }
            let mut content = Vec::new();
            entry.read_to_end(&mut content)?;
            let mode = if capture_mode {
                Some(entry.header().mode()? & 0o7777)
            } else {
                None
            };
            (content, mode)
        };
        if entries.next().is_some() {
            return Ok(SubmissionArtifactState::Rejected);
        }
        Ok(SubmissionArtifactState::Captured {
            sha256: format!("{:x}", Sha256::digest(&content)),
            bytes: content,
            mode,
        })
    }
    /// Capture each declared criterion path once, up to the aggregate evidence limit.
    /// Call [`Container::seal`] first when the snapshot must be atomic.
    pub fn capture(&self, s: &Scenario) -> Result<SubmissionEvidence> {
        if self.owned()? != s.fingerprint {
            return Err("scenario revision mismatch".into());
        }
        let mut total = 0_u64;
        let mut artifacts = Vec::new();
        for path in s.criterion_paths() {
            let capture_mode = s
                .criteria
                .iter()
                .any(|criterion| criterion.path == path && criterion.kind == Check::PrivateFile);
            let state = self.artifact(path, LAB_BYTES - total, capture_mode)?;
            if let SubmissionArtifactState::Captured { bytes, .. } = &state {
                total += bytes.len() as u64;
            }
            artifacts.push(SubmissionArtifact {
                path: path.to_owned(),
                state,
            });
        }
        Ok(SubmissionEvidence {
            format: SUBMISSION_FORMAT.to_owned(),
            scenario: s.id.clone(),
            version: s.version,
            fingerprint: s.fingerprint.clone(),
            artifacts,
        })
    }
    pub fn assess(&self, s: &Scenario) -> Result<Assessment> {
        s.evaluate(&self.capture(s)?)
    }
    pub fn destroy(&self) -> Result<()> {
        self.owned()?;
        if !Command::new("docker")
            .args(["rm", "-f", "-v", &self.name()])
            .output()?
            .status
            .success()
        {
            return Err("container removal failed".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned image and a local Linux-container Docker engine"]
    fn real_engine_recovers_seed_and_blocks_a_late_initialization_write() {
        use std::io::{BufRead, BufReader};

        let scenario = Scenario::load(include_str!(
            "../../../content/programs/cncf/cks/labs/staging-integrity-troubleshooting.json"
        ))
        .unwrap();
        let id = Uuid::from_u128(Uuid::new_v4().as_u128() & !1);
        let deadline = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 90;
        struct Cleanup(Container);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = self.0.cleanup();
            }
        }
        let lab = Cleanup(Container::ensure(&scenario, id, deadline).unwrap());
        let exec = |user, program: &str, args: &[&str]| {
            assert!(
                Command::new("docker")
                    .args(["exec", "--user", user, "-w", "/", &lab.0.name(), program])
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        assert_eq!(lab.0.assess(&scenario).unwrap().score, 30);
        // Recreate the checkpoint where a worker wrote one file and exited
        // before publishing readiness. The trusted fixture owns this runtime.
        exec(
            FIXTURE_WRITER,
            "/bin/rm",
            &["/input/.matrix-initial-work-ready"],
        );
        exec(STUDENT, "/bin/rm", &["/work/checksum"]);
        assert_eq!(lab.0.assess(&scenario).unwrap().score, 0);

        let mut holder = Command::new("docker")
            .args([
                "exec",
                "-i",
                "--user",
                FIXTURE_WRITER,
                "-w",
                "/input",
                &lab.0.name(),
                "/bin/sh",
                "-ec",
                "exec 9<\"$1\"; flock -xn 9; printf 'locked\\n'; cat >/dev/null",
                "fixture",
                INITIAL_WORK_LOCK,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut reply = String::new();
        BufReader::new(holder.stdout.take().unwrap())
            .read_line(&mut reply)
            .unwrap();
        assert_eq!(reply, "locked\n");
        assert!(Container::ensure(&scenario, id, deadline).is_err());
        assert!(lab.0.exists().unwrap());
        drop(holder.stdin.take());
        assert!(holder.wait().unwrap().success());
        Container::ensure(&scenario, id, deadline).unwrap();
        assert_eq!(lab.0.assess(&scenario).unwrap().score, 30);

        exec(STUDENT, "/bin/cp", &["/input/candidate-b", "/work/release"]);
        assert_eq!(lab.0.assess(&scenario).unwrap().score, 100);
        let variant = scenario.troubleshooting.as_ref().unwrap().variant(id);
        let stale_release = &variant.initial_work[0];
        // Simulate an initializer that passed the initial readiness check but
        // reached its write after another initializer published the marker.
        lab.0
            .write_fixture(
                FixtureTarget::InitialWork,
                &stale_release.path,
                &stale_release.material(&scenario),
            )
            .unwrap();
        Container::ensure(&scenario, id, deadline).unwrap();
        assert_eq!(lab.0.assess(&scenario).unwrap().score, 100);
    }

    fn scenario() -> Scenario {
        Scenario::load(
            r#"{
                "id":"integrity",
                "version":1,
                "objective":"verify",
                "title":"Verify",
                "instructions":"Verify files",
                "source":"https://example.test/",
                "files":[{"name":"approved","text":"approved\n"}],
                "reference_from":"approved",
                "reference_file":"reference.sha256",
                "criteria":[
                    {"path":"release","kind":"matching_bytes","points":70},
                    {"path":"checksum","kind":"recorded_digest","points":30}
                ]
            }"#,
        )
        .unwrap()
    }

    fn captured(path: &str, bytes: &[u8]) -> SubmissionArtifact {
        SubmissionArtifact {
            path: path.to_owned(),
            state: SubmissionArtifactState::Captured {
                sha256: format!("{:x}", Sha256::digest(bytes)),
                bytes: bytes.to_vec(),
                mode: None,
            },
        }
    }

    fn evidence(s: &Scenario) -> SubmissionEvidence {
        SubmissionEvidence {
            format: SUBMISSION_FORMAT.to_owned(),
            scenario: s.id.clone(),
            version: s.version,
            fingerprint: s.fingerprint.clone(),
            artifacts: vec![
                captured("release", b"approved\n"),
                captured("checksum", s.reference().as_bytes()),
            ],
        }
    }

    #[test]
    fn serialized_capture_replays_into_a_pure_assessment() {
        let s = scenario();
        let encoded = serde_json::to_string(&evidence(&s)).unwrap();
        let replay: SubmissionEvidence = serde_json::from_str(&encoded).unwrap();

        let result = s.evaluate(&replay).unwrap();

        assert_eq!(result.score, 100);
        assert_eq!(result.maximum, 100);
        assert_eq!(result.criteria.len(), 2);
    }

    #[test]
    fn missing_and_rejected_artifacts_are_explicit_failed_criteria() {
        let s = scenario();
        let mut submission = evidence(&s);
        submission.artifacts[0].state = SubmissionArtifactState::Missing;
        submission.artifacts[1].state = SubmissionArtifactState::Rejected;

        let result = s.evaluate(&submission).unwrap();

        assert_eq!(result.score, 0);
        assert_eq!(
            result
                .criteria
                .iter()
                .map(|item| item.earned)
                .collect::<Vec<_>>(),
            vec![0, 0]
        );
    }

    #[test]
    fn replay_rejects_tampering_wrong_provenance_and_wrong_paths() {
        let s = scenario();
        let mut tampered = evidence(&s);
        let SubmissionArtifactState::Captured { bytes, .. } = &mut tampered.artifacts[0].state
        else {
            unreachable!()
        };
        bytes.push(b'!');
        assert!(s.evaluate(&tampered).is_err());

        let mut wrong_scenario = evidence(&s);
        wrong_scenario.fingerprint = "0".repeat(64);
        assert!(s.evaluate(&wrong_scenario).is_err());

        let mut wrong_paths = evidence(&s);
        wrong_paths.artifacts[1].path = "release".to_owned();
        assert!(s.evaluate(&wrong_paths).is_err());
    }

    #[test]
    fn replay_rejects_evidence_over_the_aggregate_byte_limit() {
        let s = scenario();
        let mut submission = evidence(&s);
        submission.artifacts[0] = captured("release", &vec![0; LAB_BYTES as usize + 1]);

        assert!(s.evaluate(&submission).is_err());
    }
}

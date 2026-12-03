use std::{
    collections::HashSet,
    error::Error,
    ffi::OsStr,
    io::{self, Read},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const OWNER: &str = "label=learning.platform.provider=container-v1";
const KUBECTL_OWNER: &str = "label=learning.platform.provider=kubernetes-task-v1";
/// Each runtime profile with the name prefix its owner gives a container.
/// Kubernetes task clusters themselves are removed by the lab worker, which
/// retries until the cluster and its network are gone (ADR 0018).
const PROFILES: [(&str, &str); 2] = [(OWNER, "matrix-lab-"), (KUBECTL_OWNER, "matrix-kterm-")];
const LIST_FORMAT: &str = r#"{{.ID}}\t{{.Names}}\t{{.Label "learning.platform.attempt"}}\t{{.Label "learning.platform.expires_unix"}}"#;
const DOCKER_ID_BYTES: usize = 64;
const MIN_SANE_EPOCH: u64 = 1_577_836_800;
const MAX_SANE_EPOCH: u64 = 4_102_444_800;
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);
const COMMAND_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

struct Candidate {
    id: String,
}

struct CommandResult {
    success: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn list_args(owner: &str) -> [&str; 7] {
    [
        "ps",
        "-a",
        "--no-trunc",
        "--filter",
        owner,
        "--format",
        LIST_FORMAT,
    ]
}

fn remove_args(id: &str) -> [&str; 3] {
    ["rm", "-fv", id]
}

fn lowercase_hex(value: &str) -> bool {
    value.len() == DOCKER_ID_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn candidate(line: &str, now: u64, prefix: &str) -> Option<Candidate> {
    let mut fields = line.split('\t');
    let (id, name, attempt, expires) = (
        fields.next()?,
        fields.next()?,
        fields.next()?,
        fields.next()?,
    );
    if fields.next().is_some() || !lowercase_hex(id) {
        return None;
    }
    let parsed = Uuid::parse_str(attempt).ok()?;
    if parsed.hyphenated().to_string() != attempt || name != format!("{prefix}{attempt}") {
        return None;
    }
    if expires.is_empty() || !expires.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let expiry = expires.parse::<u64>().ok()?;
    if expiry.to_string() != expires
        || !(MIN_SANE_EPOCH..=MAX_SANE_EPOCH).contains(&expiry)
        || expiry > now
    {
        return None;
    }
    Some(Candidate { id: id.to_owned() })
}

fn read_pipe(mut pipe: impl Read) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    let mut overflow = false;
    loop {
        let read = pipe.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        if !overflow && bytes.len() + read <= COMMAND_OUTPUT_BYTES {
            bytes.extend_from_slice(&chunk[..read]);
        } else {
            overflow = true;
        }
    }
    if overflow {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "docker command output too large",
        ))
    } else {
        Ok(bytes)
    }
}

fn docker(args: &[&str]) -> Result<CommandResult> {
    let mut child = Command::new("docker")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or("could not capture docker stdout")?;
    let stderr = child
        .stderr
        .take()
        .ok_or("could not capture docker stderr")?;
    let stdout_reader = thread::spawn(move || read_pipe(stdout));
    let stderr_reader = thread::spawn(move || read_pipe(stderr));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() >= COMMAND_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_reader.join();
            let _ = stderr_reader.join();
            return Err("docker command timed out".into());
        }
        thread::sleep(Duration::from_millis(20));
    };
    let stdout = stdout_reader
        .join()
        .map_err(|_| "docker stdout reader panicked")??;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "docker stderr reader panicked")??;
    Ok(CommandResult {
        success: status.success(),
        stdout,
        stderr,
    })
}

fn concurrent_absence(stderr: &[u8]) -> bool {
    const MESSAGE: &[u8] = b"No such container:";
    stderr
        .windows(MESSAGE.len())
        .any(|window| window == MESSAGE)
}

fn reap_listing(
    listing: &str,
    now: u64,
    prefix: &str,
    mut remove: impl FnMut(&str) -> Result<CommandResult>,
) -> Result<()> {
    let mut removed = HashSet::new();
    let mut failures = 0_u32;
    for target in listing
        .lines()
        .filter_map(|line| candidate(line, now, prefix))
    {
        if !removed.insert(target.id.clone()) {
            continue;
        }
        match remove(&target.id) {
            Ok(result) if result.success || concurrent_absence(&result.stderr) => {}
            Ok(result) => {
                failures += 1;
                eprintln!(
                    "could not remove lab container {}: {}",
                    target.id,
                    String::from_utf8_lossy(&result.stderr).trim()
                );
            }
            Err(error) => {
                failures += 1;
                eprintln!("could not remove lab container {}: {error}", target.id);
            }
        }
    }
    if failures != 0 {
        return Err(format!("failed to remove {failures} expired lab container(s)").into());
    }
    Ok(())
}

fn run_once() -> Result<()> {
    for (owner, prefix) in PROFILES {
        let listed = docker(&list_args(owner))?;
        if !listed.success {
            return Err(format!(
                "docker listing failed: {}",
                String::from_utf8_lossy(&listed.stderr).trim()
            )
            .into());
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let listing = String::from_utf8(listed.stdout)?;
        reap_listing(&listing, now, prefix, |id| docker(&remove_args(id)))?;
    }
    Ok(())
}

fn main() {
    let mut args = std::env::args_os();
    let _program = args.next();
    if args.next().as_deref() != Some(OsStr::new("--once")) || args.next().is_some() {
        eprintln!("usage: lab-reaper --once");
        std::process::exit(2);
    }
    if let Err(error) = run_once() {
        eprintln!("lab reaper failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const ATTEMPT: &str = "123e4567-e89b-12d3-a456-426614174000";

    fn record(id: &str, name: &str, attempt: &str, expires: &str) -> String {
        format!("{id}\t{name}\t{attempt}\t{expires}")
    }

    #[test]
    fn accepts_only_due_container_with_matching_identity() {
        let line = record(ID, &format!("matrix-lab-{ATTEMPT}"), ATTEMPT, "1893455999");

        assert_eq!(
            candidate(&line, 1_893_456_000, "matrix-lab-").unwrap().id,
            ID
        );
        assert!(candidate(&line, 1_893_455_998, "matrix-lab-").is_none());
    }

    #[test]
    fn kubectl_terminals_are_reaped_only_under_their_own_prefix() {
        let line = record(
            ID,
            &format!("matrix-kterm-{ATTEMPT}"),
            ATTEMPT,
            "1893455999",
        );
        assert!(candidate(&line, 1_893_456_000, "matrix-kterm-").is_some());
        assert!(candidate(&line, 1_893_456_000, "matrix-lab-").is_none());
        assert_eq!(list_args(KUBECTL_OWNER)[4], KUBECTL_OWNER);
    }

    #[test]
    fn rejects_malformed_or_inconsistent_deletion_targets() {
        let valid_name = format!("matrix-lab-{ATTEMPT}");
        let cases = [
            record("abc", &valid_name, ATTEMPT, "1893455999"),
            record(&ID.to_uppercase(), &valid_name, ATTEMPT, "1893455999"),
            record(ID, "matrix-lab-other", ATTEMPT, "1893455999"),
            record(ID, &valid_name, &ATTEMPT.to_uppercase(), "1893455999"),
            record(ID, &valid_name, ATTEMPT, "120"),
            record(ID, &valid_name, ATTEMPT, "+1893455999"),
            record(ID, &valid_name, ATTEMPT, "01893455999"),
            record(ID, &valid_name, ATTEMPT, "999999999999"),
            format!("{}\textra", record(ID, &valid_name, ATTEMPT, "1893455999")),
        ];

        for line in cases {
            assert!(
                candidate(&line, 1_893_456_000, "matrix-lab-").is_none(),
                "accepted {line}"
            );
        }
    }

    #[test]
    fn docker_commands_scope_listing_and_delete_by_immutable_id() {
        assert_eq!(
            list_args(OWNER),
            [
                "ps",
                "-a",
                "--no-trunc",
                "--filter",
                "label=learning.platform.provider=container-v1",
                "--format",
                LIST_FORMAT,
            ]
        );
        assert_eq!(remove_args(ID), ["rm", "-fv", ID]);
    }

    #[test]
    fn concurrent_absence_is_the_only_ignored_remove_error() {
        assert!(concurrent_absence(
            b"Error response from daemon: No such container: deadbeef\n"
        ));
        assert!(!concurrent_absence(b"permission denied\n"));
    }

    #[test]
    fn removal_failure_does_not_prevent_later_candidates() {
        const SECOND_ID: &str = "1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        const SECOND_ATTEMPT: &str = "223e4567-e89b-12d3-a456-426614174000";
        let listing = [
            record(ID, &format!("matrix-lab-{ATTEMPT}"), ATTEMPT, "1893455999"),
            record(
                SECOND_ID,
                &format!("matrix-lab-{SECOND_ATTEMPT}"),
                SECOND_ATTEMPT,
                "1893455999",
            ),
        ]
        .join("\n");
        let mut attempted = Vec::new();

        let result = reap_listing(&listing, 1_893_456_000, "matrix-lab-", |id| {
            attempted.push(id.to_owned());
            if id == ID {
                Err("simulated docker timeout".into())
            } else {
                Ok(CommandResult {
                    success: true,
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            }
        });

        assert!(result.is_err());
        assert_eq!(attempted, [ID, SECOND_ID]);
    }
}

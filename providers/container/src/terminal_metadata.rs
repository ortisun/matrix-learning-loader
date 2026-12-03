use super::{Container, IMAGE, OWNER, Result, Scenario};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use uuid::Uuid;

const INSPECT_FORMAT: &str = "{{json .}}";
const INSPECT_TIMEOUT: Duration = Duration::from_secs(10);
const INSPECT_OUTPUT_BYTES: usize = 1024 * 1024;
const MEMORY_BYTES: u64 = 64 * 1024 * 1024;
const SHM_BYTES: u64 = 1024 * 1024;
const NANO_CPUS: u64 = 500_000_000;
const PIDS_LIMIT: u64 = 32;
const NOFILE_LIMIT: u64 = 128;
const WORK_TMPFS_OPTIONS: &str = "size=8m,noexec,nosuid,nodev,mode=0700,uid=10001,gid=10001";
const INPUT_TMPFS_OPTIONS: &str = "rw,noexec,nosuid,nodev,size=4m,mode=0755,uid=65534,gid=65534";

/// The two runtime postures a terminal may attach to: the network-less
/// container laboratory and the kubectl terminal of a Kubernetes task, which
/// joins only its attempt's kind network (ADR 0018).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Profile {
    Container,
    KubernetesTask,
}

pub const KUBECTL_IMAGE: &str = "matrix-kubectl:1.37.0";
pub(crate) const KUBECTL_OWNER: &str = "learning.platform.provider=kubernetes-task-v1";
const KUBECTL_MEMORY_BYTES: u64 = 256 * 1024 * 1024;
const KUBECTL_PIDS_LIMIT: u64 = 64;

impl Profile {
    fn from_provider(value: &str) -> Option<Self> {
        match value {
            "container-v1" => Some(Self::Container),
            "kubernetes-task-v1" => Some(Self::KubernetesTask),
            _ => None,
        }
    }

    fn owner(self) -> &'static str {
        match self {
            Self::Container => OWNER,
            Self::KubernetesTask => KUBECTL_OWNER,
        }
    }

    fn name(self, attempt: Uuid) -> String {
        match self {
            Self::Container => format!("/matrix-lab-{attempt}"),
            Self::KubernetesTask => format!("/matrix-kterm-{attempt}"),
        }
    }

    fn image(self) -> &'static str {
        match self {
            Self::Container => IMAGE,
            Self::KubernetesTask => KUBECTL_IMAGE,
        }
    }

    pub(crate) fn network(self, attempt: Uuid) -> String {
        match self {
            Self::Container => "none".to_owned(),
            Self::KubernetesTask => format!("matrix-kt-{}", attempt.simple()),
        }
    }

    fn memory(self) -> u64 {
        match self {
            Self::Container => MEMORY_BYTES,
            Self::KubernetesTask => KUBECTL_MEMORY_BYTES,
        }
    }

    fn pids(self) -> u64 {
        match self {
            Self::Container => PIDS_LIMIT,
            Self::KubernetesTask => KUBECTL_PIDS_LIMIT,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedTerminalRuntime {
    pub attempt_id: Uuid,
    pub container_id: String,
    pub scenario_fingerprint: String,
    pub deadline_unix: u64,
}

#[derive(Deserialize)]
struct Inspect {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Config")]
    config: InspectConfig,
    #[serde(rename = "State")]
    state: InspectState,
    #[serde(rename = "HostConfig")]
    host: InspectHostConfig,
    #[serde(rename = "Mounts")]
    mounts: Vec<RuntimeMount>,
    #[serde(rename = "NetworkSettings")]
    network: NetworkSettings,
}

#[derive(Deserialize)]
struct InspectConfig {
    #[serde(rename = "Image")]
    image: String,
    #[serde(rename = "User")]
    user: String,
    #[serde(rename = "Labels")]
    labels: BTreeMap<String, String>,
    #[serde(rename = "WorkingDir")]
    working_dir: String,
    #[serde(rename = "Cmd")]
    command: Vec<String>,
    #[serde(rename = "Entrypoint")]
    entrypoint: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct InspectState {
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "Running")]
    running: bool,
    #[serde(rename = "Paused")]
    paused: bool,
    #[serde(rename = "Restarting")]
    restarting: bool,
    #[serde(rename = "Dead")]
    dead: bool,
    #[serde(rename = "Pid")]
    pid: u64,
}

#[derive(Deserialize)]
struct InspectHostConfig {
    #[serde(rename = "NetworkMode")]
    network_mode: String,
    #[serde(rename = "PidMode")]
    pid_mode: String,
    #[serde(rename = "IpcMode")]
    ipc_mode: String,
    #[serde(rename = "UTSMode")]
    uts_mode: String,
    #[serde(rename = "UsernsMode")]
    userns_mode: String,
    #[serde(rename = "CgroupnsMode")]
    cgroupns_mode: String,
    #[serde(rename = "ReadonlyRootfs")]
    readonly_rootfs: bool,
    #[serde(rename = "Privileged")]
    privileged: bool,
    #[serde(rename = "CapAdd")]
    cap_add: Option<Vec<String>>,
    #[serde(rename = "CapDrop")]
    cap_drop: Option<Vec<String>>,
    #[serde(rename = "SecurityOpt")]
    security_options: Option<Vec<String>>,
    #[serde(rename = "Memory")]
    memory: u64,
    #[serde(rename = "MemorySwap")]
    memory_swap: u64,
    #[serde(rename = "NanoCpus")]
    nano_cpus: u64,
    #[serde(rename = "PidsLimit")]
    pids_limit: Option<u64>,
    #[serde(rename = "Ulimits")]
    ulimits: Option<Vec<Ulimit>>,
    #[serde(rename = "ShmSize")]
    shm_size: u64,
    #[serde(rename = "LogConfig")]
    log_config: LogConfig,
    #[serde(rename = "Tmpfs")]
    tmpfs: Option<BTreeMap<String, String>>,
    #[serde(rename = "Mounts")]
    mounts: Option<Vec<MountDeclaration>>,
    #[serde(rename = "Binds")]
    binds: Option<Vec<String>>,
    #[serde(rename = "Devices")]
    devices: Vec<serde_json::Value>,
    #[serde(rename = "DeviceCgroupRules")]
    device_cgroup_rules: Option<Vec<String>>,
    #[serde(rename = "DeviceRequests")]
    device_requests: Option<Vec<serde_json::Value>>,
}

#[derive(Deserialize, PartialEq, Eq)]
struct Ulimit {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Hard")]
    hard: u64,
    #[serde(rename = "Soft")]
    soft: u64,
}

#[derive(Deserialize)]
struct LogConfig {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(rename = "Config")]
    options: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct MountDeclaration {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(rename = "Source")]
    source: Option<String>,
    #[serde(rename = "Target")]
    target: String,
    #[serde(rename = "ReadOnly")]
    read_only: Option<bool>,
    #[serde(rename = "VolumeOptions")]
    volume_options: Option<VolumeOptions>,
}

#[derive(Deserialize)]
struct VolumeOptions {
    #[serde(rename = "NoCopy")]
    no_copy: bool,
    #[serde(rename = "DriverConfig")]
    driver: Option<DriverConfig>,
}

#[derive(Deserialize)]
struct DriverConfig {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Options")]
    options: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct RuntimeMount {
    #[serde(rename = "Type")]
    kind: String,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Source")]
    source: String,
    #[serde(rename = "Destination")]
    destination: String,
    #[serde(rename = "Driver")]
    driver: String,
    #[serde(rename = "Mode")]
    mode: String,
    #[serde(rename = "RW")]
    read_write: bool,
    #[serde(rename = "Propagation")]
    propagation: String,
}

#[derive(Deserialize)]
struct NetworkSettings {
    #[serde(rename = "Networks")]
    networks: BTreeMap<String, serde_json::Value>,
}

fn inspect_args(name: &str) -> [&str; 6] {
    [
        "inspect",
        "--type",
        "container",
        "--format",
        INSPECT_FORMAT,
        name,
    ]
}

fn bounded_read(mut pipe: impl Read) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut chunk = [0_u8; 8192];
    let mut overflow = false;
    loop {
        let read = pipe.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        if !overflow && output.len() + read <= INSPECT_OUTPUT_BYTES {
            output.extend_from_slice(&chunk[..read]);
        } else {
            overflow = true;
        }
    }
    if overflow {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime inspection output too large",
        ))
    } else {
        Ok(output)
    }
}

pub(crate) fn inspect_container(name: &str) -> Result<Vec<u8>> {
    let mut child = Command::new("docker")
        .args(inspect_args(name))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "container engine unavailable")?;
    let stdout = child
        .stdout
        .take()
        .ok_or("could not capture runtime inspection")?;
    let stderr = child
        .stderr
        .take()
        .ok_or("could not capture runtime inspection")?;
    let stdout_reader = thread::spawn(move || bounded_read(stdout));
    let stderr_reader = thread::spawn(move || bounded_read(stderr));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < INSPECT_TIMEOUT => {
                thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err("runtime inspection timed out".into());
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err("runtime inspection failed".into());
            }
        }
    };
    let stdout = stdout_reader
        .join()
        .map_err(|_| "runtime inspection reader failed")??;
    let _stderr = stderr_reader
        .join()
        .map_err(|_| "runtime inspection reader failed")??;
    if !status.success() {
        return Err("runtime inspection failed".into());
    }
    Ok(stdout)
}

pub(crate) fn lowercase_hex(value: &str, bytes: usize) -> bool {
    value.len() == bytes
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn exact_labels(
    labels: &BTreeMap<String, String>,
    profile: Profile,
    attempt: Uuid,
    fingerprint: &str,
    deadline: u64,
) -> bool {
    let Some((owner_key, owner_value)) = profile.owner().split_once('=') else {
        return false;
    };
    labels.len() == 4
        && labels
            .get(owner_key)
            .is_some_and(|value| value == owner_value)
        && labels
            .get("learning.platform.attempt")
            .is_some_and(|value| value == &attempt.to_string())
        && labels
            .get("learning.platform.scenario")
            .is_some_and(|value| value == fingerprint)
        && labels
            .get("learning.platform.expires_unix")
            .is_some_and(|value| value == &deadline.to_string())
}

fn valid_command(config: &InspectConfig) -> bool {
    config.entrypoint.as_ref().is_none_or(Vec::is_empty)
        && config.command.len() == 2
        && config.command[0] == "/bin/sleep"
        && config.command[1].parse::<u32>().is_ok_and(|seconds| {
            seconds.to_string() == config.command[1] && (1..=7201).contains(&seconds)
        })
}

fn valid_host_config(host: &InspectHostConfig, profile: Profile, network: &str) -> bool {
    let expected_tmpfs = BTreeMap::from([("/input".to_owned(), INPUT_TMPFS_OPTIONS.to_owned())]);
    let expected_driver_options = BTreeMap::from([
        ("device".to_owned(), "tmpfs".to_owned()),
        ("o".to_owned(), WORK_TMPFS_OPTIONS.to_owned()),
        ("type".to_owned(), "tmpfs".to_owned()),
    ]);
    let mount = host
        .mounts
        .as_deref()
        .filter(|mounts| mounts.len() == 1)
        .and_then(|mounts| mounts.first());
    let valid_mount = mount.is_some_and(|mount| {
        mount.kind == "volume"
            && mount.source.as_deref().is_none_or(str::is_empty)
            && mount.target == "/work"
            && !mount.read_only.unwrap_or(false)
            && mount.volume_options.as_ref().is_some_and(|volume| {
                volume.no_copy
                    && volume.driver.as_ref().is_some_and(|driver| {
                        driver.name == "local" && driver.options == expected_driver_options
                    })
            })
    });
    host.network_mode == network
        && host.pid_mode.is_empty()
        && host.ipc_mode == "private"
        && host.uts_mode.is_empty()
        && host.userns_mode.is_empty()
        && host.cgroupns_mode == "private"
        && host.readonly_rootfs
        && !host.privileged
        && host.cap_add.as_ref().is_none_or(Vec::is_empty)
        && host
            .cap_drop
            .as_deref()
            .is_some_and(|values| values.len() == 1 && values[0] == "ALL")
        && host
            .security_options
            .as_deref()
            .is_some_and(|values| values.len() == 1 && values[0] == "no-new-privileges")
        && host.memory == profile.memory()
        && host.memory_swap == profile.memory()
        && host.nano_cpus == NANO_CPUS
        && host.pids_limit == Some(profile.pids())
        && host.ulimits.as_deref()
            == Some(
                [Ulimit {
                    name: "nofile".to_owned(),
                    hard: NOFILE_LIMIT,
                    soft: NOFILE_LIMIT,
                }]
                .as_slice(),
            )
        && host.shm_size == SHM_BYTES
        && host.log_config.kind == "none"
        && host.log_config.options.is_empty()
        && host.tmpfs.as_ref() == Some(&expected_tmpfs)
        && valid_mount
        && host.binds.as_ref().is_none_or(Vec::is_empty)
        && host.devices.is_empty()
        && host.device_cgroup_rules.as_ref().is_none_or(Vec::is_empty)
        && host.device_requests.as_ref().is_none_or(Vec::is_empty)
}

fn valid_runtime_mounts(mounts: &[RuntimeMount]) -> bool {
    mounts.len() == 1
        && mounts.first().is_some_and(|mount| {
            mount.kind == "volume"
                && lowercase_hex(&mount.name, 64)
                && !mount.source.is_empty()
                && mount.destination == "/work"
                && mount.driver == "local"
                && mount.mode == "z"
                && mount.read_write
                && mount.propagation.is_empty()
        })
}

fn verify_inspection(
    json: &[u8],
    attempt: Uuid,
    fingerprint: &str,
    deadline: u64,
) -> Result<VerifiedTerminalRuntime> {
    verify_profile(json, Profile::Container, attempt, fingerprint, deadline)
}

pub(crate) fn verify_profile(
    json: &[u8],
    profile: Profile,
    attempt: Uuid,
    fingerprint: &str,
    deadline: u64,
) -> Result<VerifiedTerminalRuntime> {
    let inspect: Inspect =
        serde_json::from_slice(json).map_err(|_| "invalid runtime inspection response")?;
    verify_decoded(inspect, profile, attempt, fingerprint, deadline)
}

fn verify_decoded(
    inspect: Inspect,
    profile: Profile,
    attempt: Uuid,
    fingerprint: &str,
    deadline: u64,
) -> Result<VerifiedTerminalRuntime> {
    let network = profile.network(attempt);
    if !lowercase_hex(&inspect.id, 64)
        || inspect.name != profile.name(attempt)
        || inspect.config.image != profile.image()
        || inspect.config.user != "65534:65534"
        || inspect.config.working_dir != "/work"
        || !exact_labels(
            &inspect.config.labels,
            profile,
            attempt,
            fingerprint,
            deadline,
        )
        || !valid_command(&inspect.config)
        || inspect.state.status != "running"
        || !inspect.state.running
        || inspect.state.paused
        || inspect.state.restarting
        || inspect.state.dead
        || inspect.state.pid == 0
        || !valid_host_config(&inspect.host, profile, &network)
        || !valid_runtime_mounts(&inspect.mounts)
        || inspect.network.networks.len() != 1
        || !inspect.network.networks.contains_key(&network)
    {
        return Err("runtime configuration mismatch".into());
    }
    Ok(VerifiedTerminalRuntime {
        attempt_id: attempt,
        container_id: inspect.id,
        scenario_fingerprint: fingerprint.to_owned(),
        deadline_unix: deadline,
    })
}

/// The caller has already authorized the registered immutable Docker ID. The
/// database binds its canonical scenario digest to that registration; here we
/// recheck the same complete runtime posture and never resolve a mutable name.
pub(crate) fn verify_attachment(
    json: &[u8],
    attempt: Uuid,
    container_id: &str,
    now_unix: u64,
) -> Result<VerifiedTerminalRuntime> {
    let inspect: Inspect =
        serde_json::from_slice(json).map_err(|_| "invalid runtime inspection response")?;
    let profile = inspect
        .config
        .labels
        .get("learning.platform.provider")
        .and_then(|value| Profile::from_provider(value))
        .ok_or("unknown runtime profile")?;
    let fingerprint = inspect
        .config
        .labels
        .get("learning.platform.scenario")
        .filter(|value| lowercase_hex(value, 64))
        .ok_or("invalid scenario fingerprint")?
        .clone();
    let deadline = inspect
        .config
        .labels
        .get("learning.platform.expires_unix")
        .and_then(|value| value.parse::<u64>().ok())
        .ok_or("invalid runtime deadline")?;
    if inspect.id != container_id
        || !deadline
            .checked_sub(now_unix)
            .is_some_and(|remaining| (1..=7201).contains(&remaining))
    {
        return Err("runtime identity or deadline mismatch".into());
    }
    verify_decoded(inspect, profile, attempt, &fingerprint, deadline)
}

impl Container {
    pub fn verified_terminal_runtime(
        &self,
        scenario: &Scenario,
        deadline_unix: u64,
    ) -> Result<VerifiedTerminalRuntime> {
        let name = self.name();
        let inspected = inspect_container(&name)?;
        verify_inspection(&inspected, self.id, &scenario.fingerprint, deadline_unix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const ATTEMPT: &str = "123e4567-e89b-12d3-a456-426614174000";
    const CONTAINER_ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const VOLUME_ID: &str = "1123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const FINGERPRINT: &str = "2123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const DEADLINE: u64 = 1_893_456_000;

    fn inspection() -> Value {
        json!({
            "Id": CONTAINER_ID,
            "Name": format!("/matrix-lab-{ATTEMPT}"),
            "Config": {
                "Image": IMAGE,
                "User": "65534:65534",
                "Labels": {
                    "learning.platform.provider": "container-v1",
                    "learning.platform.scenario": FINGERPRINT,
                    "learning.platform.attempt": ATTEMPT,
                    "learning.platform.expires_unix": DEADLINE.to_string()
                },
                "WorkingDir": "/work",
                "Cmd": ["/bin/sleep", "300"],
                "Entrypoint": null
            },
            "State": {
                "Status": "running",
                "Running": true,
                "Paused": false,
                "Restarting": false,
                "Dead": false,
                "Pid": 42
            },
            "HostConfig": {
                "NetworkMode": "none",
                "PidMode": "",
                "IpcMode": "private",
                "UTSMode": "",
                "UsernsMode": "",
                "CgroupnsMode": "private",
                "ReadonlyRootfs": true,
                "Privileged": false,
                "CapAdd": null,
                "CapDrop": ["ALL"],
                "SecurityOpt": ["no-new-privileges"],
                "Memory": MEMORY_BYTES,
                "MemorySwap": MEMORY_BYTES,
                "NanoCpus": NANO_CPUS,
                "PidsLimit": PIDS_LIMIT,
                "Ulimits": [{"Name":"nofile","Hard":NOFILE_LIMIT,"Soft":NOFILE_LIMIT}],
                "ShmSize": SHM_BYTES,
                "LogConfig": {"Type":"none","Config":{}},
                "Tmpfs": {"/input":INPUT_TMPFS_OPTIONS},
                "Mounts": [{
                    "Type":"volume",
                    "Target":"/work",
                    "VolumeOptions": {
                        "NoCopy":true,
                        "DriverConfig": {
                            "Name":"local",
                            "Options":{"device":"tmpfs","o":WORK_TMPFS_OPTIONS,"type":"tmpfs"}
                        }
                    }
                }],
                "Binds": null,
                "Devices": [],
                "DeviceCgroupRules": null,
                "DeviceRequests": null
            },
            "Mounts": [{
                "Type":"volume",
                "Name":VOLUME_ID,
                "Source":format!("/var/lib/docker/volumes/{VOLUME_ID}/_data"),
                "Destination":"/work",
                "Driver":"local",
                "Mode":"z",
                "RW":true,
                "Propagation":""
            }],
            "NetworkSettings": {"Networks":{"none":{}}}
        })
    }

    fn verify(value: &Value) -> Result<VerifiedTerminalRuntime> {
        verify_inspection(
            &serde_json::to_vec(value).unwrap(),
            ATTEMPT.parse().unwrap(),
            FINGERPRINT,
            DEADLINE,
        )
    }

    #[test]
    fn accepts_the_exact_pinned_runtime_contract() {
        let verified = verify(&inspection()).unwrap();

        assert_eq!(verified.attempt_id, ATTEMPT.parse::<Uuid>().unwrap());
        assert_eq!(verified.container_id, CONTAINER_ID);
        assert_eq!(verified.scenario_fingerprint, FINGERPRINT);
        assert_eq!(verified.deadline_unix, DEADLINE);
        assert_eq!(
            inspect_args(&format!("matrix-lab-{ATTEMPT}")),
            [
                "inspect",
                "--type",
                "container",
                "--format",
                "{{json .}}",
                &format!("matrix-lab-{ATTEMPT}"),
            ]
        );
    }

    fn kubectl_inspection() -> Value {
        let attempt: Uuid = ATTEMPT.parse().unwrap();
        let network = format!("matrix-kt-{}", attempt.simple());
        let mut value = inspection();
        value["Name"] = json!(format!("/matrix-kterm-{ATTEMPT}"));
        value["Config"]["Image"] = json!(KUBECTL_IMAGE);
        value["Config"]["Labels"]["learning.platform.provider"] = json!("kubernetes-task-v1");
        value["HostConfig"]["NetworkMode"] = json!(network);
        value["HostConfig"]["Memory"] = json!(KUBECTL_MEMORY_BYTES);
        value["HostConfig"]["MemorySwap"] = json!(KUBECTL_MEMORY_BYTES);
        value["HostConfig"]["PidsLimit"] = json!(KUBECTL_PIDS_LIMIT);
        value["NetworkSettings"]["Networks"] = json!({ network: {} });
        value
    }

    #[test]
    fn kubectl_terminals_attach_only_on_their_attempt_network() {
        let attempt: Uuid = ATTEMPT.parse().unwrap();
        let accepted = serde_json::to_vec(&kubectl_inspection()).unwrap();
        assert!(verify_attachment(&accepted, attempt, CONTAINER_ID, DEADLINE - 300).is_ok());

        for (pointer, value) in [
            ("/HostConfig/NetworkMode", json!("kind")),
            ("/NetworkSettings/Networks", json!({"kind": {}})),
            ("/Config/Image", json!(IMAGE)),
            ("/Name", json!(format!("/matrix-lab-{ATTEMPT}"))),
            ("/HostConfig/Privileged", json!(true)),
            (
                "/Config/Labels/learning.platform.provider",
                json!("other-v1"),
            ),
        ] {
            let mut changed = kubectl_inspection();
            *changed.pointer_mut(pointer).unwrap() = value;
            let encoded = serde_json::to_vec(&changed).unwrap();
            assert!(
                verify_attachment(&encoded, attempt, CONTAINER_ID, DEADLINE - 300).is_err(),
                "{pointer} must be rejected"
            );
        }
        // A container laboratory cannot claim the kubectl network posture.
        let mut container = inspection();
        container["HostConfig"]["NetworkMode"] =
            kubectl_inspection()["HostConfig"]["NetworkMode"].clone();
        let encoded = serde_json::to_vec(&container).unwrap();
        assert!(verify_attachment(&encoded, attempt, CONTAINER_ID, DEADLINE - 300).is_err());
    }

    #[test]
    fn attachment_requires_registered_id_and_future_bounded_deadline() {
        let encoded = serde_json::to_vec(&inspection()).unwrap();
        let attempt = ATTEMPT.parse().unwrap();
        assert!(verify_attachment(&encoded, attempt, CONTAINER_ID, DEADLINE - 300).is_ok());
        assert!(verify_attachment(&encoded, attempt, VOLUME_ID, DEADLINE - 300).is_err());
        assert!(verify_attachment(&encoded, attempt, CONTAINER_ID, DEADLINE).is_err());
        assert!(verify_attachment(&encoded, attempt, CONTAINER_ID, DEADLINE - 7202).is_err());
        let mut drifted = inspection();
        drifted["Config"]["Labels"]["learning.platform.scenario"] = json!("arbitrary");
        assert!(
            verify_attachment(
                &serde_json::to_vec(&drifted).unwrap(),
                attempt,
                CONTAINER_ID,
                DEADLINE - 300
            )
            .is_err()
        );
    }

    #[test]
    fn typed_engine_inspection_preserves_every_required_field() {
        let typed: bollard::models::ContainerInspectResponse =
            serde_json::from_value(inspection()).unwrap();
        let encoded = serde_json::to_vec(&typed).unwrap();
        assert!(
            verify_attachment(
                &encoded,
                ATTEMPT.parse().unwrap(),
                CONTAINER_ID,
                DEADLINE - 300
            )
            .is_ok()
        );
    }

    #[test]
    fn rejects_identity_image_label_or_process_drift() {
        let cases = [
            ("/Id", json!("ABC")),
            ("/Name", json!(format!("/matrix-lab-{}", Uuid::nil()))),
            ("/Config/Image", json!("alpine:latest")),
            ("/Config/User", json!("0:0")),
            (
                "/Config/Labels/learning.platform.attempt",
                json!(Uuid::nil().to_string()),
            ),
            (
                "/Config/Labels/learning.platform.expires_unix",
                json!("01893456000"),
            ),
            ("/Config/Cmd/0", json!("/bin/sh")),
            ("/State/Running", json!(false)),
            ("/State/Paused", json!(true)),
            ("/State/Pid", json!(0)),
        ];
        for (path, replacement) in cases {
            let mut value = inspection();
            *value.pointer_mut(path).unwrap() = replacement;
            assert!(verify(&value).is_err(), "accepted drift at {path}");
        }
        let mut extra_label = inspection();
        extra_label["Config"]["Labels"]["untrusted"] = json!("value");
        assert!(verify(&extra_label).is_err());
    }

    #[test]
    fn rejects_weakened_isolation_or_resource_limits() {
        let cases = [
            ("/HostConfig/NetworkMode", json!("bridge")),
            ("/HostConfig/ReadonlyRootfs", json!(false)),
            ("/HostConfig/Privileged", json!(true)),
            ("/HostConfig/CapAdd", json!(["NET_ADMIN"])),
            ("/HostConfig/CapDrop", json!([])),
            ("/HostConfig/SecurityOpt", json!([])),
            ("/HostConfig/Memory", json!(0)),
            ("/HostConfig/MemorySwap", json!(-1)),
            ("/HostConfig/NanoCpus", json!(0)),
            ("/HostConfig/PidsLimit", json!(0)),
            ("/HostConfig/Ulimits/0/Hard", json!(1024)),
            ("/HostConfig/ShmSize", json!(64 * 1024 * 1024)),
            ("/HostConfig/LogConfig/Type", json!("json-file")),
        ];
        for (path, replacement) in cases {
            let mut value = inspection();
            *value.pointer_mut(path).unwrap() = replacement;
            assert!(verify(&value).is_err(), "accepted drift at {path}");
        }
    }

    #[test]
    fn rejects_host_container_shared_or_unknown_namespace_modes() {
        let cases = [
            ("/HostConfig/PidMode", "host"),
            ("/HostConfig/PidMode", "container:other"),
            ("/HostConfig/PidMode", "unexpected"),
            ("/HostConfig/IpcMode", "host"),
            ("/HostConfig/IpcMode", "shareable"),
            ("/HostConfig/IpcMode", "container:other"),
            ("/HostConfig/IpcMode", "unexpected"),
            ("/HostConfig/UTSMode", "host"),
            ("/HostConfig/UTSMode", "container:other"),
            ("/HostConfig/UTSMode", "unexpected"),
            ("/HostConfig/UsernsMode", "host"),
            ("/HostConfig/UsernsMode", "container:other"),
            ("/HostConfig/UsernsMode", "unexpected"),
            ("/HostConfig/CgroupnsMode", "host"),
            ("/HostConfig/CgroupnsMode", "container:other"),
            ("/HostConfig/CgroupnsMode", "unexpected"),
        ];
        for (path, mode) in cases {
            let mut value = inspection();
            *value.pointer_mut(path).unwrap() = json!(mode);
            assert!(verify(&value).is_err(), "accepted {path}={mode}");
        }
    }

    #[test]
    fn rejects_undeclared_or_changed_mounts_and_networks() {
        let mut extra_mount = inspection();
        let duplicate = extra_mount["Mounts"][0].clone();
        extra_mount["Mounts"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        assert!(verify(&extra_mount).is_err());

        let mut bind = inspection();
        bind["HostConfig"]["Binds"] = json!(["/host:/work"]);
        assert!(verify(&bind).is_err());

        let mut writable_root_options = inspection();
        writable_root_options["HostConfig"]["Tmpfs"]["/input"] = json!("rw,size=4m");
        assert!(verify(&writable_root_options).is_err());

        let mut bridge = inspection();
        bridge["NetworkSettings"]["Networks"]["bridge"] = json!({});
        assert!(verify(&bridge).is_err());
    }

    #[test]
    fn bounded_reader_rejects_oversized_inspection_output() {
        assert!(bounded_read(io::Cursor::new(vec![0; INSPECT_OUTPUT_BYTES])).is_ok());
        assert!(bounded_read(io::Cursor::new(vec![0; INSPECT_OUTPUT_BYTES + 1])).is_err());
    }
}

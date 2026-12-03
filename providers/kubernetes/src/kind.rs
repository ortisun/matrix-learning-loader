use serde::Deserialize;
use std::{
    collections::BTreeSet,
    env,
    error::Error,
    fs,
    io::{self, Read, Write},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;
use url::{Host, Url};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub const NODE_IMAGE: &str =
    "kindest/node:v1.37.0@sha256:a1ed56cfb0e7b93589bdf97c8cd566405a265939e3620fc4f5de89adff580ae5";
const KIND_VERSION: &str = "v0.33.0";
const KIND_CONFIG: &str = r#"kind: Cluster
apiVersion: kind.x-k8s.io/v1alpha4
networking:
  apiServerAddress: "127.0.0.1"
nodes:
- role: control-plane
"#;
const CREATE_WAIT: &str = "120s";
const KUBECTL_REQUEST_TIMEOUT: &str = "12s";
const IMAGE_INSPECT_TIMEOUT: Duration = Duration::from_secs(15);
const CREATE_TIMEOUT: Duration = Duration::from_secs(150);
const KUBECTL_TIMEOUT: Duration = Duration::from_secs(20);
const DELETE_TIMEOUT: Duration = Duration::from_secs(45);
const VERIFY_DELETE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_INPUT_BYTES: usize = 128 * 1024;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

pub(crate) struct KindCluster {
    name: String,
    /// Worker nodes besides the control plane.
    workers: u8,
    kubeconfig: PathBuf,
    _private_directory: TempDir,
    docker_target: DockerTarget,
    active: bool,
    /// The Docker network of an attempt cluster, removed with it.
    network: Option<String>,
    /// An attempt cluster is only deleted by an explicit `destroy`.
    persistent: bool,
    /// A Docker network shared with other clusters; joined, never removed here.
    shared_network: Option<String>,
}

impl KindCluster {
    pub(crate) fn launch() -> Result<Self> {
        Self::launch_with_workers(0)
    }

    /// A disposable cluster on a Docker network shared with other clusters,
    /// as for exam verification. The caller removes the network.
    pub(crate) fn launch_shared(workers: u8, network: &str) -> Result<Self> {
        Self::launch_inner(workers, Some(network.to_owned()))
    }

    /// A cluster with a control plane and `workers` worker nodes (0 or 1).
    pub(crate) fn launch_with_workers(workers: u8) -> Result<Self> {
        Self::launch_inner(workers, None)
    }

    fn launch_inner(workers: u8, shared_network: Option<String>) -> Result<Self> {
        if workers > 1 {
            return Err(message("at most one worker node is supported"));
        }
        let docker_target = DockerTarget::resolve()?;
        verify_kind_version(&docker_target)?;
        cached_node_image(&docker_target)?;

        let name = unused_cluster_name(&docker_target)?;
        let private_directory = tempfile::Builder::new().prefix("matrix-kind-").tempdir()?;
        make_private(private_directory.path())?;
        let kubeconfig = private_directory.path().join("kubeconfig");
        let mut cluster = Self {
            name,
            workers,
            kubeconfig,
            _private_directory: private_directory,
            docker_target,
            // Set this before create so every partial-start path attempts the
            // same idempotent deletion and verifies that the name disappeared.
            active: true,
            network: None,
            persistent: false,
            shared_network,
        };

        if let Err(error) = cluster.create().and_then(|()| cluster.verify_kubeconfig()) {
            let phase_error = error.to_string();
            return match cluster.destroy() {
                Ok(()) => Err(message(format!(
                    "Kind cluster {} launch failed: {phase_error}",
                    cluster.name,
                ))),
                Err(_) => Err(message(format!(
                    "Kind cluster {} launch failed: {phase_error}; cleanup could not be verified",
                    cluster.name,
                ))),
            };
        }
        Ok(cluster)
    }

    /// The cluster of one learner attempt (ADR 0018): created on the
    /// attempt's own Docker network, or adopted when it already exists, so a
    /// later worker process can grade or delete it. It survives this value
    /// unless `destroy` is called.
    pub(crate) fn provision_attempt(attempt: Uuid, workers: u8) -> Result<Self> {
        Self::provision_placed(&Placement::task(attempt), workers)
    }

    /// Adopt the existing cluster of an attempt with a fresh administrator
    /// kubeconfig. Dropping the value leaves the cluster running.
    pub(crate) fn adopt(attempt: Uuid, workers: u8) -> Result<Self> {
        Self::adopt_placed(&Placement::task(attempt), workers)
    }

    /// Create the cluster of a placement, or adopt it when it exists.
    pub(crate) fn provision_placed(placement: &Placement, workers: u8) -> Result<Self> {
        if workers > 1 {
            return Err(message("at most one worker node is supported"));
        }
        let docker_target = DockerTarget::resolve()?;
        if existing_clusters(&docker_target)?.contains(&placement.name) {
            return Self::adopt_placed(placement, workers);
        }
        verify_kind_version(&docker_target)?;
        cached_node_image(&docker_target)?;
        let private_directory = tempfile::Builder::new().prefix("matrix-kind-").tempdir()?;
        make_private(private_directory.path())?;
        let kubeconfig = private_directory.path().join("kubeconfig");
        let (network, shared_network) = placement.networks();
        let mut cluster = Self {
            name: placement.name.clone(),
            workers,
            kubeconfig,
            _private_directory: private_directory,
            docker_target,
            active: true,
            network,
            persistent: false,
            shared_network,
        };
        if let Err(error) = cluster.create().and_then(|()| cluster.verify_kubeconfig()) {
            let phase_error = error.to_string();
            let _ = cluster.destroy();
            return Err(message(format!(
                "Kind cluster {} launch failed: {phase_error}",
                cluster.name
            )));
        }
        Ok(cluster.adopted())
    }

    /// Adopt the existing cluster of a placement.
    pub(crate) fn adopt_placed(placement: &Placement, workers: u8) -> Result<Self> {
        let docker_target = DockerTarget::resolve()?;
        let name = placement.name.clone();
        if !existing_clusters(&docker_target)?.contains(&name) {
            return Err(message(format!("Kind cluster {name} does not exist")));
        }
        let private_directory = tempfile::Builder::new().prefix("matrix-kind-").tempdir()?;
        make_private(private_directory.path())?;
        let kubeconfig = private_directory.path().join("kubeconfig");
        let mut command = kind_command(&docker_target);
        command.args(["get", "kubeconfig", "--name"]).arg(&name);
        let document = run_bounded(command, None, VERIFY_DELETE_TIMEOUT, "kind get kubeconfig")?;
        fs::write(&kubeconfig, document)?;
        make_private(&kubeconfig)?;
        let (network, shared_network) = placement.networks();
        let cluster = Self {
            name,
            workers,
            kubeconfig,
            _private_directory: private_directory,
            docker_target,
            active: true,
            network,
            persistent: true,
            shared_network,
        };
        cluster.verify_kubeconfig()?;
        Ok(cluster.adopted())
    }

    fn adopted(mut self) -> Self {
        self.persistent = true;
        self.active = true;
        self
    }

    /// The API server address and CA seen from the cluster's Docker network.
    pub(crate) fn internal_endpoint(&self) -> Result<(String, String)> {
        let document =
            self.kubectl(&["config", "view", "--minify", "--raw", "-o", "json"], None)?;
        let view: KubeconfigView = serde_json::from_str(&document)
            .map_err(|_| message("Kind generated an invalid kubeconfig"))?;
        let authority = view
            .clusters
            .first()
            .and_then(|cluster| cluster.cluster.certificate_authority_data.clone())
            .ok_or_else(|| message("Kind kubeconfig has no certificate authority"))?;
        Ok((
            format!("https://{}-control-plane:6443", self.name),
            authority,
        ))
    }

    pub(crate) fn network(&self) -> Option<&str> {
        self.network.as_deref()
    }

    pub(crate) fn kubectl(&self, args: &[&str], input: Option<&[u8]>) -> Result<String> {
        if !self.active {
            return Err(message("Kind cluster is not active"));
        }
        validate_kubectl_args(args)?;

        let context = format!("kind-{}", self.name);
        let mut command = Command::new("kubectl");
        command
            .arg("--kubeconfig")
            .arg(&self.kubeconfig)
            .arg("--context")
            .arg(context)
            .arg(format!("--request-timeout={KUBECTL_REQUEST_TIMEOUT}"))
            .args(args)
            .env("KUBECONFIG", &self.kubeconfig)
            .env("KUBECTL_KUBERC", "false")
            .env("NO_PROXY", "127.0.0.1,localhost")
            .env("no_proxy", "127.0.0.1,localhost");
        let output = run_bounded(command, input, KUBECTL_TIMEOUT, "kubectl")?;
        String::from_utf8(output).map_err(|_| message("kubectl returned non-UTF-8 output"))
    }

    /// Like `kubectl`, but returns whether the command succeeded instead of
    /// failing, and waits up to `timeout`.
    pub(crate) fn kubectl_status(
        &self,
        args: &[&str],
        input: Option<&[u8]>,
        timeout: Duration,
    ) -> Result<(bool, String)> {
        if !self.active {
            return Err(message("Kind cluster is not active"));
        }
        validate_kubectl_args(args)?;
        let context = format!("kind-{}", self.name);
        let mut command = Command::new("kubectl");
        command
            .arg("--kubeconfig")
            .arg(&self.kubeconfig)
            .arg("--context")
            .arg(context)
            .args(args)
            .env("KUBECONFIG", &self.kubeconfig)
            .env("KUBECTL_KUBERC", "false")
            .env("NO_PROXY", "127.0.0.1,localhost")
            .env("no_proxy", "127.0.0.1,localhost");
        let captured = run_captured(command, input, timeout, "kubectl")?;
        Ok((
            captured.status.success(),
            String::from_utf8_lossy(&captured.stdout).into_owned(),
        ))
    }

    /// Run a shell script as root on a kind node (`control-plane` or `worker`).
    pub(crate) fn node_shell(
        &self,
        worker: bool,
        script: &str,
        timeout: Duration,
    ) -> Result<(bool, String)> {
        if !self.active {
            return Err(message("Kind cluster is not active"));
        }
        if worker && self.workers == 0 {
            return Err(message("the cluster has no worker node"));
        }
        let node = if worker {
            format!("{}-worker", self.name)
        } else {
            format!("{}-control-plane", self.name)
        };
        let mut command = Command::new("docker");
        self.docker_target.apply(&mut command);
        command.args(["exec", "-i", &node, "sh", "-s"]);
        let captured = run_captured(command, Some(script.as_bytes()), timeout, "node shell")?;
        Ok((
            captured.status.success(),
            String::from_utf8_lossy(&captured.stdout).into_owned(),
        ))
    }

    pub(crate) fn destroy(&mut self) -> Result<()> {
        if !self.active {
            return Ok(());
        }

        let mut delete = kind_command(&self.docker_target);
        delete
            .args(["delete", "cluster", "--name"])
            .arg(&self.name)
            .arg("--kubeconfig")
            .arg(&self.kubeconfig)
            .env("KUBECONFIG", &self.kubeconfig);
        run_bounded(delete, None, DELETE_TIMEOUT, "kind delete cluster")?;

        let mut list = kind_command(&self.docker_target);
        list.args(["get", "clusters"]);
        let output = run_bounded(list, None, VERIFY_DELETE_TIMEOUT, "kind get clusters")?;
        let output = String::from_utf8(output)
            .map_err(|_| message("Kind cluster cleanup verification returned non-UTF-8 output"))?;
        if output
            .lines()
            .any(|candidate| candidate.trim() == self.name)
        {
            return Err(message(format!(
                "Kind cluster {} cleanup could not be verified",
                self.name
            )));
        }

        self.active = false;
        if let Some(network) = &self.network {
            remove_network(&self.docker_target, network)?;
        }
        Ok(())
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    fn create(&self) -> Result<()> {
        let mut command = kind_command(&self.docker_target);
        command
            .args(["create", "cluster", "--name"])
            .arg(&self.name)
            .arg("--image")
            .arg(NODE_IMAGE)
            .arg("--kubeconfig")
            .arg(&self.kubeconfig)
            .args(["--config=-", "--wait", CREATE_WAIT])
            .env("KUBECONFIG", &self.kubeconfig);
        if let Some(network) = self.network.as_ref().or(self.shared_network.as_ref()) {
            command.env("KIND_EXPERIMENTAL_DOCKER_NETWORK", network);
        }
        let config = format!(
            "{KIND_CONFIG}{}",
            "- role: worker\n".repeat(usize::from(self.workers))
        );
        run_bounded(
            command,
            Some(config.as_bytes()),
            CREATE_TIMEOUT,
            "kind create cluster",
        )?;
        make_private(&self.kubeconfig)
    }

    fn verify_kubeconfig(&self) -> Result<()> {
        let metadata = fs::symlink_metadata(&self.kubeconfig)?;
        if !metadata.file_type().is_file() {
            return Err(message("Kind did not create a regular kubeconfig file"));
        }

        let document =
            self.kubectl(&["config", "view", "--minify", "--raw", "-o", "json"], None)?;
        let view: KubeconfigView = serde_json::from_str(&document)
            .map_err(|_| message("Kind generated an invalid kubeconfig"))?;
        let expected = format!("kind-{}", self.name);
        if view.api_version != "v1"
            || view.kind != "Config"
            || view.current_context != expected
            || view.clusters.len() != 1
            || view.contexts.len() != 1
            || view.users.len() != 1
            || view.clusters[0].name != expected
            || view.contexts[0].name != expected
            || view.contexts[0].context.cluster != expected
            || view.contexts[0].context.user != expected
            || view.users[0].name != expected
        {
            return Err(message("Kind generated an unexpected kubeconfig scope"));
        }
        let cluster = &view.clusters[0].cluster;
        let user = &view.users[0].user;
        let server = Url::parse(&cluster.server)
            .map_err(|_| message("Kind generated an invalid API server URL"))?;
        let is_loopback = server.scheme() == "https"
            && server.host() == Some(Host::Ipv4(Ipv4Addr::LOCALHOST))
            && server.port().is_some()
            && server.username().is_empty()
            && server.password().is_none()
            && server.query().is_none()
            && server.fragment().is_none()
            && cluster
                .certificate_authority_data
                .as_deref()
                .is_some_and(|value| !value.is_empty())
            && cluster.certificate_authority.is_none()
            && !cluster.insecure_skip_tls_verify
            && cluster.proxy_url.is_none()
            && cluster.tls_server_name.is_none()
            && user
                .client_certificate_data
                .as_deref()
                .is_some_and(|value| !value.is_empty())
            && user
                .client_key_data
                .as_deref()
                .is_some_and(|value| !value.is_empty())
            && user.client_certificate.is_none()
            && user.client_key.is_none()
            && user.exec.is_none()
            && user.auth_provider.is_none()
            && user.token.is_none()
            && user.token_file.is_none()
            && user.username.is_none()
            && user.password.is_none();
        if !is_loopback {
            return Err(message(
                "Kind kubeconfig does not satisfy local TLS and credential policy",
            ));
        }
        Ok(())
    }
}

impl Drop for KindCluster {
    fn drop(&mut self) {
        if !self.persistent {
            let _ = self.destroy();
        }
    }
}

/// The deterministic name of an attempt's Docker network, and of its cluster
/// when the attempt is a single task.
pub fn attempt_cluster_name(attempt: Uuid) -> String {
    format!("matrix-kt-{}", attempt.simple())
}

/// Where an attempt cluster lives. A task's cluster owns the attempt network;
/// an exam's clusters share it, and the exam removes it after them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub name: String,
    pub network: String,
    pub owns_network: bool,
}

impl Placement {
    pub(crate) fn task(attempt: Uuid) -> Self {
        let name = attempt_cluster_name(attempt);
        Self {
            network: name.clone(),
            name,
            owns_network: true,
        }
    }

    /// The cluster of one exam context; short enough for kind's node names.
    pub(crate) fn exam(attempt: Uuid, context: &str) -> Self {
        Self {
            name: format!(
                "matrix-kx-{}-{context}",
                &attempt.simple().to_string()[..12]
            ),
            network: attempt_cluster_name(attempt),
            owns_network: false,
        }
    }

    fn networks(&self) -> (Option<String>, Option<String>) {
        if self.owns_network {
            (Some(self.network.clone()), None)
        } else {
            (None, Some(self.network.clone()))
        }
    }
}

/// Delete a placement's cluster if it exists, and its network when it owns
/// it; repeating it is safe.
pub(crate) fn delete_placed(placement: &Placement) -> Result<()> {
    let docker_target = DockerTarget::resolve()?;
    if existing_clusters(&docker_target)?.contains(&placement.name) {
        let mut cluster = KindCluster::adopt_placed(placement, 0)?;
        cluster.destroy()?;
    }
    if placement.owns_network {
        remove_network(&docker_target, &placement.network)?;
    }
    Ok(())
}

/// Delete an attempt's cluster and network if they exist; repeating it is safe.
pub(crate) fn delete_attempt_cluster(attempt: Uuid) -> Result<()> {
    delete_placed(&Placement::task(attempt))
}

/// Remove a shared Docker network once its clusters are gone.
pub(crate) fn remove_shared_network(network: &str) -> Result<()> {
    remove_network(&DockerTarget::resolve()?, network)
}

fn remove_network(target: &DockerTarget, network: &str) -> Result<()> {
    let mut inspect = Command::new("docker");
    target.apply(&mut inspect);
    inspect.args(["network", "inspect", "--format={{.Name}}", network]);
    let found = run_captured(
        inspect,
        None,
        IMAGE_INSPECT_TIMEOUT,
        "docker network inspect",
    )?;
    if !found.status.success() {
        return Ok(());
    }
    let mut remove = Command::new("docker");
    target.apply(&mut remove);
    remove.args(["network", "rm", network]);
    run_bounded(remove, None, DELETE_TIMEOUT, "docker network rm")?;
    Ok(())
}

#[derive(Deserialize)]
struct KubeconfigView {
    #[serde(rename = "apiVersion")]
    api_version: String,
    kind: String,
    #[serde(rename = "current-context")]
    current_context: String,
    clusters: Vec<NamedCluster>,
    contexts: Vec<NamedContext>,
    users: Vec<NamedUser>,
}

#[derive(Deserialize)]
struct NamedCluster {
    name: String,
    cluster: KubeconfigCluster,
}

#[derive(Deserialize)]
struct KubeconfigCluster {
    server: String,
    #[serde(rename = "certificate-authority-data")]
    certificate_authority_data: Option<String>,
    #[serde(rename = "certificate-authority")]
    certificate_authority: Option<String>,
    #[serde(default, rename = "insecure-skip-tls-verify")]
    insecure_skip_tls_verify: bool,
    #[serde(rename = "proxy-url")]
    proxy_url: Option<String>,
    #[serde(rename = "tls-server-name")]
    tls_server_name: Option<String>,
}

#[derive(Deserialize)]
struct NamedContext {
    name: String,
    context: KubeconfigContext,
}

#[derive(Deserialize)]
struct KubeconfigContext {
    cluster: String,
    user: String,
}

#[derive(Deserialize)]
struct NamedUser {
    name: String,
    user: KubeconfigUser,
}

#[derive(Deserialize)]
struct KubeconfigUser {
    #[serde(rename = "client-certificate-data")]
    client_certificate_data: Option<String>,
    #[serde(rename = "client-key-data")]
    client_key_data: Option<String>,
    #[serde(rename = "client-certificate")]
    client_certificate: Option<String>,
    #[serde(rename = "client-key")]
    client_key: Option<String>,
    exec: Option<serde_json::Value>,
    #[serde(rename = "auth-provider")]
    auth_provider: Option<serde_json::Value>,
    token: Option<String>,
    #[serde(rename = "tokenFile")]
    token_file: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

#[derive(Clone)]
struct DockerTarget {
    host: String,
}

impl DockerTarget {
    fn resolve() -> Result<Self> {
        let context = match environment("DOCKER_CONTEXT")? {
            Some(context) => context,
            None => {
                if let Some(host) = environment("DOCKER_HOST")? {
                    validate_unix_endpoint(&host)?;
                    return Ok(Self { host });
                }
                let mut command = Command::new("docker");
                command
                    .args(["context", "show"])
                    .env_remove("DOCKER_HOST")
                    .env_remove("DOCKER_CONTEXT");
                let output = run_bounded(
                    command,
                    None,
                    IMAGE_INSPECT_TIMEOUT,
                    "Docker context selection",
                )?;
                String::from_utf8(output)
                    .map_err(|_| message("Docker context name is not UTF-8"))?
                    .trim()
                    .to_owned()
            }
        };
        if context.is_empty() || context.starts_with('-') {
            return Err(message("Docker context name is invalid"));
        }

        let mut inspect = Command::new("docker");
        inspect
            .env_remove("DOCKER_HOST")
            .env("DOCKER_CONTEXT", &context)
            .args(["context", "inspect"])
            .arg(&context)
            .arg("--format={{json .Endpoints.docker.Host}}");
        let output = run_bounded(
            inspect,
            None,
            IMAGE_INSPECT_TIMEOUT,
            "Docker context inspection",
        )?;
        let endpoint: String = serde_json::from_slice(&output)
            .map_err(|_| message("Docker context has no usable endpoint"))?;
        validate_unix_endpoint(&endpoint)?;
        // Pin the resolved endpoint instead of retaining a mutable context
        // lookup for later create/delete calls.
        Ok(Self { host: endpoint })
    }

    fn apply(&self, command: &mut Command) {
        command
            .env_remove("DOCKER_HOST")
            .env_remove("DOCKER_CONTEXT")
            .env_remove("DOCKER_TLS_VERIFY")
            .env_remove("DOCKER_CERT_PATH");
        command.env("DOCKER_HOST", &self.host);
    }
}

struct Captured {
    status: ExitStatus,
    stdout: Vec<u8>,
}

fn cluster_name() -> String {
    format!("matrix-lab-{}", Uuid::new_v4().simple())
}

fn unused_cluster_name(target: &DockerTarget) -> Result<String> {
    let existing = existing_clusters(target)?;
    (0..8)
        .map(|_| cluster_name())
        .find(|candidate| !existing.contains(candidate))
        .ok_or_else(|| message("could not allocate a unique Kind cluster name"))
}

fn existing_clusters(target: &DockerTarget) -> Result<BTreeSet<String>> {
    let mut command = kind_command(target);
    command.args(["get", "clusters"]);
    let output = run_bounded(
        command,
        None,
        VERIFY_DELETE_TIMEOUT,
        "Kind cluster ownership preflight",
    )?;
    let output = String::from_utf8(output)
        .map_err(|_| message("Kind cluster inventory returned non-UTF-8 output"))?;
    Ok(output
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect())
}

fn kind_command(target: &DockerTarget) -> Command {
    let mut command = Command::new("kind");
    command.env("KIND_EXPERIMENTAL_PROVIDER", "docker");
    target.apply(&mut command);
    command
}

fn verify_kind_version(target: &DockerTarget) -> Result<()> {
    let mut command = kind_command(target);
    command.arg("version");
    let output = run_bounded(
        command,
        None,
        IMAGE_INSPECT_TIMEOUT,
        "Kind version inspection",
    )?;
    let output =
        String::from_utf8(output).map_err(|_| message("Kind version output is not UTF-8"))?;
    if !valid_kind_version(&output) {
        return Err(message(format!(
            "Kind {KIND_VERSION} is required for this laboratory"
        )));
    }
    Ok(())
}

fn valid_kind_version(output: &str) -> bool {
    let mut fields = output.split_whitespace();
    fields.next() == Some("kind") && fields.next() == Some(KIND_VERSION)
}

fn cached_node_image(target: &DockerTarget) -> Result<()> {
    let mut command = Command::new("docker");
    target.apply(&mut command);
    command.args(["image", "inspect", "--format={{.Id}}", NODE_IMAGE]);
    run_bounded(
        command,
        None,
        IMAGE_INSPECT_TIMEOUT,
        "cached Kind node image inspection",
    )?;
    Ok(())
}

fn environment(name: &str) -> Result<Option<String>> {
    match env::var_os(name) {
        Some(value) if value.is_empty() => Ok(None),
        Some(value) => value
            .into_string()
            .map(Some)
            .map_err(|_| message(format!("{name} is not valid UTF-8"))),
        None => Ok(None),
    }
}

fn validate_unix_endpoint(endpoint: &str) -> Result<()> {
    let parsed =
        Url::parse(endpoint).map_err(|_| message("Docker endpoint is not a local Unix socket"))?;
    if parsed.scheme() != "unix"
        || parsed.host().is_some()
        || !parsed.path().starts_with('/')
        || parsed.path() == "/"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(message("Docker endpoint is not a local Unix socket"));
    }
    Ok(())
}

fn validate_kubectl_args(args: &[&str]) -> Result<()> {
    if args.is_empty() {
        return Err(message("kubectl requires a trusted operation"));
    }
    const RESERVED: [&str; 8] = [
        "--kubeconfig",
        "--context",
        "--cluster",
        "--user",
        "--server",
        "--request-timeout",
        "--kuberc",
        "--proxy-url",
    ];
    if args.iter().any(|argument| {
        RESERVED.iter().any(|reserved| {
            *argument == *reserved
                || argument
                    .strip_prefix(reserved)
                    .is_some_and(|suffix| suffix.starts_with('='))
        }) || argument.starts_with("-s") && !argument.starts_with("--")
    }) {
        return Err(message(
            "kubectl cluster target flags are managed internally",
        ));
    }
    Ok(())
}

fn run_bounded(
    command: Command,
    input: Option<&[u8]>,
    timeout: Duration,
    label: &'static str,
) -> Result<Vec<u8>> {
    let captured = run_captured(command, input, timeout, label)?;
    if !captured.status.success() {
        return Err(message(format!(
            "{label} failed with status {}",
            captured.status
        )));
    }
    Ok(captured.stdout)
}

/// Run a command under the input, output and wall-clock bounds and return its
/// status and output without judging the status.
fn run_captured(
    mut command: Command,
    input: Option<&[u8]>,
    timeout: Duration,
    label: &'static str,
) -> Result<Captured> {
    if input.is_some_and(|bytes| bytes.len() > MAX_INPUT_BYTES) {
        return Err(message("Kubernetes command input exceeds 128 KiB"));
    }
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_process_group(&mut command);
    let mut child = command
        .spawn()
        .map_err(|_| message(format!("{label} is unavailable")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| message("could not capture Kubernetes command output"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| message("could not capture Kubernetes command diagnostics"))?;
    let stdout_reader = thread::spawn(move || bounded_read(stdout));
    let stderr_reader = thread::spawn(move || bounded_read(stderr));
    let input_writer = input.map(|bytes| {
        let bytes = bytes.to_vec();
        let mut stdin = child.stdin.take().expect("piped stdin requested");
        thread::spawn(move || stdin.write_all(&bytes))
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                kill_process_group(&mut child);
                let _ = child.wait();
                return Err(message(format!("{label} timed out")));
            }
            Err(_) => {
                kill_process_group(&mut child);
                let _ = child.wait();
                return Err(message(format!("{label} failed while waiting")));
            }
        }
    };
    if !wait_for_io(&input_writer, &stdout_reader, &stderr_reader, deadline) {
        // A descendant retained one of our pipes after the direct child
        // exited. Kill the original process group and return without joining;
        // joining an escaped descendant would defeat the wall-clock bound.
        kill_process_group(&mut child);
        return Err(message(format!("{label} timed out while draining output")));
    }
    let input_result = join_writer(input_writer);
    let captured = Captured {
        status,
        stdout: join_reader(stdout_reader)?,
    };
    // Drain and bound stderr even though command diagnostics are deliberately
    // not returned to the caller (they may contain paths or object content).
    join_reader(stderr_reader)?;
    input_result?;
    Ok(captured)
}

fn wait_for_io(
    writer: &Option<thread::JoinHandle<io::Result<()>>>,
    stdout: &thread::JoinHandle<io::Result<Vec<u8>>>,
    stderr: &thread::JoinHandle<io::Result<Vec<u8>>>,
    deadline: Instant,
) -> bool {
    loop {
        if writer.as_ref().is_none_or(thread::JoinHandle::is_finished)
            && stdout.is_finished()
            && stderr.is_finished()
        {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(unix)]
fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;

    command.process_group(0);
}

#[cfg(not(unix))]
fn configure_process_group(_command: &mut Command) {}

#[cfg(unix)]
fn kill_process_group(child: &mut std::process::Child) {
    let process_group = -(child.id() as i32);
    // The child is created as the leader of a new process group above. Killing
    // the negative PID closes pipes inherited by Kind/Docker/kubectl helpers so
    // reader joins remain covered by the command wall-clock bound.
    unsafe {
        libc::kill(process_group, libc::SIGKILL);
    }
    let _ = child.kill();
}

#[cfg(not(unix))]
fn kill_process_group(child: &mut std::process::Child) {
    let _ = child.kill();
}

fn bounded_read(mut pipe: impl Read) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    let mut buffer = [0_u8; 8192];
    let mut overflow = false;
    loop {
        let read = pipe.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        if !overflow && output.len() + read <= MAX_OUTPUT_BYTES {
            output.extend_from_slice(&buffer[..read]);
        } else {
            overflow = true;
        }
    }
    if overflow {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Kubernetes command output exceeds 1 MiB",
        ))
    } else {
        Ok(output)
    }
}

fn join_reader(reader: thread::JoinHandle<io::Result<Vec<u8>>>) -> Result<Vec<u8>> {
    reader
        .join()
        .map_err(|_| message("Kubernetes command output reader failed"))?
        .map_err(Into::into)
}

fn join_writer(writer: Option<thread::JoinHandle<io::Result<()>>>) -> Result<()> {
    if let Some(writer) = writer {
        writer
            .join()
            .map_err(|_| message("Kubernetes command input writer failed"))??;
    }
    Ok(())
}

#[cfg(unix)]
fn make_private(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let mode = if path.is_dir() { 0o700 } else { 0o600 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_private(_path: &Path) -> Result<()> {
    Err(message(
        "private Kind kubeconfig permissions are unsupported on this platform",
    ))
}

fn message(value: impl Into<String>) -> Box<dyn Error> {
    Box::new(io::Error::other(value.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_names_are_dns_labels_with_uuid_v4_entropy() {
        let first = cluster_name();
        let second = cluster_name();

        assert_ne!(first, second);
        for name in [first, second] {
            let suffix = name.strip_prefix("matrix-lab-").unwrap();
            let id = uuid::Uuid::parse_str(suffix).unwrap();
            assert_eq!(id.get_version_num(), 4);
            assert!(name.len() <= 63);
            assert!(
                name.bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            );
        }
    }

    #[test]
    fn configuration_explicitly_keeps_the_api_on_loopback() {
        assert!(KIND_CONFIG.contains("apiServerAddress: \"127.0.0.1\""));
        assert!(!KIND_CONFIG.contains("apiServerPort:"));
    }

    #[test]
    fn runtime_contract_requires_the_pinned_kind_and_a_unix_endpoint() {
        assert!(valid_kind_version("kind v0.33.0 go1.27.0 darwin/arm64\n"));
        assert!(!valid_kind_version("kind v0.32.0 go1.24.0 linux/amd64\n"));
        assert!(validate_unix_endpoint("unix:///var/run/docker.sock").is_ok());
        for remote in [
            "tcp://127.0.0.1:2375",
            "ssh://builder.example.test",
            "unix://remote.example.test/run/docker.sock",
            "unix:///",
        ] {
            assert!(validate_unix_endpoint(remote).is_err(), "{remote}");
        }
    }

    #[test]
    fn kubectl_target_and_timeout_overrides_are_rejected() {
        for argument in [
            "--kubeconfig=/tmp/other",
            "--context",
            "--server=https://example.test",
            "-s=https://example.test",
            "--request-timeout=0",
            "--kuberc=/tmp/preferences",
        ] {
            assert!(validate_kubectl_args(&[argument]).is_err(), "{argument}");
        }
        assert!(validate_kubectl_args(&["create", "--validate=strict", "-f", "-"]).is_ok());
    }
}

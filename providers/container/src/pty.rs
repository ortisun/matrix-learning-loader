//! Fixed Unix-socket PTY adapter for an already-authorized integrity laboratory.
//!
//! The broker must authorize the registered immutable container ID before calling
//! `attach`, serialize writes with capture, and enforce its shorter session lease.
//! This module independently rechecks the provider's full isolation contract.
//! `DOCKER_HOST`, when set, must be an absolute `unix://` socket URL; Docker CLI
//! contexts and remote transports are deliberately not resolved.
//!
//! Closing either half shuts down both transport directions. Docker has no exec
//! kill endpoint: closing an attachment does **not** prove that blocked commands
//! or descendants exited. The existing container PID 1 deadline and independent
//! runtime reaper remain required. Fixed per-process limits supplement, rather
//! than replace, that wall-clock cleanup and the inspected cgroup limits.

use crate::{STUDENT, terminal_metadata};
use bollard::{API_DEFAULT_VERSION, Docker, models::ExecConfig};
use std::{
    error::Error,
    fmt,
    net::Shutdown,
    os::unix::net::UnixStream as ControlSocket,
    path::{Component, Path},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use terminal_protocol::{MAX_COLUMNS, MAX_INPUT_BYTES, MAX_ROWS, MIN_COLUMNS, MIN_ROWS};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixStream, unix::OwnedReadHalf, unix::OwnedWriteHalf},
    time::{Instant, timeout, timeout_at},
};
use uuid::Uuid;

const IO_TIMEOUT: Duration = Duration::from_secs(10);
const HEADER_BYTES: usize = 8192;
const OUTPUT_BYTES: usize = 8192;
const START_BODY: &str = r#"{"Detach":false,"Tty":true,"ConsoleSize":[24,80]}"#;
const SHELL: &str = "ulimit -S -t 60 && ulimit -H -t 60 && ulimit -S -f 16384 && ulimit -H -f 16384 && exec /bin/sh -i";

/// Errors intentionally contain no engine response, input, identifier, or path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PtyError {
    InvalidRequest,
    Configuration,
    RuntimeRejected,
    EngineUnavailable,
    InvalidResponse,
    Closed,
    Deadline,
    Io,
}

impl fmt::Display for PtyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidRequest => "invalid terminal request",
            Self::Configuration => "terminal requires a local Unix engine socket",
            Self::RuntimeRejected => "terminal runtime verification failed",
            Self::EngineUnavailable => "terminal engine unavailable",
            Self::InvalidResponse => "invalid terminal engine response",
            Self::Closed => "terminal transport closed",
            Self::Deadline => "terminal operation deadline reached",
            Self::Io => "terminal transport failed",
        })
    }
}

impl Error for PtyError {}

pub struct AttachedTerminal {
    pub input: TerminalInput,
    pub output: TerminalOutput,
}

pub struct TerminalInput {
    writer: OwnedWriteHalf,
    connection: Arc<Connection>,
    docker: Docker,
    exec_id: String,
}

pub struct TerminalOutput {
    reader: OwnedReadHalf,
    connection: Arc<Connection>,
    pending: Option<Vec<u8>>,
}

struct Connection {
    // A duplicate descriptor permits synchronous shutdown even while the other
    // direction is blocked or its future has been cancelled by the broker.
    control: ControlSocket,
    closed: AtomicBool,
    deadline: Instant,
}

impl Connection {
    fn check(&self) -> Result<(), PtyError> {
        if self.closed.load(Ordering::Acquire) {
            return Err(PtyError::Closed);
        }
        if Instant::now() >= self.deadline {
            self.close();
            return Err(PtyError::Deadline);
        }
        Ok(())
    }

    fn close(&self) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            let _ = self.control.shutdown(Shutdown::Both);
        }
    }

    fn io_deadline(&self) -> Instant {
        self.deadline.min(Instant::now() + IO_TIMEOUT)
    }
}

/// Attach only to the broker-authorized, full immutable Docker container ID.
/// Cancellation can leave a created exec object or a started guest process;
/// neither is allowed to outlive the independently managed container lifetime.
pub async fn attach(attempt_id: Uuid, container_id: &str) -> Result<AttachedTerminal, PtyError> {
    if !terminal_metadata::lowercase_hex(container_id, 64) {
        return Err(PtyError::InvalidRequest);
    }
    let configured = match std::env::var("DOCKER_HOST") {
        Ok(value) => Some(value),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => return Err(PtyError::Configuration),
    };
    let socket = engine_socket(configured.as_deref())?;
    timeout(IO_TIMEOUT, attach_inner(attempt_id, container_id, &socket))
        .await
        .map_err(|_| PtyError::Deadline)?
}

fn engine_socket(value: Option<&str>) -> Result<String, PtyError> {
    let path = match value {
        None => "/var/run/docker.sock",
        Some(value) => value
            .strip_prefix("unix://")
            .ok_or(PtyError::Configuration)?,
    };
    if !Path::new(path).is_absolute()
        || path.len() > 4096
        || path.bytes().any(|byte| byte.is_ascii_control())
        || path.contains(['?', '#'])
        || Path::new(path)
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(PtyError::Configuration);
    }
    Ok(path.to_owned())
}

fn exec_config() -> ExecConfig {
    ExecConfig {
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        console_size: Some(vec![24, 80]),
        tty: Some(true),
        env: Some(vec![
            "ENV=/dev/null".to_owned(),
            "HISTFILE=/dev/null".to_owned(),
            "TERM=xterm".to_owned(),
        ]),
        cmd: Some(vec![
            "/bin/sh".to_owned(),
            "-c".to_owned(),
            SHELL.to_owned(),
        ]),
        privileged: Some(false),
        user: Some(STUDENT.to_owned()),
        working_dir: Some("/work".to_owned()),
        ..Default::default()
    }
}

async fn attach_inner(
    attempt: Uuid,
    container_id: &str,
    socket: &str,
) -> Result<AttachedTerminal, PtyError> {
    let docker = Docker::connect_with_unix(socket, IO_TIMEOUT.as_secs(), API_DEFAULT_VERSION)
        .map_err(|_| PtyError::EngineUnavailable)?
        .negotiate_version()
        .await
        .map_err(|_| PtyError::EngineUnavailable)?;
    let inspected = docker
        .inspect_container(
            container_id,
            None::<bollard::query_parameters::InspectContainerOptions>,
        )
        .await
        .map_err(|_| PtyError::RuntimeRejected)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| PtyError::RuntimeRejected)?;
    let metadata = terminal_metadata::verify_attachment(
        &serde_json::to_vec(&inspected).map_err(|_| PtyError::InvalidResponse)?,
        attempt,
        container_id,
        now.as_secs(),
    )
    .map_err(|_| PtyError::RuntimeRejected)?;
    let remaining = Duration::from_secs(metadata.deadline_unix)
        .checked_sub(now)
        .ok_or(PtyError::Deadline)?;
    let deadline = Instant::now() + remaining;
    let created = timeout_at(
        deadline,
        docker.create_exec(&metadata.container_id, exec_config()),
    )
    .await
    .map_err(|_| PtyError::Deadline)?
    .map_err(|_| PtyError::EngineUnavailable)?;
    if !terminal_metadata::lowercase_hex(&created.id, 64) {
        return Err(PtyError::InvalidResponse);
    }
    let version = docker.client_version();
    let (stream, pending) = timeout_at(
        deadline,
        start_raw(
            socket,
            &created.id,
            version.major_version,
            version.minor_version,
        ),
    )
    .await
    .map_err(|_| PtyError::Deadline)??;
    // Docker writes the upgrade header before starting the process. Do not
    // expose an attachment whose first resize can race that initial start.
    loop {
        let inspected = timeout_at(deadline, docker.inspect_exec(&created.id))
            .await
            .map_err(|_| PtyError::Deadline)?
            .map_err(|_| PtyError::EngineUnavailable)?;
        if inspected.container_id.as_deref() != Some(metadata.container_id.as_str()) {
            return Err(PtyError::RuntimeRejected);
        }
        if inspected.running == Some(true) && inspected.pid.is_some_and(|pid| pid > 0) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    connected(stream, pending, docker, created.id, deadline)
}

fn connected(
    stream: UnixStream,
    pending: Vec<u8>,
    docker: Docker,
    exec_id: String,
    deadline: Instant,
) -> Result<AttachedTerminal, PtyError> {
    let stream = stream.into_std().map_err(|_| PtyError::Io)?;
    let control = stream.try_clone().map_err(|_| PtyError::Io)?;
    let stream = UnixStream::from_std(stream).map_err(|_| PtyError::Io)?;
    let connection = Arc::new(Connection {
        control,
        closed: AtomicBool::new(false),
        deadline,
    });
    let (reader, writer) = stream.into_split();
    Ok(AttachedTerminal {
        input: TerminalInput {
            writer,
            connection: connection.clone(),
            docker,
            exec_id,
        },
        output: TerminalOutput {
            reader,
            connection,
            pending: (!pending.is_empty()).then_some(pending),
        },
    })
}

// Bollard 0.20.2's start_exec decoder guesses multiplexing from the first byte,
// even for TTY, then trusts a claimed 32-bit frame length. TTY output is raw;
// parsing this bounded HTTP upgrade ourselves avoids interpreting guest bytes
// as allocation lengths. Typed Bollard APIs remain responsible for control calls.
// Engine contract: moby/api/server/router/container/exec.go postContainerExecStart.
async fn start_raw(
    socket: &str,
    exec_id: &str,
    major: usize,
    minor: usize,
) -> Result<(UnixStream, Vec<u8>), PtyError> {
    let mut stream = UnixStream::connect(socket)
        .await
        .map_err(|_| PtyError::EngineUnavailable)?;
    let request = format!(
        "POST /v{major}.{minor}/exec/{exec_id}/start HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: tcp\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{START_BODY}",
        START_BODY.len()
    );
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|_| PtyError::Io)?;
    let pending = read_upgrade(&mut stream).await?;
    Ok((stream, pending))
}

async fn read_upgrade(stream: &mut UnixStream) -> Result<Vec<u8>, PtyError> {
    let mut bytes = Vec::with_capacity(HEADER_BYTES + 1024);
    let mut chunk = [0_u8; 1024];
    loop {
        let count = stream.read(&mut chunk).await.map_err(|_| PtyError::Io)?;
        if count == 0 {
            return Err(PtyError::InvalidResponse);
        }
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(end) = bytes.windows(4).position(|value| value == b"\r\n\r\n") {
            if end + 4 > HEADER_BYTES {
                return Err(PtyError::InvalidResponse);
            }
            validate_upgrade(&bytes[..end])?;
            return Ok(bytes.split_off(end + 4));
        }
        if bytes.len() >= HEADER_BYTES {
            return Err(PtyError::InvalidResponse);
        }
    }
}

fn validate_upgrade(header: &[u8]) -> Result<(), PtyError> {
    let header = std::str::from_utf8(header).map_err(|_| PtyError::InvalidResponse)?;
    let mut lines = header.split("\r\n");
    if !lines
        .next()
        .is_some_and(|line| line.starts_with("HTTP/1.1 101 "))
    {
        return Err(PtyError::InvalidResponse);
    }
    let mut connection = false;
    let mut upgrade = false;
    let mut raw = false;
    for line in lines {
        let (key, value) = line.split_once(':').ok_or(PtyError::InvalidResponse)?;
        let value = value.trim();
        if key.eq_ignore_ascii_case("connection") {
            if connection || !value.eq_ignore_ascii_case("upgrade") {
                return Err(PtyError::InvalidResponse);
            }
            connection = true;
        } else if key.eq_ignore_ascii_case("upgrade") {
            if upgrade || !value.eq_ignore_ascii_case("tcp") {
                return Err(PtyError::InvalidResponse);
            }
            upgrade = true;
        } else if key.eq_ignore_ascii_case("content-type") {
            if raw || !value.eq_ignore_ascii_case("application/vnd.docker.raw-stream") {
                return Err(PtyError::InvalidResponse);
            }
            raw = true;
        } else if key.eq_ignore_ascii_case("content-length")
            || key.eq_ignore_ascii_case("transfer-encoding")
        {
            return Err(PtyError::InvalidResponse);
        }
    }
    if connection && upgrade && raw {
        Ok(())
    } else {
        Err(PtyError::InvalidResponse)
    }
}

impl TerminalInput {
    /// Writes one bounded frame. Cancellation can leave a partial write; callers
    /// must close rather than retry such a frame, as the broker does on timeout.
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
        self.connection.check()?;
        if bytes.is_empty() || bytes.len() > MAX_INPUT_BYTES {
            return Err(PtyError::InvalidRequest);
        }
        match timeout_at(self.connection.io_deadline(), self.writer.write_all(bytes)).await {
            Ok(Ok(())) => self.connection.check(),
            result => {
                self.connection.close();
                Err(if result.is_err() {
                    PtyError::Deadline
                } else {
                    PtyError::Io
                })
            }
        }
    }

    pub async fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        self.connection.check()?;
        if !(MIN_COLUMNS..=MAX_COLUMNS).contains(&cols) || !(MIN_ROWS..=MAX_ROWS).contains(&rows) {
            return Err(PtyError::InvalidRequest);
        }
        let options = bollard::query_parameters::ResizeExecOptions {
            w: i32::from(cols),
            h: i32::from(rows),
        };
        match timeout_at(
            self.connection.io_deadline(),
            self.docker.resize_exec(&self.exec_id, options),
        )
        .await
        {
            Ok(Ok(())) => self.connection.check(),
            result => {
                self.connection.close();
                Err(if result.is_err() {
                    PtyError::Deadline
                } else {
                    PtyError::EngineUnavailable
                })
            }
        }
    }

    /// Idempotently revokes transport I/O. This is not an exec-process kill.
    pub async fn close(&mut self) -> Result<(), PtyError> {
        self.connection.close();
        Ok(())
    }
}

impl TerminalOutput {
    /// At most 8 KiB of raw TTY bytes; never interprets terminal content as a
    /// multiplex header. Cancellation before a successful read loses no bytes.
    pub async fn next(&mut self) -> Result<Option<Vec<u8>>, PtyError> {
        if self.connection.closed.load(Ordering::Acquire) {
            return Ok(None);
        }
        self.connection.check()?;
        if let Some(pending) = self.pending.take() {
            return Ok(Some(pending));
        }
        let mut bytes = vec![0_u8; OUTPUT_BYTES];
        match timeout_at(self.connection.deadline, self.reader.read(&mut bytes)).await {
            Ok(Ok(0)) => {
                self.connection.close();
                Ok(None)
            }
            Ok(Ok(count)) => {
                self.connection.check()?;
                bytes.truncate(count);
                Ok(Some(bytes))
            }
            result => {
                let already_closed = self.connection.closed.load(Ordering::Acquire);
                self.connection.close();
                if already_closed {
                    Ok(None)
                } else {
                    Err(if result.is_err() {
                        PtyError::Deadline
                    } else {
                        PtyError::Io
                    })
                }
            }
        }
    }
}

impl Drop for TerminalInput {
    fn drop(&mut self) {
        self.connection.close();
    }
}

impl Drop for TerminalOutput {
    fn drop(&mut self) {
        self.connection.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPGRADE: &[u8] = b"HTTP/1.1 101 UPGRADED\r\nContent-Type: application/vnd.docker.raw-stream\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n";

    fn pair() -> (AttachedTerminal, UnixStream) {
        let (client, server) = UnixStream::pair().unwrap();
        let docker = Docker::connect_with_unix("/dev/null", 1, API_DEFAULT_VERSION).unwrap();
        let terminal = connected(
            client,
            Vec::new(),
            docker,
            "a".repeat(64),
            Instant::now() + Duration::from_secs(30),
        )
        .unwrap();
        (terminal, server)
    }

    #[test]
    fn only_local_absolute_engine_sockets_are_accepted() {
        assert_eq!(engine_socket(None).unwrap(), "/var/run/docker.sock");
        assert_eq!(
            engine_socket(Some("unix:///run/docker.sock")).unwrap(),
            "/run/docker.sock"
        );
        for invalid in [
            "",
            "tcp://localhost:2375",
            "ssh://host",
            "unix://relative",
            "unix:///run/../other",
            "unix:///run/x?query",
            "unix:///run/x\n",
        ] {
            assert_eq!(engine_socket(Some(invalid)), Err(PtyError::Configuration));
        }
    }

    #[test]
    fn exec_is_fixed_unprivileged_and_limits_survive_the_interactive_shell() {
        let config = exec_config();
        assert_eq!(config.user.as_deref(), Some("10001:10001"));
        assert_eq!(config.working_dir.as_deref(), Some("/work"));
        assert_eq!(config.privileged, Some(false));
        assert_eq!(config.tty, Some(true));
        assert_eq!(config.cmd.unwrap(), ["/bin/sh", "-c", SHELL]);
        assert!(SHELL.ends_with("&& exec /bin/sh -i"));
        assert!(SHELL.find("-S -t").unwrap() < SHELL.find("-H -t").unwrap());
        assert!(SHELL.find("-S -f").unwrap() < SHELL.find("-H -f").unwrap());
    }

    #[test]
    fn upgrade_requires_raw_tty_and_never_accepts_an_error_or_multiplexed_body() {
        assert!(validate_upgrade(&UPGRADE[..UPGRADE.len() - 4]).is_ok());
        for header in [
            "HTTP/1.1 200 OK\r\nConnection: Upgrade\r\nUpgrade: tcp\r\nContent-Type: application/vnd.docker.raw-stream",
            "HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\nContent-Type: application/vnd.docker.multiplexed-stream",
            "HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp",
            "HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\nContent-Type: application/vnd.docker.raw-stream\r\nContent-Length: 100",
        ] {
            assert_eq!(
                validate_upgrade(header.as_bytes()),
                Err(PtyError::InvalidResponse)
            );
        }
    }

    #[tokio::test]
    async fn upgrade_preserves_initial_binary_tty_bytes_without_frame_decoding() {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        // In a multiplex decoder these bytes announce an enormous frame. For a
        // TTY they are just eight bytes and must be delivered immediately.
        let raw = [0, 0, 0, 0, 255, 255, 255, 255];
        let mut response = UPGRADE.to_vec();
        response.extend_from_slice(&raw);
        server.write_all(&response).await.unwrap();
        assert_eq!(read_upgrade(&mut client).await.unwrap(), raw);
    }

    #[tokio::test]
    async fn upgrade_rejects_oversized_or_incomplete_headers() {
        let (mut client, mut server) = UnixStream::pair().unwrap();
        server.write_all(&vec![b'a'; HEADER_BYTES]).await.unwrap();
        assert_eq!(
            read_upgrade(&mut client).await,
            Err(PtyError::InvalidResponse)
        );
        let (mut client, mut server) = UnixStream::pair().unwrap();
        server
            .write_all(b"HTTP/1.1 101 UPGRADED\r\n")
            .await
            .unwrap();
        drop(server);
        assert_eq!(
            read_upgrade(&mut client).await,
            Err(PtyError::InvalidResponse)
        );
    }

    #[tokio::test]
    async fn raw_output_is_bounded_and_input_and_resize_reject_outside_protocol_limits() {
        let (mut terminal, mut peer) = pair();
        let data = vec![0; OUTPUT_BYTES + 17];
        let (written, received) = tokio::join!(peer.write_all(&data), async {
            let mut received = Vec::new();
            while received.len() < OUTPUT_BYTES + 17 {
                let chunk = terminal.output.next().await.unwrap().unwrap();
                assert!(chunk.len() <= OUTPUT_BYTES);
                received.extend_from_slice(&chunk);
            }
            received
        });
        written.unwrap();
        assert_eq!(received, data);
        terminal
            .input
            .write(b"benign fixture text\n")
            .await
            .unwrap();
        let mut received = [0; 20];
        peer.read_exact(&mut received).await.unwrap();
        assert_eq!(&received, b"benign fixture text\n");
        assert_eq!(
            terminal.input.write(&vec![0; MAX_INPUT_BYTES + 1]).await,
            Err(PtyError::InvalidRequest)
        );
        assert_eq!(
            terminal.input.resize(0, 24).await,
            Err(PtyError::InvalidRequest)
        );
        assert_eq!(
            terminal.input.resize(80, MAX_ROWS + 1).await,
            Err(PtyError::InvalidRequest)
        );
    }

    #[tokio::test]
    async fn close_wakes_a_blocked_read_and_prevents_subsequent_input() {
        let (mut terminal, mut peer) = pair();
        let (read, closed) = tokio::join!(terminal.output.next(), terminal.input.close());
        assert_eq!(read.unwrap(), None);
        assert_eq!(closed, Ok(()));
        assert_eq!(terminal.input.write(b"text").await, Err(PtyError::Closed));
        assert_eq!(terminal.input.close().await, Ok(()));
        let mut byte = [0];
        assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn dropping_either_half_revokes_the_other_direction() {
        let (terminal, mut peer) = pair();
        let AttachedTerminal { input, mut output } = terminal;
        drop(input);
        assert_eq!(output.next().await.unwrap(), None);
        let mut byte = [0];
        assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
        let (terminal, _) = pair();
        let AttachedTerminal { mut input, output } = terminal;
        drop(output);
        assert_eq!(input.write(b"text").await, Err(PtyError::Closed));
    }

    #[tokio::test]
    async fn deadline_revokes_connection_and_cancellation_preserves_unread_output() {
        let (mut terminal, mut peer) = pair();
        assert!(
            timeout(Duration::from_millis(1), terminal.output.next())
                .await
                .is_err()
        );
        peer.write_all(b"still readable").await.unwrap();
        assert_eq!(
            terminal.output.next().await.unwrap().unwrap(),
            b"still readable"
        );
        drop(terminal);
        let (client, mut peer) = UnixStream::pair().unwrap();
        let docker = Docker::connect_with_unix("/dev/null", 1, API_DEFAULT_VERSION).unwrap();
        let mut terminal =
            connected(client, Vec::new(), docker, "a".repeat(64), Instant::now()).unwrap();
        assert_eq!(terminal.input.write(b"text").await, Err(PtyError::Deadline));
        let mut byte = [0];
        assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn public_types_and_io_futures_are_send() {
        fn assert_send<T: Send>(_: T) {}
        fn assert_send_type<T: Send>() {}
        assert_send_type::<AttachedTerminal>();
        assert_send_type::<PtyError>();
        assert_send(attach(Uuid::nil(), "invalid"));
        let (mut terminal, _) = pair();
        assert_send(terminal.input.write(b"text"));
        assert_send(terminal.input.resize(80, 24));
        assert_send(terminal.input.close());
        assert_send(terminal.output.next());
    }

    /// Explicit opt-in: provisions and removes only a unique disposable fixture.
    /// Run with DOCKER_HOST pointing to the local engine used by the provider CLI.
    #[tokio::test]
    #[ignore = "requires the pinned local Docker image and disposable lab runtime"]
    async fn real_engine_fixed_shell_smoke() {
        struct Cleanup(crate::Container);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = self.0.cleanup();
            }
        }
        let scenario = crate::Scenario::load(include_str!(
            "../../../content/programs/cncf/cks/labs/binary-integrity.json"
        ))
        .unwrap();
        let attempt = Uuid::new_v4();
        let deadline = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 90;
        let cleanup = Cleanup(crate::Container { id: attempt });
        crate::Container::ensure(&scenario, attempt, deadline).unwrap();
        let registered = cleanup
            .0
            .verified_terminal_runtime(&scenario, deadline)
            .unwrap();
        let mut terminal = attach(attempt, &registered.container_id).await.unwrap();
        terminal.input.resize(100, 30).await.unwrap();
        terminal.input.write(b"stty -echo; printf '\\nPTY_PROOF_BEGIN\\n'; id -u; id -g; pwd; ulimit -H -t; ulimit -H -f; stty size; printf 'PTY_PROOF_END\\n'\n").await.unwrap();
        let proof = timeout(Duration::from_secs(10), async {
            let mut received = Vec::new();
            loop {
                received.extend_from_slice(&terminal.output.next().await.unwrap().unwrap());
                assert!(received.len() <= 16 * 1024);
                if received
                    .windows(b"\r\nPTY_PROOF_END\r\n".len())
                    .any(|part| part == b"\r\nPTY_PROOF_END\r\n")
                {
                    break received;
                }
            }
        })
        .await
        .unwrap();
        let proof = String::from_utf8(proof).unwrap();
        assert!(proof.contains("PTY_PROOF_BEGIN\r\n10001\r\n10001\r\n/work\r\n60\r\n16384\r\n30 100\r\nPTY_PROOF_END\r\n"), "fixed guest proof did not match");
        terminal.input.close().await.unwrap();
        assert_eq!(
            terminal.input.write(b"ignored").await,
            Err(PtyError::Closed)
        );
        assert_eq!(terminal.output.next().await.unwrap(), None);
        cleanup.0.cleanup().unwrap();
    }
}

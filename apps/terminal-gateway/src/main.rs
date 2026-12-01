//! Browser transport. Runtime access and database authority stay in the broker.

use axum::{
    Router,
    extract::{
        State,
        ws::{
            CloseFrame, Message, WebSocket, WebSocketUpgrade, rejection::WebSocketUpgradeRejection,
        },
    },
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use learning_telemetry::{TerminalMetrics, TerminalOutcome, TerminalPhase, TerminalTelemetry};
use std::{
    env,
    error::Error,
    io,
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use terminal_local::{Origin, Packet, read_packet, write_packet};
use terminal_protocol::{
    ClientControl, CloseReason, MAX_INPUT_FRAME_BYTES, MAX_OUTPUT_FRAME_BYTES, SUBPROTOCOL,
    ServerControl, WEBSOCKET_PATH, decode_client_control, decode_input, decode_output,
    decode_server_control,
};
use tokio::{
    net::{TcpListener, UnixStream},
    sync::{Semaphore, watch},
    time::timeout,
};

const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);
const SOCKET_LIMIT: usize = 64;

#[derive(Clone)]
struct Gateway {
    origin: HeaderValue,
    broker_path: Arc<PathBuf>,
    broker_uid: u32,
    sockets: Arc<Semaphore>,
    metrics: TerminalMetrics,
    shutdown: watch::Receiver<bool>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let telemetry = TerminalTelemetry::from_environment("terminal-gateway");
    let telemetry_enabled = telemetry.enabled();
    let (shutdown_sender, shutdown) = watch::channel(false);
    let allow_loopback_http = match env::var("LAB_TERMINAL_ALLOW_LOOPBACK_HTTP").as_deref() {
        Ok("true") => true,
        Ok("false") | Err(env::VarError::NotPresent) => false,
        _ => return Err("LAB_TERMINAL_ALLOW_LOOPBACK_HTTP must be true or false".into()),
    };
    let origin = Origin::parse(&env::var("LAB_TERMINAL_ORIGIN")?, allow_loopback_http)?;
    let broker_path = PathBuf::from(env::var("LAB_TERMINAL_BROKER_SOCKET")?);
    if !broker_path.is_absolute() {
        return Err("LAB_TERMINAL_BROKER_SOCKET must be absolute".into());
    }
    let sockets = Arc::new(Semaphore::new(SOCKET_LIMIT));
    let gateway = Gateway {
        origin: HeaderValue::from_str(origin.as_str())?,
        broker_path: Arc::new(broker_path),
        broker_uid: env::var("LAB_TERMINAL_BROKER_UID")?.parse()?,
        sockets: sockets.clone(),
        metrics: telemetry.instrument(),
        shutdown,
    };
    let address: SocketAddr = env::var("LAB_TERMINAL_GATEWAY_ADDR")?.parse()?;
    if !address.ip().is_loopback() {
        return Err("LAB_TERMINAL_GATEWAY_ADDR must be on loopback".into());
    }
    let listener = TcpListener::bind(address).await?;
    let app = Router::new()
        .route(WEBSOCKET_PATH, get(upgrade))
        .with_state(gateway);
    println!("Listening on {}", listener.local_addr()?);
    let server = axum::serve(listener, app);
    let server_result = if telemetry_enabled {
        server
            .with_graceful_shutdown(process_shutdown(shutdown_sender.clone()))
            .await
    } else {
        server.await
    };
    if telemetry_enabled {
        shutdown_sender.send_replace(true);
        drain_sockets(sockets, SOCKET_LIMIT).await;
    }
    telemetry.shutdown().await;
    server_result?;
    Ok(())
}

async fn drain_sockets(sockets: Arc<Semaphore>, limit: usize) {
    let Ok(limit) = u32::try_from(limit) else {
        return;
    };
    if let Ok(Ok(permits)) = timeout(DRAIN_TIMEOUT, sockets.acquire_many_owned(limit)).await {
        drop(permits);
    }
}

async fn process_shutdown(shutdown: watch::Sender<bool>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    shutdown.send_replace(true);
}

fn without_cache(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

async fn upgrade(
    State(gateway): State<Gateway>,
    uri: Uri,
    headers: HeaderMap,
    request: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let started = Instant::now();
    let mut origins = headers.get_all(header::ORIGIN).iter();
    if origins.next() != Some(&gateway.origin) || origins.next().is_some() {
        return upgrade_response(
            &gateway.metrics,
            started,
            TerminalOutcome::Denied,
            StatusCode::FORBIDDEN.into_response(),
        );
    }
    if uri.query().is_some() {
        return upgrade_response(
            &gateway.metrics,
            started,
            TerminalOutcome::Invalid,
            StatusCode::BAD_REQUEST.into_response(),
        );
    }
    let request = match request {
        Ok(request) => request.protocols([SUBPROTOCOL]),
        Err(error) => {
            return upgrade_response(
                &gateway.metrics,
                started,
                TerminalOutcome::Invalid,
                error.into_response(),
            );
        }
    };
    if request.selected_protocol().is_none() {
        return upgrade_response(
            &gateway.metrics,
            started,
            TerminalOutcome::Invalid,
            StatusCode::BAD_REQUEST.into_response(),
        );
    }
    let Ok(permit) = gateway.sockets.clone().try_acquire_owned() else {
        let mut response = without_cache(StatusCode::TOO_MANY_REQUESTS.into_response());
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
        gateway.metrics.record(
            TerminalPhase::GatewayUpgrade,
            TerminalOutcome::Capacity,
            started.elapsed(),
        );
        return response;
    };
    let metrics = gateway.metrics.clone();
    let response = without_cache(
        request
            .read_buffer_size(8192)
            .write_buffer_size(0)
            .max_write_buffer_size(MAX_OUTPUT_FRAME_BYTES * 2)
            .max_frame_size(MAX_INPUT_FRAME_BYTES)
            .max_message_size(MAX_INPUT_FRAME_BYTES)
            .on_upgrade(move |socket| async move {
                let _permit = permit;
                bridge(socket, gateway).await;
            }),
    );
    metrics.record(
        TerminalPhase::GatewayUpgrade,
        TerminalOutcome::Accepted,
        started.elapsed(),
    );
    response
}

fn upgrade_response(
    metrics: &TerminalMetrics,
    started: Instant,
    outcome: TerminalOutcome,
    response: Response,
) -> Response {
    metrics.record(TerminalPhase::GatewayUpgrade, outcome, started.elapsed());
    without_cache(response)
}

async fn connect_broker(gateway: &Gateway) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(gateway.broker_path.as_ref()).await?;
    if stream.peer_cred()?.uid() != gateway.broker_uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unexpected terminal broker peer",
        ));
    }
    Ok(stream)
}

async fn authenticate(socket: &mut WebSocket, gateway: &Gateway) -> Result<UnixStream, BridgeEnd> {
    let first = match timeout(AUTH_TIMEOUT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => text,
        Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) => {
            return Err(BridgeEnd::new(
                Some(CloseReason::InvalidFrame),
                TerminalOutcome::Disconnected,
            ));
        }
        Ok(Some(Ok(_))) => {
            return Err(BridgeEnd::new(
                Some(CloseReason::InvalidFrame),
                TerminalOutcome::Invalid,
            ));
        }
        Ok(None) => {
            return Err(BridgeEnd::new(
                Some(CloseReason::AuthorizationFailed),
                TerminalOutcome::Disconnected,
            ));
        }
        Err(_) => {
            return Err(BridgeEnd::new(
                Some(CloseReason::AuthorizationFailed),
                TerminalOutcome::Denied,
            ));
        }
    };
    if !matches!(
        decode_client_control(first.as_bytes()),
        Ok(ClientControl::Authenticate { .. })
    ) {
        return Err(BridgeEnd::new(
            Some(CloseReason::InvalidFrame),
            TerminalOutcome::Invalid,
        ));
    }
    let mut stream = timeout(CONNECT_TIMEOUT, connect_broker(gateway))
        .await
        .map_err(|_| BridgeEnd::service_error())?
        .map_err(|_| BridgeEnd::service_error())?;
    let packet = Packet::Text(first.as_bytes().to_owned());
    timeout(CONNECT_TIMEOUT, write_packet(&mut stream, &packet))
        .await
        .map_err(|_| BridgeEnd::service_error())?
        .map_err(|error| BridgeEnd::new(Some(CloseReason::ServiceFailure), io_outcome(&error)))?;
    Ok(stream)
}

struct BridgeEnd {
    reason: Option<CloseReason>,
    outcome: TerminalOutcome,
}

impl BridgeEnd {
    fn new(reason: Option<CloseReason>, outcome: TerminalOutcome) -> Self {
        Self { reason, outcome }
    }

    fn service_error() -> Self {
        Self::new(
            Some(CloseReason::ServiceFailure),
            TerminalOutcome::ServiceError,
        )
    }
}

struct FrameObservation {
    metrics: TerminalMetrics,
    phase: TerminalPhase,
    started: Option<Instant>,
}

impl FrameObservation {
    fn new(metrics: TerminalMetrics, phase: TerminalPhase, started: Instant) -> Self {
        Self {
            metrics,
            phase,
            started: Some(started),
        }
    }

    fn complete(mut self, outcome: TerminalOutcome) {
        if let Some(started) = self.started.take() {
            self.metrics.record(self.phase, outcome, started.elapsed());
        }
    }
}

impl Drop for FrameObservation {
    fn drop(&mut self) {
        if let Some(started) = self.started.take() {
            // Selection can cancel an awaited write when the opposite half terminates.
            self.metrics
                .record(self.phase, TerminalOutcome::Disconnected, started.elapsed());
        }
    }
}

fn attach_outcome(reason: CloseReason) -> TerminalOutcome {
    match reason {
        CloseReason::AuthorizationFailed => TerminalOutcome::Denied,
        CloseReason::Unavailable | CloseReason::ShellExited => TerminalOutcome::Unavailable,
        CloseReason::AttemptExpired => TerminalOutcome::Expired,
        CloseReason::InvalidFrame => TerminalOutcome::Invalid,
        CloseReason::ServiceFailure => TerminalOutcome::ServiceError,
    }
}

fn transport_outcome(reason: CloseReason) -> TerminalOutcome {
    match reason {
        CloseReason::AuthorizationFailed => TerminalOutcome::Denied,
        CloseReason::Unavailable => TerminalOutcome::Unavailable,
        CloseReason::AttemptExpired => TerminalOutcome::Expired,
        CloseReason::InvalidFrame => TerminalOutcome::Invalid,
        CloseReason::ServiceFailure => TerminalOutcome::ServiceError,
        CloseReason::ShellExited => TerminalOutcome::ShellExited,
    }
}

fn io_outcome(error: &io::Error) -> TerminalOutcome {
    match error.kind() {
        io::ErrorKind::BrokenPipe
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::NotConnected
        | io::ErrorKind::UnexpectedEof => TerminalOutcome::Disconnected,
        _ => TerminalOutcome::ServiceError,
    }
}

fn close_frame(reason: CloseReason) -> Message {
    let code = match reason {
        CloseReason::AuthorizationFailed => 4401,
        CloseReason::Unavailable => 4409,
        CloseReason::AttemptExpired => 4410,
        CloseReason::InvalidFrame => 1008,
        CloseReason::ServiceFailure => 1011,
        CloseReason::ShellExited => 1000,
    };
    Message::Close(Some(CloseFrame {
        code,
        reason: "".into(),
    }))
}

async fn bridge(mut socket: WebSocket, gateway: Gateway) {
    let attach_started = Instant::now();
    let authentication = tokio::select! {
        biased;
        _ = shutdown_requested(gateway.shutdown.clone()) => {
            gateway.metrics.record(
                TerminalPhase::GatewayAttach,
                TerminalOutcome::Shutdown,
                attach_started.elapsed(),
            );
            return;
        }
        result = authenticate(&mut socket, &gateway) => result,
    };
    let stream = match authentication {
        Ok(stream) => stream,
        Err(ended) => {
            gateway.metrics.record(
                TerminalPhase::GatewayAttach,
                ended.outcome,
                attach_started.elapsed(),
            );
            if let Some(reason) = ended.reason {
                let _ = timeout(CLOSE_TIMEOUT, socket.send(close_frame(reason))).await;
            }
            return;
        }
    };
    let (mut from_broker, mut to_broker) = stream.into_split();
    let (mut to_browser, mut from_browser) = socket.split();
    let attached = AtomicBool::new(false);
    let transport_started = OnceLock::new();
    let browser = async {
        while let Some(message) = from_browser.next().await {
            let (packet, input_observation) = match message {
                Ok(Message::Text(text))
                    if attached.load(Ordering::Relaxed)
                        && matches!(
                            decode_client_control(text.as_bytes()),
                            Ok(ClientControl::Resize { .. } | ClientControl::Detach {})
                        ) =>
                {
                    (Packet::Text(text.as_bytes().to_owned()), None)
                }
                Ok(Message::Binary(bytes)) if attached.load(Ordering::Relaxed) => {
                    let started = Instant::now();
                    if decode_input(&bytes).is_err() {
                        return BridgeEnd::new(
                            Some(CloseReason::InvalidFrame),
                            TerminalOutcome::Invalid,
                        );
                    }
                    (
                        Packet::Binary(bytes.to_vec()),
                        Some(FrameObservation::new(
                            gateway.metrics.clone(),
                            TerminalPhase::GatewayInput,
                            started,
                        )),
                    )
                }
                Ok(Message::Ping(_) | Message::Pong(_)) => continue,
                Ok(Message::Close(_)) => {
                    return BridgeEnd::new(None, TerminalOutcome::Disconnected);
                }
                Err(_) => {
                    return BridgeEnd::new(
                        Some(CloseReason::InvalidFrame),
                        TerminalOutcome::Disconnected,
                    );
                }
                _ => {
                    return BridgeEnd::new(
                        Some(CloseReason::InvalidFrame),
                        TerminalOutcome::Invalid,
                    );
                }
            };
            let forwarded = timeout(IO_TIMEOUT, write_packet(&mut to_broker, &packet)).await;
            let outcome = match &forwarded {
                Ok(Ok(())) => TerminalOutcome::Forwarded,
                Ok(Err(error)) => io_outcome(error),
                Err(_) => TerminalOutcome::ServiceError,
            };
            if let Some(observation) = input_observation {
                observation.complete(outcome);
            }
            if !matches!(forwarded, Ok(Ok(()))) {
                return BridgeEnd::new(Some(CloseReason::ServiceFailure), outcome);
            }
        }
        BridgeEnd::new(None, TerminalOutcome::Disconnected)
    };
    let broker = async {
        let mut announced = false;
        loop {
            let packet = if announced {
                read_packet(&mut from_broker).await
            } else {
                match timeout(AUTH_TIMEOUT, read_packet(&mut from_broker)).await {
                    Ok(result) => result,
                    Err(_) => return BridgeEnd::service_error(),
                }
            };
            let (message, closed, output_observation) = match packet {
                Ok(Some(Packet::Text(bytes))) => {
                    let closed = match decode_server_control(&bytes) {
                        Ok(ServerControl::Attached { .. }) if !announced => {
                            announced = true;
                            None
                        }
                        Ok(ServerControl::Closed { code }) => Some(code),
                        Ok(ServerControl::Reset { .. } | ServerControl::State { .. })
                            if announced =>
                        {
                            None
                        }
                        _ => return BridgeEnd::service_error(),
                    };
                    let Ok(text) = String::from_utf8(bytes) else {
                        return BridgeEnd::service_error();
                    };
                    (Message::Text(text.into()), closed, None)
                }
                Ok(Some(Packet::Binary(bytes))) if announced => {
                    let started = Instant::now();
                    if decode_output(&bytes).is_err() {
                        return BridgeEnd::service_error();
                    }
                    (
                        Message::Binary(bytes.into()),
                        None,
                        Some(FrameObservation::new(
                            gateway.metrics.clone(),
                            TerminalPhase::GatewayOutput,
                            started,
                        )),
                    )
                }
                Ok(None) => {
                    return BridgeEnd::new(
                        Some(CloseReason::ServiceFailure),
                        TerminalOutcome::Disconnected,
                    );
                }
                Err(error) => {
                    return BridgeEnd::new(Some(CloseReason::ServiceFailure), io_outcome(&error));
                }
                _ => return BridgeEnd::service_error(),
            };
            let forwarded = timeout(IO_TIMEOUT, to_browser.send(message)).await;
            let outcome = match forwarded {
                Ok(Ok(())) => TerminalOutcome::Forwarded,
                Ok(Err(_)) => TerminalOutcome::Disconnected,
                Err(_) => TerminalOutcome::ServiceError,
            };
            if let Some(observation) = output_observation {
                observation.complete(outcome);
            }
            if outcome != TerminalOutcome::Forwarded {
                return BridgeEnd::new(None, outcome);
            }
            attached.store(announced, Ordering::Relaxed);
            if announced && transport_started.get().is_none() {
                gateway.metrics.record(
                    TerminalPhase::GatewayAttach,
                    TerminalOutcome::Attached,
                    attach_started.elapsed(),
                );
                let _ = transport_started.set(Instant::now());
            }
            if let Some(reason) = closed {
                let outcome = if announced {
                    transport_outcome(reason)
                } else {
                    attach_outcome(reason)
                };
                return BridgeEnd::new(Some(reason), outcome);
            }
        }
    };
    let ended = tokio::select! {
        biased;
        _ = shutdown_requested(gateway.shutdown.clone()) => BridgeEnd::new(None, TerminalOutcome::Shutdown),
        result = browser => result,
        result = broker => result,
    };
    if let Some(started) = transport_started.get() {
        gateway.metrics.record(
            TerminalPhase::GatewayTransport,
            ended.outcome,
            started.elapsed(),
        );
    } else {
        gateway.metrics.record(
            TerminalPhase::GatewayAttach,
            ended.outcome,
            attach_started.elapsed(),
        );
    }
    // Either half stopping cancels this connection. Partial packets are never resumed.
    drop(to_broker);
    drop(from_broker);
    if let Some(reason) = ended.reason {
        let _ = timeout(CLOSE_TIMEOUT, to_browser.send(close_frame(reason))).await;
    }
}

async fn shutdown_requested(mut requested: watch::Receiver<bool>) {
    if !*requested.borrow() {
        let _ = requested.wait_for(|value| *value).await;
    }
}

#[cfg(test)]
mod tests;

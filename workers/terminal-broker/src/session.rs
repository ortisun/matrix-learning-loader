use crate::{
    authority::{Authority, Grant},
    limits::{AUTH_BOUND, Bucket, IDLE_BOUND, IO_BOUND, RENEW_EVERY, bounded, within},
    retention::{OutputStep, Registry, Shell},
};
use learning_lab::pty;
use learning_telemetry::{TerminalMetrics, TerminalOutcome, TerminalPhase};
use std::{
    io,
    time::{Duration, Instant as StdInstant},
};
use terminal_local::{Packet, read_packet, write_packet};
use terminal_protocol::{
    ClientControl, CloseReason, ResetReason, ServerControl, TerminalState, decode_client_control,
    decode_input, encode_output,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::UnixStream,
    sync::{mpsc, watch},
    task::JoinHandle,
    time::Instant,
};

#[derive(Clone, Copy)]
enum End {
    Closed(CloseReason),
    TransportLost(Instant),
    Detached,
    Shutdown,
}

impl End {
    fn reason(self) -> CloseReason {
        match self {
            Self::Closed(reason) => reason,
            Self::TransportLost(_) => CloseReason::Unavailable,
            Self::Detached | Self::Shutdown => CloseReason::Unavailable,
        }
    }

    fn outcome(self) -> TerminalOutcome {
        match self {
            Self::Closed(reason) => outcome_for_reason(reason),
            Self::TransportLost(_) => TerminalOutcome::Disconnected,
            Self::Detached => TerminalOutcome::Detached,
            Self::Shutdown => TerminalOutcome::Shutdown,
        }
    }
}

fn outcome_for_reason(reason: CloseReason) -> TerminalOutcome {
    match reason {
        CloseReason::AuthorizationFailed => TerminalOutcome::Denied,
        CloseReason::Unavailable => TerminalOutcome::Unavailable,
        CloseReason::AttemptExpired => TerminalOutcome::Expired,
        CloseReason::InvalidFrame => TerminalOutcome::Invalid,
        CloseReason::ServiceFailure => TerminalOutcome::ServiceError,
        CloseReason::ShellExited => TerminalOutcome::ShellExited,
    }
}

fn successful_attach_outcome(reused: bool, reset: Option<ResetReason>) -> Option<TerminalOutcome> {
    match (reused, reset) {
        (false, None) => Some(TerminalOutcome::Attached),
        (false, Some(ResetReason::ShellRestarted)) => Some(TerminalOutcome::Restarted),
        (true, None) => Some(TerminalOutcome::Resumed),
        (true, Some(ResetReason::OutputUnavailable)) => Some(TerminalOutcome::ResumedWithReset),
        // These combinations cannot be produced by the broker. If that
        // invariant changes, omit the point until a canonical outcome exists.
        _ => None,
    }
}

fn is_transport_loss(kind: io::ErrorKind) -> bool {
    matches!(
        kind,
        io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::BrokenPipe
    )
}

struct Wire<W> {
    writer: W,
    healthy: bool,
    transport_lost: bool,
}

impl<W: AsyncWrite + Unpin> Wire<W> {
    async fn send(&mut self, packet: &Packet, authority: Instant) -> Result<(), CloseReason> {
        let result = bounded(authority, IO_BOUND, async {
            write_packet(&mut self.writer, packet)
                .await
                .map_err(|error| {
                    self.transport_lost = is_transport_loss(error.kind());
                    CloseReason::ServiceFailure
                })
        })
        .await;
        if result.is_err() {
            // A partial framed write is never followed by another packet. Its
            // output remains in the shell ring, so only a new socket may replay.
            self.healthy = false;
        }
        result
    }

    fn failure(&self, reason: CloseReason) -> End {
        if self.transport_lost {
            End::TransportLost(Instant::now())
        } else {
            End::Closed(reason)
        }
    }

    async fn control(
        &mut self,
        control: ServerControl,
        deadline: Instant,
    ) -> Result<(), CloseReason> {
        let bytes = serde_json::to_vec(&control).map_err(|_| CloseReason::ServiceFailure)?;
        self.send(&Packet::Text(bytes), deadline).await
    }

    async fn closed(&mut self, reason: CloseReason) {
        if self.healthy {
            let _ = self
                .control(
                    ServerControl::Closed { code: reason },
                    Instant::now() + Duration::from_millis(250),
                )
                .await;
        }
    }
}

/// Gateway framing is read once by one task. Loss is signaled separately from
/// queued input, so the driver discards those queued frames on observed loss.
struct Gateway {
    packets: mpsc::Receiver<Packet>,
    ended: watch::Receiver<Option<End>>,
    reader: JoinHandle<()>,
}

impl Gateway {
    fn new(mut reader: impl AsyncRead + Unpin + Send + 'static) -> Self {
        let (sender, packets) = mpsc::channel(2);
        let (notify, ended) = watch::channel(None);
        let reader = tokio::spawn(async move {
            loop {
                let end = match read_packet(&mut reader).await {
                    Ok(Some(packet)) => {
                        // A queued detach or malformed frame must not turn into
                        // resumable loss merely because EOF follows it quickly.
                        match &packet {
                            Packet::Binary(data) if decode_input(data).is_ok() => {}
                            Packet::Text(data) => match decode_client_control(data) {
                                Ok(ClientControl::Resize { .. }) => {}
                                Ok(ClientControl::Detach {}) => {
                                    notify.send_replace(Some(End::Detached));
                                    return;
                                }
                                _ => {
                                    notify
                                        .send_replace(Some(End::Closed(CloseReason::InvalidFrame)));
                                    return;
                                }
                            },
                            _ => {
                                notify.send_replace(Some(End::Closed(CloseReason::InvalidFrame)));
                                return;
                            }
                        }
                        if sender.send(packet).await.is_err() {
                            return;
                        }
                        continue;
                    }
                    Ok(None) => End::TransportLost(Instant::now()),
                    Err(error) if is_transport_loss(error.kind()) => {
                        End::TransportLost(Instant::now())
                    }
                    Err(_) => End::Closed(CloseReason::InvalidFrame),
                };
                notify.send_replace(Some(end));
                return;
            }
        });
        Self {
            packets,
            ended,
            reader,
        }
    }

    fn end(&self) -> Option<End> {
        *self.ended.borrow()
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

pub async fn serve(
    stream: UnixStream,
    authority: Authority,
    registry: Registry,
    mut stop: watch::Receiver<bool>,
    metrics: TerminalMetrics,
) {
    // The caller has already accepted a trusted peer and reserved socket capacity.
    // Failures before initialization belong to attach, never transport.
    let attach_started = StdInstant::now();
    let auth_deadline = Instant::now() + AUTH_BOUND;
    let (mut reader, writer) = stream.into_split();
    let mut wire = Wire {
        writer,
        healthy: true,
        transport_lost: false,
    };
    let authentication = within(auth_deadline, async {
        let packet = read_packet(&mut reader)
            .await
            .map_err(|_| CloseReason::InvalidFrame)?;
        let Some(Packet::Text(bytes)) = packet else {
            return Err(CloseReason::InvalidFrame);
        };
        let ClientControl::Authenticate { ticket, resume } =
            decode_client_control(&bytes).map_err(|_| CloseReason::InvalidFrame)?
        else {
            return Err(CloseReason::InvalidFrame);
        };
        Ok((authority.consume(&ticket, auth_deadline).await?, resume))
    });
    let authenticated = tokio::select! {
        biased;
        _ = stop.changed() => {
            metrics.record(TerminalPhase::BrokerAttach, TerminalOutcome::Shutdown, attach_started.elapsed());
            return;
        },
        result = authentication => result,
    };
    let (mut grant, resume) = match authenticated {
        Ok(value) => value,
        Err(reason) => {
            let reason = if reason == CloseReason::AttemptExpired {
                CloseReason::AuthorizationFailed
            } else {
                reason
            };
            wire.closed(reason).await;
            metrics.record(
                TerminalPhase::BrokerAttach,
                outcome_for_reason(reason),
                attach_started.elapsed(),
            );
            return;
        }
    };
    let (retained, _registration) = match registry.checkout(&grant) {
        Ok(value) => value,
        Err(reason) => {
            wire.closed(reason).await;
            metrics.record(
                TerminalPhase::BrokerAttach,
                outcome_for_reason(reason),
                attach_started.elapsed(),
            );
            return;
        }
    };
    let reused = retained.is_some();
    let mut shell = match retained {
        Some(shell) => shell,
        None => {
            // Fresh shells retain 0053's committed, single-use I/O admission.
            let attached = match authority.admit(&grant, auth_deadline).await {
                Ok(admission) => {
                    admission
                        .run(async {
                            pty::attach(grant.attempt, &grant.container)
                                .await
                                .map_err(|_| CloseReason::Unavailable)
                        })
                        .await
                }
                Err(reason) => Err(reason),
            };
            match attached {
                Ok(terminal) => Shell::new(terminal),
                Err(reason) => {
                    let _ = authority.release(&grant).await;
                    wire.closed(reason).await;
                    metrics.record(
                        TerminalPhase::BrokerAttach,
                        outcome_for_reason(reason),
                        attach_started.elapsed(),
                    );
                    return;
                }
            }
        }
    };
    // Resume never trusts the cursor as authority. Both reused and new shells
    // revalidate the fresh writer before exposing output or accepting input.
    match authority.renew(&grant, auth_deadline).await {
        Ok(deadline) => grant.deadline = deadline,
        Err(reason) => {
            drop(shell);
            let _ = authority.release(&grant).await;
            wire.closed(reason).await;
            metrics.record(
                TerminalPhase::BrokerAttach,
                outcome_for_reason(reason),
                attach_started.elapsed(),
            );
            return;
        }
    }
    let (offset, reset) = if reused {
        let (offset, unavailable) = shell.resume(resume);
        (
            offset,
            unavailable.then_some(ResetReason::OutputUnavailable),
        )
    } else {
        (0, resume.map(|_| ResetReason::ShellRestarted))
    };
    let initialization_deadline = auth_deadline.min(grant.deadline);
    let initialized = async {
        wire.control(
            ServerControl::Attached {
                connection_id: grant.connection,
                terminal_generation: shell.generation,
                attempt_expires_at: grant.expires_at.clone(),
            },
            initialization_deadline,
        )
        .await?;
        if let Some(reason) = reset {
            wire.control(
                ServerControl::Reset {
                    terminal_generation: shell.generation,
                    reason,
                },
                initialization_deadline,
            )
            .await?;
        }
        wire.control(
            ServerControl::State {
                state: TerminalState::Connected,
            },
            initialization_deadline,
        )
        .await
    }
    .await;
    let end = match initialized {
        Err(reason) => {
            let outcome = if wire.transport_lost {
                TerminalOutcome::Disconnected
            } else {
                outcome_for_reason(reason)
            };
            metrics.record(
                TerminalPhase::BrokerAttach,
                outcome,
                attach_started.elapsed(),
            );
            // Initialization failures never enter the retention path.
            End::Closed(reason)
        }
        Ok(()) => {
            if let Some(outcome) = successful_attach_outcome(reused, reset) {
                metrics.record(
                    TerminalPhase::BrokerAttach,
                    outcome,
                    attach_started.elapsed(),
                );
            }
            let transport_started = StdInstant::now();
            let mut gateway = Gateway::new(reader);
            let end = drive(
                &authority,
                &mut grant,
                &mut shell,
                &mut wire,
                &mut gateway,
                &mut stop,
                offset,
            )
            .await;
            drop(gateway);
            metrics.record(
                TerminalPhase::BrokerTransport,
                end.outcome(),
                transport_started.elapsed(),
            );
            end
        }
    };
    if let End::TransportLost(lost_at) = end
        && lost_at < grant.deadline
        && !*stop.borrow()
    {
        registry
            .retain(shell, grant, authority, stop, lost_at)
            .await;
    } else {
        drop(shell);
        let _ = authority.release(&grant).await;
        wire.closed(end.reason()).await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn drive<W: AsyncWrite + Unpin>(
    authority: &Authority,
    grant: &mut Grant,
    shell: &mut Shell,
    wire: &mut Wire<W>,
    gateway: &mut Gateway,
    stop: &mut watch::Receiver<bool>,
    mut offset: u64,
) -> End {
    let mut renew_at = Instant::now() + RENEW_EVERY;
    let mut idle_at = Instant::now() + IDLE_BOUND;
    let mut bytes = Bucket::new(32 * 1024, 16 * 1024);
    let mut controls = Bucket::new(32, 16);
    let mut resizes = Bucket::new(8, 4);
    loop {
        if *stop.borrow() {
            return End::Shutdown;
        }
        let now = Instant::now();
        if now >= grant.deadline {
            return End::Closed(CloseReason::AttemptExpired);
        }
        if now >= idle_at {
            return End::Closed(CloseReason::Unavailable);
        }
        if let Some(end) = gateway.end() {
            return end;
        }
        if now >= renew_at {
            match authority.renew(grant, grant.deadline).await {
                Ok(deadline) => grant.deadline = deadline,
                Err(reason) => return End::Closed(reason),
            }
            renew_at = Instant::now() + RENEW_EVERY;
            continue;
        }
        let step = shell.output(offset);
        tokio::select! {
            // Fair input/output polling prevents a stream of tiny valid input
            // packets from starving replay. The inner operation select still
            // prioritizes loss/shutdown before polling any provider operation.
            _ = stop.changed() => return End::Shutdown,
            _ = gateway.ended.changed() => return gateway.end().unwrap_or(End::Closed(CloseReason::ServiceFailure)),
            _ = tokio::time::sleep_until(grant.deadline.min(idle_at).min(renew_at)) => continue,
            packet = gateway.packets.recv() => {
                let Some(packet) = packet else { return gateway.end().unwrap_or(End::Closed(CloseReason::ServiceFailure)) };
                // Cancel pending admissions/provider work as soon as loss is
                // observed; never replay that input on the next connection.
                let operation = async {
                    match packet {
                        Packet::Binary(data) => {
                            let payload = decode_input(&data).map_err(|_| CloseReason::InvalidFrame)?;
                            if !bytes.take(payload.len()) { return Err(CloseReason::InvalidFrame); }
                            let admission = authority.admit(grant, grant.deadline).await?;
                            admission.run(async { shell.input.write(payload).await.map_err(|_| CloseReason::ServiceFailure) }).await
                        }
                        Packet::Text(data) => {
                            if !controls.take(1) { return Err(CloseReason::InvalidFrame); }
                            match decode_client_control(&data) {
                                Ok(ClientControl::Resize { cols, rows }) if resizes.take(1) => {
                                    let admission = authority.admit(grant, grant.deadline).await?;
                                    admission.run(async { shell.input.resize(cols, rows).await.map_err(|_| CloseReason::ServiceFailure) }).await
                                }
                                Ok(ClientControl::Detach {}) => Err(CloseReason::Unavailable),
                                _ => Err(CloseReason::InvalidFrame),
                            }
                        }
                    }
                };
                let result = tokio::select! {
                    biased;
                    _ = stop.changed() => return End::Shutdown,
                    _ = gateway.ended.changed() => return gateway.end().unwrap_or(End::Closed(CloseReason::ServiceFailure)),
                    result = operation => result,
                };
                if let Err(reason) = result { return End::Closed(reason); }
                idle_at = Instant::now() + IDLE_BOUND;
            }
            step = async {
                if matches!(step, OutputStep::Wait) {
                    match shell.changed.changed().await {
                        Ok(()) => OutputStep::Wait,
                        Err(_) => OutputStep::Closed(CloseReason::ServiceFailure),
                    }
                } else { step }
            } => {
                let result = match step {
                    OutputStep::Reset(start) => {
                        offset = start;
                        wire.control(ServerControl::Reset { terminal_generation: shell.generation, reason: ResetReason::OutputUnavailable }, grant.deadline).await
                    }
                    OutputStep::Bytes(data) => {
                        let packet = match encode_output(shell.generation, offset, &data) {
                            Ok(packet) => Packet::Binary(packet),
                            Err(_) => return End::Closed(CloseReason::ServiceFailure),
                        };
                        let result = wire.send(&packet, grant.deadline).await;
                        if result.is_ok() { offset += data.len() as u64; }
                        result
                    }
                    OutputStep::Wait => continue,
                    OutputStep::Closed(reason) => return End::Closed(reason),
                };
                if let Err(reason) = result { return wire.failure(reason); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unexpected_transport_errors_allow_retention() {
        assert!(is_transport_loss(io::ErrorKind::BrokenPipe));
        assert!(is_transport_loss(io::ErrorKind::ConnectionReset));
        for kind in [
            io::ErrorKind::UnexpectedEof,
            io::ErrorKind::InvalidData,
            io::ErrorKind::TimedOut,
            io::ErrorKind::PermissionDenied,
        ] {
            assert!(!is_transport_loss(kind));
        }
    }

    #[test]
    fn close_reasons_have_bounded_terminal_outcomes() {
        for (reason, outcome) in [
            (CloseReason::AuthorizationFailed, TerminalOutcome::Denied),
            (CloseReason::Unavailable, TerminalOutcome::Unavailable),
            (CloseReason::AttemptExpired, TerminalOutcome::Expired),
            (CloseReason::InvalidFrame, TerminalOutcome::Invalid),
            (CloseReason::ServiceFailure, TerminalOutcome::ServiceError),
            (CloseReason::ShellExited, TerminalOutcome::ShellExited),
        ] {
            assert_eq!(outcome_for_reason(reason), outcome);
        }
    }

    #[test]
    fn successful_attach_outcomes_follow_shell_reuse_and_reset() {
        assert_eq!(
            successful_attach_outcome(false, None),
            Some(TerminalOutcome::Attached)
        );
        assert_eq!(
            successful_attach_outcome(true, None),
            Some(TerminalOutcome::Resumed)
        );
        assert_eq!(
            successful_attach_outcome(true, Some(ResetReason::OutputUnavailable)),
            Some(TerminalOutcome::ResumedWithReset)
        );
        assert_eq!(
            successful_attach_outcome(false, Some(ResetReason::ShellRestarted)),
            Some(TerminalOutcome::Restarted)
        );
        assert_eq!(
            successful_attach_outcome(false, Some(ResetReason::OutputUnavailable)),
            None
        );
        assert_eq!(
            successful_attach_outcome(true, Some(ResetReason::ShellRestarted)),
            None
        );
    }

    #[test]
    fn passive_end_classification_preserves_protocol_close_reasons() {
        for (end, reason, outcome) in [
            (
                End::TransportLost(Instant::now()),
                CloseReason::Unavailable,
                TerminalOutcome::Disconnected,
            ),
            (
                End::Detached,
                CloseReason::Unavailable,
                TerminalOutcome::Detached,
            ),
            (
                End::Shutdown,
                CloseReason::Unavailable,
                TerminalOutcome::Shutdown,
            ),
        ] {
            assert_eq!(end.reason(), reason);
            assert_eq!(end.outcome(), outcome);
        }
    }

    #[tokio::test]
    async fn explicit_detach_and_invalid_frame_win_over_following_eof() {
        for (packet, expected_reason, expected_outcome) in [
            (
                Packet::Text(br#"{"type":"detach"}"#.to_vec()),
                CloseReason::Unavailable,
                TerminalOutcome::Detached,
            ),
            (
                Packet::Binary(vec![0, 1]),
                CloseReason::InvalidFrame,
                TerminalOutcome::Invalid,
            ),
        ] {
            let (reader, mut writer) = tokio::io::duplex(1024);
            let mut gateway = Gateway::new(reader);
            write_packet(&mut writer, &packet).await.unwrap();
            drop(writer);
            gateway.ended.changed().await.unwrap();
            let end = gateway.end().expect("gateway end");
            assert_eq!(end.reason(), expected_reason);
            assert_eq!(end.outcome(), expected_outcome);
            assert!(gateway.packets.recv().await.is_none());
        }
    }

    #[tokio::test]
    async fn clean_loss_is_out_of_band_and_queued_input_is_not_a_replay_buffer() {
        let (reader, mut writer) = tokio::io::duplex(1024);
        let mut gateway = Gateway::new(reader);
        write_packet(&mut writer, &Packet::Binary(vec![1, b'x']))
            .await
            .unwrap();
        drop(writer);
        gateway.ended.changed().await.unwrap();
        assert!(matches!(gateway.end(), Some(End::TransportLost(_))));
        // The driver observes ended before packets; dropping the gateway throws
        // away this frame, and a resumed shell receives a fresh Gateway.
        assert!(gateway.packets.try_recv().is_ok());
        drop(gateway);
    }

    #[tokio::test]
    async fn binary_before_authentication_closes_without_provider_or_database_access() {
        let (broker, mut gateway) = UnixStream::pair().unwrap();
        let (_stop, stop) = watch::channel(false);
        let task = tokio::spawn(serve(
            broker,
            Authority::disconnected_fixture(),
            Registry::new(),
            stop,
            TerminalMetrics::default(),
        ));
        write_packet(&mut gateway, &Packet::Binary(vec![1, b'x']))
            .await
            .unwrap();
        let Some(Packet::Text(bytes)) =
            tokio::time::timeout(Duration::from_secs(2), read_packet(&mut gateway))
                .await
                .unwrap()
                .unwrap()
        else {
            panic!("expected typed denial")
        };
        assert_eq!(
            terminal_protocol::decode_server_control(&bytes).unwrap(),
            ServerControl::Closed {
                code: CloseReason::InvalidFrame
            }
        );
        task.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn silent_gateway_exhausts_one_authentication_budget() {
        let (broker, mut gateway) = UnixStream::pair().unwrap();
        let (_stop, stop) = watch::channel(false);
        let start = Instant::now();
        let task = tokio::spawn(serve(
            broker,
            Authority::disconnected_fixture(),
            Registry::new(),
            stop,
            TerminalMetrics::default(),
        ));
        let Some(Packet::Text(bytes)) = read_packet(&mut gateway).await.unwrap() else {
            panic!("expected typed denial")
        };
        assert_eq!(
            terminal_protocol::decode_server_control(&bytes).unwrap(),
            ServerControl::Closed {
                code: CloseReason::AuthorizationFailed
            }
        );
        assert_eq!(Instant::now() - start, AUTH_BOUND);
        task.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn blocked_output_stops_at_authority_and_poisoned_frame_is_not_reused() {
        let (writer, _unread_peer) = tokio::io::duplex(1);
        let mut wire = Wire {
            writer,
            healthy: true,
            transport_lost: false,
        };
        let start = Instant::now();
        let deadline = start + Duration::from_millis(50);
        let result = wire.send(&Packet::Text(b"{}".to_vec()), deadline).await;
        assert_eq!(result, Err(CloseReason::AttemptExpired));
        assert!(!wire.healthy);
        assert_eq!(Instant::now() - start, Duration::from_millis(50));
        wire.closed(CloseReason::AttemptExpired).await;
        assert_eq!(Instant::now() - start, Duration::from_millis(50));
    }
}

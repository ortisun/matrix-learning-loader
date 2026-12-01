mod authority;
mod limits;
mod retention;
mod session;
mod socket;

use authority::Authority;
use learning_telemetry::TerminalTelemetry;
use limits::MAX_SOCKETS;
use socket::{BoundSocket, Config};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{Semaphore, watch},
    task::JoinSet,
};

#[tokio::main]
async fn main() -> Result<(), &'static str> {
    let config = Config::read()?;
    let authority = Authority::connect(&config.database, config.host, config.origin).await?;
    let bound = BoundSocket::bind(&config.path).map_err(|_| "cannot bind private broker socket")?;
    let permits = Arc::new(Semaphore::new(MAX_SOCKETS));
    let (shutdown_tx, shutdown) = watch::channel(false);
    let registry = retention::Registry::new();
    let mut tasks = JoinSet::new();
    let mut termination = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|_| "cannot install termination handler")?;
    let telemetry = TerminalTelemetry::from_environment("terminal-broker");
    let terminal_metrics = telemetry.instrument();
    let outcome = loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break Ok(()),
            _ = termination.recv() => break Ok(()),
            completed = tasks.join_next(), if !tasks.is_empty() => {
                if completed.is_some_and(|result| result.is_err()) {
                    eprintln!("Terminal connection task stopped unexpectedly");
                }
            }
            accepted = bound.listener.accept() => {
                let (stream, _) = match accepted {
                    Ok(connection) => connection,
                    Err(_) => break Err("broker socket unavailable"),
                };
                let Ok(peer) = stream.peer_cred() else { continue };
                if peer.uid() != config.gateway_uid { continue; }
                let Ok(permit) = permits.clone().try_acquire_owned() else { continue };
                let authority = authority.clone();
                let registry = registry.clone();
                let shutdown = shutdown.clone();
                let terminal_metrics = terminal_metrics.clone();
                tasks.spawn(async move {
                    let _permit = permit;
                    session::serve(stream, authority, registry, shutdown, terminal_metrics).await;
                });
            }
        }
    };
    let _ = shutdown_tx.send(true);
    registry.shutdown();
    // Sessions close their provider handles; process termination remains bounded.
    if tokio::time::timeout(Duration::from_secs(5), async {
        while tasks.join_next().await.is_some() {}
    })
    .await
    .is_err()
    {
        tasks.abort_all();
        while tasks.join_next().await.is_some() {}
    }
    // Flush only after every bounded session cleanup has released its final metric.
    telemetry.shutdown().await;
    outcome
}

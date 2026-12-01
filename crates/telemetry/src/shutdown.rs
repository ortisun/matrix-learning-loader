use std::{io, time::Duration};
use tokio::{sync::watch, task::JoinHandle};

pub(super) struct Shutdown {
    requested: watch::Receiver<bool>,
    listener: JoinHandle<()>,
}

impl Shutdown {
    pub(super) fn install() -> io::Result<Self> {
        let (sender, requested) = watch::channel(false);
        #[cfg(unix)]
        let listener = {
            use tokio::signal::unix::{SignalKind, signal};
            let mut terminate = signal(SignalKind::terminate())?;
            let mut interrupt = signal(SignalKind::interrupt())?;
            tokio::spawn(async move {
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = interrupt.recv() => {}
                }
                sender.send_replace(true);
                // A repeated signal can stop a worker stuck inside a domain
                // dependency. The first signal only asks the worker to drain.
                let exit_code = tokio::select! {
                    _ = terminate.recv() => 143,
                    _ = interrupt.recv() => 130,
                };
                std::process::exit(exit_code);
            })
        };
        #[cfg(not(unix))]
        let listener = tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                sender.send_replace(true);
                if tokio::signal::ctrl_c().await.is_ok() {
                    std::process::exit(130);
                }
            }
        });
        Ok(Self {
            requested,
            listener,
        })
    }

    pub(super) fn requested(&self) -> bool {
        *self.requested.borrow()
    }

    pub(super) async fn sleep_or_shutdown(&self, duration: Duration) -> bool {
        let mut requested = self.requested.clone();
        tokio::select! {
            result = requested.wait_for(|flag| *flag) => {
                if result.is_ok() {
                    return true;
                }
                // A listener that ends before a notice must not turn the
                // queue poll into a busy loop.
                tokio::time::sleep(duration).await;
                false
            }
            _ = tokio::time::sleep(duration) => self.requested(),
        }
    }
}

impl Drop for Shutdown {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

use crate::{
    authority::{Authority, Grant},
    limits::{MAX_SOCKETS, RENEW_EVERY, RETENTION_BOUND, within},
};
use learning_lab::pty::{AttachedTerminal, TerminalInput, TerminalOutput};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
};
use terminal_protocol::{CloseReason, MAX_OUTPUT_BYTES, ResumeCursor};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, watch},
    task::{AbortHandle, JoinHandle},
    time::Instant,
};
use uuid::Uuid;

const RING_BYTES: usize = 256 * 1024;

/// Absolute byte offsets stay valid when older bytes leave the bounded ring.
#[derive(Default)]
struct Ring {
    bytes: VecDeque<u8>,
    end: u64,
}

impl Ring {
    fn start(&self) -> u64 {
        self.end - self.bytes.len() as u64
    }

    fn append(&mut self, bytes: &[u8]) -> Result<(), CloseReason> {
        if bytes.is_empty() || bytes.len() > MAX_OUTPUT_BYTES {
            return Err(CloseReason::ServiceFailure);
        }
        let end = self
            .end
            .checked_add(bytes.len() as u64)
            .ok_or(CloseReason::ServiceFailure)?;
        let excess = (self.bytes.len() + bytes.len()).saturating_sub(RING_BYTES);
        self.bytes.drain(..excess);
        self.bytes.extend(bytes);
        self.end = end;
        Ok(())
    }

    fn contains(&self, offset: u64) -> bool {
        (self.start()..=self.end).contains(&offset)
    }

    fn resume(&self, generation: Uuid, cursor: Option<ResumeCursor>) -> (u64, bool) {
        match cursor {
            Some(cursor)
                if cursor.terminal_generation == generation
                    && self.contains(cursor.next_output_offset) =>
            {
                (cursor.next_output_offset, false)
            }
            _ => (self.start(), true),
        }
    }

    fn chunk(&self, offset: u64) -> Vec<u8> {
        self.bytes
            .iter()
            .skip((offset - self.start()) as usize)
            .take(MAX_OUTPUT_BYTES)
            .copied()
            .collect()
    }
}

#[derive(Default)]
struct Output {
    ring: Ring,
    closed: Option<CloseReason>,
}

pub enum OutputStep {
    Reset(u64),
    Bytes(Vec<u8>),
    Wait,
    Closed(CloseReason),
}

/// The output task belongs to the shell, never to a particular gateway socket.
/// Dropping a shell revokes its input and aborts its bounded output pump.
pub struct Shell {
    pub input: TerminalInput,
    pub generation: Uuid,
    output: Arc<Mutex<Output>>,
    pub changed: watch::Receiver<()>,
    pump: JoinHandle<()>,
}

impl Shell {
    pub fn new(terminal: AttachedTerminal) -> Self {
        let output = Arc::new(Mutex::new(Output::default()));
        let (notify, changed) = watch::channel(());
        let pump = tokio::spawn(pump(terminal.output, output.clone(), notify));
        Self {
            input: terminal.input,
            generation: Uuid::new_v4(),
            output,
            changed,
            pump,
        }
    }

    pub fn healthy(&self) -> bool {
        self.output
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .closed
            .is_none()
            && !self.pump.is_finished()
    }

    pub fn resume(&self, cursor: Option<ResumeCursor>) -> (u64, bool) {
        let output = self
            .output
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        output.ring.resume(self.generation, cursor)
    }

    pub fn output(&self, offset: u64) -> OutputStep {
        let output = self
            .output
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !output.ring.contains(offset) {
            return OutputStep::Reset(output.ring.start());
        }
        if offset < output.ring.end {
            return OutputStep::Bytes(output.ring.chunk(offset));
        }
        match output.closed {
            Some(reason) => OutputStep::Closed(reason),
            None => OutputStep::Wait,
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

async fn pump(mut terminal: TerminalOutput, output: Arc<Mutex<Output>>, notify: watch::Sender<()>) {
    loop {
        let next = terminal.next().await;
        let done = {
            let mut output = output.lock().unwrap_or_else(|error| error.into_inner());
            let result = match next {
                Ok(Some(bytes)) => output.ring.append(&bytes),
                Ok(None) => Err(CloseReason::ShellExited),
                Err(_) => Err(CloseReason::ServiceFailure),
            };
            if let Err(reason) = result {
                output.closed = Some(reason);
            }
            output.closed.is_some()
        };
        notify.send_replace(());
        if done {
            return;
        }
    }
}

#[derive(PartialEq, Eq)]
struct Binding {
    runtime: Uuid,
    container: String,
    session: String,
}

impl Binding {
    fn from_grant(grant: &Grant) -> Self {
        Self {
            runtime: grant.runtime_generation,
            container: grant.container.clone(),
            session: grant.session_scope.clone(),
        }
    }
}

struct AbortOnDrop(AbortHandle);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Slot<T> {
    identity: Uuid,
    binding: Binding,
    deadline: Instant,
    shell: T,
    monitor: Option<AbortOnDrop>,
}

struct Store<T> {
    slots: HashMap<Uuid, Slot<T>>,
    active: HashMap<Uuid, Uuid>,
    stopped: bool,
}

impl<T> Default for Store<T> {
    fn default() -> Self {
        Self {
            slots: HashMap::new(),
            active: HashMap::new(),
            stopped: false,
        }
    }
}

impl<T> Store<T> {
    fn checkout(
        &mut self,
        attempt: Uuid,
        connection: Uuid,
        authority_deadline: Instant,
        binding: &Binding,
    ) -> Result<(Option<T>, Option<Slot<T>>), CloseReason> {
        if self.stopped {
            return Err(CloseReason::Unavailable);
        }
        // This runs under the registry lock, immediately before either mutation.
        // A grant may have expired while its checkout waited for that lock.
        if Instant::now() >= authority_deadline {
            return Err(CloseReason::AttemptExpired);
        }
        self.active.insert(attempt, connection);
        Ok(self.take(attempt, binding))
    }

    fn can_retain(&self, attempt: Uuid, connection: Uuid) -> bool {
        !self.stopped
            && self.active.get(&attempt) == Some(&connection)
            && !self.slots.contains_key(&attempt)
    }

    fn shorten(&mut self, attempt: Uuid, identity: Uuid, deadline: Instant) -> bool {
        let Some(slot) = self
            .slots
            .get_mut(&attempt)
            .filter(|slot| slot.identity == identity)
        else {
            return false;
        };
        slot.deadline = slot.deadline.min(deadline);
        true
    }

    fn remove_exact(&mut self, attempt: Uuid, identity: Uuid) -> Option<Slot<T>> {
        if self
            .slots
            .get(&attempt)
            .is_some_and(|slot| slot.identity == identity)
        {
            self.slots.remove(&attempt)
        } else {
            None
        }
    }

    fn take(&mut self, attempt: Uuid, binding: &Binding) -> (Option<T>, Option<Slot<T>>) {
        let Some(slot) = self.slots.remove(&attempt) else {
            return (None, None);
        };
        if self.stopped || slot.deadline <= Instant::now() || &slot.binding != binding {
            return (None, Some(slot));
        }
        // Dropping this monitor cannot affect any subsequent detach generation.
        drop(slot.monitor);
        (Some(slot.shell), None)
    }
}

#[derive(Clone)]
pub struct Registry {
    store: Arc<Mutex<Store<Shell>>>,
    monitors: Arc<Semaphore>,
}

/// A delayed disconnect from an expired writer cannot replace a newer shell.
pub struct Registration {
    registry: Registry,
    attempt: Uuid,
    connection: Uuid,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut store = self
            .registry
            .store
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if store.active.get(&self.attempt) == Some(&self.connection) {
            store.active.remove(&self.attempt);
        }
    }
}

impl Registry {
    pub fn new() -> Self {
        Self {
            store: Arc::new(Mutex::new(Store::default())),
            monitors: Arc::new(Semaphore::new(MAX_SOCKETS)),
        }
    }

    pub fn checkout(&self, grant: &Grant) -> Result<(Option<Shell>, Registration), CloseReason> {
        let (shell, rejected) = {
            let mut store = self.store.lock().unwrap_or_else(|error| error.into_inner());
            store.checkout(
                grant.attempt,
                grant.connection,
                grant.deadline,
                &Binding::from_grant(grant),
            )?
        };
        // Revocation/drop work takes place outside the shared registry lock.
        drop(rejected);
        Ok((
            shell.filter(Shell::healthy),
            Registration {
                registry: self.clone(),
                attempt: grant.attempt,
                connection: grant.connection,
            },
        ))
    }

    fn remove(&self, attempt: Uuid, identity: Uuid) {
        let removed = self
            .store
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove_exact(attempt, identity);
        drop(removed);
    }

    pub fn shutdown(&self) {
        let slots = {
            let mut store = self.store.lock().unwrap_or_else(|error| error.into_inner());
            store.stopped = true;
            store.active.clear();
            std::mem::take(&mut store.slots)
        };
        drop(slots);
    }

    pub async fn retain(
        &self,
        shell: Shell,
        grant: Grant,
        authority: Authority,
        stop: watch::Receiver<bool>,
        lost_at: Instant,
    ) {
        let Ok(permit) = self.monitors.clone().try_acquire_owned() else {
            return;
        };
        let initial = lost_at + RETENTION_BOUND;
        let deadline = match within(initial, authority.retention_deadline(&grant)).await {
            Ok(deadline) => deadline.min(initial),
            Err(_) => return,
        };
        if *stop.borrow() || Instant::now() >= deadline || !shell.healthy() {
            return;
        }
        let identity = Uuid::new_v4();
        {
            let mut store = self.store.lock().unwrap_or_else(|error| error.into_inner());
            if !store.can_retain(grant.attempt, grant.connection) {
                return;
            }
            store.slots.insert(
                grant.attempt,
                Slot {
                    identity,
                    binding: Binding::from_grant(&grant),
                    deadline,
                    shell,
                    monitor: None,
                },
            );
        }
        let registry = self.clone();
        let monitor_grant = grant.clone();
        let monitor_authority = authority.clone();
        let monitor = tokio::spawn(async move {
            registry
                .monitor(monitor_grant, monitor_authority, stop, identity, permit)
                .await;
        });
        {
            let mut store = self.store.lock().unwrap_or_else(|error| error.into_inner());
            if let Some(slot) = store
                .slots
                .get_mut(&grant.attempt)
                .filter(|slot| slot.identity == identity)
            {
                slot.monitor = Some(AbortOnDrop(monitor.abort_handle()));
            } else {
                monitor.abort();
            }
        }
        // Publish first. A reconnect cannot consume a released lease and miss
        // the retained shell. Old callbacks can remove only their own slot ID.
        if authority.release(&grant).await.is_err() {
            self.remove(grant.attempt, identity);
        }
    }

    async fn monitor(
        &self,
        grant: Grant,
        authority: Authority,
        mut stop: watch::Receiver<bool>,
        identity: Uuid,
        _permit: OwnedSemaphorePermit,
    ) {
        loop {
            let state = {
                let store = self.store.lock().unwrap_or_else(|error| error.into_inner());
                store
                    .slots
                    .get(&grant.attempt)
                    .filter(|slot| slot.identity == identity)
                    .map(|slot| (slot.deadline, slot.shell.healthy()))
            };
            let Some((deadline, healthy)) = state else {
                return;
            };
            if *stop.borrow() || !healthy || Instant::now() >= deadline {
                self.remove(grant.attempt, identity);
                return;
            }
            tokio::select! {
                _ = stop.changed() => { self.remove(grant.attempt, identity); return; }
                _ = tokio::time::sleep_until(deadline.min(Instant::now() + RENEW_EVERY)) => {}
            }
            if Instant::now() >= deadline {
                self.remove(grant.attempt, identity);
                return;
            }
            let renewed = within(deadline, authority.retention_deadline(&grant)).await;
            let Ok(renewed) = renewed else {
                self.remove(grant.attempt, identity);
                return;
            };
            let mut store = self.store.lock().unwrap_or_else(|error| error.into_inner());
            if !store.shorten(grant.attempt, identity, renewed) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_exact_absolute_offsets_and_bounded_replay() {
        let mut ring = Ring::default();
        for _ in 0..(RING_BYTES / MAX_OUTPUT_BYTES) {
            ring.append(&vec![b'a'; MAX_OUTPUT_BYTES]).unwrap();
        }
        ring.append(b"tail").unwrap();
        assert_eq!(ring.bytes.len(), RING_BYTES);
        assert_eq!(ring.start(), 4);
        assert!(!ring.contains(3));
        assert!(ring.contains(ring.end));
        assert!(!ring.contains(ring.end + 1));
        assert_eq!(ring.chunk(ring.end - 4), b"tail");
        assert!(ring.chunk(4).len() <= MAX_OUTPUT_BYTES);
        assert!(ring.append(&[]).is_err());
        ring.end = u64::MAX;
        assert!(ring.append(b"x").is_err());
    }

    #[test]
    fn cursor_selects_bytes_but_never_changes_shell_identity() {
        let mut ring = Ring::default();
        let generation = Uuid::new_v4();
        ring.append(b"first bytes").unwrap();
        assert_eq!(
            ring.resume(
                generation,
                Some(ResumeCursor {
                    terminal_generation: generation,
                    next_output_offset: 6
                })
            ),
            (6, false)
        );
        assert_eq!(ring.chunk(6), b"bytes");
        assert_eq!(
            ring.resume(
                generation,
                Some(ResumeCursor {
                    terminal_generation: generation,
                    next_output_offset: 11
                })
            ),
            (11, false)
        );
        assert_eq!(ring.resume(generation, None), (0, true));
        for cursor in [
            ResumeCursor {
                terminal_generation: Uuid::new_v4(),
                next_output_offset: 0,
            },
            ResumeCursor {
                terminal_generation: generation,
                next_output_offset: 12,
            },
        ] {
            assert_eq!(ring.resume(generation, Some(cursor)), (0, true));
        }
        for _ in 0..(RING_BYTES / MAX_OUTPUT_BYTES) {
            ring.append(&vec![b'x'; MAX_OUTPUT_BYTES]).unwrap();
        }
        assert_eq!(
            ring.resume(
                generation,
                Some(ResumeCursor {
                    terminal_generation: generation,
                    next_output_offset: 0
                })
            ),
            (11, true)
        );
    }

    fn binding(session: &str) -> Binding {
        Binding {
            runtime: Uuid::nil(),
            container: "fixed".into(),
            session: session.into(),
        }
    }
    fn slot(identity: Uuid, session: &str) -> Slot<&'static str> {
        Slot {
            identity,
            binding: binding(session),
            deadline: Instant::now() + RETENTION_BOUND,
            shell: "same shell",
            monitor: None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn reuse_requires_same_session_runtime_and_unexpired_slot() {
        let attempt = Uuid::new_v4();
        let mut store = Store::default();
        store
            .slots
            .insert(attempt, slot(Uuid::new_v4(), "original"));
        assert_eq!(
            store.take(attempt, &binding("original")).0,
            Some("same shell")
        );
        store
            .slots
            .insert(attempt, slot(Uuid::new_v4(), "original"));
        assert!(store.take(attempt, &binding("foreign")).0.is_none());
        store
            .slots
            .insert(attempt, slot(Uuid::new_v4(), "original"));
        let mut wrong_runtime = binding("original");
        wrong_runtime.runtime = Uuid::new_v4();
        assert!(store.take(attempt, &wrong_runtime).0.is_none());
        store
            .slots
            .insert(attempt, slot(Uuid::new_v4(), "original"));
        tokio::time::advance(RETENTION_BOUND).await;
        assert!(store.take(attempt, &binding("original")).0.is_none());
    }

    #[tokio::test]
    async fn delayed_old_disconnect_cannot_publish_after_a_new_writer_registered() {
        let mut store: Store<()> = Store::default();
        let attempt = Uuid::new_v4();
        let old = Uuid::new_v4();
        let new = Uuid::new_v4();
        store.active.insert(attempt, old);
        assert!(store.can_retain(attempt, old));
        store.active.insert(attempt, new);
        assert!(!store.can_retain(attempt, old));
        assert!(store.can_retain(attempt, new));
        store.stopped = true;
        assert!(!store.can_retain(attempt, new));
    }

    #[tokio::test(start_paused = true)]
    async fn expired_checkout_preserves_replacement_owner_and_retained_slot() {
        let mut store = Store::default();
        let attempt = Uuid::new_v4();
        let stale_connection = Uuid::new_v4();
        let replacement = Uuid::new_v4();
        let detached = Uuid::new_v4();
        let grant_deadline = Instant::now() + RENEW_EVERY;
        store.active.insert(attempt, replacement);
        store.slots.insert(attempt, slot(detached, "replacement"));
        let retained_deadline = store.slots[&attempt].deadline;
        tokio::time::advance(RENEW_EVERY).await;

        assert!(matches!(
            store.checkout(attempt, stale_connection, grant_deadline, &binding("stale")),
            Err(CloseReason::AttemptExpired)
        ));
        assert_eq!(store.active.get(&attempt), Some(&replacement));
        assert_eq!(store.slots.len(), 1);
        let retained = &store.slots[&attempt];
        assert_eq!(retained.identity, detached);
        assert_eq!(retained.deadline, retained_deadline);
        assert_eq!(retained.binding.session, "replacement");
        assert_eq!(retained.shell, "same shell");
    }

    #[tokio::test]
    async fn old_release_or_probe_cannot_evict_a_later_detach() {
        let attempt = Uuid::new_v4();
        let old = Uuid::new_v4();
        let new = Uuid::new_v4();
        let mut store = Store::default();
        store.slots.insert(attempt, slot(old, "original"));
        assert_eq!(
            store.take(attempt, &binding("original")).0,
            Some("same shell")
        );
        store.slots.insert(attempt, slot(new, "original"));
        assert!(store.remove_exact(attempt, old).is_none());
        let deadline = store.slots[&attempt].deadline;
        assert!(!store.shorten(attempt, old, Instant::now()));
        assert!(store.shorten(attempt, new, deadline + RETENTION_BOUND));
        assert_eq!(store.slots[&attempt].deadline, deadline);
        assert!(store.shorten(attempt, new, deadline - RENEW_EVERY));
        assert_eq!(store.slots[&attempt].deadline, deadline - RENEW_EVERY);
        assert_eq!(
            store.remove_exact(attempt, new).unwrap().shell,
            "same shell"
        );
    }
}

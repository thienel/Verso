//! [`DrawerWorker`]'s threads, and [`DeviceNet`], the controls they call.

use super::*;

impl NetOps for DeviceNet {
    fn bluetooth_enabled(&self) -> Option<bool> {
        bluetooth::enabled()
    }
    fn bluetooth_reversible(&self) -> bool {
        bluetooth::reversible_shutdown()
    }
    fn bluetooth_intent(&self) {
        bluetooth::invalidate_restore();
    }
    fn set_bluetooth(&self, on: bool) -> anyhow::Result<()> {
        bluetooth::set_enabled(on)
    }
    fn ssh_status(&self) -> ssh::Status {
        ssh::status()
    }
    fn ssh_start(&self, hostname: &str) -> anyhow::Result<()> {
        ssh::start(hostname)
    }
    fn ssh_stop(&self) -> anyhow::Result<()> {
        ssh::stop()
    }
}

impl DrawerWorker {
    pub fn new(ops: Arc<dyn NetOps>, wifi: Arc<wifi::Keeper>, waker: Waker) -> Self {
        // A pidfile and getifaddrs: no subprocess, fine on the UI thread.
        let ssh = ops.ssh_status();
        let state = NetState {
            wifi: None,
            probing: false,
            wifi_pending: None,
            wifi_auto: false,
            wifi_operation: 0,
            wifi_failure: None,
            wifi_joined: None,
            wifi_recovery: None,
            bluetooth_reversible: ops.bluetooth_reversible(),
            bluetooth_restoring: false,
            bluetooth: None,
            bluetooth_pending: None,
            ssh,
            ssh_pending: None,
            finished: 0,
        };
        let shared = Arc::new(Mutex::new(Shared {
            state,
            failures: Vec::new(),
            failure_id: 0,
            wifi_error_operation: None,
            bluetooth_revision: 0,
            verify_restore: false,
            saving_policy: false,
        }));
        Self { ops, wifi, shared, waker, worker: Mutex::new(None) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock_unpoisoned()
    }

    pub fn automatic_saving(&self) -> bool {
        self.lock().saving_policy
    }

    /// One durable preference transaction shared by Settings and Connections.
    /// Publish scheduler policy only after Store confirms the saved value.
    pub fn set_automatic(&self, store: &crate::store::Store, on: bool) -> anyhow::Result<()> {
        {
            let mut shared = self.lock();
            anyhow::ensure!(self.wifi.auto_available(), "Unavailable with this launcher · saved preference retained");
            anyhow::ensure!(
                !shared.saving_policy && self.wifi.status().pending.is_none() && shared.state.ssh_pending.is_none(),
                "Wait for the connection change to finish"
            );
            shared.saving_policy = true;
        }
        let result = store.update_settings(|settings| settings.wifi_auto = on);
        if result.is_ok() {
            self.wifi.set_auto(store.settings().wifi_auto);
            self.wifi.keep(ssh::SSH_HOLD, self.lock().state.ssh.running);
        }
        self.lock().saving_policy = false;
        self.waker.wake();
        result.map(|_| ())
    }

    /// The worker's state, with Wi-Fi as the keeper has it.
    pub fn state(&self) -> NetState {
        let observation = self.wifi.snapshot();
        let wifi = observation.status;
        let (mut state, recheck) = {
            let mut shared = self.lock();
            let changed = shared.bluetooth_revision != observation.bluetooth_revision;
            shared.bluetooth_revision = observation.bluetooth_revision;
            if changed {
                shared.verify_restore = true;
                shared.state.bluetooth = None;
                shared.state.probing = true;
            }
            let mut state = shared.state.clone();
            state.probing |= shared.verify_restore;
            (state, changed)
        };
        if recheck {
            self.send(Job::Probe);
        }
        state.bluetooth_restoring = observation.bluetooth_restoring;
        if observation.bluetooth_restoring && state.bluetooth_pending.is_none() {
            state.bluetooth_pending = Some(true);
        }
        state.wifi = observation.radio;
        state.wifi_pending = wifi.pending;
        state.wifi_operation = observation.operation;
        state.wifi_failure = observation.failure;
        state.wifi_joined = observation.joined;
        state.wifi_recovery = observation.recovery;
        state.probing |= wifi.state.is_none() && wifi.reading;
        state.wifi_auto = wifi.auto;
        state
    }

    /// Run even with no Drawer open. The existing network worker owns all
    /// service revalidation/cleanup; Keeper only publishes generation-bound notices.
    pub fn poll_recovery(&self) {
        if let Some(notice) = self.wifi.take_recovery_notice() {
            self.send(Job::Recovery(notice));
        }
    }

    /// Persistent, typed failures at the existing connectivity owner. Reading never
    /// acknowledges them. App and Settings share this exact snapshot.
    pub fn failures(&self) -> Vec<ConnectionFailure> {
        let wifi = self.wifi.snapshot();
        let errors = self.wifi.take_errors();
        let mut shared = self.lock();
        if let Some(reason) = wifi.failure {
            if shared.wifi_error_operation != Some((wifi.operation, reason)) {
                shared.fail(Connection::Wifi, reason);
                shared.wifi_error_operation = Some((wifi.operation, reason));
            }
        } else if wifi.status.pending.is_none() && wifi.radio.is_some() && shared.wifi_error_operation.take().is_some()
        {
            shared.resolved(Connection::Wifi);
        }
        // Only Keeper's current generation-bound failure is authoritative.
        // Its old untyped event backlog can no longer resurrect a resolved error.
        let _ = errors;
        shared.failures.clone()
    }
    pub fn acknowledge_failure(&self, id: u64) {
        if let Some(f) = self.lock().failures.iter_mut().find(|f| f.id == id) {
            f.acknowledged = true;
        }
    }
    #[cfg(test)]
    pub fn take_errors(&self) -> Vec<&'static str> {
        let mut errors: Vec<_> = std::mem::take(&mut self.lock().failures).into_iter().map(|f| f.message).collect();
        errors.extend(self.wifi.take_errors());
        errors
    }

    /// A reading or switch is on its way.
    pub fn busy(&self) -> bool {
        // As `state()` has it, without cloning the state every loop turn.
        let observation = self.wifi.snapshot();
        let wifi = observation.status;
        let shared = self.lock();
        let s = &shared.state;
        s.probing
            || shared.verify_restore
            || observation.bluetooth_restoring
            || (wifi.state.is_none() && wifi.reading)
            || s.wifi_pending.or(wifi.pending).is_some()
            || s.bluetooth_pending.is_some()
            || s.ssh_pending.is_some()
    }

    /// Reads the SSH status now, on this thread (cheap: no subprocess).
    pub fn read_ssh(&self) -> ssh::Status {
        let before = self.lock().state.finished;
        let status = self.ops.ssh_status();
        let mut shared = self.lock();
        if shared.state.finished == before && shared.state.ssh_pending.is_none() && shared.state.wifi_pending.is_none()
        {
            shared.state.ssh = status.clone();
        }
        shared.state.ssh.clone()
    }

    /// Reads Wi-Fi and Bluetooth in the background, unless a reading or switch is coming.
    pub fn probe(&self) {
        self.wifi.refresh();
        if self.wifi.status().pending.is_some() {
            return;
        }
        {
            let mut shared = self.lock();
            let s = &mut shared.state;
            if s.probing || s.wifi_pending.is_some() {
                return;
            }
            s.probing = true;
        }
        self.send(Job::Probe);
    }

    /// Accept direct intent at the shared owner. The shutdown fence is installed
    /// synchronously before queued service work can race a newly arriving demand.
    pub fn set_wifi(&self, on: bool) -> bool {
        let state = self.state();
        if state.wifi_pending.is_some() && !(state.wifi_recovery == Some(true) && !on) {
            return false;
        }
        if on {
            return self.wifi.turn_on();
        }
        if self.wifi.bluetooth_conflict() {
            self.lock().fail(Connection::Wifi, "Wait for Bluetooth to finish before turning Wi-Fi off");
            return false;
        }
        let Some(id) = self.wifi.begin_shutdown() else {
            return false;
        };
        self.send(Job::WifiOff { id });
        true
    }

    /// Turns Bluetooth on or off on a thread of its own. While turning off,
    /// its last-confirmed state remains visible and it can be turned back on: the thread sends
    /// that once the firmware is off. False if another switch is running.
    /// Nobody joins the thread, so quitting before then leaves Bluetooth off.
    pub fn set_bluetooth(&self, on: bool) -> bool {
        {
            let mut shared = self.lock();
            let pending = &mut shared.state.bluetooth_pending;
            match *pending {
                None => {
                    if !self.wifi.begin_bluetooth() {
                        shared.fail(Connection::Bluetooth, "Wait for Wi-Fi shutdown before switching Bluetooth");
                        return false;
                    }
                    self.ops.bluetooth_intent();
                    *pending = Some(on);
                }
                // The running thread picks it up.
                Some(false) if on && self.ops.bluetooth_reversible() => {
                    self.ops.bluetooth_intent();
                    *pending = Some(true);
                    return true;
                }
                Some(_) => return false,
            }
        }
        let (ops, wifi, shared, waker) = (self.ops.clone(), self.wifi.clone(), self.shared.clone(), self.waker.clone());
        let spawned = std::thread::Builder::new().name("verso-bluetooth".into()).spawn(move || {
            switch_bluetooth(&*ops, &wifi, &shared, &waker, on);
        });
        if let Err(e) = spawned {
            log::error!("starting the Bluetooth thread: {e:#}");
            let mut shared = self.lock();
            shared.state.bluetooth_pending = None;
            self.wifi.end_bluetooth();
            shared.fail(Connection::Bluetooth, "Couldn't switch Bluetooth");
        }
        true
    }

    /// Starts (as `hostname`) or stops the SSH server in the background.
    /// False if an SSH switch is already running.
    #[cfg(test)]
    pub fn set_ssh(&self, on: bool, hostname: String) -> bool {
        self.queue_ssh(on, hostname)
    }

    /// Safe redesigned entry point. Both Connections and individual widgets
    /// use the same guards and the incumbent connectivity lifecycle.
    pub fn set_connection(&self, connection: Connection, on: bool, hostname: String) -> bool {
        let expected = match connection {
            Connection::Wifi => DrawerEvent::Wifi(on),
            Connection::Bluetooth => DrawerEvent::Bluetooth(on),
            Connection::Ssh => DrawerEvent::Ssh(on),
        };
        if self.state().connection_action(connection) != Some(expected) {
            return false;
        }
        match connection {
            Connection::Wifi => self.set_wifi(on),
            Connection::Bluetooth => self.set_bluetooth(on),
            Connection::Ssh => self.queue_ssh(on, hostname),
        }
    }

    fn queue_ssh(&self, on: bool, hostname: String) -> bool {
        let request = if on {
            let Some(request) = self.wifi.request("SSH start", self.wifi.generation(), true) else {
                return false;
            };
            Some(request)
        } else {
            None
        };
        {
            let mut shared = self.lock();
            if shared.state.ssh_pending.is_some() {
                return false;
            }
            shared.state.ssh_pending = Some(on);
        }
        self.send(Job::Ssh { on, hostname, request });
        true
    }

    fn send(&self, job: Job) {
        let mut guard = self.worker.lock_unpoisoned();
        if guard.is_none() {
            let (tx, rx) = mpsc::channel();
            let (ops, wifi, shared, waker) =
                (self.ops.clone(), self.wifi.clone(), self.shared.clone(), self.waker.clone());
            let spawned = std::thread::Builder::new()
                .name("verso-net".into())
                .spawn(move || run_jobs(&*ops, &wifi, &shared, &waker, rx));
            match spawned {
                Ok(join) => *guard = Some(WorkerThread { tx, join }),
                Err(e) => {
                    log::error!("starting the SSH thread: {e:#}");
                    let mut shared = self.lock();
                    let s = &mut shared.state;
                    (s.probing, s.wifi_pending, s.ssh_pending) = (false, None, None);
                    shared.fail(Connection::Ssh, "Couldn't switch Wi-Fi or SSH");
                    self.wifi.abort_shutdown(self.wifi.operation(), "Connectivity worker unavailable");
                    return;
                }
            }
        }
        if let Some(worker) = guard.as_ref() {
            let _ = worker.tx.send(job);
        }
    }
}

impl Drop for DrawerWorker {
    /// Lets a switch in progress finish (a few seconds at most), so SSH is
    /// never left half-switched when Verso exits.
    fn drop(&mut self) {
        if let Some(worker) = self.worker.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
            drop(worker.tx);
            let _ = worker.join.join();
        }
    }
}

/// Switches to `on`, then to whatever was asked for meanwhile. One request at a
/// time: the firmware reads as on until a queued "off" is done, so an "on"
/// sent before then would seem to have finished at once.
fn switch_bluetooth(ops: &dyn NetOps, wifi: &wifi::Keeper, shared: &Mutex<Shared>, waker: &Waker, mut on: bool) {
    loop {
        let result = ops.set_bluetooth(on);
        if let Err(e) = &result {
            log::error!("Bluetooth: {e:#}");
        }
        let bluetooth = ops.bluetooth_enabled();
        let mut shared = shared.lock_unpoisoned();
        if let Some(next) = shared.state.bluetooth_pending
            && next != on
        {
            on = next;
            continue;
        }
        if result.is_err() || bluetooth != Some(on) {
            shared.fail(
                Connection::Bluetooth,
                if on { "Couldn't turn Bluetooth on" } else { "Couldn't turn Bluetooth off" },
            );
        } else {
            shared.resolved(Connection::Bluetooth);
        }
        wifi.end_bluetooth();
        let s = &mut shared.state;
        s.bluetooth_pending = None;
        // Capability knowledge is retained separately by Store/drawer. A
        // missing current read is Unknown, never a fabricated confirmed Off
        // or a stale successful switch result.
        s.bluetooth = bluetooth;
        s.finished += 1;
        break;
    }
    waker.wake();
}

fn run_jobs(ops: &dyn NetOps, wifi: &wifi::Keeper, shared: &Mutex<Shared>, waker: &Waker, rx: mpsc::Receiver<Job>) {
    let lock = || shared.lock_unpoisoned();
    for job in rx {
        match job {
            Job::Probe => {
                let before = lock().state.finished;
                let restore_revision = wifi.snapshot().bluetooth_revision;
                let bluetooth = ops.bluetooth_enabled();
                let ssh = ops.ssh_status();
                let mut shared = lock();
                let restored = wifi.snapshot();
                let current_read = restored.bluetooth_revision == restore_revision && !restored.bluetooth_restoring;
                if shared.verify_restore && current_read {
                    shared.verify_restore = false;
                    if bluetooth != Some(true) {
                        shared.fail(Connection::Bluetooth, "Bluetooth restoration not confirmed");
                    } else {
                        shared.resolved(Connection::Bluetooth);
                    }
                }
                let s = &mut shared.state;
                s.probing = false;
                if s.finished == before && s.bluetooth_pending.is_none() && current_read {
                    s.bluetooth = bluetooth;
                }
                if s.finished == before && s.ssh_pending.is_none() {
                    if ssh.known {
                        wifi.keep(ssh::SSH_HOLD, ssh.running);
                    }
                    s.ssh = ssh;
                }
                s.finished += 1;
            }
            Job::Recovery(wifi::RecoveryNotice::Cleanup { operation: id }) => {
                let ssh = cleanup_dependencies(ops, wifi, id, Duration::from_secs(35), true);
                let mut shared = lock();
                shared.state.ssh = ssh;
                shared.state.finished += 1;
            }
            Job::Recovery(wifi::RecoveryNotice::Revalidate { incident, epoch, operation }) => {
                if wifi.recovery_current(incident, epoch, operation) {
                    let ssh = ops.ssh_status();
                    if wifi.recovery_current(incident, epoch, operation) {
                        if ssh.known {
                            wifi.keep(ssh::SSH_HOLD, ssh.running);
                        }
                        let mut shared = lock();
                        shared.state.ssh = ssh;
                        shared.state.finished += 1;
                    }
                }
            }
            Job::WifiOff { id } => {
                let ssh = shutdown_dependencies(ops, wifi, id, Duration::from_secs(35));
                let mut shared = lock();
                shared.state.wifi_pending = None;
                shared.state.ssh = ssh;
                shared.state.finished += 1;
            }
            Job::Ssh { on, hostname, request } => {
                let result = if on {
                    match request.as_ref() {
                        Some(request) if !request.cancelled() => match request.wait_connected(wifi::CONNECT_WAIT) {
                            Ok(()) if !request.cancelled() => ops.ssh_start(&hostname),
                            _ => Err(anyhow::anyhow!("SSH requires a joined Wi-Fi network")),
                        },
                        _ => Err(anyhow::anyhow!("SSH request cancelled")),
                    }
                } else {
                    ops.ssh_stop()
                };
                let actual = ops.ssh_status();
                let result = result.and_then(|()| {
                    anyhow::ensure!(actual.known && actual.running == on, "SSH state not confirmed");
                    Ok(())
                });
                let error = result.err().map(|e| {
                    log::error!("SSH server: {e:#}");
                    if on { "Couldn't start SSH" } else { "Couldn't stop SSH" }
                });
                let ssh = ops.ssh_status();
                // Only a new successful start can replace an invalid old hold.
                if on && result_is_current(&request) {
                    wifi.keep(ssh::SSH_HOLD, false);
                }
                if ssh.known {
                    wifi.keep(ssh::SSH_HOLD, ssh.running);
                }
                let mut shared = lock();
                if let Some(error) = error {
                    if !on || result_is_current(&request) {
                        shared.fail(Connection::Ssh, error);
                    }
                } else if !on || result_is_current(&request) {
                    shared.resolved(Connection::Ssh);
                }
                let s = &mut shared.state;
                s.ssh_pending = None;
                s.ssh = ssh;
                s.finished += 1;
            }
        }
        waker.wake();
    }
}

fn result_is_current(request: &Option<wifi::Hold>) -> bool {
    request.as_ref().is_some_and(|request| !request.cancelled())
}

/// Runs only on the existing network worker. The timeout is a cancellable
/// request-drain boundary, injectable in deterministic tests; it never confirms
/// hardware. Service callbacks must acknowledge their actual cleanup separately.
pub(super) fn shutdown_dependencies(ops: &dyn NetOps, wifi: &wifi::Keeper, id: u64, timeout: Duration) -> ssh::Status {
    cleanup_dependencies(ops, wifi, id, timeout, false)
}

fn cleanup_dependencies(
    ops: &dyn NetOps,
    wifi: &wifi::Keeper,
    id: u64,
    timeout: Duration,
    recovery: bool,
) -> ssh::Status {
    if !wifi.shutdown_current(id) {
        return ops.ssh_status();
    }
    let mut failure = None;
    let status = ops.ssh_status();
    if status.running || !status.known {
        if let Err(error) = ops.ssh_stop() {
            log::warn!("SSH shutdown not acknowledged: {error:#}");
            failure = Some("SSH didn't stop. Stop SSH, then retry Wi-Fi Off.");
        }
        let status = ops.ssh_status();
        if status.running || !status.known {
            failure = Some("SSH didn't stop. Stop SSH, then retry Wi-Fi Off.");
        }
    }
    let ssh = ops.ssh_status();
    if ssh.running || !ssh.known {
        wifi.suppress_service(ssh::SSH_HOLD);
    }
    if ssh.known {
        wifi.keep(ssh::SSH_HOLD, ssh.running);
    }
    if let Err(error) = wifi.stop_services(id) {
        log::warn!("Transfer shutdown not acknowledged: {error:#}");
        failure.get_or_insert("File transfer cleanup failed. Retry cleanup there; restart Verso if blocked.");
    }
    if !wifi.wait_quiescent(id, timeout) {
        failure.get_or_insert("Requests still active. Wait, then retry Wi-Fi Off.");
    }
    if recovery {
        wifi.finish_recovery_cleanup(id, failure);
    } else if let Some(reason) = failure {
        wifi.abort_shutdown(id, reason);
    } else {
        wifi.finish_shutdown(id);
    }
    ssh
}

#[cfg(test)]
mod feedback_tests {
    use super::*;
    #[test]
    fn independent_failures_survive_acknowledgement_and_only_matching_success_resolves_them() {
        let ops = Arc::new(crate::screens::top_drawer::tests::FakeNet::new(true, false));
        let keeper = ops.keeper();
        let worker = DrawerWorker::new(ops, keeper, Waker::new(|| {}));
        {
            let mut shared = worker.lock();
            shared.fail(Connection::Bluetooth, "Couldn't turn Bluetooth on");
            shared.fail(Connection::Ssh, "Couldn't start SSH");
        }
        let errors = worker.failures();
        assert_eq!(errors.len(), 2);
        let bluetooth = errors.iter().find(|f| f.connection == Connection::Bluetooth).unwrap().id;
        worker.acknowledge_failure(bluetooth);
        let shown = worker.failures();
        assert_eq!(shown.len(), 2);
        assert_eq!(shown.iter().filter(|f| !f.acknowledged).count(), 1);
        let old = shown.iter().find(|f| f.connection == Connection::Ssh).unwrap().id;
        worker.lock().fail(Connection::Ssh, "Couldn't stop SSH");
        worker.acknowledge_failure(old);
        assert!(
            worker
                .failures()
                .iter()
                .any(|f| f.connection == Connection::Ssh && !f.acknowledged && f.message.contains("stop"))
        );
        worker.lock().resolved(Connection::Ssh);
        assert_eq!(worker.failures().len(), 1);
        assert_eq!(worker.failures()[0].connection, Connection::Bluetooth);
    }
}

#[cfg(test)]
mod cause_revision_tests {
    use super::*;
    #[test]
    fn same_operation_new_cause_is_delivered_but_identical_poll_is_not_duplicated() {
        let ops = Arc::new(crate::screens::top_drawer::tests::FakeNet::new(true, false));
        let keeper = ops.keeper();
        let worker = DrawerWorker::new(ops, keeper.clone(), Waker::new(|| {}));
        keeper.service_failure("Connection lost");
        let first = worker.failures();
        let id = first[0].id;
        let operation = keeper.snapshot().operation;
        worker.acknowledge_failure(id);
        assert!(worker.failures()[0].acknowledged);
        keeper.service_failure("SSH didn't stop. Stop SSH, then retry Wi-Fi Off.");
        let second = worker.failures();
        assert_eq!(keeper.snapshot().operation, operation);
        assert_ne!(second[0].id, id);
        assert!(!second[0].acknowledged);
        assert!(second[0].message.contains("SSH"));
        assert_eq!(worker.failures(), second);
    }
}

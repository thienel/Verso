//! The one owner of Wi-Fi switches. Anything that needs the network takes a
//! `Hold`; screens read `Status` and never wait.
//!
//! Automatic demand and direct radio intent are independent. Direct On without
//! demand starts the same 180-second grace; no manual hold exists. Direct Off
//! fences the request generation before dependent owners are asked to stop.
//! New requests during that transaction are rejected (the caller can submit a
//! new explicit request after completion); old requests never renew themselves.
//! Request leases survive invalidation until their actual work has quiesced.
//! Sleep invalidates without waiting for sockets or service cleanup.
//!
//! Before its first switch in Automatic mode, the keeper writes the launch
//! state to the restore marker (`with_restore_marker`, unless one is there
//! from an earlier run in this launcher session); the launcher puts Wi-Fi
//! back from it on exit or a crash. Turning Automatic mode off removes it:
//! Wi-Fi is the reader's from then on.
//!
//! Switches run one at a time on `verso-wifi`, so the UI thread never waits
//! on `lipc`. Turning Wi-Fi off is airplane mode, which takes Bluetooth with
//! it: bringing Bluetooth back can take 30 s, so it runs on `verso-wifi-bt`
//! and a hold taken meanwhile turns Wi-Fi on at once. Bluetooth reads as off
//! while it comes back, so an off during a restore owes another restore,
//! sent after that off. While something wants the network and it isn't
//! connected yet, the link is read every `LINK_POLL`.

use crate::lock::MutexExt;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;

use super::Link;
use crate::platform::Waker;

/// How long Wi-Fi stays on after the last hold is dropped, so a second
/// lookup doesn't wait for a reconnect.
pub const GRACE: Duration = Duration::from_secs(180);
/// How often the link is read while something waits for a connection.
const LINK_POLL: Duration = Duration::from_millis(500);
/// How often Wi-Fi is read again after a reading failed, while a switch
/// waits on knowing it.
const READ_RETRY: Duration = Duration::from_secs(5);
/// How long leaving Verso waits for a Bluetooth restore to ask for Bluetooth,
/// which waits for it to go down first (about a second after the off). Once
/// asked, it comes back without Verso.
const RESTORE_ON_EXIT: Duration = Duration::from_secs(12);
/// How long a feature waits for Wi-Fi to join a network (`Hold::wait_connected`).
/// Joining took 5–9 s on the PW6.
pub const CONNECT_WAIT: Duration = Duration::from_secs(45);
/// How long `wait_connected` gives the default route to follow the address: a
/// request sent between the two fails with "network unreachable" (seen on the
/// PW6). A network without a gateway never gets one.
const ROUTE_WAIT: Duration = Duration::from_secs(3);
const ROUTE_POLL: Duration = Duration::from_millis(100);

/// What the keeper switches: the device (`DeviceRadio`), or a fake in tests.
pub trait Radio: Send + Sync {
    fn link(&self) -> Result<Link>;
    /// Traffic can leave the local network: there's a default route.
    fn has_default_route(&self) -> bool {
        true
    }
    /// Bluetooth is on and not on its way off, so an off has to bring it back.
    fn bluetooth_staying_on(&self) -> bool;
    /// Wi-Fi alone; Bluetooth comes back through `restore_bluetooth`.
    fn set_wifi(&self, on: bool) -> Result<()>;
    /// Turns Bluetooth back on after an off. Can take tens of seconds;
    /// `asked` is called once the switch on was sent.
    fn restore_bluetooth(&self, asked: &dyn Fn());
    /// Wi-Fi must be off in sleep whatever the mode (a Kobo, where nothing
    /// else turns it off before the suspend), not only in Automatic mode.
    fn off_in_sleep(&self) -> bool {
        false
    }
    /// Airplane mode's switch (`wirelessEnable`) and Wi-Fi's (`wifid enable`),
    /// for the restore marker.
    fn switches(&self) -> Result<(bool, bool)> {
        let on = self.link()? != Link::Off;
        Ok((on, on))
    }
}

/// Wi-Fi as screens show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Off, with Automatic mode off.
    Off,
    /// Off in Automatic mode, until something needs it.
    Auto,
    /// Confirmed radio On, without a joined network yet.
    Connecting,
    /// Joined a network.
    On,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// None until the first reading, or when Wi-Fi couldn't be read.
    pub state: Option<State>,
    /// A switch on (true) or off is running or about to.
    pub pending: Option<bool>,
    pub auto: bool,
    /// The first reading is on its way.
    pub reading: bool,
}

impl Status {
    /// Whether the radio is confirmed On, independent of desired state.
    pub fn enabled(&self) -> Option<bool> {
        self.state.map(|s| matches!(s, State::Connecting | State::On))
    }
}

/// One atomic observation shared by every presentation entry point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub status: Status,
    pub radio: Option<bool>,
    pub joined: Option<bool>,
    pub operation: u64,
    pub generation: u64,
    pub active_demands: usize,
    pub active_requests: usize,
    pub failure: Option<&'static str>,
    pub bluetooth_restoring: bool,
    pub bluetooth_revision: u64,
    /// Some(true): one recovery attempt/join; Some(false): cleanup acknowledgement.
    pub recovery: Option<bool>,
}

/// Why a wait for Wi-Fi ended without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Turning Wi-Fi on failed.
    Failed,
    TimedOut,
    /// The owning request was invalidated by shutdown or sleep.
    Cancelled,
}

/// A reading: whether Wi-Fi is on, and its link.
type Reading = (Option<bool>, Option<Link>);

/// Notices are consumed by the incumbent network worker; Keeper never owns
/// that worker or runs service cleanup on its serialized radio thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryNotice {
    Revalidate { incident: u64, epoch: u64, operation: u64 },
    Cleanup { operation: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecoveryPhase {
    Attempt,
    Joining,
    Watching,
    Exhausted,
}

struct Recovery {
    id: u64,
    epoch: u64,
    operation: u64,
    phase: RecoveryPhase,
    deadline: Instant,
}

/// The keeper's decisions, without threads or a clock of its own: every
/// call gets the time.
pub(super) struct Core {
    auto: bool,
    initial_activations: BTreeSet<u64>,
    recovery: Option<Recovery>,
    recovery_notice: Option<RecoveryNotice>,
    recovery_suppression: bool,
    observed_on: bool,
    policy_revision: u64,
    /// The `epoch` each hold was taken in.
    holds: BTreeMap<u64, u64>,
    next_hold: u64,
    /// Request leases, including invalidated work still using a socket.
    operations: BTreeMap<u64, u64>,
    /// Demands permitted to activate the radio (existing-link work is excluded).
    activating: BTreeMap<u64, bool>,
    explicit_restore: BTreeMap<u64, Option<bool>>,
    restore_operation: BTreeMap<u64, u64>,
    /// Manual Off fences all new demand until dependency and radio readback finish.
    shutdown: Option<u64>,
    shutdown_ready: bool,
    cleanup_only: bool,
    next_operation: u64,
    operation: u64,
    failure: Option<&'static str>,
    /// An unresolved required dependency must not be bypassed by later idle policy.
    shutdown_failure_fence: bool,
    restore_debt: bool,
    bluetooth_active: bool,
    /// Counts sleeps in Automatic mode: holds from before the last one no
    /// longer keep Wi-Fi on.
    epoch: u64,
    slept: bool,
    /// A direct radio request, independent of Automatic preference.
    request: Option<bool>,
    wifi: Option<bool>,
    link: Option<Link>,
    read_once: bool,
    last_read: Option<Instant>,
    /// A reading was asked for.
    refresh: bool,
    /// When the grace ends (or now, after a manual off or sleep).
    off_at: Option<Instant>,
    switching: Option<bool>,
    /// No switch on for the holds there are: one failed, or (Automatic mode
    /// off) the reader switched by hand since. A new hold clears it.
    blocked: bool,
    /// Counts failed switches on, so a hold sees one after it was taken.
    failed: u64,
    /// Bluetooth is on its way back after an off, and whether another
    /// restore is owed after it.
    restoring: bool,
    bluetooth_revision: u64,
    restore_owed: bool,
    /// The restore running hasn't asked for Bluetooth yet.
    restore_unasked: bool,
    /// Threads in `Hold::wait_*`: the link is read for them.
    waiters: usize,
    /// Automatic mode: Wi-Fi joined a network for a hold, since `take_joined`.
    joined: bool,
    /// Failures of switches the reader asked for, to show as toasts.
    pub(super) errors: Vec<&'static str>,
    /// Automatic mode was turned off: the restore marker goes.
    forget_launch_state: bool,
    /// `Radio::off_in_sleep`: a sleep turns Wi-Fi off with Automatic mode
    /// off too.
    pub(super) off_in_sleep: bool,
    quit: bool,
}

impl Core {
    pub(super) fn new(auto: bool) -> Self {
        Self {
            auto,
            initial_activations: BTreeSet::new(),
            recovery: None,
            recovery_notice: None,
            recovery_suppression: false,
            observed_on: false,
            policy_revision: 0,
            holds: BTreeMap::new(),
            next_hold: 0,
            operations: BTreeMap::new(),
            activating: BTreeMap::new(),
            explicit_restore: BTreeMap::new(),
            restore_operation: BTreeMap::new(),
            shutdown: None,
            shutdown_ready: false,
            cleanup_only: false,
            next_operation: 0,
            operation: 0,
            failure: None,
            shutdown_failure_fence: false,
            restore_debt: false,
            bluetooth_active: false,
            epoch: 0,
            slept: false,
            request: None,
            wifi: None,
            link: None,
            read_once: false,
            last_read: None,
            refresh: true,
            off_at: None,
            switching: None,
            blocked: false,
            failed: 0,
            restoring: false,
            bluetooth_revision: 0,
            restore_unasked: false,
            restore_owed: false,
            waiters: 0,
            joined: false,
            errors: Vec::new(),
            forget_launch_state: false,
            off_in_sleep: false,
            quit: false,
        }
    }

    /// A hold taken since the last sleep.
    fn held(&self) -> bool {
        self.holds.values().any(|&epoch| epoch == self.epoch)
    }

    /// Automatic mode, and something holds Wi-Fi.
    fn wanted(&self) -> bool {
        self.auto && self.held()
    }

    pub(super) fn connected(&self) -> bool {
        self.wifi == Some(true) && self.link == Some(Link::Connected)
    }

    /// One serialized switch owner. An incomplete dependency transaction blocks
    /// every new switch, including an automatic activation.
    pub(super) fn target(&self, now: Instant) -> Option<bool> {
        if self.switching.is_some() || (self.shutdown.is_some() && !self.shutdown_ready) {
            return None;
        }
        if let Some(on) = self.request {
            return ((!self.bluetooth_active && !self.restoring) || on).then_some(on);
        }
        if !self.auto
            && !self.blocked
            && self.wifi == Some(false)
            && self.explicit_restore.iter().any(|(id, restore)| {
                *restore == Some(true) && self.current(*id) && self.initial_activations.contains(id)
            })
        {
            return Some(true);
        }
        if self.auto && self.held() {
            let activating = self
                .holds
                .iter()
                .any(|(id, epoch)| *epoch == self.epoch && self.activating.get(id).copied().unwrap_or(true));
            let initial = self
                .initial_activations
                .iter()
                .any(|id| self.current(*id) && self.activating.get(id).copied().unwrap_or(true));
            let recovery = self.recovery.as_ref().is_some_and(|r| {
                r.phase == RecoveryPhase::Attempt && r.epoch == self.epoch && r.operation == self.operation
            });
            return (activating && (initial || recovery) && self.wifi == Some(false) && !self.blocked && !self.slept)
                .then_some(true);
        }
        (self.auto
            && self.off_at.is_some_and(|at| now >= at)
            && self.wifi == Some(true)
            && !self.bluetooth_active
            && !self.restoring
            && (self.slept || (!self.shutdown_failure_fence && self.operations.is_empty())))
        .then_some(false)
    }

    /// Forgets an off that's due but has nothing to switch. Not while Wi-Fi
    /// isn't known (before the first reading, or after one failed): the off
    /// waits for a reading.
    pub(super) fn tidy(&mut self, now: Instant) {
        self.advance_recovery(now);
        // A healthy instant or overlapping hold never replenishes allowance.
        // Only total demand release and real socket quiescence end the incident.
        if self.holds.is_empty() && self.operations.is_empty() && self.shutdown.is_none() {
            self.recovery = None;
        }
        if self.off_at.is_some_and(|at| now >= at) && self.wifi == Some(false) {
            self.off_at = None;
        }
    }

    /// Starts the switch `target` gave. True when a failure is the reader's to see.
    pub(super) fn begin(&mut self, on: bool) -> bool {
        self.switching = Some(on);
        if on {
            self.initial_activations.clear();
        } else {
            self.observed_on = false;
        }
        if on
            && let Some(recovery) = &mut self.recovery
            && recovery.phase == RecoveryPhase::Attempt
        {
            recovery.phase = RecoveryPhase::Joining; // allowance consumed before dispatch
        }
        self.off_at = None;
        self.request.take().is_some()
    }

    pub(super) fn finish(&mut self, on: bool, result: &Result<()>, reading: Reading, asked: bool, now: Instant) {
        self.switching = None;
        self.apply_actual(reading, now, false);
        if let Some(on) = self.wifi {
            self.observed_on = on;
        }
        let confirmed = self.wifi == Some(on);
        if result.is_err() || !confirmed {
            let error = if on {
                "Couldn't confirm Wi-Fi on"
            } else {
                "Wi-Fi Off not confirmed. Check radio state, then retry."
            };
            self.failure = Some(error);
            self.blocked = true;
            self.failed += 1;
            if asked || !on {
                self.errors.push(error);
            }
        } else {
            if !self.shutdown_failure_fence {
                self.failure = None;
            }
            self.blocked = false;
        }
        if on
            && self.recovery.as_ref().is_some_and(|r| {
                r.phase == RecoveryPhase::Joining && r.epoch == self.epoch && r.operation == self.operation
            })
        {
            if result.is_err() || !confirmed {
                self.fail_recovery("Wi-Fi recovery failed. Check Wi-Fi, then start services again.");
            } else {
                self.advance_recovery(now);
            }
        }
        if !on && self.shutdown_ready {
            self.shutdown = None;
            self.shutdown_ready = false;
        }
        // Explicit Off never creates a grace/retry. A failed idle Off may be
        // retried after a fresh grace; stopped dependencies are never restarted.
        if !asked && !on && !confirmed && self.auto {
            self.off_at = Some(now + GRACE);
        } else if on && self.auto && !self.held() && self.request.is_none() && self.shutdown.is_none() {
            self.off_at = Some(if self.slept { now } else { now + GRACE });
        }
    }

    pub(super) fn apply(&mut self, reading: Reading, now: Instant) {
        self.apply_actual(reading, now, true);
    }

    fn apply_actual(&mut self, (wifi, link): Reading, now: Instant, current: bool) {
        let was = self.connected();
        let radio_was_on = self.wifi == Some(true);
        (self.wifi, self.link) = (wifi, link);
        if !radio_was_on
            && wifi == Some(true)
            && self.auto
            && !self.held()
            && self.shutdown.is_none()
            && self.switching.is_none()
            && self.request.is_none()
            && !self.slept
            && self.off_at.is_none()
        {
            self.off_at = Some(now + GRACE);
        }
        if wifi == Some(true) && self.request == Some(true) && self.switching.is_none() {
            self.request = None; // Fresh hardware reading already confirms the requested On.
        }
        if let Some(on) = wifi {
            for restore in self.explicit_restore.values_mut() {
                if restore.is_none() {
                    *restore = Some(!on);
                }
            }
        }
        self.joined |= !was && self.connected() && self.wanted();
        self.read_once = true;
        self.last_read = Some(now);
        if wifi == Some(true) {
            self.initial_activations.clear();
        }
        let interrupted = current && self.observed_on && wifi == Some(false);
        if current && let Some(on) = wifi {
            self.observed_on = on;
        }
        if current && interrupted && self.recovery.is_none() && self.recovery_eligible() {
            self.next_operation += 1;
            self.operation = self.next_operation;
            self.recovery = Some(Recovery {
                id: self.operation,
                epoch: self.epoch,
                operation: self.operation,
                phase: RecoveryPhase::Attempt,
                deadline: now + CONNECT_WAIT,
            });
            self.initial_activations.clear();
            self.blocked = false;
        }
        if current {
            self.advance_recovery(now);
        }
    }

    fn recovery_eligible(&self) -> bool {
        self.auto
            && !self.slept
            && !self.quit
            && self.shutdown.is_none()
            && self.request.is_none()
            && self.switching.is_none()
            && !self.shutdown_failure_fence
            && self
                .holds
                .iter()
                .any(|(id, epoch)| *epoch == self.epoch && self.activating.get(id).copied().unwrap_or(true))
    }

    fn advance_recovery(&mut self, now: Instant) {
        let Some(recovery) = &self.recovery else {
            return;
        };
        if recovery.epoch != self.epoch
            || recovery.operation != self.operation
            || !self.auto
            || self.slept
            || self.quit
            || self.shutdown.is_some()
        {
            return;
        }
        let phase = recovery.phase;
        if matches!(phase, RecoveryPhase::Attempt | RecoveryPhase::Joining) && now >= recovery.deadline {
            self.fail_recovery("Wi-Fi did not join. Check Wi-Fi, then start services again.");
        } else if phase == RecoveryPhase::Joining && self.switching.is_none() && self.connected() {
            let recovery = self.recovery.as_mut().unwrap();
            recovery.phase = RecoveryPhase::Watching;
            self.recovery_notice = Some(RecoveryNotice::Revalidate {
                incident: recovery.id,
                epoch: recovery.epoch,
                operation: recovery.operation,
            });
        } else if matches!(phase, RecoveryPhase::Joining | RecoveryPhase::Watching)
            && self.switching.is_none()
            && self.wifi == Some(false)
        {
            self.fail_recovery("Wi-Fi lost again. Check Wi-Fi, then start services again.");
        }
    }

    fn fail_recovery(&mut self, reason: &'static str) {
        if let Some(recovery) = &mut self.recovery {
            recovery.phase = RecoveryPhase::Exhausted;
        }
        self.cancel_recovery();
        self.next_operation += 1;
        self.operation = self.next_operation;
        self.shutdown = Some(self.operation); // cleanup-only admission barrier
        self.cleanup_only = true;
        self.shutdown_ready = false;
        self.epoch += 1; // obsolete sockets/queues cannot dispatch while cleanup is queued
        self.request = None;
        self.off_at = None;
        self.blocked = true;
        self.joined = false;
        self.initial_activations.clear();
        self.failure = Some(reason);
        self.recovery_suppression = true;
        self.recovery_notice = Some(RecoveryNotice::Cleanup { operation: self.operation });
        self.errors.push(reason);
    }

    fn prepare_quit(&mut self) {
        if self.recovering() {
            self.cancel_recovery();
            self.epoch += 1;
            self.initial_activations.clear();
            self.request = None;
            self.blocked = true;
        }
        self.quit = true;
    }

    fn cancel_recovery(&mut self) {
        if let Some(recovery) = &mut self.recovery {
            recovery.phase = RecoveryPhase::Exhausted;
        }
        self.recovery_notice = None;
    }

    fn recovering(&self) -> bool {
        self.recovery.as_ref().is_some_and(|r| {
            matches!(r.phase, RecoveryPhase::Attempt | RecoveryPhase::Joining)
                && r.epoch == self.epoch
                && r.operation == self.operation
        })
    }

    pub(super) fn hold(&mut self) -> u64 {
        self.next_hold += 1;
        if self.shutdown.is_some() || self.slept {
            self.holds.insert(self.next_hold, u64::MAX);
            return self.next_hold;
        }
        self.holds.insert(self.next_hold, if self.shutdown.is_none() && !self.slept { self.epoch } else { u64::MAX });
        self.activating.insert(self.next_hold, true);
        if self.wifi != Some(true) && !self.recovering() {
            self.initial_activations.insert(self.next_hold);
        }
        self.blocked = false;
        self.off_at = None;
        self.next_hold
    }

    /// The hold still counts: it was taken since the last sleep.
    pub(super) fn current(&self, id: u64) -> bool {
        self.holds.get(&id) == Some(&self.epoch)
    }

    /// At startup in Automatic mode: Wi-Fi left on goes off after a grace,
    /// unless something holds it by then.
    pub(super) fn start_grace(&mut self, now: Instant) {
        if self.auto && !self.held() && self.off_at.is_none() {
            self.off_at = Some(now + GRACE);
        }
    }

    pub(super) fn take_joined(&mut self) -> bool {
        std::mem::take(&mut self.joined)
    }

    /// Whether the hold still counted (`current`) when it was released.
    pub(super) fn release(&mut self, id: u64, now: Instant) -> bool {
        let current = self.current(id);
        self.holds.remove(&id);
        self.initial_activations.remove(&id);
        self.activating.remove(&id);
        self.operations.remove(&id);
        let restore_current = self.restore_operation.remove(&id) == Some(self.operation);
        if self.explicit_restore.remove(&id) == Some(Some(true)) && restore_current && !self.auto {
            self.restore_debt = true;
        }
        if self.restore_debt
            && !self.auto
            && self.wifi == Some(true)
            && !self.held()
            && self.shutdown.is_none()
            && !self.shutdown_failure_fence
            && self.operations.is_empty()
        {
            self.request = Some(false);
            self.restore_debt = false;
        }
        if current && self.auto && !self.held() && self.shutdown.is_none() {
            self.off_at = Some(now + GRACE);
        }
        current
    }

    /// Direct activation; Off is admitted only through the shutdown transaction.
    pub(super) fn direct(&mut self, on: bool, now: Instant) {
        if on {
            if self.shutdown.is_some() {
                return;
            }
            self.cancel_recovery();
            self.next_operation += 1;
            self.operation = self.next_operation;
            if !self.shutdown_failure_fence {
                self.failure = None;
            }
            self.restore_debt = false;
            // A newer explicit radio intent supersedes Transfer's original-state restoration.
            for restore in self.explicit_restore.values_mut() {
                *restore = Some(false);
            }
            self.request = (self.wifi != Some(true)).then_some(true);
            self.blocked = false;
            if self.auto && !self.held() {
                self.off_at = Some(now + GRACE);
            }
        } else if let Some(id) = self.begin_shutdown() {
            // Core callers are deterministic tests. Production first establishes
            // all dependency acknowledgements through Keeper::finish_shutdown.
            self.finish_shutdown(id);
        }
    }

    pub(super) fn begin_shutdown(&mut self) -> Option<u64> {
        if self.shutdown.is_some() || self.bluetooth_active || self.restoring {
            return None;
        }
        self.cancel_recovery();
        self.next_operation += 1;
        self.operation = self.next_operation;
        self.shutdown = Some(self.operation);
        self.shutdown_ready = false;
        self.cleanup_only = false;
        self.restore_debt = false;
        self.epoch += 1;
        self.slept = false;
        self.request = None;
        self.off_at = None;
        self.blocked = true;
        self.joined = false;
        self.failure = None;
        Some(self.operation)
    }

    pub(super) fn finish_shutdown(&mut self, id: u64) -> bool {
        if self.shutdown != Some(id) {
            return false;
        }
        self.shutdown_ready = true;
        self.shutdown_failure_fence = false;
        self.request = Some(false);
        true
    }

    pub(super) fn abort_shutdown(&mut self, id: u64, reason: &'static str) {
        if self.shutdown != Some(id) {
            return;
        }
        self.shutdown = None;
        self.shutdown_ready = false;
        self.request = None;
        self.off_at = None;
        self.failure = Some(reason);
        self.shutdown_failure_fence = true;
        self.refresh = true;
        self.errors.push(reason);
    }

    fn complete_recovery_cleanup(&mut self, id: u64, failure: Option<&'static str>) {
        if self.shutdown != Some(id) || !self.cleanup_only {
            return;
        }
        self.cleanup_only = false;
        self.shutdown = None;
        self.shutdown_ready = false;
        self.request = None;
        self.off_at = None;
        self.shutdown_failure_fence = failure.is_some();
        if let Some(reason) = failure {
            self.failure = Some(reason);
            self.errors.push(reason);
        }
        self.refresh = true;
    }

    pub(super) fn sleep(&mut self, now: Instant) {
        self.cancel_recovery();
        self.observed_on = false;
        self.initial_activations.clear();
        self.epoch += 1;
        self.slept = true;
        self.request = None;
        self.joined = false;
        self.blocked = true;
        if self.shutdown.is_some() {
            // The off transaction may complete cleanup, but its radio request
            // is invalid after this lifecycle boundary.
            self.shutdown = None;
            self.shutdown_ready = false;
        }
        self.off_at = (self.auto || self.off_in_sleep).then_some(now);
        if !self.auto && self.off_in_sleep {
            self.request = Some(false);
        }
        self.refresh = true;
    }

    pub(super) fn resume(&mut self) -> bool {
        let asleep = self.slept;
        self.slept = false;
        self.refresh = true;
        asleep
    }

    pub(super) fn set_auto(&mut self, auto: bool, now: Instant) {
        if auto == self.auto {
            return;
        }
        if !auto {
            self.cancel_recovery();
        }
        self.policy_revision += 1;
        if auto && self.recovery.is_none() {
            // Preserve the incumbent explicit policy-transition behavior. An
            // exhausted incident is never replenished by toggling policy.
            self.initial_activations.extend(self.holds.iter().filter_map(|(id, epoch)| {
                (*epoch == self.epoch && self.activating.get(id).copied().unwrap_or(true)).then_some(*id)
            }));
        }
        self.auto = auto;
        self.forget_launch_state = !auto;
        self.off_at = (auto && !self.held() && self.shutdown.is_none()).then_some(now + GRACE);
    }

    pub(super) fn status(&self, now: Instant) -> Status {
        let shown = |on: bool| match (on, self.connected()) {
            (true, true) => State::On,
            (true, false) => State::Connecting,
            (false, _) if self.auto => State::Auto,
            (false, _) => State::Off,
        };
        let state = self.wifi.map(shown);
        Status {
            state,
            pending: self
                .shutdown
                .map(|_| false)
                .or(self.switching)
                .or(self.request)
                .or_else(|| self.recovering().then_some(true))
                .or_else(|| self.target(now)),
            auto: self.auto,
            reading: !self.read_once,
        }
    }

    /// Someone waits for a connection that hasn't come yet.
    fn polling(&self) -> bool {
        self.wifi == Some(true)
            && self.link != Some(Link::Connected)
            && (self.wanted() || self.held() || self.waiters > 0)
    }

    /// How often Wi-Fi is read by itself now, if at all.
    fn read_every(&self) -> Option<Duration> {
        if self.slept {
            return None;
        }
        if self.polling() { Some(LINK_POLL) } else { Some(READ_RETRY) }
    }

    pub(super) fn poll_due(&self, now: Instant) -> bool {
        self.read_every().is_some_and(|every| self.last_read.is_none_or(|at| now >= at + every))
    }

    /// When the thread has something to do next by itself. An off waits for
    /// a reading while Wi-Fi isn't known.
    fn deadline(&self) -> Option<Instant> {
        let poll = self.read_every().map(|every| self.last_read.map_or(Instant::now(), |at| at + every));
        let off = self.off_at.filter(|_| {
            self.wifi.is_some()
                && self.shutdown.is_none()
                && !self.bluetooth_active
                && !self.restoring
                && (self.slept || (!self.shutdown_failure_fence && self.operations.is_empty()))
        });
        let recovery = self.recovery.as_ref().filter(|_| self.recovering()).map(|r| r.deadline);
        [off, poll, recovery].into_iter().flatten().min()
    }

    pub(super) fn worker_failed(&mut self) {
        if self.shutdown.take().is_some() {
            self.shutdown_failure_fence = true;
        }
        self.shutdown_ready = false;
        self.request = None;
        self.off_at = None;
        self.refresh = false;
        self.read_once = true;
        self.blocked = true;
        self.failed += 1;
        self.failure = Some("Wi-Fi worker unavailable");
        self.errors.push("Wi-Fi worker unavailable");
    }

    #[cfg(test)]
    fn idle(&self, now: Instant) -> bool {
        self.read_once
            && !self.refresh
            && self.shutdown.is_none()
            && self.switching.is_none()
            && self.target(now).is_none()
            && !self.restoring
    }
}

struct Shared {
    core: Mutex<Core>,
    /// Signalled on every change, for the thread and for waiting holds.
    changed: Condvar,
    radio: Arc<dyn Radio>,
    waker: Mutex<Option<Waker>>,
    /// Where the launch state goes for the launcher (`with_restore_marker`).
    marker: Option<PathBuf>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Core> {
        self.core.lock_unpoisoned()
    }

    /// Tells the thread, waiting holds and the UI that something changed.
    fn wake(&self) {
        self.changed.notify_all();
        let waker = self.waker.lock_unpoisoned().clone();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// Owns Wi-Fi switching; one per process, in `Store` (`Store::wifi`). Its
/// thread starts with the first call that asks for anything.
type StopCallback = Arc<dyn Fn() -> Result<()> + Send + Sync>;
type StopRegistry = Arc<Mutex<BTreeMap<u64, (&'static str, StopCallback, bool)>>>;

/// Registration does not retain the service. Its callback must use a weak owner.
pub struct ServiceRegistration {
    id: u64,
    registry: StopRegistry,
}
impl ServiceRegistration {
    pub fn mark_resolved(&self) {
        if let Some(entry) = self.registry.lock_unpoisoned().get_mut(&self.id) {
            entry.2 = false;
        }
    }
    pub fn mark_failed(&self) {
        if let Some(entry) = self.registry.lock_unpoisoned().get_mut(&self.id) {
            entry.2 = true;
        }
    }
}

impl Drop for ServiceRegistration {
    fn drop(&mut self) {
        let mut registry = self.registry.lock_unpoisoned();
        // Keep failed cleanup registered. Losing the weak owner is an explicit
        // unacknowledged dependency, never permission to pretend it stopped.
        if registry.get(&self.id).is_some_and(|(_, _, failed)| !failed) {
            registry.remove(&self.id);
        }
    }
}

pub struct Keeper {
    shared: Arc<Shared>,
    /// False under a launcher too old for Automatic mode (`without_auto`).
    auto_available: bool,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// Holds for things that run until stopped (`keep`), by reason.
    kept: Mutex<BTreeMap<&'static str, Hold>>,
    suppressed_services: Mutex<BTreeSet<&'static str>>,
    stoppers: StopRegistry,
    next_stopper: AtomicU64,
}

impl Keeper {
    pub fn new(radio: Arc<dyn Radio>, auto: bool) -> Self {
        let mut core = Core::new(auto);
        core.off_in_sleep = radio.off_in_sleep();
        let shared =
            Shared { core: Mutex::new(core), changed: Condvar::new(), radio, waker: Mutex::new(None), marker: None };
        Self {
            shared: Arc::new(shared),
            auto_available: true,
            thread: Mutex::new(None),
            kept: Mutex::new(BTreeMap::new()),
            suppressed_services: Mutex::new(BTreeSet::new()),
            stoppers: Arc::new(Mutex::new(BTreeMap::new())),
            next_stopper: AtomicU64::new(1),
        }
    }

    /// Stays in manual mode whatever the setting says (see
    /// [`super::auto_available`]). Before anything else is asked of it.
    pub fn without_auto(mut self) -> Self {
        Arc::get_mut(&mut self.shared).expect("the keeper hasn't started").core.get_mut().unwrap().auto = false;
        self.auto_available = false;
        self
    }

    /// Whether Automatic mode can be switched on.
    pub fn auto_available(&self) -> bool {
        self.auto_available
    }

    /// Notes the launch state at `path` before the first switch in Automatic
    /// mode, for the launcher's restore (dist/kindle/verso/verso.sh has the
    /// same name). Before anything else is asked of the keeper.
    pub fn with_restore_marker(mut self, path: PathBuf) -> Self {
        Arc::get_mut(&mut self.shared).expect("the keeper hasn't started").marker = Some(path);
        self
    }

    /// Wakes the UI whenever the status changes.
    pub fn set_waker(&self, waker: Waker) {
        *self.shared.waker.lock_unpoisoned() = Some(waker);
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status(Instant::now())
    }

    pub fn snapshot(&self) -> Snapshot {
        let core = self.shared.lock();
        Snapshot {
            status: core.status(Instant::now()),
            radio: core.wifi,
            joined: core.link.map(|link| link == Link::Connected),
            operation: core.operation,
            generation: core.epoch,
            active_demands: core.holds.values().filter(|epoch| **epoch == core.epoch).count(),
            active_requests: core.operations.len(),
            failure: core.failure,
            bluetooth_restoring: core.restoring,
            bluetooth_revision: core.bluetooth_revision,
            recovery: if core.recovering() {
                Some(true)
            } else if core.shutdown.is_some() && core.cleanup_only {
                Some(false)
            } else {
                None
            },
        }
    }

    /// Wake is the only boundary allowed to renew service demand invalidated
    /// by sleep. Manual Off does not set this flag; probes cannot renew it.
    pub fn resume(&self) {
        self.capture_recovery_suppression();
        let was_asleep = self.change(|core, _| core.resume());
        if was_asleep {
            self.kept.lock_unpoisoned().clear();
        }
    }

    fn capture_recovery_suppression(&self) {
        let kept = self.kept.lock_unpoisoned();
        if std::mem::take(&mut self.shared.lock().recovery_suppression) {
            self.suppressed_services.lock_unpoisoned().extend(kept.keys().copied());
        }
    }

    pub fn take_recovery_notice(&self) -> Option<RecoveryNotice> {
        self.capture_recovery_suppression();
        self.shared.lock().recovery_notice.take()
    }

    pub fn recovery_current(&self, incident: u64, epoch: u64, operation: u64) -> bool {
        let core = self.shared.lock();
        core.epoch == epoch
            && core.operation == operation
            && core.connected()
            && core.recovery.as_ref().is_some_and(|r| r.id == incident && r.phase == RecoveryPhase::Watching)
    }

    /// Recovery cleanup never switches an already enabled radio off. It only
    /// releases the admission barrier after actual service/request acknowledgements.
    pub fn finish_recovery_cleanup(&self, id: u64, failure: Option<&'static str>) {
        self.change(|core, _| core.complete_recovery_cleanup(id, failure));
    }

    /// Last successful radio reading, independent of policy or requested state.
    /// A missing read is Unknown; wanted state is never hardware confirmation.
    pub fn confirmed_enabled(&self) -> Option<bool> {
        self.status().enabled()
    }

    pub fn auto(&self) -> bool {
        self.shared.lock().auto
    }

    /// Cancellation generation captured by a producer when submitting work.
    pub fn generation(&self) -> u64 {
        self.shared.lock().epoch
    }

    /// Register actual request work, including existing-connection-only work.
    /// Rejected during shutdown; callers must not retry old work with a new epoch.
    pub fn request(&self, reason: &'static str, generation: u64, activate: bool) -> Option<Hold> {
        let accepted = self.change(|core, _| {
            if core.epoch != generation || core.shutdown.is_some() || core.slept {
                return None;
            }
            let id = core.hold();
            core.activating.insert(id, activate);
            core.operations.insert(id, generation);
            Some((id, core.failed))
        });
        accepted.map(|(id, failed)| Hold { shared: self.shared.clone(), id, failed, reason })
    }

    /// Explicit Transfer activation is authorized by V8.2 independently of
    /// Automatic. Its lease is submitted before the worker starts and restores
    /// an initially Off manual radio only after acknowledged session cleanup.
    pub fn transfer_request(&self, generation: u64) -> Option<Hold> {
        let accepted = self.change(|core, _| {
            if core.epoch != generation || core.shutdown.is_some() || core.slept {
                return None;
            }
            let restore = core.wifi.map(|on| !on);
            let id = core.hold();
            core.operations.insert(id, generation);
            core.explicit_restore.insert(id, restore);
            core.restore_operation.insert(id, core.operation);
            Some((id, core.failed))
        });
        accepted.map(|(id, failed)| Hold { shared: self.shared.clone(), id, failed, reason: "Wi-Fi transfer" })
    }

    pub fn operation(&self) -> u64 {
        self.shared.lock().operation
    }
    pub fn register_service(&self, name: &'static str, stop: StopCallback) -> ServiceRegistration {
        let id = self.next_stopper.fetch_add(1, Ordering::Relaxed);
        self.stoppers.lock_unpoisoned().insert(id, (name, stop, false));
        ServiceRegistration { id, registry: self.stoppers.clone() }
    }

    /// Call every existing service owner without holding keeper or registry locks.
    pub fn stop_services(&self, id: u64) -> Result<()> {
        anyhow::ensure!(self.shared.lock().shutdown == Some(id), "Shutdown superseded");
        let callbacks: Vec<_> =
            self.stoppers.lock_unpoisoned().iter().map(|(id, entry)| (*id, entry.clone())).collect();
        let mut failed = None;
        for (registration, (name, stop, _)) in callbacks {
            let result = stop();
            if let Some(entry) = self.stoppers.lock_unpoisoned().get_mut(&registration) {
                entry.2 = result.is_err();
            }
            if let Err(error) = result {
                failed.get_or_insert_with(|| anyhow::anyhow!("{name}: {error}"));
            }
        }
        match failed {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    #[cfg(test)]
    pub fn retained_service_stops(&self) -> Vec<StopCallback> {
        self.stoppers.lock_unpoisoned().values().map(|(_, stop, _)| stop.clone()).collect()
    }

    /// Direct On is independent of Automatic preference and carries no hold.
    pub fn turn_on(&self) -> bool {
        self.change(|core, now| {
            if core.shutdown.is_some() || core.switching.is_some() || core.request.is_some() {
                return false;
            }
            core.direct(true, now);
            true
        })
    }

    pub fn begin_shutdown(&self) -> Option<u64> {
        let kept = self.kept.lock_unpoisoned();
        let id = self.change(|core, _| core.begin_shutdown());
        if id.is_some() {
            self.suppressed_services.lock_unpoisoned().extend(kept.keys().copied());
        }
        id
    }
    pub fn shutdown_current(&self, id: u64) -> bool {
        self.shared.lock().shutdown == Some(id)
    }

    pub fn finish_shutdown(&self, id: u64) -> bool {
        self.change(|core, _| core.finish_shutdown(id))
    }
    pub fn abort_shutdown(&self, id: u64, reason: &'static str) {
        self.change(|core, _| core.abort_shutdown(id, reason));
    }

    /// True acknowledgement means no registered request can dispatch or still
    /// owns a socket. Noninterruptible requests retain their lease until return.
    pub fn wait_quiescent(&self, id: u64, timeout: Duration) -> bool {
        self.wait_until(timeout, |core, _| core.shutdown != Some(id) || core.operations.is_empty()) && {
            let core = self.shared.lock();
            core.shutdown == Some(id) && core.operations.is_empty()
        }
    }

    /// Reads Wi-Fi again in the background.
    pub fn refresh(&self) {
        self.change(|core, _| core.refresh = true);
    }

    /// Holds Wi-Fi on until the hold is dropped. `reason` is for the log.
    pub fn hold(&self, reason: &'static str) -> Hold {
        log::info!("Wi-Fi: held for {reason}");
        let (id, failed) = self.change(|core, _| (core.hold(), core.failed));
        Hold { shared: self.shared.clone(), id, failed, reason }
    }

    /// Demand for an active service. Automatic policy controls activation;
    /// manual-radio services still prevent Transfer from restoring over them.
    /// Passive probes cannot renew an invalidated hold; wake explicitly renews.
    pub fn keep(&self, reason: &'static str, on: bool) {
        let mut kept = self.kept.lock_unpoisoned();
        if !on {
            self.suppressed_services.lock_unpoisoned().remove(reason);
            kept.remove(reason);
            return;
        }
        {
            let core = self.shared.lock();
            if core.slept || core.shutdown.is_some() {
                return;
            }
        }
        if kept.get(reason).is_some_and(|hold| self.shared.lock().current(hold.id)) {
            return;
        }
        // Passive probes must never renew a demand invalidated by Manual Off.
        if kept.contains_key(reason) {
            return;
        }
        let suppressed = self.suppressed_services.lock_unpoisoned().contains(reason);
        let admitted = self.change(|core, _| {
            if core.slept || core.shutdown.is_some() {
                return None;
            }
            let id = core.hold();
            core.activating.insert(id, !suppressed);
            Some((id, core.failed))
        });
        if let Some((id, failed)) = admitted {
            kept.insert(reason, Hold { shared: self.shared.clone(), id, failed, reason });
        }
    }

    pub fn service_failure(&self, reason: &'static str) {
        self.change(|core, _| {
            core.shutdown_failure_fence = true;
            core.failure = Some(reason);
            core.errors.push(reason);
        });
    }

    pub fn suppress_service(&self, reason: &'static str) {
        self.suppressed_services.lock_unpoisoned().insert(reason);
    }

    /// UI acceptance and the radio scheduler serialize on the same Core lock.
    /// Airplane Off never overlaps independent Bluetooth work. A rejected action
    /// stays truthful; it can be explicitly retried after the other owner finishes.
    pub fn begin_bluetooth(&self) -> bool {
        self.change(|core, now| {
            if core.bluetooth_active
                || core.shutdown.is_some()
                || core.switching == Some(false)
                || core.target(now) == Some(false)
                || core.restoring
            {
                return false;
            }
            core.bluetooth_active = true;
            true
        })
    }
    pub fn end_bluetooth(&self) {
        self.change(|core, _| core.bluetooth_active = false);
    }
    pub fn bluetooth_conflict(&self) -> bool {
        let core = self.shared.lock();
        core.bluetooth_active || core.restoring
    }

    /// At startup: in Automatic mode, Wi-Fi that's on goes off after the
    /// grace unless something holds it by then.
    pub fn start_grace(&self) {
        self.change(|core, now| core.start_grace(now));
    }

    /// Whether Wi-Fi joined a network for a hold (Automatic mode) since the
    /// last call, so a due update check can run on it.
    pub fn take_joined(&self) -> bool {
        self.shared.lock().take_joined()
    }

    /// Something holds Wi-Fi now.
    #[cfg(test)]
    pub fn held(&self) -> bool {
        self.shared.lock().held()
    }

    /// The device is going to sleep: in Automatic mode (and on a Kobo in
    /// any mode), Wi-Fi goes off now, and only holds taken after this keep
    /// it on again.
    pub fn sleep(&self) {
        self.change(|core, now| core.sleep(now));
    }

    /// Turns Automatic mode on or off; Wi-Fi as it is becomes the reader's.
    pub fn set_auto(&self, auto: bool) {
        let auto = auto && self.auto_available;
        log::info!("Wi-Fi: Automatic mode {}", if auto { "on" } else { "off" });
        self.change(|core, now| core.set_auto(auto, now));
    }

    /// Failures of switches the reader asked for, since the last call.
    pub fn take_errors(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.shared.lock().errors)
    }

    /// Waits until no switch runs or is due now and Bluetooth is back. True
    /// if that happened within `timeout`.
    #[cfg(test)]
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        self.start();
        self.wait_until(timeout, Core::idle)
    }

    fn wait_until(&self, timeout: Duration, done: impl Fn(&Core, Instant) -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        let mut core = self.shared.lock();
        loop {
            let now = Instant::now();
            if done(&core, now) {
                return true;
            }
            if now >= deadline {
                return false;
            }
            core = self.shared.changed.wait_timeout(core, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Lets a switch that's running or due finish, then stops the thread.
    /// Waits for a Bluetooth restore to ask for Bluetooth, not for it to be back.
    pub fn shutdown(&self) {
        self.shared.lock().prepare_quit();
        self.shared.changed.notify_all();
        if let Some(thread) = self.thread.lock_unpoisoned().take() {
            let _ = thread.join();
        }
        let asked = |core: &Core, _| !core.restoring || (!core.restore_owed && !core.restore_unasked);
        if !self.wait_until(RESTORE_ON_EXIT, asked) {
            log::warn!("Wi-Fi: leaving before Bluetooth was asked back on");
        }
    }

    fn change<T>(&self, f: impl FnOnce(&mut Core, Instant) -> T) -> T {
        let value = f(&mut self.shared.lock(), Instant::now());
        self.start();
        self.shared.wake();
        value
    }

    fn start(&self) {
        let mut thread = self.thread.lock_unpoisoned();
        if thread.is_some() || self.shared.lock().quit {
            return;
        }
        let shared = self.shared.clone();
        match std::thread::Builder::new().name("verso-wifi".into()).spawn(move || run(shared)) {
            Ok(join) => *thread = Some(join),
            Err(e) => {
                log::error!("starting the Wi-Fi thread: {e:#}");
                self.shared.lock().worker_failed();
                self.shared.wake();
            }
        }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Keeps Wi-Fi on (in Automatic mode) while it lives.
pub struct Hold {
    shared: Arc<Shared>,
    id: u64,
    /// `Core::failed` when the hold was taken.
    failed: u64,
    reason: &'static str,
}

impl Hold {
    pub fn cancelled(&self) -> bool {
        !self.shared.lock().current(self.id)
    }

    /// Blocks until Wi-Fi is on. Off the UI thread only.
    pub fn wait_enabled(&self, timeout: Duration) -> Result<(), Wait> {
        self.wait(timeout, |core| core.wifi == Some(true))
    }

    /// Blocks until Wi-Fi has joined a network and, if the network has one,
    /// its default route is there. Off the UI thread only.
    pub fn wait_connected(&self, timeout: Duration) -> Result<(), Wait> {
        self.wait(timeout, Core::connected)?;
        let deadline = Instant::now() + ROUTE_WAIT;
        while !self.shared.radio.has_default_route() && Instant::now() < deadline {
            if self.cancelled() {
                return Err(Wait::Cancelled);
            }
            std::thread::sleep(ROUTE_POLL);
        }
        if self.cancelled() { Err(Wait::Cancelled) } else { Ok(()) }
    }

    fn wait(&self, timeout: Duration, reached: impl Fn(&Core) -> bool) -> Result<(), Wait> {
        let deadline = Instant::now() + timeout;
        let mut core = self.shared.lock();
        core.waiters += 1;
        self.shared.changed.notify_all();
        let result = loop {
            if !core.current(self.id) {
                break Err(Wait::Cancelled);
            }
            if reached(&core) {
                break Ok(());
            }
            if core.failed != self.failed && core.switching.is_none() {
                break Err(Wait::Failed);
            }
            let now = Instant::now();
            if now >= deadline {
                break Err(Wait::TimedOut);
            }
            core = self.shared.changed.wait_timeout(core, deadline - now).unwrap_or_else(|e| e.into_inner()).0;
        };
        core.waiters -= 1;
        result
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let current = self.shared.lock().release(self.id, Instant::now());
        // A hold from before a sleep no longer kept Wi-Fi on; `keep` drops
        // one right after taking its replacement, which isn't a release.
        if current {
            log::info!("Wi-Fi: {} let go", self.reason);
        } else {
            log::info!("Wi-Fi: dropped the hold for {} from before the sleep", self.reason);
        }
        self.shared.wake();
    }
}

fn read(radio: &dyn Radio) -> Reading {
    match radio.link() {
        Ok(Link::Off) => (Some(false), Some(Link::Off)),
        Ok(link) => (Some(true), Some(link)),
        Err(e) => {
            log::error!("Wi-Fi state: {e:#}");
            (None, None)
        }
    }
}

/// `verso-wifi`: readings and switches, one at a time.
fn run(shared: Arc<Shared>) {
    let mut core = shared.lock();
    loop {
        let now = Instant::now();
        let before_recovery = (core.epoch, core.recovery_notice);
        core.tidy(now);
        if (core.epoch, core.recovery_notice) != before_recovery {
            drop(core);
            shared.wake();
            core = shared.lock();
            continue;
        }
        if std::mem::take(&mut core.forget_launch_state) {
            drop(core);
            forget_launch_state(&shared);
            core = shared.lock();
            continue;
        }
        if core.quit && core.target(now).is_none() {
            return;
        }
        if !core.quit && (std::mem::take(&mut core.refresh) || core.poll_due(now)) {
            let token = (core.epoch, core.operation, core.policy_revision);
            drop(core);
            let reading = read(&*shared.radio);
            core = shared.lock();
            let before = core.status(now);
            let current = token == (core.epoch, core.operation, core.policy_revision);
            if current {
                core.apply(reading, Instant::now());
            } else {
                core.apply_actual(reading, Instant::now(), false);
            }
            let changed = core.status(now) != before || core.recovery_notice.is_some();
            drop(core);
            if changed {
                shared.wake();
            }
            core = shared.lock();
            continue;
        }
        if let Some(on) = core.target(now) {
            let asked = core.begin(on);
            let restoring = core.restoring;
            let auto = core.auto;
            drop(core);
            shared.wake();
            if auto {
                note_launch_state(&shared);
            }
            let word = if on { "on" } else { "off" };
            log::info!("Wi-Fi: turning {word}");
            // Bluetooth on its way back reads as off: that restore is owed again.
            let bluetooth = if !on { shared.radio.bluetooth_staying_on() || restoring } else { false };
            let result = shared.radio.set_wifi(on);
            if let Err(e) = &result {
                log::error!("Wi-Fi: turning {word}: {e:#}");
            }
            let reading = read(&*shared.radio);
            core = shared.lock();
            core.finish(on, &result, reading, asked, Instant::now());
            // Owed only now, after the off: a restore sent before it would be undone.
            let spawn = bluetooth && !std::mem::replace(&mut core.restoring, true);
            core.restore_owed |= bluetooth;
            drop(core);
            if spawn {
                let restorer = shared.clone();
                if let Err(e) =
                    std::thread::Builder::new().name("verso-wifi-bt".into()).spawn(move || restore(&restorer))
                {
                    log::error!("starting the Bluetooth restore thread: {e:#}");
                    restore(&shared);
                }
            }
            shared.wake();
            core = shared.lock();
            continue;
        }
        core = match core.deadline() {
            Some(at) => {
                let wait = at.saturating_duration_since(now);
                shared.changed.wait_timeout(core, wait).unwrap_or_else(|e| e.into_inner()).0
            }
            None => shared.changed.wait(core).unwrap_or_else(|e| e.into_inner()),
        };
    }
}

/// Writes the launch state for the launcher, unless an earlier run in this
/// launcher session already did (Verso restarted for an update): one line,
/// `wirelessEnable` and `wifid enable` as 0 or 1.
fn note_launch_state(shared: &Shared) {
    let Some(path) = &shared.marker else { return };
    if path.exists() {
        return;
    }
    let (wireless, wifi) = match shared.radio.switches() {
        Ok(switches) => switches,
        Err(e) => {
            log::warn!("Wi-Fi: reading the launch state: {e:#}");
            return;
        }
    };
    let line = format!("{} {}\n", u8::from(wireless), u8::from(wifi));
    match std::fs::write(path, line) {
        Ok(()) => log::info!(
            "Wi-Fi: noted the launch state for the launcher (airplane mode {}, Wi-Fi {})",
            if wireless { "off" } else { "on" },
            if wifi { "on" } else { "off" }
        ),
        Err(e) => log::warn!("Wi-Fi: writing {}: {e}", path.display()),
    }
}

/// Automatic mode is off: Wi-Fi as it is now is the reader's to keep.
fn forget_launch_state(shared: &Shared) {
    let Some(path) = &shared.marker else { return };
    match std::fs::remove_file(path) {
        Ok(()) => log::info!("Wi-Fi: the launcher won't restore the launch state"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("Wi-Fi: removing {}: {e}", path.display()),
    }
}

/// `verso-wifi-bt`: brings Bluetooth back for every off that owes it.
fn restore(shared: &Shared) {
    loop {
        {
            let mut core = shared.lock();
            if !std::mem::take(&mut core.restore_owed) {
                core.restoring = false;
                core.bluetooth_revision += 1;
                core.restore_unasked = false;
                drop(core);
                shared.wake();
                return;
            }
            core.restore_unasked = true;
        }
        log::info!("Wi-Fi: Bluetooth back on");
        shared.radio.restore_bluetooth(&|| {
            shared.lock().restore_unasked = false;
            shared.wake();
        });
    }
}

#[cfg(test)]
mod recovery_tests;

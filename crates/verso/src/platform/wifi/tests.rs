//! The keeper's rules against a fake clock (`Core`), and its threads
//! against a fake radio.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::keeper::{Core, GRACE};
use super::*;

/// A switch `target` asks for at `now`, run as if it worked.
fn step(core: &mut Core, now: Instant) -> Option<bool> {
    let on = core.target(now)?;
    let asked = core.begin(on);
    let link = if on { Link::Connected } else { Link::Off };
    core.finish(on, &Ok(()), (Some(on), Some(link)), asked, now);
    Some(on)
}

fn core(auto: bool, wifi: bool, now: Instant) -> Core {
    let mut core = Core::new(auto);
    core.apply((Some(wifi), Some(if wifi { Link::Connected } else { Link::Off })), now);
    core
}

#[test]
fn automatic_policy_and_direct_radio_intent_are_independent() {
    let t = Instant::now();
    for auto in [false, true] {
        for radio in [false, true] {
            let mut c = core(auto, radio, t);
            let first = c.hold();
            let second = c.hold();
            assert_eq!(c.status(t).enabled(), Some(radio), "wanted is not confirmed");
            assert_eq!(step(&mut c, t), (auto && !radio).then_some(true));
            c.release(first, t);
            assert_eq!(step(&mut c, t + GRACE), None, "independent second demand");
            c.release(second, t);
            assert_eq!(step(&mut c, t + GRACE - Duration::from_secs(1)), None);
            assert_eq!(step(&mut c, t + GRACE), (auto && (radio || auto)).then_some(false));
            c.direct(true, t);
            assert_eq!(c.status(t).auto, auto);
            assert_eq!(step(&mut c, t), (auto || !radio).then_some(true));
            assert_eq!(step(&mut c, t + GRACE - Duration::from_secs(1)), None);
            assert_eq!(step(&mut c, t + GRACE), auto.then_some(false));
        }
    }
}

#[test]
fn last_demand_release_and_new_demand_own_the_exact_idle_deadline() {
    let t = Instant::now();
    let mut c = core(true, false, t);
    let old = c.hold();
    assert_eq!(step(&mut c, t), Some(true));
    c.release(old, t);
    assert_eq!(step(&mut c, t + Duration::from_secs(179)), None);
    let new = c.hold();
    assert_eq!(step(&mut c, t + GRACE), None);
    assert!(!c.release(old, t + Duration::from_secs(100)), "duplicate release cannot release new request");
    assert_eq!(step(&mut c, t + GRACE * 2), None);
    let released = t + Duration::from_secs(200);
    c.release(new, released);
    assert_eq!(step(&mut c, released + Duration::from_secs(179)), None);
    assert_eq!(step(&mut c, released + GRACE), Some(false));
}

#[test]
fn manual_off_fences_old_demand_and_rejects_new_work_until_acknowledged() {
    let t = Instant::now();
    let mut c = core(true, true, t);
    let old = c.hold();
    let id = c.begin_shutdown().unwrap();
    assert!(c.begin_shutdown().is_none());
    assert_eq!(c.status(t).pending, Some(false));
    assert_eq!(c.status(t).enabled(), Some(true));
    assert_eq!(step(&mut c, t + GRACE * 10), None, "dependency acknowledgement precedes radio");
    assert!(!c.current(old));
    let rejected = c.hold();
    assert!(!c.current(rejected));
    c.direct(true, t);
    assert_eq!(step(&mut c, t), None);
    assert!(!c.finish_shutdown(id + 1));
    assert!(c.finish_shutdown(id));
    assert_eq!(step(&mut c, t), Some(false));
    assert!(c.status(t).auto, "Automatic preference unchanged");
    assert!(!c.release(old, t));
    assert_eq!(step(&mut c, t + GRACE * 10), None, "obsolete release starts no grace/retry");
    let new = c.hold();
    assert_eq!(step(&mut c, t), Some(true));
    c.release(new, t);
    assert_eq!(step(&mut c, t + GRACE), Some(false));
}

#[test]
fn partial_stop_failure_keeps_actual_radio_without_restoring_a_snapshot() {
    let t = Instant::now();
    let mut c = core(true, true, t);
    c.hold();
    let id = c.begin_shutdown().unwrap();
    c.apply((Some(false), Some(Link::Off)), t); // external radio change
    c.abort_shutdown(id, "Transfer stop unconfirmed");
    assert_eq!(c.status(t).enabled(), Some(false));
    assert_eq!(c.status(t).pending, None);
    assert_eq!(step(&mut c, t + GRACE * 2), None);
    assert_eq!(c.errors, ["Transfer stop unconfirmed"]);
    assert!(!c.finish_shutdown(id));
}

#[test]
fn radio_write_read_failures_and_unknown_recovery_never_fabricate_success() {
    let t = Instant::now();
    for reading in [(None, None), (Some(false), Some(Link::Off))] {
        let mut c = core(true, false, t);
        c.direct(true, t);
        let asked = c.begin(true);
        c.finish(true, &Ok(()), reading, asked, t);
        assert_eq!(c.status(t).enabled(), reading.0);
        assert_eq!(c.errors, ["Couldn't confirm Wi-Fi on"]);
        c.apply((Some(true), Some(Link::Connecting)), t + Duration::from_secs(5));
        assert_eq!(c.status(t).state, Some(State::Connecting));
        assert!(!c.connected(), "radio on is not a joined network");
    }
    let mut c = core(true, true, t);
    let id = c.begin_shutdown().unwrap();
    c.finish_shutdown(id);
    let asked = c.begin(false);
    c.finish(false, &Err(anyhow::anyhow!("write failed")), (Some(true), Some(Link::Connected)), asked, t);
    assert_eq!(c.status(t).enabled(), Some(true));
    assert_eq!(c.status(t).pending, None);
    assert_eq!(step(&mut c, t + GRACE * 10), None, "explicit failure never silently retries");
}

#[test]
fn preference_sleep_restart_and_external_readings_preserve_policy_boundaries() {
    let t = Instant::now();
    let mut c = core(true, true, t);
    c.start_grace(t);
    c.set_auto(false, t + Duration::from_secs(179));
    assert_eq!(step(&mut c, t + GRACE), None);
    c.set_auto(true, t + GRACE);
    assert_eq!(step(&mut c, t + GRACE * 2 - Duration::from_secs(1)), None);
    assert_eq!(step(&mut c, t + GRACE * 2), Some(false));
    let demand = c.hold();
    step(&mut c, t);
    c.set_auto(false, t);
    c.apply((Some(false), Some(Link::Off)), t);
    assert_eq!(step(&mut c, t), None, "policy Off prevents activation of existing demand");
    c.set_auto(true, t);
    assert_eq!(step(&mut c, t), Some(true));
    let shutdown = c.begin_shutdown().unwrap();
    c.sleep(t);
    assert!(!c.finish_shutdown(shutdown), "sleep invalidates pending shutdown result");
    assert!(!c.current(demand));
    assert_eq!(step(&mut c, t), Some(false));
    c.release(demand, t);
    assert_eq!(step(&mut c, t + GRACE), None);
    for auto in [false, true] {
        let mut restarted = core(auto, true, t);
        restarted.start_grace(t);
        assert_eq!(step(&mut restarted, t + GRACE), auto.then_some(false));
        restarted.apply((None, None), t);
        assert_eq!(restarted.status(t).enabled(), None);
        assert!(restarted.poll_due(t + Duration::from_secs(5)), "Unknown is re-probed without UI entry");
    }
    let mut kobo = core(false, true, t);
    kobo.off_in_sleep = true;
    kobo.sleep(t);
    assert_eq!(step(&mut kobo, t), Some(false));
    kobo.hold();
    assert_eq!(step(&mut kobo, t), None, "new demand still obeys Automatic Off");
}

#[test]
fn requests_have_generation_owned_quiescence_and_existing_link_only_authority() {
    let radio = FakeRadio::new(true);
    let keeper = Keeper::new(radio.clone(), false);
    let epoch = keeper.generation();
    let first = keeper.request("existing connection", epoch, false).unwrap();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(keeper.confirmed_enabled(), Some(false));
    assert!(radio.calls().is_empty());
    let shutdown = keeper.begin_shutdown().unwrap();
    assert!(first.cancelled());
    assert!(keeper.request("racing new request", keeper.generation(), true).is_none());
    assert!(!keeper.wait_quiescent(shutdown, Duration::ZERO));
    drop(first);
    assert!(keeper.wait_quiescent(shutdown, Duration::ZERO));
    assert!(keeper.finish_shutdown(shutdown));
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert!(keeper.request("old retry", epoch, true).is_none());
    assert!(keeper.request("new explicit request", keeper.generation(), true).is_some());
}

/// A radio for keeper tests here and for the features that hold Wi-Fi.
#[derive(Default)]
pub(crate) struct FakeRadio {
    pub wifi: Mutex<bool>,
    /// Wi-Fi that's on has joined a network.
    pub connects: AtomicBool,
    /// How many more readings find no default route yet.
    pub routeless: AtomicUsize,
    bluetooth: AtomicBool,
    calls: Mutex<Vec<String>>,
    /// Bringing Bluetooth back waits for a message here.
    restore_gate: Mutex<Option<mpsc::Receiver<()>>>,
}

impl FakeRadio {
    /// Wi-Fi off; it joins a network once on if `connects`.
    pub fn new(connects: bool) -> Arc<Self> {
        Arc::new(Self { connects: AtomicBool::new(connects), ..Default::default() })
    }
    /// A keeper in Automatic mode on a radio that joins a network once on.
    pub fn auto_keeper() -> (Arc<Self>, Arc<Keeper>) {
        let radio = Self::new(true);
        let keeper = Arc::new(Keeper::new(radio.clone(), true));
        (radio, keeper)
    }
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    fn wait_for_call(&self, call: &str) {
        let start = Instant::now();
        while !self.calls().iter().any(|c| c == call) {
            assert!(start.elapsed() < Duration::from_secs(5), "waiting for {call}: {:?}", self.calls());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Radio for FakeRadio {
    fn link(&self) -> anyhow::Result<Link> {
        Ok(match (*self.wifi.lock().unwrap(), self.connects.load(Ordering::SeqCst)) {
            (false, _) => Link::Off,
            (true, false) => Link::Connecting,
            (true, true) => Link::Connected,
        })
    }
    fn has_default_route(&self) -> bool {
        // Only the waiting test thread reads this.
        let left = self.routeless.load(Ordering::SeqCst);
        self.routeless.store(left.saturating_sub(1), Ordering::SeqCst);
        left == 0
    }
    fn bluetooth_staying_on(&self) -> bool {
        self.bluetooth.load(Ordering::SeqCst)
    }
    fn set_wifi(&self, on: bool) -> anyhow::Result<()> {
        self.calls.lock().unwrap().push(format!("wifi {on}"));
        *self.wifi.lock().unwrap() = on;
        if !on {
            self.bluetooth.store(false, Ordering::SeqCst);
        }
        Ok(())
    }
    fn restore_bluetooth(&self, asked: &dyn Fn()) {
        self.calls.lock().unwrap().push("bluetooth restoring".into());
        asked();
        // Bluetooth takes its time to come back.
        if let Some(gate) = &*self.restore_gate.lock().unwrap() {
            gate.recv_timeout(Duration::from_secs(10)).expect("permit");
        }
        self.bluetooth.store(true, Ordering::SeqCst);
    }
}

#[test]
fn an_old_launcher_gets_no_automatic_mode() {
    // beta.16 and before say 2 or less and don't restore Wi-Fi.
    assert_eq!([0, 1, 2, 3].map(super::auto_available), [true, false, false, true]);
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join(super::RESTORE_MARKER);
    let radio = FakeRadio::new(true);
    let keeper = Keeper::new(radio.clone(), true).with_restore_marker(marker.clone()).without_auto();
    keeper.set_auto(true);
    assert!(!keeper.auto());
    keeper.turn_on();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(radio.calls(), ["wifi true"]);
    assert!(!marker.exists(), "nothing left for a later launch to apply");
}

#[test]
fn wait_connected_times_out() {
    let radio = Arc::new(FakeRadio::default());
    let keeper = Keeper::new(radio.clone(), true);
    let hold = keeper.hold("lookup");
    assert_eq!(hold.wait_enabled(Duration::from_secs(5)), Ok(()));
    assert_eq!(hold.wait_connected(Duration::from_millis(50)), Err(Wait::TimedOut));
    assert_eq!(keeper.status().state, Some(State::Connecting));
    // The link is read again while something waits.
    radio.connects.store(true, Ordering::SeqCst);
    assert_eq!(hold.wait_connected(Duration::from_secs(5)), Ok(()));
    assert_eq!(keeper.status().state, Some(State::On));
    // A request waits for the default route, which can follow the address.
    radio.routeless.store(2, Ordering::SeqCst);
    assert_eq!(hold.wait_connected(Duration::from_secs(5)), Ok(()));
    assert_eq!(radio.routeless.load(Ordering::SeqCst), 0);
}

#[test]
fn leaving_waits_for_bluetooth_to_be_asked_back_not_for_it_to_be_back() {
    let radio = Arc::new(FakeRadio { wifi: Mutex::new(true), ..Default::default() });
    radio.bluetooth.store(true, Ordering::SeqCst);
    let (gate, rx) = mpsc::channel();
    *radio.restore_gate.lock().unwrap() = Some(rx);
    let keeper = Keeper::new(radio.clone(), true);
    keeper.turn_on();
    keeper.finish_shutdown(keeper.begin_shutdown().unwrap());
    radio.wait_for_call("bluetooth restoring");
    let started = Instant::now();
    keeper.shutdown();
    assert!(started.elapsed() < Duration::from_secs(1), "waited {:?}", started.elapsed());
    gate.send(()).unwrap();
}

#[test]
fn a_hold_taken_while_an_off_restores_bluetooth_ends_with_wifi_on() {
    let radio = Arc::new(FakeRadio { wifi: Mutex::new(true), connects: AtomicBool::new(true), ..Default::default() });
    radio.bluetooth.store(true, Ordering::SeqCst);
    let (gate, rx) = mpsc::channel();
    *radio.restore_gate.lock().unwrap() = Some(rx);
    let keeper = Keeper::new(radio.clone(), true);
    keeper.turn_on();
    keeper.finish_shutdown(keeper.begin_shutdown().unwrap());
    radio.wait_for_call("bluetooth restoring");
    // No link yet, so the worker turning Wi-Fi on can't race this to On.
    radio.connects.store(false, Ordering::SeqCst);
    let hold = keeper.hold("lookup");
    assert!(hold.wait_enabled(Duration::from_secs(5)).is_ok());
    assert_eq!(keeper.status().state, Some(State::Connecting));
    assert_eq!(hold.wait_enabled(Duration::from_secs(5)), Ok(()), "not behind the restore");
    assert_eq!(radio.calls(), ["wifi false", "bluetooth restoring", "wifi true"]);
    // An off while Bluetooth is still coming back owes another restore after it.
    drop(hold);
    keeper.turn_on();
    assert!(keeper.begin_shutdown().is_none(), "airplane Off waits for the current Bluetooth restore owner");
    gate.send(()).unwrap();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    keeper.finish_shutdown(keeper.begin_shutdown().unwrap());
    let offs = || radio.calls().iter().filter(|c| *c == "wifi false").count();
    let start = Instant::now();
    while offs() < 2 {
        assert!(start.elapsed() < Duration::from_secs(5), "{:?}", radio.calls());
        std::thread::sleep(Duration::from_millis(5));
    }
    gate.send(()).unwrap();
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(radio.calls(), ["wifi false", "bluetooth restoring", "wifi true", "wifi false", "bluetooth restoring"]);
    assert!(radio.bluetooth.load(Ordering::SeqCst));
}

#[test]
fn the_launch_state_is_noted_before_the_first_automatic_switch_and_forgotten_with_automatic_mode() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join(RESTORE_MARKER);
    let on = || FakeRadio { wifi: Mutex::new(true), connects: AtomicBool::new(true), ..Default::default() };
    // Automatic mode off: switches leave no marker.
    let radio = Arc::new(on());
    let keeper = Keeper::new(radio.clone(), false).with_restore_marker(marker.clone());
    keeper.finish_shutdown(keeper.begin_shutdown().unwrap());
    radio.wait_for_call("wifi false");
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert!(!marker.exists());
    // Automatic mode: the state from before the first switch.
    let radio = Arc::new(on());
    let keeper = Keeper::new(radio.clone(), true).with_restore_marker(marker.clone());
    keeper.turn_on();
    keeper.finish_shutdown(keeper.begin_shutdown().unwrap());
    radio.wait_for_call("wifi false");
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "1 1\n");
    // A restart in the same launcher session keeps the first one.
    let radio = Arc::new(FakeRadio::default());
    let keeper = Keeper::new(radio.clone(), true).with_restore_marker(marker.clone());
    keeper.turn_on();
    radio.wait_for_call("wifi true");
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "1 1\n");
    keeper.set_auto(false);
    assert!(keeper.wait_idle(Duration::from_secs(5)));
    let start = Instant::now();
    while marker.exists() {
        assert!(start.elapsed() < Duration::from_secs(5), "the marker stays");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn wifid_enable_is_read_at_most_every_ten_seconds_until_forgotten() {
    let t = Instant::now();
    let cache = EnableCache::new();
    let reads = AtomicUsize::new(0);
    let link = |now| {
        let read = || {
            reads.fetch_add(1, Ordering::Relaxed);
            Ok(true)
        };
        link_with(&cache, now, read, || false).unwrap()
    };
    // The keeper polls a connecting link every 500 ms for 25 s.
    for poll in 0..50 {
        assert_eq!(link(t + Duration::from_millis(500) * poll), Link::Connecting);
    }
    assert_eq!(reads.load(Ordering::Relaxed), 3, "at 0, 10 and 20 s");
    // `set_wifi` and a wake forget it: the next reading asks again.
    cache.forget();
    link(t + Duration::from_secs(25));
    assert_eq!(reads.load(Ordering::Relaxed), 4);
    // A reading that a switch forgot while it ran isn't kept either.
    let _ = cache.get(t + Duration::from_secs(40), || {
        cache.forget();
        Ok(false)
    });
    link(t + Duration::from_secs(41));
    assert_eq!(reads.load(Ordering::Relaxed), 5);
    // A failed reading isn't kept.
    let cache = EnableCache::new();
    assert!(link_with(&cache, t, || anyhow::bail!("lipc"), || true).is_err());
    assert_eq!(link_with(&cache, t, || Ok(false), || true).unwrap(), Link::Off);
}

#[test]
fn describes_the_link_without_naming_the_network_or_access_point() {
    let status = "bssid=AA:BB:CC:DD:EE:FF\nfreq=5180\nssid=Corner Cafe\nid=0\nmode=station\nwpa_state=COMPLETED\nip_address=10.1.2.3\n";
    let signal = "RSSI=-61\nLINKSPEED=72\nNOISE=9999\nFREQUENCY=5180\n";
    let wireless =
        "Inter-| sta-|   Quality        |\n face | tus | link level noise |\n wlan0: 0000   54.  -48.  -256        0\n";
    let full = super::describe_link(status, signal, wireless, "wlan0").unwrap();
    assert!(full.starts_with("state COMPLETED, network "), "{full}");
    assert!(full.ends_with("5 GHz (5180 MHz), signal -61 dBm, 72 Mbps"), "{full}");
    assert!(!full.contains("Cafe") && !full.contains("AA:BB") && !full.contains("aa:bb"), "{full}");
    // The same access point reads the same in any case; the signal falls
    // back to /proc/net/wireless.
    let lower = status.replace("AA:BB:CC:DD:EE:FF", "aa:bb:cc:dd:ee:ff");
    let fallback = super::describe_link(&lower, "", wireless, "wlan0").unwrap();
    assert_eq!(fallback, full.replace("signal -61 dBm, 72 Mbps", "signal -48 dBm"));
    // The Wi-Fi interface's line: eth0 on a Kobo with FW 4.
    let on_eth0 = super::describe_link(&lower, "", &wireless.replace("wlan0:", "eth0:"), "eth0").unwrap();
    assert_eq!(on_eth0, fallback);
    assert_eq!(super::describe_link(&lower, "", wireless, "eth0"), Some(fallback.replace(", signal -48 dBm", "")));
    assert_eq!(super::describe_link("", "", "", "wlan0"), None);
}

#[test]
fn dependency_abort_cannot_be_bypassed_by_fresh_idle_policy_or_read_glitches() {
    let t = Instant::now();
    let mut c = core(true, true, t);
    let id = c.begin_shutdown().unwrap();
    c.abort_shutdown(id, "Required stop unconfirmed");
    let fresh = c.hold();
    c.release(fresh, t);
    assert_eq!(step(&mut c, t + GRACE), None, "a new lookup cannot bypass failed dependency stop");
    c.set_auto(false, t);
    c.set_auto(true, t);
    assert_eq!(step(&mut c, t + GRACE), None);
    c.sleep(t);
    let invalid = c.hold();
    assert_eq!(step(&mut c, t), Some(false), "invalid passive hold cannot erase sleep Off");
    c.release(invalid, t);
    c.resume();
    assert_eq!(step(&mut c, t), None);
    let id = c.begin_shutdown().unwrap();
    c.finish_shutdown(id);
    assert_eq!(step(&mut c, t), Some(false), "a new acknowledged shutdown clears the availability fence");

    let mut c = core(true, true, t);
    c.direct(true, t);
    c.apply((None, None), t + Duration::from_secs(179));
    c.apply((Some(true), Some(Link::Connected)), t + GRACE);
    assert_eq!(step(&mut c, t + GRACE), Some(false), "Unknown recovery preserves original monotonic deadline");
}

#[test]
fn transfer_restoration_debt_waits_for_other_requests_and_survives_only_sleep_cancellation() {
    for boundary in ["overlap", "sleep", "new direct intent"] {
        let radio = FakeRadio::new(true);
        let keeper = Keeper::new(radio.clone(), false);
        let transfer = keeper.transfer_request(keeper.generation()).unwrap();
        assert_eq!(transfer.wait_enabled(Duration::from_secs(5)), Ok(()));
        let other = keeper.request("existing-link request", keeper.generation(), false).unwrap();
        if boundary == "sleep" {
            keeper.sleep();
        }
        if boundary == "new direct intent" {
            assert!(keeper.turn_on());
        }
        drop(transfer);
        if boundary == "overlap" {
            assert!(keeper.wait_idle(Duration::from_secs(5)));
            assert_eq!(keeper.confirmed_enabled(), Some(true));
        }
        drop(other);
        assert!(keeper.wait_idle(Duration::from_secs(5)));
        assert_eq!(keeper.confirmed_enabled(), Some(boundary == "new direct intent"), "{boundary}");
    }
}

#[test]
fn wifi_worker_failure_resolves_unsent_pending_and_permits_explicit_retry() {
    let t = Instant::now();
    let mut c = core(true, false, t);
    c.direct(true, t);
    assert_eq!(c.status(t).pending, Some(true));
    c.worker_failed();
    assert_eq!(c.status(t).pending, None);
    assert_eq!(c.status(t).enabled(), Some(false));
    assert_eq!(c.errors, ["Wi-Fi worker unavailable"]);
    c.direct(true, t);
    assert_eq!(step(&mut c, t), Some(true));
    for ready in [false, true] {
        let id = c.begin_shutdown().unwrap();
        if ready {
            assert!(c.finish_shutdown(id));
        }
        c.worker_failed();
        assert_eq!(c.status(t).pending, None);
        assert!(!c.finish_shutdown(id));
        assert!(c.begin_shutdown().is_some());
        c.worker_failed();
    }
}

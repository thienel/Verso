//! The session's lifecycle against a fake device (device::fake).

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::device::fake::{Net, NetRadio, device, free_port};
use super::*;

const IP: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 42);

struct Fixture {
    net: Arc<Mutex<Net>>,
    wifi: Arc<wifi::Keeper>,
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new(net: Net) -> Self {
        let net = Arc::new(Mutex::new(net));
        let wifi = Arc::new(wifi::Keeper::new(Arc::new(NetRadio(net.clone())), false));
        Self { net, wifi, dir: tempfile::tempdir().unwrap() }
    }

    fn device(&self) -> Device {
        let mut device = device(&self.net, self.dir.path().to_owned());
        device.listen = SocketAddr::from((Ipv4Addr::LOCALHOST, free_port()));
        device.wifi = self.wifi.clone();
        device
    }

    fn start(&self, device: Device) -> Session {
        let store = crate::store::Store::at(self.dir.path().join("data"));
        let books = self.dir.path().join("books");
        let _ = std::fs::create_dir_all(&books);
        let _ = store.save_library_folders(vec![books]);
        let library = store.library_worker(Waker::new(|| {}));
        Session::start(Arc::new(device), store, library, Waker::new(|| {}), "verso".into(), false)
    }

    /// What the device was asked to do, once Wi-Fi is done switching.
    fn calls(&self) -> Vec<String> {
        assert!(self.wifi.wait_idle(Duration::from_secs(5)));
        std::mem::take(&mut self.net.lock().unwrap().calls)
    }

    fn marker(&self) -> bool {
        marker_path(self.dir.path()).exists()
    }

    fn postponed(&self) -> u32 {
        self.net.lock().unwrap().postponed
    }
}

fn wait_for(session: &Session, what: &str, done: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let start = Instant::now();
    loop {
        let snapshot = session.snapshot();
        if done(&snapshot) {
            return snapshot;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "waiting for {what}: {snapshot:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn close(session: &mut Session) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !session.close() {
        assert!(Instant::now() < deadline, "actual cleanup acknowledgement");
        std::thread::yield_now();
    }
}

fn restart(session: &mut Session) {
    close(session);
    assert!(session.restart());
}

/// GET /api/status (signed out: 401) on the session's port.
fn request(port: u16) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let request = format!("GET /api/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes())?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

#[test]
fn starts_everything_and_puts_it_all_back() {
    let f = Fixture::new(Net { address: Some(IP), ..Net::default() });
    let device = f.device();
    let port = device.listen.port();
    let mut session = f.start(device);
    let ready = wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
    assert_eq!(ready.address, Some(IP));
    assert_eq!(ready.name_url().as_deref(), Some(&*format!("http://verso.local:{port}")));
    assert_eq!(ready.qr_url(), Some(format!("http://192.168.1.42:{port}/#code={}", ready.code)));
    assert!(ready.code.len() == 4);
    assert_eq!(f.calls(), ["wifi true", "firewall true", "responder verso"]);
    assert!(f.marker());
    assert!(request(port).unwrap().starts_with("HTTP/1.1 401"), "the server answers");
    // The idle countdown is restarted every postpone_every while serving.
    let start = Instant::now();
    while f.postponed() < 3 {
        assert!(start.elapsed() < Duration::from_secs(5), "postponed {} times", f.postponed());
        std::thread::sleep(Duration::from_millis(10));
    }

    close(&mut session);
    assert_eq!(f.calls(), ["firewall false", "stop responder 4242", "wifi false"]);
    assert!(!f.marker());
    let postponed = f.postponed();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.postponed(), postponed, "and no longer once closed");
    // The server's own state: once released, its port may go to another test.
    assert!(session.shared.lock().running.server.is_none(), "nothing serves after closing");
    close(&mut session);
    assert!(f.calls().is_empty(), "closing twice does nothing more");
}

#[test]
fn leaves_wifi_and_another_responder_alone() {
    let f =
        Fixture::new(Net { wifi: true, address: Some(IP), other_responder: Some("verso-2".into()), ..Net::default() });
    let mut session = f.start(f.device());
    let ready = wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
    assert_eq!(ready.hostname.as_deref(), Some("verso-2"));
    close(&mut session);
    assert_eq!(f.calls(), ["firewall true", "firewall false"]);
    assert!(!f.marker());
}

#[test]
fn waits_for_wifi_then_offers_try_again() {
    let f = Fixture::new(Net::default());
    let mut session = f.start(f.device());
    wait_for(&session, "waiting", |s| s.phase == Phase::Waiting);
    wait_for(&session, "no network", |s| s.phase == Phase::NoNetwork);
    assert!(f.calls().iter().all(|c| !c.starts_with("responder")), "no responder without a network");
    session.retry();
    wait_for(&session, "waiting again", |s| s.phase == Phase::Waiting);
    f.net.lock().unwrap().address = Some(IP);
    wait_for(&session, "connected", |s| s.phase == Phase::Ready && s.address == Some(IP));
    // Wi-Fi drops: back to waiting.
    f.net.lock().unwrap().address = None;
    wait_for(&session, "waiting after a drop", |s| s.phase == Phase::Waiting);
    close(&mut session);
}

#[test]
fn reports_wifi_and_port_failures() {
    let f = Fixture::new(Net { wifi_fails: true, ..Net::default() });
    let mut session = f.start(f.device());
    wait_for(&session, "no Wi-Fi", |s| s.phase == Phase::Failed(Failure::Wifi));
    // Nothing is kept on for the failure screen.
    assert_eq!(f.calls(), ["wifi true"], "a failed On readback stays Off; no fabricated restore write");
    close(&mut session);

    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let mut device = f.device();
    device.listen = taken.local_addr().unwrap();
    let mut session = f.start(device);
    wait_for(&session, "port in use", |s| s.phase == Phase::Failed(Failure::PortInUse));
    assert!(f.calls().is_empty(), "the port is never opened");
    assert!(!f.marker());
    drop(taken);
    restart(&mut session);
    wait_for(&session, "ready after trying again", |s| s.phase == Phase::Ready);
    close(&mut session);

    // Crash recovery needs the marker: without it the port stays shut.
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let mut device = f.device();
    device.markers = f.dir.path().join("not-a-folder");
    std::fs::write(&device.markers, "").unwrap();
    let mut session = f.start(device);
    wait_for(&session, "no marker", |s| s.phase == Phase::Failed(Failure::Server));
    assert!(f.calls().is_empty(), "the port is never opened");
    close(&mut session);
}

#[test]
fn sleep_acknowledges_cleanup_releases_demand_and_a_new_start_has_a_new_code() {
    let f = Fixture::new(Net { address: Some(IP), ..Net::default() });
    let device = f.device();
    let mut session = f.start(device);
    let first = wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
    f.calls();
    // Stopping doesn't wait for what's given back (the UI thread calls it).
    f.net.lock().unwrap().slow_firewall = Duration::from_millis(500);
    let start = Instant::now();
    session.stop(Stop::Slept);
    assert!(start.elapsed() < Duration::from_millis(400), "stop waited {:?}", start.elapsed());
    assert_eq!(session.snapshot().phase, Phase::Stopping(Stop::Slept));
    assert!(session.idle_deadline().is_none());
    while !session.thread.as_ref().is_none_or(|t| t.is_finished()) {
        assert!(start.elapsed() < Duration::from_secs(5), "the session's thread didn't end");
        std::thread::sleep(Duration::from_millis(10));
    }
    f.net.lock().unwrap().slow_firewall = Duration::ZERO;
    assert_eq!(session.snapshot().phase, Phase::Stopped(Stop::Slept));
    assert_eq!(f.calls(), ["firewall false", "stop responder 4242", "wifi false"]);
    assert!(!f.marker());
    let postponed = f.postponed();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.postponed(), postponed, "the Kindle may sleep again once stopped");
    // The server's own state: once released, its port may go to another test.
    assert!(session.shared.lock().running.server.is_none(), "the server is stopped");

    restart(&mut session);
    let second = wait_for(&session, "ready again", |s| s.phase == Phase::Ready && s.hostname.is_some());
    assert_ne!(first.code, second.code);
    assert_eq!(
        f.calls(),
        ["wifi true", "firewall true", "responder verso"],
        "a new explicit session restores its required radio"
    );
    close(&mut session);
    assert_eq!(f.calls(), ["firewall false", "stop responder 4242", "wifi false"]);
}

#[test]
fn idle_deadline_follows_requests() {
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let device = f.device();
    let port = device.listen.port();
    let idle = device.idle;
    let mut session = f.start(device);
    wait_for(&session, "ready", |s| s.phase == Phase::Ready);
    let first = session.idle_deadline().unwrap();
    assert!(first <= Instant::now() + idle);
    std::thread::sleep(Duration::from_millis(50));
    request(port).unwrap();
    let after = session.idle_deadline().unwrap();
    assert!(after > first, "a request restarts the idle time");
    session.stop(Stop::Idle);
    wait_for(&session, "idle cleanup acknowledged", |s| s.phase == Phase::Stopped(Stop::Idle));
    close(&mut session);
}

#[test]
fn cleans_up_after_a_crash() {
    let f = Fixture::new(Net::default());
    let device = f.device();
    cleanup_after_crash(&device);
    assert!(f.calls().is_empty(), "nothing to do without a marker");
    std::fs::write(marker_path(f.dir.path()), "1\n").unwrap();
    cleanup_after_crash(&device);
    assert_eq!(f.calls(), ["firewall false"]);
    assert!(!f.marker());
}

#[test]
fn dropping_the_session_closes_it() {
    let f = Fixture::new(Net { address: Some(IP), ..Net::default() });
    let session = f.start(f.device());
    wait_for(&session, "ready", |s| s.phase == Phase::Ready);
    drop(session);
    let deadline = Instant::now() + Duration::from_secs(5);
    while f.wifi.snapshot().active_requests > 0 {
        assert!(Instant::now() < deadline, "detached cleanup retains its operation lease until ack");
        std::thread::yield_now();
    }
    let calls = f.calls();
    assert_eq!(calls.last().map(String::as_str), Some("wifi false"), "{calls:?}");
    assert!(!f.marker());
}

#[test]
fn manual_wifi_shutdown_waits_for_real_session_cleanup_and_hides_stale_credentials() {
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let device = f.device();
    let port = device.listen.port();
    let mut session = f.start(device);
    wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
    let epoch = f.wifi.generation();
    assert_eq!(f.wifi.snapshot().active_requests, 1);
    let id = f.wifi.begin_shutdown().unwrap();
    assert!(f.wifi.transfer_request(f.wifi.generation()).is_none());
    assert!(!f.wifi.wait_quiescent(id, Duration::ZERO));
    f.wifi.stop_services(id).unwrap();
    assert!(f.wifi.wait_quiescent(id, Duration::ZERO));
    let stopped = session.snapshot();
    assert_eq!(stopped.phase, Phase::Stopped(Stop::RadioOff));
    assert!(stopped.address.is_none() && stopped.hostname.is_none() && stopped.code.is_empty());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err(), "actual socket owner has returned");
    assert!(!f.marker());
    assert!(f.net.lock().unwrap().wifi, "radio has not switched before dependency ack");
    assert!(f.wifi.finish_shutdown(id));
    assert!(f.wifi.wait_idle(Duration::from_secs(5)));
    assert!(!f.net.lock().unwrap().wifi);
    assert!(f.wifi.request("old retry", epoch, true).is_none());
    restart(&mut session);
    wait_for(&session, "new explicit session", |s| s.phase == Phase::Ready);
    close(&mut session);
}

#[test]
fn unconfirmed_transfer_responder_stop_aborts_radio_shutdown_without_false_cleanup_success() {
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let mut device = f.device();
    device.stop_responder = Box::new(|_| {}); // Physical stop failed; alive() remains true.
    let mut session = f.start(device);
    wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
    let id = f.wifi.begin_shutdown().unwrap();
    assert!(f.wifi.stop_services(id).is_err());
    f.wifi.abort_shutdown(id, "Transfer stop unconfirmed");
    assert!(f.wifi.wait_idle(Duration::from_secs(5)));
    assert_eq!(session.snapshot().phase, Phase::Failed(Failure::Shutdown));
    assert_eq!(f.wifi.confirmed_enabled(), Some(true));
    assert!(f.net.lock().unwrap().ours.is_some(), "actual failed dependency is retained");
    assert!(!f.calls().contains(&"wifi false".into()));
    assert!(!session.close(), "failed dependency cannot be discarded by close");
    assert!(!session.restart(), "restart cannot erase failed responder ownership");
    assert_eq!(session.shared.lock().running.responder, Some(4242));
    assert_eq!(f.wifi.confirmed_enabled(), Some(true));
}

#[test]
fn close_never_joins_a_blocked_cleanup_on_ui_and_retry_keeps_failed_resource_identity() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let mut device = f.device();
    let (started, waiting) = mpsc::channel();
    let (release, permits) = mpsc::channel();
    let permits = Mutex::new(permits);
    device.firewall = Box::new(move |on| {
        if !on {
            started.send(()).unwrap();
            permits.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
        }
    });
    let allow_stop = Arc::new(AtomicBool::new(false));
    let allowed = allow_stop.clone();
    let net = f.net.clone();
    device.stop_responder = Box::new(move |_| {
        if allowed.load(Ordering::SeqCst) {
            net.lock().unwrap().ours = None;
        }
    });
    let mut session = f.start(device);
    wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
    let start = Instant::now();
    assert!(!session.close());
    assert!(start.elapsed() < Duration::from_millis(400), "UI close does not join network cleanup");
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!session.quiescent());
    assert!(session.snapshot().code.is_empty());
    release.send(()).unwrap();
    wait_for(&session, "failed responder cleanup", |s| s.phase == Phase::Failed(Failure::Shutdown));
    assert_eq!(session.shared.lock().running.responder, Some(4242));
    assert!(!session.restart(), "an old failed PID cannot be erased by a fresh session");
    wait_for(&session, "retry still fails", |s| s.phase == Phase::Failed(Failure::Shutdown));
    assert_eq!(session.shared.lock().running.responder, Some(4242));
    allow_stop.store(true, Ordering::SeqCst);
    session.retry_cleanup();
    wait_for(&session, "actual cleanup retry acknowledgement", |s| s.phase == Phase::Stopped(Stop::Done));
    close(&mut session);
    drop(session);
    let id = f.wifi.begin_shutdown().unwrap();
    f.wifi.stop_services(id).unwrap();
    assert!(f.wifi.wait_quiescent(id, Duration::ZERO));
    assert!(f.wifi.finish_shutdown(id));
    assert!(f.wifi.wait_idle(Duration::from_secs(5)));
    assert_eq!(f.wifi.confirmed_enabled(), Some(false));
}

#[test]
fn retained_weak_stop_callback_distinguishes_acknowledged_owner_loss_from_failed_cleanup() {
    for failed in [false, true] {
        let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
        let mut device = f.device();
        if failed {
            device.stop_responder = Box::new(|_| {});
        }
        let mut session = f.start(device);
        wait_for(&session, "ready", |s| s.phase == Phase::Ready && s.hostname.is_some());
        let retained = f.wifi.retained_service_stops().pop().unwrap();
        if failed {
            assert!(!session.close());
            wait_for(&session, "actual failed cleanup", |s| s.phase == Phase::Failed(Failure::Shutdown));
        } else {
            close(&mut session);
        }
        drop(session);
        assert_eq!(retained().is_err(), failed, "expired weak owner requires its actual cleanup proof");
    }
}

#[test]
fn activity_completion_keeps_original_newest_first_and_bounded_semantics() {
    let f = Fixture::new(Net { wifi: true, address: Some(IP), ..Net::default() });
    let mut session = f.start(f.device());
    wait_for(&session, "ready", |s| s.phase == Phase::Ready);
    let activity = SessionActivity { shared: Arc::downgrade(&session.shared), waker: Waker::new(|| {}) };
    let first = activity.begin_receiving("First.epub".into());
    let second = activity.begin_receiving("Second.epub".into());
    assert!(matches!(&session.snapshot().activity[0],Activity::Receiving{name} if name=="Second.epub"));
    activity.finish_receiving(first, Some(Activity::Received { name: "First.epub".into(), folder: "Books".into() }));
    let events = session.snapshot().activity;
    assert!(matches!(&events[0],Activity::Received{name,..} if name=="First.epub"));
    assert!(matches!(&events[1],Activity::Receiving{name} if name=="Second.epub"));
    activity.finish_receiving(second, None);
    assert_eq!(session.snapshot().activity.len(), 1, "cancelled receive is removed, no invented failure event");
    for i in 0..55 {
        activity.push(Activity::Setting { label: i.to_string() });
    }
    let events = session.snapshot().activity;
    assert_eq!(events.len(), 50);
    assert!(matches!(&events[0],Activity::Setting{label} if label=="54"));
    assert!(matches!(&events[49],Activity::Setting{label} if label=="5"));
    close(&mut session);
}

/// Production Session with controlled SSH discovery ownership changes; this
/// exercises Session's retry/borrowing, not Linux process or radio hardware.
#[test]
fn ssh_discovery_handoff_reacquires_after_ssh_stop_and_preserves_remaining_hold() {
    for ssh_first in [false, true] {
        let f = Fixture::new(Net {
            address: Some(IP),
            other_responder: ssh_first.then(|| "ssh-name".into()),
            ..Net::default()
        });
        if ssh_first {
            f.wifi.keep(crate::platform::ssh::SSH_HOLD, true);
        }
        let mut session = f.start(f.device());
        wait_for(&session, "initial discovery", |s| s.phase == Phase::Ready && s.hostname.is_some());
        if !ssh_first {
            f.wifi.keep(crate::platform::ssh::SSH_HOLD, true);
            let mut net = f.net.lock().unwrap();
            net.ours = None; // SSH replaces app-watched responder under mDNS lock.
            net.other_responder = Some("ssh-name".into());
        }
        wait_for(&session, "borrowed SSH discovery", |s| s.hostname.as_deref() == Some("ssh-name"));
        close(&mut session);
        assert_eq!(f.net.lock().unwrap().other_responder.as_deref(), Some("ssh-name"));
        assert!(f.net.lock().unwrap().wifi, "remaining SSH hold owns the radio");
        restart(&mut session);
        wait_for(&session, "new borrowed session", |s| s.phase == Phase::Ready && s.hostname.is_some());
        f.net.lock().unwrap().other_responder = None; // SSH stop acknowledged.
        f.wifi.keep(crate::platform::ssh::SSH_HOLD, false);
        wait_for(&session, "Transfer reacquires discovery", |s| s.hostname.as_deref() == Some("verso"));
        assert!(f.net.lock().unwrap().wifi, "Transfer retains the radio");
        close(&mut session);
        assert!(f.calls().contains(&"stop responder 4242".into()));
        assert!(f.net.lock().unwrap().ours.is_none());
    }
}

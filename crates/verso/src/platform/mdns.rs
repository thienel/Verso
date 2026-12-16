//! Lets computers on the Wi-Fi find the device as `verso.local` while the
//! SSH server runs or Wi-Fi transfer is open, through the bundled responder
//! (crates/verso-mdns, installed as verso-redesign/bin/vrd-mdns). The responder
//! watches the process it serves and exits when it does: the SSH server
//! (whoever stops it, Verso or KOReader), or Verso itself for Wi-Fi
//! transfer, so it can't outlive a crash.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::process::{alive, runs_replaced, wait_until};
use crate::lock::MutexExt;
use std::os::unix::process::CommandExt;
static LIFECYCLE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn binary() -> PathBuf {
    super::storage::paths().app().join("bin/vrd-mdns")
}
/// A few lines per run: start, address, the name won, why it stopped.
const LOG: &str = "/tmp/verso-redesign/mdns.log";

/// Starts the responder for the process `pid` called `name` (the SSH
/// server), unless it's already running the current build.
pub fn ensure(label: &str, pid: i32, name: &str) {
    let _owner = LIFECYCLE.lock_unpoisoned();
    ensure_owned(label, pid, name);
}

fn ensure_owned(label: &str, watched: i32, name: &str) {
    if let Some(pid) = verso_mdns::running_pid() {
        if !runs_replaced(pid, &binary().to_string_lossy()) && watches(pid, watched) {
            return;
        }
        // deploy.sh renames the new binary into place, and an update moves
        // the old one aside; the old process keeps running the old code
        // until restarted.
        log::info!("mDNS: replacing an obsolete responder or watcher");
        if !terminate(pid) {
            return;
        }
    }
    let binary = binary();
    if !binary.exists() {
        log::warn!("mDNS: {} is missing; not advertising a name", binary.display());
        return;
    }
    let fork_label = label == verso_mdns::DEFAULT_LABEL || label.starts_with("verso-redesign-");
    let label = if fork_label && verso_mdns::valid_label(label) { label } else { verso_mdns::DEFAULT_LABEL };
    let log = open_log().map_or_else(Stdio::null, Stdio::from);
    let mut command = Command::new(binary);
    command.args(["--watch", &watched.to_string(), "--watch-name", name]);
    #[cfg(any(feature = "kindle", feature = "kobo"))]
    if super::firewall::needed() {
        command.args(["--firewall", super::wifi::interface()]);
    }
    command.arg(label).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log);
    spawn_responder(&mut command, PIDFILE_GRACE, |child_pid| {
        verso_mdns::running_pid() == Some(child_pid) && watches(child_pid, watched)
    });
}

fn spawn_responder(command: &mut Command, grace: Duration, acknowledged: impl Fn(i32) -> bool) -> bool {
    // A direct child gives this owner an exact identity until startup is
    // acknowledged. A detached double-fork loses that identity on timeout.
    // SAFETY: setsid is async-signal-safe; no allocation in pre_exec.
    unsafe {
        command.pre_exec(|| if libc::setsid() < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
    match command.spawn() {
        Ok(mut child) => {
            let child_pid = child.id() as i32;
            let started = wait_until(grace, || acknowledged(child_pid));
            if !started {
                // Only this exact child is killed/reaped; a concurrent external
                // responder that won the flock is never claimed or signalled.
                let _ = child.kill();
                let _ = child.wait();
                log::warn!("mDNS: responder startup not acknowledged");
                return false;
            }
            let owned = std::sync::Arc::new(std::sync::Mutex::new(Some(child)));
            let reaper = owned.clone();
            if std::thread::Builder::new()
                .name("mdns-reap".into())
                .spawn(move || {
                    if let Some(mut child) = reaper.lock_unpoisoned().take() {
                        let _ = child.wait();
                    }
                })
                .is_err()
            {
                if let Some(mut child) = owned.lock_unpoisoned().take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                log::warn!("mDNS: couldn't start child reaper");
                return false;
            }
            log::info!("mDNS: advertising the device name");
            true
        }
        Err(e) => {
            log::warn!("mDNS: couldn't start the responder: {e}");
            false
        }
    }
}

/// Opens the log for appending, so a respawn doesn't erase why the last
/// run stopped; starts over once it grows past a few KiB.
fn open_log() -> Option<File> {
    const MAX: u64 = 16 * 1024;
    let mut options = OpenOptions::new();
    options.create(true);
    if std::fs::metadata(LOG).is_ok_and(|m| m.len() > MAX) {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    options.open(LOG).ok()
}

/// Whether the responder `pid` was started to watch the process `watched`
/// (its `--watch` argument), so Verso only claims and stops its own.
fn watches(pid: i32, watched: i32) -> bool {
    let Ok(cmdline) = std::fs::read(format!("/proc/{pid}/cmdline")) else { return false };
    let watched = watched.to_string();
    let mut args = cmdline.split(|b| *b == 0);
    args.any(|a| a == b"--watch") && args.next().is_some_and(|a| a == watched.as_bytes())
}

/// For Wi-Fi transfer: starts a responder that lasts as long as Verso,
/// unless one runs already (the SSH server's). The PID of the one it
/// started, once it's running; `None` if another spawner's responder won
/// the pidfile instead.
pub fn start_for_verso(label: &str) -> Option<i32> {
    let _owner = LIFECYCLE.lock_unpoisoned();
    if let Some(pid) = verso_mdns::running_pid()
        && watched_process(pid).is_some_and(alive)
        && !runs_replaced(pid, &binary().to_string_lossy())
    {
        return None;
    }
    ensure_owned(label, std::process::id() as i32, verso_update::identity::PREFIX);
    if !wait_until(PIDFILE_GRACE, || verso_mdns::running_pid().is_some()) {
        log::warn!("mDNS: the responder didn't start; is /tmp full? (see {LOG})");
        return None;
    }
    verso_mdns::running_pid().filter(|&pid| watches(pid, std::process::id() as i32))
}

/// Whether the responder `start_for_verso` started is still running.
pub fn running(pid: i32) -> bool {
    verso_mdns::running_pid() == Some(pid) && watches(pid, std::process::id() as i32)
}

/// Stops the responder `start_for_verso` started, if it still runs.
pub fn stop(pid: i32) {
    let _owner = LIFECYCLE.lock_unpoisoned();
    if running(pid) {
        terminate(pid);
    }
}

/// The name the responder won, without `.local`, once it has one.
pub fn hostname() -> Option<String> {
    verso_mdns::won_label()
}

/// After the SSH server stops, waits for the responder to follow (it
/// notices at once), so its goodbye goes out before Wi-Fi turns off.
pub fn wait_stopped() -> bool {
    let _owner = LIFECYCLE.lock_unpoisoned();
    let Some(pid) = verso_mdns::running_pid() else { return true };
    // A live Transfer responder belongs to the app, not the stopped SSH server.
    if watches(pid, std::process::id() as i32) {
        return true;
    }
    terminate(pid)
}

fn watched_process(pid: i32) -> Option<i32> {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let mut args = cmdline.split(|b| *b == 0);
    args.find(|a| *a == b"--watch")?;
    std::str::from_utf8(args.next()?).ok()?.parse().ok().filter(|p| *p > 1)
}

/// Waits up to `limit` for the responder to win a name, so Settings can
/// show it right after starting SSH. Stops early if the responder exits.
pub fn wait_for_name(limit: Duration) {
    let start = Instant::now();
    // A freshly spawned responder writes its pidfile only after it has
    // started, so until then "no pidfile" doesn't mean it has exited.
    if !wait_until(PIDFILE_GRACE.min(limit), || verso_mdns::running_pid().is_some()) {
        return;
    }
    let rest = limit.saturating_sub(start.elapsed());
    wait_until(rest, || hostname().is_some() || verso_mdns::running_pid().is_none());
}

/// How long a just-started responder gets to write its pidfile.
const PIDFILE_GRACE: Duration = Duration::from_millis(500);

fn terminate(pid: i32) -> bool {
    // SAFETY: plain kill(2) on a PID just checked to be the responder.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let stopped = wait_until(Duration::from_secs(2), || !alive(pid));
    if !stopped {
        log::warn!("mDNS: the responder didn't stop");
    }
    stopped
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unacknowledged_child_is_reaped_before_a_new_owner_starts() {
        let mut command = Command::new("sleep");
        command.arg("60");
        let pid = std::cell::Cell::new(0);
        assert!(!spawn_responder(&mut command, Duration::from_millis(20), |child| {
            pid.set(child);
            false
        }));
        // waitpid(ECHILD) proves completion/reaping for this disposable child.
        let mut status = 0;
        // SAFETY: exact child PID just returned to the injected acknowledgement.
        assert_eq!(unsafe { libc::waitpid(pid.get(), &mut status, libc::WNOHANG) }, -1);
        assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ECHILD));
        let mut next = Command::new("true");
        assert!(spawn_responder(&mut next, Duration::from_millis(20), |_| true));
    }
}

/// Run only through scripts/verify-i51-mdns-linux.sh: private PID, mount and
/// network namespaces, disposable /tmp and /mnt. Never a host service root.
#[cfg(all(test, target_os = "linux"))]
mod linux_integration {
    use super::*;
    use std::os::fd::AsRawFd;

    struct Sleeper(std::process::Child);
    impl Sleeper {
        fn new() -> Self {
            Self(Command::new("sleep").arg("60").spawn().unwrap())
        }
        fn pid(&self) -> i32 {
            self.0.id() as i32
        }
    }
    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn responder() -> i32 {
        verso_mdns::running_pid().expect("exact responder acknowledged")
    }
    fn gone(pid: i32) {
        assert!(wait_until(Duration::from_secs(3), || !alive(pid)), "exact child gone/reaped");
        let mut status = 0;
        // SAFETY: already reaped child; no other process is signalled.
        assert_eq!(unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) }, -1);
        assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ECHILD));
    }
    #[test]
    #[ignore = "requires isolated Linux namespaces; use verify-i51-mdns-linux.sh"]
    fn isolated_responder_ownership_and_cleanup() {
        assert_eq!(std::fs::read_to_string("/tmp/verso-redesign/.i51c-isolated").unwrap(), "private namespaces\n");
        assert_eq!(binary(), PathBuf::from("/mnt/us/verso-redesign/bin/vrd-mdns"));
        let first = Sleeper::new();
        let next = Sleeper::new();
        // C: stale SSH watcher is replaced with the current listener identity.
        ensure(verso_mdns::DEFAULT_LABEL, first.pid(), "sleep");
        let old = responder();
        ensure(verso_mdns::DEFAULT_LABEL, next.pid(), "sleep");
        let ssh = responder();
        assert_ne!(old, ssh);
        assert!(watches(ssh, next.pid()));
        gone(old);
        assert!(wait_stopped());
        gone(ssh);
        // D/E/G: app -> SSH; Transfer borrows and cannot stop SSH discovery.
        let app = start_for_verso(verso_mdns::DEFAULT_LABEL).unwrap();
        ensure(verso_mdns::DEFAULT_LABEL, next.pid(), "sleep");
        let ssh = responder();
        assert_ne!(app, ssh);
        gone(app);
        assert_eq!(start_for_verso(verso_mdns::DEFAULT_LABEL), None);
        stop(app);
        stop(ssh);
        assert_eq!(responder(), ssh);
        // F: SSH Stop then Transfer reacquires, without claiming continuity.
        assert!(wait_stopped());
        gone(ssh);
        let app = start_for_verso(verso_mdns::DEFAULT_LABEL).unwrap();
        assert!(wait_stopped(), "SSH Stop excludes live app watcher");
        assert_eq!(responder(), app);
        stop(app);
        gone(app);
        // H: stopped responder cannot acknowledge SIGTERM; replacement blocked.
        ensure(verso_mdns::DEFAULT_LABEL, next.pid(), "sleep");
        let blocked = responder();
        // SAFETY: exact disposable responder, inside private PID namespace.
        assert_eq!(unsafe { libc::kill(blocked, libc::SIGSTOP) }, 0);
        ensure(verso_mdns::DEFAULT_LABEL, first.pid(), "sleep");
        assert_eq!(responder(), blocked);
        assert!(!wait_stopped());
        assert_eq!(unsafe { libc::kill(blocked, libc::SIGCONT) }, 0);
        gone(blocked);
        // I: stale pidfile; occupied flock; unconfirmed exact child cleanup.
        std::fs::write(verso_mdns::PID_FILE, "99999999").unwrap();
        ensure(verso_mdns::DEFAULT_LABEL, first.pid(), "sleep");
        let fresh = responder();
        assert!(wait_stopped());
        gone(fresh);
        let occupied = OpenOptions::new().read(true).write(true).open(verso_mdns::PID_FILE).unwrap();
        assert_eq!(unsafe { libc::flock(occupied.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        ensure(verso_mdns::DEFAULT_LABEL, first.pid(), "sleep");
        assert_eq!(verso_mdns::running_pid(), None);
        drop(occupied);
        // J: a new acknowledged exact child starts after cleanup.
        ensure(verso_mdns::DEFAULT_LABEL, next.pid(), "sleep");
        let last = responder();
        assert!(wait_stopped());
        gone(last);
    }
}

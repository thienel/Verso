//! SSH server switch (Settings → Wi-Fi & transfer, and the top drawer).
//!
//! Verso ships its own server: upstream Dropbear, plus OpenSSH's sftp-server
//! for scp and sftp. scripts/build-ssh.sh builds them (with each platform's
//! paths) and they install in verso-redesign/bin (`.adds/verso-redesign/bin` on a Kobo). Keys
//! live in verso-redesign/ssh. A Kobo has no /dev/pts mounted, which sessions need
//! for a terminal, so starting the server mounts one there. It uses
//! port 2222 with a private pidfile and key/runtime folders. An occupied
//! endpoint is refused; another reader's server is never adopted or stopped.
//! No credentials are imported automatically. The server keeps running after
//! Kindle exit, with the fork's distinct mDNS identity.

use anyhow::Result;

/// A replacement listener cannot start until its previous discovery owner stops.
#[cfg(any(feature = "kindle", feature = "kobo", test))]
fn start_after_discovery(stopped: bool, start: impl FnOnce() -> Result<()>) -> Result<()> {
    anyhow::ensure!(stopped, "mDNS responder did not stop");
    start()
}

pub const PORT: u16 = 2222;

/// The reason a running server holds Wi-Fi (`wifi::Keeper::keep`).
pub const SSH_HOLD: &str = "the SSH server";

/// What the Settings row shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub running: bool,
    /// False if private PID/process ownership cannot be established. Unknown is
    /// never a confirmed stopped server or permission to start another one.
    pub known: bool,
    /// Why the server can't be started, if it can't.
    pub unavailable: Option<&'static str>,
    /// This device's address on the local network, if it has one.
    pub address: Option<String>,
    /// The name it's advertised as, without `.local` (e.g. `verso`, or
    /// `verso-2` if another device had the name), once the responder has it.
    pub hostname: Option<String>,
}

pub fn status() -> Status {
    imp::status()
}

/// Whether the fork-owned server is known running. A private pidfile read.
pub fn running() -> bool {
    imp::running()
}

/// Starts the server and advertises it as `<hostname>.local`. Takes up to
/// ~2 s while the name is claimed.
pub fn start(hostname: &str) -> Result<()> {
    imp::start(hostname)
}

/// Stops the server and its name. Quick, but can take up to ~2 s.
pub fn stop() -> Result<()> {
    imp::stop()
}

/// Advertises a server that's already running (left on when Verso last
/// exited) under `hostname`, unless that's already
/// happening. Our server left on an older binary (after an update or a
/// deploy) is restarted on the new one, in the background. Call at startup.
pub fn advertise(hostname: &str) {
    imp::advertise(hostname)
}

/// Copies `src` to `dst` through `atomic_bytes` so a power cut cannot leave
/// a torn destination file.
#[cfg(test)]
fn copy_atomic(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    let bytes = std::fs::read(src)?;
    crate::store::atomic_bytes(dst, &bytes)
}

/// Takes over KOReader's keys on the first start, writing via `atomic_bytes`
/// so a power cut cannot leave a torn key file that later starts never replace.
#[cfg(test)]
fn import_koreader_keys(keys: &std::path::Path, host_key: &std::path::Path, koreader: &std::path::Path) -> Result<()> {
    use anyhow::Context;

    if !keys.exists() {
        copy_atomic(&koreader.join("authorized_keys"), keys).context("copying KOReader's SSH keys")?;
        log::info!("SSH: copied KOReader's authorized_keys to {}", keys.display());
    }
    let koreader_host_key = koreader.join("dropbear_ed25519_host_key");
    if !host_key.exists() && koreader_host_key.exists() {
        copy_atomic(&koreader_host_key, host_key).context("copying KOReader's host key")?;
        log::info!("SSH: copied KOReader's host key");
    }
    Ok(())
}

/// The address other devices on the network reach us at: Wi-Fi's, also on
/// a network without a gateway. None when there is no network (e.g. Wi-Fi off).
#[cfg(any(feature = "kindle", feature = "kobo"))]
fn local_address() -> Option<String> {
    super::wifi::address().map(|ip| ip.to_string())
}

/// State and start-time identity from Linux procfs; comm may contain spaces or
/// parentheses, so fields begin after the final closing parenthesis.
#[cfg(any(feature = "kindle", feature = "kobo", test))]
fn process_state(stat: &str) -> Result<(char, u64)> {
    let (_, fields) = stat.rsplit_once(')').ok_or_else(|| anyhow::anyhow!("Invalid SSH process identity"))?;
    let mut fields = fields.split_ascii_whitespace();
    let state = fields
        .next()
        .and_then(|field| field.chars().next())
        .ok_or_else(|| anyhow::anyhow!("Invalid SSH process state"))?;
    let started = fields.nth(18).ok_or_else(|| anyhow::anyhow!("Missing SSH process start time"))?.parse()?;
    Ok((state, started))
}

#[cfg(any(feature = "kindle", feature = "kobo"))]
mod imp {
    use super::super::process::{alive, runs_replaced, spawn_detached, wait_until};
    use super::super::{firewall, mdns};
    use super::{PORT, Status, local_address, process_state, start_after_discovery};
    use crate::lock::MutexExt;
    use anyhow::{Context, Result, bail};
    use std::fs;
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::Duration;

    /// The Settings row's reasons, with Verso's folder as people see it
    /// over USB.
    #[cfg(feature = "kindle")]
    const NOT_INSTALLED: &str = "Not installed (verso-redesign/bin/vrd-dropbear is missing)";
    #[cfg(feature = "kindle")]
    const NO_KEYS: &str = "No SSH keys: add one to verso-redesign/ssh/authorized_keys";
    #[cfg(feature = "kobo")]
    const NOT_INSTALLED: &str = "Not installed (.adds/verso-redesign/bin/vrd-dropbear is missing)";
    #[cfg(feature = "kobo")]
    const NO_KEYS: &str = "No SSH keys: add one to .adds/verso-redesign/ssh/authorized_keys";

    fn app() -> &'static Path {
        super::super::storage::paths().app()
    }
    fn binary() -> PathBuf {
        app().join("bin/vrd-dropbear")
    }
    fn ssh_dir() -> PathBuf {
        app().join("ssh")
    }
    /// The keys allowed to log in. Edited over USB.
    fn keys() -> PathBuf {
        ssh_dir().join("authorized_keys")
    }
    /// Must match ED25519_PRIV_FILENAME in scripts/ssh/localoptions.h
    /// (build-ssh.sh puts each platform's folder there).
    fn host_key() -> PathBuf {
        ssh_dir().join("dropbear_ed25519_host_key")
    }
    /// dropbear only reads authorized_keys from a folder that nobody else can
    /// write to, and with an absolute path it checks every folder up to `/`.
    /// Everything on the user storage (and /tmp itself) is writable by all, so the
    /// server runs in this private folder with a copy of the keys, and is
    /// pointed at them with a relative path (`-D .`): then only this folder
    /// is checked.
    const RUN_DIR: &str = "/tmp/verso-redesign/ssh";
    /// The fork's private pidfile; never KOReader's or stock Verso's.
    const PIDFILE: &str = "/tmp/verso-redesign/ssh/dropbear.pid";

    /// `restart` is between the old server and the new one. It still counts as
    /// running: a probe in that gap would drop the server's Wi-Fi hold, and
    /// nothing would take it again.
    static RESTARTING: AtomicBool = AtomicBool::new(false);
    // Serializes all native ownership changes, including startup advertisement's
    // background restart. Stop invalidates queued restarts before waiting here.
    static LIFECYCLE: Mutex<()> = Mutex::new(());
    static RESTART_EPOCH: AtomicU64 = AtomicU64::new(0);

    pub fn running() -> bool {
        RESTARTING.load(Ordering::SeqCst) || running_pid().is_some()
    }

    pub fn status() -> Status {
        let state = owned_state();
        let running = RESTARTING.load(Ordering::SeqCst) || state.as_ref().copied().unwrap_or(false);
        Status {
            running,
            known: state.is_ok(),
            unavailable: if state.is_err() { Some("SSH process ownership unknown") } else { unavailable() },
            address: local_address(),
            hostname: if running { mdns::hostname() } else { None },
        }
    }

    pub fn advertise(hostname: &str) {
        let _owner = LIFECYCLE.lock_unpoisoned();
        advertise_owned(hostname);
    }

    fn advertise_owned(hostname: &str) {
        let Some(pid) = running_pid() else { return };
        if !runs_replaced(pid, &binary().to_string_lossy()) {
            mdns::ensure(hostname, pid, "vrd-dropbear");
            return;
        }
        // Takes a few seconds (the name is claimed again); not on the UI thread.
        let hostname = hostname.to_owned();
        // Before the thread: the caller reads `running` right after this.
        if RESTARTING.swap(true, Ordering::SeqCst) {
            return;
        }
        let epoch = RESTART_EPOCH.load(Ordering::SeqCst);
        let spawned = std::thread::Builder::new().name("ssh-restart".into()).spawn(move || {
            let _owner = LIFECYCLE.lock_unpoisoned();
            if RESTART_EPOCH.load(Ordering::SeqCst) == epoch
                && running_pid() == Some(pid)
                && let Err(e) = restart(pid, &hostname)
            {
                log::warn!("SSH: restarting the server on its new binary: {e:#}");
            }
            if RESTART_EPOCH.load(Ordering::SeqCst) == epoch {
                RESTARTING.store(false, Ordering::SeqCst);
            }
        });
        if let Err(e) = spawned {
            RESTARTING.store(false, Ordering::SeqCst);
            log::warn!("SSH: starting the restart thread: {e}");
        }
    }

    /// Restarts the listening server `pid` on the current binary. Open
    /// sessions are its children and keep running on the old one until
    /// they end. The responder follows the old server out and starts
    /// again with the new one.
    fn restart(pid: i32, hostname: &str) -> Result<()> {
        log::info!("SSH: restarting the server to run the updated binary");
        // SAFETY: plain kill(2) on a PID just checked to be dropbear.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        if !wait_until(Duration::from_secs(2), || !alive(pid)) {
            bail!("the old server didn't stop");
        }
        let _ = fs::remove_file(PIDFILE);
        start_owned(hostname)
    }

    fn unavailable() -> Option<&'static str> {
        if !binary().exists() {
            Some(NOT_INSTALLED)
        } else if keys_source().is_none() {
            Some(NO_KEYS)
        } else {
            None
        }
    }

    /// Only the fork's explicitly provisioned keys file.
    fn keys_source() -> Option<PathBuf> {
        let non_empty = |path: &Path| fs::metadata(path).is_ok_and(|m| m.len() > 0);
        let keys = keys();
        if keys.exists() { non_empty(&keys).then_some(keys) } else { None }
    }

    /// The server's PID only when both comm and executable prove fork ownership.
    fn running_pid() -> Option<i32> {
        let pid: i32 = fs::read_to_string(PIDFILE).ok()?.trim().parse().ok()?;
        owned_pid(pid).then_some(pid)
    }

    fn owned_state() -> Result<bool> {
        let raw = match fs::read_to_string(PIDFILE) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error).context("Could not read SSH PID ownership"),
        };
        let pid: i32 = raw.trim().parse().context("Could not establish SSH PID ownership")?;
        anyhow::ensure!(pid > 1, "Invalid SSH PID ownership");
        if !alive(pid) {
            return Ok(false);
        }
        anyhow::ensure!(owned_pid(pid), "Could not establish SSH process ownership");
        Ok(true)
    }

    fn owned_pid(pid: i32) -> bool {
        let Ok(comm) = fs::read_to_string(format!("/proc/{pid}/comm")) else { return false };
        let Ok(exe) = fs::read_link(format!("/proc/{pid}/exe")) else { return false };
        let ours = exe == binary() || runs_replaced(pid, &binary().to_string_lossy());
        pid > 1 && comm.trim() == "vrd-dropbear" && ours
    }

    pub fn start(hostname: &str) -> Result<()> {
        let _owner = LIFECYCLE.lock_unpoisoned();
        start_owned(hostname)
    }

    fn start_owned(hostname: &str) -> Result<()> {
        owned_state()?;
        if running_pid().is_some() {
            advertise_owned(hostname);
            return Ok(());
        }
        if let Some(reason) = unavailable() {
            bail!("{reason}");
        }
        // Both explicit Start and binary replacement must settle the old
        // discovery owner. A live Transfer app watcher is excluded by mDNS.
        start_after_discovery(mdns::wait_stopped(), || spawn_listener(hostname))
    }

    fn spawn_listener(hostname: &str) -> Result<()> {
        // Refuse occupied endpoints before touching keys or shared firewall state.
        let available = std::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, PORT))
            .context("SSH port is occupied; stop its owner before starting fork SSH")?;
        drop(available);
        prepare_keys()?;
        #[cfg(feature = "kobo")]
        mount_devpts();
        firewall::set(PORT, true);
        // -F: stay in the foreground, which keeps RUN_DIR as the working
        // folder for `-D .` (the spawn below detaches it instead). -R: create
        // a missing host key. -s: no password logins. Without -E it logs to
        // the system log, so it never holds Verso's log file open.
        let mut command = Command::new(binary());
        command
            .args(["-F", "-R", "-s", "-p", &PORT.to_string(), "-P", PIDFILE, "-D", "."])
            .current_dir(RUN_DIR)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let ok = match spawn_detached(&mut command) {
            Ok(ok) => ok,
            Err(e) => {
                firewall::set(PORT, false);
                return Err(e).context("starting dropbear");
            }
        };
        // The server writes the pidfile once it's listening.
        if ok && wait_until(Duration::from_secs(2), || running_pid().is_some()) {
            log::info!("SSH server started on port {PORT}");
            if let Some(pid) = running_pid() {
                mdns::ensure(hostname, pid, "vrd-dropbear");
                // Claiming the name takes about a second; without a network
                // there's nothing to wait for.
                if local_address().is_some() {
                    mdns::wait_for_name(Duration::from_secs(2));
                }
            }
            return Ok(());
        }
        firewall::set(PORT, false);
        bail!("dropbear didn't start")
    }

    /// Copies only the fork's explicitly provisioned keys into the private
    /// runtime folder where Dropbear accepts them (see RUN_DIR).
    fn prepare_keys() -> Result<()> {
        for path in [ssh_dir(), keys(), host_key(), PathBuf::from(RUN_DIR)] {
            anyhow::ensure!(verso_update::identity::writable(&path), "unsafe SSH path: {}", path.display());
        }
        fs::create_dir_all(ssh_dir()).context("creating verso-redesign/ssh")?;
        let (keys, host_key) = (keys(), host_key());
        let _ = host_key; // Never import another reader's credentials implicitly.
        let _ = fs::remove_dir_all(RUN_DIR);
        fs::DirBuilder::new().recursive(true).mode(0o700).create(RUN_DIR).context("creating the SSH run folder")?;
        let run_keys = Path::new(RUN_DIR).join("authorized_keys");
        fs::copy(&keys, &run_keys).context("copying SSH keys")?;
        let keys = run_keys;
        fs::set_permissions(&keys, fs::Permissions::from_mode(0o600))?;
        Ok(())
    }

    /// Mounts a devpts at /dev/pts unless one is there, as KOReader's SSH
    /// plugin does: without it a session gets no terminal.
    #[cfg(feature = "kobo")]
    fn mount_devpts() {
        let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
        if super::super::kobo_wifi::devpts_mounted(&mounts) {
            return;
        }
        let _ = fs::create_dir_all("/dev/pts");
        let mounted = Command::new("mount")
            .args(["-t", "devpts", "devpts", "/dev/pts"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match mounted {
            Ok(s) if s.success() => log::info!("SSH: mounted devpts at /dev/pts"),
            Ok(s) => log::warn!("SSH: mounting devpts at /dev/pts: {s}; sessions get no terminal"),
            Err(e) => log::warn!("SSH: mounting devpts at /dev/pts: {e}; sessions get no terminal"),
        }
    }

    /// Freeze only our proven listener while collecting its session children.
    /// This closes the accept/fork race between enumeration and termination.
    /// Every error resumes a surviving listener; no partial stop fabricates success.
    fn stop_listener_and_sessions(pid: i32) -> Result<()> {
        let listener = Process::read(pid).context("reading SSH listener identity")?;
        listener.signal(libc::SIGSTOP)?;
        let stopped = wait_until(Duration::from_secs(2), || listener.quiescent() || listener.stopped());
        let result = (|| {
            anyhow::ensure!(stopped, "SSH listener did not pause for shutdown");
            let children = if listener.quiescent() {
                Vec::new()
            } else {
                let children = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))
                    .context("reading SSH session ownership")?;
                let mut sessions = Vec::new();
                for child in children.split_ascii_whitespace() {
                    let child: i32 = child.parse().context("reading SSH session PID")?;
                    match Process::read(child) {
                        Ok(process) => {
                            if process.quiescent() {
                                continue;
                            }
                            anyhow::ensure!(owned_pid(child), "Could not establish SSH session ownership");
                            sessions.push(process);
                        }
                        Err(_) if !alive(child) => {}
                        Err(error) => return Err(error).context("reading SSH session identity"),
                    }
                }
                sessions
            };
            for session in &children {
                session.signal(libc::SIGTERM)?;
            }
            // A paused listener cannot reap children, so zombies are correctly
            // acknowledged as quiescent (they cannot dispatch network work).
            anyhow::ensure!(
                wait_until(Duration::from_secs(2), || children.iter().all(Process::quiescent)),
                "SSH sessions did not stop"
            );
            listener.signal(libc::SIGTERM)?;
            listener.signal(libc::SIGCONT)?;
            anyhow::ensure!(wait_until(Duration::from_secs(2), || listener.quiescent()), "dropbear didn't stop");
            Ok(())
        })();
        if !listener.quiescent() {
            let _ = listener.signal(libc::SIGCONT);
        }
        result
    }

    /// Linux start time fences PID reuse. The ownership check also requires the
    /// fork's exact current/deleted/previous executable and short process name.
    struct Process {
        pid: i32,
        started: u64,
    }

    impl Process {
        fn read(pid: i32) -> Result<Self> {
            let (_, started) = process_state(&fs::read_to_string(format!("/proc/{pid}/stat"))?)?;
            Ok(Self { pid, started })
        }

        fn state(&self) -> Option<char> {
            let stat = fs::read_to_string(format!("/proc/{}/stat", self.pid)).ok()?;
            let (state, started) = process_state(&stat).ok()?;
            (started == self.started).then_some(state)
        }

        fn quiescent(&self) -> bool {
            matches!(self.state(), Some('Z' | 'X')) || !alive(self.pid)
        }

        fn stopped(&self) -> bool {
            matches!(self.state(), Some('T' | 't'))
        }

        fn signal(&self, signal: i32) -> Result<()> {
            if self.quiescent() {
                return Ok(());
            }
            anyhow::ensure!(self.state().is_some() && owned_pid(self.pid), "SSH process ownership changed");
            // SAFETY: only the private listener/session whose executable and
            // start time were checked above is signalled. Linux pidfd validation
            // remains a physical gate for the check-to-signal race.
            let result = unsafe { libc::kill(self.pid, signal) };
            if result != 0 && !self.quiescent() {
                return Err(std::io::Error::last_os_error()).context("signalling owned SSH process");
            }
            Ok(())
        }
    }

    pub fn stop() -> Result<()> {
        RESTART_EPOCH.fetch_add(1, Ordering::SeqCst);
        let _owner = LIFECYCLE.lock_unpoisoned();
        // A queued restart is fenced; a running restart has completed before
        // this lock was acquired. It can no longer start after our acknowledgement.
        RESTARTING.store(false, Ordering::SeqCst);
        let Some(pid) = running_pid() else {
            match fs::read_to_string(PIDFILE) {
                Ok(raw) => {
                    let pid: i32 = raw.trim().parse().context("Could not establish SSH PID ownership")?;
                    anyhow::ensure!(pid > 1 && !alive(pid), "Could not confirm owned SSH server stopped");
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error).context("Could not read SSH PID ownership"),
            }
            let _ = fs::remove_file(PIDFILE);
            let _ = fs::remove_dir_all(RUN_DIR);
            firewall::set(PORT, false);
            anyhow::ensure!(mdns::wait_stopped(), "SSH name responder didn't stop");
            return Ok(());
        };
        stop_listener_and_sessions(pid)?;
        let _ = fs::remove_file(PIDFILE);
        let _ = fs::remove_dir_all(RUN_DIR);
        firewall::set(PORT, false);
        anyhow::ensure!(mdns::wait_stopped(), "SSH name responder didn't stop");
        log::info!("SSH server stopped");
        Ok(())
    }
}

/// The simulator pretends, so the Settings row can be tried and captured.
#[cfg(not(any(feature = "kindle", feature = "kobo")))]
mod imp {
    use super::Status;
    use anyhow::Result;
    use std::sync::atomic::{AtomicBool, Ordering};

    static RUNNING: AtomicBool = AtomicBool::new(false);

    pub fn running() -> bool {
        RUNNING.load(Ordering::Relaxed)
    }

    pub fn status() -> Status {
        let running = RUNNING.load(Ordering::Relaxed);
        let address = super::super::wifi::enabled().unwrap_or(false).then(|| "192.168.1.42".to_owned());
        let hostname = (running && address.is_some()).then(|| verso_mdns::DEFAULT_LABEL.to_owned());
        Status { running, known: true, unavailable: None, address, hostname }
    }

    pub fn start(_hostname: &str) -> Result<()> {
        RUNNING.store(true, Ordering::Relaxed);
        Ok(())
    }

    pub fn stop() -> Result<()> {
        RUNNING.store(false, Ordering::Relaxed);
        Ok(())
    }

    pub fn advertise(_hostname: &str) {}
}

#[cfg(test)]
mod tests {
    use super::import_koreader_keys;
    use std::fs;

    #[test]
    fn process_identity_uses_start_time_and_handles_parentheses_in_comm() {
        let stat = "42 (vrd-dropbear (session)) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 991 0";
        assert_eq!(super::process_state(stat).unwrap(), ('S', 991));
        assert!(super::process_state("invalid").is_err());
        assert!(super::process_state("42 (server) T 1").is_err());
    }

    #[test]
    fn import_koreader_keys_writes_atomically_and_preserves_existing() {
        let dir = tempfile::tempdir().unwrap();
        let koreader = dir.path().join("koreader");
        let verso = dir.path().join("verso-redesign");
        fs::create_dir_all(&koreader).unwrap();

        let src_keys = b"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAItest user@host\n";
        let src_host = b"\x00\x00\x00\x0bssh-ed25519\x01\x02\x03\x04";
        fs::write(koreader.join("authorized_keys"), src_keys).unwrap();
        fs::write(koreader.join("dropbear_ed25519_host_key"), src_host).unwrap();

        let dst_keys = verso.join("authorized_keys");
        let dst_host = verso.join("dropbear_ed25519_host_key");
        import_koreader_keys(&dst_keys, &dst_host, &koreader).unwrap();

        assert_eq!(fs::read(&dst_keys).unwrap(), src_keys);
        assert_eq!(fs::read(&dst_host).unwrap(), src_host);
        assert!(!verso.join("authorized_keys.tmp").exists());
        assert!(!verso.join("dropbear_ed25519_host_key.tmp").exists());

        // Existing Verso keys are never overwritten on later starts.
        fs::write(&dst_keys, b"verso-key\n").unwrap();
        fs::write(&dst_host, b"verso-host").unwrap();
        import_koreader_keys(&dst_keys, &dst_host, &koreader).unwrap();
        assert_eq!(fs::read(&dst_keys).unwrap(), b"verso-key\n");
        assert_eq!(fs::read(&dst_host).unwrap(), b"verso-host");

        // Missing KOReader host key is optional; missing authorized_keys errors without leaving a file.
        let verso2 = dir.path().join("verso2");
        fs::remove_file(koreader.join("dropbear_ed25519_host_key")).unwrap();
        let dst_keys2 = verso2.join("authorized_keys");
        let dst_host2 = verso2.join("dropbear_ed25519_host_key");
        import_koreader_keys(&dst_keys2, &dst_host2, &koreader).unwrap();
        assert_eq!(fs::read(&dst_keys2).unwrap(), src_keys);
        assert!(!dst_host2.exists());

        let verso3 = dir.path().join("verso3");
        fs::remove_file(koreader.join("authorized_keys")).unwrap();
        let dst_keys3 = verso3.join("authorized_keys");
        let dst_host3 = verso3.join("dropbear_ed25519_host_key");
        assert!(import_koreader_keys(&dst_keys3, &dst_host3, &koreader).is_err());
        assert!(!dst_keys3.exists());
        assert!(!verso3.join("authorized_keys.tmp").exists());
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;
    #[test]
    fn failed_discovery_stop_blocks_replacement_listener_until_acknowledged() {
        let starts = std::cell::Cell::new(0);
        for stopped in [false, false, true] {
            let result = start_after_discovery(stopped, || {
                starts.set(starts.get() + 1);
                Ok(())
            });
            assert_eq!(result.is_ok(), stopped);
            assert_eq!(starts.get(), u32::from(stopped));
        }
    }
}

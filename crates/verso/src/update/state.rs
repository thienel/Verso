//! The shared state behind its lock: reading the files on first use and
//! saving `state.json` in order.

use super::*;

#[derive(Default)]
pub(super) struct Saved {
    /// Highest attempted save, including failures: an older asynchronous save
    /// must never overwrite a newer choice after a failed persistence attempt.
    number: u64,
    failed: bool,
}

/// How long a passive status read waits before retrying a failed record read.
const REREAD: Duration = Duration::from_secs(30);

impl Updates {
    /// Locks the shared state, reading the files on first use. A file that
    /// can't be read (not a missing one) leaves `installed` None, read
    /// again at most every [`REREAD`]; until then nothing is saved or
    /// staged (`unread`).
    pub(super) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.lock_reading(false)
    }

    /// `lock`, trying a failed read again now: for a check or a download,
    /// which the person may have just asked for.
    pub(super) fn lock_read(&self) -> MutexGuard<'_, Inner> {
        self.lock_reading(true)
    }

    fn lock_reading(&self, now: bool) -> MutexGuard<'_, Inner> {
        let mut inner = self.inner.lock_unpoisoned();
        if inner.installed.is_none() && (now || inner.read_failed.is_none_or(|t| t.elapsed() >= REREAD)) {
            match (read_installed(&self.paths.installed()), read_state(&self.paths.state())) {
                (Ok(installed), Ok(state)) => {
                    (inner.installed, inner.state, inner.read_failed) = (Some(installed), state, None);
                }
                (installed, state) => {
                    for e in [installed.err(), state.err()].into_iter().flatten() {
                        log::warn!("update: {e}; reading it again later");
                    }
                    inner.read_failed = Some(Instant::now());
                }
            }
        }
        inner
    }

    /// Saves `inner.state` once the lock is let go, so `status` and
    /// `revision`, which the UI thread reads every frame, never wait for a
    /// sync. Saves stay in order: one that finds a newer state written skips.
    /// Nothing is saved while the files couldn't be read: the state in
    /// memory started from the default, not from `state.json`.
    pub(super) fn save(&self, inner: MutexGuard<'_, Inner>) {
        if inner.unread() {
            return;
        }
        let (state, number) = Self::numbered(inner);
        write_state(&self.written, &self.save_failed, &self.revision, &self.paths.state(), &state, number);
    }

    /// `save` on a thread of its own, for taps on the UI thread. Its number
    /// is taken here, so it still lands in order with the saves around it.
    pub(super) fn save_later(&self, inner: MutexGuard<'_, Inner>) {
        if inner.unread() {
            return;
        }
        let (state, number) = Self::numbered(inner);
        let (written, failed, revision, path, copy) =
            (self.written.clone(), self.save_failed.clone(), self.revision.clone(), self.paths.state(), state.clone());
        let thread = std::thread::Builder::new().name("verso-update-save".into());
        if let Err(e) = thread.spawn(move || write_state(&written, &failed, &revision, &path, &copy, number)) {
            log::warn!("saving the update check on its own thread: {e}");
            write_state(&self.written, &self.save_failed, &self.revision, &self.paths.state(), &state, number);
        }
    }

    /// Numbers a change of `state` and lets the lock go.
    fn numbered(mut inner: MutexGuard<'_, Inner>) -> (State, u64) {
        inner.saves += 1;
        (inner.state.clone(), inner.saves)
    }
}

/// Writes save `number` of `state.json` unless a later one is already
/// written: saves on other threads may finish first.
fn write_state(
    written: &Mutex<Saved>,
    published_failure: &AtomicBool,
    revision: &AtomicU64,
    path: &Path,
    state: &State,
    number: u64,
) {
    let mut written = written.lock_unpoisoned();
    if written.number > number || written.number == number && !written.failed {
        return;
    }
    let failed = match crate::store::atomic(path, state) {
        Ok(()) => false,
        Err(e) => {
            log::error!("saving the update check: {e:#}");
            true
        }
    };
    published_failure.store(failed, Ordering::Release);
    if written.failed != failed {
        revision.fetch_add(1, Ordering::Release);
    }
    written.number = number;
    written.failed = failed;
}

/// Missing records are a fresh installation. Present but damaged/newer records
/// remain owned by their writer: never replace them with defaults or stage from
/// an invented empty installation. Explicit retry rereads repaired records.
pub(super) fn read_installed(path: &Path) -> Result<Option<Installed>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Installed::parse(&bytes).map(Some).map_err(|e| format!("reading {}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("reading {}: {e}", path.display())),
    }
}

/// Missing state starts empty; malformed state is retained for recovery.
fn read_state(path: &Path) -> Result<State, String> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let value: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| format!("reading {}: {e}", path.display()))?;
            // This incumbent state format is unversioned. An explicit format
            // belongs to another writer; do not silently deserialize it away.
            if value.get("format").is_some() {
                return Err(format!("reading {}: unsupported record format", path.display()));
            }
            State::parse(&bytes).map_err(|e| format!("reading {}: {e}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(format!("reading {}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_newer_save_is_visible_and_an_older_completion_cannot_overwrite_it() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("blocked");
        std::fs::write(&parent, b"not a directory").unwrap();
        let path = parent.join("state.json");
        let written = Mutex::new(Saved::default());
        let revision = AtomicU64::new(0);
        let failed = AtomicBool::new(false);
        let mut state = State::default();
        state.skip(&"0.3.0".parse().unwrap());
        write_state(&written, &failed, &revision, &path, &state, 2);
        assert!(written.lock().unwrap().failed);
        assert_eq!(revision.load(Ordering::Relaxed), 1);
        std::fs::remove_file(&parent).unwrap();
        std::fs::create_dir(&parent).unwrap();
        write_state(&written, &failed, &revision, &path, &State::default(), 1);
        assert!(!path.exists(), "stale asynchronous completion was refused");
        write_state(&written, &failed, &revision, &path, &state, 2);
        assert!(!written.lock().unwrap().failed);
        assert_eq!(revision.load(Ordering::Relaxed), 2);
        assert_eq!(read_state(&path).unwrap(), state);
    }
}

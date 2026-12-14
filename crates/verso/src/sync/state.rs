//! Durable state owned exclusively by the sync worker. Keys and device identity
//! are local; each pending position, refusal, consent and result belongs to one
//! stable endpoint/account. Account changes park prior queues. Legacy records
//! remain retained without inferred ownership or consent. Invalid reads gate work.
use super::{Key, Local, Remote};
use crate::library::Stamp;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub const FILE: &str = "sync-state.json";
/// Books whose refusal is remembered; the oldest record goes first.
pub const MAX_REFUSED: usize = 50;
/// A remembered record's JSON at most: an odd server answer (up to
/// kosync's 64 KB) mustn't swell a file rewritten with every send.
pub const MAX_REFUSED_BYTES: usize = 2048;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
    /// Sent with every push; a remote record with it is ours.
    pub device_id: String,
    /// By book id.
    keys: BTreeMap<String, CachedKey>,
    /// The server's timestamp of our last push, by book id.
    pub pushed: BTreeMap<String, u64>,
    pub acknowledged: BTreeMap<String, Remote>,
    /// Positions not sent yet, by book id: the newest only.
    pub pending: BTreeMap<String, Local>,
    pub pending_keys: BTreeMap<String, Key>,
    /// Positions explicitly queued by the active Reader, separate from historical data.
    pub reading_pending: BTreeSet<String>,
    /// The server's record that stopped our last send, by book id: the
    /// newest per book, at most [`MAX_REFUSED`] books. Loaded entry by
    /// entry: one that doesn't parse (a field added by a later build) is
    /// dropped instead of failing the whole file.
    #[serde(deserialize_with = "read_refused")]
    pub refused: BTreeMap<String, Remote>,
    /// The [`super::Login::fingerprint`] that `pushed`, `refused`, and
    /// `backfilled` belong to.
    #[serde(alias = "refused_login")]
    pub login: String,
    /// Whether the first *Sync now* for `login` has queued previously opened
    /// syncable books from the library.
    pub backfilled: bool,
    pub account: String,
    /// Only an explicit account-scoped decision sets this.
    pub history_consent: bool,
    pub last_success: Option<u64>,
    pub last_result: Option<(u64, Result<(), super::SyncError>)>,
    pub auth_stopped: bool,
    pub credential: String,
    pub retry_at: Option<u64>,
    pub failures: usize,
    /// Previous accounts and unassigned legacy records; never reassigned.
    pub retained: BTreeMap<String, AccountState>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AccountState {
    pub pending: BTreeMap<String, Local>,
    pub pending_keys: BTreeMap<String, Key>,
    /// Positions explicitly queued by the active Reader, separate from historical data.
    pub reading_pending: BTreeSet<String>,
    pub pushed: BTreeMap<String, u64>,
    pub acknowledged: BTreeMap<String, Remote>,
    pub refused: BTreeMap<String, Remote>,
    pub backfilled: bool,
    pub history_consent: bool,
    pub last_success: Option<u64>,
    pub last_result: Option<(u64, Result<(), super::SyncError>)>,
    pub auth_stopped: bool,
    pub credential: String,
    pub retry_at: Option<u64>,
    pub failures: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct CachedKey {
    stamp: Stamp,
    key: Key,
}

impl State {
    pub fn path(data: &Path) -> PathBuf {
        data.join(FILE)
    }
    /// The saved state, or an empty one; with a device id either way. A
    /// file that can't be read is an error: an empty state would push under
    /// a new device id and save over the queue.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let mut state: Self = crate::store::read_checked(path)?.unwrap_or_default();
        if state.device_id.is_empty() {
            state.device_id = new_device_id();
        }
        Ok(state)
    }
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        anyhow::ensure!(!crate::store::frozen(path), "Sync storage is read-only");
        crate::store::atomic(path, self)
    }
    /// The book's cached key, whatever its stamp: a pending position was
    /// read from the file the key was computed for.
    #[cfg(test)]
    pub fn known_key(&self, id: &str) -> Option<Key> {
        self.keys.get(id).map(|c| c.key.clone())
    }
    /// Remembers the record that stopped a send of book `id`, unless a newer
    /// one is remembered or it is over [`MAX_REFUSED_BYTES`], dropping the
    /// oldest past [`MAX_REFUSED`].
    pub fn refuse(&mut self, id: &str, remote: Remote, login: &str) {
        self.for_login(login);
        if serde_json::to_vec(&remote).map_or(true, |json| json.len() > MAX_REFUSED_BYTES) {
            log::info!("sync: book {id}: the server's record is too large to remember");
            return;
        }
        if self.refused.get(id).is_some_and(|r| super::same_record(r, &remote)) {
            return;
        }
        self.refused.insert(id.to_owned(), remote);
        while self.refused.len() > MAX_REFUSED {
            let oldest = self.refused.iter().min_by_key(|(_, r)| r.timestamp).map(|(id, _)| id.clone());
            self.refused.remove(&oldest.expect("not empty"));
        }
    }
    /// Activates a stable account, parking all prior work without reassignment.
    /// Legacy login fingerprints cannot establish account ownership or consent.
    pub fn for_login(&mut self, account: &str) -> bool {
        if self.account == account {
            return false;
        }
        let previous = AccountState {
            pending: std::mem::take(&mut self.pending),
            pending_keys: std::mem::take(&mut self.pending_keys),
            reading_pending: std::mem::take(&mut self.reading_pending),
            pushed: std::mem::take(&mut self.pushed),
            acknowledged: std::mem::take(&mut self.acknowledged),
            refused: std::mem::take(&mut self.refused),
            backfilled: std::mem::take(&mut self.backfilled),
            history_consent: std::mem::take(&mut self.history_consent),
            last_success: self.last_success.take(),
            last_result: self.last_result.take(),
            auth_stopped: std::mem::take(&mut self.auth_stopped),
            credential: std::mem::take(&mut self.credential),
            retry_at: self.retry_at.take(),
            failures: std::mem::take(&mut self.failures),
        };
        let old = if self.account.is_empty() { format!("legacy:{}", self.login) } else { self.account.clone() };
        if previous != AccountState::default() {
            self.retained.insert(old, previous);
        }
        let next = self.retained.remove(account).unwrap_or_default();
        self.pending = next.pending;
        self.pending_keys = next.pending_keys;
        self.reading_pending = next.reading_pending;
        self.pushed = next.pushed;
        self.acknowledged = next.acknowledged;
        self.refused = next.refused;
        self.backfilled = next.backfilled;
        self.history_consent = next.history_consent;
        self.last_success = next.last_success;
        self.last_result = next.last_result;
        self.auth_stopped = next.auth_stopped;
        self.credential = next.credential;
        self.retry_at = next.retry_at;
        self.failures = next.failures;
        self.account = account.to_owned();
        true
    }
    /// The book's key, computed when the file's stamp isn't the cached
    /// one's (a changed file gets a new key). `compute` is
    /// `Server::book_key`.
    pub fn key(&mut self, id: &str, stamp: &Stamp, compute: impl FnOnce() -> io::Result<Key>) -> io::Result<Key> {
        if let Some(cached) = self.keys.get(id).filter(|c| c.stamp == *stamp) {
            return Ok(cached.key.clone());
        }
        let key = compute()?;
        self.keys.insert(id.to_owned(), CachedKey { stamp: stamp.clone(), key: key.clone() });
        Ok(key)
    }
}

fn read_refused<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Remote>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let Some(entries) = value.as_object() else { return Ok(BTreeMap::new()) };
    let parsed = entries.iter().filter_map(|(id, remote)| match Remote::deserialize(remote) {
        Ok(remote) => Some((id.clone(), remote)),
        Err(e) => {
            log::info!("sync: forgetting the remembered record of book {id}: {e}");
            None
        }
    });
    Ok(parsed.collect())
}

/// 32 random hex digits, as KOReader's device ids.
fn new_device_id() -> String {
    let mut bytes = [0u8; 16];
    if let Err(e) = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)) {
        // Not a secret: only needs to differ from other devices'.
        log::warn!("reading /dev/urandom: {e}");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        bytes = (now.as_nanos() ^ (u128::from(std::process::id()) << 64)).to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

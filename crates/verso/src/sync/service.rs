//! The `verso-sync` thread behind `Store::sync()`: the only owner of
//! `sync-state.json` and the only place that talks to the server. The UI
//! only sends [`Job`]s and drains [`Reply`]s; it never waits.
//!
//! - A push is queued in `pending` first (the newest position per book), then
//!   sent when a request may go out. Every send reads the server's record
//!   first and retains the push when its exact version has not been accepted;
//!   the next open offers that position without guessing reading order.
//! - Pending positions go out with the open book first, then newest first.
//!   A `PUT` the server rejects with 404 or 422 (a book BookOrbit doesn't
//!   have) skips only that book; the rest still go without backoff. Rejected
//!   and partial aggregates are distinct from complete success.
//! - A login's first *Sync now* that reaches the server backfills: it queues
//!   every opened syncable book from `library.json` and `books/<id>.json`
//!   (`Hooks::opened_books`, read once) that isn't pending or pushed yet,
//!   and sets `backfilled`. An empty library index leaves it unset.
//! - The record that stopped a send is remembered (`refused`) and offered
//!   when an open or wake doesn't reach the server (checking off, offline,
//!   back-off, battery, the 401 stop, a book it can't name), without the
//!   network. Only exact acknowledged versions are suppressed; timestamps
//!   alone do not authorize replacement. Account changes park prior work.
//! - *Sync now* first queues the open book's page on screen, which the
//!   reader hands over (`Service::set_page`) whenever a new one reaches the
//!   screen, moved since the open or not: the user asked to send it. Its
//!   send reads the server first like any other, so a record from another
//!   device that we haven't seen stops it and the check offers that.
//! - **Off** does nothing. Checking and sending are each Automatic or
//!   Manual: Manual waits for *Sync now* (pushes still queue), Automatic
//!   pulls or sends on its triggers. Automatic checking asks at an open or
//!   a wake only while that moment's toggle (`check_on_open`,
//!   `check_on_wake`) is on.
//! - Network errors back off (1, 5, 15 min, or the server's longer
//!   `Retry-After`, at most an hour)
//!   and keep `pending`; the thread retries a flush when the back-off ends.
//!   A 401 stops automatic sync until the login changes. *Sync now* tries
//!   regardless of both.
//! - Whether a request may go out, and whether to hold Wi-Fi for it, is the
//!   [`Reach`] hook's call, made from the job's [`Trigger`] and the
//!   [`WifiRule`] setting ([`reach`] on the device): in Automatic Wi-Fi mode,
//!   opening, waking and closing hold Wi-Fi and wait for a network when the
//!   rule allows it; *Sync now* always holds; everything else goes out only
//!   over Wi-Fi that's already connected. A wake's pull also sends what is
//!   pending while sending is Automatic, whether or not it checks.
//! - Sleep's send gets [`SLEEP_SEND`] in all, and its network errors don't
//!   back off: sleep is turning Wi-Fi off, and the wake's pull should go.
//! - Replies to a pull carry the reader's open generation, so the reader
//!   drops answers for a book it has since closed. *Sync now* and *Test
//!   connection* are asked through [`Service::ask`] and answered by id, so
//!   Settings and the Top Drawer each take only their own answer; they are
//!   answered whatever the settings (Off answers an error). At most [`MAX_REPLIES`]
//!   wait to be taken: older ones nobody took are dropped.
//!
//! Production uses these same consent, profile, radio and durable-state owners.
//! Defaults remain Off. Account changes park prior queues; unassigned legacy
//! records can be reviewed locally with Sync Off without transferring ownership.
//!
//! The address, username and key never go into the log.
use super::state::State;
use super::{Config, Key, Local, Login, Preset, Remote, Seen, Server, SyncError, WifiRule, fresh, may_push};
use crate::lock::MutexExt;
use crate::platform::wifi::{self, Hold, Keeper, Link};
use crate::platform::{Battery, Waker};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

/// Network errors wait this long before the next try, step by step.
const BACKOFF: [Duration; 3] = [Duration::from_secs(60), Duration::from_secs(5 * 60), Duration::from_secs(15 * 60)];
/// The longest `Retry-After` honoured: the header is the server's to set,
/// and a huge value would overflow `Instant` (an abort) or stop sync.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60 * 60);
/// How long sleep's send may take, all requests together.
pub const SLEEP_SEND: Duration = Duration::from_secs(3);
/// Replies waiting to be taken; older ones are dropped (a pull for a book
/// since closed, an answer whose page was left).
const MAX_REPLIES: usize = 8;
/// How many completed books `flush` batches before writing `sync-state.json`.
const SAVE_BATCH: usize = 10;

/// No legacy transport may bypass the approved consent/account-isolation gates.
pub const UNAVAILABLE_REASON: &str = "Progress sync worker is unavailable. Restart Verso to retry.";

/// Why a job runs. [`Reach`] decides from it whether a request may go out
/// and whether it may hold Wi-Fi on for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// A book opened.
    Open,
    /// The Kindle woke.
    Wake,
    /// A book closed.
    Close,
    /// The Kindle is going to sleep.
    Sleep,
    /// The position changed while reading.
    Reading,
    /// Wi-Fi joined a network.
    Joined,
    /// The back-off ended with positions still to send.
    Retry,
    /// *Sync now*.
    SyncNow,
}

/// The book a job is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub id: String,
    pub path: PathBuf,
    /// `BookState::sync_seen` as the reader knows it.
    pub seen: Option<Seen>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Resolve {
        id: u64,
        conflict: Box<LocalConflict>,
    },
    InspectRetained,
    /// Asks for the open book's record (checking Automatic only; otherwise,
    /// or when that fails, a remembered refusal answers); a wake's
    /// also sends what is pending while sending is Automatic. `generation`
    /// comes back with the reply. `battery`: the last reading, for
    /// whether Wi-Fi may be turned on.
    Pull {
        book: Book,
        generation: u64,
        trigger: Trigger,
        battery: Option<Battery>,
    },
    /// Queues a position read here and, while sending is Automatic, sends
    /// what is pending.
    Push {
        book: Book,
        local: Local,
        trigger: Trigger,
        battery: Option<Battery>,
    },
    /// Sends what is pending (sending Automatic only). `battery` as for
    /// [`Job::Pull`].
    Flush {
        trigger: Trigger,
        battery: Option<Battery>,
    },
    /// Queues `page`, the open book's page on screen, sends what is pending, then asks for the
    /// open book's record, in Manual too. `id` comes back with the answer.
    SyncNow {
        id: u64,
        open: Option<(Book, u64)>,
        page: Option<Local>,
    },
    /// *Test connection*: checks the address and login (Manual too).
    Check {
        id: u64,
    },
    /// Explicit historical-upload decision, bound at admission to the profile.
    History {
        id: u64,
    },
}

/// What Settings or the Top Drawer asks for; [`Service::ask`] sends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    SyncNow,
    Check,
    History,
}

/// Who asked, so a rebuilt Settings page finds its own question again
/// ([`Service::waiting`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    Settings,
    Drawer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// The server's record of the open book. `pushed` is our last push's
    /// timestamp and `ours` this device's id, for [`super::offer`].
    Pulled {
        account: String,
        cached: bool,
        generation: u64,
        id: String,
        remote: Option<Remote>,
        pushed: u64,
        ours: String,
    },
    /// *Sync now* or *Test connection* `id` finished.
    Answered { id: u64, result: Result<(), SyncError> },
}

/// How the last request ended, for Settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Unix seconds and the outcome.
    pub last: Option<(u64, Result<(), SyncError>)>,
    /// The login and server `last` was for: another's result isn't shown.
    pub last_login: Option<Login>,
    /// The login a 401 answered: automatic sync waits until it changes.
    pub stopped: Option<Login>,
}
impl Status {
    /// A 401 stopped automatic sync for `config`'s login (a changed login
    /// lifts it before any request goes out).
    pub fn stopped_for(&self, config: &Config) -> bool {
        self.stopped.as_ref() == Some(&config.login())
    }

    /// How the last request with `config`'s login and server ended.
    pub fn last_for(&self, config: &Config) -> Option<&(u64, Result<(), SyncError>)> {
        self.last.as_ref().filter(|_| self.last_login.as_ref() == Some(&config.login()))
    }
}

/// No request may go out now: a pull is skipped and a push stays pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offline;

/// Whether a request may go out for a job, and the Wi-Fi hold to keep
/// while it runs (Automatic Wi-Fi). Runs on `verso-sync` and may wait.
pub type Reach = dyn Fn(Trigger, Option<Battery>, WifiRule) -> Result<Option<Hold>, Offline> + Send;
/// Builds the server for a configuration and this device's id; each
/// request gives up after the duration (None: the adapter's own).
pub(crate) type MakeServer = dyn Fn(&Config, &str, Option<Duration>) -> Box<dyn Server> + Send;
/// A book's `sync_seen` by id.
pub(crate) type ReadSeen = dyn Fn(&str) -> Option<Seen> + Send;

/// A previously opened syncable book, for the first *Sync now* backfill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenedBook {
    pub id: String,
    pub path: PathBuf,
    pub local: Local,
}

/// What the service asks of the rest of Verso; tests replace it.
pub(crate) struct Hooks {
    /// `Settings::progress_sync` now.
    pub config: Arc<dyn Fn() -> Config + Send + Sync>,
    pub credentials: Option<crate::store::Store>,
    pub wifi: Option<Arc<Keeper>>,
    /// The server for a configuration and this device's id.
    pub server: Box<MakeServer>,
    pub reach: Box<Reach>,
    /// `BookState::sync_seen` from `books/<id>.json`, for pending pushes
    /// sent with no reader around.
    pub seen: Box<ReadSeen>,
    /// Previously opened syncable books from `library.json` and
    /// `books/<id>.json`. `None` when the library index is empty.
    pub opened_books: Box<dyn Fn() -> Option<Vec<OpenedBook>> + Send>,
}

#[derive(Clone)]
pub struct RedirectChallenge {
    pub origin: String,
    pub config: Config,
    pub authorization: crate::store::credentials::Authorization,
    pub revision: u64,
}
impl RedirectChallenge {
    pub fn current(&self, store: &crate::store::Store) -> bool {
        let (config, _, revision) = store.sync_authorized_snapshot();
        self.authorization.current()
            && revision == self.revision
            && config.account_fingerprint() == self.config.account_fingerprint()
    }
}

/// Ephemeral consent for one observed open-book conflict. Never serialized.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalConflict {
    pub book: Book,
    pub local: Local,
    pub remote: Remote,
    pub local_reference: Option<String>,
    pub remote_reference: Option<String>,
    generation: u64,
    request: u64,
    config: Config,
    authorization: Option<crate::store::credentials::Authorization>,
    wifi_generation: Option<u64>,
}
impl LocalConflict {
    pub fn comparison_message(&self) -> String {
        let remote = self.remote_reference.clone().unwrap_or_else(|| {
            self.remote
                .percent
                .map(|p| format!("{:.0}% (reported)", p * 100.0))
                .unwrap_or_else(|| "Position reference unavailable".into())
        });
        let local =
            self.local_reference.clone().unwrap_or_else(|| format!("{:.0}%", f64::from(self.local.progress) / 100.0));
        format!(
            "This device: {local}\nServer: {remote}\n\nSending this position will replace the position saved on the server. Cancel keeps local progress and pending work.\n\nAccount: {}\nDestination: {}",
            self.config.username,
            super::kosync::base(&self.config)
        )
    }
    fn matches(&self, shared: &Shared, config: &Config) -> bool {
        self.config == *config
            && self.authorization.as_ref().is_none_or(|a| a.current())
            && shared
                .open
                .as_ref()
                .is_some_and(|(b, g)| b.id == self.book.id && b.path == self.book.path && *g == self.generation)
            && shared.page.as_ref() == Some(&(self.generation, self.local.clone()))
    }
}

struct Dispatch {
    wifi_generation: Option<u64>,
    job: Job,
    config: Config,
    authorization: Option<crate::store::credentials::Authorization>,
}

enum Message {
    Job(Box<Dispatch>),
    /// Answers once every job before it has run.
    #[cfg(test)]
    Ping(mpsc::Sender<()>),
}

#[derive(Clone, Debug, Default)]
pub struct QueueSummary {
    pub pending: usize,
    pub account: String,
    pub retained_accounts: usize,
    pub legacy_records: usize,
    pub history_consent: bool,
    pub durable: bool,
}
#[derive(Default)]
struct Shared {
    conflict: Option<LocalConflict>,
    local_reference: Option<(u64, crate::document::Position, String)>,
    remote_reference: Option<(u64, String, String)>,
    replies: VecDeque<ScopedReply>,
    /// Questions sent and not answered yet.
    asked: Vec<(u64, Asker, Ask)>,
    next_id: u64,
    waker: Option<Waker>,
    status: Status,
    challenge: Option<RedirectChallenge>,
    counts: QueueSummary,
    inspections: usize,
    legacy: Vec<(String, Local)>,
    recovery: VecDeque<(String, Local)>,
    /// The book the reader has open, and its open generation, for *Sync
    /// now* from Settings or the Top Drawer.
    open: Option<(Book, u64)>,
    open_scope: Option<(Config, Option<crate::store::credentials::Authorization>)>,
    /// The open's page on screen, with that open's generation, for *Sync
    /// now*.
    page: Option<(u64, Local)>,
}

/// The handle in `Store`. Dropping it ends the thread after its job.
pub struct Service {
    config: Arc<dyn Fn() -> Config + Send + Sync>,
    credentials: Option<crate::store::Store>,
    available: bool,
    wifi: Option<Arc<Keeper>>,
    jobs: Mutex<Option<mpsc::Sender<Message>>>,
    shared: Arc<Mutex<Shared>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_unpoisoned()
}

impl Service {
    /// The service for the device. `store` is a clone without the service
    /// handles, so the thread holds no cycle back to it.
    pub fn new(store: crate::store::Store, wifi: Arc<Keeper>) -> Arc<Self> {
        let path = State::path(&store.root());
        let books = store.clone();
        let library = store.clone();
        let hooks = Hooks {
            credentials: Some(store.clone()),
            wifi: Some(wifi.clone()),
            config: Arc::new(move || store.sync_authorized_snapshot().0),
            server: Box::new(|config, device_id, total| {
                Box::new(match total {
                    Some(total) => super::kosync::Kosync::bounded(config, device_id, total),
                    None => super::kosync::Kosync::new(config, device_id),
                })
            }),
            reach: Box::new(move |trigger, battery, rule| {
                reach(&wifi, &wifi::link, wifi::CONNECT_WAIT, trigger, battery, rule)
            }),
            seen: Box::new(move |id| {
                let account = books.sync_profile().0.account_fingerprint();
                books.book(id).sync_seen.filter(|seen| seen.account == account)
            }),
            opened_books: Box::new(move || opened_books(&library)),
        };
        Arc::new(Self::with(path, hooks))
    }

    pub(crate) fn with(path: PathBuf, hooks: Hooks) -> Self {
        let config = hooks.config.clone();
        let credentials = hooks.credentials.clone();
        let wifi = hooks.wifi.clone();
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (tx, rx) = mpsc::channel();
        let thread_shared = shared.clone();
        let spawned = std::thread::Builder::new().name("verso-sync".into()).spawn(move || {
            let state = load_state(&path);
            Worker {
                path,
                loaded: state.is_some(),
                state: state.unwrap_or_default(),
                hooks,
                authorization: None,
                wifi_generation: None,
                lease: None,
                uncertain: false,
                storage_failed: false,
                manual: false,
                request_conflict: None,
                active_account: None,
                dispatched: Config::default(),
                server: None,
                deadline: None,
                backoff: Backoff::default(),
                stopped: None,
                shared: thread_shared,
            }
            .run(rx)
        });
        let jobs = match spawned {
            Ok(_) => Some(tx),
            Err(e) => {
                log::error!("starting progress sync: {e}");
                None
            }
        };
        Self { available: true, jobs: Mutex::new(jobs), shared, config, credentials, wifi }
    }

    pub fn cancellation_generation(&self) -> Option<u64> {
        self.wifi.as_ref().map(|wifi| wifi.generation())
    }

    /// Whether this owner may dispatch network work. Production remains gated.
    pub fn available(&self) -> bool {
        self.available
    }

    pub fn queue_summary(&self) -> QueueSummary {
        lock(&self.shared).counts.clone()
    }
    pub fn local_conflict(&self) -> Option<LocalConflict> {
        let (config, _) = self.snapshot();
        let shared = lock(&self.shared);
        shared
            .conflict
            .clone()
            .filter(|c| c.matches(&shared, &config) && c.wifi_generation == self.cancellation_generation())
    }
    pub fn dismiss_local_conflict(&self) {
        lock(&self.shared).conflict = None;
    }
    /// Consume a single decision. Invalidated or replayed decisions send nothing.
    pub fn resolve_local(&self, conflict: LocalConflict) -> Option<u64> {
        let (config, authorization) = self.snapshot();
        let mut shared = lock(&self.shared);
        if shared.conflict.as_ref() != Some(&conflict)
            || !conflict.matches(&shared, &config)
            || conflict.authorization != authorization
            || conflict.wifi_generation != self.cancellation_generation()
        {
            return None;
        }
        shared.conflict = None;
        shared.next_id += 1;
        let id = shared.next_id;
        shared.asked.push((id, Asker::Drawer, Ask::SyncNow));
        drop(shared);
        self.send(Job::Resolve { id, conflict: Box::new(conflict) });
        Some(id)
    }
    pub fn cancel(&self) {
        if let Some(store) = &self.credentials {
            store.cancel_sync_requests();
        }
        self.cancel_redirect();
        self.dismiss_local_conflict();
    }
    fn snapshot(&self) -> (Config, Option<crate::store::credentials::Authorization>) {
        match &self.credentials {
            Some(store) => {
                let (config, auth, _) = store.sync_authorized_snapshot();
                (config, Some(auth))
            }
            None => ((self.config)(), None),
        }
    }
    /// Copies never remove or reassign the worker's retained records.
    pub fn request_legacy_recovery(&self, id: &str) -> usize {
        if (self.config)().on {
            return 0;
        }
        let mut shared = lock(&self.shared);
        let records: Vec<_> = shared.legacy.iter().filter(|(book, _)| book == id).cloned().collect();
        let count = records.len();
        shared.recovery.extend(records);
        count
    }
    pub fn take_legacy_recovery(&self, id: &str) -> Option<Local> {
        let mut shared = lock(&self.shared);
        let index = shared.recovery.iter().position(|(book, _)| book == id)?;
        shared.recovery.remove(index).map(|(_, local)| local)
    }
    pub fn redirect_challenge(&self) -> Option<RedirectChallenge> {
        let challenge = lock(&self.shared).challenge.clone()?;
        self.credentials.as_ref().filter(|store| challenge.current(store)).map(|_| challenge)
    }
    pub fn cancel_redirect(&self) {
        lock(&self.shared).challenge = None;
    }

    /// Sends `job`; false when capability-gated or the thread isn't running.
    pub fn inspecting_retained(&self) -> bool {
        lock(&self.shared).inspections > 0
    }

    pub fn send(&self, job: Job) -> bool {
        let inspection = matches!(job, Job::InspectRetained);
        if inspection {
            lock(&self.shared).inspections += 1;
        }

        let (config, authorization) = self.snapshot();
        let sent = self.available
            && lock(&self.jobs).as_ref().is_some_and(|tx| {
                tx.send(Message::Job(Box::new(Dispatch {
                    job,
                    wifi_generation: self.wifi.as_ref().map(|wifi| wifi.generation()),
                    config,
                    authorization,
                })))
                .is_ok()
            });
        if inspection && !sent {
            let mut state = lock(&self.shared);
            state.inspections = state.inspections.saturating_sub(1);
        }
        sent
    }

    /// Reader positions retain the account/credential authorization of the
    /// presented event; a profile edit cannot recapture them as new-account work.
    pub fn send_for_reader(
        &self,
        job: Job,
        expected: &Config,
        authorization: Option<&crate::store::credentials::Authorization>,
    ) -> bool {
        let (config, current) = self.snapshot();
        if config.login() != expected.login()
            || config.on != expected.on
            || config.redirect_origins != expected.redirect_origins
            || authorization.zip(current.as_ref()).is_some_and(|(a, b)| a != b || !a.current())
            || self.credentials.is_some() && authorization.is_none()
        {
            return false;
        }
        self.available
            && lock(&self.jobs).as_ref().is_some_and(|tx| {
                tx.send(Message::Job(Box::new(Dispatch {
                    job,
                    config,
                    authorization: current,
                    wifi_generation: self.wifi.as_ref().map(|w| w.generation()),
                })))
                .is_ok()
            })
    }

    /// Called when a reply is ready to take.
    pub fn set_waker(&self, waker: Waker) {
        lock(&self.shared).waker = Some(waker);
    }

    /// The pull replies, oldest first; answers stay for [`Self::answer`].
    #[cfg(test)]
    pub fn take_pulls(&self) -> Vec<Reply> {
        self.take_reader_pulls().into_iter().map(|(reply, _, _)| reply).collect()
    }
    /// Keep the admitted tokens through Reader consumption; never recapture a
    /// fresh account/radio generation after dropping the completion envelope.
    pub(crate) fn take_reader_pulls(
        &self,
    ) -> Vec<(Reply, Option<crate::store::credentials::Authorization>, Option<u64>)> {
        let mut shared = lock(&self.shared);
        let (taken, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut shared.replies).into_iter().partition(|r| matches!(r.reply, Reply::Pulled { .. }));
        shared.replies = rest.into();
        taken
            .into_iter()
            .filter(|r| r.current(&(self.config)()))
            .map(|r| (r.reply, r.authorization, r.wifi.map(|(_, generation)| generation)))
            .collect()
    }

    /// Sends *Sync now* (with the reader's open book and its unsent page) or *Test connection*
    /// for `asker`; returns the id its answer comes back with.
    pub fn ask(&self, asker: Asker, ask: Ask) -> u64 {
        let (config, authorization) = self.snapshot();
        let (id, open, page) = {
            let mut shared = lock(&self.shared);
            if let Some(&(id, _, _)) = shared.asked.iter().find(|(_, _, pending)| *pending == ask) {
                if !shared.asked.iter().any(|(known, from, _)| *known == id && *from == asker) {
                    shared.asked.push((id, asker, ask));
                }
                return id;
            }
            shared.next_id += 1;
            let id = shared.next_id;
            shared.asked.push((id, asker, ask));
            // This explicit new action authorizes the currently presented page
            // for the same saved profile. Earlier dispatch/reply tokens stay old.
            let open = shared.open.clone().filter(|_| {
                shared.open_scope.as_ref().is_some_and(|(saved, _)| {
                    saved.login() == config.login()
                        && saved.on == config.on
                        && saved.redirect_origins == config.redirect_origins
                })
            });
            let page = match ask {
                Ask::SyncNow => shared.page.clone().filter(|(g, _)| open.as_ref().is_some_and(|(_, o)| o == g)),
                Ask::Check | Ask::History => None,
            };
            (id, open, page.map(|(_, local)| local))
        };
        let job = match ask {
            Ask::SyncNow => Job::SyncNow { id, open, page },
            Ask::Check => Job::Check { id },
            Ask::History => Job::History { id },
        };
        let sent = self.available
            && lock(&self.jobs).as_ref().is_some_and(|tx| {
                tx.send(Message::Job(Box::new(Dispatch {
                    job,
                    config: config.clone(),
                    authorization: authorization.clone(),
                    wifi_generation: self.wifi.as_ref().map(|w| w.generation()),
                })))
                .is_ok()
            });
        if !sent {
            let error = SyncError::Network(
                if self.available { "progress sync didn't start" } else { UNAVAILABLE_REASON }.into(),
            );
            answer(
                &self.shared,
                ScopedReply {
                    wifi: self.wifi.as_ref().map(|wifi| (wifi.clone(), wifi.generation())),
                    reply: Reply::Answered { id, result: Err(error) },
                    config,
                    authorization,
                },
            );
        }
        id
    }

    /// Explicit consent uses the profile/generation displayed to the user,
    /// never a fresh profile captured after the decision was opened.
    pub fn approve_history(
        &self,
        config: Config,
        authorization: Option<crate::store::credentials::Authorization>,
    ) -> u64 {
        let id = {
            let mut shared = lock(&self.shared);
            shared.next_id += 1;
            let id = shared.next_id;
            shared.asked.push((id, Asker::Settings, Ask::History));
            id
        };
        let sent = self.available
            && lock(&self.jobs).as_ref().is_some_and(|tx| {
                tx.send(Message::Job(Box::new(Dispatch {
                    job: Job::History { id },
                    config: config.clone(),
                    authorization: authorization.clone(),
                    wifi_generation: self.wifi.as_ref().map(|wifi| wifi.generation()),
                })))
                .is_ok()
            });
        if !sent {
            answer(
                &self.shared,
                ScopedReply {
                    wifi: self.wifi.as_ref().map(|wifi| (wifi.clone(), wifi.generation())),
                    reply: Reply::Answered { id, result: Err(SyncError::Network(UNAVAILABLE_REASON.into())) },
                    config,
                    authorization,
                },
            );
        }
        id
    }

    /// `asker`'s newest question still waiting for its answer, so a page
    /// rebuilt for a turn or a new font keeps waiting for it.
    pub fn waiting(&self, asker: Asker) -> Option<(u64, Ask)> {
        let shared = lock(&self.shared);
        shared.asked.iter().rev().find(|(_, from, _)| *from == asker).map(|&(id, _, ask)| (id, ask))
    }

    /// Takes question `id`'s answer: None while it is on its way. One
    /// dropped unanswered (too many waiting) answers that it was lost.
    pub fn answer(&self, id: u64) -> Option<Result<(), SyncError>> {
        let shared = lock(&self.shared);
        let found = shared
            .replies
            .iter()
            .position(|r| matches!(&r.reply, Reply::Answered { id: answered, .. } if *answered == id));
        match found.and_then(|i| shared.replies.get(i).cloned()) {
            Some(scoped) => {
                if !scoped.current(&(self.config)()) {
                    Some(Err(SyncError::Network("Profile changed; request cancelled".into())))
                } else if let Reply::Answered { result, .. } = scoped.reply {
                    Some(result)
                } else {
                    None
                }
            }
            _ if shared.asked.iter().any(|(asked, ..)| *asked == id) => None,
            _ => Some(Err(SyncError::Network("the answer was lost".into()))),
        }
    }

    /// The reader opened a book that syncs, or learned its `sync_seen`.
    #[cfg(test)]
    pub fn set_open(&self, book: Book, generation: u64) {
        let (config, authorization) = self.snapshot();
        self.set_open_for_reader(book, generation, &config, authorization.as_ref());
    }
    pub fn set_open_for_reader(
        &self,
        book: Book,
        generation: u64,
        expected: &Config,
        authorization: Option<&crate::store::credentials::Authorization>,
    ) {
        let (config, current) = self.snapshot();
        if config.login() != expected.login()
            || config.on != expected.on
            || self.credentials.is_some() && authorization != current.as_ref()
            || authorization.is_some_and(|a| !a.current())
        {
            return;
        }
        let mut shared = lock(&self.shared);
        if shared
            .open
            .as_ref()
            .is_none_or(|(prior, g)| prior.id != book.id || prior.path != book.path || *g != generation)
        {
            shared.local_reference = None;
            shared.remote_reference = None;
        }
        shared.open = Some((book, generation));
        shared.open_scope = Some((config, current));
    }

    /// The reader closed the open with `generation`.
    pub fn closed(&self, generation: u64) {
        let mut shared = lock(&self.shared);
        if shared.open.as_ref().is_some_and(|(_, open)| *open == generation) {
            shared.open = None;
            shared.open_scope = None;
            shared.local_reference = None;
            shared.remote_reference = None;
        }
        shared.page.take_if(|(open, _)| *open == generation);
    }

    /// The open with `generation` shows `page`, for *Sync now*. Only pages
    /// that reached the screen.
    pub fn set_page(&self, generation: u64, page: Local) {
        let mut shared = lock(&self.shared);
        if shared.open.as_ref().is_some_and(|(_, g)| *g == generation) {
            shared.page = Some((generation, page));
        }
    }

    /// Labels are measured/resolved by the incumbent Reader, never guessed here.
    pub fn set_local_reference(&self, generation: u64, position: crate::document::Position, label: String) {
        let mut shared = lock(&self.shared);
        if shared.open.as_ref().is_some_and(|(_, g)| *g == generation) {
            shared.local_reference = Some((generation, position, label));
        }
    }
    pub fn set_remote_reference(&self, generation: u64, remote: &Remote, label: String) {
        let mut shared = lock(&self.shared);
        if shared.open.as_ref().is_some_and(|(_, g)| *g == generation) {
            shared.remote_reference = Some((generation, remote.fingerprint(), label));
        }
    }
    /// The book the reader has open, for [`Job::SyncNow`].
    pub fn open(&self) -> Option<(Book, u64)> {
        lock(&self.shared).open.clone()
    }

    #[cfg(test)]
    pub fn take_replies(&self) -> Vec<Reply> {
        lock(&self.shared).replies.drain(..).filter(|r| r.current(&(self.config)())).map(|r| r.reply).collect()
    }

    pub fn status(&self) -> Status {
        lock(&self.shared).status.clone()
    }

    #[cfg(test)]
    pub(crate) fn set_status(&self, status: Status) {
        lock(&self.shared).status = status;
    }

    /// Waits until every job sent before has run.
    #[cfg(test)]
    pub(crate) fn wait_idle(&self) {
        let (tx, rx) = mpsc::channel();
        if let Some(jobs) = lock(&self.jobs).as_ref() {
            let _ = jobs.send(Message::Ping(tx));
        }
        rx.recv_timeout(Duration::from_secs(10)).expect("sync worker did not reach its queue barrier");
    }
}

/// Whether a job may reach the server now, and the Wi-Fi hold to keep while
/// it runs. In Automatic Wi-Fi mode, opening, waking and closing hold Wi-Fi
/// and wait up to `wait` for a network when `rule` allows it (`BatteryN`
/// holds when charging, at N% or more, or when the level is unknown); *Sync
/// now* holds it whatever the battery, as a lookup does. Otherwise Wi-Fi
/// must be connected already. Waits, so `verso-sync` only.
pub(crate) fn reach(
    keeper: &Keeper,
    link: &dyn Fn() -> anyhow::Result<Link>,
    wait: Duration,
    trigger: Trigger,
    battery: Option<Battery>,
    rule: WifiRule,
) -> Result<Option<Hold>, Offline> {
    let allowed = match rule {
        WifiRule::Never => false,
        WifiRule::Battery10 => battery.is_none_or(|b| b.charging || b.percent >= 10),
        WifiRule::Battery20 => battery.is_none_or(|b| b.charging || b.percent >= 20),
        WifiRule::Battery30 => battery.is_none_or(|b| b.charging || b.percent >= 30),
        WifiRule::Always => true,
    };
    let holds = match trigger {
        Trigger::Open | Trigger::Wake | Trigger::Close => allowed,
        Trigger::SyncNow => true,
        Trigger::Sleep | Trigger::Reading | Trigger::Joined | Trigger::Retry => false,
    };
    if holds && keeper.auto() {
        let hold = keeper.hold("progress sync");
        return match hold.wait_connected(wait) {
            Ok(()) => Ok(Some(hold)),
            Err(e) => {
                log::info!("sync: no Wi-Fi ({e:?})");
                Err(Offline)
            }
        };
    }
    match link() {
        Ok(Link::Connected) => Ok(None),
        Ok(_) => Err(Offline),
        Err(e) => {
            log::warn!("sync: reading Wi-Fi state: {e:#}");
            Err(Offline)
        }
    }
}

/// Network errors in a row and when the next try may go.
#[derive(Debug, Default)]
struct Backoff {
    failures: usize,
    until: Option<Instant>,
}
impl Backoff {
    fn blocked(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }
    /// `retry_after`: the server's wish, which may lengthen the step up to
    /// [`MAX_RETRY_AFTER`] but never shorten it (a `0` would retry in a loop).
    fn fail(&mut self, now: Instant, retry_after: Option<Duration>) {
        let step = BACKOFF[self.failures.min(BACKOFF.len() - 1)];
        self.failures += 1;
        self.until = Some(now + retry_after.map_or(step, |wish| wish.clamp(step, MAX_RETRY_AFTER.max(step))));
    }
    fn succeed(&mut self) {
        *self = Self::default();
    }
}

/// `sync-state.json`, or None (logged) when it can't be read.
fn load_state(path: &Path) -> Option<State> {
    State::load(path).map_err(|e| log::warn!("sync: {e:#}; reading it again before the next job")).ok()
}

/// An error for the log: a network error's text can name the server.
fn loggable(e: &SyncError) -> String {
    match e {
        SyncError::Network(_) => "couldn't reach the server".into(),
        SyncError::RedirectTrustRequired(_) => "redirect destination requires trust".into(),
        other => other.to_string(),
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Queues `reply` (dropping the oldest past [`MAX_REPLIES`]) and wakes the UI.
fn answer(shared: &Mutex<Shared>, scoped: ScopedReply) {
    let waker = {
        let mut shared = lock(shared);
        if let Reply::Answered { id, .. } = &scoped.reply {
            shared.asked.retain(|(asked, ..)| asked != id);
        }
        shared.replies.push_back(scoped);
        if shared.replies.len() > MAX_REPLIES {
            shared.replies.pop_front();
        }
        shared.waker.clone()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
}

/// Reads previously opened syncable books from `library.json` and
/// `books/<id>.json`. Returns `None` when the library index is empty so a
/// backfill before the first scan doesn't mark `backfilled`.
pub(crate) fn opened_books(store: &crate::store::Store) -> Option<Vec<OpenedBook>> {
    let library = store.library();
    if library.books.is_empty() {
        return None;
    }
    let saved = store.book_state_ids();
    let mut seen_ids = HashSet::new();
    let mut opened = Vec::new();
    for book in library.books {
        if !book.available || book.id.is_empty() || !super::syncable(&book.path) {
            continue;
        }
        if !seen_ids.insert(book.id.clone()) {
            continue;
        }
        if saved.as_ref().is_some_and(|ids| !ids.contains(&book.id)) {
            continue;
        }
        let state = store.book(&book.id);
        if state.position.0.is_empty() {
            continue;
        }
        opened.push(OpenedBook {
            id: book.id,
            path: book.path,
            // The percentage of the whole text, as the reader pushes it, not
            // the main-text one Home shows.
            local: Local { progress: state.raw_progress(), position: state.position, at: state.last_opened },
        });
    }
    Some(opened)
}

/// How sending one pending book ended without stopping the flush.
enum SendOutcome {
    /// Pushed, refused (remote ahead), or already absent from `pending`.
    Done,
    Protected(Remote),
    /// Server rejected `PUT` with 404 or 422 (e.g. a local-only book).
    Rejected(SyncError),
}

/// The thread's side: everything here lives on `verso-sync`.
struct Worker {
    path: PathBuf,
    wifi_generation: Option<u64>,
    lease: Option<Hold>,
    uncertain: bool,
    storage_failed: bool,
    manual: bool,
    request_conflict: Option<LocalConflict>,
    active_account: Option<String>,
    state: State,
    /// `state` came from `sync-state.json`. Until it does (the file
    /// couldn't be read), jobs wait and nothing is saved.
    loaded: bool,
    hooks: Hooks,
    authorization: Option<crate::store::credentials::Authorization>,
    dispatched: Config,
    /// Built for this login and request timeout.
    server: Option<(Login, Option<Duration>, Box<dyn Server>)>,
    /// Sleep's send: requests stop at this moment.
    deadline: Option<Instant>,
    backoff: Backoff,
    /// The login a 401 answered.
    stopped: Option<Login>,
    shared: Arc<Mutex<Shared>>,
}

impl Worker {
    fn run(mut self, rx: mpsc::Receiver<Message>) {
        loop {
            // A back-off with positions still to send retries by itself.
            let retry = self.backoff.until.filter(|_| !self.state.pending.is_empty());
            let message = match retry {
                Some(until) => match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(message) => message,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        self.backoff.until = None;
                        Message::Job(Box::new(Dispatch {
                            job: Job::Flush { trigger: Trigger::Retry, battery: None },
                            config: self.dispatched.clone(),
                            wifi_generation: self.wifi_generation,
                            authorization: self.authorization.clone(),
                        }))
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(message) => message,
                    Err(_) => break,
                },
            };
            match message {
                Message::Job(dispatch) => {
                    self.server = None;
                    self.wifi_generation = dispatch.wifi_generation;
                    self.dispatched = dispatch.config;
                    self.authorization = dispatch.authorization;
                    let inspection = matches!(dispatch.job, Job::InspectRetained);
                    self.job(dispatch.job);
                    self.lease = None;
                    let mut legacy = Vec::new();
                    if self.state.account.is_empty() {
                        legacy.extend(self.state.pending.iter().map(|(id, p)| (id.clone(), p.clone())));
                    }
                    for (account, records) in &self.state.retained {
                        if account.starts_with("legacy:") {
                            legacy.extend(records.pending.iter().map(|(id, p)| (id.clone(), p.clone())));
                        }
                    }
                    let legacy_records = legacy.len();
                    lock(&self.shared).legacy = legacy;
                    lock(&self.shared).counts = QueueSummary {
                        pending: self.state.pending.len(),
                        account: self.state.account.clone(),
                        retained_accounts: self
                            .state
                            .retained
                            .iter()
                            .filter(|(k, _)| !k.starts_with("legacy:"))
                            .map(|(_, s)| s.pending.len())
                            .sum(),
                        legacy_records,
                        history_consent: self.state.history_consent,
                        durable: self.loaded && !self.uncertain && !self.storage_failed,
                    };
                    if inspection {
                        let mut state = lock(&self.shared);
                        state.inspections = state.inspections.saturating_sub(1);
                    }
                    if let Some(waker) = lock(&self.shared).waker.clone() {
                        waker.wake();
                    }
                }
                #[cfg(test)]
                Message::Ping(done) => {
                    let _ = done.send(());
                }
            }
        }
    }

    fn job(&mut self, job: Job) {
        if matches!(job, Job::InspectRetained) {
            self.loaded();
            return;
        }
        self.manual = matches!(job, Job::SyncNow { .. } | Job::Resolve { .. });
        self.request_conflict = match &job {
            Job::Resolve { conflict, .. } => Some((**conflict).clone()),
            _ => None,
        };
        let config = self.dispatched.clone();
        if !self.profile_current(&config) {
            // Cancellation fences transmission, not the ownership of an event
            // already admitted by Reader. Sleep/radio/profile changes may race
            // this FIFO: checkpoint the presented position under its ORIGINAL
            // account, never through a newly captured login, without a socket.
            let presented = match &job {
                Job::Push { book, local, .. } => Some((book, local)),
                Job::SyncNow { open: Some((book, _)), page: Some(local), .. } => Some((book, local)),
                _ => None,
            };
            if let Some((book, local)) = presented
                && config.on
                && config.has_login()
                && self.loaded()
            {
                self.activate(&config);
                if self.queue(&config, book, local.clone()) {
                    log::debug!("sync: cancelled request retained its presented position");
                }
            }
            if let Job::Resolve { id, .. } | Job::SyncNow { id, .. } | Job::Check { id } | Job::History { id } = job {
                self.reply(Reply::Answered {
                    id,
                    result: Err(SyncError::Network("Profile changed; request cancelled".into())),
                });
            }
            return;
        }
        if !config.on && !matches!(job, Job::Check { .. }) {
            // Settings and the Top Drawer wait for these.
            if let Job::Resolve { id, .. } | Job::SyncNow { id, .. } | Job::Check { id } | Job::History { id } = job {
                self.reply(Reply::Answered { id, result: Err(SyncError::Off) });
            }
            return;
        }
        if !config.has_login() {
            if let Job::Resolve { id, .. } | Job::SyncNow { id, .. } | Job::Check { id } | Job::History { id } = job {
                self.reply(Reply::Answered { id, result: Err(SyncError::NoLogin) });
            }
            return;
        }
        if let Job::Check { id } = job {
            if !self.loaded() {
                self.reply(Reply::Answered { id, result: Err(SyncError::Storage) });
                return;
            }
            // Test may persist account-isolated auth/retry metadata. It never
            // grants history, queues positions or reassigns a parked record.
            self.activate(&config);
            if self.save().is_err() {
                self.reply(Reply::Answered { id, result: Err(SyncError::Storage) });
                return;
            }
            let result = self
                .reach(Trigger::SyncNow, None, config.wifi)
                .map_err(|_| SyncError::Network("no Wi-Fi connection".into()))
                .and_then(|()| self.check_profile(&config))
                .and_then(|()| self.server(&config).check());
            let result = self.check_profile(&config).and(result);
            if self.profile_current(&config) {
                match &result {
                    Ok(()) => {
                        self.stopped = None;
                        self.backoff.succeed();
                    }
                    Err(SyncError::Unauthorized) => self.stopped = Some(config.login()),
                    _ => {}
                }
                // Authentication metadata is durable even before the first Sync.
                // No successful Test is recorded as a completed synchronization.
                if self.state.account == config.account_fingerprint() {
                    self.state.auth_stopped = self.stopped.is_some();
                    if result.is_ok() {
                        self.state.retry_at = None;
                        self.state.failures = 0;
                    }
                    if self.save().is_err() {
                        self.reply(Reply::Answered { id, result: Err(SyncError::Storage) });
                        return;
                    }
                }
                lock(&self.shared).status.stopped = self.stopped.clone();
            }
            self.reply(Reply::Answered { id, result });
            return;
        }
        if !self.loaded() {
            // Positions stay in `books/<id>.json`: the next open or close
            // queues them again.
            if let Job::Resolve { id, .. } | Job::SyncNow { id, .. } | Job::Check { id } | Job::History { id } = job {
                self.reply(Reply::Answered { id, result: Err(SyncError::Storage) });
            }
            return;
        }
        self.activate(&config);
        // No socket or consent acknowledgement precedes the durable barrier.
        if self.save().is_err() {
            if let Job::Resolve { id, .. } | Job::SyncNow { id, .. } | Job::History { id } = job {
                self.reply(Reply::Answered { id, result: Err(SyncError::Storage) });
            }
            return;
        }
        match job {
            Job::Resolve { id, conflict } => {
                let result = (|| {
                    self.validate_conflict(&config, &conflict)?;
                    self.reach(Trigger::SyncNow, None, config.wifi)
                        .map_err(|_| SyncError::Network("no Wi-Fi connection".into()))?;
                    let key = self.state.pending_keys.get(&conflict.book.id).cloned().ok_or(SyncError::Storage)?;
                    match self.send_one(&config, &conflict.book.id, &key, None, Some(&conflict))? {
                        SendOutcome::Done => Ok(()),
                        SendOutcome::Protected(_) => Err(SyncError::ServerNewer),
                        SendOutcome::Rejected(e) => Err(e),
                    }
                })();
                self.outcome(&config, result.clone());
                self.record_result(&result);
                let result = self.save().and(result);
                self.reply(Reply::Answered { id, result });
            }
            Job::Pull { book, generation, trigger, battery } => {
                // Each moment's own toggle; Manual checking ignores them.
                let toggle = match trigger {
                    Trigger::Open => config.check_on_open,
                    Trigger::Wake => config.check_on_wake,
                    _ => true,
                };
                let checks = toggle && self.checks(&config);
                // A wake sends what is pending under the same hold, checking
                // or not: a sleep with Wi-Fi off left it waiting. Nothing
                // pending holds no Wi-Fi.
                let sends = trigger == Trigger::Wake && self.sends(&config) && !self.state.pending.is_empty();
                // Reach only for a request: a pull answered from memory
                // holds no Wi-Fi.
                let wants = (checks || sends) && !self.backoff.blocked(Instant::now());
                let Some(_hold) = wants.then(|| self.reach(trigger, battery, config.wifi).ok()).flatten() else {
                    self.remembered(&book, generation);
                    return;
                };
                let replied = match checks.then(|| self.pull(&config, &book, generation)) {
                    Some(Ok(replied)) => replied,
                    Some(Err(_)) => {
                        self.remembered(&book, generation);
                        return;
                    }
                    None => false,
                };
                if sends {
                    let _ = self.flush(&config, Some(&book), None);
                }
                // After the send, so a record that stopped this wake's own
                // send is offered now, not at the next open or wake.
                if !replied {
                    self.remembered(&book, generation);
                }
            }
            Job::Push { book, local, trigger, battery } => {
                if !self.queue(&config, &book, local) {
                    return;
                }
                if self.sends(&config) && !self.backoff.blocked(Instant::now()) {
                    let Ok(_hold) = self.reach(trigger, battery, config.wifi) else { return };
                    self.deadline = (trigger == Trigger::Sleep).then(|| Instant::now() + SLEEP_SEND);
                    let _ = self.flush(&config, Some(&book), None);
                    self.deadline = None;
                }
            }
            Job::Flush { trigger, battery } => {
                if self.state.pending.is_empty() || !self.sends(&config) || self.backoff.blocked(Instant::now()) {
                    return;
                }
                let Ok(_hold) = self.reach(trigger, battery, config.wifi) else { return };
                let open = lock(&self.shared).open.as_ref().map(|(book, _)| book.clone());
                let _ = self.flush(&config, open.as_ref(), None);
            }
            Job::SyncNow { id, open, page } => {
                lock(&self.shared).conflict = None;
                let reviewed = page.clone();
                let mut observed_conflict = None;
                // Queued first, so it waits in `pending` when offline.
                if let (Some((book, _)), Some(local)) = (&open, page)
                    && !self.queue(&config, book, local)
                {
                    self.reply(Reply::Answered { id, result: Err(SyncError::Storage) });
                    return;
                }
                let result = match self.reach(Trigger::SyncNow, None, config.wifi) {
                    Err(Offline) => Err(SyncError::Network("no Wi-Fi connection".into())),
                    Ok(_hold) => {
                        let history = self.backfill(&config);
                        if history.is_err()
                            && (history != Err(SyncError::ConsentRequired)
                                || self.state.reading_pending.is_empty() && open.is_none())
                        {
                            history
                        } else if self.state.pending.is_empty() && open.is_none() {
                            let result = self.check_profile(&config).and_then(|()| self.server(&config).check());
                            self.outcome(&config, result.clone());
                            result
                        } else {
                            let sent =
                                self.flush(&config, open.as_ref().map(|(book, _)| book), Some(&mut observed_conflict));
                            let checked = match &open {
                                Some((book, generation)) => self.pull(&config, book, *generation).map(|_| ()),
                                None => Ok(()),
                            };
                            sent.and(checked).and(history)
                        }
                    }
                };
                if self.profile_current(&config)
                    && let (Some((book, generation)), Some(local)) = (&open, reviewed)
                    && self.state.pending.get(&book.id) == Some(&local)
                    && let Some(remote) = observed_conflict
                    && self.state.refused.get(&book.id).is_some_and(|r| super::same_record(r, &remote))
                {
                    let shared = lock(&self.shared);
                    let local_reference = shared
                        .local_reference
                        .as_ref()
                        .filter(|(g, p, _)| g == generation && *p == local.position)
                        .map(|(_, _, label)| label.clone());
                    let remote_reference = shared
                        .remote_reference
                        .as_ref()
                        .filter(|(g, fp, _)| g == generation && *fp == remote.fingerprint())
                        .map(|(_, _, label)| label.clone());
                    drop(shared);
                    let conflict = LocalConflict {
                        local_reference,
                        remote_reference,
                        book: book.clone(),
                        generation: *generation,
                        local,
                        remote,
                        request: id,
                        config: config.clone(),
                        authorization: self.authorization.clone(),
                        wifi_generation: self.wifi_generation,
                    };
                    let mut shared = lock(&self.shared);
                    if conflict.matches(&shared, &config) {
                        shared.conflict = Some(conflict);
                    }
                }
                let result = if self.profile_current(&config) {
                    self.record_result(&result);
                    self.save().and(result)
                } else {
                    result
                };
                if self.profile_current(&config) {
                    lock(&self.shared).status = Status {
                        last: Some((unix_now(), result.clone())),
                        last_login: Some(config.login()),
                        stopped: self.stopped.clone(),
                    };
                }
                self.reply(Reply::Answered { id, result });
            }
            Job::History { id } => {
                let before = self.state.history_consent;
                self.state.history_consent = true;
                let result = self.save();
                if result.is_err() {
                    self.state.history_consent = before;
                }
                self.reply(Reply::Answered { id, result });
            }
            Job::Check { .. } | Job::InspectRetained => unreachable!("handled before state activation"),
        }
    }

    fn activate(&mut self, config: &Config) {
        let changed = self.state.for_login(&config.account_fingerprint());
        if changed
            || self.active_account.as_deref() != Some(self.state.account.as_str())
            || self.state.credential != config.login().fingerprint()
        {
            self.active_account = Some(self.state.account.clone());
            if self.state.credential != config.login().fingerprint() {
                self.state.auth_stopped = false;
                self.state.retry_at = None;
                self.state.failures = 0;
                self.state.credential = config.login().fingerprint();
            }
            self.backoff.failures = self.state.failures;
            self.backoff.until = self
                .state
                .retry_at
                .map(|at| Instant::now() + Duration::from_secs(at.saturating_sub(unix_now()).min(3600)));
            self.stopped = self.state.auth_stopped.then(|| config.login());
            lock(&self.shared).status = Status {
                last: self.state.last_result.clone(),
                last_login: Some(config.login()),
                stopped: self.stopped.clone(),
            };
        }
    }

    /// Whether `state` is the saved one, reading the file again if it
    /// couldn't be read before.
    fn loaded(&mut self) -> bool {
        if !self.loaded
            && let Some(state) = load_state(&self.path)
        {
            (self.state, self.loaded) = (state, true);
        }
        self.loaded
    }

    /// Checking is Automatic, and no 401 for this login.
    fn checks(&self, config: &Config) -> bool {
        config.checks_automatically() && self.stopped.as_ref() != Some(&config.login())
    }

    /// Sending is Automatic, and no 401 for this login.
    fn sends(&self, config: &Config) -> bool {
        config.sends_automatically() && self.stopped.as_ref() != Some(&config.login())
    }

    fn profile_current(&self, config: &Config) -> bool {
        let current = (self.hooks.config)();
        !self.uncertain
            && self
                .wifi_generation
                .zip(self.hooks.wifi.as_ref())
                .is_none_or(|(generation, wifi)| wifi.generation() == generation)
            && self.lease.as_ref().is_none_or(|lease| !lease.cancelled())
            && current.on == config.on
            && current.login() == config.login()
            && current.redirect_origins == config.redirect_origins
            && self.authorization.as_ref().is_none_or(|a| a.current())
    }
    fn check_profile(&self, config: &Config) -> Result<(), SyncError> {
        if self.profile_current(config) {
            Ok(())
        } else {
            Err(SyncError::Network("Profile changed; request cancelled".into()))
        }
    }

    /// The server for this login. During sleep's send, its requests give up
    /// at the deadline, so it's built again for each one.
    fn server(&mut self, config: &Config) -> &dyn Server {
        let login = config.login();
        let total = self.deadline.map(|d| d.saturating_duration_since(Instant::now()));
        if self.server.as_ref().is_none_or(|(built, bound, _)| *built != login || *bound != total) {
            let mut server = (self.hooks.server)(config, &self.state.device_id, total);
            let authorization = self.authorization.clone();
            let wifi = self.hooks.wifi.clone();
            let generation = self.wifi_generation;
            let settings = self.hooks.config.clone();
            let captured = config.clone();
            let conflict = self.request_conflict.clone();
            let shared = self.shared.clone();
            server.set_guard(Arc::new(move || {
                let current = settings();
                conflict.as_ref().is_none_or(|c| c.matches(&lock(&shared), &current))
                    && current.on == captured.on
                    && current.login() == captured.login()
                    && current.redirect_origins == captured.redirect_origins
                    && authorization.as_ref().is_none_or(|a| a.current())
                    && wifi.as_ref().zip(generation).is_none_or(|(wifi, generation)| wifi.generation() == generation)
            }));
            self.server = Some((login, total, server));
        }
        self.server.as_ref().map(|(_, _, server)| server.as_ref()).expect("just built")
    }

    /// Whether a request may start: always, except past sleep's deadline.
    fn in_time(&self) -> Result<(), SyncError> {
        match self.deadline {
            Some(deadline) if Instant::now() >= deadline => Err(SyncError::Network("out of time before sleep".into())),
            _ => Ok(()),
        }
    }

    /// The book's key, computed from the file when its stamp changed. Does not
    /// save `state`; returns `(key, computed)`.
    fn ensure_key(&mut self, config: &Config, id: &str, path: &Path) -> Option<(Key, bool)> {
        let stamp = std::fs::metadata(path).and_then(|m| {
            if !m.is_file() {
                return Err(std::io::Error::other("not a regular file"));
            }
            crate::library::worker::stamp(&m).map_err(std::io::Error::other)
        });
        let stamp = match stamp {
            Ok(stamp) => stamp,
            Err(e) => {
                log::warn!("sync: reading book {id}: {e}");
                return None;
            }
        };
        self.server(config);
        let server = &self.server.as_ref().expect("just built").2;
        let mut computed = false;
        let key = self.state.key(id, &stamp, || {
            computed = true;
            server.book_key(path)
        });
        match key {
            Ok(key) => Some((key, computed)),
            Err(e) => {
                log::warn!("sync: naming book {id}: {e}");
                None
            }
        }
    }

    /// The book's key, computed from the file when its stamp changed.
    fn key(&mut self, config: &Config, book: &Book) -> Option<Key> {
        let (key, computed) = self.ensure_key(config, &book.id, &book.path)?;
        if computed && self.save().is_err() {
            return None;
        }
        Some(key)
    }

    /// Queues previously opened syncable books once per login, on the first
    /// online *Sync now*.
    fn backfill(&mut self, config: &Config) -> Result<(), SyncError> {
        if self.state.backfilled {
            return Ok(());
        }
        let Some(books) = (self.hooks.opened_books)() else {
            return Ok(());
        };
        if books.is_empty() {
            self.state.backfilled = true;
            return self.save();
        }
        if !self.state.history_consent
            && books
                .iter()
                .any(|book| !self.state.pending.contains_key(&book.id) && !self.state.pushed.contains_key(&book.id))
        {
            return Err(SyncError::ConsentRequired);
        }
        let mut queued = 0usize;
        for book in books {
            if self.state.pending.contains_key(&book.id) || self.state.pushed.contains_key(&book.id) {
                continue;
            }
            let Some((key, _)) = self.ensure_key(config, &book.id, &book.path) else {
                continue;
            };
            self.state.pending_keys.insert(book.id.clone(), key);
            self.state.pending.insert(book.id, book.local);
            queued += 1;
        }
        self.state.backfilled = true;
        self.save()?;
        if queued > 0 {
            log::info!("sync: backfill queued {queued} books");
        }
        Ok(())
    }

    /// Adds a position to `pending`; false when the book can't be named.
    fn queue(&mut self, config: &Config, book: &Book, local: Local) -> bool {
        let Some((key, _)) = self.ensure_key(config, &book.id, &book.path) else {
            return false;
        };
        if self.state.pending.get(&book.id).is_some_and(|prior| prior.position != local.position) {
            self.state.refused.remove(&book.id);
        }
        self.state.pending_keys.insert(book.id.clone(), key);
        self.state.pending.insert(book.id.clone(), local);
        self.state.reading_pending.insert(book.id.clone());
        self.save().is_ok()
    }

    /// Sends every pending position (open book first, then newest `local.at`
    /// first, tie-broken by `id`), each after reading the server's record.
    /// Stops at the first error (except per-book `PUT` 404/422 rejections),
    /// keeping the rest pending.
    fn flush(
        &mut self,
        config: &Config,
        open: Option<&Book>,
        mut review: Option<&mut Option<Remote>>,
    ) -> Result<(), SyncError> {
        let open_id = open.map(|b| b.id.as_str());
        let mut ids: Vec<String> = self
            .state
            .pending
            .keys()
            .filter(|id| self.state.history_consent || self.state.reading_pending.contains(*id))
            .filter(|id| self.manual || !self.state.refused.contains_key(*id))
            .cloned()
            .collect();
        ids.sort_by(|a, b| {
            let a_open = open_id == Some(a.as_str());
            let b_open = open_id == Some(b.as_str());
            b_open
                .cmp(&a_open)
                .then_with(|| {
                    let a_at = self.state.pending.get(a).map_or(0, |l| l.at);
                    let b_at = self.state.pending.get(b).map_or(0, |l| l.at);
                    b_at.cmp(&a_at)
                })
                .then_with(|| a.cmp(b))
        });
        let mut unsaved = 0usize;
        let mut succeeded = 0usize;
        let mut protected = false;
        let mut last_rejected: Option<SyncError> = None;
        let mut rejected = 0;
        for id in ids {
            let Some(key) = self.state.pending_keys.get(&id).cloned() else {
                return Err(SyncError::Storage);
            };
            let seen = match open.filter(|book| book.id == id) {
                Some(book) => book.seen.clone(),
                None => (self.hooks.seen)(&id),
            };
            let seen = seen.filter(|seen| seen.account == config.account_fingerprint());
            match self.send_one(config, &id, &key, seen.as_ref(), None) {
                Ok(SendOutcome::Done) => {
                    succeeded += 1;
                    self.outcome(config, Ok(()));
                    unsaved += 1;
                    if unsaved >= SAVE_BATCH {
                        self.save()?;
                        unsaved = 0;
                    }
                }
                Ok(SendOutcome::Protected(remote)) => {
                    if open.is_some_and(|book| book.id == id)
                        && let Some(review) = review.as_mut()
                    {
                        **review = Some(remote);
                    }
                    protected = true;
                    unsaved += 1;
                }
                Ok(SendOutcome::Rejected(e)) => {
                    last_rejected = Some(e);
                    rejected += 1;
                    unsaved += 1;
                    if unsaved >= SAVE_BATCH {
                        self.save()?;
                        unsaved = 0;
                    }
                }
                Err(e) => {
                    if unsaved > 0 {
                        self.save()?;
                    }
                    self.outcome(config, Err(e.clone()));
                    return Err(e);
                }
            }
        }
        if unsaved > 0 {
            self.save()?;
        }
        if !self.state.history_consent && self.state.pending.keys().any(|id| !self.state.reading_pending.contains(id)) {
            self.outcome(config, Err(SyncError::ConsentRequired));
            return Err(SyncError::ConsentRequired);
        }
        if protected || self.state.pending.keys().any(|id| self.state.refused.contains_key(id)) {
            self.outcome(config, Err(SyncError::ServerNewer));
            return Err(SyncError::ServerNewer);
        }
        if rejected > 0 {
            let error = if succeeded == 0 && config.preset != Preset::BookOrbit {
                last_rejected.expect("rejected result")
            } else {
                SyncError::Partial { uploaded: succeeded, rejected }
            };
            self.outcome(config, Err(error.clone()));
            return Err(error);
        }
        Ok(())
    }

    fn validate_conflict(&self, config: &Config, conflict: &LocalConflict) -> Result<(), SyncError> {
        self.check_profile(config)?;
        if !conflict.matches(&lock(&self.shared), config)
            || self.authorization != conflict.authorization
            || self.wifi_generation != conflict.wifi_generation
            || self.state.pending.get(&conflict.book.id) != Some(&conflict.local)
        {
            return Err(SyncError::Network("Position or authorization changed. Sync now again to review.".into()));
        }
        Ok(())
    }

    fn send_one(
        &mut self,
        config: &Config,
        id: &str,
        key: &Key,
        seen: Option<&Seen>,
        conflict: Option<&LocalConflict>,
    ) -> Result<SendOutcome, SyncError> {
        let Some(local) = self.state.pending.get(id).cloned() else { return Ok(SendOutcome::Done) };
        let device_id = self.state.device_id.clone();
        let pushed = self.state.pushed.get(id).copied().unwrap_or(0);
        self.check_profile(config)?;
        self.in_time()?;
        let remote = self.server(config).pull(key)?;
        self.check_profile(config)?;
        if let Some(conflict) = conflict {
            self.validate_conflict(config, conflict)?;
            if !remote.as_ref().is_some_and(|r| super::same_record(r, &conflict.remote)) {
                return Err(SyncError::ServerNewer);
            }
        }
        let outcome = match remote {
            Some(remote)
                if conflict.is_none()
                    && !may_push(Some(&remote), &device_id, seen, pushed)
                    && !self.state.acknowledged.get(id).is_some_and(|ack| super::same_record(&remote, ack))
                    && !(remote.position.as_ref() == Some(&local.position)
                        || remote.position.is_none()
                            && remote.percent == Some(f64::from(local.progress) / 10_000.0)) =>
            {
                log::info!("sync: book {id} was read further on another device; not sending");
                self.state.refuse(id, remote.clone(), &config.account_fingerprint());
                SendOutcome::Protected(remote)
            }
            _ => {
                self.check_profile(config)?;
                self.in_time()?;
                if let Some(conflict) = conflict {
                    self.validate_conflict(config, conflict)?;
                }
                match self.server(config).push(key, &local) {
                    Ok(timestamp) => {
                        self.check_profile(config)?;
                        log::info!("sync: sent book {id}");
                        self.state.pushed.insert(id.to_owned(), timestamp);
                        self.state.acknowledged.insert(
                            id.to_owned(),
                            Remote {
                                cached: false,
                                time: super::RemoteTime::Unknown,
                                position: Some(local.position.clone()),
                                percent: Some(f64::from(local.progress) / 10_000.0),
                                device: "Verso".into(),
                                device_id: device_id.clone(),
                                timestamp,
                            },
                        );
                        self.state.refused.remove(id);
                        SendOutcome::Done
                    }
                    Err(e @ SyncError::Status(404 | 422)) if conflict.is_some() => return Err(e),
                    Err(e @ SyncError::Status(404 | 422)) => {
                        self.check_profile(config)?;
                        log::info!("sync: book {id} was rejected by the server ({e}); dropping");
                        SendOutcome::Rejected(e)
                    }
                    Err(e) => return Err(e),
                }
            }
        };
        if !matches!(outcome, SendOutcome::Protected(_)) {
            self.state.pending.remove(id);
            self.state.reading_pending.remove(id);
            self.state.pending_keys.remove(id);
        }
        Ok(outcome)
    }

    /// Asks the server for the book's record and replies with it; false,
    /// with no reply, when the book can't be named.
    fn pull(&mut self, config: &Config, book: &Book, generation: u64) -> Result<bool, SyncError> {
        let Some(key) = self.key(config, book) else { return Ok(false) };
        let result =
            self.check_profile(config).and_then(|()| self.in_time()).and_then(|()| self.server(config).pull(&key));
        self.check_profile(config)?;
        self.outcome(config, result.as_ref().map(|_| ()).map_err(Clone::clone));
        let remote = result?;
        let remote = remote
            .filter(|remote| !self.state.acknowledged.get(&book.id).is_some_and(|ack| super::same_record(remote, ack)));
        // The server is authoritative: what it has now, even nothing,
        // supersedes the record it had when it stopped our send.
        if self.state.refused.get(&book.id).is_some_and(|old| remote.as_ref() != Some(old)) {
            self.state.refused.remove(&book.id);
            let _ = self.save();
        }
        let pushed = self.state.pushed.get(&book.id).copied().unwrap_or(0);
        let ours = self.state.device_id.clone();
        self.reply(Reply::Pulled {
            account: config.account_fingerprint(),
            cached: false,
            generation,
            id: book.id.clone(),
            remote,
            pushed,
            ours,
        });
        Ok(true)
    }

    /// Answers a pull that didn't reach the server with the record that
    /// stopped our send, while it is still new against what the reader and
    /// `books/<id>.json` have seen and our last push; otherwise forgets it.
    /// Needs no key and no network.
    fn remembered(&mut self, book: &Book, generation: u64) {
        let Some(remote) = self.state.refused.get(&book.id).cloned() else { return };
        let pushed = self.state.pushed.get(&book.id).copied().unwrap_or(0);
        let ours = self.state.device_id.clone();
        let stored = (self.hooks.seen)(&book.id);
        if !(fresh(&remote, &ours, book.seen.as_ref(), pushed) && fresh(&remote, &ours, stored.as_ref(), pushed)) {
            self.state.refused.remove(&book.id);
            let _ = self.save();
            return;
        }
        log::info!("sync: book {}: offering the position that stopped our send", book.id);
        self.reply(Reply::Pulled {
            account: self.state.account.clone(),
            cached: true,
            generation,
            id: book.id.clone(),
            remote: Some(remote),
            pushed,
            ours,
        });
    }

    /// Notes how a request ended: back-off, the 401 stop, and Settings' status.
    fn outcome(&mut self, config: &Config, result: Result<(), SyncError>) {
        if let Err(error) = &result {
            self.challenge(error);
        }
        if !self.profile_current(config) {
            return;
        }
        let now = Instant::now();
        match &result {
            Ok(()) => {
                self.backoff.succeed();
                self.stopped = None;
            }
            Err(
                SyncError::RedirectTrustRequired(_)
                | SyncError::ServerNewer
                | SyncError::ConsentRequired
                | SyncError::Partial { .. }
                | SyncError::Status(404 | 422),
            ) => {
                self.backoff.succeed();
            }
            Err(SyncError::Unauthorized) => {
                log::warn!("sync: wrong username or password; automatic sync stops until the login changes");
                self.stopped = Some(config.login());
            }
            Err(e @ SyncError::Network(_)) if self.deadline.is_some() => {
                log::info!("sync: before sleep: {}", loggable(e));
            }
            Err(SyncError::TooManyRequests { retry_after }) => {
                log::info!("sync: the server is busy");
                self.backoff.fail(now, retry_after.map(Duration::from_secs));
            }
            Err(e) => {
                log::info!("sync: {}", loggable(e));
                self.backoff.fail(now, None);
            }
        }
        self.state.auth_stopped = self.stopped.is_some();
        self.state.retry_at = self.backoff.until.map(|at| unix_now() + at.saturating_duration_since(now).as_secs());
        self.state.failures = self.backoff.failures;
        if result.is_ok() {
            self.state.last_success = Some(unix_now());
        }
        self.record_result(&result);
        let result = self.save().and(result);
        let mut shared = lock(&self.shared);
        shared.status = Status {
            last: Some((unix_now(), result)),
            last_login: Some(config.login()),
            stopped: self.stopped.clone(),
        };
    }

    /// Persist only typed/fixed failure information; never a transport URL or
    /// arbitrary provider diagnostic. Aggregate protection survives restart.
    fn record_result(&mut self, result: &Result<(), SyncError>) {
        let safe = result.clone().map_err(|error| match error {
            SyncError::Network(_) => SyncError::Network("network request failed".into()),
            other => other,
        });
        self.state.last_result = Some((unix_now(), safe));
    }

    fn challenge(&self, error: &SyncError) {
        let SyncError::RedirectTrustRequired(origin) = error else { return };
        let Some(store) = &self.hooks.credentials else { return };
        let (config, authorization, revision) = store.sync_authorized_snapshot();
        if !self.profile_current(&self.dispatched) || config.login() != self.dispatched.login() {
            return;
        }
        lock(&self.shared).challenge =
            Some(RedirectChallenge { origin: origin.clone(), config, authorization, revision });
    }

    fn reply(&self, reply: Reply) {
        if let Reply::Answered { result: Err(error), .. } = &reply {
            self.challenge(error);
        }
        answer(
            &self.shared,
            ScopedReply {
                reply,
                config: self.dispatched.clone(),
                authorization: self.authorization.clone(),
                wifi: self
                    .hooks
                    .wifi
                    .as_ref()
                    .zip(self.wifi_generation)
                    .map(|(wifi, generation)| (wifi.clone(), generation)),
            },
        );
    }

    fn reach(&mut self, trigger: Trigger, battery: Option<Battery>, rule: WifiRule) -> Result<(), Offline> {
        if let Some(wifi) = &self.hooks.wifi {
            let generation = self.wifi_generation.ok_or(Offline)?;
            let allowed = match rule {
                WifiRule::Never => false,
                WifiRule::Battery10 => battery.is_none_or(|b| b.charging || b.percent >= 10),
                WifiRule::Battery20 => battery.is_none_or(|b| b.charging || b.percent >= 20),
                WifiRule::Battery30 => battery.is_none_or(|b| b.charging || b.percent >= 30),
                WifiRule::Always => true,
            };
            let activate = wifi.auto()
                && (trigger == Trigger::SyncNow
                    || allowed && matches!(trigger, Trigger::Open | Trigger::Wake | Trigger::Close));
            let hold = wifi.request("progress sync", generation, activate).ok_or(Offline)?;
            let ready = if activate {
                hold.wait_connected(wifi::CONNECT_WAIT).is_ok()
            } else {
                matches!(wifi::link(), Ok(Link::Connected)) && !hold.cancelled()
            };
            if !ready {
                return Err(Offline);
            }
            self.lease = Some(hold);
        } else {
            self.lease = (self.hooks.reach)(trigger, battery, rule)?;
        }
        Ok(())
    }

    fn save(&mut self) -> Result<(), SyncError> {
        if !self.loaded || self.uncertain {
            return Err(SyncError::Storage);
        }
        match self.state.save(&self.path) {
            Ok(()) => {
                self.storage_failed = false;
                Ok(())
            }
            Err(e) => {
                self.storage_failed = true;
                if e.is::<crate::store::IndeterminateWrite>() {
                    self.uncertain = true;
                }
                log::warn!("sync: state checkpoint failed; pending retained");
                Err(SyncError::Storage)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[derive(Clone)]
struct ScopedReply {
    wifi: Option<(Arc<Keeper>, u64)>,
    reply: Reply,
    config: Config,
    authorization: Option<crate::store::credentials::Authorization>,
}
impl ScopedReply {
    fn current(&self, config: &Config) -> bool {
        self.wifi.as_ref().is_none_or(|(wifi, generation)| wifi.generation() == *generation)
            && self.config.on == config.on
            && self.config.login() == config.login()
            && self.authorization.as_ref().is_none_or(|a| a.current())
    }
}

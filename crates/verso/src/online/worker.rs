//! Where lookups run. A request can't be aborted once it's in a socket, so one
//! thread would make a retry wait behind a hung connection; each request gets
//! its own short-lived thread instead, at most [`MAX_THREADS`] at a time. A
//! request beyond that waits for one to end, unless it's obsolete by then.
use crate::lock::MutexExt;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use super::Error;
use super::translate::{self, DeepL, GoogleGtx, Provider, Translation, Translator};
use super::wikipedia::{Article, Edition, Found, Wikipedia};
use crate::net::{self, Client, FetchError};
use crate::platform::Waker;
use crate::platform::wifi::{self, Hold, Keeper, Link};

/// Bounds sockets and memory.
const MAX_THREADS: usize = 3;
/// Per request; looking up an article takes two.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, PartialEq, Eq)]
pub enum Request {
    /// The best article for a query, or the hits to choose from.
    Wikipedia { edition: Edition, query: String },
    /// The article with a hit's title.
    Article { edition: Edition, title: String },
    /// `source`: None to detect it.
    Translate {
        text: String,
        source: Option<String>,
        target: String,
        provider: Provider,
        api_key: crate::store::credentials::TranslationAccess,
    },
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Request::Wikipedia { edition, query } => f
                .debug_struct("Wikipedia")
                .field("edition", edition)
                .field("query", &format_args!("<redacted: {} characters>", query.chars().count()))
                .finish(),
            Request::Article { edition, title } => f
                .debug_struct("Article")
                .field("edition", edition)
                .field("title", &format_args!("<redacted: {} characters>", title.chars().count()))
                .finish(),
            Request::Translate { text, source, target, provider, api_key } => f
                .debug_struct("Translate")
                .field("text", &format_args!("<redacted: {} characters>", text.chars().count()))
                .field("source", source)
                .field("target", target)
                .field("provider", provider)
                .field("api_key", &api_key.has_key())
                .finish(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Found(Found),
    Article(Article),
    Translation(Translation),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The request's ID, from [`Worker::request`].
    pub id: u64,
    pub result: Result<Answer, Error>,
}

/// Where the services are.
struct Endpoints {
    /// `{lang}` becomes the edition's code.
    wikipedia: String,
    translate: String,
    /// Optional local-server override for DeepL (`{tier}` → `free`/`pro`).
    deepl: Option<String>,
}

impl Endpoints {
    /// The public services, or `VERSO_WIKIPEDIA_URL`, `VERSO_TRANSLATE_URL` and
    /// `VERSO_DEEPL_URL` (`{tier}` → `free`/`pro`) for a local test server.
    fn configured() -> Self {
        let or = |name: &str, default: &str| {
            std::env::var(name).ok().filter(|u| !u.trim().is_empty()).unwrap_or_else(|| default.to_owned())
        };
        let deepl = None; // Credential destinations are fixed; local tests inject Endpoints directly.
        Self {
            wikipedia: or("VERSO_WIKIPEDIA_URL", "https://{lang}.wikipedia.org/w/api.php"),
            translate: or("VERSO_TRANSLATE_URL", "https://translate.googleapis.com/translate_a/single"),
            deepl,
        }
    }

    fn deepl_url(&self, api_key: &str) -> String {
        match &self.deepl {
            Some(template) => template.replace("{tier}", translate::deepl_tier(api_key).as_str()),
            None => translate::deepl_endpoint(api_key).to_owned(),
        }
    }
}

/// Wikimedia blocks clients that don't say how to reach their authors.
fn wikipedia_user_agent() -> String {
    format!("{} ({})", net::user_agent(), env!("CARGO_PKG_REPOSITORY"))
}

type ReadLink = dyn Fn() -> anyhow::Result<Link> + Send + Sync;

/// Runs lookups for every [`Worker`].
pub struct Service {
    endpoints: Endpoints,
    connect: Duration,
    total: Duration,
    link: Box<ReadLink>,
    /// In Automatic mode a request holds Wi-Fi and waits up to `wifi_wait`
    /// for it to join a network; otherwise it reads `link` and gives up.
    wifi: Option<Arc<Keeper>>,
    wifi_wait: Duration,
    queue: Mutex<Queue>,
    credentials: Option<crate::store::Store>,
}

#[derive(Default)]
struct Queue {
    threads: usize,
    waiting: VecDeque<Job>,
}

struct Job {
    id: u64,
    request: Request,
    mailbox: Arc<Mailbox>,
    /// Captured at submission, before this job can wait behind another socket.
    network: Option<(Arc<Keeper>, u64)>,
    authorization: Option<crate::store::credentials::Authorization>,
}

struct Mailbox {
    /// One lock for both, so an obsolete reply can't slip in.
    inner: Mutex<Inbox>,
    waker: Waker,
}

#[derive(Default)]
struct Inbox {
    latest: u64,
    reply: Option<(Reply, Option<u64>, Option<crate::store::credentials::Authorization>)>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock_unpoisoned()
}

impl Job {
    fn is_current(&self) -> bool {
        lock(&self.mailbox.inner).latest == self.id
            && !self.network_cancelled()
            && self.authorization.as_ref().is_none_or(|a| a.current())
    }

    fn network_cancelled(&self) -> bool {
        self.network.as_ref().is_some_and(|(keeper, generation)| keeper.generation() != *generation)
    }

    fn finish(&self, result: Result<Answer, Error>) {
        {
            let mut inbox = lock(&self.mailbox.inner);
            if inbox.latest != self.id {
                return;
            }
            let result = if self.network_cancelled() || self.authorization.as_ref().is_some_and(|a| !a.current()) {
                Err(Error::Cancelled)
            } else {
                result
            };
            inbox.reply = Some((
                Reply { id: self.id, result },
                self.network.as_ref().map(|(_, generation)| *generation),
                self.authorization.clone(),
            ));
        }
        self.mailbox.waker.wake();
    }
}

impl Service {
    pub fn new(wifi: Arc<Keeper>, store: crate::store::Store) -> Arc<Self> {
        let service = Self::with(Endpoints::configured(), CONNECT_TIMEOUT, TOTAL_TIMEOUT, Box::new(wifi::link));
        Arc::new(Self { wifi: Some(wifi), credentials: Some(store), ..service })
    }

    fn with(endpoints: Endpoints, connect: Duration, total: Duration, link: Box<ReadLink>) -> Self {
        let wifi_wait = wifi::CONNECT_WAIT;
        Self { endpoints, connect, total, link, wifi: None, wifi_wait, queue: Mutex::default(), credentials: None }
    }

    /// The keeper, in Automatic mode.
    fn auto_wifi(&self) -> Option<&Keeper> {
        self.wifi.as_deref().filter(|k| k.auto())
    }

    /// Automatic mode is turning Wi-Fi on or waiting for a network.
    pub fn wifi_connecting(&self) -> bool {
        self.auto_wifi().is_some_and(|k| k.status().state == Some(wifi::State::Connecting))
    }

    /// Automatic mode: Wi-Fi is on and joining a network, with no switch to come.
    pub fn wifi_joining(&self) -> bool {
        self.auto_wifi().is_some_and(|k| {
            let status = k.status();
            status.state == Some(wifi::State::Connecting) && status.pending.is_none() && !status.reading
        })
    }

    /// Registers operation ownership before reading the link or opening a socket.
    /// The lease survives until all of this request's socket work has returned.
    fn reach(&self, job: &Job) -> Result<Option<Hold>, Error> {
        if !job.is_current() {
            return Err(Error::Obsolete);
        }
        let hold = match &job.network {
            Some((keeper, generation)) => {
                Some(keeper.request("an online lookup", *generation, true).ok_or(Error::Cancelled)?)
            }
            None => None,
        };
        if self.auto_wifi().is_none() {
            match (self.link)() {
                Ok(Link::Off) => return Err(Error::WifiOff),
                Ok(Link::Connecting) => return Err(Error::Connecting),
                Ok(Link::Connected) => {}
                Err(_) => return Err(Error::NoConnection),
            }
            return Ok(hold);
        }
        let Some(hold) = hold else { return Err(Error::NoConnection) };
        let deadline = Instant::now() + self.wifi_wait;
        loop {
            if !job.is_current() || hold.cancelled() {
                return Err(Error::Obsolete);
            }
            let slice = deadline.saturating_duration_since(Instant::now()).min(Duration::from_millis(500));
            match hold.wait_connected(slice) {
                Ok(()) => return Ok(Some(hold)),
                Err(wifi::Wait::Cancelled) => return Err(Error::Cancelled),
                Err(wifi::Wait::Failed) => return Err(Error::NoConnection),
                Err(wifi::Wait::TimedOut) if Instant::now() >= deadline => return Err(Error::NoConnection),
                Err(wifi::Wait::TimedOut) if !job.is_current() => return Err(Error::Obsolete),
                Err(wifi::Wait::TimedOut) => {}
            }
        }
    }

    fn submit(self: &Arc<Self>, job: Job) {
        let mut queue = lock(&self.queue);
        // Each worker waits for one request at most, so this stays short.
        queue.waiting.retain(|job| {
            if job.is_current() {
                true
            } else {
                job.finish(Err(Error::Obsolete));
                false
            }
        });
        queue.waiting.push_back(job);
        if queue.threads == MAX_THREADS {
            return;
        }
        queue.threads += 1;
        let this = self.clone();
        let spawned = std::thread::Builder::new().name("online-lookup".into()).spawn(move || this.run());
        if let Err(e) = spawned {
            log::error!("starting an online lookup: {e}");
            queue.threads -= 1;
            // Other threads, if there are any, get to it.
            if queue.threads == 0 {
                let jobs = std::mem::take(&mut queue.waiting);
                drop(queue);
                for job in jobs {
                    job.finish(Err(Error::Fetch(FetchError::Other("no thread".into()))));
                }
            }
        }
    }

    fn run(&self) {
        loop {
            let job = {
                let mut queue = lock(&self.queue);
                queue.waiting.retain(|job| {
                    if job.is_current() {
                        true
                    } else {
                        job.finish(Err(Error::Obsolete));
                        false
                    }
                });
                let Some(job) = queue.waiting.pop_front() else {
                    // Under the same lock, so a new job sees a free thread.
                    queue.threads -= 1;
                    return;
                };
                job
            };
            let started = Instant::now();
            let result = self.answer(&job);
            let what = match job.request {
                Request::Wikipedia { .. } => "Wikipedia lookup",
                Request::Article { .. } => "Wikipedia article",
                Request::Translate { .. } => "translation",
            };
            match &result {
                Ok(_) => log::info!("online: {what} in {:?}", started.elapsed()),
                Err(e) => log::info!("online: {what}: {} after {:?}", e.kind(), started.elapsed()),
            }
            job.finish(result);
        }
    }

    fn answer(&self, job: &Job) -> Result<Answer, Error> {
        if let Request::Translate { text, source, target, .. } = &job.request {
            translate::check(text, source.as_deref(), target)?;
        }
        // Kept until the answer is in.
        let hold = self.reach(job)?;
        let current = || job.is_current() && !hold.as_ref().is_some_and(Hold::cancelled);
        // Reading the link takes a moment on the Kindle.
        if !current() {
            return Err(Error::Obsolete);
        }
        match &job.request {
            Request::Wikipedia { edition, query } => {
                self.wikipedia(*edition, |w| w.lookup(query, &current)).map(Answer::Found)
            }
            Request::Article { edition, title } => self.wikipedia(*edition, |w| w.article(title)).map(Answer::Article),
            Request::Translate { text, source, target, provider, api_key } => {
                match translate::effective_provider(*provider, api_key.key(), source.as_deref(), target) {
                    Provider::DeepL => {
                        let key = api_key.key().unwrap_or("").trim();
                        let url = self.endpoints.deepl_url(key);
                        let client = self.client(&url, &net::user_agent());
                        let translator = DeepL { client: &client, url: &url, api_key: key };
                        translator.translate(text, source.as_deref(), target).map(Answer::Translation)
                    }
                    Provider::Google => {
                        let url = &self.endpoints.translate;
                        let client = self.client(url, &net::user_agent());
                        let translator = GoogleGtx { client: &client, url };
                        translator.translate(text, source.as_deref(), target).map(Answer::Translation)
                    }
                }
            }
        }
    }

    fn wikipedia<T>(&self, edition: Edition, f: impl FnOnce(&Wikipedia) -> Result<T, Error>) -> Result<T, Error> {
        let url = self.endpoints.wikipedia.replace("{lang}", edition.code());
        let client = self.client(&url, &wikipedia_user_agent());
        f(&Wikipedia { client: &client, url: &url, edition })
    }

    /// Plain HTTP only for a local test server someone configured.
    fn client(&self, url: &str, user_agent: &str) -> Client {
        Client::named(user_agent, self.connect, self.total, !url.starts_with("http://"))
    }
}

/// One tab's requests. Only the newest one's reply arrives; [`cancel`] (or
/// dropping the worker) forgets that too, though its thread may run on until
/// its timeout.
///
/// [`cancel`]: Worker::cancel
pub struct Worker {
    service: Arc<Service>,
    mailbox: Arc<Mailbox>,
}

impl Worker {
    /// `waker` is called when a reply is ready to [`receive`].
    ///
    /// [`receive`]: Worker::receive
    pub fn new(service: Arc<Service>, waker: Waker) -> Self {
        Self { service, mailbox: Arc::new(Mailbox { inner: Mutex::default(), waker }) }
    }

    /// Starts a request, replacing the one before. Returns its ID; IDs only
    /// grow.
    pub fn request(&self, request: Request) -> u64 {
        let id = self.advance();
        let network = self.service.wifi.as_ref().map(|keeper| (keeper.clone(), keeper.generation()));
        let authorization = match (&self.service.credentials, &request) {
            (Some(store), Request::Translate { provider, api_key, .. }) => {
                Some(store.translation_authorization(*provider, api_key))
            }
            (_, Request::Translate { api_key, .. }) => api_key.authorization(),
            _ => None,
        };
        self.service.submit(Job { id, request, mailbox: self.mailbox.clone(), network, authorization });
        id
    }

    /// The newest request's reply, once.
    pub fn receive(&self) -> Option<Reply> {
        let (mut reply, generation, authorization) = lock(&self.mailbox.inner).reply.take()?;
        if authorization.is_some_and(|a| !a.current()) {
            reply.result = Err(Error::Cancelled);
        }
        if generation
            .zip(self.service.wifi.as_ref())
            .is_some_and(|(generation, keeper)| generation != keeper.generation())
        {
            reply.result = Err(Error::Cancelled);
        }
        Some(reply)
    }

    /// Drops whatever was asked for.
    pub fn cancel(&self) {
        self.advance();
    }

    fn advance(&self) -> u64 {
        let mut inbox = lock(&self.mailbox.inner);
        inbox.latest += 1;
        inbox.reply = None;
        inbox.latest
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
impl Service {
    /// A service that talks to `base` (`/{lang}/api`, `/translate` and
    /// `/deepl/{free|pro}`).
    pub(crate) fn for_test(base: &str, total: Duration, link: Box<ReadLink>) -> Arc<Self> {
        let endpoints = Endpoints {
            wikipedia: format!("{base}/{{lang}}/api"),
            translate: format!("{base}/translate"),
            deepl: Some(format!("{base}/deepl/{{tier}}")),
        };
        Arc::new(Self::with(endpoints, Duration::from_millis(500), total, link))
    }

    /// Like `for_test`, in Automatic mode on `wifi`, waiting up to `wait`.
    pub(crate) fn for_test_auto(base: &str, total: Duration, wifi: Arc<Keeper>, wait: Duration) -> Arc<Self> {
        let read = wifi.clone();
        let service = Arc::into_inner(Self::for_test(
            base,
            total,
            Box::new(move || match read.confirmed_enabled() {
                Some(false) => Ok(Link::Off),
                Some(true) if read.snapshot().joined == Some(true) => Ok(Link::Connected),
                Some(true) => Ok(Link::Connecting),
                None => Err(anyhow::anyhow!("Unknown radio state")),
            }),
        ))
        .unwrap();
        Arc::new(Self { wifi: Some(wifi), wifi_wait: wait, ..service })
    }

    pub(crate) fn threads(&self) -> usize {
        lock(&self.queue).threads
    }
}

#[cfg(test)]
impl Service {
    pub(crate) fn protected_for_test(self: Arc<Self>, store: crate::store::Store) -> Arc<Self> {
        let service = Arc::into_inner(self).expect("isolated test service");
        Arc::new(Self { credentials: Some(store), ..service })
    }
}

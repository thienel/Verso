//! HTTPS with `ureq` and `rustls`, trusting the certificate list built into
//! Verso (`webpki-roots`) rather than the firmware's. Updates, online
//! lookup and progress sync share it. Calls block, so they belong on worker threads, and can't
//! be aborted: timeouts bound them.
use std::collections::HashMap;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{ConnectionDetails, Connector, DefaultConnector, Transport};

use crate::lock::MutexExt;

/// What requests say unless a client is told otherwise: the app and its
/// version, and nothing else.
pub fn user_agent() -> String {
    format!("{}/{}", verso_update::identity::PREFIX, env!("CARGO_PKG_VERSION"))
}

/// GitHub sends release downloads through one or two redirects.
const MAX_REDIRECTS: u32 = 5;

/// One connector shared by every pooled agent, so `RustlsConnector`'s cached
/// `rustls::ClientConfig` (root certificates and TLS session cache) is built
/// once and reused across updates, downloads, sync and online lookups.
static CONNECTOR: LazyLock<Arc<DefaultConnector>> = LazyLock::new(|| Arc::new(DefaultConnector::default()));

/// One pooled `ureq::Agent` per `(https_only, user_agent)` variant. Per-request
/// timeouts are applied on each request without bypassing the agent's pool.
static AGENTS: LazyLock<Mutex<HashMap<(bool, String), ureq::Agent>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Debug)]
struct SharedConnector(Arc<DefaultConnector>);

impl Connector<()> for SharedConnector {
    type Out = Box<dyn Transport>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<()>) -> Result<Option<Self::Out>, ureq::Error> {
        // Every `Client` uses the default `TlsConfig`, even when a request
        // overrides timeouts or `http_status_as_error`. Clearing `request_level`
        // lets `RustlsConnector` initialize and reuse its cached `ClientConfig`
        // instead of rebuilding it on every request-configured HTTPS call.
        let details = ConnectionDetails {
            uri: details.uri,
            addrs: details.addrs.clone(),
            config: details.config,
            request_level: false,
            resolver: details.resolver,
            now: details.now,
            timeout: details.timeout,
            current_time: details.current_time.clone(),
            run_connector: details.run_connector.clone(),
            register_shutdown: details.register_shutdown.clone(),
        };
        self.0.connect(&details, chained)
    }
}

/// A configured HTTP client backed by a pooled `ureq::Agent` per
/// `(https_only, user_agent)` variant. Responses may arrive compressed (gzip),
/// except saved files.
pub struct Client {
    agent: ureq::Agent,
    connect: Duration,
    total: Option<Duration>,
    idle: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The connection or the whole request took longer than allowed.
    Timeout,
    /// Validated exact destination origin; contains no path, query or credentials.
    RedirectTrustRequired(String),
    /// The name didn't resolve, or nothing answered: usually no internet.
    Unreachable(String),
    /// The secure connection failed: a bad certificate, or the device's
    /// clock is far off.
    Tls(String),
    /// The server answered with an error status.
    Status(u16),
    /// The response was larger than the caller allows.
    TooLarge(u64),
    /// A plain `http://` address where HTTPS is required (also in redirects).
    Insecure(String),
    /// Anything else: protocol errors, too many redirects, a bad address.
    Other(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::RedirectTrustRequired(origin) => write!(f, "Redirect trust required: {origin}"),
            FetchError::Timeout => write!(f, "timed out"),
            FetchError::Unreachable(e) => write!(f, "unreachable: {e}"),
            FetchError::Tls(e) => write!(f, "TLS: {e}"),
            FetchError::Status(code) => write!(f, "HTTP {code}"),
            FetchError::TooLarge(limit) => write!(f, "larger than {limit} bytes"),
            FetchError::Insecure(url) => write!(f, "not HTTPS: {url}"),
            FetchError::Other(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// An answer whatever its status, for APIs whose error statuses mean
/// something to the caller (`Client::get_answer`, `Client::put_json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    /// `Retry-After` in seconds; an HTTP date reads as None.
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

/// Why saving a download to a file stopped.
#[derive(Debug)]
pub enum SaveError {
    Fetch(FetchError),
    /// Writing the file failed.
    Io(std::io::Error),
    Cancelled,
}

impl Client {
    /// `connect` limits each connection attempt (including DNS); `total` the
    /// whole request, body included. With `https_only`, plain `http://`
    /// addresses and redirects to them are refused.
    pub fn new(connect: Duration, total: Duration, https_only: bool) -> Self {
        Self::build(connect, Some(total), None, https_only, &user_agent())
    }

    /// Like `new`, for a server that wants to know more than [`user_agent`].
    pub fn named(user_agent: &str, connect: Duration, total: Duration, https_only: bool) -> Self {
        Self::build(connect, Some(total), None, https_only, user_agent)
    }

    /// A client for archives: no limit on a whole transfer, which depends on
    /// the network, but every read must arrive within `idle`.
    pub fn for_downloads(connect: Duration, idle: Duration, https_only: bool) -> Self {
        Self::build(connect, None, Some(idle), https_only, &user_agent())
    }

    fn build(
        connect: Duration,
        total: Option<Duration>,
        idle: Option<Duration>,
        https_only: bool,
        user_agent: &str,
    ) -> Self {
        let mut agents = AGENTS.lock_unpoisoned();
        let agent = agents
            .entry((https_only, user_agent.to_owned()))
            .or_insert_with(|| {
                let config = ureq::Agent::config_builder()
                    .max_redirects(MAX_REDIRECTS)
                    .https_only(https_only)
                    .user_agent(user_agent)
                    .build();
                ureq::Agent::with_parts(config, SharedConnector(CONNECTOR.clone()), DefaultResolver::default())
            })
            .clone();
        Self { agent, connect, total, idle }
    }

    fn configure<B>(&self, request: ureq::RequestBuilder<B>, status_as_error: bool) -> ureq::RequestBuilder<B> {
        request
            .config()
            .timeout_connect(Some(self.connect))
            .timeout_global(self.total)
            .timeout_per_read(self.idle)
            .http_status_as_error(status_as_error)
            .build()
    }

    /// Downloads `url` into the file at `path`, which should end up `size`
    /// bytes long. What the file already holds is kept and only the rest is
    /// asked for (an HTTP range); a server that ignores ranges sends it all
    /// again. `progress` hears the file's length after every chunk and
    /// returns false to stop. The file is synced when complete; after a
    /// failure it keeps what arrived, for the next try.
    pub fn save(
        &self,
        url: &str,
        path: &Path,
        size: u64,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), SaveError> {
        let mut have = std::fs::metadata(path).map_or(0, |m| m.len());
        if have > size {
            have = 0;
        }
        if have == size && size > 0 {
            return Ok(());
        }
        // Sizes and ranges are the file's own, never a compressed copy's.
        let response = call_get_with_retry(|| {
            let mut request = self.configure(self.agent.get(url), true).header("Accept-Encoding", "identity");
            if have > 0 {
                request = request.header("Range", format!("bytes={have}-"));
            }
            request.call()
        });
        let mut response = match response {
            // The part we have is no longer valid (the file changed): start over.
            Err(ureq::Error::StatusCode(416)) if have > 0 => {
                std::fs::remove_file(path).map_err(SaveError::Io)?;
                return self.save(url, path, size, progress);
            }
            other => other.map_err(|e| SaveError::Fetch(classify(e, size)))?,
        };
        let start = match response.status().as_u16() {
            206 => {
                let range = response.headers().get("content-range").and_then(|v| v.to_str().ok()).unwrap_or("");
                if !range.starts_with(&format!("bytes {have}-")) {
                    // Not the part asked for: forget the old part.
                    let _ = std::fs::remove_file(path);
                    return Err(SaveError::Fetch(FetchError::Other(format!("unexpected range {range:?}"))));
                }
                have
            }
            _ => 0,
        };
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(start > 0)
            .truncate(start == 0)
            .open(path)
            .map_err(SaveError::Io)?;
        let remaining = size - start;
        let mut body = response.body_mut().with_config().limit(remaining).reader();
        let mut buf = vec![0; 64 * 1024];
        let mut length = start;
        loop {
            let n = match body.read(&mut buf) {
                Ok(n) => n,
                Err(e) => return Err(SaveError::Fetch(classify(ureq::Error::from(e), remaining))),
            };
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n]).map_err(SaveError::Io)?;
            length += n as u64;
            if !progress(length) {
                return Err(SaveError::Cancelled);
            }
        }
        if length != size {
            return Err(SaveError::Fetch(FetchError::Other(format!(
                "the download ended after {length} of {size} bytes"
            ))));
        }
        file.sync_all().map_err(SaveError::Io)
    }

    /// Downloads `url` into memory, following redirects, refusing bodies
    /// longer than `limit` bytes (once decompressed).
    pub fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
        self.get_query(url, &[], limit)
    }

    /// `get` with query parameters, which it percent-encodes.
    pub fn get_query(&self, url: &str, query: &[(&str, &str)], limit: u64) -> Result<Vec<u8>, FetchError> {
        let response =
            call_get_with_retry(|| self.configure(self.agent.get(url), true).query_pairs(query.iter().copied()).call());
        read(response, limit)
    }

    /// Posts `form` (URL-encoded) and downloads the answer like `get`. For
    /// text too long for an address.
    pub fn post_form(&self, url: &str, form: &[(&str, &str)], limit: u64) -> Result<Vec<u8>, FetchError> {
        self.post_form_headers(url, &[], form, limit)
    }

    /// Like `post_form`, with extra request headers (such as `Authorization`).
    pub fn post_form_headers(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        form: &[(&str, &str)],
        limit: u64,
    ) -> Result<Vec<u8>, FetchError> {
        let mut request = self
            .configure(self.agent.post(url), true)
            .config()
            .max_redirects(if headers.is_empty() { MAX_REDIRECTS } else { 0 })
            .build();
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.send_form(form.iter().copied());
        // Upstream 3e698bd2: an unfollowed credentialed POST redirect is
        // a status result, never an apparently successful empty response.
        if !headers.is_empty()
            && let Ok(response) = &response
            && response.status().is_redirection()
        {
            return Err(FetchError::Status(response.status().as_u16()));
        }
        read(response, limit).map_err(private_error)
    }

    /// GETs `url` with extra request headers and returns the answer
    /// whatever its status. Bodies longer than `limit` are refused.
    pub fn get_answer(&self, url: &str, headers: &[(&str, &str)], limit: u64) -> Result<Answer, FetchError> {
        self.credential_answer(url, headers, None, limit, &|| true, &|_| false)
    }

    /// PUT with the original redirect method semantics. Credential destinations
    /// are checked at every hop, before constructing the next request.
    pub fn put_json(&self, url: &str, headers: &[(&str, &str)], json: &[u8], limit: u64) -> Result<Answer, FetchError> {
        self.credential_answer(url, headers, Some(json), limit, &|| true, &|_| false)
    }

    #[cfg(test)]
    pub fn get_answer_guarded(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        limit: u64,
        authorized: &dyn Fn() -> bool,
    ) -> Result<Answer, FetchError> {
        self.credential_answer(url, headers, None, limit, authorized, &|_| false)
    }
    pub fn get_answer_trusted(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        limit: u64,
        authorized: &dyn Fn() -> bool,
        trusted: &dyn Fn(&str) -> bool,
    ) -> Result<Answer, FetchError> {
        self.credential_answer(url, headers, None, limit, authorized, trusted)
    }
    pub fn put_json_trusted(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        json: &[u8],
        limit: u64,
        authorized: &dyn Fn() -> bool,
        trusted: &dyn Fn(&str) -> bool,
    ) -> Result<Answer, FetchError> {
        self.credential_answer(url, headers, Some(json), limit, authorized, trusted)
    }

    fn credential_answer(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        mut json: Option<&[u8]>,
        limit: u64,
        authorized: &dyn Fn() -> bool,
        trusted: &dyn Fn(&str) -> bool,
    ) -> Result<Answer, FetchError> {
        let started = std::time::Instant::now();
        let mut current = url.to_owned();
        for hop in 0..=MAX_REDIRECTS {
            if !authorized() {
                return Err(FetchError::Other("request cancelled".into()));
            }
            if self.total.is_some_and(|budget| started.elapsed() >= budget) {
                return Err(FetchError::Timeout);
            }
            let remaining = || self.total.map(|budget| budget.saturating_sub(started.elapsed()));
            let mut response = if let Some(body) = json {
                let mut request = self
                    .configure(self.agent.put(&current), false)
                    .config()
                    .max_redirects(0)
                    .timeout_global(remaining())
                    .build();
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                request.header("Content-Type", "application/json").send(body)
            } else {
                call_get_with_retry(|| {
                    if !authorized() {
                        return Err(ureq::Error::ConnectionFailed);
                    }
                    if self.total.is_some_and(|budget| started.elapsed() >= budget) {
                        return Err(ureq::Error::Timeout(ureq::Timeout::Global));
                    }
                    let mut request = self
                        .configure(self.agent.get(&current), false)
                        .config()
                        .max_redirects(0)
                        .timeout_global(remaining())
                        .build();
                    for (name, value) in headers {
                        request = request.header(*name, *value);
                    }
                    request.call()
                })
            }
            .map_err(|e| private_error(classify(e, limit)))?;
            let status = response.status().as_u16();
            if !matches!(status, 301 | 302 | 303 | 307 | 308) || json.is_some() && matches!(status, 307 | 308) {
                return answer(Ok(response), limit).map_err(private_error);
            }
            if hop == MAX_REDIRECTS {
                return Err(FetchError::Other("too many redirects".into()));
            }
            let location = response
                .headers()
                .get("location")
                .and_then(|h| h.to_str().ok())
                .ok_or_else(|| FetchError::Other("invalid redirect".into()))?;
            let next = authorized_redirect(&current, location, trusted)?;
            // Drain only within the same bounded response policy; no unbounded
            // redirect body and no credential-bearing error text is projected.
            let _ = response.body_mut().with_config().limit(limit).read_to_vec();
            current = next;
            json = None; // original ureq converts PUT 301/302/303 to GET
        }
        unreachable!()
    }
}

/// Retries a GET once when the connection fails before any response arrives
/// (e.g. a pooled socket left stale by Wi-Fi off or a sleep).
fn call_get_with_retry(
    mut call: impl FnMut() -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    match call() {
        Err(e) if is_retryable_connection_error(&e) => call(),
        other => other,
    }
}

fn is_retryable_connection_error(error: &ureq::Error) -> bool {
    use ureq::Error as E;
    match error {
        E::ConnectionFailed => true,
        E::Io(e) if !wraps(e, E::Rustls) => matches!(
            e.kind(),
            ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe
                | ErrorKind::UnexpectedEof
                | ErrorKind::NotConnected
        ),
        _ => false,
    }
}

fn answer(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>, limit: u64) -> Result<Answer, FetchError> {
    let mut response = response.map_err(|e| classify(e, limit))?;
    let status = response.status().as_u16();
    let retry_after = response.headers().get("retry-after").and_then(|v| v.to_str().ok()?.trim().parse().ok());
    let body = response.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| classify(e, limit))?;
    Ok(Answer { status, retry_after, body })
}

fn read(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>, limit: u64) -> Result<Vec<u8>, FetchError> {
    let mut response = response.map_err(|e| classify(e, limit))?;
    response.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| classify(e, limit))
}

/// Whether `e` carries the error `variant` holds: rustls reports a failed
/// handshake through `io::Error`. Why this shape: it names rustls' error type
/// without a dependency on rustls, whose version must stay ureq's.
fn wraps<T: std::error::Error + 'static>(e: &std::io::Error, _variant: fn(T) -> ureq::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<T>())
}

fn classify(error: ureq::Error, limit: u64) -> FetchError {
    use ureq::Error as E;
    match error {
        E::Io(e) if wraps(&e, E::Rustls) => FetchError::Tls(e.to_string()),
        E::Timeout(_) => FetchError::Timeout,
        E::StatusCode(code) => FetchError::Status(code),
        E::BodyExceedsLimit(_) => FetchError::TooLarge(limit),
        E::HostNotFound | E::ConnectionFailed => FetchError::Unreachable(error.to_string()),
        E::Io(e) => match e.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => FetchError::Timeout,
            ErrorKind::ConnectionRefused
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::NotConnected
            | ErrorKind::HostUnreachable
            | ErrorKind::NetworkUnreachable
            | ErrorKind::NetworkDown
            | ErrorKind::AddrNotAvailable => FetchError::Unreachable(e.to_string()),
            _ => FetchError::Other(e.to_string()),
        },
        E::Rustls(e) => FetchError::Tls(e.to_string()),
        E::Tls(e) => FetchError::Tls(e.to_string()),
        E::RequireHttpsOnly(url) => FetchError::Insecure(url),
        other => FetchError::Other(other.to_string()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// What the test server does with a request for a path.
    #[derive(Clone)]
    pub(crate) enum Reply {
        Ok(Vec<u8>),
        /// Like `Ok`, compressed.
        Gzip(Vec<u8>),
        Status(u16),
        Redirect(String),
        /// Sends headers promising `len` bytes, then stalls.
        Stall(usize),
        /// Never answers.
        Silent,
        /// Like `Ok`, and answers `Range: bytes=N-` with 206.
        Ranged(Vec<u8>),
        /// Promises the whole body, sends the first `n` bytes (of the part
        /// asked for, honouring ranges) and closes the connection.
        Cut(Vec<u8>, usize),
        /// A status with extra header lines (each ending in `\r\n`) and a body.
        Answer(u16, String, Vec<u8>),
    }

    /// A request as the test server got it.
    #[derive(Clone, Debug, Default)]
    pub(crate) struct Request {
        pub method: String,
        /// With the query, as sent.
        pub path: String,
        pub user_agent: String,
        pub authorization: String,
        pub accept_encoding: String,
        pub content_type: String,
        /// Every header, its name in lowercase.
        pub headers: Vec<(String, String)>,
        pub body: String,
    }

    impl Request {
        /// A decoded parameter of the query or the posted form.
        pub(crate) fn param(&self, name: &str) -> Option<String> {
            let query = self.path.split_once('?').map_or("", |(_, q)| q);
            let mut pairs = query.split('&').chain(self.body.split('&')).filter_map(|p| p.split_once('='));
            pairs.find(|(n, _)| *n == name).map(|(_, value)| crate::transfer::http::decode_component(value).unwrap())
        }

        /// A header's value, by its lowercase name.
        pub(crate) fn header(&self, name: &str) -> Option<&str> {
            self.headers.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
        }
    }

    type Handler = dyn Fn(&Request) -> Reply + Send + Sync;

    /// A tiny HTTP/1.1 server on 127.0.0.1 for tests. It records every
    /// request.
    pub(crate) struct Server {
        pub base: String,
        pub requests: Arc<Mutex<Vec<Request>>>,
        /// Each request's path and Range header, if it had one.
        pub ranges: Arc<RangeLog>,
    }

    type RangeLog = Mutex<Vec<(String, Option<String>)>>;

    impl Server {
        pub(crate) fn start(routes: Vec<(&str, Reply)>) -> Self {
            let routes: Vec<(String, Reply)> = routes.into_iter().map(|(p, r)| (p.to_string(), r)).collect();
            Self::answering(move |request| {
                routes.iter().find(|(p, _)| *p == request.path).map_or(Reply::Status(404), |(_, r)| r.clone())
            })
        }

        /// A server that works out each reply from the request.
        pub(crate) fn answering(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
            Self::answering_at("127.0.0.1:0", handler)
        }
        pub(crate) fn answering_at(bind: &str, handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
            let handler: Arc<Handler> = Arc::new(handler);
            let listener = TcpListener::bind(bind).unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let ranges = Arc::new(Mutex::new(Vec::new()));
            let (log, range_log) = (requests.clone(), ranges.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { break };
                    let handler = handler.clone();
                    let (log, range_log) = (log.clone(), range_log.clone());
                    std::thread::spawn(move || serve(stream, &*handler, &log, &range_log));
                }
            });
            Self { base, requests, ranges }
        }

        pub(crate) fn url(&self, path: &str) -> String {
            format!("{}{path}", self.base)
        }

        pub(crate) fn paths(&self) -> Vec<String> {
            self.requests.lock().unwrap().iter().map(|r| r.path.clone()).collect()
        }

        pub(crate) fn request(&self, index: usize) -> Request {
            self.requests.lock().unwrap()[index].clone()
        }
    }

    fn serve(mut stream: TcpStream, handler: &Handler, log: &Mutex<Vec<Request>>, ranges: &RangeLog) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let mut words = line.split_whitespace().map(str::to_string);
        let mut request = Request { method: words.next().unwrap_or_default(), ..Request::default() };
        request.path = words.next().unwrap_or_default();
        let mut range = None;
        let mut length = 0;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                let value = value.trim().to_string();
                request.headers.push((name.to_ascii_lowercase(), value.clone()));
                match name.to_ascii_lowercase().as_str() {
                    "user-agent" => request.user_agent = value,
                    "authorization" => request.authorization = value,
                    "accept-encoding" => request.accept_encoding = value,
                    "content-type" => request.content_type = value,
                    "content-length" => length = value.parse().unwrap(),
                    "range" => range = Some(value),
                    _ => {}
                }
            }
        }
        let mut body = vec![0; length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        request.body = String::from_utf8(body).unwrap();
        ranges.lock().unwrap().push((request.path.clone(), range.clone()));
        log.lock().unwrap().push(request.clone());
        // The offset a `bytes=N-` range asks for.
        let from = range.as_deref().and_then(|r| r.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
        let reply = handler(&request);
        let head = |status: &str, extra: &str, len: usize| {
            format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n{extra}\r\n")
        };
        let _ = match reply {
            Reply::Ok(body) => {
                stream.write_all(head("200 OK", "", body.len()).as_bytes()).and_then(|()| stream.write_all(&body))
            }
            Reply::Gzip(body) => {
                let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(&body).unwrap();
                let body = encoder.finish().unwrap();
                let header = head("200 OK", "Content-Encoding: gzip\r\n", body.len());
                stream.write_all(header.as_bytes()).and_then(|()| stream.write_all(&body))
            }
            Reply::Status(code) => stream.write_all(head(&format!("{code} Error"), "", 0).as_bytes()),
            Reply::Answer(code, extra, body) => stream
                .write_all(head(&format!("{code} Answer"), &extra, body.len()).as_bytes())
                .and_then(|()| stream.write_all(&body)),
            Reply::Redirect(to) => stream.write_all(head("302 Found", &format!("Location: {to}\r\n"), 0).as_bytes()),
            Reply::Stall(len) => {
                let _ = stream.write_all(head("200 OK", "", len).as_bytes()).and_then(|()| stream.write_all(b"x"));
                std::thread::sleep(Duration::from_secs(5));
                Ok(())
            }
            Reply::Silent => {
                std::thread::sleep(Duration::from_secs(5));
                Ok(())
            }
            Reply::Ranged(body) | Reply::Cut(body, _) if from.is_some_and(|n| n >= body.len()) => {
                let extra = format!("Content-Range: bytes */{}\r\n", body.len());
                stream.write_all(head("416 Range Not Satisfiable", &extra, 0).as_bytes())
            }
            Reply::Ranged(ref body) | Reply::Cut(ref body, _) => {
                let start = from.unwrap_or(0);
                let part = &body[start..];
                let send = match reply {
                    Reply::Cut(_, n) => &part[..n.min(part.len())],
                    _ => part,
                };
                let header = match from {
                    Some(n) => {
                        let extra = format!("Content-Range: bytes {n}-{}/{}\r\n", body.len() - 1, body.len());
                        head("206 Partial Content", &extra, part.len())
                    }
                    None => head("200 OK", "", part.len()),
                };
                stream.write_all(header.as_bytes()).and_then(|()| stream.write_all(send))
            }
        };
    }

    fn client(total_ms: u64) -> Client {
        Client::new(Duration::from_millis(500), Duration::from_millis(total_ms), false)
    }

    #[test]
    fn credentialed_post_reports_unfollowed_redirect_statuses() {
        for code in [301, 302, 303, 307, 308] {
            let target = Server::answering(|_| Reply::Ok(b"ok".to_vec()));
            let location = format!("Location: {}\r\n", target.base);
            let redirect = Server::answering(move |_| Reply::Answer(code, location.clone(), Vec::new()));
            assert_eq!(
                client(2000).post_form_headers(
                    &redirect.base,
                    &[("Authorization", "synthetic")],
                    &[("text", "hi")],
                    100
                ),
                Err(FetchError::Status(code))
            );
            assert!(target.requests.lock().unwrap().is_empty());
            assert_eq!(redirect.request(0).header("authorization"), Some("synthetic"));
        }
        let server =
            Server::start(vec![("/plain", Reply::Redirect("/end".into())), ("/end", Reply::Ok(b"ok".to_vec()))]);
        assert_eq!(client(2000).post_form(&server.url("/plain"), &[("text", "hi")], 100).unwrap(), b"ok");
    }

    #[test]
    fn downloads_with_the_user_agent_and_follows_redirects() {
        let server = Server::start(vec![
            ("/latest.json", Reply::Redirect("/download/latest.json".into())),
            ("/download/latest.json", Reply::Ok(b"{}".to_vec())),
        ]);
        assert_eq!(client(2000).get(&server.url("/latest.json"), 100).unwrap(), b"{}");
        assert_eq!(server.paths(), ["/latest.json", "/download/latest.json"]);
        let agents: Vec<String> = server.requests.lock().unwrap().iter().map(|r| r.user_agent.clone()).collect();
        assert!(agents.iter().all(|a| *a == concat!("verso-redesign/", env!("CARGO_PKG_VERSION"))), "{agents:?}");
    }

    #[test]
    fn sends_queries_and_forms_under_a_chosen_name() {
        let server = Server::answering(|_| Reply::Ok(b"ok".to_vec()));
        let client = Client::named("Verso/1 (contact)", Duration::from_secs(1), Duration::from_secs(2), false);
        let text = "naïve & “Köln” 100%+1=2";
        client.get_query(&server.url("/api?a=1"), &[("q", text)], 100).unwrap();
        client.post_form(&server.url("/form"), &[("x", "1"), ("q", text)], 100).unwrap();
        let (get, post) = (server.request(0), server.request(1));
        assert_eq!((get.method.as_str(), get.param("a"), get.param("q")), ("GET", Some("1".into()), Some(text.into())));
        assert_eq!((post.method.as_str(), post.path.as_str()), ("POST", "/form"), "nothing in the address");
        assert_eq!(post.content_type, "application/x-www-form-urlencoded");
        assert_eq!((post.param("x"), post.param("q")), (Some("1".into()), Some(text.into())));
        assert_eq!([get.user_agent, post.user_agent], ["Verso/1 (contact)", "Verso/1 (contact)"]);
    }

    #[test]
    fn decompresses_within_the_limit() {
        let server = Server::start(vec![("/a", Reply::Gzip(vec![b'x'; 10_000]))]);
        assert_eq!(client(2000).get(&server.url("/a"), 10_000).unwrap(), vec![b'x'; 10_000]);
        assert!(server.request(0).accept_encoding.contains("gzip"));
        // The limit counts what comes out, however small the transfer.
        assert_eq!(client(2000).get(&server.url("/a"), 9_999), Err(FetchError::TooLarge(9_999)));
    }

    #[test]
    fn refuses_large_bodies_and_error_statuses() {
        let server = Server::start(vec![("/big", Reply::Ok(vec![b'x'; 101])), ("/gone", Reply::Status(503))]);
        assert_eq!(client(2000).get(&server.url("/big"), 100), Err(FetchError::TooLarge(100)));
        assert_eq!(client(2000).get(&server.url("/big"), 101).unwrap().len(), 101);
        assert_eq!(client(2000).get(&server.url("/gone"), 100), Err(FetchError::Status(503)));
        assert_eq!(client(2000).get(&server.url("/missing"), 100), Err(FetchError::Status(404)));
    }

    #[test]
    fn redirect_loops_end() {
        let server = Server::start(vec![("/a", Reply::Redirect("/b".into())), ("/b", Reply::Redirect("/a".into()))]);
        assert!(matches!(client(2000).get(&server.url("/a"), 100), Err(FetchError::Other(_))));
        assert_eq!(server.paths().len(), MAX_REDIRECTS as usize + 1);
    }

    #[test]
    fn times_out_on_silent_or_stalled_servers() {
        let server = Server::start(vec![("/silent", Reply::Silent), ("/stall", Reply::Stall(1000))]);
        for path in ["/silent", "/stall"] {
            let started = Instant::now();
            assert_eq!(client(300).get(&server.url(path), 10_000), Err(FetchError::Timeout), "{path}");
            assert!(started.elapsed() < Duration::from_secs(2), "{path}: {:?}", started.elapsed());
        }
    }

    /// A port that refuses connections: a socket is bound to it but never
    /// listens. A released port could go to another test's server meanwhile.
    fn refusing_port() -> (std::os::fd::OwnedFd, u16) {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        let error = std::io::Error::last_os_error;
        // SAFETY: socket calls on a descriptor this function opens and owns.
        unsafe {
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            assert!(fd >= 0, "socket: {}", error());
            let fd = OwnedFd::from_raw_fd(fd);
            let mut addr: libc::sockaddr_in = std::mem::zeroed();
            addr.sin_family = libc::AF_INET as libc::sa_family_t;
            addr.sin_addr.s_addr = u32::from(std::net::Ipv4Addr::LOCALHOST).to_be();
            let mut len = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
            let ptr = &mut addr as *mut libc::sockaddr_in as *mut libc::sockaddr;
            assert_eq!(libc::bind(fd.as_raw_fd(), ptr, len), 0, "bind: {}", error());
            assert_eq!(libc::getsockname(fd.as_raw_fd(), ptr, &mut len), 0, "getsockname: {}", error());
            (fd, u16::from_be(addr.sin_port))
        }
    }

    #[test]
    fn nothing_listening_is_unreachable() {
        let (_reserved, port) = refusing_port();
        let result = client(1000).get(&format!("http://127.0.0.1:{port}/latest.json"), 100);
        // Darwin drops connects to a bound, non-listening socket instead of
        // refusing them. Keep the reservation so another test cannot take it.
        #[cfg(target_vendor = "apple")]
        assert_eq!(result, Err(FetchError::Timeout));
        #[cfg(not(target_vendor = "apple"))]
        assert!(matches!(result, Err(FetchError::Unreachable(_))), "{result:?}");
    }

    #[test]
    fn a_failed_handshake_is_a_tls_error() {
        // Answers the handshake with something that isn't TLS.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/latest.json", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
            }
        });
        let result = client(2000).get(&url, 100);
        assert!(matches!(result, Err(FetchError::Tls(_))), "{result:?}");
    }

    fn downloader() -> Client {
        Client::for_downloads(Duration::from_millis(500), Duration::from_millis(500), false)
    }

    fn body() -> Vec<u8> {
        (0..200_000u32).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn saves_and_resumes_with_a_range() {
        let data = body();
        let server = Server::start(vec![
            ("/cut", Reply::Cut(data.clone(), 70_000)),
            ("/a.tar.gz", Reply::Redirect("/download/a.tar.gz".into())),
            ("/download/a.tar.gz", Reply::Ranged(data.clone())),
        ]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        let size = data.len() as u64;
        // The connection drops: what arrived is kept.
        let result = downloader().save(&server.url("/cut"), &path, size, &mut |_| true);
        assert!(matches!(result, Err(SaveError::Fetch(_))), "{result:?}");
        assert_eq!(std::fs::read(&path).unwrap(), data[..70_000]);
        // The next try asks only for the rest, through a redirect.
        let mut seen = Vec::new();
        downloader()
            .save(&server.url("/a.tar.gz"), &path, size, &mut |n| {
                seen.push(n);
                true
            })
            .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), data);
        assert!(seen.first().is_some_and(|n| *n > 70_000) && seen.last() == Some(&size), "{seen:?}");
        let ranges = server.ranges.lock().unwrap().clone();
        assert_eq!(
            ranges[1..],
            [
                ("/a.tar.gz".to_string(), Some("bytes=70000-".to_string())),
                ("/download/a.tar.gz".to_string(), Some("bytes=70000-".to_string())),
            ]
        );
        assert_eq!(server.request(0).accept_encoding, "identity", "ranges count the file's own bytes");
        // Already complete: no request at all.
        downloader().save(&server.url("/a.tar.gz"), &path, size, &mut |_| true).unwrap();
        assert_eq!(server.paths().len(), 3);
    }

    #[test]
    fn servers_without_ranges_send_it_all_again() {
        let data = body();
        let server = Server::start(vec![("/a", Reply::Ok(data.clone()))]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        std::fs::write(&path, &data[..1000]).unwrap();
        downloader().save(&server.url("/a"), &path, data.len() as u64, &mut |_| true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), data);
    }

    #[test]
    fn an_oversized_part_starts_over() {
        let data = body();
        let server = Server::start(vec![("/a", Reply::Ranged(data.clone()))]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        std::fs::write(&path, vec![0; data.len() + 5]).unwrap();
        downloader().save(&server.url("/a"), &path, data.len() as u64, &mut |_| true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), data);
        assert_eq!(server.ranges.lock().unwrap()[0].1, None, "no range asked for");
    }

    #[test]
    fn range_not_satisfiable_restarts() {
        let data = body();
        // The server's file is shorter than our part claims to continue.
        let server = Server::start(vec![("/a", Reply::Ranged(data[..1000].to_vec()))]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        std::fs::write(&path, vec![9; 1000]).unwrap();
        // 1000 bytes kept of a 2000-byte file: asks for 1000-, gets 416, starts over.
        let result = downloader().save(&server.url("/a"), &path, 2000, &mut |_| true);
        assert!(matches!(result, Err(SaveError::Fetch(FetchError::Other(_)))), "{result:?}");
        let ranges: Vec<_> = server.ranges.lock().unwrap().iter().map(|(_, r)| r.clone()).collect();
        assert_eq!(ranges, [Some("bytes=1000-".to_string()), None]);
        assert_eq!(std::fs::read(&path).unwrap(), data[..1000], "the new start is kept");
    }

    #[test]
    fn cancels_between_chunks_and_keeps_the_part() {
        let data = body();
        let server = Server::start(vec![("/a", Reply::Ranged(data.clone()))]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.part");
        let result = downloader().save(&server.url("/a"), &path, data.len() as u64, &mut |_| false);
        assert!(matches!(result, Err(SaveError::Cancelled)), "{result:?}");
        let kept = std::fs::metadata(&path).unwrap().len();
        assert!(kept > 0 && kept < data.len() as u64, "{kept}");
    }

    #[test]
    fn a_larger_body_than_expected_is_refused() {
        let data = body();
        let server = Server::start(vec![("/a", Reply::Ok(data.clone()))]);
        let dir = tempfile::tempdir().unwrap();
        let result = downloader().save(&server.url("/a"), &dir.path().join("a"), 1000, &mut |_| true);
        assert!(matches!(result, Err(SaveError::Fetch(FetchError::TooLarge(_)))), "{result:?}");
    }

    #[test]
    fn https_only_refuses_plain_http() {
        let server = Server::start(vec![("/latest.json", Reply::Ok(b"{}".to_vec()))]);
        let strict = Client::new(Duration::from_millis(500), Duration::from_secs(1), true);
        assert!(matches!(strict.get(&server.url("/latest.json"), 100), Err(FetchError::Insecure(_))));
        assert!(server.paths().is_empty());
    }

    #[test]
    fn retries_get_once_on_connection_error_before_response_and_never_retries_post() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        // Drops the first `drop_count` connections without sending any response,
        // then answers 200 OK.
        let spawn = |drop_count: usize| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let seen = Arc::new(AtomicUsize::new(0));
            let seen_bg = seen.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    let n = seen_bg.fetch_add(1, Ordering::SeqCst);
                    // Read the request headers so the client finishes sending before EOF.
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut line = String::new();
                    let mut content_len = 0usize;
                    while reader.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                        if let Some((k, v)) = line.split_once(':')
                            && k.eq_ignore_ascii_case("content-length")
                        {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                        line.clear();
                    }
                    let mut body = vec![0; content_len];
                    let _ = reader.read_exact(&mut body);
                    if n < drop_count {
                        // Drop without sending any response (EOF before response).
                        continue;
                    }
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                }
            });
            (base, seen)
        };

        // GET: 1 dropped connection -> retried once and succeeds.
        let (base, seen) = spawn(1);
        assert_eq!(client(2000).get(&format!("{base}/ok"), 100).unwrap(), b"ok");
        assert_eq!(seen.load(Ordering::SeqCst), 2, "GET retried once");

        // GET: 2 dropped connections -> retried only once, then returns an error.
        let (base, seen) = spawn(2);
        assert!(client(2000).get(&format!("{base}/fail"), 100).is_err());
        assert_eq!(seen.load(Ordering::SeqCst), 2, "GET retries at most once");

        // POST: 1 dropped connection -> never retried.
        let (base, seen) = spawn(1);
        assert!(client(2000).post_form(&format!("{base}/post"), &[("a", "1")], 100).is_err());
        assert_eq!(seen.load(Ordering::SeqCst), 1, "POST is not retried");
    }
}

/// Credential-bearing failures never project URLs, header values or response
/// text from the transport. Keep actionable categories/statuses.
fn private_error(error: FetchError) -> FetchError {
    match error {
        FetchError::Tls(_) => FetchError::Tls("secure connection failed".into()),
        FetchError::Insecure(_) => FetchError::Insecure("HTTPS required".into()),
        FetchError::Unreachable(_) => FetchError::Unreachable("connection failed".into()),
        FetchError::Other(_) => FetchError::Other("request failed".into()),
        other => other,
    }
}

#[cfg(test)]
mod credential_tests {
    use super::tests::{Reply, Server};
    use super::*;
    #[test]
    fn untrusted_cross_origin_credentials_stay_gated_but_public_downloads_follow() {
        let target = Server::start(vec![("/target", Reply::Ok(b"safe".to_vec()))]);
        let url = format!("{}/target", target.base);
        let redirect = Server::answering(move |_| Reply::Redirect(url.clone()));
        let client = Client::new(Duration::from_secs(1), Duration::from_secs(2), false);
        let headers = [("x-auth-user", "synthetic-reader"), ("x-auth-key", "synthetic-secret")];
        assert!(client.get_answer(&redirect.base, &headers, 1024).is_err());
        assert!(client.put_json(&redirect.base, &headers, br#"{"private":"payload"}"#, 1024).is_err());
        let _ = client.post_form_headers(
            &redirect.base,
            &[("Authorization", "DeepL-Auth-Key synthetic")],
            &[("text", "private")],
            1024,
        );
        assert!(target.requests.lock().unwrap().is_empty(), "redirect target receives no request or credential");
        assert_eq!(client.get(&redirect.base, 1024).unwrap(), b"safe");
        assert_eq!(target.requests.lock().unwrap().len(), 1);
    }
    #[test]
    fn credential_transport_errors_never_project_endpoint_or_secret_text() {
        let client = Client::new(Duration::from_secs(1), Duration::from_secs(2), true);
        let error = client
            .get_answer("http://synthetic-private.invalid/key-canary", &[("x-auth-key", "key-canary")], 100)
            .unwrap_err();
        assert!(matches!(error, FetchError::Insecure(_)));
        assert!(!error.to_string().contains("canary") && !error.to_string().contains("invalid"));
    }
}

/// Resolve ordinary HTTP Location forms without decoding path bytes. Same-origin
/// compatibility is restored. Cross-origin authenticated routing stays explicitly
/// gated for owner review; this is not an approved permanent product restriction.
fn resolve_credential_redirect(base: &str, location: &str) -> Result<String, FetchError> {
    let invalid = || FetchError::Other("invalid credential redirect".into());
    let location = location.split('#').next().unwrap_or("");
    if location.chars().any(|c| c.is_control() || c.is_whitespace()) || location.contains('\\') {
        return Err(invalid());
    }
    let original: ureq::http::Uri = base.parse().map_err(|_| invalid())?;
    let scheme = original.scheme_str().ok_or_else(invalid)?;
    let authority = original.authority().ok_or_else(invalid)?;
    let next = if location.contains("://") {
        location.to_owned()
    } else if location.starts_with("//") {
        format!("{scheme}:{location}")
    } else if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else if location.starts_with('?') {
        format!("{scheme}://{authority}{}{location}", original.path())
    } else if location.is_empty() {
        base.split('#').next().unwrap_or(base).to_owned()
    } else {
        let prefix = original.path().rsplit_once('/').map_or("", |(p, _)| p);
        format!("{scheme}://{authority}{prefix}/{location}")
    };
    let target: ureq::http::Uri = next.parse().map_err(|_| invalid())?;
    let origin = |uri: &ureq::http::Uri| -> Option<(String, String, u16)> {
        let scheme = uri.scheme_str()?.to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https") || uri.authority()?.as_str().contains('@') {
            return None;
        }
        let port = uri.port_u16().unwrap_or(if scheme == "https" { 443 } else { 80 });
        Some((scheme, uri.host()?.to_ascii_lowercase(), port))
    };
    if origin(&original).is_none() || origin(&target).is_none() {
        return Err(FetchError::Other("Cross-origin credential redirect needs a trusted destination decision".into()));
    }
    let mut parts = Vec::new();
    for part in target.path().strip_prefix('/').ok_or_else(invalid)?.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    // Root is structural, never a poppable path segment. The final assembled
    // URI is parsed and origin-checked again before it can carry credentials.
    let mut path = format!("/{}", parts.join("/"));
    if (target.path().ends_with("/.") || target.path().ends_with("/..")) && !path.ends_with('/') {
        path.push('/');
    }
    let query = target.query().map_or(String::new(), |q| format!("?{q}"));
    let resolved = format!(
        "{}://{}{}{}",
        target.scheme_str().ok_or_else(invalid)?,
        target.authority().ok_or_else(invalid)?,
        path,
        query
    );
    let checked: ureq::http::Uri = resolved.parse().map_err(|_| invalid())?;
    if origin(&checked) != origin(&target) {
        return Err(invalid());
    }
    Ok(resolved)
}

/// Canonical exact HTTP origin. Paths and userinfo cannot widen a grant.
pub fn credential_origin(url: &str) -> Result<String, FetchError> {
    let invalid = || FetchError::Other("invalid redirect origin".into());
    let uri: ureq::http::Uri = url.parse().map_err(|_| invalid())?;
    let scheme = uri.scheme_str().ok_or_else(invalid)?.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") || uri.authority().ok_or_else(invalid)?.as_str().contains('@') {
        return Err(invalid());
    }
    let host = uri.host().filter(|s| !s.is_empty()).ok_or_else(invalid)?.to_ascii_lowercase();
    let authority = uri.authority().ok_or_else(invalid)?.as_str();
    let raw_host = uri.host().ok_or_else(invalid)?;
    let tail = authority.strip_prefix(raw_host).ok_or_else(invalid)?;
    if !tail.is_empty() && (!tail.starts_with(':') || tail[1..].parse::<u16>().ok().is_none_or(|p| p == 0)) {
        return Err(invalid());
    }
    let port = uri.port_u16().unwrap_or(if scheme == "https" { 443 } else { 80 });
    if port == 0 {
        return Err(invalid());
    }
    Ok(format!(
        "{scheme}://{host}{}",
        if matches!((scheme.as_str(), port), ("http", 80) | ("https", 443)) {
            String::new()
        } else {
            format!(":{port}")
        }
    ))
}
#[cfg(test)]
fn credential_redirect(base: &str, location: &str) -> Result<String, FetchError> {
    let next = resolve_credential_redirect(base, location)?;
    if credential_origin(base)? != credential_origin(&next)? {
        return Err(FetchError::RedirectTrustRequired(credential_origin(&next)?));
    }
    Ok(next)
}

#[cfg(test)]
mod sync_redirect_compatibility {
    use super::tests::{Reply, Server};
    use super::*;

    #[test]
    fn original_and_current_same_origin_methods_headers_and_body_match() {
        for status in [301, 302, 303, 307, 308] {
            for put in [false, true] {
                let server = Server::answering(move |request| {
                    if request.path == "/prefix/start" {
                        Reply::Answer(status, "Location: ../final?accepted=1\r\n".into(), Vec::new())
                    } else {
                        Reply::Ok(b"{}".to_vec())
                    }
                });
                let client = Client::new(Duration::from_secs(1), Duration::from_secs(2), false);
                let url = format!("{}/prefix/start", server.base);
                let headers = [("x-auth-user", "synthetic"), ("x-auth-key", "synthetic-key")];
                // Exact original 141e247a agent settings, pinned dependency.
                let old = if put {
                    client
                        .configure(client.agent.put(&url), false)
                        .config()
                        .max_redirects(5)
                        .build()
                        .header("x-auth-user", "synthetic")
                        .header("x-auth-key", "synthetic-key")
                        .header("Content-Type", "application/json")
                        .send(b"{}")
                } else {
                    client
                        .configure(client.agent.get(&url), false)
                        .config()
                        .max_redirects(5)
                        .build()
                        .header("x-auth-user", "synthetic")
                        .header("x-auth-key", "synthetic-key")
                        .call()
                };
                let _ = answer(old, 1024);
                let original = std::mem::take(&mut *server.requests.lock().unwrap());
                let current = if put {
                    client.put_json(&url, &headers, b"{}", 1024)
                } else {
                    client.get_answer(&url, &headers, 1024)
                };
                let current_requests = server.requests.lock().unwrap();
                assert_eq!(current_requests.len(), original.len(), "status={status}, put={put}, result={current:?}");
                for (before, after) in original.iter().zip(current_requests.iter()) {
                    assert_eq!((&before.method, &before.path, &before.body), (&after.method, &after.path, &after.body));
                    assert_eq!(after.header("x-auth-user"), before.header("x-auth-user"));
                    assert_eq!(after.header("x-auth-key"), before.header("x-auth-key"));
                }
            }
        }
    }

    #[test]
    fn original_cross_origin_leaks_custom_auth_current_never_dispatches_it() {
        let target = Server::answering(|_| Reply::Ok(b"{}".to_vec()));
        let destination = format!("{}/target", target.base);
        let redirect = Server::answering(move |_| Reply::Redirect(destination.clone()));
        let client = Client::new(Duration::from_secs(1), Duration::from_secs(2), false);
        let old = client
            .configure(client.agent.get(&redirect.base), false)
            .config()
            .max_redirects(5)
            .build()
            .header("x-auth-key", "synthetic-canary")
            .call();
        assert!(answer(old, 1024).is_ok());
        assert_eq!(target.requests.lock().unwrap()[0].header("x-auth-key"), Some("synthetic-canary"));
        target.requests.lock().unwrap().clear();
        assert!(client.get_answer(&redirect.base, &[("x-auth-key", "synthetic-canary")], 1024).is_err());
        assert!(target.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn relative_locations_origin_ports_and_downgrade_are_checked_before_dispatch() {
        for (location, expected) in [
            ("../auth", "https://example.test/root/auth"),
            ("/../.attacker.test/path", "https://example.test/.attacker.test/path"),
            ("../../../../.attacker.test/path", "https://example.test/.attacker.test/path"),
            ("/auth", "https://example.test/auth"),
            ("?x=1", "https://example.test/root/v1/start?x=1"),
            ("//EXAMPLE.test:443/auth", "https://EXAMPLE.test:443/auth"),
        ] {
            assert_eq!(credential_redirect("https://example.test/root/v1/start", location).unwrap(), expected);
        }
        for location in [
            "http://example.test/auth",
            "https://example.test:444/auth",
            "https://untrusted.test/auth",
            "https://user@example.test/auth",
            "https://example.test\\evil/auth",
        ] {
            assert!(credential_redirect("https://example.test/root/v1/start", location).is_err());
        }
    }
    #[test]
    fn cancellation_before_a_redirect_hop_or_retry_never_sends_credentials() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let allowed = Arc::new(AtomicBool::new(true));
        let cancel = allowed.clone();
        let server = Server::answering(move |request| {
            if request.path == "/first" {
                cancel.store(false, Ordering::Release);
                Reply::Redirect("/second".into())
            } else {
                Reply::Ok(b"{}".to_vec())
            }
        });
        let client = Client::new(Duration::from_secs(1), Duration::from_secs(2), false);
        assert!(
            client
                .get_answer_guarded(&format!("{}/first", server.base), &[("x-auth-key", "synthetic")], 100, &|| allowed
                    .load(Ordering::Acquire))
                .is_err()
        );
        assert_eq!(server.requests.lock().unwrap().len(), 1);
        allowed.store(true, Ordering::Release);
        let attempts = std::cell::Cell::new(0);
        let guard = || {
            attempts.set(attempts.get() + 1);
            allowed.load(Ordering::Acquire)
        };
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let cancel = allowed.clone();
        let reset = std::thread::spawn(move || {
            use std::os::fd::AsRawFd;
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = [0; 4096];
            let n = stream.read(&mut bytes).unwrap();
            assert!(n > 0);
            cancel.store(false, Ordering::Release);
            let linger = libc::linger { l_onoff: 1, l_linger: 0 };
            // SAFETY: valid TCP socket and correctly sized live linger value.
            assert_eq!(
                unsafe {
                    libc::setsockopt(
                        stream.as_raw_fd(),
                        libc::SOL_SOCKET,
                        libc::SO_LINGER,
                        (&linger as *const libc::linger).cast(),
                        std::mem::size_of_val(&linger) as libc::socklen_t,
                    )
                },
                0
            );
        });
        assert!(
            client
                .get_answer_guarded(&format!("http://{address}/"), &[("x-auth-key", "synthetic")], 100, &guard)
                .is_err()
        );
        reset.join().unwrap();
        assert_eq!(attempts.get(), 3, "initial admission, first attempt, cancelled retry");
    }
}

/// The actual per-hop credential policy, shared by the transport and fixtures.
pub(crate) fn authorized_redirect(
    base: &str,
    location: &str,
    trusted: &dyn Fn(&str) -> bool,
) -> Result<String, FetchError> {
    let next = resolve_credential_redirect(base, location)?;
    let from = credential_origin(base)?;
    let destination = credential_origin(&next)?;
    if from.starts_with("https://") && destination.starts_with("http://") {
        return Err(FetchError::Insecure("downgrade refused".into()));
    }
    if from != destination && !trusted(&destination) {
        return Err(FetchError::RedirectTrustRequired(destination));
    }
    Ok(next)
}

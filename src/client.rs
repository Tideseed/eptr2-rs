//! The client: login (ticket granting ticket), calls, and parallel calls.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::error::{Error, Result};
use crate::range::{Chunk, split_dates};
use crate::request::{Method, Params, Request, build_request, discontinued};
use crate::schema;

/// eptr2 logs in again this long after a login ...
const TICKET_LIFETIME: u64 = 105 * 60;
/// ... or after this long without a call.
const TICKET_IDLE: u64 = 90 * 60;
/// The ticket file's last-used time is rewritten at most this often.
const TICKET_FILE_TOUCH: u64 = 60;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone)]
struct Ticket {
    tgt: String,
    login_at: u64,
    last_used: u64,
    saved_at: u64,
}

impl Ticket {
    fn fresh(&self) -> bool {
        let t = now();
        t.saturating_sub(self.login_at) < TICKET_LIFETIME
            && t.saturating_sub(self.last_used) < TICKET_IDLE
    }
}

/// Builds a [`Client`].
#[derive(Clone)]
pub struct ClientBuilder {
    username: Option<String>,
    password: Option<String>,
    test_environment: bool,
    base_url: Option<String>,
    auth_url: Option<String>,
    connect_timeout: Duration,
    timeout: Duration,
    ticket_file: Option<PathBuf>,
    max_parallel: usize,
    allow_discontinued: bool,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            username: None,
            password: None,
            test_environment: false,
            base_url: None,
            auth_url: None,
            connect_timeout: Duration::from_secs(10),
            timeout: Duration::from_secs(60),
            ticket_file: None,
            max_parallel: 4,
            allow_discontinued: false,
        }
    }
}

impl ClientBuilder {
    /// The Transparency Platform account (registration e-mail and password).
    pub fn credentials(mut self, username: impl Into<String>, password: impl Into<String>) -> Self {
        self.username = Some(username.into());
        self.password = Some(password.into());
        self
    }

    /// Use EPİAŞ's test environment (`seffaflik-prp`, `giris-prp`).
    pub fn test_environment(mut self, yes: bool) -> Self {
        self.test_environment = yes;
        self
    }

    /// Another Transparency Platform address (default: the schema's `base_url`).
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// Another login address (default: the schema's login URL).
    pub fn auth_url(mut self, url: impl Into<String>) -> Self {
        self.auth_url = Some(url.into());
        self
    }

    /// Time allowed to connect (default 10 s).
    pub fn connect_timeout(mut self, t: Duration) -> Self {
        self.connect_timeout = t;
        self
    }

    /// Time allowed for a whole request (default 60 s).
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }

    /// Keep the ticket in this file between runs, so a new process does not log in again while
    /// the ticket is fresh (a login takes most of a second). The file holds the account name
    /// and the ticket (readable by the owner only on Unix); a ticket of another account or an
    /// expired one is ignored. Off by default.
    pub fn ticket_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.ticket_file = Some(path.into());
        self
    }

    /// Requests sent at the same time by [`Client::call_many`] and [`Client::call_range`]
    /// (default 4; at least 1).
    pub fn max_parallel(mut self, n: usize) -> Self {
        self.max_parallel = n.max(1);
        self
    }

    /// Send requests EPİAŞ no longer serves instead of returning [`Error::Discontinued`]
    /// (default `false`). Since 2027-01-01 EPİAŞ answers 404 for 28 calls, and ignores `org_id`
    /// in `dam-clearing`, `idm-qty`, `bi-long` and `bi-short`: it returns the whole market's
    /// figures, also for past dates.
    pub fn allow_discontinued(mut self, yes: bool) -> Self {
        self.allow_discontinued = yes;
        self
    }

    /// Builds the client. Credentials not given are read from `EPTR_USERNAME` and
    /// `EPTR_PASSWORD`; they are only needed for data calls, not to build requests.
    pub fn build(self) -> Result<Client> {
        let api = &schema::schema().api;
        let username = self
            .username
            .or_else(|| std::env::var("EPTR_USERNAME").ok());
        let password = self
            .password
            .or_else(|| std::env::var("EPTR_PASSWORD").ok());
        let base_url = self.base_url.unwrap_or_else(|| {
            if self.test_environment {
                &api.test_base_url
            } else {
                &api.base_url
            }
            .clone()
        });
        let auth_url = self.auth_url.unwrap_or_else(|| {
            if self.test_environment {
                &api.auth.test_url
            } else {
                &api.auth.url
            }
            .clone()
        });
        let config = ureq::Agent::config_builder()
            .user_agent(concat!("eptr2-rs/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(self.connect_timeout))
            .timeout_global(Some(self.timeout))
            // Error statuses are answers to read (EPİAŞ explains them in the body).
            .http_status_as_error(false)
            .max_idle_connections_per_host(self.max_parallel.max(4))
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .build();
        let client = Client {
            username,
            password,
            base_url,
            auth_url,
            http: ureq::Agent::new_with_config(config),
            ticket: Mutex::new(None),
            ticket_file: self.ticket_file,
            max_parallel: self.max_parallel,
            allow_discontinued: self.allow_discontinued,
        };
        if let Some(t) = client.load_ticket() {
            *client.ticket.lock().unwrap() = Some(t);
        }
        Ok(client)
    }
}

/// A client for the EPİAŞ Transparency Platform.
///
/// ```no_run
/// let eptr = eptr2::Client::from_env()?;
/// let prices = eptr.call("mcp", &eptr2::Params::new()
///     .set("start_date", "2024-07-29")
///     .set("end_date", "2024-07-29"))?;
/// for row in eptr2::items(&prices) {
///     println!("{} {}", row["date"], row["price"]);
/// }
/// # Ok::<(), eptr2::Error>(())
/// ```
pub struct Client {
    username: Option<String>,
    password: Option<String>,
    base_url: String,
    auth_url: String,
    http: ureq::Agent,
    ticket: Mutex<Option<Ticket>>,
    ticket_file: Option<PathBuf>,
    max_parallel: usize,
    allow_discontinued: bool,
}

impl Client {
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// A production client with credentials from `EPTR_USERNAME` and `EPTR_PASSWORD`.
    pub fn from_env() -> Result<Client> {
        ClientBuilder::default().build()
    }

    /// The Transparency Platform address requests go to.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The request a call would send, without network or login. [`Error::Discontinued`] if EPİAŞ
    /// no longer serves it.
    pub fn request(&self, key: &str, params: &Params) -> Result<Request> {
        let req = build_request(key, params, &self.base_url)?;
        if !self.allow_discontinued
            && let Some(notice) = discontinued(&req.key, params)
        {
            return Err(Error::Discontinued {
                key: req.key,
                notice: notice.to_string(),
            });
        }
        Ok(req)
    }

    /// Calls `key` (a call key or alias, see [`crate::list_calls`]) and returns the JSON response.
    /// Records are usually under `items`; [`crate::items`] finds them. A few calls
    /// (`dams-active-water`) answer with one object, which is the record. An answer without
    /// content (HTTP 204, no data yet) is `{}`.
    pub fn call(&self, key: &str, params: &Params) -> Result<Value> {
        let req = self.request(key, params)?;
        self.send(&req)
    }

    /// Calls `key` once per parameter set, up to `max_parallel` at a time, and returns the
    /// responses in the order of `params`. All requests are checked before any is sent; the
    /// first error is returned.
    pub fn call_many(&self, key: &str, params: &[Params]) -> Result<Vec<Value>> {
        let reqs = params
            .iter()
            .map(|p| self.request(key, p))
            .collect::<Result<Vec<_>>>()?;
        self.send_many(&reqs)
    }

    /// Calls `key` over `start_date`..`end_date` of `params` split into chunks (a calendar
    /// month or a number of days), sent in parallel, and returns the records of all answers
    /// in date order. Useful for long ranges: each chunk is a smaller request for EPİAŞ.
    ///
    /// ```no_run
    /// use eptr2::{Chunk, Params};
    /// let eptr = eptr2::Client::from_env()?;
    /// let year = eptr.call_range("rt-gen", &Params::new()
    ///     .set("start_date", "2025-01-01")
    ///     .set("end_date", "2025-12-31"), Chunk::Month)?;
    /// assert_eq!(year.len(), 8760);
    /// # Ok::<(), eptr2::Error>(())
    /// ```
    pub fn call_range(&self, key: &str, params: &Params, chunk: Chunk) -> Result<Vec<Value>> {
        let date = |name: &str| -> Result<String> {
            params
                .get(name)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| Error::MissingParam {
                    key: key.to_string(),
                    param: name.to_string(),
                })
        };
        let (start, end) = (date("start_date")?, date("end_date")?);
        let pieces = split_dates(&start, &end, chunk)?;
        let sets: Vec<Params> = pieces
            .into_iter()
            .map(|(s, e)| params.clone().set("start_date", s).set("end_date", e))
            .collect();
        let answers = self.call_many(key, &sets)?;
        Ok(answers
            .iter()
            .flat_map(|a| crate::items(a).iter().cloned())
            .collect())
    }

    /// Sends a request built by [`Client::request`].
    pub fn send(&self, req: &Request) -> Result<Value> {
        let tgt = self.ticket()?;
        match self.send_once(req, &tgt) {
            // A ticket the platform refuses (e.g. ended early) is renewed once.
            Err(Error::Http { status: 401, .. }) => {
                let tgt = self.renew_ticket(&tgt)?;
                self.send_once(req, &tgt)
            }
            other => other,
        }
    }

    /// Sends requests up to `max_parallel` at a time; answers in the order of `reqs`.
    pub fn send_many(&self, reqs: &[Request]) -> Result<Vec<Value>> {
        if reqs.len() <= 1 || self.max_parallel == 1 {
            return reqs.iter().map(|r| self.send(r)).collect();
        }
        // Log in once before the workers start, so they share one ticket.
        self.ticket()?;
        let next = AtomicUsize::new(0);
        let results: Vec<Mutex<Option<Result<Value>>>> =
            reqs.iter().map(|_| Mutex::new(None)).collect();
        std::thread::scope(|scope| {
            for _ in 0..self.max_parallel.min(reqs.len()) {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= reqs.len() {
                            break;
                        }
                        let res = self.send(&reqs[i]);
                        let failed = res.is_err();
                        *results[i].lock().unwrap() = Some(res);
                        if failed {
                            // Stop handing out work after an error.
                            next.store(reqs.len(), Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        let mut out = Vec::with_capacity(reqs.len());
        for r in results {
            match r.into_inner().unwrap() {
                Some(Ok(v)) => out.push(v),
                Some(Err(e)) => return Err(e),
                None => unreachable!("an error stops the workers before a request is skipped"),
            }
        }
        Ok(out)
    }

    fn send_once(&self, req: &Request, tgt: &str) -> Result<Value> {
        let res = match req.method {
            Method::Get => self.http.get(&req.url).header("TGT", tgt).call(),
            // `send_json` sets Content-Type: application/json.
            Method::Post => self
                .http
                .post(&req.url)
                .header("TGT", tgt)
                .send_json(req.body.as_ref().unwrap_or(&serde_json::Map::new())),
        };
        let mut res = res?;
        let status = res.status().as_u16();
        // No size cap: a long range of some calls is larger than ureq's default 10 MB.
        let bytes = res.body_mut().with_config().read_to_vec()?;
        if status == 204 {
            self.touch_ticket();
            return Ok(Value::Object(serde_json::Map::new()));
        }
        if status != 200 && status != 201 {
            return Err(Error::Http {
                status,
                body: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
        self.touch_ticket();
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// The current ticket, logging in if there is none or it is stale.
    fn ticket(&self) -> Result<String> {
        let mut guard = self.ticket.lock().unwrap();
        if let Some(t) = guard.as_ref()
            && t.fresh()
        {
            return Ok(t.tgt.clone());
        }
        self.login(&mut guard)
    }

    /// A new ticket after `refused` was refused; another thread may have renewed it already.
    fn renew_ticket(&self, refused: &str) -> Result<String> {
        let mut guard = self.ticket.lock().unwrap();
        if let Some(t) = guard.as_ref()
            && t.tgt != refused
            && t.fresh()
        {
            return Ok(t.tgt.clone());
        }
        self.login(&mut guard)
    }

    fn login(&self, slot: &mut Option<Ticket>) -> Result<String> {
        let (Some(user), Some(pass)) = (&self.username, &self.password) else {
            return Err(Error::MissingCredentials);
        };
        let mut res = self
            .http
            .post(&self.auth_url)
            .header("Accept", "text/plain")
            .send_form([("username", user.as_str()), ("password", pass.as_str())])?;
        let status = res.status().as_u16();
        if status != 200 && status != 201 {
            return Err(Error::Login { status });
        }
        let body = res.body_mut().read_to_string()?;
        if !body.trim_start().starts_with("TGT-") {
            return Err(Error::Login { status });
        }
        let t = now();
        let ticket = Ticket {
            tgt: body.trim().to_string(),
            login_at: t,
            last_used: t,
            saved_at: t,
        };
        self.save_ticket(&ticket);
        let tgt = ticket.tgt.clone();
        *slot = Some(ticket);
        Ok(tgt)
    }

    fn touch_ticket(&self) {
        let mut guard = self.ticket.lock().unwrap();
        if let Some(t) = guard.as_mut() {
            t.last_used = now();
            if self.ticket_file.is_some() && t.last_used - t.saved_at >= TICKET_FILE_TOUCH {
                t.saved_at = t.last_used;
                let copy = t.clone();
                drop(guard);
                self.save_ticket(&copy);
            }
        }
    }

    fn save_ticket(&self, t: &Ticket) {
        let (Some(path), Some(user)) = (&self.ticket_file, &self.username) else {
            return;
        };
        let text = format!("{user}\n{}\n{}\n{}\n", t.tgt, t.login_at, t.last_used);
        let tmp = path.with_extension("tmp");
        let written = {
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&tmp)
                    .and_then(|mut f| f.write_all(text.as_bytes()))
            }
            #[cfg(not(unix))]
            {
                std::fs::write(&tmp, &text)
            }
        };
        // A cache: failing to write it only costs a login next time.
        if written.is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    fn load_ticket(&self) -> Option<Ticket> {
        let (path, user) = (self.ticket_file.as_ref()?, self.username.as_ref()?);
        let text = std::fs::read_to_string(path).ok()?;
        let mut lines = text.lines();
        if lines.next()? != user {
            return None;
        }
        let tgt = lines.next()?.to_string();
        let login_at = lines.next()?.parse().ok()?;
        let last_used = lines.next()?.parse().ok()?;
        let t = Ticket {
            tgt,
            login_at,
            last_used,
            saved_at: last_used,
        };
        (t.fresh() && !t.tgt.is_empty()).then_some(t)
    }

    /// Market clearing price (PTF / MCP), hourly, for `start_date`..`end_date` (YYYY-MM-DD).
    pub fn mcp(&self, start_date: &str, end_date: &str) -> Result<Vec<Value>> {
        self.records("mcp", start_date, end_date)
    }

    /// System marginal price (SMF / SMP), hourly.
    pub fn smp(&self, start_date: &str, end_date: &str) -> Result<Vec<Value>> {
        self.records("smp", start_date, end_date)
    }

    /// Real-time consumption, hourly.
    pub fn rt_cons(&self, start_date: &str, end_date: &str) -> Result<Vec<Value>> {
        self.records("rt-cons", start_date, end_date)
    }

    /// Real-time generation by source, hourly.
    pub fn rt_gen(&self, start_date: &str, end_date: &str) -> Result<Vec<Value>> {
        self.records("rt-gen", start_date, end_date)
    }

    /// Demand forecast (load plan), hourly.
    pub fn load_plan(&self, start_date: &str, end_date: &str) -> Result<Vec<Value>> {
        self.records("load-plan", start_date, end_date)
    }

    fn records(&self, key: &str, start_date: &str, end_date: &str) -> Result<Vec<Value>> {
        let params = Params::new()
            .set("start_date", start_date)
            .set("end_date", end_date);
        let res = self.call(key, &params)?;
        Ok(crate::items(&res).to_vec())
    }
}

// Debug without the password or the ticket, so logging a client does not leak them.
impl std::fmt::Debug for ClientBuilder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("test_environment", &self.test_environment)
            .field("base_url", &self.base_url)
            .field("auth_url", &self.auth_url)
            .field("connect_timeout", &self.connect_timeout)
            .field("timeout", &self.timeout)
            .field("ticket_file", &self.ticket_file)
            .field("max_parallel", &self.max_parallel)
            .field("allow_discontinued", &self.allow_discontinued)
            .finish()
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let logged_in = self.ticket.lock().map(|t| t.is_some()).unwrap_or(false);
        f.debug_struct("Client")
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("base_url", &self.base_url)
            .field("auth_url", &self.auth_url)
            .field("logged_in", &logged_in)
            .field("ticket_file", &self.ticket_file)
            .field("max_parallel", &self.max_parallel)
            .field("allow_discontinued", &self.allow_discontinued)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// The login service's answer can repeat the password, so no error shows it.
    #[test]
    fn login_errors_hide_the_answer() {
        for status in ["500 Internal Server Error", "401 Unauthorized", "200 OK"] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/tickets", server.local_addr().unwrap());
            let answering = std::thread::spawn(move || {
                let (mut s, _) = server.accept().unwrap();
                let mut got = Vec::new();
                let mut buf = [0; 1024];
                while !got.windows(7).any(|w| w == b"hunter2") {
                    match s.read(&mut buf).unwrap() {
                        0 => break,
                        n => got.extend_from_slice(&buf[..n]),
                    }
                }
                let body = "cannot cast [password=hunter2]";
                write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            let mut client = Client::builder()
                .credentials("me@example.com", "hunter2")
                .build()
                .unwrap();
            client.auth_url = url;
            let e = client.login(&mut None).unwrap_err();
            answering.join().unwrap();
            assert!(matches!(e, Error::Login { .. }), "{status}: {e:?}");
            assert!(!format!("{e} {e:?}").contains("hunter2"), "{status}");
        }
    }

    /// EPİAŞ answers 204 without a body when it has no data yet.
    #[test]
    fn no_content_is_an_empty_object() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        let answering = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut got = Vec::new();
            let mut buf = [0; 1024];
            while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut buf).unwrap() {
                    0 => break,
                    n => got.extend_from_slice(&buf[..n]),
                }
            }
            write!(s, "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").unwrap();
        });
        let client = Client::builder().base_url(base).build().unwrap();
        let req = client.request("dams-active-water", &Params::new()).unwrap();
        let answer = client.send_once(&req, "TGT-x").unwrap();
        answering.join().unwrap();
        assert_eq!(answer, serde_json::json!({}));
        assert!(crate::items(&answer).is_empty());
    }
}

//! The client: login (ticket granting ticket) and calls.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::error::{Error, Result};
use crate::request::{Method, Params, Request, build_request};
use crate::schema;

/// eptr2 logs in again this long after a login ...
const TICKET_LIFETIME: Duration = Duration::from_secs(105 * 60);
/// ... or after this long without a call.
const TICKET_IDLE: Duration = Duration::from_secs(90 * 60);

struct Ticket {
    tgt: String,
    login_at: Instant,
    last_used: Instant,
}

impl Ticket {
    fn fresh(&self) -> bool {
        self.login_at.elapsed() < TICKET_LIFETIME && self.last_used.elapsed() < TICKET_IDLE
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
        let http = reqwest::blocking::Client::builder()
            .user_agent(concat!("eptr2-rs/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(self.connect_timeout)
            .timeout(self.timeout)
            .build()?;
        Ok(Client {
            username,
            password,
            base_url,
            auth_url,
            http,
            ticket: Mutex::new(None),
        })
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
    http: reqwest::blocking::Client,
    ticket: Mutex<Option<Ticket>>,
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

    /// The request a call would send, without network or login.
    pub fn request(&self, key: &str, params: &Params) -> Result<Request> {
        build_request(key, params, &self.base_url)
    }

    /// Calls `key` (a call key or alias, see [`crate::list_calls`]) and returns the JSON response.
    /// Records are usually under `items`; [`crate::items`] finds them.
    pub fn call(&self, key: &str, params: &Params) -> Result<Value> {
        let req = self.request(key, params)?;
        self.send(&req)
    }

    /// Sends a request built by [`Client::request`].
    pub fn send(&self, req: &Request) -> Result<Value> {
        let tgt = self.ticket(false)?;
        match self.send_once(req, &tgt) {
            // A ticket the platform refuses (e.g. ended early) is renewed once.
            Err(Error::Http { status: 401, .. }) => {
                let tgt = self.ticket(true)?;
                self.send_once(req, &tgt)
            }
            other => other,
        }
    }

    fn send_once(&self, req: &Request, tgt: &str) -> Result<Value> {
        // `.json` sets Content-Type: application/json; GET calls go without a body.
        let builder = match req.method {
            Method::Get => self.http.get(&req.url),
            Method::Post => self.http.post(&req.url).json(&req.body),
        };
        let res = builder.header("TGT", tgt).send()?;
        let status = res.status().as_u16();
        let text = res.text()?;
        if status != 200 && status != 201 {
            return Err(Error::Http { status, body: text });
        }
        if let Some(t) = self.ticket.lock().unwrap().as_mut() {
            t.last_used = Instant::now();
        }
        Ok(serde_json::from_str(&text)?)
    }

    fn ticket(&self, force: bool) -> Result<String> {
        let mut guard = self.ticket.lock().unwrap();
        if let Some(t) = guard.as_ref()
            && !force
            && t.fresh()
        {
            return Ok(t.tgt.clone());
        }
        let (Some(user), Some(pass)) = (&self.username, &self.password) else {
            return Err(Error::MissingCredentials);
        };
        let res = self
            .http
            .post(&self.auth_url)
            .header("Accept", "text/plain")
            .form(&[("username", user.as_str()), ("password", pass.as_str())])
            .send()?;
        let status = res.status().as_u16();
        let body = res.text()?;
        if status != 200 && status != 201 {
            return Err(Error::Login { status, body });
        }
        let tgt = body.trim().to_string();
        let now = Instant::now();
        *guard = Some(Ticket {
            tgt: tgt.clone(),
            login_at: now,
            last_used: now,
        });
        Ok(tgt)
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
            .finish()
    }
}

# Changelog

## 0.2.0 (2027-01-01)

**Per-organization data: do not use 0.1.0.** Since 2027-01-01 EPİAŞ ignores `org_id` in
`dam-clearing`, `idm-qty`, `bi-long` and `bi-short` and answers with the whole market's figures,
also for past dates. 0.1.0 returns them as if they were the organization's.

- Requests EPİAŞ stopped serving on 2027-01-01 (the four calls above with `org_id`, and 28 removed
  calls) return the new `Error::Discontinued` and are not sent.
  `ClientBuilder::allow_discontinued(true)` sends them anyway; `discontinued(key, &params)` and
  `describe(key).discontinued` tell which they are.
- Schema of eptr2 1.5.0: 246 calls. New: `kgtp`, `bi-public-private`, `installed-capacity`,
  `hydro-installed-capacity`, `hydro-installed-capacity-pp-list`, `storage-capacity`,
  `storage-org-list`, `dams-active-water`, `dams-water-energy`, `ng-domestic-consumption`.
- An answer without content (HTTP 204, no data yet) is `{}` instead of an error.

- `Client::call_range(key, &params, Chunk::Month | Chunk::Days(n))` splits `start_date`..`end_date`
  into chunks, sends them in parallel and returns the records in date order. EPİAŞ also refuses
  long ranges for some calls (`rt-gen`: at most 3 months), which this handles. Measured: a year of
  `rt-gen` in 5.5 s with 6 requests at a time, against 22 s one by one; a quarter in 3.0 s against
  8.9 s as one request.
- `Client::call_many(key, &[Params])` and `Client::send_many(&[Request])`: several requests in
  parallel, answers in order. `ClientBuilder::max_parallel(n)` (default 4).
- `ClientBuilder::ticket_file(path)` keeps the ticket between runs: a new process skips the login
  while the ticket is fresh (269 ms against 773 ms for the first call). Off by default.
- HTTP client: `ureq` instead of `reqwest` (39 crates in the dependency tree instead of 141, no
  tokio runtime, so the client also works when called from async code). TLS still verifies with
  the operating system's certificate store. `Error::Transport` now wraps `ureq::Error`.
- `Error::Login` no longer carries the login service's answer: EPİAŞ's test login has repeated the
  password in an error. A login answer without a ticket is now an error too.
- Responses are parsed from bytes; `search` folds each call's text once (about 4 µs per search
  instead of 600 µs).

## 0.1.0 (2026-12-19)

First version.

- `Client` with login (ticket granting ticket), renewed 1 h 45 min after a login, after 90 minutes
  without a call, or once when the platform refuses it (HTTP 401). Production or EPİAŞ's test
  environment; credentials from `EPTR_USERNAME` / `EPTR_PASSWORD` or the builder.
- `Client::call(key, &Params)` for all 236 calls of eptr2, with eptr2's call keys, aliases and
  parameter names; requests are built from the embedded eptr2 schema (format 2.1, eptr2 1.4.3)
  and checked against the bodies eptr2 (Python) sends for every call (all parameters, required
  only, and required defaults left out).
- Unknown parameters, missing required parameters and malformed values are errors before any
  request is sent.
- Helpers `mcp`, `smp`, `rt_cons`, `rt_gen`, `load_plan`; `items` for a response's records.
- Discovery without credentials: `list_calls`, `search`, `describe`, `schema()`.

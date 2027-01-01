# eptr2 (Rust) for AI Agents

Rust client for the EPİAŞ Transparency Platform, sister of the eptr2 Python library
(<https://github.com/Tideseed/eptr2>). Its AGENTS.md is the reference for the domain (call keys,
Turkish abbreviations, parameters); this crate uses the same keys and parameter names.

## Layout

- `schema/eptr2_api_schema.json`: the eptr2 schema (format 2.2), embedded with `include_str!`.
  Single source of truth: calls, parameters, EPİAŞ field names, fixed parameters, body extras.
- `src/schema.rs`: schema types and discovery (`list_calls`, `search`, `describe`, `resolve`).
- `src/request.rs`: `Params`, `build_request` (no network): value encoding, defaults, checks.
- `src/client.rs`: `Client`: login, ticket renewal and optional ticket file, sending (ureq),
  parallel sending (`call_many`, `call_range`), helpers.
- `src/range.rs`: splitting date ranges into months or n days (no date library).
- `tests/fixtures/python_bodies.json`: the bodies eptr2 (Python) sends for every call (all
  parameters, required only, and required parameters with a default left out). `tests/python_parity.rs` must stay green.

## Rules

- Do not edit the schema by hand. Refresh it with `scripts/update_schema.sh ../eptr2`, which also
  regenerates the parity fixture, then `cargo test`.
- Request behaviour follows eptr2 (Python), with deliberate differences: unknown parameters are
  errors (eptr2 warns by default) and a missing required parameter without a default is an error
  (eptr2 sends null). Values outside a parameter's `enum` are errors in both.
- Requests with a `discontinued` entry are refused in `Client::request` and the calls, not in `build_request`, which the
  parity test runs for every call. The override is `ClientBuilder::allow_discontinued` only (no environment variable).
- Live tests are `#[ignore]` and read `EPTR_USERNAME` / `EPTR_PASSWORD`: `cargo test -- --ignored`.
- Never commit credentials or tokens. Publishing to crates.io is permanent: maintainers only.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

# Changelog

## 0.1.0 (unreleased)

First version.

- `Client` with login (ticket granting ticket), renewed 1 h 45 min after a login, after 90 minutes
  without a call, or once when the platform refuses it (HTTP 401). Production or EPİAŞ's test
  environment; credentials from `EPTR_USERNAME` / `EPTR_PASSWORD` or the builder.
- `Client::call(key, &Params)` for all 236 calls of eptr2, with eptr2's call keys, aliases and
  parameter names; requests are built from the embedded eptr2 schema (format 2.1, eptr2 1.4.3.dev2)
  and checked against the bodies eptr2 (Python) sends for every call (all parameters, required
  only, and required defaults left out).
- Unknown parameters, missing required parameters and malformed values are errors before any
  request is sent.
- Helpers `mcp`, `smp`, `rt_cons`, `rt_gen`, `load_plan`; `items` for a response's records.
- Discovery without credentials: `list_calls`, `search`, `describe`, `schema()`.

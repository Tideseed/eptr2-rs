# eptr2 (Rust)

A Rust client for the [EPİAŞ Transparency Platform](https://seffaflik.epias.com.tr/): Turkish
electricity and natural gas market data (prices, consumption, generation, day-ahead, intraday and
balancing markets, bilateral contracts, natural gas).

It is the Rust sister of the [eptr2 Python library](https://github.com/Tideseed/eptr2): the same
246 calls, call keys and parameter names, built from the same machine-readable schema. Every
call's request is checked against what eptr2 (Python) sends.

eptr2 powers many energy professionals' infrastructure, including [Robokami P1](https://p1.robokami.com).

> **Early version (0.2).** The API may change before 1.0.

## Install

```bash
cargo add eptr2
```

## Credentials

Register for a Transparency Platform account at
<https://kayit.epias.com.tr/epias-transparency-platform-registration-form>, then set
`EPTR_USERNAME` (the registration e-mail) and `EPTR_PASSWORD`, or pass them to the builder:

```rust
let eptr = eptr2::Client::builder()
    .credentials("you@example.com", "password")
    .build()?;
```

## Usage

```rust
use eptr2::{Client, Params};

let eptr = Client::from_env()?;

// Market clearing price (PTF/MCP), hourly
for row in eptr.mcp("2024-07-29", "2024-07-29")? {
    println!("{} {}", row["date"], row["price"]);
}

// Any call by key, with eptr2's parameter names
let res = eptr.call("rt-gen", &Params::new()
    .set("start_date", "2024-07-29")
    .set("end_date", "2024-07-29")
    .set("pp_id", 123))?;
for row in eptr2::items(&res) {
    println!("{row}");
}
```

Responses are `serde_json::Value`, as EPİAŞ sends them; `eptr2::items` gives the records.
Helpers: `mcp`, `smp`, `rt_cons`, `rt_gen`, `load_plan`.

### Finding calls (no credentials needed)

```rust
let keys = eptr2::list_calls();              // all 246 call keys
let found = eptr2::search("dengesizlik");    // English or Turkish
let mcp = eptr2::describe("ptf").unwrap();   // aliases resolve: ptf -> mcp
println!("{}: {:?}", mcp.title.en, mcp.required_params);
```

The Python library's docs list every call with its parameters:
<https://tideseed.github.io/eptr2/>.

### Checks before sending

Parameters are checked before any request: an unknown parameter (for example a misspelled
`ppID` that would otherwise widen the query), a missing required parameter, a day not written
as `YYYY-MM-DD` or a value outside a parameter's allowed values is an error. `Client::request`
shows the request a call would send, without network.

### Data EPİAŞ stopped serving on 2027-01-01

EPİAŞ removed 28 calls (`mms`, outages, dams and others) and ignores `org_id` in `dam-clearing`,
`idm-qty`, `bi-long` and `bi-short`: it answers with the whole market's figures, also for past
dates. These requests return `Error::Discontinued`, with the alternative if there is one, and are
not sent. `eptr2::discontinued(key, &params)` checks one without a client;
`ClientBuilder::allow_discontinued(true)` sends them anyway.

**Version 0.1.0 does not stop them: it returns market totals as if they were the organization's.**

### Long ranges and parallel requests

```rust
use eptr2::{Chunk, Params};

let eptr = eptr2::Client::builder().max_parallel(6).build()?;
// rt-gen accepts at most 3 months per request; a year as 12 monthly requests, 6 at a time
let year = eptr.call_range("rt-gen", &Params::new()
    .set("start_date", "2025-01-01")
    .set("end_date", "2025-12-31"), Chunk::Month)?;
```

`call_range` returns the records of all chunks in date order. `call_many` sends any list of
parameter sets in parallel.

### Keeping the ticket between runs

```rust
let eptr = eptr2::Client::builder().ticket_file(".eptr2-rs-tgt").build()?;
```

A new process then skips the login (most of a second) while the ticket is fresh. Keep the file
out of version control.

### Test environment

```rust
let eptr = eptr2::Client::builder().test_environment(true).build()?;
```

## License

Apache-2.0. Maintained by [Tideseed](https://github.com/Tideseed).

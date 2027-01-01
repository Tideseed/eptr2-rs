//! # eptr2
//!
//! A Rust client for the [EPİAŞ Transparency Platform](https://seffaflik.epias.com.tr/):
//! Turkish electricity and natural gas market data. It covers the same 246 calls as the
//! [eptr2 Python library](https://github.com/Tideseed/eptr2) and builds its requests from the
//! same machine-readable schema, embedded in the crate.
//!
//! ```no_run
//! use eptr2::{Client, Params};
//!
//! // EPTR_USERNAME and EPTR_PASSWORD: your Transparency Platform account
//! let eptr = Client::from_env()?;
//!
//! // Helpers for the most used calls
//! for row in eptr.mcp("2024-07-29", "2024-07-29")? {
//!     println!("{} {}", row["date"], row["price"]);
//! }
//!
//! // Any call by key, with eptr2's parameter names
//! let res = eptr.call("rt-gen", &Params::new()
//!     .set("start_date", "2024-07-29")
//!     .set("end_date", "2024-07-29"))?;
//! println!("{} rows", eptr2::items(&res).len());
//! # Ok::<(), eptr2::Error>(())
//! ```
//!
//! EPİAŞ stopped serving some data on 2027-01-01. Those requests return
//! [`Error::Discontinued`] and are not sent; see [`ClientBuilder::allow_discontinued`].
//!
//! Discovery needs no credentials:
//!
//! ```
//! assert_eq!(eptr2::list_calls().len(), 246);
//! assert!(eptr2::search("imbalance").contains(&"mcp-smp-imb"));
//! let mcp = eptr2::describe("ptf").unwrap(); // aliases resolve
//! assert_eq!(mcp.required_params, ["start_date", "end_date"]);
//! ```

mod client;
mod error;
mod range;
mod request;
pub mod schema;

pub use client::{Client, ClientBuilder};
pub use error::{Error, Result};
pub use range::{Chunk, split_dates};
pub use request::{Method, Params, Request, build_request, discontinued};
pub use schema::{describe, list_calls, search};

use serde_json::Value;

/// The records of a response: its `items` array, or else its first array field
/// (a few calls use another key, e.g. `installedCapacities`). Empty if there is none.
pub fn items(response: &Value) -> &[Value] {
    if let Some(Value::Array(a)) = response.get("items") {
        return a;
    }
    if let Value::Object(m) = response
        && let Some(a) = m.values().find_map(Value::as_array)
    {
        return a;
    }
    if let Value::Array(a) = response {
        return a;
    }
    &[]
}

/// The eptr2 (Python) version whose schema this crate embeds.
pub fn schema_eptr2_version() -> &'static str {
    &schema::schema().eptr2_version
}

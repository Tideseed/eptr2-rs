//! Building requests from the schema, without network.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::schema::{self, ParamSpec};

/// Parameters of a call, by their eptr2 names (`start_date`, `pp_id`, ...).
///
/// ```
/// use eptr2::Params;
/// let p = Params::new().set("start_date", "2024-07-29").set("end_date", "2024-07-29");
/// assert_eq!(p.get("start_date").unwrap(), "2024-07-29");
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params(BTreeMap<String, Value>);

impl Params {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds or replaces a parameter.
    pub fn set(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.0.insert(name.into(), value.into());
        self
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.0.iter()
    }
}

impl<K: Into<String>, V: Into<Value>> FromIterator<(K, V)> for Params {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Params(
            iter.into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        )
    }
}

impl From<Map<String, Value>> for Params {
    fn from(map: Map<String, Value>) -> Self {
        Params(map.into_iter().collect())
    }
}

/// HTTP method of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// A request ready to send: what eptr2 would send for a call and parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// The call key (an alias resolved).
    pub key: String,
    pub method: Method,
    pub url: String,
    /// The JSON body; `None` for GET calls.
    pub body: Option<Map<String, Value>>,
}

fn invalid(param: &str, reason: impl Into<String>) -> Error {
    Error::InvalidParam {
        param: param.to_string(),
        reason: reason.into(),
    }
}

fn is_iso_day(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if !(digits(0..4) && digits(5..7) && digits(8..10)) {
        return false;
    }
    let month: u32 = s[5..7].parse().unwrap_or(0);
    let day: u32 = s[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// The value sent for one parameter.
pub(crate) fn encode(name: &str, spec: &ParamSpec, value: &Value) -> Result<Value> {
    let out = match spec.kind.as_str() {
        "date" => match value.as_str() {
            Some(s) if is_iso_day(s) => Value::String(format!("{s}T00:00:00+03:00")),
            _ => {
                return Err(invalid(
                    name,
                    format!("expected a day as YYYY-MM-DD, got {value}"),
                ));
            }
        },
        "datetime" => match value {
            Value::String(_) => value.clone(),
            _ => {
                return Err(invalid(
                    name,
                    "expected an ISO 8601 date and time with offset",
                ));
            }
        },
        "integer" => match value {
            Value::Number(n) if n.is_i64() || n.is_u64() => value.clone(),
            Value::String(s) => match s.trim().parse::<i64>() {
                Ok(n) => Value::from(n),
                Err(_) => return Err(invalid(name, format!("expected an integer, got {value}"))),
            },
            _ => return Err(invalid(name, format!("expected an integer, got {value}"))),
        },
        "boolean" => match value {
            Value::Bool(_) => value.clone(),
            _ => {
                return Err(invalid(
                    name,
                    format!("expected true or false, got {value}"),
                ));
            }
        },
        "array" => {
            let items: Vec<Value> = match value {
                Value::Array(a) => a.clone(),
                Value::String(_) | Value::Number(_) => vec![value.clone()],
                _ => return Err(invalid(name, "expected a list of ids")),
            };
            if let Some(max) = spec.max_items
                && items.len() > max
            {
                return Err(invalid(
                    name,
                    format!("at most {max} items, got {}", items.len()),
                ));
            }
            let strings = items
                .into_iter()
                .map(|v| match v {
                    Value::String(s) => Ok(Value::String(s)),
                    Value::Number(n) => Ok(Value::String(n.to_string())),
                    other => Err(invalid(name, format!("list items are ids, got {other}"))),
                })
                .collect::<Result<Vec<_>>>()?;
            Value::Array(strings)
        }
        _ => match value {
            Value::String(_) => value.clone(),
            _ => return Err(invalid(name, format!("expected a string, got {value}"))),
        },
    };
    if let (Some(allowed), Some(s)) = (&spec.allowed, out.as_str())
        && !allowed.iter().any(|a| a == s)
    {
        return Err(invalid(
            name,
            format!("expected one of {allowed:?}, got '{s}'"),
        ));
    }
    Ok(out)
}

fn unknown_call(key: &str) -> Error {
    let close: Vec<&str> = schema::list_calls()
        .into_iter()
        .filter(|k| k.contains(key) || key.contains(k))
        .take(5)
        .collect();
    let hint = if close.is_empty() {
        String::new()
    } else {
        format!("; did you mean: {}", close.join(", "))
    };
    Error::UnknownCall {
        key: key.to_string(),
        hint,
    }
}

/// Builds the request for a call, the way eptr2 (Python) does, against `base_url`.
///
/// It does not check whether EPİAŞ still serves the request; [`Client::request`](crate::Client::request)
/// and the calls do (see [`discontinued`]).
pub fn build_request(key: &str, params: &Params, base_url: &str) -> Result<Request> {
    let s = schema::schema();
    let key = schema::resolve(key);
    let ep = s.endpoints.get(key).ok_or_else(|| unknown_call(key))?;
    let fields = &ep.request.fields;

    for (name, _) in params.iter() {
        if !fields.contains_key(name) {
            return Err(Error::UnknownParam {
                key: key.to_string(),
                param: name.clone(),
                accepted: fields.keys().cloned().collect(),
            });
        }
    }

    let mut body = Map::new();
    for (name, label) in fields {
        let spec = s
            .parameters
            .get(name)
            .ok_or_else(|| invalid(name, "not described in the schema"))?;
        let value = match params.get(name) {
            Some(Value::Null) | None => {
                if !ep.required_params.contains(name) {
                    continue;
                }
                match &spec.default {
                    Some(d) => d.clone(),
                    None => {
                        return Err(Error::MissingParam {
                            key: key.to_string(),
                            param: name.clone(),
                        });
                    }
                }
            }
            Some(v) => v.clone(),
        };
        let sent = encode(name, spec, &value)?;
        for field in label.fields() {
            body.insert(field.to_string(), sent.clone());
        }
    }
    for fixed in ep.request.fixed_params.values() {
        body.insert(fixed.field.clone(), fixed.value.clone());
    }
    for (k, v) in &ep.request.body_extras {
        body.insert(k.clone(), v.clone());
    }

    let method = if ep.call_method.eq_ignore_ascii_case("GET") {
        Method::Get
    } else {
        Method::Post
    };
    Ok(Request {
        key: key.to_string(),
        method,
        url: format!("{}/{}", base_url.trim_end_matches('/'), ep.call_path),
        body: match method {
            Method::Get => None,
            Method::Post => Some(body),
        },
    })
}

/// Why EPİAŞ no longer serves this request, or `None` if it does (or if the call is unknown).
///
/// ```
/// use eptr2::{Params, discontinued};
/// let day = Params::new().set("start_date", "2026-12-01").set("end_date", "2026-12-01");
/// assert!(discontinued("idm-qty", &day).is_none());
/// assert!(discontinued("idm-qty", &day.set("org_id", 123)).is_some());
/// ```
pub fn discontinued(key: &str, params: &Params) -> Option<&'static str> {
    let gone = schema::describe(key)?.discontinued.as_ref()?;
    let applies = match &gone.when_params {
        None => true,
        Some(names) => names
            .iter()
            .any(|n| params.get(n).is_some_and(|v| !v.is_null())),
    };
    applies.then_some(gone.notice.as_str())
}

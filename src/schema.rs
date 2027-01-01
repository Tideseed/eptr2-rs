//! The eptr2 API schema: every call, its parameters and how its request is built.
//!
//! The schema is the one the eptr2 Python library generates (`eptr2 schema`), embedded at
//! build time, so discovery needs no network or credentials.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Map, Value};

const SCHEMA_JSON: &str = include_str!("../schema/eptr2_api_schema.json");

/// A text in English and Turkish.
#[derive(Debug, Clone, Deserialize)]
pub struct Bilingual {
    pub en: String,
    pub tr: String,
}

/// An EPİAŞ field name, or several fields that get the same value (`se_date`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Label {
    One(String),
    Many(Vec<String>),
}

impl Label {
    pub fn fields(&self) -> Vec<&str> {
        match self {
            Label::One(s) => vec![s.as_str()],
            Label::Many(v) => v.iter().map(String::as_str).collect(),
        }
    }
}

/// A parameter: its EPİAŞ field name, type, default and allowed values.
#[derive(Debug, Clone, Deserialize)]
pub struct ParamSpec {
    pub label: Label,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default, rename = "enum")]
    pub allowed: Option<Vec<String>>,
    #[serde(default)]
    pub items: Option<String>,
    #[serde(default)]
    pub max_items: Option<usize>,
    #[serde(default)]
    pub note: Option<String>,
}

/// A parameter the client sets itself.
#[derive(Debug, Clone, Deserialize)]
pub struct FixedParam {
    pub field: String,
    pub value: Value,
}

/// How one call's request is built.
#[derive(Debug, Clone, Deserialize)]
pub struct RequestSpec {
    /// The parameters a caller gives, with their EPİAŞ field names in this call.
    pub fields: BTreeMap<String, Label>,
    #[serde(default)]
    pub fixed_params: BTreeMap<String, FixedParam>,
    #[serde(default)]
    pub body_extras: Map<String, Value>,
}

/// Why and when EPİAŞ no longer serves a call.
#[derive(Debug, Clone, Deserialize)]
pub struct Discontinued {
    /// The day it stopped (YYYY-MM-DD).
    pub since: String,
    /// `removed` (the call is gone) or `ignored` (the parameters in `when_params` are ignored
    /// and unfiltered data is returned).
    pub effect: String,
    /// Only requests with one of these parameters are affected; `None` means every request.
    #[serde(default)]
    pub when_params: Option<Vec<String>>,
    /// What to use instead, if there is something.
    #[serde(default)]
    pub alternative: Option<String>,
    /// The explanation, with the alternative.
    pub notice: String,
}

/// One call (endpoint).
#[derive(Debug, Clone, Deserialize)]
pub struct Endpoint {
    pub call_method: String,
    pub call_path: String,
    pub category: String,
    pub title: Bilingual,
    pub desc: Bilingual,
    pub required_params: Vec<String>,
    pub optional_params: Vec<String>,
    pub request: RequestSpec,
    /// The page of this data on the Transparency Platform website, if it has one.
    #[serde(default)]
    pub url: Option<String>,
    /// Set for calls affected by the 2027 change of the Transparency list.
    #[serde(default)]
    pub publication_change: Option<Value>,
    /// Set for calls EPİAŞ no longer serves, wholly or with some parameters.
    #[serde(default)]
    pub discontinued: Option<Discontinued>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthSpec {
    pub url: String,
    pub test_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiSpec {
    pub base_url: String,
    pub test_base_url: String,
    pub auth: AuthSpec,
}

/// The whole schema.
#[derive(Debug, Clone, Deserialize)]
pub struct Schema {
    pub schema_format_version: String,
    /// The eptr2 (Python) version the schema was generated from.
    pub eptr2_version: String,
    pub api: ApiSpec,
    pub parameters: BTreeMap<String, ParamSpec>,
    pub endpoints: BTreeMap<String, Endpoint>,
    pub aliases: BTreeMap<String, String>,
}

/// The embedded schema.
pub fn schema() -> &'static Schema {
    static SCHEMA: OnceLock<Schema> = OnceLock::new();
    SCHEMA
        .get_or_init(|| serde_json::from_str(SCHEMA_JSON).expect("embedded eptr2 schema is valid"))
}

/// The call key an alias stands for (`ptf` is `mcp`), or the key itself.
pub fn resolve(key: &str) -> &str {
    let s = schema();
    match s.aliases.get(key) {
        Some(target) => target.as_str(),
        None => s
            .endpoints
            .get_key_value(key)
            .map(|(k, _)| k.as_str())
            .unwrap_or(key),
    }
}

/// One call, by key or alias.
pub fn describe(key: &str) -> Option<&'static Endpoint> {
    schema().endpoints.get(resolve(key))
}

/// All call keys, sorted.
pub fn list_calls() -> Vec<&'static str> {
    schema().endpoints.keys().map(String::as_str).collect()
}

fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            '\u{307}' => None,
            'ı' => Some('i'),
            'ğ' => Some('g'),
            'ü' => Some('u'),
            'ş' => Some('s'),
            'ö' => Some('o'),
            'ç' => Some('c'),
            c => Some(c),
        })
        .collect()
}

/// Calls whose key, category, title or description (English or Turkish) contain every word of
/// `query`, case and Turkish letters ignored.
pub fn search(query: &str) -> Vec<&'static str> {
    // Each call's searchable text, folded once.
    static INDEX: OnceLock<Vec<(&'static str, String)>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        schema()
            .endpoints
            .iter()
            .map(|(key, e)| {
                let text = format!(
                    "{key} {} {} {} {} {}",
                    e.category, e.title.en, e.title.tr, e.desc.en, e.desc.tr
                );
                (key.as_str(), fold(&text))
            })
            .collect()
    });
    let words: Vec<String> = query.split_whitespace().map(fold).collect();
    index
        .iter()
        .filter(|(_, text)| words.iter().all(|w| text.contains(w.as_str())))
        .map(|(k, _)| *k)
        .collect()
}

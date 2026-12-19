//! The requests this crate builds match what eptr2 (Python) sends, for every call.
//! Fixture: tests/fixtures/python_bodies.json, generated from eptr2 with its transport stubbed.

use eptr2::{Method, Params, build_request};
use serde_json::Value;

const BASE: &str = "https://seffaflik.epias.com.tr";

#[test]
fn every_call_matches_python() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/python_bodies.json")).unwrap();
    assert_eq!(fixture["eptr2_version"], eptr2::schema_eptr2_version());
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 2 * eptr2::list_calls().len());
    assert!(cases.iter().any(|c| c["case"] == "defaults"));
    let mut failures = Vec::new();
    for case in cases {
        let key = case["key"].as_str().unwrap();
        let params = Params::from(case["params"].as_object().unwrap().clone());
        let req = match build_request(key, &params, BASE) {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{key} ({}): {e}", case["case"]));
                continue;
            }
        };
        let method = if req.method == Method::Get {
            "GET"
        } else {
            "POST"
        };
        let body = Value::Object(req.body.clone().unwrap_or_default());
        if method != case["method"] || body != case["body"] {
            failures.push(format!(
                "{key} ({}): {method} {body} != {} {}",
                case["case"], case["method"], case["body"]
            ));
        }
        let path = eptr2::describe(key).unwrap().call_path.clone();
        assert_eq!(req.url, format!("{BASE}/{path}"));
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

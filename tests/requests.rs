use eptr2::{Error, Params, build_request};
use serde_json::json;

const BASE: &str = "https://seffaflik.epias.com.tr";

fn day() -> Params {
    Params::new()
        .set("start_date", "2024-07-29")
        .set("end_date", "2024-07-29")
}

#[test]
fn alias_resolves() {
    let r = build_request("ptf", &day(), BASE).unwrap();
    assert_eq!(r.key, "mcp");
    assert_eq!(r.body.unwrap()["startDate"], "2024-07-29T00:00:00+03:00");
}

#[test]
fn unknown_parameter_is_refused() {
    // A misspelled filter must not silently widen the query.
    let err = build_request("rt-gen", &day().set("ppID", 7), BASE).unwrap_err();
    assert!(
        matches!(err, Error::UnknownParam { ref param, .. } if param == "ppID"),
        "{err}"
    );
}

#[test]
fn unknown_call_suggests() {
    let err = build_request("mcp-smp", &day(), BASE).unwrap_err();
    assert!(err.to_string().contains("mcp-smp-imb"), "{err}");
}

#[test]
fn missing_required_without_default() {
    let err =
        build_request("mcp", &Params::new().set("start_date", "2024-07-29"), BASE).unwrap_err();
    assert!(matches!(err, Error::MissingParam { ref param, .. } if param == "end_date"));
}

#[test]
fn bad_values() {
    for (params, what) in [
        (
            Params::new()
                .set("start_date", "29.07.2024")
                .set("end_date", "2024-07-29"),
            "start_date",
        ),
        (day().set("pp_id", "x7"), "pp_id"),
    ] {
        let err = build_request("rt-gen", &params, BASE).unwrap_err();
        assert!(
            matches!(err, Error::InvalidParam { ref param, .. } if param == what),
            "{err}"
        );
    }
    // Values outside the schema's enum
    let err = build_request("congestion-cost", &day().set("price_type", "PTF"), BASE).unwrap_err();
    assert!(err.to_string().contains("expected one of"), "{err}");
}

#[test]
fn ids_as_strings_and_numbers() {
    let a = build_request("rt-gen", &day().set("pp_id", 7), BASE).unwrap();
    let b = build_request("rt-gen", &day().set("pp_id", "7"), BASE).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.body.unwrap()["powerPlantId"], json!(7));
}

#[test]
fn get_calls_have_no_body() {
    let get = eptr2::list_calls()
        .into_iter()
        .find(|k| eptr2::describe(k).unwrap().call_method == "GET")
        .unwrap();
    assert!(
        build_request(get, &Params::new(), BASE)
            .unwrap()
            .body
            .is_none()
    );
}

#[test]
fn client_needs_no_credentials_to_build_requests() {
    let c = eptr2::Client::builder()
        .test_environment(true)
        .build()
        .unwrap();
    let r = c.request("mcp", &day()).unwrap();
    assert!(r.url.starts_with("https://seffaflik-prp.epias.com.tr/"));
}

#[test]
fn items_finds_records() {
    assert_eq!(eptr2::items(&json!({"items": [1, 2]})).len(), 2);
    assert_eq!(
        eptr2::items(&json!({"installedCapacities": [1], "x": 0})).len(),
        1
    );
    assert!(eptr2::items(&json!({"x": 0})).is_empty());
}

#[test]
fn debug_hides_secrets() {
    let b = eptr2::Client::builder().credentials("user@example.com", "s3cret-pass");
    let c = b.clone().build().unwrap();
    for text in [format!("{b:?}"), format!("{c:?}")] {
        assert!(!text.contains("s3cret-pass"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
    }
}

fn ticket_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("eptr2-rs-test-{}-{name}", std::process::id()))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn ticket_file_is_reused_only_when_fresh_and_ours() {
    let t = unix_now();
    for (name, content, reused) in [
        ("fresh", format!("me@example.com\nTGT-1\n{t}\n{t}\n"), true),
        (
            "other-account",
            format!("you@example.com\nTGT-1\n{t}\n{t}\n"),
            false,
        ),
        (
            "old-login",
            format!("me@example.com\nTGT-1\n{}\n{t}\n", t - 2 * 3600),
            false,
        ),
        (
            "idle",
            format!("me@example.com\nTGT-1\n{t}\n{}\n", t - 91 * 60),
            false,
        ),
        ("garbage", "x".to_string(), false),
    ] {
        let path = ticket_path(name);
        std::fs::write(&path, content).unwrap();
        let c = eptr2::Client::builder()
            .credentials("me@example.com", "pw")
            .ticket_file(&path)
            .build()
            .unwrap();
        let dbg = format!("{c:?}");
        assert_eq!(dbg.contains("logged_in: true"), reused, "{name}: {dbg}");
        assert!(!dbg.contains("TGT-1"), "{dbg}");
        std::fs::remove_file(&path).unwrap();
    }
}

#[test]
fn call_range_checks_dates_before_network() {
    let c = eptr2::Client::builder()
        .credentials("u", "p")
        .build()
        .unwrap();
    let p = Params::new()
        .set("start_date", "2026-03-02")
        .set("end_date", "2026-03-01");
    assert!(matches!(
        c.call_range("mcp", &p, eptr2::Chunk::Month),
        Err(Error::InvalidParam { .. })
    ));
    let p = Params::new().set("start_date", "2026-03-01");
    assert!(matches!(
        c.call_range("mcp", &p, eptr2::Chunk::Month),
        Err(Error::MissingParam { .. })
    ));
}

#[test]
fn discontinued_requests_are_refused() {
    let c = eptr2::Client::builder().build().unwrap();
    let forced = eptr2::Client::builder()
        .allow_discontinued(true)
        .build()
        .unwrap();
    // EPİAŞ ignores org_id and returns the whole market's figures.
    for key in ["dam-clearing", "idm-qty", "bi-long", "bi-short"] {
        assert!(c.request(key, &day()).is_ok(), "{key}");
        assert!(c.request(key, &day().set("org_id", json!(null))).is_ok());
        let org = day().set("org_id", 1);
        let err = c.request(key, &org).unwrap_err();
        assert!(
            matches!(err, Error::Discontinued { key: ref k, .. } if k == key),
            "{err}"
        );
        assert!(err.to_string().contains("whole market"), "{err}");
        assert!(forced.request(key, &org).is_ok());
        // Nothing is sent: without credentials a login would be a different error.
        assert!(matches!(c.call(key, &org), Err(Error::Discontinued { .. })));
        assert!(matches!(
            c.call_range(key, &org, eptr2::Chunk::Month),
            Err(Error::Discontinued { .. })
        ));
    }
    let removed = eptr2::list_calls()
        .into_iter()
        .filter(|k| eptr2::discontinued(k, &Params::new()).is_some())
        .count();
    assert_eq!(removed, 28);
    assert!(matches!(
        c.request("basin-list", &Params::new()),
        Err(Error::Discontinued { .. })
    ));
}

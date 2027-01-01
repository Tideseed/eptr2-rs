//! Live calls. Need EPTR_USERNAME and EPTR_PASSWORD; run with `cargo test -- --ignored`.

#[test]
#[ignore]
fn live_mcp_one_day() {
    let eptr = eptr2::Client::from_env().unwrap();
    let rows = eptr.mcp("2024-07-29", "2024-07-29").unwrap();
    assert_eq!(rows.len(), 24);
    assert!(rows[0]["price"].is_number());
}

#[test]
#[ignore]
fn live_generic_call_and_get() {
    let eptr = eptr2::Client::from_env().unwrap();
    let p = eptr2::Params::new()
        .set("start_date", "2024-07-29")
        .set("end_date", "2024-07-29");
    assert_eq!(eptr2::items(&eptr.call("rt-cons", &p).unwrap()).len(), 24);
    assert!(!eptr2::items(&eptr.call("province-list", &eptr2::Params::new()).unwrap()).is_empty());
}

#[test]
#[ignore]
fn live_helpers() {
    let eptr = eptr2::Client::from_env().unwrap();
    let d = "2024-07-29";
    assert_eq!(eptr.smp(d, d).unwrap().len(), 24);
    assert_eq!(eptr.rt_gen(d, d).unwrap().len(), 24);
    assert_eq!(eptr.load_plan(d, d).unwrap().len(), 24);
    assert_eq!(eptr.rt_cons(d, d).unwrap().len(), 24);
}

#[test]
#[ignore]
fn live_range_matches_one_request() {
    let eptr = eptr2::Client::builder().max_parallel(4).build().unwrap();
    let p = eptr2::Params::new()
        .set("start_date", "2026-10-01")
        .set("end_date", "2026-12-17");
    let one = eptr2::items(&eptr.call("mcp", &p).unwrap()).to_vec();
    for chunk in [eptr2::Chunk::Month, eptr2::Chunk::Days(10)] {
        assert_eq!(eptr.call_range("mcp", &p, chunk).unwrap(), one, "{chunk:?}");
    }
}

#[test]
#[ignore]
fn live_ticket_file_skips_login() {
    let path = std::env::temp_dir().join(format!("eptr2-rs-live-{}", std::process::id()));
    let p = eptr2::Params::new()
        .set("start_date", "2026-12-17")
        .set("end_date", "2026-12-17");
    let a = eptr2::Client::builder().ticket_file(&path).build().unwrap();
    a.call("mcp", &p).unwrap();
    let b = eptr2::Client::builder().ticket_file(&path).build().unwrap();
    assert!(format!("{b:?}").contains("logged_in: true"));
    b.call("mcp", &p).unwrap();
    std::fs::remove_file(&path).unwrap();
}

#[test]
#[ignore]
fn live_new_calls_of_2027() {
    let eptr = eptr2::Client::from_env().unwrap();
    let p = eptr2::Params::new()
        .set("start_date", "2026-12-20")
        .set("end_date", "2026-12-20");
    assert_eq!(eptr2::items(&eptr.call("kgtp", &p).unwrap()).len(), 24);
    assert_eq!(
        eptr2::items(&eptr.call("bi-public-private", &p).unwrap()).len(),
        24
    );
    let dams = eptr
        .call("dams-active-water", &eptr2::Params::new())
        .unwrap();
    assert!(dams["activeWaterAmount"].is_number());
}

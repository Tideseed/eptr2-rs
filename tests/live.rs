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
    assert!(!eptr2::items(&eptr.call("basin-list", &eptr2::Params::new()).unwrap()).is_empty());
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

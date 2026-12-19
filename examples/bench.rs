//! Timing of the client's steps. EPTR_USERNAME / EPTR_PASSWORD needed for the network part.
//! cargo run --release --example bench
use eptr2::{Chunk, Client, Params};
use std::time::Instant;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
fn year(y: u32) -> Params {
    Params::new()
        .set("start_date", format!("{y}-01-01"))
        .set("end_date", format!("{y}-12-31"))
}

fn main() -> Result<(), eptr2::Error> {
    let t = Instant::now();
    let n = eptr2::list_calls().len();
    println!("schema load ({n} calls): {:.2} ms", ms(t));
    let t = Instant::now();
    eptr2::search("dengesizlik");
    println!("first search (builds index): {:.2} ms", ms(t));
    let t = Instant::now();
    for _ in 0..1_000 {
        eptr2::search("dengesizlik");
    }
    println!("search: {:.1} us each", ms(t));
    let p = Params::new()
        .set("start_date", "2026-01-01")
        .set("end_date", "2026-12-17");
    let t = Instant::now();
    for _ in 0..10_000 {
        eptr2::build_request("mcp", &p, "https://x").unwrap();
    }
    println!("build_request: {:.2} us each", ms(t) / 10.0);

    let file = std::env::temp_dir().join("eptr2-rs-bench-ticket");
    let _ = std::fs::remove_file(&file);
    let d = Params::new()
        .set("start_date", "2026-12-17")
        .set("end_date", "2026-12-17");
    let t = Instant::now();
    Client::builder()
        .ticket_file(&file)
        .build()?
        .call("mcp", &d)?;
    println!("new client, login + 1 day: {:.0} ms", ms(t));
    let t = Instant::now();
    Client::builder()
        .ticket_file(&file)
        .build()?
        .call("mcp", &d)?;
    println!("new client, saved ticket + 1 day: {:.0} ms", ms(t));
    std::fs::remove_file(&file).ok();

    let eptr = Client::builder().max_parallel(6).build()?;
    let seq = Client::builder().max_parallel(1).build()?;
    eptr.call("mcp", &d)?;
    seq.call("mcp", &d)?;
    let q1 = |y: u32| {
        Params::new()
            .set("start_date", format!("{y}-01-01"))
            .set("end_date", format!("{y}-03-31"))
    };
    let t = Instant::now();
    let r = eptr.call("rt-gen", &q1(2022))?;
    println!(
        "rt-gen 2022 Q1, one request: {} rows {:.0} ms",
        eptr2::items(&r).len(),
        ms(t)
    );
    let t = Instant::now();
    let r = eptr.call_range("rt-gen", &q1(2023), Chunk::Month)?;
    println!(
        "rt-gen 2023 Q1, 3 monthly requests in parallel: {} rows {:.0} ms",
        r.len(),
        ms(t)
    );
    let t = Instant::now();
    let r = seq.call_range("rt-gen", &year(2021), Chunk::Month)?;
    println!(
        "rt-gen 2021 (a year is over the 3-month limit), 12 monthly requests one by one: {} rows {:.0} ms",
        r.len(),
        ms(t)
    );
    let t = Instant::now();
    let r = eptr.call_range("rt-gen", &year(2020), Chunk::Month)?;
    println!(
        "rt-gen 2020, 12 monthly requests, 6 at a time: {} rows {:.0} ms",
        r.len(),
        ms(t)
    );
    Ok(())
}

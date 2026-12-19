//! Prints one day of market clearing prices (PTF/MCP) as JSON lines.
//!
//! EPTR_USERNAME=... EPTR_PASSWORD=... cargo run --example prices -- 2024-07-29

fn main() -> Result<(), eptr2::Error> {
    let day = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "2024-07-29".to_string());
    let eptr = eptr2::Client::from_env()?;
    for row in eptr.mcp(&day, &day)? {
        println!("{row}");
    }
    Ok(())
}

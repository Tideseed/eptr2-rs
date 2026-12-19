//! Splitting a date range into chunks, without a date library.

use crate::error::{Error, Result};

/// How [`crate::Client::call_range`] splits a date range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chunk {
    /// One request per calendar month (the first and last may be partial).
    Month,
    /// One request per this many days (at least 1).
    Days(u32),
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian; H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

fn parse(name: &str, s: &str) -> Result<i64> {
    let bad = || Error::InvalidParam {
        param: name.to_string(),
        reason: format!("expected a day as YYYY-MM-DD, got '{s}'"),
    };
    let mut it = s.splitn(3, '-');
    let (y, m, d) = (it.next(), it.next(), it.next());
    let (Some(y), Some(m), Some(d)) = (y, m, d) else {
        return Err(bad());
    };
    if s.len() != 10 {
        return Err(bad());
    }
    let (y, m, d): (i64, u32, u32) = (
        y.parse().map_err(|_| bad())?,
        m.parse().map_err(|_| bad())?,
        d.parse().map_err(|_| bad())?,
    );
    let days = days_from_civil(y, m, d);
    // Rejects 2026-02-30 and the like: the round trip must give the same date.
    if !(1..=12).contains(&m) || civil_from_days(days) != (y, m, d) {
        return Err(bad());
    }
    Ok(days)
}

fn format(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `start`..`end` (inclusive, YYYY-MM-DD) as consecutive inclusive pieces.
pub fn split_dates(start: &str, end: &str, chunk: Chunk) -> Result<Vec<(String, String)>> {
    let (s, e) = (parse("start_date", start)?, parse("end_date", end)?);
    if e < s {
        return Err(Error::InvalidParam {
            param: "end_date".into(),
            reason: format!("{end} is before start_date {start}"),
        });
    }
    let mut out = Vec::new();
    let mut from = s;
    while from <= e {
        let to = match chunk {
            Chunk::Days(n) => from + n.max(1) as i64 - 1,
            Chunk::Month => {
                let (y, m, _) = civil_from_days(from);
                let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
                days_from_civil(ny, nm, 1) - 1
            }
        }
        .min(e);
        out.push((format(from), format(to)));
        from = to + 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_and_days() {
        let m = split_dates("2024-01-15", "2024-03-02", Chunk::Month).unwrap();
        assert_eq!(
            m,
            [
                ("2024-01-15".into(), "2024-01-31".into()),
                ("2024-02-01".into(), "2024-02-29".into()),
                ("2024-03-01".into(), "2024-03-02".into())
            ]
        );
        let d = split_dates("2025-12-30", "2026-01-03", Chunk::Days(2)).unwrap();
        assert_eq!(d.len(), 3);
        assert_eq!(d[2], ("2026-01-03".into(), "2026-01-03".into()));
        assert_eq!(
            split_dates("2025-01-01", "2025-12-31", Chunk::Month)
                .unwrap()
                .len(),
            12
        );
    }

    #[test]
    fn bad_dates() {
        assert!(split_dates("2026-02-30", "2026-03-01", Chunk::Month).is_err());
        assert!(split_dates("2026-03-02", "2026-03-01", Chunk::Month).is_err());
        assert!(split_dates("26-03-01", "2026-03-01", Chunk::Month).is_err());
    }

    #[test]
    fn round_trip() {
        for days in -1000..100_000 {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }
}

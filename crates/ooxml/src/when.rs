//! The dates of comments and changes, as documents write them: `2026-12-21T10:30:00`.
use crate::local_utc_offset;

fn stamp(s: i64) -> String {
    let (d, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    // From days since 1970 to a date (Howard Hinnant's algorithm).
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", r / 3600, r % 3600 / 60, r % 60)
}
fn seconds() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64
}
/// Now, by the clock of the place.
pub fn local_now() -> String {
    let s = seconds();
    stamp(s + local_utc_offset(s))
}
/// Now, in universal time.
pub fn utc_now() -> String {
    stamp(seconds())
}
/// Seconds since 1970 of a date as documents write them, whatever its zone; its hour may be missing.
fn read(t: &str) -> Option<i64> {
    let (day, hour) = t.trim().split_once('T').unwrap_or((t.trim(), ""));
    let mut n = day.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (n.next()??, n.next()??, n.next()??);
    if n.next().is_some() || !(1601..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let end = hour.find(['Z', '+', '-', '.']).unwrap_or(hour.len());
    let mut s = 0;
    for (x, (size, most)) in hour[..end].split(':').filter(|x| !x.is_empty()).zip([(3600, 23), (60, 59), (1, 60)]) {
        s += x.parse::<i64>().ok().filter(|x| (0..=most).contains(x))? * size;
    }
    Some(crate::days_since_1970(y, m, d) * 86400 + s)
}
/// Whether it is a date as documents write them, with its hour.
pub fn is_date(t: &str) -> bool {
    t.len() >= 19 && t.is_ascii() && read(t).is_some()
}
/// A date in universal time, by the clock of the place. One that is not understood stays as it is.
pub fn to_local(utc: &str) -> String {
    read(utc).map_or_else(|| utc.to_string(), |s| stamp(s + local_utc_offset(s)))
}
/// The other way round.
pub fn to_utc(local: &str) -> String {
    read(local).map_or_else(
        || local.to_string(),
        |s| {
            // The offset is that of the moment, which is known once it is taken off.
            let near = s - local_utc_offset(s);
            stamp(s - local_utc_offset(near))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        for t in ["2026-01-02T03:04:05", "2024-02-29T23:59:59", "1999-12-31T00:00:00"] {
            assert_eq!(stamp(read(t).unwrap()), t);
            assert_eq!(to_local(&to_utc(t)), t);
        }
        assert_eq!(read("2026-01-02T10:00:00.12Z"), read("2026-01-02T10:00"));
        for bad in ["", "ayer", "2026-13-01T00:00:00", "2026-01-01T99:00:00", "2026-01-01T1é:00", "-1-1-1", "99999999999999999999-1-1"] {
            assert_eq!(to_local(bad), bad);
        }
        assert!(utc_now().len() == 19 && local_now().len() == 19);
    }
}

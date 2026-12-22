//! Dates in UTC, in seconds since 1970, without the system's time zone.

/// Days since 1970-01-01 of a date of the proleptic Gregorian calendar.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn to_unix(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    days(y, mo, d) * 86400 + h * 3600 + mi * 60 + s
}

/// (year, month, day, hour, minute, second).
pub fn from_unix(t: i64) -> (i64, i64, i64, i64, i64, i64) {
    let z = t.div_euclid(86400) + 719468;
    let secs = t.rem_euclid(86400);
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, secs / 3600, secs % 3600 / 60, secs % 60)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `2026-12-22T10:00:00Z`.
pub fn iso(t: i64) -> String {
    let (y, mo, d, h, mi, s) = from_unix(t);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// An xsd:dateTime (`2026-12-22T10:00:00.123+01:00`); without a zone it is taken as UTC, as
/// LibreOffice writes its `dc:date` in local time without one.
pub fn parse_iso(s: &str) -> Option<i64> {
    parse_iso_zone(s).map(|x| x.0)
}

/// The same, and whether it had a zone: without one, it is the clock of whoever wrote it.
pub fn parse_iso_zone(s: &str) -> Option<(i64, bool)> {
    let s = s.trim();
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || !(b[10] == b'T' || b[10] == b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<i64>().ok());
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 24 || mi > 59 || se > 60 {
        return None;
    }
    let mut rest = &s[19..];
    if let Some(r) = rest.strip_prefix('.').or_else(|| rest.strip_prefix(',')) {
        rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let zone = !rest.is_empty();
    let offset = match rest {
        "" | "Z" => 0,
        _ if rest.len() == 6 && rest.is_ascii() && (rest.starts_with('+') || rest.starts_with('-')) && &rest[3..4] == ":" => {
            let v = rest[1..3].parse::<i64>().ok()? * 3600 + rest[4..6].parse::<i64>().ok()? * 60;
            if rest.starts_with('-') { -v } else { v }
        }
        _ => return None,
    };
    Some((to_unix(y, mo, d, h, mi, se) - offset, zone))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zones_with_other_characters_are_refused() {
        assert_eq!(parse_iso("2026-12-22T10:00:00+0é00"), None);
        assert_eq!(parse_iso("2026-12-22T10:00:00é"), None);
    }
    #[test]
    fn round_trips() {
        for t in [0, 951782400, 1798000000, -86400] {
            let (y, mo, d, h, mi, s) = from_unix(t);
            assert_eq!(to_unix(y, mo, d, h, mi, s), t);
        }
        assert_eq!(to_unix(2000, 3, 1, 0, 0, 0), 951868800);
        assert_eq!(parse_iso("2000-03-01T01:00:00+01:00"), Some(951868800));
        assert_eq!(parse_iso("2000-03-01T00:00:00.123456789"), Some(951868800));
        assert_eq!(parse_iso(&iso(1798000000)), Some(1798000000));
        assert_eq!(parse_iso("2000-13-01T00:00:00Z"), None);
        assert_eq!(parse_iso("garbage"), None);
    }
}

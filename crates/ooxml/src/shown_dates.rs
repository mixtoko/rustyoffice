//! What automatic dates and times show. PowerPoint numbers their formats, `datetime1` to
//! `datetime13`, and each is written as in the language of its text.
use crate::regional::{Conventions, Regional};

/// What a kind of field shows now, in the first of these languages that is known (without any, that of
/// the program); `None` if it is neither a date nor a time.
pub fn shown(kind: &str, languages: &[Option<&str>]) -> Option<String> {
    let n = kind.strip_prefix("datetime")?.parse().unwrap_or(1);
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let c = languages.iter().flatten().find_map(|l| Regional::from_code(l)).map_or_else(crate::regional::current, |r| r.conventions());
    Some(at(n, s + crate::local_utc_offset(s), c))
}

/// Format `n` of a moment, in seconds since 1970 of the local time.
fn at(n: u8, s: i64, c: &Conventions) -> String {
    let (days, t) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let (y, m, d) = civil(days);
    let (h, min, sec) = (t / 3600, t / 60 % 60, t % 60);
    let month = m as usize - 1;
    let long = |after: bool| c.month_name(month, after);
    let short = c.months_short[month].trim_end_matches('.');
    let date = || match (c.short_date.starts_with('y'), c.day_first) {
        (true, _) => format!("{y}-{m:02}-{d:02}"),
        (_, true) => format!("{d}{0}{m}{0}{y}", c.date_separator),
        _ => format!("{m}{0}{d}{0}{y}", c.date_separator),
    };
    // The long date of the language, with its own words between the parts.
    let whole = || {
        let mut o = String::new();
        let mut quoted = false;
        let mut p = c.long_date.chars().peekable();
        while let Some(q) = p.next() {
            let mut run = 1;
            while !quoted && matches!(q, 'd' | 'm' | 'y') && p.next_if_eq(&q).is_some() {
                run += 1;
            }
            match q {
                '"' => quoted = !quoted,
                'd' if !quoted => o += &d.to_string(),
                'm' if !quoted => o += if run > 3 { long(true) } else { short },
                'y' if !quoted => o += &y.to_string(),
                _ => o.push(q),
            }
        }
        o
    };
    let two = y.rem_euclid(100);
    let half = if h < 12 { "AM" } else { "PM" };
    let twelve = if h % 12 == 0 { 12 } else { h % 12 };
    match n {
        2 => format!("{}, {}", c.days[(days + 4).rem_euclid(7) as usize], whole()),
        // The day first, also where it usually is not.
        3 if c.long_date.starts_with('m') => format!("{d} {} {y}", long(true)),
        3 | 4 => whole(),
        5 => format!("{d}-{short}-{two:02}"),
        6 => format!("{} {two:02}", long(false)),
        7 => format!("{short}-{two:02}"),
        8 => format!("{} {h}:{min:02}", date()),
        9 => format!("{} {h}:{min:02}:{sec:02}", date()),
        10 => format!("{h}:{min:02}"),
        11 => format!("{h}:{min:02}:{sec:02}"),
        12 => format!("{twelve}:{min:02} {half}"),
        13 => format!("{twelve}:{min:02}:{sec:02} {half}"),
        _ => date(),
    }
}

/// Year, month and day of a day count from 1970-01-01.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_format_in_each_language() {
        // Wednesday 23 December 2026, 17:05:09.
        let s = 20_810 * 86_400 + 17 * 3600 + 5 * 60 + 9;
        let all = |r: Regional| (1..=13).map(|n| at(n, s, r.conventions())).collect::<Vec<_>>();
        assert_eq!(all(Regional::EsEs), ["23/12/2026", "miércoles, 23 de diciembre de 2026", "23 de diciembre de 2026", "23 de diciembre de 2026", "23-dic-26", "diciembre 26", "dic-26", "23/12/2026 17:05", "23/12/2026 17:05:09", "17:05", "17:05:09", "5:05 PM", "5:05:09 PM"]);
        let en = all(Regional::EnUs);
        assert_eq!(en[..5], ["12/23/2026", "Wednesday, December 23, 2026", "23 December 2026", "December 23, 2026", "23-Dec-26"]);
        assert_eq!((&*all(Regional::DeDe)[3], &*all(Regional::PlPl)[3], &*all(Regional::EuEs)[3]), ("23. Dezember 2026", "23 grudnia 2026", "2026(e)ko abenduaren 23(a)"));
        assert_eq!((at(12, 0, Regional::EnUs.conventions()), at(99, 0, Regional::EsEs.conventions())), ("12:00 AM".into(), "1/1/1970".into()));
        assert_eq!(shown("datetimeFigureOut", &[Some("es-ES")]), shown("datetime1", &[None, Some("es-ES")]));
        assert!(shown("slidenum", &[]).is_none());
    }
}

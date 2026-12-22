//! Groups of the items of a pivot table field: dates by years, quarters, months, days..., and
//! numbers by intervals. Which there are, what they are called and which one a value is in; both
//! OOXML (`rangePr`) and OpenDocument (`data-pilot-groups`) count them the same way: the first is
//! for what comes before the start, and the last one for what comes after the end.
use crate::format::{date, format_value, general, series};
use crate::regional::{current, Language};

/// Most groups of a field.
pub const MAX_GROUPS: usize = 100_000;
/// Groups that all the fields of a table can have together: each one is a text.
pub const MAX_IN_ALL: usize = 1 << 20;
/// Days there are, up to 31 December 9999.
const LAST_DAY: f64 = 2_958_466.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Unit {
    Seconds,
    Minutes,
    Hours,
    Days,
    Months,
    Quarters,
    Years,
}
pub const UNITS: [(Unit, &str); 7] = [
    (Unit::Seconds, "seconds"),
    (Unit::Minutes, "minutes"),
    (Unit::Hours, "hours"),
    (Unit::Days, "days"),
    (Unit::Months, "months"),
    (Unit::Quarters, "quarters"),
    (Unit::Years, "years"),
];
impl Unit {
    /// Its name in both formats.
    pub fn xml(self) -> &'static str {
        UNITS.iter().find(|u| u.0 == self).map_or("", |u| u.1)
    }
    pub fn from_xml(s: &str) -> Option<Unit> {
        UNITS.iter().find(|u| u.1 == s).map(|u| u.0)
    }
}

/// The groups of a field, with their bounds already known.
#[derive(Clone, Debug, PartialEq)]
pub struct Steps {
    /// Of dates; without it, numbers.
    pub unit: Option<Unit>,
    pub start: f64,
    pub end: f64,
    /// The end is not a choice, but where the values end.
    pub auto_end: bool,
    /// Size of each interval; of dates, only by days.
    pub step: f64,
    /// All the numbers are whole: 0-9 and 10-19 instead of 0-10 and 10-20.
    pub whole: bool,
    pub f1904: bool,
    count: usize,
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

impl Steps {
    /// `None` if there cannot be groups like that, or they are too many. The bounds of dates are
    /// those of days: without an end of their own, the day after the last one.
    pub fn new(unit: Option<Unit>, start: f64, end: f64, auto_end: bool, step: f64, whole: bool, f1904: bool) -> Option<Steps> {
        if !start.is_finite() || !end.is_finite() || !step.is_finite() || step <= 0. || end < start {
            return None;
        }
        if unit.is_some() && (start < 0. || end > LAST_DAY) {
            return None;
        }
        let step = if unit.is_some() { step.floor().max(1.) } else { step };
        let mut s = Steps { unit, start, end, auto_end, step, whole: whole && start.fract() == 0. && step.fract() == 0., f1904, count: 0 };
        let steps = ((end - start) / step - 1e-9).ceil().max(1.);
        s.count = match unit {
            None => usize::try_from(steps as u64).ok()?,
            Some(Unit::Days) if step > 1. => steps as usize,
            Some(Unit::Days) => 366,
            Some(Unit::Seconds | Unit::Minutes) => 60,
            Some(Unit::Hours) => 24,
            Some(Unit::Months) => 12,
            Some(Unit::Quarters) => 4,
            Some(Unit::Years) => {
                let (a, b) = s.years();
                (b - a) as usize + 1
            }
        };
        // Steps too small for the numbers they start from do not advance.
        (s.count <= MAX_GROUPS && start + step > start).then_some(s)
    }
    /// First and last year.
    fn years(&self) -> (i64, i64) {
        let end = if self.auto_end { (self.end.ceil() - 1.).max(self.start) } else { self.end };
        (date(self.start.floor() as i64, self.f1904).0, date(end.floor() as i64, self.f1904).0)
    }
    /// How many there are, with the ones of before the start and after the end.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.count + 2
    }
    /// The place of the group a value is in.
    pub fn place(&self, v: f64) -> usize {
        if v < self.start && !same(v, self.start) {
            return 0;
        }
        if v > self.end && !same(v, self.end) {
            return self.count + 1;
        }
        // A time a hair before midnight is of the next day.
        let v = if self.unit.is_some() { v + 1e-9 } else { v };
        let day = || date(v.floor() as i64, self.f1904);
        let time = || ((v - v.floor()) * 86_400.) as usize;
        let k = match self.unit {
            None => ((v - self.start) / self.step + 1e-9).floor().max(0.) as usize,
            Some(Unit::Days) if self.step > 1. => {
                let k = ((v.floor() - self.start.floor()) / self.step).max(0.) as usize;
                if k >= self.count {
                    return self.count + 1;
                }
                k
            }
            Some(Unit::Days) => {
                let (_, m, d, _) = day();
                // Its place in a leap year.
                [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335][(m as usize).clamp(1, 12) - 1] + d as usize - 1
            }
            Some(Unit::Seconds) => time() % 60,
            Some(Unit::Minutes) => time() / 60 % 60,
            Some(Unit::Hours) => time() / 3600,
            Some(Unit::Months) => day().1 as usize - 1,
            Some(Unit::Quarters) => (day().1 as usize - 1) / 3,
            Some(Unit::Years) => (day().0 - self.years().0).max(0) as usize,
        };
        k.min(self.count - 1) + 1
    }
    /// What they are called, in the language of the locale.
    pub fn names(&self) -> Vec<String> {
        let c = current();
        let day = |v: f64| if v < 1. && !self.f1904 { general(v, 15) } else { format_value(v.floor(), c.short_date, self.f1904).text };
        let bound = |v: f64| if self.unit.is_some() { day(v) } else { general(v, 15) };
        let mut o = Vec::with_capacity(self.len());
        o.push(format!("<{}", bound(self.start)));
        let last = |a: f64| {
            let mut b = a + self.step;
            if self.whole && !same(b, self.end) || self.unit.is_some() {
                b -= 1.;
            }
            if self.auto_end { b } else { b.min(self.end) }
        };
        match self.unit {
            None => o.extend((0..self.count).map(|i| {
                let a = self.start + i as f64 * self.step;
                format!("{}-{}", bound(a), bound(last(a)))
            })),
            Some(Unit::Days) if self.step > 1. => o.extend((0..self.count).map(|i| {
                let a = self.start.floor() + i as f64 * self.step;
                format!("{} - {}", bound(a), bound(last(a)))
            })),
            Some(Unit::Days) => o.extend((0..366).map(|d| {
                let first = series(2024, 1, 1, false).unwrap_or(1.) as i64;
                let (_, m, d, _) = date(first + d, false);
                format!("{d}-{}", c.months_short[(m as usize).clamp(1, 12) - 1])
            })),
            Some(Unit::Seconds | Unit::Minutes) => o.extend((0..60).map(|m| format!(":{m:02}"))),
            Some(Unit::Hours) => o.extend((0..24).map(|h| format!("{h:02}"))),
            Some(Unit::Months) => o.extend(c.months_short.iter().map(|m| m.to_string())),
            Some(Unit::Quarters) => o.extend((1..=4).map(|q| format!("{}{q}", quarter()))),
            Some(Unit::Years) => {
                let (a, b) = self.years();
                o.extend((a..=b).map(|y| y.to_string()));
            }
        }
        o.push(format!(">{}", bound(self.end)));
        o
    }
}

/// The letter of the quarters.
fn quarter() -> &'static str {
    match current().language {
        Language::En | Language::De => "Q",
        Language::Eu => "H",
        Language::Nl | Language::Pl => "K",
        _ => "T",
    }
}

/// The months, short and whole, in all the languages, with the place of their group: to look for
/// many names.
pub fn months() -> std::collections::HashMap<String, usize> {
    let mut o = std::collections::HashMap::new();
    for c in crate::regional::Regional::ALL.iter().map(|r| r.conventions()) {
        for list in [&c.months_short, &c.months] {
            for (k, m) in list.iter().enumerate() {
                let m = m.to_lowercase();
                let bare = m.trim_end_matches('.');
                // With its point or without it.
                o.entry(format!("{bare}.")).or_insert(k + 1);
                o.entry(bare.to_string()).or_insert(k + 1);
            }
        }
    }
    o
}
/// The place of a group of dates, that is not of months, by a name that may be of another language.
pub fn by_name(unit: Unit, name: &str) -> Option<usize> {
    let n = name.trim().trim_end_matches('.').to_lowercase();
    match unit {
        Unit::Quarters => n.chars().last()?.to_digit(10).filter(|d| (1..=4).contains(d) && n.len() <= 12).map(|d| d as usize),
        Unit::Hours => n.parse().ok().filter(|h| *h < 24).map(|h: usize| h + 1),
        Unit::Minutes | Unit::Seconds => n.trim_start_matches(':').parse().ok().filter(|m| *m < 60).map(|m: usize| m + 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day(y: i64, m: u32, d: u32) -> f64 {
        series(y, m, d, false).unwrap()
    }
    fn numbers(a: f64, b: f64, auto: bool, step: f64, whole: bool) -> Vec<String> {
        Steps::new(None, a, b, auto, step, whole, false).unwrap().names()
    }

    #[test]
    fn intervals_of_numbers() {
        assert_eq!(numbers(0., 30., false, 10., true), ["<0", "0-9", "10-19", "20-30", ">30"]);
        assert_eq!(numbers(1., 25., true, 10., true), ["<1", "1-10", "11-20", "21-30", ">25"]);
        assert_eq!(numbers(1., 25., false, 10., true)[3], "21-25");
        assert_eq!(numbers(0., 1., false, 0.5, true), ["<0", "0-0,5", "0,5-1", ">1"]);
        assert_eq!(numbers(5., 5., true, 10., true), ["<5", "5-14", ">5"]);
        let s = Steps::new(None, 0., 30., false, 10., true, false).unwrap();
        assert_eq!([-1., 0., 9.5, 10., 29., 30., 31.].map(|v| s.place(v)), [0, 1, 1, 2, 3, 3, 4]);
        // 0.3 / 0.1 is a hair less than 3.
        let s = Steps::new(None, 0., 1., false, 0.1, false, false).unwrap();
        assert_eq!((s.place(0.3), s.place(1.), s.len()), (4, 10, 12));
    }
    #[test]
    fn impossible_ones() {
        for (a, b, step) in [(0., 10., 0.), (0., 10., -1.), (0., 10., f64::NAN), (0., 1e9, 1.), (0., 1., 1e-300), (10., 0., 1.), (f64::NEG_INFINITY, 0., 1.), (1e300, 1e300, 1.), (0., f64::INFINITY, 1.), (-1e308, 1e308, 1e308)] {
            assert_eq!(Steps::new(None, a, b, false, step, true, false).map(|s| s.count), None, "{a} {b} {step}");
        }
        for (a, b) in [(-5., 10.), (1., 1e7)] {
            assert_eq!(Steps::new(Some(Unit::Years), a, b, false, 1., true, false), None);
        }
    }
    #[test]
    fn dates() {
        let (a, b) = (day(2023, 11, 5), day(2025, 1, 1));
        let s = |u, step| Steps::new(Some(u), a, b, true, step, false, false).unwrap();
        assert_eq!(s(Unit::Years, 1.).names(), ["<05/11/2023", "2023", "2024", ">01/01/2025"]);
        assert_eq!(s(Unit::Quarters, 1.).names()[1..5], ["T1", "T2", "T3", "T4"]);
        let m = s(Unit::Months, 1.);
        assert_eq!((m.len(), m.names()[1].as_str(), m.place(day(2024, 2, 29) + 0.7), m.place(day(2023, 11, 4))), (14, "ene", 2, 0));
        let d = s(Unit::Days, 1.);
        for (m, x) in [(1, 1), (2, 29), (3, 1), (12, 31)] {
            let k = d.place(day(2024, m, x));
            assert!(d.names()[k].starts_with(&format!("{x}-")), "{m} {x}");
        }
        assert_eq!(d.names()[61], "1-mar");
        let w = s(Unit::Days, 7.);
        assert_eq!((w.names()[1].as_str(), w.place(day(2023, 11, 11)), w.place(day(2023, 11, 12))), ("05/11/2023 - 11/11/2023", 1, 2));
        assert_eq!((s(Unit::Hours, 1.).place(day(2024, 1, 1) + 0.5), s(Unit::Minutes, 1.).place(day(2024, 1, 1) + 61. / 1440.)), (13, 2));
        assert_eq!((months().get("jan").copied(), months().get("ene.").copied(), by_name(Unit::Quarters, "Q3"), by_name(Unit::Quarters, "Trim.2"), months().get("x").copied()), (Some(1), Some(1), Some(3), Some(2), None));
    }
}

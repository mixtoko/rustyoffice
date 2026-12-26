//! Filters by date: years, months, days and times that are shown (`dateGroupItem`), and the quick
//! ones that depend on today or on the average (`dynamicFilter`).
use crate::filter::{Choice, Criterion, Filter};
use crate::{Kind, Sheet, Workbook};
use ooxml::xml::Node;
use std::collections::{BTreeMap, BTreeSet};

/// The day after the last one there is, 31 December 9999.
const END: f64 = 2_958_466.;
/// What a 1904 workbook takes from the number of a day.
const LATER: i64 = 1462;
/// Most groups read from one column of a file.
const MAX_GROUPS: usize = 20_000;

/// A date as year, month, day, hour, minute and second.
pub type Parts = [u16; 6];

/// A stretch of time that is shown: the first `level` parts of it are given, from the year alone (1)
/// to the second (6); the others are 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateGroup {
    level: u8,
    parts: Parts,
}
const LEVELS: [&str; 6] = ["year", "month", "day", "hour", "minute", "second"];
impl DateGroup {
    /// The stretch of `level` parts, from 1 to 6, that has that date.
    pub fn of(p: Parts, level: usize) -> DateGroup {
        let level = level.clamp(1, 6);
        let mut parts = [0; 6];
        parts[..level].copy_from_slice(&p[..level]);
        DateGroup { level: level as u8, parts }
    }
    pub fn has(&self, p: Parts) -> bool {
        p[..self.level as usize] == self.parts[..self.level as usize]
    }
    fn read(n: &Node) -> Option<DateGroup> {
        let level = LEVELS.iter().position(|l| n.attr("dateTimeGrouping") == Some(l))? + 1;
        let mut parts = [0; 6];
        for (i, p) in parts[..level].iter_mut().enumerate() {
            *p = n.num::<u16>(LEVELS[i])?;
        }
        let [y, m, d, h, min, s] = parts;
        let good = y <= 9999 && (level < 2 || (1..=12).contains(&m)) && (level < 3 || (1..=31).contains(&d)) && h < 24 && min < 60 && s < 60;
        good.then_some(DateGroup { level: level as u8, parts })
    }
    /// Its attributes in the file.
    pub(crate) fn attributes(&self) -> Vec<(&'static str, String)> {
        let n = self.level as usize;
        let mut v: Vec<_> = (0..n).map(|i| (LEVELS[i], self.parts[i].to_string())).collect();
        v.push(("dateTimeGrouping", LEVELS[n - 1].into()));
        v
    }
}
/// Whether one of the groups has that date.
pub(crate) fn has(groups: &BTreeSet<DateGroup>, p: Parts) -> bool {
    (1..=6).any(|level| groups.contains(&DateGroup::of(p, level)))
}
/// The groups of a `filters` element, if all of them are understood.
pub(crate) fn read_groups(f: &Node) -> Option<BTreeSet<DateGroup>> {
    if f.all_items("dateGroupItem").count() > MAX_GROUPS || f.attr("calendarType").is_some_and(|c| !matches!(c, "none" | "gregorian")) {
        return None;
    }
    f.all_items("dateGroupItem").map(DateGroup::read).collect()
}

impl Workbook {
    /// What the first cells with something under a title are: dates, numbers or neither.
    pub fn column_has(&self, h: &Sheet, g: &Filter, col: u32) -> (bool, bool) {
        let first = (g.range.f0 + 1..=g.range.f1).take(1000).filter_map(|f| h.cell(f, col)).find(|c| self.number(c).is_some());
        (first.is_some_and(|c| self.date_format(c.style).is_some()), first.is_some())
    }
}

/// The parts of the number of a date.
pub(crate) fn parts(v: f64, f1904: bool) -> Option<Parts> {
    if !(0. ..END).contains(&v) {
        return None;
    }
    let s = (v * 86400.).round() as i64;
    let (y, m, d, _) = ooxml::format::date(s / 86400, f1904);
    let t = s % 86400;
    Some([y as u16, m as u16, d as u16, (t / 3600) as u16, (t / 60 % 60) as u16, (t % 60) as u16])
}
/// The number of a day; the month may go beyond the year, either way.
fn day(y: i64, m: i64, d: u32, f1904: bool) -> f64 {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    (crate::timelines::day(y, m as u32, d) - if f1904 { LATER } else { 0 }) as f64
}

/// The filters that work out by themselves what they show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dynamic {
    AboveAverage,
    BelowAverage,
    Today,
    Yesterday,
    Tomorrow,
    ThisWeek,
    LastWeek,
    NextWeek,
    ThisMonth,
    LastMonth,
    NextMonth,
    ThisQuarter,
    LastQuarter,
    NextQuarter,
    ThisYear,
    LastYear,
    NextYear,
    YearToDate,
    /// Of any year, from 1 to 4.
    Quarter(u8),
    /// Of any year, from 1 to 12.
    Month(u8),
}
const NAMES: [(Dynamic, &str); 18] = [
    (Dynamic::AboveAverage, "aboveAverage"),
    (Dynamic::BelowAverage, "belowAverage"),
    (Dynamic::Today, "today"),
    (Dynamic::Yesterday, "yesterday"),
    (Dynamic::Tomorrow, "tomorrow"),
    (Dynamic::ThisWeek, "thisWeek"),
    (Dynamic::LastWeek, "lastWeek"),
    (Dynamic::NextWeek, "nextWeek"),
    (Dynamic::ThisMonth, "thisMonth"),
    (Dynamic::LastMonth, "lastMonth"),
    (Dynamic::NextMonth, "nextMonth"),
    (Dynamic::ThisQuarter, "thisQuarter"),
    (Dynamic::LastQuarter, "lastQuarter"),
    (Dynamic::NextQuarter, "nextQuarter"),
    (Dynamic::ThisYear, "thisYear"),
    (Dynamic::LastYear, "lastYear"),
    (Dynamic::NextYear, "nextYear"),
    (Dynamic::YearToDate, "yearToDate"),
];
impl Dynamic {
    /// The name it has in the file.
    pub fn name(self) -> String {
        match self {
            Dynamic::Quarter(n) => format!("Q{n}"),
            Dynamic::Month(n) => format!("M{n}"),
            _ => NAMES.iter().find(|x| x.0 == self).map_or("null", |x| x.1).into(),
        }
    }
    pub fn read(s: &str) -> Option<Dynamic> {
        let number = |s: &str, max: u8| s.parse::<u8>().ok().filter(|n| (1..=max).contains(n));
        match s.as_bytes().first()? {
            b'Q' => number(&s[1..], 4).map(Dynamic::Quarter),
            b'M' => number(&s[1..], 12).map(Dynamic::Month),
            _ => NAMES.iter().find(|x| x.1 == s).map(|x| x.0),
        }
    }
    /// It is about dates, not about amounts.
    pub fn of_dates(self) -> bool {
        !matches!(self, Dynamic::AboveAverage | Dynamic::BelowAverage)
    }
    /// The first day that is shown and the one after the last, if today is `now`. Weeks go from
    /// Monday to Sunday, as in conditional formats.
    pub fn days(self, now: f64, f1904: bool) -> Option<(f64, f64)> {
        let [y, m, ..] = parts(now, f1904)?;
        let (y, m) = (y as i64, m as i64);
        let month = |k: i64, n: i64| (day(y, k, 1, f1904), day(y, k + n, 1, f1904));
        let monday = now - (now + if f1904 { 4. } else { 5. }).rem_euclid(7.);
        let quarter = (m - 1) / 3 * 3 + 1;
        Some(match self {
            Dynamic::Today => (now, now + 1.),
            Dynamic::Yesterday => (now - 1., now),
            Dynamic::Tomorrow => (now + 1., now + 2.),
            Dynamic::ThisWeek => (monday, monday + 7.),
            Dynamic::LastWeek => (monday - 7., monday),
            Dynamic::NextWeek => (monday + 7., monday + 14.),
            Dynamic::ThisMonth => month(m, 1),
            Dynamic::LastMonth => month(m - 1, 1),
            Dynamic::NextMonth => month(m + 1, 1),
            Dynamic::ThisQuarter => month(quarter, 3),
            Dynamic::LastQuarter => month(quarter - 3, 3),
            Dynamic::NextQuarter => month(quarter + 3, 3),
            Dynamic::ThisYear => month(1, 12),
            Dynamic::LastYear => month(-11, 12),
            Dynamic::NextYear => month(13, 12),
            Dynamic::YearToDate => (day(y, 1, 1, f1904), now + 1.),
            Dynamic::AboveAverage | Dynamic::BelowAverage | Dynamic::Quarter(_) | Dynamic::Month(_) => return None,
        })
    }
}

/// A quick filter ready to test numbers.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Quick {
    Between(f64, f64),
    /// These months, from the first to the last, of any year.
    Months(u16, u16),
    Above(f64),
    Below(f64),
    Nothing,
}
impl Quick {
    pub fn passes(self, v: Option<f64>, f1904: bool) -> bool {
        let Some(v) = v else { return false };
        match self {
            Quick::Between(a, b) => v >= a && v < b,
            Quick::Months(a, b) => parts(v, f1904).is_some_and(|p| (a..=b).contains(&p[1])),
            Quick::Above(m) => v > m,
            Quick::Below(m) => v < m,
            Quick::Nothing => false,
        }
    }
}
impl Workbook {
    /// What `k` means today for column `c` of the rows from `from` to `to`.
    pub(crate) fn quick(&self, h: &Sheet, k: Dynamic, c: u32, (from, to): (u32, u32)) -> Quick {
        match k {
            Dynamic::Quarter(n) => Quick::Months(n as u16 * 3 - 2, n as u16 * 3),
            Dynamic::Month(n) => Quick::Months(n as u16, n as u16),
            Dynamic::AboveAverage | Dynamic::BelowAverage => {
                let (mut n, mut sum) = (0u64, 0.);
                for v in (from..=to).filter_map(|f| h.cell(f, c).and_then(|x| self.number(x))) {
                    (n, sum) = (n + 1, sum + v);
                }
                let mean = sum / n as f64;
                match k {
                    _ if n == 0 => Quick::Nothing,
                    Dynamic::AboveAverage => Quick::Above(mean),
                    _ => Quick::Below(mean),
                }
            }
            _ => k.days(crate::eval::today(self.f1904), self.f1904).map_or(Quick::Nothing, |(a, b)| Quick::Between(a, b)),
        }
    }
    /// The file says also from where to where a quick filter goes: as of today.
    pub(crate) fn date_quick_filters(&self, h: &Sheet, g: &mut Filter, to: u32) {
        let from = g.range.f0 + 1;
        for (c, k) in &mut g.criteria {
            if let Criterion::Dynamic { kind, limits } = k {
                *limits = match self.quick(h, *kind, *c, (from, to)) {
                    Quick::Between(a, b) => (Some(a), Some(b)),
                    Quick::Above(m) | Quick::Below(m) => (Some(m), None),
                    Quick::Months(..) | Quick::Nothing => (None, None),
                };
            }
        }
    }
    /// The date in a cell, if it is one and it is written as such.
    pub(crate) fn date_parts(&self, c: &crate::Cell) -> Option<Parts> {
        if c.kind != Kind::Num {
            return None;
        }
        self.date_format(c.style)?;
        parts(self.number(c)?, self.f1904)
    }
}

/// How the values of a column with dates that have been chosen are written: a year or a month whole
/// where all there is of it is shown.
pub fn chosen<'a>(list: impl Iterator<Item = (&'a Choice, bool)>) -> Criterion {
    let (mut texts, mut dates) = (BTreeSet::new(), vec![]);
    for (x, on) in list {
        match x.date {
            Some(p) => dates.push((p, on)),
            None if on => drop(texts.insert(x.text.trim().to_lowercase())),
            None => {}
        }
    }
    if dates.is_empty() {
        return Criterion::Values(texts);
    }
    let mut groups = BTreeSet::new();
    for level in [1, 2, 3, 6] {
        let mut whole: BTreeMap<DateGroup, bool> = BTreeMap::new();
        for (p, on) in &dates {
            *whole.entry(DateGroup::of(*p, level)).or_insert(true) &= on;
        }
        dates.retain(|(p, _)| !whole[&DateGroup::of(*p, level)]);
        groups.extend(whole.into_iter().filter(|x| x.1).map(|x| x.0));
    }
    Criterion::Dates { groups, texts }
}

#[cfg(test)]
#[path = "filter_dates_tests.rs"]
mod tests;

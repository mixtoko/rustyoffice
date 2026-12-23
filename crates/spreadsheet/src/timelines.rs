//! Timelines of Excel: a slicer of a field of dates of a pivot table that shows it by days, months,
//! quarters or years, and filters it to a span of days. The span is the filter of the pivot table.
use crate::edit::{err, Editor, R};
use crate::pivot::{Definition, Item};
use crate::slicers::{Entry, Settings, Slicer, Source, MAX_ITEMS, X15};
use crate::{Content, Workbook};
use ooxml::parts::edit;
use ooxml::tree::{Child, Elem, Tree};
use ooxml::xml::Node;
use std::collections::BTreeSet;
use std::sync::Arc;

/// What each step of the line is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Years,
    Quarters,
    #[default]
    Months,
    Days,
}
pub const LEVELS: [Level; 4] = [Level::Years, Level::Quarters, Level::Months, Level::Days];
/// First and last day of a span, both in it, as the numbers of the cells.
pub type Span = (i64, i64);

/// What makes a slicer a timeline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Time {
    pub level: Level,
    /// What is chosen; `None` is everything.
    pub span: Option<Span>,
    /// First day in view when opened.
    pub first: Option<i64>,
}
/// A step of the line.
#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub span: Span,
    pub label: String,
    /// Written above it: the year, or the month and the year, where they start.
    pub above: Option<String>,
    pub selected: bool,
    pub data: bool,
}

/// The last day there is: 31 December 9999.
const LAST: i64 = 2_958_465;

/// The number of a day.
pub(crate) fn day(y: i64, m: u32, d: u32) -> i64 {
    let (y, m) = if m > 2 { (y, m as i64 - 3) } else { (y - 1, m as i64 + 9) };
    let n = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d as i64 - 1 - 693_899;
    // For the sheet, 1900 had a 29 February.
    if n <= 60 { n - 1 } else { n }
}
/// First day of the step `n` is in, and of the next one.
fn step(level: Level, n: i64) -> (i64, i64) {
    let (y, m, _, _) = ooxml::format::date(n, false);
    let from = |m: u32| if m > 12 { day(y + 1, m - 12, 1) } else { day(y, m, 1) };
    match level {
        Level::Years => (day(y, 1, 1), day(y + 1, 1, 1)),
        Level::Quarters => {
            let first = (m - 1) / 3 * 3 + 1;
            (from(first), from(first + 3))
        }
        Level::Months => (from(m), from(m + 1)),
        Level::Days => (n, n + 1),
    }
}
/// The day of an item, if it is a date.
fn day_of(key: &str) -> Option<i64> {
    let n = key.replace(',', ".").parse::<f64>().ok()?;
    (1. ..LAST as f64 + 1.).contains(&n).then_some(n.floor() as i64)
}
fn iso(n: i64) -> String {
    let (y, m, d, _) = ooxml::format::date(n, false);
    format!("{y:04}-{m:02}-{d:02}T00:00:00")
}
/// The same with its time.
pub(crate) fn iso_time(n: f64) -> String {
    // A number of the cells, that may be of no day.
    let n = n.clamp(0., LAST as f64 + 0.999_99);
    let s = ((n - n.floor()) * 86_400.).round().min(86_399.) as u32;
    let t = iso(n.floor() as i64);
    format!("{}T{:02}:{:02}:{:02}", &t[..10], s / 3600, s / 60 % 60, s % 60)
}
/// Turns the numbers of the items of a field into dates, with what the list says of them.
pub(crate) fn date_items(shared: &mut Elem, all: &[Item], f1904: bool) {
    for e in shared.elems_mut().filter(|e| e.is("n")) {
        let Some(v) = e.attr("v").and_then(|v| v.parse::<f64>().ok()).filter(|v| *v >= 1. && *v < LAST as f64 + 1.) else { continue };
        let pre = match e.prefix() {
            "" => String::new(),
            p => format!("{p}:"),
        };
        e.name = format!("{pre}d").into();
        e.set_attr("v", &iso_time(if f1904 { v + 1462. } else { v }));
    }
    for k in ["containsMixedTypes", "containsNumber", "containsInteger", "minValue", "maxValue", "containsSemiMixedTypes", "containsBlank", "containsNonDate", "containsDate", "containsString", "minDate", "maxDate"] {
        shared.remove_attr(k);
    }
    for (k, v) in date_attrs(all, f1904) {
        shared.set_attr(k, &v);
    }
}
/// What a list of items that are dates says of them.
pub(crate) fn date_attrs(all: &[Item], f1904: bool) -> Vec<(&'static str, String)> {
    let moved = if f1904 { 1462. } else { 0. };
    let is_day = |n: f64| (1. ..LAST as f64 + 1.).contains(&n);
    let days = || all.iter().filter_map(|x| if let Item::Num(n) = x { Some(*n) } else { None }).filter(|n| is_day(*n));
    let (Some(a), Some(b)) = (days().reduce(f64::min), days().reduce(f64::max)) else { return crate::pivot_edit::shared_attrs(all) };
    let blank = all.contains(&Item::Empty);
    let texts = all.iter().any(|x| matches!(x, Item::Txt(_) | Item::Log(_) | Item::Error(_)));
    let numbers = all.iter().any(|x| matches!(x, Item::Num(n) if !is_day(*n)));
    let mut o = vec![];
    let mut set = |on: bool, k: &'static str, v: &str| {
        if on {
            o.push((k, v.to_string()));
        }
    };
    set(!blank && !texts, "containsSemiMixedTypes", "0");
    set(!numbers && !texts, "containsNonDate", "0");
    set(true, "containsDate", "1");
    set(!texts, "containsString", "0");
    set(blank, "containsBlank", "1");
    set(numbers || texts, "containsMixedTypes", "1");
    set(numbers, "containsNumber", "1");
    set(true, "minDate", &iso_time(a + moved));
    set(true, "maxDate", &iso((b + moved).floor() as i64 + 1));
    o
}
fn from_iso(s: &str) -> Option<i64> {
    crate::pivot_edit::date(s).map(|n| n.floor() as i64).filter(|n| (1..=LAST).contains(n))
}

/// The style of a timeline that names none, and the names of the built-in ones, with their kind (light, dark) and number.
pub const DEFAULT_STYLE: &str = "TimeSlicerStyleLight1";
pub fn styles() -> impl Iterator<Item = (String, usize, usize)> {
    ["Light", "Dark"].into_iter().enumerate().flat_map(|(k, n)| (1..=6).map(move |i| (format!("TimeSlicerStyle{n}{i}"), k, i)))
}

impl Slicer {
    /// The steps of a timeline, from the first year with dates to the last one, and whether some
    /// are missing for being too many.
    pub fn periods(&self) -> (Vec<Period>, bool) {
        let (Some(t), Source::Pivot { items, .. }) = (&self.time, &self.source) else { return Default::default() };
        let days: Vec<(i64, &Entry)> = items.iter().filter_map(|e| Some((day_of(&e.key)?, e))).collect();
        let (Some(a), Some(b)) = (days.iter().map(|x| x.0).min(), days.iter().map(|x| x.0).max()) else { return Default::default() };
        let end = step(Level::Years, b).1;
        // By days, only the months with dates at the ends.
        let (mut n, end) = if t.level == Level::Days { (step(Level::Months, a).0, step(Level::Months, b).1) } else { (step(Level::Years, a).0, end) };
        n = n.max(1);
        let short = ooxml::regional::current().months_short;
        let mut v: Vec<Period> = vec![];
        while n < end.min(LAST + 1) && v.len() < MAX_ITEMS {
            let (_, next) = step(t.level, n);
            let (y, m, d, _) = ooxml::format::date(n, false);
            let (label, above) = match t.level {
                Level::Years => (y.to_string(), None),
                Level::Quarters => (format!("{}{}", crate::labels::label("T"), (m - 1) / 3 + 1), (m == 1).then(|| y.to_string())),
                Level::Months => (short[m as usize - 1].to_string(), (m == 1).then(|| y.to_string())),
                Level::Days => (d.to_string(), (d == 1).then(|| format!("{} {y}", short[m as usize - 1]))),
            };
            let span = (n, next - 1);
            v.push(Period { span, label, above, selected: t.span.is_some_and(|s| s.0 <= span.1 && s.1 >= span.0), data: false });
            n = next;
        }
        let missing = n < end;
        let all = items.iter().all(|e| e.selected);
        for (d, e) in days {
            let k = v.partition_point(|p| p.span.1 < d);
            if let Some(p) = v.get_mut(k) {
                p.data |= e.data;
                p.selected |= t.span.is_none() && e.selected && !all;
            }
        }
        if t.span.is_none() && all {
            v.iter_mut().for_each(|p| p.selected = true);
        }
        (v, missing)
    }
    /// The days left in by a filter that is not of the timeline, if they are all those of some steps in
    /// a row.
    fn picked(&self) -> Option<Span> {
        let (Some(t), Source::Pivot { items, .. }) = (&self.time, &self.source) else { return None };
        if items.iter().all(|e| e.selected) {
            return None;
        }
        let days = || items.iter().filter(|e| e.selected).map(|e| day_of(&e.key));
        // Something that is not a day is in none of them.
        let (a, b) = days().try_fold((i64::MAX, 0), |(a, b), d| d.map(|d| (a.min(d), b.max(d))))?;
        let span = (a <= b).then(|| (step(t.level, a).0, step(t.level, b).1 - 1))?;
        items.iter().all(|e| e.selected || day_of(&e.key).is_none_or(|d| d < span.0 || d > span.1)).then_some(span)
    }
    /// What is chosen, in words.
    pub fn span_text(&self) -> String {
        let Some(t) = &self.time else { return String::new() };
        let Some((a, b)) = t.span.or_else(|| self.picked()) else {
            let all = !matches!(&self.source, Source::Pivot { items, .. } if items.iter().any(|e| !e.selected));
            return crate::labels::label(if all { "Todos los periodos" } else { "(Varios elementos)" }).into();
        };
        let short = ooxml::regional::current().months_short;
        let name = |n: i64| {
            let (y, m, d, _) = ooxml::format::date(n, false);
            let m0 = m as usize - 1;
            match t.level {
                Level::Years => y.to_string(),
                Level::Quarters => format!("{}{} {y}", crate::labels::label("T"), m0 / 3 + 1),
                Level::Months => format!("{} {y}", short[m0]),
                Level::Days => format!("{d} {} {y}", short[m0]),
            }
        };
        let (x, y) = (name(a), name(b));
        if x == y { x } else { format!("{x} – {y}") }
    }
}

/// The span a pivot table keeps of a field, if it has a filter between two dates.
pub(crate) fn filters(t: &Node) -> Vec<(usize, Span)> {
    let Some(list) = t.child("filters") else { return vec![] };
    list.all_items("filter")
        .filter(|f| f.attr("type") == Some("dateBetween"))
        .take(crate::pivot::MAX_FIELDS as usize)
        .filter_map(|f| {
            let v = f.find("customFilters")?;
            let of = |op: &str| v.all_items("customFilter").find(|x| x.attr("operator") == Some(op))?.num::<f64>("val").filter(|n| (1. ..LAST as f64 + 1.).contains(n)).map(|n| n.floor() as i64);
            Some((f.num("fld")?, (of("greaterThanOrEqual")?, of("lessThanOrEqual")?)))
        })
        .collect()
}
impl Definition {
    /// Leaves in only the days of a span of column `c`, or all of them.
    pub(crate) fn set_span(&mut self, l: &Workbook, c: usize, span: Option<Span>) {
        self.between.remove(&c);
        let grouped = self.grouped.contains_key(&c);
        if !grouped {
            self.hidden.remove(&c);
        }
        let Some(span) = span else { return };
        self.between.insert(c, span);
        if !grouped {
            let hidden = outside(&crate::pivot::raw_items(l, self, c, usize::MAX), span);
            if !hidden.is_empty() {
                self.hidden.insert(c, hidden);
            }
        }
    }
    /// Whether what is left in of column `c` is that span, or everything.
    pub(crate) fn spans(&self, l: &Workbook, c: usize, span: Option<Span>) -> bool {
        if self.grouped.contains_key(&c) {
            return self.between.get(&c) == span.as_ref();
        }
        let wanted = span.map(|x| outside(&crate::pivot::raw_items(l, self, c, usize::MAX), x)).unwrap_or_default();
        self.hidden.get(&c).map_or(wanted.is_empty(), |h| *h == wanted)
    }
    /// The days of column `c` with whether something is left of each one, and those left out.
    pub(crate) fn days(&self, l: &Workbook, c: usize) -> (Vec<(Item, bool)>, BTreeSet<String>) {
        let v = crate::pivot::dates_with_data(l, self, c);
        let out = if self.grouped.contains_key(&c) {
            self.between.get(&c).map(|x| outside(&v.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), *x)).unwrap_or_default()
        } else {
            self.hidden.get(&c).cloned().unwrap_or_default()
        };
        (v, out)
    }
}
/// The items a span leaves out.
pub(crate) fn outside(items: &[Item], span: Span) -> BTreeSet<String> {
    items.iter().map(Item::key).filter(|k| !day_of(k).is_some_and(|d| d >= span.0 && d <= span.1)).collect()
}
/// What the parts say of a timeline: its box and its cache.
pub(crate) fn read(s: &mut Slicer, n: &Node, cache: Option<&Node>) {
    s.show_caption = !matches!(n.attr("showHeader"), Some("0" | "false"));
    let level = n.num::<usize>("level").and_then(|k| LEVELS.get(k).copied()).unwrap_or_default();
    let span = cache.and_then(|c| c.child("state")).and_then(|x| x.child("selection")).and_then(|x| Some((from_iso(x.attr("startDate")?)?, from_iso(x.attr("endDate")?)?))).filter(|s| s.0 <= s.1);
    s.time = Some(Time { level, span, first: n.attr("scrollPosition").and_then(from_iso) });
}

impl Workbook {
    /// Fields of a pivot table that a timeline can show: those with dates and nothing else.
    pub fn date_fields(&self, d: &Definition) -> Vec<usize> {
        if self.f1904 {
            return vec![];
        }
        let Some(h) = self.sheets.get(d.sheet) else { return vec![] };
        (0..d.width())
            .filter(|c| {
                let col = d.origin.c0 + *c as u32;
                let mut some = false;
                (d.origin.f0 + 1..=d.origin.f1.min(h.used.0)).all(|f| match h.cell(f, col) {
                    None => true,
                    Some(x) if x.kind == crate::Kind::Blank => true,
                    Some(x) if x.kind == crate::Kind::Num => {
                        some = true;
                        (1. ..LAST as f64 + 1.).contains(&f64::from_bits(x.datum)) && self.styles.format(x.style).is_date()
                    }
                    _ => false,
                }) && some
            })
            .collect()
    }
}

impl Editor {
    /// Chooses the days from `span.0` to `span.1`; with `extend`, also what is between them and what was chosen.
    /// `None` shows everything.
    pub fn choose_span(&mut self, l: &mut Workbook, i: usize, o: usize, span: Option<Span>, extend: bool) -> R<()> {
        let s = l.slicer(i, o).cloned().ok_or("Esa segmentación ya no existe")?;
        let (Some(t), Source::Pivot { parts, field, .. }) = (&s.time, &s.source) else { return Err("Esa segmentación filtra algo que aquí no se conoce".into()) };
        let span = match (span, t.span) {
            (Some(a), Some(b)) if extend => Some((a.0.min(b.0), a.1.max(b.1))),
            (a, _) => a,
        };
        if span == t.span && (span.is_some() || matches!(&s.source, Source::Pivot { items, .. } if items.iter().all(|e| e.selected))) {
            return Ok(());
        }
        let focus = l.sheets.iter().enumerate().find_map(|(j, h)| Some((j, h.pivots[h.pivot_parts.iter().position(|p| parts.contains(p))?]))).ok_or("La tabla dinámica de esa segmentación ya no existe")?;
        self.whole(l, focus, |e, l| {
            // All the timelines that use the same cache show the same.
            for h in &mut l.sheets {
                let same: Vec<usize> = h.objects.iter().enumerate().filter(|(_, x)| matches!(&x.content, Content::Slicer(x) if x.time.is_some() && x.cache.eq_ignore_ascii_case(&s.cache))).map(|x| x.0).collect();
                for k in same {
                    if let Content::Slicer(x) = &mut Arc::make_mut(h).objects[k].content {
                        if let Some(t) = &mut Arc::make_mut(x).time {
                            t.span = span;
                        }
                    }
                }
            }
            for part in parts {
                let Some((j, k)) = l.sheets.iter().enumerate().find_map(|(j, h)| Some((j, h.pivot_parts.iter().position(|p| p == part)?))) else { continue };
                let mut d = e.read_pivot(l, j, k)?;
                let c = crate::slicers_edit::place(l, &d, field).ok_or("La tabla dinámica ya no tiene ese campo")?;
                d.set_span(l, c, span);
                e.unrecorded(|e| e.change_pivot(l, j, k, &d))?;
            }
            Ok(())
        })
    }
    /// Shows a timeline by years, quarters, months or days.
    pub fn time_level(&mut self, l: &mut Workbook, i: usize, o: usize, level: Level) -> R<()> {
        let s = l.slicer(i, o).cloned().ok_or("Esa segmentación ya no existe")?;
        let Some(t) = s.time.as_ref().filter(|t| t.level != level) else { return Ok(()) };
        let new = Time { level, first: None, ..t.clone() };
        self.whole(l, (i, crate::Range::single(0, 0)), |e, l| {
            e.timeline_part(&s, |x| {
                x.set_attr("level", &(level as usize).to_string());
                x.set_attr("selectionLevel", &(level as usize).to_string());
                x.remove_attr("scrollPosition");
            })?;
            if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                Arc::make_mut(x).time = Some(new);
            }
            Ok(())
        })
    }
    /// The title and the style of a timeline.
    pub(crate) fn change_timeline(&mut self, l: &mut Workbook, i: usize, o: usize, s: &Slicer, new: &Settings) -> R<()> {
        self.whole(l, (i, crate::Range::single(0, 0)), |e, l| {
            e.timeline_part(s, |x| {
                x.set_attr("caption", &new.caption);
                if new.show_caption { x.remove_attr("showHeader") } else { x.set_attr("showHeader", "0") };
                match &new.style {
                    Some(n) => x.set_attr("style", n),
                    None => x.remove_attr("style"),
                }
            })?;
            if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                let x = Arc::make_mut(x);
                (x.caption, x.show_caption, x.style) = (new.caption.clone(), new.show_caption, new.style.clone());
            }
            Ok(())
        })
    }
    fn timeline_part(&mut self, s: &Slicer, change: impl FnOnce(&mut Elem)) -> R<()> {
        if !self.package.exists(&s.part) {
            return Ok(());
        }
        edit(&mut self.package, &s.part, |a| {
            if let Some(x) = a.root.elems_mut().find(|x| x.is("timeline") && x.attr("name").is_some_and(|n| n.to_lowercase() == s.name.to_lowercase())) {
                change(x);
            }
            Ok(())
        })
        .map_err(err)
    }

    /// The span of each timeline of a pivot table as its filter leaves it: one that was changed
    /// from somewhere else no longer has it. Writes the filter of the pivot table.
    pub(crate) fn sync_spans(&mut self, l: &mut Workbook, part: &str, d: &Definition) -> R<()> {
        let mut spans: Vec<(usize, Option<Span>)> = vec![];
        for i in 0..l.sheets.len() {
            for o in 0..l.sheets[i].objects.len() {
                let Some(s) = l.slicer(i, o).cloned() else { continue };
                let (Some(t), Source::Pivot { parts, field, .. }) = (&s.time, &s.source) else { continue };
                if !parts.iter().any(|p| p == part) {
                    continue;
                }
                let Some(c) = crate::slicers_edit::place(l, d, field) else { continue };
                let span = t.span.filter(|x| d.spans(l, c, Some(*x)));
                if span != t.span {
                    if let Content::Slicer(x) = &mut Arc::make_mut(&mut l.sheets[i]).objects[o].content {
                        if let Some(t) = &mut Arc::make_mut(x).time {
                            t.span = span;
                        }
                    }
                }
                spans.push((c, span));
            }
        }
        if spans.is_empty() {
            return Ok(());
        }
        edit(&mut self.package, part, |a| {
            write_filters(a, &spans);
            Ok(())
        })
        .map_err(err)
    }
    /// The state of a timeline in its cache: what is chosen, tied to the filter of field `c` of the
    /// pivot table of that sheet, and from when to when there are dates.
    pub(crate) fn write_state(&mut self, s: &Slicer, id: u32, sheet: usize, c: usize) -> R<()> {
        let (Some(t), Source::Pivot { parts, items, .. }) = (&s.time, &s.source) else { return Ok(()) };
        if !self.package.exists(&s.cache_part) {
            return Ok(());
        }
        let days = || items.iter().filter_map(|e| day_of(&e.key));
        let mut tie: Vec<(&str, String)> = vec![];
        if let (Some(_), Some(p)) = (t.span, parts.first()) {
            let n = self.package.xml(p).map_err(err)?;
            let filter = n.child("filters").and_then(|x| x.all_items("filter").find(|f| f.attr("type") == Some("dateBetween") && f.num("fld") == Some(c))?.num::<u32>("id"));
            let book = self.workbook_part.clone();
            let tab = self.package.xml(&book).map_err(err)?.child("sheets").and_then(|s| s.all_items("sheet").nth(sheet)?.num::<u32>("sheetId"));
            if let (Some(f), Some(tab), Some(name)) = (filter, tab, n.attr("name")) {
                tie = vec![("filterId", f.to_string()), ("filterTabId", tab.to_string()), ("filterPivotName", name.to_string())];
            }
            tie.push(("singleRangeFilterState", "1".into()));
        }
        let bounds = days().min().zip(days().max()).map(|(a, b)| (step(Level::Years, a).0, step(Level::Years, b).1));
        edit(&mut self.package, &s.cache_part, |a| {
            let pre = match a.root.prefix() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            let dates = |a: &mut Tree, n: &str, x: Span| {
                let mut e = a.new(&format!("{pre}{n}"));
                e.set_attr("startDate", &iso(x.0));
                e.set_attr("endDate", &iso(x.1));
                Child::E(e)
            };
            let selection = t.span.map(|x| dates(a, "selection", x));
            let bounds = bounds.map(|x| dates(a, "bounds", x));
            let fresh = a.new(&format!("{pre}state"));
            if a.root.child("state").is_none() {
                let at = a.root.children.iter().position(|x| matches!(x, Child::E(e) if e.is("extLst"))).unwrap_or(a.root.children.len());
                a.root.children.insert(at, Child::E(fresh));
            }
            let Some(x) = a.root.child_mut("state") else { return Ok(()) };
            for (k, v) in [("minimalRefreshVersion", "6"), ("lastRefreshVersion", "6")] {
                if x.attr(k).is_none() {
                    x.set_attr(k, v);
                }
            }
            x.set_attr("pivotCacheId", &id.to_string());
            x.set_attr("filterType", if t.span.is_some() { "dateBetween" } else { "unknown" });
            for k in ["filterId", "filterTabId", "filterPivotName", "singleRangeFilterState"] {
                x.remove_attr(k);
            }
            for (k, v) in &tie {
                x.set_attr(k, v);
            }
            x.remove("selection");
            // It cannot go without its bounds: with no dates left, those it had.
            if bounds.is_some() {
                x.remove("bounds");
            }
            x.children.splice(0..0, selection.into_iter().chain(bounds));
            Ok(())
        })
        .map_err(err)
    }
}

/// The filters between dates of those fields, instead of the ones there were.
fn write_filters(a: &mut Tree, spans: &[(usize, Option<Span>)]) {
    let pre = match a.root.prefix() {
        "" => String::new(),
        p => format!("{p}:"),
    };
    if let Some(list) = a.root.child_mut("filters") {
        list.children.retain(|x| !matches!(x, Child::E(e) if e.attr("type").as_deref() == Some("dateBetween") && spans.iter().any(|s| e.attr("fld").as_deref() == Some(s.0.to_string().as_str()))));
        if list.elems().next().is_none() {
            a.root.remove("filters");
        }
    }
    let mut seen = BTreeSet::new();
    for (c, span) in spans {
        let (Some((from, to)), true) = (span, seen.insert(*c)) else { continue };
        if a.root.child("filters").is_none() {
            let x = a.new(&format!("{pre}filters"));
            let at = a.root.children.iter().position(|x| matches!(x, Child::E(e) if ["rowHierarchiesUsage", "colHierarchiesUsage", "extLst"].iter().any(|n| e.is(n)))).unwrap_or(a.root.children.len());
            a.root.children.insert(at, Child::E(x));
        }
        let used: BTreeSet<u32> = a.root.child("filters").into_iter().flat_map(|x| x.elems().filter_map(|e| e.attr("id")?.parse().ok())).collect();
        let id = (1..).find(|n| !used.contains(n)).unwrap_or(1);
        let p = &pre;
        let ns = match a.root.prefix() {
            "" => format!("xmlns=\"{}\"", crate::slicers_edit::M),
            p => format!("xmlns:{p}=\"{}\"", crate::slicers_edit::M),
        };
        let mut e = a.from_text(&format!(
            "<{p}filter {ns} fld=\"{c}\" type=\"dateBetween\" evalOrder=\"-1\" id=\"{id}\"><{p}autoFilter ref=\"A1\"><{p}filterColumn colId=\"0\"><{p}customFilters and=\"1\"><{p}customFilter operator=\"greaterThanOrEqual\" val=\"{from}\"/><{p}customFilter operator=\"lessThanOrEqual\" val=\"{to}\"/></{p}customFilters></{p}filterColumn></{p}autoFilter><{p}extLst><{p}ext uri=\"{{0605FD5F-26C8-4aeb-8148-2DB25E43C511}}\" xmlns:x15=\"{X15}\"><x15:pivotFilter useWholeDay=\"1\"/></{p}ext></{p}extLst></{p}filter>"
        ));
        e.remove_attr(ns.split('=').next().unwrap_or("xmlns"));
        if let Some(list) = a.root.child_mut("filters") {
            list.children.push(Child::E(e));
            let n = list.elems().count();
            list.set_attr("count", &n.to_string());
        }
    }
}

#[cfg(test)]
#[path = "timelines_tests.rs"]
mod tests;

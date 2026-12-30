//! What a chart remembers of its cells, as they are when saving: other programs take from there
//! its title and the names of its series, and those that only show the file, all of it.
use crate::edit::{err, Editor, R};
use crate::{areas, parse, Range, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Child, Elem, Tree};
use std::collections::{HashMap, HashSet};

/// References to more cells than these are left as they are, as when drawing.
const MOST: u64 = 20_000;
/// The same for a chart of Office 2016 that came with no data: a histogram counts many cells.
pub(crate) const MOST_MODERN: u64 = 200_000;
/// The levels of a tree of categories.
const MOST_LEVELS: u32 = 16;
/// And the cells of all the charts of a workbook: past these, the other charts stay as they came.
/// A long text counts as one more for every 32 bytes.
const MOST_IN_ALL: u64 = 2_000_000;

/// What has changed since the workbook was read: a chart as it came whose cells are not here has
/// nothing to look at, and reading them all is a good part of a quick saving.
#[derive(Clone, Default)]
pub(crate) struct Stale {
    /// Cells have moved from one place to another: any chart may be.
    pub all: bool,
    /// By the part of the sheet, a range with everything that was touched.
    sheets: HashMap<String, Range>,
}
impl Stale {
    /// Nothing at all has changed.
    pub fn is_empty(&self) -> bool {
        !self.all && self.sheets.is_empty()
    }
    pub fn touch(&mut self, part: &str, k: &crate::dump::Changes) {
        let rows = k.rows.keys().next().zip(k.rows.keys().next_back()).map(|(a, b)| Range { f0: *a, f1: *b, c0: 0, c1: MAX_COLS - 1 });
        let cols = k.cols.iter().map(|c| Range { f0: 0, f1: MAX_ROWS - 1, c0: c.0, c1: c.1 });
        // A filter or the height of the rows that say nothing hide any of them.
        let any = (k.filter || k.outline || k.default_height || k.default_width || k.rest || k.all).then_some(Range { f0: 0, f1: MAX_ROWS - 1, c0: 0, c1: MAX_COLS - 1 });
        let cells = k.cells.bounds();
        let was = self.sheets.get(part).copied();
        let sum = cells.into_iter().chain(cols).chain(rows).chain(any).chain(was).reduce(|a, b| Range { f0: a.f0.min(b.f0), f1: a.f1.max(b.f1), c0: a.c0.min(b.c0), c1: a.c1.max(b.c1) });
        if let Some(r) = sum {
            self.sheets.insert(part.into(), r);
        }
    }
    /// Whether some reference of the chart, which is looked for without reading its XML, has
    /// cells that were touched.
    fn asks(&self, chart: &[u8], l: &Workbook, parts: &[String]) -> bool {
        let Ok(s) = std::str::from_utf8(chart) else { return true };
        if self.all {
            // One with its own data has nothing to ask for.
            return ooxml::chart::modern::names_in(s).next().is_some();
        }
        ooxml::chart::modern::names_in(s).any(|f| {
            if f.contains('&') {
                return true;
            }
            let Some((sheet, cells)) = l.chart_ref(f).rsplit_once('!') else { return false };
            let (Some(i), Some(r)) = (l.sheet_index(&parse::sheet_name(&format!("{sheet}!"))), Range::read(cells)) else { return false };
            parts.get(i).is_some_and(|p| self.touched(p, r))
        })
    }
    /// Whether some of those cells were touched.
    pub fn touched(&self, part: &str, r: Range) -> bool {
        self.all || self.sheets.get(part).is_some_and(|t| areas::intersect(*t, r).is_some())
    }
}

impl Editor {
    pub(crate) fn refresh_charts(&mut self, l: &Workbook) -> R<()> {
        let parts: Vec<String> = self.package.names().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")).map(String::from).collect();
        // Those made or changed here are always looked at.
        let ours: HashSet<String> = self.package.changes.values().map(|c| c.0.clone()).collect();
        let mut left = MOST_IN_ALL;
        for p in parts {
            if left == 0 {
                break;
            }
            let b = self.package.part(&p).map_err(err)?;
            let mine = ours.contains(&p);
            if !mine && !self.stale.asks(&b, l, &self.parts) {
                continue;
            }
            // One that is damaged stays as it came.
            let Ok(mut t) = Tree::read(&b) else { continue };
            let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
            // Those of a pivot table are made again when it changes, and only have its data.
            let pivot = root.child("pivotSource").is_some();
            let changed = each(&mut root, "", l, (mine, pivot), &mut t, &mut left);
            t.root = root;
            if changed {
                self.package.set(&p, t.write());
            }
        }
        Ok(())
    }
}

/// The charts of 2016 that only say where their data is, as Excel leaves them.
fn bare(e: &Elem) -> bool {
    (e.is("strDim") || e.is("numDim")) && e.child("lvl").is_none() && e.child("f").is_some()
}
pub(crate) fn any_bare(q: &mut ooxml::Package) -> bool {
    let parts: Vec<String> = q.names().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")).map(String::from).collect();
    parts.iter().any(|p| {
        let Some(b) = q.part(p).ok().filter(|b| memchr::memmem::find(b, ooxml::chart::modern::NAMESPACE.as_bytes()).is_some()) else { return false };
        let mut found = false;
        if let Ok(t) = Tree::read(&b) {
            t.root.walk(&mut |e| found |= bare(e));
        }
        found
    })
}
/// They get what their cells have, for those that do not look there.
pub(crate) fn fill_bare(q: &mut ooxml::Package, l: &Workbook) {
    fn go(e: &mut Elem, l: &Workbook, t: &mut Tree, left: &mut u64) -> bool {
        if !bare(e) {
            return e.elems_mut().fold(false, |any, x| go(x, l, t, left) | any);
        }
        let Some((h, r, n)) = placed(e, l, left, MOST_MODERN) else { return false };
        let (rows, cols) = (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1);
        let levels = if e.is("numDim") || rows == 1 || cols == 1 { 1 } else if e.child("f").and_then(|f| f.attr("dir")).as_deref() == Some("row") { rows } else { cols };
        if levels > MOST_LEVELS {
            return false;
        }
        let pre = e.prefix().to_string();
        let name = if pre.is_empty() { "lvl".to_string() } else { format!("{pre}:lvl") };
        for _ in 0..levels {
            let mut x = t.new(&name);
            if e.is("numDim") {
                x.set_attr("formatCode", "General");
            }
            e.children.push(Child::E(x));
        }
        points(e, (h, r, n), l, t, left);
        true
    }
    let parts: Vec<String> = q.names().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")).map(String::from).collect();
    let mut left = MOST_IN_ALL;
    for p in parts {
        let Some(b) = q.part(&p).ok().filter(|b| memchr::memmem::find(b, ooxml::chart::modern::NAMESPACE.as_bytes()).is_some()) else { continue };
        let Ok(mut t) = Tree::read(&b) else { continue };
        let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
        let any = go(&mut root, l, &mut t, &mut left);
        t.root = root;
        if any {
            q.set(&p, t.write());
        }
    }
}

/// A chart part with what its cells have now.
pub(crate) fn with_values(l: &Workbook, b: Vec<u8>) -> Vec<u8> {
    let Ok(mut t) = Tree::read(&b) else { return b };
    let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
    let changed = each(&mut root, "", l, (false, false), &mut t, &mut MOST_IN_ALL.clone());
    t.root = root;
    if changed { t.write() } else { b }
}
/// If it is ours, also how their numbers are written is that of the cells.
fn each(e: &mut Elem, parent: &str, l: &Workbook, how: (bool, bool), t: &mut Tree, left: &mut u64) -> bool {
    if ["strRef", "numRef", "multiLvlStrRef", "datalabelsRange"].iter().any(|k| e.is(k)) {
        return written(e, parent, l, how.0) | (!how.1 && refresh(e, parent, l, t, left).unwrap_or(false));
    }
    if ["strDim", "numDim", "txData"].iter().any(|k| e.is(k)) {
        return modern(e, l, t, left).unwrap_or(false);
    }
    let name = e.local().to_string();
    let mut changed = false;
    for c in e.elems_mut() {
        changed |= each(c, &name, l, how, t, left);
    }
    changed
}

/// The format of the numbers, that of the first cell: an axis may follow it. The one that another
/// program wrote stays, unless it says nothing.
fn written(e: &mut Elem, parent: &str, l: &Workbook, mine: bool) -> bool {
    if !e.is("numRef") || !matches!(parent, "val" | "yVal" | "xVal" | "bubbleSize") {
        return false;
    }
    let now = placed(e, l, &mut u64::MAX.clone(), MOST).map(|(h, r, _)| h.cell(r.f0, r.c0).map_or("General".into(), |c| l.styles.format(c.style).code().to_string()));
    let Some(was) = e.child_mut("numCache").and_then(|c| c.child_mut("formatCode")) else { return false };
    let now = now.map(|c| if c == "@" { "General".into() } else { c }).filter(|c| *c != was.text() && (mine || was.text() == "General"));
    now.is_some_and(|c| {
        was.set_text(&c);
        true
    })
}
/// The cells of a reference, if they are all seen and there is room for them.
fn place<'a>(e: &Elem, l: &'a Workbook, left: &mut u64) -> Option<(&'a crate::Sheet, Range, u64)> {
    let (h, r, count) = placed(e, l, left, MOST)?;
    let hidden = (r.f0..=r.f1).any(|f| h.height.size(f) <= 0.) || (r.c0..=r.c1).any(|c| h.width.size(c) <= 0.);
    (!hidden).then_some((h, r, count))
}
fn placed<'a>(e: &Elem, l: &'a Workbook, left: &mut u64, most: u64) -> Option<(&'a crate::Sheet, Range, u64)> {
    let f = e.child("f")?.text();
    let (sheet, cells) = l.chart_ref(f.trim()).rsplit_once('!')?;
    let h = &l.sheets[l.sheet_index(&parse::sheet_name(&format!("{sheet}!")))?];
    let r = Range::read(cells)?;
    let count = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
    if count > most {
        return None;
    }
    if count > *left {
        *left = 0;
        return None;
    }
    *left -= count;
    Some((h, r, count))
}
/// The data, or the text, of a chart of Office 2016: the points have their text inside.
fn modern(e: &mut Elem, l: &Workbook, t: &mut Tree, left: &mut u64) -> Option<bool> {
    let place = place(e, l, left)?;
    points(e, place, l, t, left)
}
fn points(e: &mut Elem, (h, r, _): (&crate::Sheet, Range, u64), l: &Workbook, t: &mut Tree, left: &mut u64) -> Option<bool> {
    let text = |f: u32, c: u32| l.visible(h, f, c);
    let all = || (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (f, c)));
    if e.is("txData") {
        let now = all().map(|(f, c)| text(f, c)).collect::<Vec<_>>().join(" ");
        let v = e.child_mut("v")?;
        let changed = v.text() != now;
        if changed {
            v.set_text(&now);
        }
        return Some(changed);
    }
    let numbers = e.is("numDim");
    let levels = e.elems().filter(|x| x.is("lvl")).count() as u32;
    let (rows, cols) = (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1);
    let down = cols == levels;
    if levels == 0 || levels > 1 && !down && rows != levels {
        return None;
    }
    let mut changed = false;
    for (i, x) in e.elems_mut().filter(|x| x.is("lvl")).enumerate() {
        let i = i as u32;
        let cells: Vec<(u32, u32)> = if levels == 1 { all().collect() } else if down { (r.f0..=r.f1).map(|f| (f, r.c1 - i)).collect() } else { (r.c0..=r.c1).map(|c| (r.f1 - i, c)).collect() };
        let now: Vec<Option<String>> = cells.into_iter().map(|(f, c)| if numbers { h.cell(f, c).and_then(|x| l.number(x)).map(|n| n.to_string()) } else { Some(text(f, c)).filter(|s| !s.is_empty()) }).collect();
        *left = left.saturating_sub(now.iter().flatten().map(|x| x.len() as u64 / 32).sum());
        if *left == 0 {
            return None;
        }
        let mut was: Vec<Option<String>> = vec![None; now.len()];
        for p in x.elems().filter(|p| p.is("pt")) {
            if let Some(w) = p.attr("idx").and_then(|i| i.parse::<usize>().ok()).and_then(|i| was.get_mut(i)) {
                *w = Some(p.text());
            }
        }
        let same = |a: &Option<String>, b: &Option<String>| match (a, b) {
            (Some(a), Some(b)) if numbers => a.parse::<f64>().ok() == b.trim().parse::<f64>().ok(),
            (a, b) => a == b,
        };
        if x.attr("ptCount").is_some_and(|n| n == now.len().to_string()) && now.iter().zip(&was).all(|(a, b)| same(a, b)) {
            continue;
        }
        changed = true;
        let pre = x.prefix().to_string();
        let name = if pre.is_empty() { "pt".to_string() } else { format!("{pre}:pt") };
        x.children.retain(|c| !matches!(c, Child::E(e) if e.is("pt")));
        x.set_attr("ptCount", &now.len().to_string());
        for (i, a) in now.into_iter().enumerate() {
            let Some(a) = a else { continue };
            let mut p = t.new(&name);
            p.set_attr("idx", &i.to_string());
            p.set_text(&a);
            x.children.push(Child::E(p));
        }
    }
    Some(changed)
}

/// The points of a reference that is read and whose cells are all seen: the hidden ones do not go
/// in the chart, and which it had is not known.
fn refresh(e: &mut Elem, parent: &str, l: &Workbook, t: &mut Tree, left: &mut u64) -> Option<bool> {
    let (h, r, count) = place(e, l, left)?;
    let numbers = e.is("numRef");
    if e.is("multiLvlStrRef") {
        return levels(e, l, h, r, t, left);
    }
    let of = |f, c| match numbers {
        true => h.cell(f, c).and_then(|x| l.number(x)).map(|n| n.to_string()),
        false => Some(l.visible(h, f, c)).filter(|s| !s.is_empty()),
    };
    let mut now: Vec<Option<String>> = Vec::with_capacity(count as usize);
    for (f, c) in (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))) {
        let x = of(f, c);
        *left = left.saturating_sub(x.as_ref().map_or(0, |x| x.len() as u64 / 32));
        if *left == 0 {
            return None;
        }
        now.push(x);
    }
    // Texts where numbers are asked for are counted: 1, 2, 3… Among numbers, an empty cell is a point without one.
    if numbers && matches!(parent, "cat" | "xVal") && now.iter().any(Option::is_none) {
        let text = |(k, f, c): (usize, u32, u32)| now[k].is_none() && !l.visible(h, f, c).is_empty();
        let cells = (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).enumerate().map(|(k, (f, c))| (k, f, c));
        if now.iter().all(Option::is_none) || cells.into_iter().any(text) {
            now = (1..=now.len()).map(|n| Some(n.to_string())).collect();
        }
    }
    let kind = if numbers { "numCache" } else if e.is("datalabelsRange") { "dlblRangeCache" } else { "strCache" };
    renew(e.child_mut(kind)?, now, numbers, true, t)
}

/// Categories in several columns, or rows if there are more columns than rows: the first level
/// is the last of them.
fn levels(e: &mut Elem, l: &Workbook, h: &crate::Sheet, r: Range, t: &mut Tree, left: &mut u64) -> Option<bool> {
    let cache = e.child_mut("multiLvlStrCache")?;
    let across = cache.elems().filter(|x| x.is("lvl")).count() as u32;
    let (rows, cols) = (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1);
    // How it goes is what its levels and its points say.
    let points = cache.child("ptCount").and_then(|c| c.attr("val")).and_then(|v| v.parse::<u32>().ok());
    let down = cols == across && (rows != across || points == Some(rows));
    if !down && rows != across {
        return None;
    }
    let mut changed = false;
    for (i, x) in cache.elems_mut().filter(|x| x.is("lvl")).enumerate() {
        let i = i as u32;
        let now: Vec<Option<String>> = if down { (r.f0..=r.f1).map(|f| (f, r.c1 - i)).collect::<Vec<_>>() } else { (r.c0..=r.c1).map(|c| (r.f1 - i, c)).collect() }.into_iter().map(|(f, c)| Some(l.visible(h, f, c)).filter(|s| !s.is_empty())).collect();
        *left = left.saturating_sub(now.iter().flatten().map(|x| x.len() as u64 / 32).sum());
        if *left == 0 {
            return None;
        }
        changed |= renew(x, now, false, false, t)?;
    }
    Some(changed)
}

/// Leaves the points of a cache as they are `now`. Those that say the same stay as they came.
fn renew(cache: &mut Elem, now: Vec<Option<String>>, numbers: bool, counted: bool, t: &mut Tree) -> Option<bool> {
    let mut was: Vec<Option<&Elem>> = vec![None; now.len()];
    let whole = !counted || cache.child("ptCount").and_then(|c| c.attr("val")).is_some_and(|n| n == now.len().to_string());
    for p in cache.elems().filter(|p| p.is("pt")) {
        if let Some(x) = p.attr("idx").and_then(|i| i.parse::<usize>().ok()).and_then(|i| was.get_mut(i)) {
            *x = Some(p);
        }
    }
    let same = |a: &Option<String>, p: Option<&Elem>| match (a, p.and_then(|p| p.child("v")).map(|v| v.text())) {
        (None, None) => true,
        (Some(a), Some(b)) if numbers => a.parse::<f64>().ok() == b.trim().parse::<f64>().ok(),
        (Some(a), Some(b)) => *a == b,
        _ => false,
    };
    if whole && now.iter().zip(&was).all(|(a, p)| same(a, *p)) {
        return Some(false);
    }
    let was: Vec<Option<Elem>> = now.iter().zip(was).map(|(a, p)| p.filter(|_| same(a, p)).cloned()).collect();
    // The cache of the labels that are in cells is of an extension, and what is inside is not.
    let pre = cache.elems().next().unwrap_or(cache).prefix().to_string();
    let pre = if pre.is_empty() { pre } else { format!("{pre}:") };
    cache.children.retain(|c| !matches!(c, Child::E(e) if e.is("pt") || e.is("ptCount")));
    let mut points = vec![];
    if counted {
        let mut n = t.new(&format!("{pre}ptCount"));
        n.set_attr("val", &now.len().to_string());
        points.push(n);
    }
    for (i, (a, p)) in now.into_iter().zip(was).enumerate() {
        let Some(a) = a else { continue };
        let p = p.unwrap_or_else(|| {
            let (mut p, mut v) = (t.new(&format!("{pre}pt")), t.new(&format!("{pre}v")));
            p.set_attr("idx", &i.to_string());
            v.set_text(&a);
            p.children.push(Child::E(v));
            p
        });
        points.push(p);
    }
    let at = cache.children.iter().position(|c| matches!(c, Child::E(e) if e.is("formatCode"))).map_or(0, |i| i + 1);
    cache.children.splice(at..at, points.into_iter().map(Child::E));
    Some(true)
}

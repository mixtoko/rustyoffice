//! What a chart remembers of its cells, as they are when saving: other programs take from there
//! its title and the names of its series, and those that only show the file, all of it.
use crate::edit::{err, Editor, R};
use crate::{areas, parse, Range, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Child, Elem, Tree};
use std::collections::{HashMap, HashSet};

/// References to more cells than these are left as they are, as when drawing.
const MOST: u64 = 20_000;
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
    pub fn touch(&mut self, part: &str, k: &crate::dump::Changes) {
        let rows = k.rows.keys().next().zip(k.rows.keys().next_back()).map(|(a, b)| Range { f0: *a, f1: *b, c0: 0, c1: MAX_COLS - 1 });
        let cols = k.cols.iter().map(|c| Range { f0: 0, f1: MAX_ROWS - 1, c0: c.0, c1: c.1 });
        // A filter or the height of the rows that say nothing hide any of them.
        let any = (k.filter || k.outline || k.default_height).then_some(Range { f0: 0, f1: MAX_ROWS - 1, c0: 0, c1: MAX_COLS - 1 });
        let cells = k.cells.keys().map(|&(f, c)| Range { f0: f, f1: f, c0: c, c1: c });
        let was = self.sheets.get(part).copied();
        let sum = cells.chain(cols).chain(rows).chain(any).chain(was).reduce(|a, b| Range { f0: a.f0.min(b.f0), f1: a.f1.max(b.f1), c0: a.c0.min(b.c0), c1: a.c1.max(b.c1) });
        if let Some(r) = sum {
            self.sheets.insert(part.into(), r);
        }
    }
    /// Whether some reference of the chart, which is looked for without reading its XML, has
    /// cells that were touched.
    fn asks(&self, chart: &[u8], l: &Workbook, parts: &[String]) -> bool {
        if self.all {
            return true;
        }
        let Ok(s) = std::str::from_utf8(chart) else { return true };
        s.split('<').filter_map(|x| x.strip_prefix("c:f>").or_else(|| x.strip_prefix("f>")).or_else(|| x.split_once(":f>").filter(|p| !p.0.contains([' ', '/', '>'])).map(|p| p.1))).any(|f| {
            if f.contains('&') {
                return true;
            }
            let Some((sheet, cells)) = f.trim().rsplit_once('!') else { return false };
            let (Some(i), Some(r)) = (l.sheet_index(&parse::sheet_name(&format!("{sheet}!"))), Range::read(cells)) else { return false };
            parts.get(i).and_then(|p| self.sheets.get(p)).is_some_and(|t| areas::intersect(*t, r).is_some())
        })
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
            if !ours.contains(&p) && !self.stale.asks(&b, l, &self.parts) {
                continue;
            }
            // One that is damaged stays as it came.
            let Ok(mut t) = Tree::read(&b) else { continue };
            let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
            let changed = each(&mut root, "", l, &mut t, &mut left);
            t.root = root;
            if changed {
                self.package.set(&p, t.write());
            }
        }
        Ok(())
    }
}

fn each(e: &mut Elem, parent: &str, l: &Workbook, t: &mut Tree, left: &mut u64) -> bool {
    if e.is("strRef") || e.is("numRef") {
        return refresh(e, parent, l, t, left).unwrap_or(false);
    }
    let name = e.local().to_string();
    let mut changed = false;
    for c in e.elems_mut() {
        changed |= each(c, &name, l, t, left);
    }
    changed
}

/// The points of a reference that is read and whose cells are all seen: the hidden ones do not go
/// in the chart, and which it had is not known.
fn refresh(e: &mut Elem, parent: &str, l: &Workbook, t: &mut Tree, left: &mut u64) -> Option<bool> {
    let f = e.child("f")?.text();
    let (sheet, cells) = f.trim().rsplit_once('!')?;
    let h = &l.sheets[l.sheet_index(&parse::sheet_name(&format!("{sheet}!")))?];
    let r = Range::read(cells)?;
    let count = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
    if count > MOST {
        return None;
    }
    if count > *left {
        *left = 0;
        return None;
    }
    *left -= count;
    if (r.f0..=r.f1).any(|f| h.height.size(f) <= 0.) || (r.c0..=r.c1).any(|c| h.width.size(c) <= 0.) {
        return None;
    }
    let numbers = e.is("numRef");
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
    // Texts where numbers are asked for are counted: 1, 2, 3…
    if numbers && matches!(parent, "cat" | "xVal") && now.iter().any(Option::is_none) {
        return None;
    }
    let kind = if numbers { "numCache" } else { "strCache" };
    let cache = e.child(kind)?;
    let mut was: Vec<Option<&Elem>> = vec![None; now.len()];
    let whole = cache.child("ptCount").and_then(|c| c.attr("val")).is_some_and(|n| n == now.len().to_string());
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
    let cache = e.child_mut(kind)?;
    let pre = cache.prefix().to_string();
    let pre = if pre.is_empty() { pre } else { format!("{pre}:") };
    cache.children.retain(|c| !matches!(c, Child::E(e) if e.is("pt") || e.is("ptCount")));
    let mut points = vec![t.new(&format!("{pre}ptCount"))];
    points[0].set_attr("val", &now.len().to_string());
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

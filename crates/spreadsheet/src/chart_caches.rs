//! What a chart remembers of its cells, as they are when saving: other programs take from there
//! its title and the names of its series, and those that only show the file, all of it.
use crate::edit::{err, Editor, R};
use crate::{parse, Range, Workbook};
use ooxml::tree::{Child, Elem, Tree};

/// References to more cells than these are left as they are, as when drawing.
const MOST: u64 = 20_000;

impl Editor {
    pub(crate) fn refresh_charts(&mut self, l: &Workbook) -> R<()> {
        let parts: Vec<String> = self.package.names().filter(|n| n.starts_with("xl/charts/chart") && n.ends_with(".xml")).map(String::from).collect();
        for p in parts {
            let b = self.package.part(&p).map_err(err)?;
            // One that is damaged stays as it came.
            let Ok(mut t) = Tree::read(&b) else { continue };
            let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
            let changed = each(&mut root, "", l, &mut t);
            t.root = root;
            if changed {
                self.package.set(&p, t.write());
            }
        }
        Ok(())
    }
}

fn each(e: &mut Elem, parent: &str, l: &Workbook, t: &mut Tree) -> bool {
    if e.is("strRef") || e.is("numRef") {
        return refresh(e, parent, l, t).unwrap_or(false);
    }
    let name = e.local().to_string();
    let mut changed = false;
    for c in e.elems_mut() {
        changed |= each(c, &name, l, t);
    }
    changed
}

/// The points of a reference that is read and whose cells are all seen: the hidden ones do not go
/// in the chart, and which it had is not known.
fn refresh(e: &mut Elem, parent: &str, l: &Workbook, t: &mut Tree) -> Option<bool> {
    let f = e.child("f")?.text();
    let (sheet, cells) = f.trim().rsplit_once('!')?;
    let h = &l.sheets[l.sheet_index(&parse::sheet_name(&format!("{sheet}!")))?];
    let r = Range::read(cells)?;
    let count = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
    if count > MOST || (r.f0..=r.f1).any(|f| h.height.size(f) <= 0.) || (r.c0..=r.c1).any(|c| h.width.size(c) <= 0.) {
        return None;
    }
    let numbers = e.is("numRef");
    let of = |f, c| match numbers {
        true => h.cell(f, c).and_then(|x| l.number(x)).map(|n| n.to_string()),
        false => Some(l.visible(h, f, c)).filter(|s| !s.is_empty()),
    };
    let now: Vec<Option<String>> = (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| of(f, c)).collect();
    // Texts where numbers are asked for are counted: 1, 2, 3…
    if numbers && matches!(parent, "cat" | "xVal") && now.iter().any(Option::is_none) {
        return None;
    }
    let cache = e.child_mut(if numbers { "numCache" } else { "strCache" })?;
    let mut was: Vec<Option<Elem>> = vec![None; now.len()];
    let whole = cache.child("ptCount").and_then(|c| c.attr("val")).is_some_and(|n| n == now.len().to_string());
    for p in cache.elems().filter(|p| p.is("pt")) {
        if let Some(x) = p.attr("idx").and_then(|i| i.parse::<usize>().ok()).and_then(|i| was.get_mut(i)) {
            *x = Some(p.clone());
        }
    }
    let same = |a: &Option<String>, p: &Option<Elem>| match (a, p.as_ref().and_then(|p| p.child("v")).map(|v| v.text())) {
        (None, None) => true,
        (Some(a), Some(b)) if numbers => a.parse::<f64>().ok() == b.trim().parse::<f64>().ok(),
        (Some(a), Some(b)) => *a == b,
        _ => false,
    };
    if whole && now.iter().zip(&was).all(|(a, p)| same(a, p)) {
        return Some(false);
    }
    let pre = cache.prefix().to_string();
    let pre = if pre.is_empty() { pre } else { format!("{pre}:") };
    cache.children.retain(|c| !matches!(c, Child::E(e) if e.is("pt") || e.is("ptCount")));
    let mut points = vec![t.new(&format!("{pre}ptCount"))];
    points[0].set_attr("val", &now.len().to_string());
    for (i, (a, p)) in now.into_iter().zip(was).enumerate() {
        let same = same(&a, &p);
        let Some(a) = a else { continue };
        let p = p.filter(|_| same).unwrap_or_else(|| {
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

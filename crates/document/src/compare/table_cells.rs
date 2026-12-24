//! Accepting and rejecting the cells of a table that have been inserted or deleted: when a whole
//! column of its grid goes, the cells across it get narrower.
use ooxml::light_sort::LightSort as _;
use super::resolve::{self, deletes};
use ooxml::tree::{Child, Elem};
use std::collections::{HashMap, HashSet};

/// Word's limit of columns.
const MAX_COLUMNS: usize = 63;

fn set(e: &mut Elem, n: &str, v: &str) {
    let pre = e.prefix().to_string();
    e.set_attr(&if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") }, v);
}
fn number(pr: Option<&Elem>, n: &str) -> Option<usize> {
    pr?.child(n)?.attr("val")?.parse().ok()
}
fn span(c: &Elem) -> usize {
    number(c.child("tcPr"), "gridSpan").unwrap_or(1).clamp(1, MAX_COLUMNS)
}
fn skipped(r: &Elem, n: &str) -> usize {
    number(r.child("trPr"), n).unwrap_or(0).min(MAX_COLUMNS)
}
pub(crate) fn cells(r: &Elem) -> impl Iterator<Item = &Elem> {
    r.elems().filter(|x| x.is("tc"))
}
pub(crate) fn rows(t: &Elem) -> impl Iterator<Item = &Elem> {
    t.elems().filter(|x| x.is("tr"))
}
/// The mark of a cell that has been inserted or deleted; of both, the deletion.
pub(crate) fn mark(c: &Elem) -> Option<&Elem> {
    let mut v = c.child("tcPr")?.elems().filter(|x| matches!(x.local(), "cellIns" | "cellDel"));
    let first = v.next()?;
    Some(if deletes(first) { first } else { v.next().unwrap_or(first) })
}
pub(crate) fn is_mark(e: &Elem) -> bool {
    matches!(e.local(), "cellIns" | "cellDel")
}
/// Columns of the grid that each cell of a row covers.
pub(crate) fn places(r: &Elem) -> Vec<(usize, usize)> {
    let mut g = skipped(r, "gridBefore");
    cells(r)
        .map(|c| {
            let a = g;
            g += span(c);
            (a, g)
        })
        .collect()
}
/// The widths of the cells and of the table, from the grid.
pub(crate) fn fit(t: &mut Elem) {
    let width = |c: &Elem| c.attr("w").and_then(|w| w.parse::<f32>().ok()).filter(|w| w.is_finite()).unwrap_or(0.);
    let g: Vec<f32> = t.child("tblGrid").map(|g| g.elems().filter(|c| c.is("gridCol")).map(width).collect()).unwrap_or_default();
    if g.is_empty() || g.iter().any(|w| *w <= 0.) {
        return;
    }
    let as_text = |w: f32| (w.round() as i64).to_string();
    if let Some(w) = t.child_mut("tblPr").and_then(|p| p.child_mut("tblW")).filter(|w| w.attr("type").as_deref() == Some("dxa")) {
        set(w, "w", &as_text(g.iter().sum()));
    }
    for r in t.elems_mut().filter(|x| x.is("tr")) {
        let p = places(r);
        for (c, (a, b)) in r.elems_mut().filter(|x| x.is("tc")).zip(p) {
            // Those in percentages or automatic stay as they are.
            if let Some(w) = c.child_mut("tcPr").and_then(|p| p.child_mut("tcW")).filter(|w| matches!(w.attr("type").as_deref(), None | Some("dxa"))) {
                set(w, "w", &as_text(g.iter().skip(a).take(b - a).sum()));
                set(w, "type", "dxa");
            }
        }
    }
}
/// Takes away some cells. The columns of the grid that nothing else begins or ends in go too.
fn remove(t: &mut Elem, goes: &HashSet<u32>) {
    let mut out: HashSet<usize> = rows(t).flat_map(|r| cells(r).zip(places(r)).filter(|(c, _)| goes.contains(&c.id)).flat_map(|(_, p)| p.0..p.1).collect::<Vec<_>>()).collect();
    for r in rows(t) {
        for (_, p) in cells(r).zip(places(r)).filter(|(c, _)| !goes.contains(&c.id)) {
            // One that stays has to keep some column.
            if (p.0..p.1).all(|g| out.contains(&g)) {
                (p.0..p.1).for_each(|g| { out.remove(&g); });
            }
        }
    }
    for x in t.elems_mut() {
        if x.is("tblGrid") {
            let mut n = 0;
            x.children.retain(|h| {
                let col = matches!(h, Child::E(c) if c.is("gridCol"));
                n += col as usize;
                !(col && out.contains(&(n - 1)))
            });
        } else if x.is("tr") {
            let p = places(x);
            let (before, after) = (skipped(x, "gridBefore"), skipped(x, "gridAfter"));
            let end = p.last().map_or(before, |q| q.1);
            let lost = |a: usize, b: usize| (a..b).filter(|g| out.contains(g)).count();
            for (n, was, less, w) in [("gridBefore", before, lost(0, before), "wBefore"), ("gridAfter", after, lost(end, end + after), "wAfter")] {
                let Some(pr) = x.child_mut("trPr").filter(|_| less > 0) else { continue };
                pr.remove(w);
                if was > less {
                    pr.child_mut(n).map(|g| set(g, "val", &(was - less).to_string()));
                } else {
                    pr.remove(n);
                }
            }
            for (c, q) in x.elems_mut().filter(|c| c.is("tc")).zip(&p) {
                let less = lost(q.0, q.1);
                let Some(pr) = c.child_mut("tcPr").filter(|_| less > 0 && less < q.1 - q.0) else { continue };
                if q.1 - q.0 - less > 1 {
                    pr.child_mut("gridSpan").map(|g| set(g, "val", &(q.1 - q.0 - less).to_string()));
                } else {
                    pr.remove("gridSpan");
                }
            }
            x.children.retain(|h| !matches!(h, Child::E(c) if goes.contains(&c.id)));
        }
    }
    if !out.is_empty() {
        fit(t);
    }
}
/// Accepts or rejects the cells inserted or deleted of a table, all of them or `only` some: their
/// marks go, and the cells that do not stay.
pub(crate) fn resolve_cells(t: &mut Elem, accept: bool, only: Option<&HashSet<u32>>) {
    let mut goes = HashSet::new();
    let mut left = false;
    for c in t.elems_mut().filter(|x| x.is("tr")).flat_map(|r| r.elems_mut()).filter(|x| x.is("tc")) {
        if mark(c).is_none() {
            continue;
        }
        if only.is_some_and(|v| !v.contains(&c.id)) {
            left = true;
            continue;
        }
        if resolve::take_state(c.child_mut("tcPr"), accept) == Some(false) {
            goes.insert(c.id);
        }
    }
    // Rejecting them all, the widths they had are told.
    let told = !accept && !left && t.child("tblGrid").is_some_and(|g| g.child("tblGridChange").is_some());
    if told {
        for r in t.elems_mut().filter(|x| x.is("tr")) {
            r.children.retain(|h| !matches!(h, Child::E(c) if goes.contains(&c.id)));
        }
    } else if !goes.is_empty() {
        remove(t, &goes);
    }
    // With none left, the widths that changed for them are settled with them.
    if only.is_some() && !left {
        if let Some(g) = t.child_mut("tblGrid") {
            resolve::resolve(g, accept);
        }
        if let Some(p) = t.child_mut("tblPr") {
            settle(p, &["tblW"], accept);
        }
        for r in t.elems_mut().filter(|x| x.is("tr")) {
            for x in r.elems_mut() {
                if x.is("trPr") {
                    settle(x, &["gridBefore", "gridAfter", "wBefore", "wAfter"], accept);
                } else if let Some(p) = x.child_mut("tcPr") {
                    settle(p, &["tcW", "gridSpan"], accept);
                }
            }
        }
    }
}
/// Of a change of properties, only those of these names.
fn settle(pr: &mut Elem, names: &[&str], accept: bool) {
    let (name, change) = (pr.local().to_string(), format!("{}Change", pr.local()));
    let Some(mut old) = pr.child(&change).and_then(|c| c.child(&name)).cloned() else { return };
    let take = |e: &Elem| -> Vec<Child> { e.children.iter().filter(|h| matches!(h, Child::E(x) if names.contains(&x.local()))).cloned().collect() };
    let put = |e: &mut Elem, v: Vec<Child>| {
        e.children.retain(|h| !matches!(h, Child::E(x) if names.contains(&x.local())));
        // They are the first ones, with the style of the table and that of the cell before.
        let k = e.children.iter().take_while(|h| matches!(h, Child::E(x) if matches!(x.local(), "tblStyle" | "tblpPr" | "tblOverlap" | "bidiVisual" | "tblStyleRowBandSize" | "tblStyleColBandSize" | "cnfStyle" | "divId"))).count();
        e.children.splice(k..k, v);
    };
    if accept {
        let v = take(pr);
        put(&mut old, v);
    } else {
        let v = take(&old);
        put(pr, v);
    }
    let said = |e: &Elem| {
        let mut v: Vec<String> = e
            .elems()
            .filter(|x| x.local() != change && !is_mark(x) && !resolve::is_wrapper(x))
            .map(|x| {
                let mut s = String::new();
                x.write(&mut s);
                s
            })
            .collect();
        v.light_sort();
        v
    };
    if said(pr) == said(&old) {
        pr.remove(&change);
    } else if let Some(c) = pr.child_mut(&change) {
        c.children = vec![Child::E(old)];
    }
}
/// The cells of each column that has been inserted or deleted in one go, by the first one of them:
/// with a cell across several, those it covers are one.
pub(crate) fn columns(t: &Elem) -> Vec<Vec<u32>> {
    type Of = (bool, Option<String>);
    let mut spans: HashMap<Of, Vec<(usize, usize)>> = HashMap::new();
    let mut marked: Vec<(u32, usize, Of)> = vec![];
    for r in rows(t) {
        for (c, p) in cells(r).zip(places(r)) {
            let Some(m) = mark(c) else { continue };
            let of = (deletes(m), m.attr("author"));
            spans.entry(of.clone()).or_default().push(p);
            marked.push((c.id, p.0, of));
        }
    }
    for s in spans.values_mut() {
        s.light_sort();
        s.dedup_by(|b, a| {
            let same = b.0 < a.1;
            if same {
                a.1 = a.1.max(b.1);
            }
            same
        });
    }
    let mut v: Vec<Vec<u32>> = vec![];
    let mut known: HashMap<(usize, Of), usize> = HashMap::new();
    for (id, at, of) in marked {
        let begins = spans[&of].partition_point(|s| s.0 <= at);
        let k = *known.entry((begins, of)).or_insert(v.len());
        if k == v.len() {
            v.push(vec![]);
        }
        v[k].push(id);
    }
    v
}
/// The first change of the properties of a table, of its rows or of its cells.
pub(crate) fn change_of(t: &Elem) -> Option<&Elem> {
    let of = |e: &'_ Elem| -> Option<u32> { e.elems().filter(|x| x.local().ends_with("Pr") || x.is("tblGrid")).flat_map(|x| x.elems()).find(|x| x.local().ends_with("Change")).map(|x| x.id) };
    let id = rows(t).find_map(|r| cells(r).find_map(of).or_else(|| of(r))).or_else(|| of(t))?;
    t.find(id)
}
/// Accepts or rejects them, without what the cells hold.
pub(crate) fn resolve_properties(t: &mut Elem, accept: bool) {
    let own = |e: &mut Elem| e.elems_mut().filter(|x| x.local().ends_with("Pr") || x.is("tblGrid") || x.is("tblPrEx")).for_each(|x| resolve::resolve(x, accept));
    own(t);
    for r in t.elems_mut().filter(|x| x.is("tr")) {
        own(r);
        r.elems_mut().filter(|x| x.is("tc")).for_each(own);
    }
}

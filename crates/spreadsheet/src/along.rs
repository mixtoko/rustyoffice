//! Notes and links that go with their rows when these are sorted, or away with the repeated ones.
use ooxml::light_sort::LightSort as _;
use crate::areas::{intersect, subtract};
use crate::dump::around;
use crate::edit::{err, Editor, R};
use crate::structure::dangling;
use crate::{cell_ref, letters, Link, Range, Workbook};
use ooxml::tree::{Child, Elem, Tree};
use std::collections::HashMap;
use std::sync::Arc;

/// Where a cell goes: `None` if it is no longer there.
type To<'a> = &'a dyn Fn(u32, u32) -> Option<(u32, u32)>;
/// Cells looked at, and links that may come out of them, for all the links of an operation. Those
/// that do not fit stay as they are.
const MOST_CELLS: u64 = 1_000_000;
const MOST_LINKS: usize = 65_530;

/// The boxes of the notes of a VML drawing.
pub(crate) fn move_boxes(a: &mut Tree, to: To) {
    let cell = |e: &Elem| {
        let n = |k: &str| e.child(k)?.text().trim().parse::<u32>().ok();
        Some((n("Row")?, n("Column")?))
    };
    let gone = |e: &Elem| e.is("shape") && e.child("ClientData").and_then(cell).is_some_and(|(f, c)| to(f, c).is_none());
    a.root.children.retain(|h| !matches!(h, Child::E(e) if gone(e)));
    a.root.walk_mut(&mut |e| {
        if !e.is("ClientData") {
            return;
        }
        let Some((f, c)) = cell(e) else { return };
        let Some((nf, nc)) = to(f, c).filter(|p| *p != (f, c)) else { return };
        for (k, v) in [("Row", nf), ("Column", nc)] {
            if let Some(x) = e.child_mut(k) {
                x.set_text(&v.to_string());
            }
        }
        if let Some(x) = e.child_mut("Anchor") {
            let mut n: Vec<i64> = x.text().split(',').filter_map(|t| t.trim().parse().ok()).collect();
            if n.len() == 8 {
                for (k, d) in [(0, nc as i64 - c as i64), (4, nc as i64 - c as i64), (2, nf as i64 - f as i64), (6, nf as i64 - f as i64)] {
                    n[k] = (n[k] + d).max(0);
                }
                x.set_text(&n.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
            }
        }
    });
}
/// Cells in as few ranges as the runs of their columns give.
fn gathered(mut cells: Vec<(u32, u32)>) -> Vec<Range> {
    cells.sort_unstable_by_key(|p| (p.1, p.0));
    let mut runs: Vec<Range> = vec![];
    for (f, c) in cells {
        match runs.last_mut() {
            Some(r) if r.c0 == c && r.f1 + 1 == f => r.f1 = f,
            _ => runs.push(Range::single(f, c)),
        }
    }
    // The same rows in the next column.
    runs.light_sort_by_key(|r| (r.f0, r.f1, r.c0));
    let mut v: Vec<Range> = vec![];
    for r in runs {
        match v.last_mut() {
            Some(x) if (x.f0, x.f1, x.c1 + 1) == (r.f0, r.f1, r.c0) => x.c1 = r.c1,
            _ => v.push(r),
        }
    }
    v
}
/// What each of these links covers afterwards, by its range: only those that change.
fn spread(links: &[Link], area: Range, to: To) -> HashMap<(u32, u32, u32, u32), Vec<Range>> {
    let mut times: HashMap<(u32, u32, u32, u32), (Range, usize)> = HashMap::new();
    let mut order = vec![];
    for r in links.iter().map(|x| x.range) {
        times.entry(key(r)).or_insert_with(|| {
            order.push(key(r));
            (r, 0)
        }).1 += 1;
    }
    let (mut cells, mut room) = (MOST_CELLS, MOST_LINKS.saturating_sub(links.len()));
    let mut o = HashMap::new();
    for k in order {
        let (r, n) = times[&k];
        let Some(part) = intersect(r, area) else { continue };
        let size = (part.f1 - part.f0 + 1) as u64 * (part.c1 - part.c0 + 1) as u64;
        if size > cells {
            continue;
        }
        cells -= size;
        let moved = gathered((part.f0..=part.f1).flat_map(|f| (part.c0..=part.c1).map(move |c| (f, c))).filter_map(|(f, c)| to(f, c)).collect());
        // Other cells of the same link, in another order.
        if moved == [part] {
            continue;
        }
        let mut v = subtract(r, part);
        v.extend(moved);
        let more = v.len().saturating_sub(1).saturating_mul(n);
        if more <= room {
            room -= more;
            o.insert(k, v);
        }
    }
    o
}
fn key(r: Range) -> (u32, u32, u32, u32) {
    (r.f0, r.c0, r.f1, r.c1)
}

impl Editor {
    /// Whether there are notes or links in there.
    pub(crate) fn hangs(l: &Workbook, i: usize, area: Range) -> bool {
        let h = &l.sheets[i];
        h.comments.range((area.f0, 0)..=(area.f1, u32::MAX)).any(|x| area.contains(x.0 .0, x.0 .1)) || h.links.iter().any(|x| intersect(x.range, area).is_some())
    }
    /// Takes the notes and the links of `area` where its cells have gone.
    pub(crate) fn along(&mut self, l: &mut Workbook, i: usize, area: Range, to: To) -> R<()> {
        let part = self.parts[i].clone();
        let q = &mut self.package;
        q.refresh();
        for p in dangling(q, &part, "comments").into_iter().chain(dangling(q, &part, "threadedComment")) {
            let mut a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
            let at = |e: &Elem| e.attr("ref").and_then(|r| cell_ref(&r));
            let list = if a.root.is("comments") { a.root.child_mut("commentList") } else { Some(&mut a.root) };
            let Some(list) = list else { continue };
            list.children.retain(|x| !matches!(x, Child::E(e) if at(e).is_some_and(|(f, c)| to(f, c).is_none())));
            for e in list.elems_mut() {
                if let Some((f, c)) = at(e).and_then(|(f, c)| to(f, c)) {
                    e.set_attr("ref", &format!("{}{}", letters(c), f + 1));
                }
            }
            // In order of rows and columns, as Excel leaves them; those of a thread, as they were.
            list.children.light_sort_by_key(|x| if let Child::E(e) = x { at(e).unwrap_or((u32::MAX, 0)) } else { (0, 0) });
            crate::threads::put(q, &part, &p, &a)?;
        }
        for p in dangling(q, &part, "vmlDrawing") {
            let Ok(mut a) = Tree::read(&ooxml::form_controls::well_formed(q.part(&p).map_err(err)?)) else { return Err("Esta hoja tiene notas que RustyOffice no sabe mover".into()) };
            move_boxes(&mut a, to);
            q.set(&p, a.write());
        }
        let links = spread(&l.sheets[i].links, area, to);
        if !links.is_empty() {
            let s = crate::chunks::text(&q.part(&part).map_err(err)?).map_err(err)?;
            let (n, ()) = around(
                &s,
                |a, _| {
                    let Some(all) = a.root.child("hyperlinks").cloned() else { return Ok(()) };
                    let mut v = vec![];
                    for x in &all.children {
                        let r = if let Child::E(e) = x { e.attr("ref").and_then(|r| Range::read(&r)) } else { None };
                        match (x, r.and_then(|r| links.get(&key(r)))) {
                            (Child::E(e), Some(places)) => v.extend(places.iter().map(|g| {
                                let mut x = a.copy(e);
                                x.set_attr("ref", &g.a1());
                                Child::E(x)
                            })),
                            _ => v.push(x.clone()),
                        }
                    }
                    if v.iter().any(|x| matches!(x, Child::E(_))) {
                        if let Some(e) = a.root.child_mut("hyperlinks") {
                            e.children = v;
                        }
                    } else {
                        a.root.remove("hyperlinks");
                    }
                    Ok(())
                },
                |f, _, o| {
                    o.push_str(f);
                    Ok(())
                },
            )
            .map_err(err)?;
            q.set(&part, n.into_bytes());
        }
        let h = Arc::make_mut(&mut l.sheets[i]);
        h.comments = std::mem::take(&mut h.comments).into_iter().filter_map(|(p, t)| Some((to(p.0, p.1)?, t))).collect();
        h.threads = std::mem::take(&mut h.threads).into_iter().filter_map(|(p, t)| Some((to(p.0, p.1)?, t))).collect();
        h.visible_notes = std::mem::take(&mut h.visible_notes).into_iter().filter_map(|p| to(p.0, p.1)).collect();
        h.links = std::mem::take(&mut h.links)
            .into_iter()
            .flat_map(|x| match links.get(&key(x.range)) {
                Some(v) => v.iter().map(|&range| Link { range, target: x.target.clone(), tip: x.tip.clone(), display: x.display.clone() }).collect(),
                None => vec![x],
            })
            .collect();
        Ok(())
    }
}

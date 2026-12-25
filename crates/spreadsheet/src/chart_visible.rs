//! Charts leave out what is in hidden rows and columns, also those a filter hides, unless they
//! are asked to show it. Those of a pivot table also leave out its subtotals and headings, that
//! would count the same twice.
use crate::{parse, Range, Sheet, Workbook};
use ooxml::chart::{Chart, Series};

/// Of each series, which of its points are hidden, if any is.
pub type Gone = Vec<Option<Vec<bool>>>;

impl Workbook {
    /// The points that chart leaves out, series by series. Nothing if it leaves out none.
    pub fn hidden_points(&self, g: &Chart, sheet: usize) -> Gone {
        if g.hidden_cells && g.pivot.is_none() {
            return vec![];
        }
        let of = |r: &Option<String>| -> Option<Vec<bool>> {
            let r = r.as_deref()?;
            let h = match r.rsplit_once('!') {
                Some((n, _)) => self.sheet_index(&parse::sheet_name(&format!("{n}!")))?,
                None => sheet,
            };
            let (h, r) = (&self.sheets[h], Range::read(r)?);
            let a = if g.hidden_cells { None } else { hidden(h, r) };
            match (a, g.pivot.as_ref().and_then(|_| not_data(h, r))) {
                (Some(a), Some(b)) => Some(a.iter().zip(&b).map(|(a, b)| a | b).collect()),
                (a, b) => a.or(b),
            }
        };
        let v: Gone = g.series().map(|s| of(&s.refs[2])).collect();
        if v.iter().any(Option::is_some) { v } else { vec![] }
    }
}

/// The chart without those points, and without the series that have all of them hidden. What is
/// said of a point by its number goes with it.
pub fn without(g: &mut Chart, gone: &Gone) {
    if gone.is_empty() {
        return;
    }
    if let (Some(ooxml::chart::Modern::Waterfall { totals, .. }), Some(Some(gone))) = (&mut g.modern, gone.first()) {
        let out = |i: usize| gone.get(i).copied().unwrap_or(false);
        totals.retain(|t| !out(*t));
        totals.iter_mut().for_each(|t| *t -= gone.iter().take(*t).filter(|x| **x).count());
    }
    // The colours go by place: those that stay keep theirs.
    let mut i = 0;
    let palette = Chart { colors: g.colors.clone(), ..Default::default() };
    for q in &mut g.groups {
        let round = q.kind.is_round();
        let slices = round || q.vary && q.series.len() == 1;
        q.series.retain_mut(|s| {
            i += 1;
            let Some(gone) = gone.get(i - 1).and_then(Option::as_ref) else { return true };
            if gone.iter().all(|x| *x) {
                return false;
            }
            if !slices {
                s.color = s.color.or(Some(palette.palette(i - 1)));
            } else if s.color.is_none() {
                s.color_points((0..s.values.len()).filter(|k| !gone.get(*k).copied().unwrap_or(false)).collect(), |k| palette.palette(k));
            }
            leave_out(s, gone);
            true
        });
    }
    // A group that is left with nothing would change the axes.
    if g.groups.iter().any(|q| !q.series.is_empty()) {
        g.groups.retain(|q| !q.series.is_empty());
    }
}

/// Which cells of the range are hidden, in order. `None` if none is, or if there are too many.
fn hidden(h: &Sheet, r: Range) -> Option<Vec<bool>> {
    let count = (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
    if count > 20_000 {
        return None;
    }
    let cols: Vec<bool> = (r.c0..=r.c1).map(|c| h.width.size(c) <= 0.).collect();
    let mut any = false;
    let mut v = Vec::with_capacity(count as usize);
    for f in r.f0..=r.f1 {
        let row = h.height.size(f) <= 0.;
        for c in &cols {
            any |= row || *c;
            v.push(row || *c);
        }
    }
    any.then_some(v)
}

/// Which rows of a column of a pivot table are not of its innermost items: headings, subtotals and
/// empty ones. One of an item that is folded is.
fn not_data(h: &Sheet, r: Range) -> Option<Vec<bool>> {
    if r.c0 != r.c1 || r.f1 - r.f0 >= 20_000 {
        return None;
    }
    let v: Vec<bool> = if let Some(l) = h.pivot_layouts.iter().find(|l| l.range.contains(r.f0, r.c0)) {
        let (lines, depth) = (&l.rows.lines, l.rows.fields.len());
        let out = |i: usize| {
            if lines[i].head {
                return true;
            }
            let a = &lines[i].items;
            let inside = |k: Option<usize>| k.and_then(|k| lines.get(k)).map(|b| &b.items).filter(|b| b.starts_with(a));
            a.len() < depth && (inside(i.checked_sub(1)).is_some() || inside(Some(i + 1)).is_some_and(|b| b.len() > a.len()))
        };
        (r.f0..=r.f1).map(|f| f.checked_sub(l.data.0).is_some_and(|i| (i as usize) < lines.len() && out(i as usize))).collect()
    } else {
        let look = h.pivots.iter().zip(&h.pivot_looks).find(|p| p.0.contains(r.f0, r.c0))?.1.as_ref()?;
        (r.f0..=r.f1).map(|f| look.is_subtotal(f)).collect()
    };
    (v.contains(&true) && v.contains(&false)).then_some(v)
}

fn leave_out(s: &mut Series, gone: &[bool]) {
    let out = |i: usize| gone.get(i).copied().unwrap_or(false);
    fn keep<T>(v: &mut Vec<T>, out: &impl Fn(usize) -> bool) {
        let mut i = 0;
        v.retain(|_| {
            i += 1;
            !out(i - 1)
        });
    }
    keep(&mut s.values, &out);
    keep(&mut s.categories, &out);
    keep(&mut s.dates, &out);
    keep(&mut s.label_cells, &out);
    for l in &mut s.levels {
        // The name of a group goes on to the first of it that is seen.
        for i in 0..l.len().saturating_sub(1) {
            if out(i) && l[i + 1].is_empty() {
                l[i + 1] = std::mem::take(&mut l[i]);
            }
        }
        keep(l, &out);
    }
    keep(&mut s.xs, &out);
    keep(&mut s.sizes, &out);
    // The new number of each point.
    let mut n = 0;
    let places: Vec<Option<usize>> = gone.iter().map(|x| (!x).then(|| { n += 1; n - 1 })).collect();
    let past = gone.len() - n;
    let place = |i: usize| places.get(i).copied().unwrap_or(Some(i.saturating_sub(past)));
    s.point_colors = s.point_colors.iter().filter_map(|p| Some((place(p.0)?, p.1))).collect();
    s.hollow_points = s.hollow_points.iter().filter_map(|p| place(*p)).collect();
    s.point_explosion = s.point_explosion.iter().filter_map(|p| Some((place(p.0)?, p.1))).collect();
    s.point_labels = std::mem::take(&mut s.point_labels).into_iter().filter_map(|p| Some((place(p.0)?, p.1))).collect();
    for e in &mut s.errors {
        if let ooxml::chart::ErrorSize::Custom(a, b) = &mut e.size {
            keep(a, &out);
            keep(b, &out);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::Editor;
    use crate::Workbook;
    use ooxml::chart::{Chart, Group, Kind, Series};

    #[test]
    fn hidden_rows_and_columns_are_not_drawn() {
        let mut q = crate::blank::template("Hoja1");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let rows: String = (1..=5).map(|f| format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{f}</v></c><c r=\"B{f}\"><v>{}</v></c><c r=\"C{f}\"><v>{}</v></c></row>", f * 10, f * 100)).collect();
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>")).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let of = |c: &str| Series { refs: [None, Some("Hoja1!$A$1:$A$5".into()), Some(format!("Hoja1!${c}$1:${c}$5"))], point_colors: vec![(1, 7), (4, 9)], ..Default::default() };
        let mut g = Chart { groups: vec![Group { kind: Kind::Lines, series: vec![of("B"), of("C")], ..Default::default() }], ..Default::default() };
        assert_eq!(l.drawn_chart(&g, 0).groups[0].series[0].values.len(), 5);
        e.show_rows(&mut l, 0, true, &[(1, 2)], false).unwrap();
        let d = l.drawn_chart(&g, 0);
        let s = &d.groups[0].series[0];
        assert_eq!(s.values, [Some(10.), Some(40.), Some(50.)]);
        assert_eq!((&s.categories[..], &s.point_colors[..]), (&["1".to_string(), "4".into(), "5".into()][..], &[(2, 9)][..]));
        // To change it, all of it is there.
        assert_eq!(l.refreshed_chart(&g, 0).groups[0].series[0].values.len(), 5);
        // A whole hidden series goes away, and the other one keeps its colour.
        let color = d.groups[0].series[1].color;
        e.show_rows(&mut l, 0, false, &[(1, 1)], false).unwrap();
        let d = l.drawn_chart(&g, 0);
        assert_eq!((d.series().count(), d.groups[0].series[0].color), (1, color));
        g.hidden_cells = true;
        assert_eq!(l.drawn_chart(&g, 0).series().map(|s| s.values.len()).collect::<Vec<_>>(), [5, 5]);
    }

    #[test]
    fn many_points_with_hidden_rows_do_not_take_long() {
        let s = Series { values: vec![Some(1.); 20_000], ..Default::default() };
        let mut g = Chart { groups: vec![Group { kind: Kind::Circular { stub: true }, series: vec![s; 64], ..Default::default() }], ..Default::default() };
        let mut gone = vec![false; 20_000];
        gone[0] = true;
        let t = testdir::CpuTimer::start();
        super::without(&mut g, &vec![Some(gone); 64]);
        assert!(t.elapsed().as_millis() < 1500, "{:?}", t.elapsed());
        let s = &g.groups[0].series[63];
        assert_eq!((s.values.len(), s.point_colors.len(), s.point_colors[0]), (19_999, 19_999, (0, Chart::default().palette(1))));
        assert!(s.point_colors.is_sorted_by_key(|p| p.0));
    }
}

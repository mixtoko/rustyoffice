//! Sheets of another workbook, brought into this one with their formulas, formats and sizes. What
//! they have around their cells is in `sheet_shell`.
use crate::edit::{Content, Editor, Fills, MAX_CELLS, R};
use crate::functions::{tokens, Token};
use crate::parse::unprefixed;
use crate::structure::{fix, Op};
use crate::sheet_shell::Trip;
use crate::stylize::Sheets;
use crate::{Range, Workbook, MAX_ROWS};
use ooxml::tree::{Child, Elem};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Sheets brought at once.
const MAX_SHEETS: usize = 100;

/// Puts the prefix of our file, and removes what belongs to other namespaces.
pub(crate) fn adopt(e: &mut Elem, from: &str, to: &str) {
    if let Some(n) = e.name.strip_prefix(from) {
        e.name = format!("{to}{n}").into();
    }
    let strange: Vec<String> = e.list().iter().filter(|a| a.0.contains(':') && !a.0.starts_with("xml:")).map(|a| a.0.to_string()).collect();
    strange.iter().for_each(|a| e.remove_attr(a));
    e.children.retain(|c| match c {
        Child::E(x) => x.local() != "extLst" && x.name.strip_prefix(from).is_some_and(|n| !n.contains(':')),
        Child::T(_) => true,
    });
    e.elems_mut().for_each(|x| adopt(x, from, to));
}

/// Whether the formula only needs the sheets that come.
pub(crate) fn travels(f: &str, from: &Workbook, all: &[usize]) -> bool {
    let v = tokens(f);
    // From one sheet to another: those between would be missing.
    !crate::sheet_span::has_span(f) && v.iter().all(|t| match t {
        Token::Ident(t) if t.ends_with('!') => {
            let n = crate::parse::sheet_name(t);
            !n.contains([':', '[']) && from.sheet_index(&n).is_some_and(|i| all.contains(&i))
        }
        Token::Ident(t) => !t.contains('[') && from.names.called(&unprefixed(t)).next().is_none(),
        _ => true,
    })
}

impl Editor {
    /// Inserts the sheets `which` of another workbook after sheet `after`. Returns the first
    /// one and whether something stayed behind: formulas that use the rest of that workbook
    /// (their results come) and what this does not carry.
    pub fn import_sheets(&mut self, l: &mut Workbook, after: usize, from: &Workbook, other: &mut Editor, which: &[usize]) -> R<(usize, bool)> {
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel para añadir más".into());
        }
        if which.is_empty() || which.len() > MAX_SHEETS || which.iter().any(|i| *i >= from.sheets.len()) || after >= l.sheets.len() {
            return Err("No existe esa hoja".into());
        }
        if l.f1904 != from.f1904 {
            return Err("Los dos libros cuentan las fechas desde días distintos: no se pueden juntar".into());
        }
        if which.iter().any(|i| from.sheets[*i].truncated || !from.sheets[*i].loaded) {
            return Err("Esa hoja no se ha podido leer entera".into());
        }
        let cells: u64 = which.iter().map(|i| from.sheets[*i].used.0 as u64 * from.sheets[*i].used.1 as u64).sum();
        if cells > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let old: Vec<String> = which.iter().map(|i| from.sheets[*i].name.clone()).collect();
        let small = |s: &String| s.to_lowercase();
        let mut names: Vec<String> = vec![];
        // Those that come, with the names that they had and the ones they get.
        let mut taken: HashSet<String> = old.iter().map(small).collect();
        for n in &old {
            let short: String = n.chars().take(25).collect();
            let more = (2..100_000).map(|j| format!("{short} ({j})")).filter(|x| !taken.contains(&small(x)));
            let name = self.free_name_of(l, std::iter::once(n.clone()).chain(more)).ok_or("Ya hay una hoja con ese nombre")?;
            taken.insert(small(&name));
            names.push(name);
        }
        // What the charts remember of their cells, for those whose cells do not come.
        if which.iter().any(|i| from.sheets[*i].charts().next().is_some()) {
            other.stale.all = true;
            other.refresh_charts(from)?;
        }
        self.whole(l, (after, Range::single(0, 0)), |s, l| {
            let mut lost = false;
            let mut styles: HashMap<u16, u16> = HashMap::new();
            let theme = Some(&from.styles.theme).filter(|t| **t != l.styles.theme);
            let trip = Trip { from, all: which, names: (&old, &names), theme };
            for (k, i) in which.iter().enumerate() {
                let to = after + 1 + k;
                s.unrecorded(|s| s.add_sheet(l, to - 1))?;
                s.unrecorded(|s| s.rename(l, to, &names[k]))?;
                lost |= s.bring_sheet(l, to, *i, other, &trip, &mut styles)?;
            }
            s.dump(l)?;
            let (mut formats, mut pictures, mut room) = Default::default();
            for (k, i) in which.iter().enumerate() {
                lost |= s.bring_shell(l, (after + 1 + k, *i), other, &trip, &styles, &mut formats, &mut pictures, &mut room)?;
            }
            s.bring_print_names(l, after + 1, other, &trip)?;
            s.reread(l)?;
            s.recompute_spans(l);
            Ok((after + 1, lost))
        })
    }
    fn bring_sheet(&mut self, l: &mut Workbook, to: usize, i: usize, other: &mut Editor, trip: &Trip, styles: &mut HashMap<u16, u16>) -> R<bool> {
        let (from, all, names) = (trip.from, trip.all, trip.names);
        let h = from.sheets[i].clone();
        let mut lost = !(h.tables.is_empty() && h.pivots.is_empty() && h.data_tables.is_empty());
        let r = Range { f0: 0, c0: 0, f1: h.used.0.max(1) - 1, c1: h.used.1.max(1) - 1 };
        let mut what = Editor::copy(from, i, r, String::new(), true);
        what.cut = false;
        // Its position is of the other workbook.
        what.sheet = to;
        // These come with what is around the cells.
        (what.notes, what.links, what.rules, what.merged, what.carries) = Default::default();
        let used = what.cells.iter().map(|c| c.2).chain(h.col_styles.iter().map(|c| c.2));
        let missing: Vec<u16> = used.filter(|s| *s != 0 && !styles.contains_key(s)).collect();
        if !missing.is_empty() {
            self.adopt_styles(l, other, missing, trip, styles)?;
        }
        let error = |x: &Content| matches!(x.value, crate::eval::Value::Error(_));
        self.bring_pictures(l, what.cells.iter().filter(|c| error(&c.3)).filter_map(|c| from.picture_of(c.3.shared?)))?;
        for (_, _, style, x, value) in &mut what.cells {
            *style = styles.get(style).copied().unwrap_or(0);
            if error(x) {
                if let Some(p) = x.shared.and_then(|d| from.picture_of(d)) {
                    match crate::cell_pictures_put::content(l, p) {
                        Some(c) => *x = c,
                        None => {
                            x.shared = None;
                            lost = true;
                        }
                    }
                    continue;
                }
            }
            x.shared = x.shared.filter(|_| matches!(x.value, crate::eval::Value::Txt(_))).and_then(|d| l.bring_rich(from, d));
            let Some(f) = &x.formula else { continue };
            if x.covered {
                continue;
            }
            if !travels(f, from, all) {
                *x = Content::from_value(value.clone());
                lost = true;
                continue;
            }
            for (a, b) in names.0.iter().zip(names.1).filter(|(a, b)| a != b) {
                if let Some(n) = x.formula.as_deref().and_then(|f| fix(f, false, a, &Op::Rename(b.clone()))) {
                    x.formula = Some(n);
                }
            }
        }
        // What an array leaves without its formula are values.
        let anchors: Vec<Range> = what.cells.iter().filter_map(|c| match c.3.array {
            Fills::Fixed(f, w) if c.3.formula.is_some() => Some(Range { f0: c.0, c0: c.1, f1: c.0 + f - 1, c1: c.1 + w - 1 }),
            Fills::Dynamic if c.3.formula.is_some() => h.array(c.0, c.1).map(|a| a.range),
            _ => None,
        }).collect();
        for c in what.cells.iter_mut().filter(|c| c.3.covered) {
            if !anchors.iter().any(|a| a.contains(c.0, c.1)) {
                c.3 = Content::from_value(c.4.clone());
            }
        }
        self.unrecorded(|s| s.paste(l, to, r, &what, false))?;
        let n = Arc::make_mut(&mut l.sheets[to]);
        for (a, b, t) in h.height.list().filter(|x| x.0 < h.used.0.min(MAX_ROWS)) {
            for f in a..b.min(h.used.0) {
                let own = t == 0. || h.fixed_heights.binary_search(&f).is_ok();
                if own {
                    n.height.set(f, f, t);
                    if t > 0. {
                        if let Err(k) = n.fixed_heights.binary_search(&f) {
                            n.fixed_heights.insert(k, f);
                        }
                    }
                    self.k[to].rows.entry(f).or_default().0 = Some((t, true));
                }
            }
        }
        (n.outline.rows, n.outline.collapsed_rows) = (h.outline.rows.clone(), h.outline.collapsed_rows.clone());
        for (a, b, _) in h.outline.rows.runs() {
            self.mark(to, true, *a, (b - 1).min(h.used.0));
        }
        for f in h.outline.collapsed_rows.range(..=h.used.0) {
            self.mark(to, true, *f, *f);
        }
        Ok(lost)
    }
    /// The formats of another workbook in this one: `map` says which one is each.
    fn adopt_styles(&mut self, l: &mut Workbook, other: &mut Editor, which: Vec<u16>, trip: &Trip, map: &mut HashMap<u16, u16>) -> R<()> {
        let from: Sheets = other.table_styles()?.clone();
        let boxes = |s: u16| trip.from.styles.style(s).checkbox;
        if which.iter().any(|s| boxes(*s)) {
            self.ready_for_checkboxes(l)?;
        }
        let to = self.table_styles()?;
        for s in which {
            if let std::collections::hash_map::Entry::Vacant(e) = map.entry(s) {
                let new = to.adopt(&from, s, |e, x, y| {
                    adopt(e, x, y);
                    trip.dress_cells(e);
                })?;
                e.insert(if boxes(s) { to.derive(new, &crate::Restyle::Checkbox(true))? } else { new });
            }
        }
        self.styles_written(l);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::{HAlign, Stroke};
    use crate::stylize::{BorderSide, Restyle};
    use ooxml::Package;

    fn book(rows: &[&str]) -> (Workbook, Editor) {
        crate::pivot::tests::workbook(rows)
    }
    fn see(l: &Workbook, i: usize, c: &str) -> String {
        let p = crate::cell_ref(c).unwrap();
        l.visible(&l.sheets[i], p.0, p.1)
    }
    #[test]
    fn sheets_of_another_workbook() {
        let (mut a, mut ea) = book(&["1;2", "3;4"]);
        let name = a.sheets[0].name.clone();
        let (mut b, mut eb) = book(&["10;x", "20;y"]);
        let k = eb.add_sheet(&mut b, 0).unwrap();
        eb.rename(&mut b, k, "Otra").unwrap();
        eb.write(&mut b, k, vec![(0, 0, "7".into())]).unwrap();
        eb.write(&mut b, 0, vec![(2, 0, "=SUMA(A1:A2)".into()), (2, 1, "=Otra!A1*2".into()), (3, 0, format!("='{name}'!A1+1"))]).unwrap();
        let red = vec![Restyle::Bold(true), Restyle::Fill(Some(0xFF0000)), Restyle::Format("0.000".into()), Restyle::HAlign(HAlign::Center), Restyle::Border(BorderSide::Left, Some((Stroke::Medium, 0x00FF00)))];
        eb.style(&mut b, 0, Range::read("A1").unwrap(), &|_, _| red.clone()).unwrap();
        eb.width(&mut b, 0, 1, 1, 200.).unwrap();
        eb.height(&mut b, 0, 1, 1, 60.).unwrap();
        eb.set_comment(&mut b, 0, (0, 0), Some("nota".into())).unwrap();
        // One alone: what uses the other sheet stays as a value, and it says so.
        let (i, lost) = ea.import_sheets(&mut a, 0, &b, &mut eb, &[0]).unwrap();
        assert_eq!((i, lost, a.sheets.len()), (1, true, 2));
        assert_eq!(a.sheets[1].name, format!("{name} (2)"));
        let check = |l: &Workbook| {
            assert_eq!((see(l, 1, "A1"), see(l, 1, "A3"), see(l, 1, "B3"), see(l, 1, "A4")), ("10,000".into(), "30".into(), "14".into(), "11".into()));
            let h = &l.sheets[1];
            assert_eq!((h.formula(2, 1), h.formula(3, 0)), (None, Some(format!("'{name} (2)'!A1+1"))));
            let s = l.styles.style(h.style(0, 0));
            assert!(l.styles.font(s).bold && s.h == HAlign::Center);
            assert_eq!(l.styles.border(s).left, Some((Stroke::Medium, 0x00FF00)));
            assert!((h.width.size(1) - 200.).abs() < 1. && (h.height.size(1) - 60.).abs() < 1.);
            assert_eq!(h.comments[&(0, 0)], "nota");
            assert_eq!(see(l, 0, "B2"), "4");
        };
        check(&a);
        let bytes = ea.bytes(&a).unwrap();
        check(&Workbook::from_package(&mut Package::from_bytes(bytes).unwrap(), &mut |_| {}).unwrap());
        ea.undo(&mut a, false).unwrap();
        assert_eq!(a.sheets.len(), 1);
        // Both: the formulas go on using each other.
        let (_, lost) = ea.import_sheets(&mut a, 0, &b, &mut eb, &[0, 1]).unwrap();
        assert!(!lost);
        assert_eq!((a.sheets[1].formula(2, 1).unwrap().as_str(), a.sheets[2].name.as_str()), ("Otra!A1*2", "Otra"));
        ea.write(&mut a, 2, vec![(0, 0, "50".into())]).unwrap();
        assert_eq!(see(&a, 1, "B3"), "100");
        assert!(ea.import_sheets(&mut a, 0, &b, &mut eb, &[5]).is_err());
    }
    /// A sheet alone that looks at another one from its chart, its lists, its rules and its sparklines.
    #[test]
    fn what_reads_a_sheet_that_does_not_come() {
        use crate::rules::{Definition, NewRule, RuleSource};
        use crate::validation::{Class, Validation};
        let (mut a, mut ea) = book(&["1"]);
        let (mut b, mut eb) = book(&["z;n", "x;4", "y;5"]);
        ea.rename(&mut a, 0, "Suya").unwrap();
        eb.rename(&mut b, 0, "Datos").unwrap();
        let k = eb.add_sheet(&mut b, 0).unwrap();
        eb.rename(&mut b, k, "Vista").unwrap();
        let r = |s: &str| Range::read(s).unwrap();
        eb.write(&mut b, k, vec![(0, 0, "n".into()), (1, 0, "1".into()), (2, 0, "2".into())]).unwrap();
        for i in [0, k] {
            eb.insert_chart(&mut b, i, if i == 0 { r("A1:B3") } else { r("A1:A3") }, 0).unwrap();
        }
        // The chart of the data goes to the other sheet as it is.
        let x = eb.bytes(&b).unwrap();
        let mut q = Package::from_bytes(x).unwrap();
        let charts: Vec<String> = q.names().filter(|n| n.starts_with("xl/charts/chart")).map(String::from).collect();
        let read = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
        let one = charts.iter().find(|n| read(&mut q, n).contains("Datos")).unwrap().clone();
        let two = charts.iter().find(|n| read(&mut q, n).contains("Vista")).unwrap().clone();
        let t = read(&mut q, &one).into_bytes();
        q.set(&two, t);
        let (mut b, mut eb) = (Workbook::from_package(&mut Package::from_bytes(q.write().unwrap()).unwrap(), &mut |_| {}).unwrap(), Editor::new(q.write().unwrap(), false).unwrap());
        let list = |f: &str| Some(Validation { class: Class::List, f1: f.into(), dropdown: true, blank: true, ..Default::default() });
        eb.validate(&mut b, k, r("C1"), list("Datos!$A$2:$A$3")).unwrap();
        eb.validate(&mut b, k, r("C2"), list("Vista!$A$2:$A$3")).unwrap();
        let rule = |f: &str, a: &str| NewRule { ranges: vec![r(a)], source: RuleSource::New(Definition { kind: "expression".into(), formulas: vec![f.into()], ..Default::default() }, Some(crate::rules::Format { bold: true, ..Default::default() })) };
        eb.conditional(&mut b, k, vec![rule("Datos!$B$2>1", "D1"), rule("Vista!$A$2>0", "D2")]).unwrap();
        eb.insert_sparklines(&mut b, k, r("E1"), (0, r("B2:B3")), &Default::default()).unwrap();
        eb.insert_sparklines(&mut b, k, r("E2"), (k, r("A2:A3")), &Default::default()).unwrap();
        let before = testdir::package::parts(&ea.bytes(&a).unwrap()).unwrap();
        let (i, lost) = ea.import_sheets(&mut a, 0, &b, &mut eb, &[k]).unwrap();
        assert!(lost);
        let bytes = ea.bytes(&a).unwrap();
        testdir::package::check("a sheet alone", &bytes);
        let again = Workbook::from_package(&mut Package::from_bytes(bytes.clone()).unwrap(), &mut |_| {}).unwrap();
        for l in [&a, &again] {
            let h = &l.sheets[i];
            let c: Vec<_> = h.charts().flat_map(|g| g.1.series()).map(|s| (s.name.clone(), s.values.clone())).collect();
            assert_eq!(c, [("n".to_string(), vec![Some(4.), Some(5.)])], "what the chart remembers");
            let mut v: Vec<&str> = h.validations.iter().map(|v| v.f1.as_str()).collect();
            v.sort();
            assert_eq!(v, ["\"x,y\"", "Vista!$A$2:$A$3"]);
            assert_eq!(h.conditional.iter().map(|c| c.ranges[0].a1()).collect::<Vec<_>>(), ["D2"]);
            assert_eq!(h.sparklines.iter().map(|s| s.cell).collect::<Vec<_>>(), [(1, 4)]);
        }
        let parts = testdir::package::parts(&bytes).unwrap();
        let looks: Vec<(&str, String)> = parts.iter().map(|(n, x)| (n.as_str(), String::from_utf8_lossy(x).into_owned())).filter(|(n, x)| !n.starts_with("docProps") && x.contains("Datos")).collect();
        assert!(looks.is_empty(), "nothing points to what is not here: {looks:?}");
        assert_eq!(parts.iter().filter(|p| p.0.starts_with("xl/charts/chart")).count(), 1);
        ea.undo(&mut a, false).unwrap();
        assert_eq!(before, testdir::package::parts(&ea.bytes(&a).unwrap()).unwrap());
        // With the other one, all of it.
        let (i, lost) = ea.import_sheets(&mut a, 0, &b, &mut eb, &[0, k]).unwrap();
        assert!(!lost);
        assert_eq!((a.sheets[i + 1].conditional.len(), a.sheets[i + 1].sparklines.len()), (2, 2));
        ea.write(&mut a, i, vec![(1, 1, "9".into())]).unwrap();
        let a = Workbook::from_package(&mut Package::from_bytes(ea.bytes(&a).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(a.sheets[i + 1].charts().next().unwrap().1.series().next().unwrap().values, [Some(9.), Some(5.)]);
    }
}

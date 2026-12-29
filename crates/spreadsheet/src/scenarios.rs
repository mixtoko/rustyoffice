//! Scenarios: sets of values for some cells of a sheet, to go from one to another.
use crate::dump::{insert, ORDER};
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::functions::quote_sheet;
use crate::labels::label;
use crate::{cell_ref, letters, Range, Workbook};
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::fmt::Write;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Scenario {
    pub name: String,
    pub comment: String,
    pub user: String,
    pub locked: bool,
    pub hidden: bool,
    /// What one of an ODS has and Excel does not, as the file has it.
    pub odf: String,
    /// The cells and what goes in them, as the file has it: numbers with a point.
    pub cells: Vec<((u32, u32), String)>,
}
/// Cells of a scenario, as in Excel, and scenarios of a sheet.
const MAX_CELLS: usize = 32;
const MAX: usize = 250;
const ACTIVE: &str = "is-active=true";
const RESTING: &str = "is-active=false";

pub(crate) fn read(n: &Node) -> Vec<Scenario> {
    let on = |x: &Node, k: &str| x.attr(k).is_some_and(|v| v == "1" || v == "true");
    n.all_items("scenario")
        .take(MAX)
        .map(|s| Scenario {
            name: s.attr("name").unwrap_or("").into(),
            comment: s.attr("comment").unwrap_or("").into(),
            user: s.attr("user").unwrap_or("").into(),
            locked: on(s, "locked"),
            hidden: on(s, "hidden"),
            odf: s.plain_attr("ro:odf").filter(|t| t.len() < 300).unwrap_or("").into(),
            cells: s.all_items("inputCells").take(1000).filter(|c| !on(c, "deleted")).filter_map(|c| Some((cell_ref(c.attr("r")?)?, c.attr("val").unwrap_or("").to_string()))).collect(),
        })
        .collect()
}
fn name_of((f, c): (u32, u32)) -> String {
    format!("{}{}", letters(c), f + 1)
}
fn value(t: &str) -> Value {
    match t.parse::<f64>() {
        Ok(x) if x.is_finite() => Value::Num(x),
        _ if t.is_empty() => Value::Empty,
        _ if t.eq_ignore_ascii_case("TRUE") => Value::Log(true),
        _ if t.eq_ignore_ascii_case("FALSE") => Value::Log(false),
        _ => Value::Txt(t.into()),
    }
}

impl Editor {
    /// Replaces the scenarios of a sheet.
    fn write_scenarios(&mut self, l: &mut Workbook, i: usize, v: Vec<Scenario>) -> R<()> {
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::Scenarios)?;
        self.put_scenarios(l, i, v)
    }
    fn put_scenarios(&mut self, l: &mut Workbook, i: usize, v: Vec<Scenario>) -> R<()> {
        self.tail(l, i, |a, pre| {
            a.root.remove("scenarios");
            if v.is_empty() {
                return Ok(());
            }
            let mut o = format!("<{pre}scenarios>");
            for s in &v {
                let flag = |on: bool, k: &str| if on { format!(" {k}=\"1\"") } else { String::new() };
                let text = |t: &str, k: &str| if t.is_empty() { String::new() } else { format!(" {k}=\"{}\"", escape(t)) };
                let _ = write!(o, "<{pre}scenario name=\"{}\"{}{} count=\"{}\"{}{}{}>", escape(&s.name), flag(s.locked, "locked"), flag(s.hidden, "hidden"), s.cells.len(), text(&s.user, "user"), text(&s.comment, "comment"), text(&s.odf, "ro:odf"));
                for (p, t) in &s.cells {
                    let _ = write!(o, "<{pre}inputCells r=\"{}\" val=\"{}\"/>", name_of(*p), escape(t));
                }
                let _ = write!(o, "</{pre}scenario>");
            }
            let e = a.from_text(&(o + &format!("</{pre}scenarios>")));
            insert(&mut a.root, e, ORDER);
            Ok(())
        })?;
        Arc::make_mut(&mut l.sheets[i]).scenarios = v;
        Ok(())
    }
    /// Keeps what is now in the cells of `ranges` as a scenario; one with the same name is replaced.
    pub fn save_scenario(&mut self, l: &mut Workbook, i: usize, name: &str, comment: &str, ranges: &[Range]) -> R<()> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let name = name.trim();
        if name.is_empty() {
            return Err("Escribe un nombre para el escenario".into());
        }
        let count: u64 = ranges.iter().map(|r| (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64).sum();
        if count == 0 || count > MAX_CELLS as u64 {
            return Err(format!("Un escenario guarda entre 1 y {MAX_CELLS} celdas"));
        }
        let mut cells = vec![];
        for (f, c) in ranges.iter().flat_map(|r| (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (f, c)))) {
            if h.cell(f, c).is_some_and(|x| x.formula) {
                return Err(format!("{} tiene una fórmula: un escenario guarda valores", name_of((f, c))));
            }
            let t = match crate::eval::cell_value(l, h, f, c) {
                Value::Num(x) => x.to_string(),
                Value::Log(b) => if b { "TRUE" } else { "FALSE" }.into(),
                Value::Txt(t) => t.to_string(),
                _ => String::new(),
            };
            cells.push(((f, c), t));
        }
        let s = Scenario { name: name.into(), comment: comment.trim().into(), locked: true, cells, ..Default::default() };
        let mut v = h.scenarios.clone();
        let full = v.len() >= MAX;
        match v.iter_mut().find(|x| x.name.eq_ignore_ascii_case(name)) {
            Some(x) => *x = Scenario { user: std::mem::take(&mut x.user), odf: std::mem::take(&mut x.odf), ..s },
            None if full => return Err("Ya hay demasiados escenarios".into()),
            None => v.push(s),
        }
        self.whole(l, (i, ranges[0]), |e, l| e.write_scenarios(l, i, v))
    }
    pub fn remove_scenario(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        let mut v = l.sheets.get(i).ok_or("No existe esa hoja")?.scenarios.clone();
        if k >= v.len() {
            return Err("No existe ese escenario".into());
        }
        v.remove(k);
        self.whole(l, (i, Range::single(0, 0)), |e, l| e.write_scenarios(l, i, v))
    }
    /// Puts the values of a scenario in its cells.
    pub fn show_scenario(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        let s = l.sheets.get(i).and_then(|h| h.scenarios.get(k)).ok_or("No existe ese escenario")?.clone();
        let first = s.cells.first().ok_or("El escenario está vacío")?.0;
        let v = s.cells.iter().map(|(p, t)| (p.0, p.1, Some(Content::from_value(value(t))), None)).collect();
        // LibreOffice puts what the cells have in the one that is active when it goes to another.
        let mut all = l.sheets[i].scenarios.clone();
        for (n, x) in all.iter_mut().enumerate() {
            let on = x.odf.contains(ACTIVE);
            if n == k && !on && x.odf.contains(RESTING) {
                x.odf = x.odf.replace(RESTING, ACTIVE);
            } else if n != k && on && x.cells.iter().any(|c| s.cells.iter().any(|d| c.0 == d.0)) {
                x.odf = x.odf.replace(ACTIVE, RESTING);
            }
        }
        if all == l.sheets[i].scenarios {
            return self.change(l, i, v, Range::single(first.0, first.1));
        }
        self.whole(l, (i, Range::single(first.0, first.1)), |e, l| {
            e.change(l, i, v, Range::single(first.0, first.1))?;
            e.put_scenarios(l, i, all)
        })
    }
    /// A new sheet with the values of every scenario and what the cells of `results` give with
    /// each one. Returns the new sheet.
    pub fn scenario_summary(&mut self, l: &mut Workbook, i: usize, results: Option<Range>) -> R<usize> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?.clone();
        if h.scenarios.is_empty() {
            return Err("La hoja no tiene escenarios".into());
        }
        let results: Vec<(u32, u32)> = results.into_iter().flat_map(|r| (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (f, c)))).take(1000).collect();
        let mut cells: Vec<(u32, u32)> = vec![];
        for (p, _) in h.scenarios.iter().flat_map(|s| &s.cells) {
            if !cells.contains(p) {
                cells.push(*p);
            }
        }
        // What each one gives is computed in a step that is then thrown away.
        let mut columns: Vec<Vec<Value>> = vec![];
        let seen = |l: &Workbook| cells.iter().chain(&results).map(|p| crate::eval::cell_value(l, &l.sheets[i], p.0, p.1)).collect::<Vec<_>>();
        columns.push(seen(l));
        let mut fault = None;
        let _: R<()> = self.whole(l, (i, Range::single(0, 0)), |s, l| {
            let start: Vec<_> = cells.iter().map(|p| (p.0, p.1, Some(Editor::content(l, i, p.0, p.1)), None)).collect();
            for x in &h.scenarios {
                let mut v = start.clone();
                for (p, t) in &x.cells {
                    if let Some(k) = cells.iter().position(|q| q == p) {
                        v[k].2 = Some(Content::from_value(value(t)));
                    }
                }
                if let Err(e) = s.change_unrecorded(l, vec![(i, v)]) {
                    fault = Some(e);
                    break;
                }
                columns.push(seen(l));
            }
            Err(String::new())
        });
        if let Some(e) = fault {
            return Err(e);
        }
        let txt = |t: &str| Some(Content::from_value(Value::Txt(t.into())));
        let mut v = vec![(0, 0, txt(label("Resumen de escenarios")), None), (1, 1, txt(label("Valores actuales")), None), (2, 0, txt(label("Celdas que cambian")), None)];
        for (k, s) in h.scenarios.iter().enumerate() {
            v.push((1, k as u32 + 2, txt(&s.name), None));
        }
        let gap = if results.is_empty() { 0 } else { 1 };
        let row = |k: usize| 3 + k as u32 + if k >= cells.len() { gap } else { 0 };
        if gap > 0 {
            v.push((3 + cells.len() as u32, 0, txt(label("Resultados")), None));
        }
        for (k, p) in cells.iter().chain(&results).enumerate() {
            v.push((row(k), 0, txt(&format!("{}!{}", quote_sheet(&h.name), name_of(*p))), None));
            for (j, c) in columns.iter().enumerate() {
                // As it is seen in its place: 3.5 % is not 0.035.
                v.push((row(k), j as u32 + 1, Some(Content::from_value(c[k].clone())), Some(l.sheets[i].style(p.0, p.1))));
            }
        }
        self.report(l, i, label("Resumen de escenarios"), v, &[190., 110.])
    }
    /// A new sheet after `after` with those cells, all in one step. `widths`: of the first
    /// columns, in pixels. Returns its number.
    #[allow(clippy::type_complexity)]
    pub(crate) fn report(&mut self, l: &mut Workbook, after: usize, name: &str, v: Vec<(u32, u32, Option<Content>, Option<u16>)>, widths: &[f32]) -> R<usize> {
        self.whole(l, (after, Range::single(0, 0)), |s, l| {
            let n = l.sheets.len();
            let i = s.unrecorded(|s| s.add_sheet(l, n - 1))?;
            let free = (1..).map(|k| if k == 1 { name.to_string() } else { format!("{name} {k}") }).find(|x| !l.sheets.iter().any(|h| h.name.eq_ignore_ascii_case(x))).unwrap_or_default();
            s.unrecorded(|s| s.rename(l, i, &free))?;
            s.change_unrecorded(l, vec![(i, v)])?;
            for (c, w) in widths.iter().enumerate() {
                s.unrecorded(|s| s.width(l, i, c as u32, c as u32, *w))?;
            }
            Ok(i)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    #[test]
    fn save_show_and_summary() {
        let (mut l, mut e) = workbook(&["2;=A1*10", "5;"]);
        let r = |s| Range::read(s).unwrap();
        e.save_scenario(&mut l, 0, "Bajo", "el «peor»", &[r("A1:A2")]).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "7".into()), (1, 0, "alto".into())]).unwrap();
        e.save_scenario(&mut l, 0, "Alto", "", &[r("A1:A2")]).unwrap();
        assert!(e.save_scenario(&mut l, 0, "X", "", &[r("B1")]).is_err());
        assert!(e.save_scenario(&mut l, 0, " ", "", &[r("A1")]).is_err());
        let b = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(b.sheets[0].scenarios, l.sheets[0].scenarios);
        assert_eq!((b.sheets[0].scenarios[0].comment.as_str(), b.sheets[0].scenarios[1].cells[1].1.as_str()), ("el «peor»", "alto"));
        e.show_scenario(&mut l, 0, 0).unwrap();
        assert_eq!((l.number_at(0, 0, 1), l.number_at(0, 1, 0)), (Some(20.), Some(5.)));
        e.write(&mut l, 0, vec![(0, 0, "200%".into())]).unwrap();
        let i = e.scenario_summary(&mut l, 0, Some(r("B1"))).unwrap();
        // Now, low and high.
        assert_eq!([1, 2, 3].map(|c| l.number_at(i, 6, c)), [Some(20.), Some(20.), Some(70.)]);
        assert_eq!((l.visible(&l.sheets[i], 3, 2), l.visible(&l.sheets[i], 6, 3)), ("200%".into(), "70".into()));
        assert_eq!(l.number_at(0, 0, 0), Some(2.));
        e.undo(&mut l, false);
        assert_eq!(l.sheets.len(), 1);
        // They move with their cells, and a deleted cell leaves.
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 1, 1).unwrap();
        assert_eq!(l.sheets[0].scenarios[0].cells.iter().map(|c| c.0).collect::<Vec<_>>(), [(0, 0), (2, 0)]);
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 2, -1).unwrap();
        assert_eq!(l.sheets[0].scenarios[0].cells.len(), 1);
        e.remove_scenario(&mut l, 0, 0).unwrap();
        assert_eq!(l.sheets[0].scenarios.len(), 1);
    }
    /// The one that is shown is the active one of an ODS, and another one with the same cells is not any more.
    #[test]
    fn the_one_shown_is_the_active_one() {
        let (mut l, mut e) = workbook(&["2;3"]);
        let r = |s| Range::read(s).unwrap();
        for (n, a) in [("One", "A1"), ("Two", "A1"), ("Other", "B1")] {
            e.save_scenario(&mut l, 0, n, "", &[r(a)]).unwrap();
        }
        let mut v = l.sheets[0].scenarios.clone();
        for (s, on) in v.iter_mut().zip([true, false, true]) {
            s.odf = format!("is-active={on};border-color=#ff0000");
        }
        e.write_scenarios(&mut l, 0, v.clone()).unwrap();
        let on = |l: &Workbook| l.sheets[0].scenarios.iter().map(|s| s.odf.contains("is-active=true")).collect::<Vec<_>>();
        e.show_scenario(&mut l, 0, 1).unwrap();
        assert_eq!(on(&l), [false, true, true]);
        let b = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(b.sheets[0].scenarios, l.sheets[0].scenarios);
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].scenarios, v);
        // Saved again with other values it keeps its border.
        e.save_scenario(&mut l, 0, "Two", "", &[r("A1:B1")]).unwrap();
        assert!(l.sheets[0].scenarios[1].odf.ends_with("#ff0000"));
    }
}

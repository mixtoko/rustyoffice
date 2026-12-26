//! Pivot charts: a chart made from a pivot table, which follows it when its fields change or it is
//! refreshed. In the file the chart says so with `pivotSource`.
use crate::edit::{err, Editor, R};
use crate::edit_chart::{chart_of_pivot, with_series};
use crate::pivot::Definition;
use crate::{Content, Range, Sheet, Workbook};
use ooxml::tree::Child;

const NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const C14: &str = "http://schemas.microsoft.com/office/drawing/2007/8/2/chart";
/// The extension that shows the field buttons on the chart.
const PIVOT_OPTIONS: &str = "{781A3756-C4B2-4CAC-9D66-4F8BD8637D16}";
/// Order of the children of `chartSpace`.
const SPACE: &[&str] = &["date1904", "lang", "roundedCorners", "AlternateContent", "style", "clrMapOvr", "pivotSource", "protection", "chart", "spPr", "txPr", "externalData", "printSettings", "userShapes", "extLst"];

/// What the chart plots of the table: the row with the names of the series and those of the data,
/// and its columns, from that of the names of the points. Without totals nor subtotals of columns.
/// `data` is where the data starts, from the corner of the table.
fn plotted(h: &Sheet, at: Range, d: &Definition, data: (u32, u32)) -> (Range, Vec<u32>) {
    let (f, c) = (at.f0 + data.0.clamp(1, at.f1 - at.f0 + 1), at.c0 + data.1.clamp(1, at.c1 - at.c0 + 1));
    let mut r = Range { f0: f - 1, c0: c - 1, ..at };
    // Each value has its totals, in the axis where they are.
    let (rows, cols) = d.levels();
    let several = |axis: &[Option<usize>]| if axis.contains(&None) { d.values.len() as u32 } else { 1 };
    let (m, n) = (several(&rows), several(&cols));
    if d.total_rows && !d.rows.is_empty() && r.f1 >= f + m {
        r.f1 -= m;
    }
    if d.total_columns && !d.columns.is_empty() && r.c1 >= c + n {
        r.c1 -= n;
    }
    // A subtotal has nothing in the row of the innermost field.
    let last = cols.last() == Some(&None);
    let (names, n) = (r.f0.saturating_sub(last as u32), if last { n } else { 1 });
    let mut own: Vec<u32> = (c..=r.c1).filter(|x| d.columns.len() < 2 || h.cell(names, x - (x - c) % n).is_some_and(|x| x.kind != crate::Kind::Blank)).collect();
    if own.is_empty() {
        own = (c..=r.c1).collect();
    }
    own.insert(0, r.c0);
    (r, own)
}

/// The chart of what is plotted, with all the levels of its labels.
pub(crate) fn named_chart(l: &Workbook, i: usize, r: Range, columns: &[u32], kind: usize) -> R<ooxml::chart::Chart> {
    let mut g = chart_of_pivot(l, &l.sheets[i], r, columns, kind)?;
    l.name_pivot_points(&mut g, i, true);
    Ok(g)
}

/// Whether that kind of chart can plot a pivot table: all but those of points (scatter,
/// bubbles) and stock.
pub fn suits(kind: usize) -> bool {
    kind < crate::objects::CHARTS.len() && !matches!(kind, 5 | 8 | 9 | 11)
}

/// The name of the pivot table in what `pivotSource` says: `[Book]Sheet!Name`, `Sheet!Name` or `Name`.
pub fn source_name(s: &str) -> (&str, Option<String>) {
    let s = s.rsplit_once(']').map_or(s, |x| x.1);
    match s.rsplit_once('!') {
        Some((h, n)) => {
            let h = h.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')).unwrap_or(h);
            (n, Some(h.replace("''", "'")))
        }
        None => (s, None),
    }
}

/// Part, name and buttons of a pivot table as saved: the shown names of its values, then the
/// fields of rows, columns and filters, by the names of its cache.
pub(crate) fn buttons(part: &str, t: &ooxml::xml::Node, fields: &[String]) -> (String, String, Vec<String>) {
    let own: Vec<Option<&str>> = t.child("pivotFields").iter().flat_map(|x| x.all_items("pivotField")).map(|f| f.attr("name")).collect();
    let field = |x: usize| own.get(x).copied().flatten().map(String::from).or_else(|| fields.get(x).cloned());
    let mut v: Vec<String> = t.child("dataFields").iter().flat_map(|x| x.all_items("dataField")).filter_map(|d| d.attr("name").map(String::from).or_else(|| field(d.num::<usize>("fld")?))).take(16).collect();
    for axis in ["rowFields", "colFields"] {
        v.extend(t.child(axis).iter().flat_map(|x| x.all_items("field")).filter_map(|f| usize::try_from(f.num::<i64>("x")?).ok()).filter_map(field).take(16));
    }
    v.extend(t.child("pageFields").iter().flat_map(|x| x.all_items("pageField")).filter_map(|f| f.num::<usize>("fld")).filter_map(field).take(16));
    (part.to_string(), t.attr("name").unwrap_or_default().to_string(), v)
}

impl Workbook {
    /// The field buttons of a pivot chart: values, then the fields of the axis, of the
    /// legend and those that filter it. With the place of the table they belong to.
    pub fn pivot_chart_fields(&self, i: usize, o: usize) -> Option<((usize, Range), Vec<String>)> {
        let Content::Chart(g) = &self.sheets.get(i)?.objects.get(o)?.content else { return None };
        let (n, sheet) = source_name(g.pivot.as_deref()?);
        let j = match sheet {
            Some(s) => self.sheet_index(&s)?,
            None => i,
        };
        let h = &self.sheets[j];
        let (part, _, v) = h.pivot_buttons.iter().find(|x| x.1.eq_ignore_ascii_case(n))?;
        let k = h.pivot_parts.iter().position(|p| p == part)?;
        Some(((j, *h.pivots.get(k)?), v.clone()))
    }
}

impl Editor {
    fn pivot_name(&mut self, l: &Workbook, i: usize, k: usize) -> R<String> {
        let part = l.sheets[i].pivot_parts.get(k).cloned().ok_or("No se encuentra la tabla dinámica")?;
        self.package.xml(&part).map_err(err)?.attr("name").map(String::from).ok_or_else(|| "La tabla dinámica no tiene nombre".into())
    }
    /// Where the data of pivot table `k` starts, from its corner.
    fn pivot_data(&mut self, l: &Workbook, i: usize, k: usize, d: &Definition) -> R<(u32, u32)> {
        let part = l.sheets[i].pivot_parts.get(k).cloned().ok_or("No se encuentra la tabla dinámica")?;
        let x = self.package.xml(&part).map_err(err)?;
        let first = |a: &str, or: usize| x.child("location").and_then(|q| q.num::<u32>(a)).unwrap_or(or as u32);
        Ok((first("firstDataRow", 1 + d.columns.len()), first("firstDataCol", d.rows.len().max(1))))
    }
    /// Keeps the buttons of pivot table `k` as its fields are now.
    fn note_buttons(&mut self, l: &mut Workbook, i: usize, k: usize, name: &str, d: &Definition) {
        let names = crate::pivot::fields(l, d);
        let f = |x: &usize| names.get(*x).cloned().unwrap_or_default();
        let mut v: Vec<String> = crate::pivot::titles(l, d);
        v.extend(d.rows.iter().chain(&d.columns).chain(&d.filters).map(f));
        let part = l.sheets[i].pivot_parts[k].clone();
        let h = std::sync::Arc::make_mut(&mut l.sheets[i]);
        h.pivot_buttons.retain(|x| x.0 != part);
        h.pivot_buttons.push((part, name.to_string(), v));
    }
    /// The range of a pivot table that its charts plot, and which of its columns.
    pub(crate) fn pivot_plotted(&mut self, l: &Workbook, i: usize, k: usize) -> R<(Range, Vec<u32>)> {
        let at = *l.sheets.get(i).and_then(|h| h.pivots.get(k)).ok_or("No se encuentra la tabla dinámica")?;
        let d = self.read_pivot(l, i, k)?;
        if d.values.is_empty() {
            return Err("La tabla dinámica no tiene ningún valor que dibujar".into());
        }
        let data = self.pivot_data(l, i, k, &d)?;
        Ok(plotted(&l.sheets[i], at, &d, data))
    }
    /// A chart of pivot table `k` of sheet `i`, beside it. Returns its number.
    pub fn insert_pivot_chart(&mut self, l: &mut Workbook, i: usize, k: usize, kind: usize) -> R<usize> {
        let at = *l.sheets.get(i).and_then(|h| h.pivots.get(k)).ok_or("No se encuentra la tabla dinámica")?;
        let d = self.read_pivot(l, i, k)?;
        if d.values.is_empty() {
            return Err("La tabla dinámica no tiene ningún valor que dibujar".into());
        }
        if !suits(kind) {
            return Err("Ese tipo de gráfico no vale para una tabla dinámica".into());
        }
        self.takes_charts(l, i)?;
        let name = self.pivot_name(l, i, k)?;
        let source = format!("{}!{name}", crate::functions::quote_sheet(&l.sheets[i].name));
        let data = self.pivot_data(l, i, k, &d)?;
        let (r, columns) = plotted(&l.sheets[i], at, &d, data);
        let g = named_chart(l, i, r, &columns, kind)?;
        self.whole(l, (i, r), |s, l| {
            s.note_buttons(l, i, k, &name, &d);
            let o = s.unrecorded(|s| s.add_chart(l, i, r, &g))?;
            let part = s.chart_part(l, i, o)?;
            ooxml::parts::edit(&mut s.package, &part, |a| {
                let pre = a.root.prefix().to_string();
                let p = if pre.is_empty() { String::new() } else { format!("{pre}:") };
                let e = a.from_text(&format!("<{p}pivotSource xmlns:{0}=\"{1}\"><{p}name>{2}</{p}name><{p}fmtId val=\"0\"/></{p}pivotSource>", if pre.is_empty() { "c" } else { &pre }, NS, ooxml::tree::escape(&source)));
                ooxml::tree::insert(&mut a.root, e, SPACE);
                let x = a.from_text(&format!("<{p}ext xmlns:{0}=\"{1}\" uri=\"{PIVOT_OPTIONS}\"><c14:pivotOptions xmlns:c14=\"{C14}\"><c14:dropZoneFilter val=\"1\"/><c14:dropZoneCategories val=\"1\"/><c14:dropZoneData val=\"1\"/><c14:dropZoneSeries val=\"1\"/></c14:pivotOptions></{p}ext>", if pre.is_empty() { "c" } else { &pre }, NS));
                if a.root.child("extLst").is_none() {
                    let e = a.new(&format!("{p}extLst"));
                    ooxml::tree::insert(&mut a.root, e, SPACE);
                }
                if let Some(v) = a.root.child_mut("extLst") {
                    v.children.push(Child::E(x));
                }
                Ok(())
            })
            .map_err(err)?;
            if let Some(Content::Chart(g)) = l.sheets[i].objects.get(o).map(|x| &x.content) {
                let mut g = (**g).clone();
                g.pivot = Some(source.clone());
                std::sync::Arc::make_mut(&mut l.sheets[i]).objects[o].content = Content::Chart(g.into());
            }
            Ok(o)
        })
    }
    /// Another kind for the pivot chart `o` of sheet `i`.
    pub fn set_pivot_chart_kind(&mut self, l: &mut Workbook, i: usize, o: usize, kind: usize) -> R<()> {
        let Some(Content::Chart(g)) = l.sheets.get(i).and_then(|h| h.objects.get(o)).map(|x| &x.content) else { return Err("Ese gráfico ya no existe".into()) };
        if !suits(kind) {
            return Err("Ese tipo de gráfico no vale para una tabla dinámica".into());
        }
        let mut g = (**g).clone();
        ooxml::chart::preset::set_kind(&mut g, kind);
        self.set_chart(l, i, o, &g)
    }
    /// What button `b` of the pivot chart `o` of sheet `i` stands for: sheet and place of its
    /// table, how it is defined and the field, or none if it is that of a value.
    pub fn pivot_button(&mut self, l: &Workbook, i: usize, o: usize, b: usize) -> R<(usize, usize, Definition, Option<usize>)> {
        let ((j, r), _) = l.pivot_chart_fields(i, o).ok_or("No se encuentra la tabla dinámica")?;
        let k = l.sheets[j].pivots.iter().position(|x| *x == r).ok_or("No se encuentra la tabla dinámica")?;
        let d = self.read_pivot(l, j, k)?;
        let field = b.checked_sub(d.values.len().min(16)).and_then(|b| d.rows.iter().chain(&d.columns).chain(&d.filters).nth(b).copied());
        Ok((j, k, d, field))
    }
    /// Hides those items of a field of pivot table `k`, by their keys, and shows the others.
    pub fn filter_pivot(&mut self, l: &mut Workbook, i: usize, k: usize, field: usize, hidden: std::collections::BTreeSet<String>) -> R<()> {
        let mut d = self.read_pivot(l, i, k)?;
        if hidden.is_empty() {
            d.hidden.remove(&field);
        } else {
            d.hidden.insert(field, hidden);
        }
        self.change_pivot(l, i, k, &d).map(|_| ())
    }
    /// The charts of pivot table `k` of sheet `i` plot it again as it is now.
    pub(crate) fn follow_pivot(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        if !l.sheets.iter().any(|h| h.charts().any(|x| x.1.pivot.is_some())) {
            return Ok(());
        }
        let name = self.pivot_name(l, i, k)?;
        let d = self.read_pivot(l, i, k)?;
        let data = self.pivot_data(l, i, k, &d)?;
        let (r, columns) = plotted(&l.sheets[i], l.sheets[i].pivots[k], &d, data);
        self.note_buttons(l, i, k, &name, &d);
        let here = l.sheets[i].name.clone();
        let mut found = vec![];
        for (j, h) in l.sheets.iter().enumerate() {
            for (o, g) in h.charts() {
                let Some((n, sheet)) = g.pivot.as_deref().map(source_name) else { continue };
                if n.eq_ignore_ascii_case(&name) && sheet.is_none_or(|s| s.eq_ignore_ascii_case(&here)) {
                    found.push((j, o, with_series(g, named_chart(l, i, r, &columns, ooxml::chart::preset::kind_of(g))?)));
                }
            }
        }
        for (j, o, g) in found {
            self.unrecorded(|s| s.set_chart(l, j, o, &g))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::{Data, Function};

    #[test]
    fn names_of_the_source() {
        assert_eq!(source_name("[Libro1.xlsx]Hoja 1!Tabla"), ("Tabla", Some("Hoja 1".to_string())));
        assert_eq!(source_name("'Mi ''hoja'''!T"), ("T", Some("Mi 'hoja'".to_string())));
        assert_eq!(source_name("T"), ("T", None));
    }

    /// By years and months, without the totals nor the row of the years.
    #[test]
    fn groups_of_columns() {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let rows = [["Código", "Año", "Mes", "Ventas"], ["7", "2025", "ene", "1"], ["7", "2025", "feb", "2"], ["8", "2026", "ene", "3"], ["8", "2026", "mar", "4"]];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let mut d = Definition::fresh(0, Range::read("A1:D5").unwrap());
        (d.rows, d.columns, d.values) = (vec![0], vec![1, 2], vec![Data::new(3, Function::Sum)]);
        let series = |l: &Workbook, i: usize| match &l.sheets[0].objects[i].content {
            Content::Chart(g) => g.series().map(|s| (s.name.clone(), s.categories.clone(), s.values.clone())).collect::<Vec<_>>(),
            _ => panic!(),
        };
        let (j, _) = e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 0, 5)).unwrap();
        let o = e.insert_pivot_chart(&mut l, 0, j, 0).unwrap();
        let v = series(&l, o);
        assert_eq!(v.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["2025 - ene", "2025 - feb", "2026 - ene", "2026 - mar"]);
        assert_eq!((&v[0].1[..], &v[0].2[..]), (&["7".to_string(), "8".into()][..], &[Some(1.), None][..]));
        // Two values: one series for each, in each month. The years alone, which are numbers.
        d.values.push(Data::new(3, Function::Count));
        e.change_pivot(&mut l, 0, j, &d).unwrap();
        assert_eq!(series(&l, o).len(), 8);
        (d.columns, d.values) = (vec![1], vec![Data::new(3, Function::Sum)]);
        e.change_pivot(&mut l, 0, j, &d).unwrap();
        assert_eq!(series(&l, o).iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["2025", "2026"]);
    }

    /// In every form, its headings, subtotals and empty rows are not points; a folded item is.
    #[test]
    fn only_the_data_is_drawn() {
        use crate::pivot::{Form, Shape};
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let rows = [["Año", "Mes", "Ventas"], ["Uno", "ene", "1"], ["Uno", "feb", "2"], ["Dos", "ene", "3"], ["Dos", "mar", "4"]];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let mut d = Definition::fresh(0, Range::read("A1:C5").unwrap());
        (d.rows, d.values) = (vec![0, 1], vec![Data::new(2, Function::Sum)]);
        let (j, _) = e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 0, 5)).unwrap();
        let o = e.insert_pivot_chart(&mut l, 0, j, 0).unwrap();
        let points = |l: &Workbook| {
            let g = l.drawn_chart(l.sheets[0].chart(o).unwrap(), 0);
            let s = g.series().next().unwrap();
            s.values.iter().flatten().map(|v| *v as i64).collect::<Vec<_>>()
        };
        for shape in Shape::ALL {
            for k in 0..8 {
                d.form = Form { shape, subtotal: k & 1 > 0, top: k & 2 > 0, repeat: false, blank: k & 4 > 0 };
                d.collapsed.clear();
                e.change_pivot(&mut l, 0, j, &d).unwrap();
                assert_eq!(points(&l), [3, 4, 1, 2], "{:?}", d.form);
                d.collapsed.insert(0, ["dos".to_string()].into());
                e.change_pivot(&mut l, 0, j, &d).unwrap();
                let folded = points(&l);
                let read = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
                assert_eq!((points(&read), folded), (vec![7, 1, 2], vec![7, 1, 2]), "{:?}", d.form);
            }
        }
        d.collapsed.clear();
        e.change_pivot(&mut l, 0, j, &d).unwrap();
        // The proposals see the same.
        let v = e.advised_pivot_charts(&l, 0, j).unwrap();
        assert!(v.iter().all(|a| a.chart.series().next().unwrap().values.len() == 4));
    }

    #[test]
    fn follows_its_table() {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let rows = [["Zona", "Ventas"], ["Norte", "10"], ["Sur", "20"], ["Norte", "5"]];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let mut d = Definition::fresh(0, Range::read("A1:B4").unwrap());
        (d.rows, d.values) = (vec![0], vec![Data::new(1, Function::Sum)]);
        let (j, _) = e.create_pivot(&mut l, &d, crate::pivot_edit::Target::Cell(0, 0, 4)).unwrap();
        let o = e.insert_pivot_chart(&mut l, 0, j, 0).unwrap();
        let g = |l: &Workbook| match &l.sheets[0].objects[o].content {
            Content::Chart(g) => (**g).clone(),
            _ => panic!(),
        };
        let x = g(&l);
        assert_eq!(x.pivot.as_deref(), Some("Datos!TablaDinámica1"));
        assert_eq!(crate::edit_chart::data_of(&x).map(|x| x.1), Range::read("E1:F3"));
        // Another kind, and its button of zones leaves only one.
        e.set_pivot_chart_kind(&mut l, 0, o, 4).unwrap();
        assert_eq!((ooxml::chart::preset::kind_of(&g(&l)), g(&l).pivot.as_deref()), (4, Some("Datos!TablaDinámica1")));
        assert!(e.set_pivot_chart_kind(&mut l, 0, o, 5).is_err() && e.insert_pivot_chart(&mut l, 0, j, 9).is_err());
        let (i, k, _, field) = e.pivot_button(&l, 0, o, 1).unwrap();
        assert_eq!((i, k, field, e.pivot_button(&l, 0, o, 0).unwrap().3), (0, j, Some(0), None));
        let south = crate::pivot::items(&l, &d, 0).into_iter().find(|x| x.text() == "Sur").unwrap().key();
        e.filter_pivot(&mut l, 0, j, 0, [south].into()).unwrap();
        assert_eq!((crate::edit_chart::data_of(&g(&l)).map(|x| x.1), ooxml::chart::preset::kind_of(&g(&l))), (Range::read("E1:F2"), 4));
        e.filter_pivot(&mut l, 0, j, 0, Default::default()).unwrap();
        assert_eq!(crate::edit_chart::data_of(&g(&l)).map(|x| x.1), Range::read("E1:F3"));
        // A new zone: the chart has one more point after refreshing.
        e.write(&mut l, 0, vec![(4, 0, "Este".into()), (4, 1, "7".into())]).unwrap();
        let mut d2 = e.read_pivot(&l, 0, j).unwrap();
        d2.origin = Range::read("A1:B5").unwrap();
        e.change_pivot(&mut l, 0, j, &d2).unwrap();
        assert_eq!(crate::edit_chart::data_of(&g(&l)).map(|x| x.1), Range::read("E1:F4"));
        // Saved and read again it is still a pivot chart.
        let mut b = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let m = Workbook::from_package(&mut b, &mut |_| {}).unwrap();
        assert_eq!(g(&m).pivot.as_deref(), Some("Datos!TablaDinámica1"));
        let mut f = Editor::from_package(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap()).unwrap();
        assert_eq!(f.read_pivot(&m, 0, j).map(|d| d.rows), Ok(vec![0]));
        assert_eq!(m.pivot_chart_fields(0, o).map(|x| x.1), Some(vec!["Suma de Ventas".to_string(), "Zona".into()]));
        let chart = b.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
        let x = String::from_utf8(b.part(&chart).unwrap()).unwrap();
        assert!(x.contains("<c:name>Datos!TablaDinámica1</c:name><c:fmtId val=\"0\"/></c:pivotSource><c:chart>") && x.contains("c14:pivotOptions"), "{x}");
        e.undo(&mut l, false);
        assert_eq!(crate::edit_chart::data_of(&g(&l)).map(|x| x.1), Range::read("E1:F3"));
    }
}

//! Creating, changing and removing sparklines.
use crate::dump::{insert, ORDER};
use crate::edit::{Editor, R};
use crate::functions::quote_sheet;
use crate::sparklines::{read, Class, Group};
use crate::{cell_ref, letters, Range, Workbook};
use ooxml::theme::Color;
use ooxml::tree::{escape, Child, Elem, Tree};
use std::sync::Arc;

const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const XM: &str = "http://schemas.microsoft.com/office/excel/2006/main";
const URI: &str = "{05C60535-1F16-4fd2-B633-F4F36F0B64E0}";

impl Default for Group {
    fn default() -> Self {
        Group { class: Class::Line, series: 0x376092, negative: None, bookmarks: None, height: None, low: None, first: None, last: None, axis: None, thickness: 0.75, min: None, max: None }
    }
}
impl Group {
    fn colors(&self) -> [(&'static str, &'static str, Option<Color>); 7] {
        // In the order of the file.
        [
            ("colorNegative", "negative", self.negative),
            ("colorAxis", "displayXAxis", self.axis),
            ("colorMarkers", "markers", self.bookmarks),
            ("colorFirst", "first", self.first),
            ("colorLast", "last", self.last),
            ("colorHigh", "high", self.height),
            ("colorLow", "low", self.low),
        ]
    }
    fn every_color(&self) -> impl Iterator<Item = Color> {
        self.colors().into_iter().filter_map(|c| c.2).chain([self.series])
    }
    /// Writes what this program knows over a `sparklineGroup`; the rest of it stays.
    fn write(&self, a: &mut Tree, g: &mut Elem) {
        let pre = g.prefix().to_string();
        let pre = if pre.is_empty() { pre } else { pre + ":" };
        match self.class {
            Class::Line => g.remove_attr("type"),
            Class::Column => g.set_attr("type", "column"),
            Class::WinLoss => g.set_attr("type", "stacked"),
        }
        g.set_attr("lineWeight", &self.thickness.to_string());
        for (k, kind, v) in [("manualMin", "minAxisType", self.min), ("manualMax", "maxAxisType", self.max)] {
            match v {
                Some(v) => {
                    g.set_attr(k, &v.to_string());
                    g.set_attr(kind, "custom");
                }
                None if g.attr(k).is_some() => {
                    g.remove_attr(k);
                    g.remove_attr(kind);
                }
                None => {}
            }
        }
        let mut color = |g: &mut Elem, k: &str, c: Color, at: usize| {
            g.children.retain(|x| !matches!(x, Child::E(e) if e.is(k)));
            let e = a.from_text(&format!("<{pre}{k}{}/>", ooxml::theme::picked::sml_text(c)));
            // The colours come first, in a fixed order.
            let i = g.children.iter().enumerate().filter(|x| matches!(x.1, Child::E(_))).nth(at).map_or(g.children.len(), |x| x.0);
            g.children.insert(i, Child::E(e));
        };
        // All eight are always written, as Excel does.
        const NAMES: [&str; 8] = ["colorSeries", "colorNegative", "colorAxis", "colorMarkers", "colorFirst", "colorLast", "colorHigh", "colorLow"];
        let present: Vec<bool> = NAMES.iter().map(|k| g.child(k).is_some()).collect();
        color(g, "colorSeries", self.series, 0);
        for (i, (k, flag, c)) in self.colors().into_iter().enumerate() {
            if c.is_some() { g.set_attr(flag, "1") } else { g.remove_attr(flag) }
            match c {
                Some(c) => color(g, k, c, i + 1),
                None if !present[i + 1] => color(g, k, self.series, i + 1),
                None => {}
            }
        }
    }
}

/// The groups of the sheet, if there are any.
fn groups(a: &mut Tree) -> Option<&mut Elem> {
    a.root.child_mut("extLst")?.elems_mut().find_map(|e| if e.child("sparklineGroups").is_some() { e.child_mut("sparklineGroups") } else { None })
}
fn cells_of(g: &Elem) -> Vec<(u32, u32)> {
    let one = |s: &Elem| s.child("sqref").and_then(|r| cell_ref(r.text().trim()));
    g.child("sparklines").map(|l| l.elems().filter_map(one).collect()).unwrap_or_default()
}
/// Takes out the sparklines of some cells, and the groups and the extension that are left empty.
fn take_out(a: &mut Tree, r: Range) {
    let Some(v) = groups(a) else { return };
    for g in v.elems_mut() {
        if let Some(l) = g.child_mut("sparklines") {
            l.children.retain(|c| !matches!(c, Child::E(s) if s.child("sqref").and_then(|q| cell_ref(q.text().trim())).is_some_and(|p| r.contains(p.0, p.1))));
        }
    }
    v.children.retain(|c| !matches!(c, Child::E(g) if g.child("sparklines").is_some_and(|l| l.elems().next().is_none())));
    if v.elems().next().is_none() {
        if let Some(x) = a.root.child_mut("extLst") {
            x.children.retain(|c| !matches!(c, Child::E(e) if e.child("sparklineGroups").is_some_and(|g| g.elems().next().is_none())));
            if x.elems().next().is_none() {
                a.root.remove("extLst");
            }
        }
    }
}

/// The data of each cell: a row or a column of the range.
fn split(at: Range, data: Range) -> R<Vec<((u32, u32), Range)>> {
    let (rows, cols) = (data.f1 - data.f0 + 1, data.c1 - data.c0 + 1);
    let (h, w) = (at.f1 - at.f0 + 1, at.c1 - at.c0 + 1);
    if h > 1 && w > 1 {
        return Err("Los minigráficos van en una fila o en una columna de celdas".into());
    }
    let n = h * w;
    if n > 100_000 {
        return Err("Son demasiados minigráficos".into());
    }
    let cell = |k: u32| if h > 1 { (at.f0 + k, at.c0) } else { (at.f0, at.c0 + k) };
    let row = |k: u32| Range { f0: data.f0 + k, f1: data.f0 + k, ..data };
    let col = |k: u32| Range { c0: data.c0 + k, c1: data.c0 + k, ..data };
    if n == 1 {
        return if rows == 1 || cols == 1 { Ok(vec![(cell(0), data)]) } else { Err("Para una sola celda, los datos tienen que ser una fila o una columna".into()) };
    }
    if n == rows && (h > 1 || n != cols) {
        return Ok((0..n).map(|k| (cell(k), row(k))).collect());
    }
    if n == cols {
        return Ok((0..n).map(|k| (cell(k), col(k))).collect());
    }
    Err(format!("Hay {n} celdas para {rows} filas y {cols} columnas de datos"))
}

impl Editor {
    fn sparklines_step(&mut self, l: &mut Workbook, i: usize, r: Range, f: impl FnOnce(&mut Tree) -> R<()>) -> R<()> {
        if l.sheets.get(i).is_none_or(|h| h.protected) {
            return Err("La hoja está protegida".into());
        }
        self.whole(l, (i, r), |s, l| {
            let n = s.tail(l, i, |a, _| {
                f(a)?;
                Ok(a.root.child("extLst").map(|e| e.to_node()))
            })?;
            let v = n.map(|n| read(&n, &|c| l.styles.color(c))).unwrap_or_default();
            Arc::make_mut(&mut l.sheets[i]).sparklines = v;
            Ok(())
        })
    }
    /// Sparklines in the cells of `at` with the rows or the columns of `data`, all in one group.
    pub fn insert_sparklines(&mut self, l: &mut Workbook, i: usize, at: Range, data: (usize, Range), group: &Group) -> R<()> {
        let v = split(at, data.1)?;
        self.theme_for(group.every_color())?;
        let sheet = quote_sheet(&l.sheets.get(data.0).ok_or("No existe esa hoja")?.name);
        let list: String = v
            .iter()
            .map(|((f, c), d)| format!("<x14:sparkline><xm:f>{}!{}</xm:f><xm:sqref>{}{}</xm:sqref></x14:sparkline>", escape(&sheet), d.a1(), letters(*c), f + 1))
            .collect();
        self.sparklines_step(l, i, at, |a| {
            take_out(a, at);
            let mut g = a.from_text(&format!("<x14:sparklineGroup xmlns:x14=\"{X14}\" xmlns:xm=\"{XM}\" displayEmptyCellsAs=\"gap\"><x14:sparklines>{list}</x14:sparklines></x14:sparklineGroup>"));
            group.write(a, &mut g);
            if groups(a).is_none() {
                let main = a.root.prefix().to_string();
                let main = if main.is_empty() { main } else { main + ":" };
                if a.root.child("extLst").is_none() {
                    let e = a.new(&format!("{main}extLst"));
                    insert(&mut a.root, e, ORDER);
                }
                let e = a.from_text(&format!("<{main}ext xmlns:x14=\"{X14}\" uri=\"{URI}\"><x14:sparklineGroups xmlns:xm=\"{XM}\"/></{main}ext>"));
                a.root.child_mut("extLst").ok_or("no se puede escribir")?.children.push(Child::E(e));
            }
            groups(a).ok_or("no se puede escribir")?.children.push(Child::E(g));
            Ok(())
        })
    }
    /// Gives another look to the groups that have a sparkline in some cells.
    pub fn change_sparklines(&mut self, l: &mut Workbook, i: usize, r: Range, group: &Group) -> R<()> {
        self.theme_for(group.every_color())?;
        self.sparklines_step(l, i, r, |a| {
            let mut v = std::mem::take(&mut groups(a).ok_or("No hay minigráficos en esas celdas")?.children);
            let mut n = 0;
            for c in &mut v {
                if let Child::E(g) = c {
                    if cells_of(g).iter().any(|p| r.contains(p.0, p.1)) {
                        group.write(a, g);
                        n += 1;
                    }
                }
            }
            groups(a).ok_or("no se puede escribir")?.children = v;
            if n == 0 { Err("No hay minigráficos en esas celdas".into()) } else { Ok(()) }
        })
    }
    pub fn remove_sparklines(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        if !l.sheets.get(i).is_some_and(|h| h.sparklines.iter().any(|m| r.contains(m.cell.0, m.cell.1))) {
            return Err("No hay minigráficos en esas celdas".into());
        }
        self.sparklines_step(l, i, r, |a| {
            take_out(a, r);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
    }
    #[test]
    fn insert_change_and_remove() {
        let (mut l, mut e) = workbook(&["1;2;3", "4;-5;6"]);
        let r = |s| Range::read(s).unwrap();
        let g = Group { class: Class::Column, series: 0x112233, negative: Some(0xFF0000), min: Some(-10.), ..Default::default() };
        assert!(e.insert_sparklines(&mut l, 0, r("E1:E5"), (0, r("A1:C2")), &g).is_err());
        e.insert_sparklines(&mut l, 0, r("E1:E2"), (0, r("A1:C2")), &g).unwrap();
        e.insert_sparklines(&mut l, 0, r("A4:C4"), (0, r("A1:C2")), &Group::default()).unwrap();
        let k = reread(&mut e, &l);
        let v = &k.sheets[0].sparklines;
        assert_eq!(v.iter().map(|m| (m.cell, m.data.a1())).collect::<Vec<_>>(), [((0, 4), "A1:C1".into()), ((1, 4), "A2:C2".into()), ((3, 0), "A1:A2".into()), ((3, 1), "B1:B2".into()), ((3, 2), "C1:C2".into())]);
        assert_eq!((v[0].group.class, v[0].group.series, v[0].group.negative, v[0].group.min, v[0].group.axis), (Class::Column, 0x112233, Some(0xFF0000), Some(-10.), None));
        assert_eq!(v[2].group.class, Class::Line);
        // Another look for the first group only.
        e.change_sparklines(&mut l, 0, r("E1"), &Group { class: Class::WinLoss, height: Some(0x00FF00), ..Default::default() }).unwrap();
        let k = reread(&mut e, &l);
        let v = &k.sheets[0].sparklines;
        assert_eq!((v[1].group.class, v[1].group.negative, v[1].group.min, v[1].group.height), (Class::WinLoss, None, None, Some(0x00FF00)));
        assert_eq!(v[2].group.class, Class::Line);
        e.remove_sparklines(&mut l, 0, r("A1:Z100")).unwrap();
        assert!(l.sheets[0].sparklines.is_empty() && reread(&mut e, &l).sheets[0].sparklines.is_empty());
        for n in [5, 5, 2, 0] {
            e.undo(&mut l, false);
            assert_eq!(l.sheets[0].sparklines.len(), n);
        }
    }
}

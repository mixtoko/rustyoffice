//! Changing a chart that already exists: kind, data, titles, legend and colors.
//! Titles, legend and colors are edited in its XML; the kind and the data rebuild it.
use crate::edit::{err, Editor, R};
use crate::objects::{anchor, chart};
use crate::{Content, Workbook, Range};
use ooxml::tree::{escape, Tree, Elem, Child};
use ooxml::chart::{Chart, Pos, Kind};
use ooxml::parts::edit;
use ooxml::xml::Node;
use std::sync::Arc;

const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const CHART_ORDER: &[&str] = &["title", "autoTitleDeleted", "pivotFmts", "view3D", "floor", "sideWall", "backWall", "plotArea", "legend", "plotVisOnly", "dispBlanksAs", "showDLblsOverMax", "extLst"];
const AXIS_ORDER: &[&str] = &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt"];
const SERIES_ORDER: &[&str] = &["idx", "order", "tx", "spPr"];

/// What is changed; whatever is `None` is left as it is.
#[derive(Clone, Debug, Default)]
pub struct ChartChange {
    /// One of `objects::CHARTS`.
    pub kind: Option<usize>,
    /// Sheet (by its name, or the same one) and range of the data.
    pub data: Option<(Option<String>, Range)>,
    /// Empty removes the title.
    pub title: Option<String>,
    pub x_axis: Option<String>,
    pub y_axis: Option<String>,
    /// `Some(None)` removes the legend.
    pub legend: Option<Option<Pos>>,
    /// Color of each series, in their order.
    pub colors: Vec<(usize, u32)>,
}

/// Kind from `objects::CHARTS` closest to the chart's own.
pub fn kind_of(g: &Chart) -> usize {
    match g.groups.first().map(|x| x.kind) {
        Some(Kind::Bars { horizontal: true }) => 1,
        Some(Kind::Lines) => 2,
        Some(Kind::Area) => 3,
        Some(Kind::Circular { .. }) => 4,
        Some(Kind::Dispersion) => 5,
        _ => 0,
    }
}

/// Sheet and range that cover the data of all the series.
pub fn data_of(g: &Chart) -> Option<(Option<String>, Range)> {
    let mut sheet: Option<Option<String>> = None;
    let mut r: Option<Range> = None;
    for s in g.groups.iter().flat_map(|x| &x.series) {
        for f in s.refs.iter().flatten() {
            let f = f.trim().trim_start_matches('=').trim_matches(['(', ')']);
            for part in f.split(',') {
                let (h, x) = match part.rsplit_once('!') {
                    Some((h, x)) => (Some(h.trim_matches('\'').replace("''", "'")), x),
                    None => (None, part),
                };
                let g = Range::read(&x.replace('$', ""))?;
                match &sheet {
                    Some(a) if !a.as_deref().map(str::to_lowercase).eq(&h.as_deref().map(str::to_lowercase)) => return None,
                    _ => sheet = Some(h),
                }
                r = Some(match r {
                    Some(a) => Range { f0: a.f0.min(g.f0), c0: a.c0.min(g.c0), f1: a.f1.max(g.f1), c1: a.c1.max(g.c1) },
                    None => g,
                });
            }
        }
    }
    Some((sheet?, r?))
}

fn prefix(a: &Tree) -> String {
    let p = a.root.prefix();
    if p.is_empty() { String::new() } else { format!("{p}:") }
}
/// Title with its text, for the chart or for an axis.
fn title(a: &mut Tree, pre: &str, s: &str) -> Elem {
    let paragraphs: String = s.lines().map(|l| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape(l))).collect();
    a.from_text(&format!("<{pre}title><{pre}tx><{pre}rich xmlns:a=\"{DML}\"><a:bodyPr/><a:lstStyle/>{paragraphs}</{pre}rich></{pre}tx><{pre}overlay val=\"0\"/></{pre}title>"))
}
fn set_title(a: &mut Tree, s: &str) {
    let pre = prefix(a);
    let new = (!s.trim().is_empty()).then(|| title(a, &pre, s.trim()));
    let auto = a.from_text(&format!("<{pre}autoTitleDeleted val=\"{}\"/>", if new.is_some() { 0 } else { 1 }));
    let Some(c) = a.root.child_mut("chart") else { return };
    c.remove("title");
    c.remove("autoTitleDeleted");
    if let Some(t) = new {
        crate::dump::insert(c, t, CHART_ORDER);
    }
    crate::dump::insert(c, auto, CHART_ORDER);
}
/// Axes: the horizontal one is the first except in horizontal bar charts.
fn set_axis(a: &mut Tree, x: bool, s: &str) {
    let pre = prefix(a);
    let new = (!s.trim().is_empty()).then(|| title(a, &pre, s.trim()));
    let Some(area) = a.root.child_mut("chart").and_then(|c| c.child_mut("plotArea")) else { return };
    let sideways = area.elems().any(|e| e.is("barChart") && e.child("barDir").and_then(|d| d.attr("val")).as_deref() == Some("bar"));
    let axes: Vec<usize> = area.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(e) if matches!(e.local(), "catAx" | "valAx" | "dateAx"))).map(|(i, _)| i).collect();
    let k = if x != sideways { 0 } else { 1 };
    let Some(Child::E(e)) = axes.get(k).and_then(|i| area.children.get_mut(*i)) else { return };
    e.remove("title");
    if let Some(t) = new {
        crate::dump::insert(e, t, AXIS_ORDER);
    }
}
fn set_legend(a: &mut Tree, p: Option<Pos>) {
    let pre = prefix(a);
    let fresh = p.map(|p| {
        let v = match p {
            Pos::Right => "r",
            Pos::Left => "l",
            Pos::Top => "t",
            Pos::Bottom => "b",
        };
        a.from_text(&format!("<{pre}legend><{pre}legendPos val=\"{v}\"/><{pre}overlay val=\"0\"/></{pre}legend>"))
    });
    let Some(c) = a.root.child_mut("chart") else { return };
    // The existing one keeps its formatting; only its place changes.
    match (c.child_mut("legend"), fresh) {
        (Some(l), Some(n)) => {
            let pos = n.child("legendPos").cloned();
            l.remove("legendPos");
            if let Some(p) = pos {
                l.children.insert(0, Child::E(p));
            }
        }
        (None, Some(n)) => crate::dump::insert(c, n, CHART_ORDER),
        (Some(_), None) => {
            c.remove("legend");
        }
        (None, None) => {}
    }
}
fn set_color(a: &mut Tree, k: usize, color: u32) {
    let pre = prefix(a);
    let fill = format!("<a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", color & 0xFFFFFF);
    let line = a.from_text(&format!("<{pre}spPr xmlns:a=\"{DML}\"><a:ln w=\"28575\" cap=\"rnd\">{fill}<a:round/></a:ln></{pre}spPr>"));
    let full = a.from_text(&format!("<{pre}spPr xmlns:a=\"{DML}\">{fill}</{pre}spPr>"));
    let Some(area) = a.root.child_mut("chart").and_then(|c| c.child_mut("plotArea")) else { return };
    let mut n = 0;
    for g in area.elems_mut().filter(|e| e.local().ends_with("Chart")) {
        let is_line = matches!(g.local(), "lineChart" | "line3DChart" | "scatterChart" | "radarChart");
        for s in g.elems_mut().filter(|e| e.is("ser")) {
            if n == k {
                s.remove("spPr");
                crate::dump::insert(s, if is_line { line.clone() } else { full.clone() }, SERIES_ORDER);
                // The markers, in the same color.
                if let Some(m) = s.child_mut("marker").and_then(|m| m.child_mut("spPr")) {
                    m.children.retain(|h| !matches!(h, Child::E(e) if e.is("solidFill")));
                    if let Ok(x) = Tree::read(format!("<x xmlns:a=\"{DML}\">{fill}</x>").as_bytes()) {
                        m.children.splice(0..0, x.root.children);
                    }
                }
                return;
            }
            n += 1;
        }
    }
}

impl Editor {
    /// Chart part that is object `k` of the sheet.
    fn chart_part(&mut self, l: &Workbook, i: usize, k: usize) -> R<String> {
        let n = l.sheets[i].objects.get(k).filter(|o| matches!(o.content, Content::Chart(_))).ok_or("Eso no es un gráfico")?.n;
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        let mut a = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let mut id = None;
        if let Some(e) = anchor(&mut a, n) {
            e.walk(&mut |x| {
                if x.is("chart") && id.is_none() {
                    id = x.attr("r:id").or_else(|| x.attr("id"));
                }
            });
        }
        let id = id.ok_or("este gráfico no se puede cambiar")?;
        let r = self.package.relationships(&d);
        r.get(&id).filter(|r| !r.external).map(|r| r.target.clone()).ok_or_else(|| "no se encuentra el gráfico".into())
    }
    pub fn edit_chart(&mut self, l: &mut Workbook, i: usize, k: usize, c: ChartChange) -> R<()> {
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        let part = self.chart_part(l, i, k)?;
        let Content::Chart(g) = &l.sheets[i].objects[k].content else { return Err("Eso no es un gráfico".into()) };
        let g = g.clone();
        // Rebuild it, if the kind or the data change.
        let new = if c.kind.is_some_and(|t| t != kind_of(&g)) || c.data.is_some() {
            let (sheet, r) = c.data.clone().or_else(|| data_of(&g)).ok_or("No se sabe de dónde salen los datos de este gráfico: elige el rango")?;
            let j = match &sheet {
                Some(n) => l.sheet_index(n).ok_or_else(|| format!("No hay una hoja «{n}»"))?,
                None => i,
            };
            let h = l.sheets[j].clone();
            let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
            Some(chart(l, &h, r, c.kind.unwrap_or_else(|| kind_of(&g)))?)
        } else {
            None
        };
        let theme = l.styles.theme.clone();
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            if let Some(x) = new {
                s.package.set(&part, x.into_bytes());
                // Whatever it had and was not changed is kept.
                if c.title.is_none() {
                    if let Some(t) = &g.title {
                        edit(&mut s.package, &part, |a| Ok(set_title(a, t))).map_err(err)?;
                    }
                }
            }
            let b = edit(&mut s.package, &part, |a| {
                if let Some(t) = &c.title {
                    set_title(a, t);
                }
                if let Some(t) = &c.x_axis {
                    set_axis(a, true, t);
                }
                if let Some(t) = &c.y_axis {
                    set_axis(a, false, t);
                }
                if let Some(p) = c.legend {
                    set_legend(a, p);
                }
                for (k, color) in &c.colors {
                    set_color(a, *k, *color);
                }
                Ok(a.write())
            })
            .map_err(err)?;
            let g = ooxml::chart::read(&Node::read(&b).map_err(err)?, &theme);
            Arc::make_mut(&mut l.sheets[i]).objects[k].content = Content::Chart(g.into());
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    #[test]
    fn change_titles_legend_colors_and_kind() {
        let mut q = crate::blank::template("Datos");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let mut rows = String::from("<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Mes</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>Ventas</t></is></c><c r=\"C1\" t=\"inlineStr\"><is><t>Gastos</t></is></c></row>");
        for f in 2..=5 {
            rows += &format!("<row r=\"{f}\"><c r=\"A{f}\" t=\"inlineStr\"><is><t>M{f}</t></is></c><c r=\"B{f}\"><v>{}</v></c><c r=\"C{f}\"><v>{}</v></c></row>", f * 10, f * 3);
        }
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>")).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), 0).unwrap();
        let g = |l: &Workbook| match &l.sheets[0].objects[k].content {
            Content::Chart(g) => g.clone(),
            _ => panic!(),
        };
        assert_eq!(data_of(&g(&l)).map(|x| x.1), Range::read("A1:C5"));
        let c = ChartChange { title: Some("Resumen".into()), x_axis: Some("Mes".into()), y_axis: Some("Euros".into()), legend: Some(Some(Pos::Right)), colors: vec![(1, 0xFF0000)], ..Default::default() };
        e.edit_chart(&mut l, 0, k, c).unwrap();
        let x = g(&l);
        assert_eq!((x.title.as_deref(), x.cat_title.as_deref(), x.val_title.as_deref(), x.legend), (Some("Resumen"), Some("Mes"), Some("Euros"), Some(Pos::Right)));
        assert_eq!(x.groups[0].series[1].color, Some(0xFF0000));
        // It is saved and read back the same.
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let r = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let Content::Chart(y) = &r.sheets[0].objects[0].content else { panic!() };
        assert_eq!((y.title.as_deref(), y.val_title.as_deref(), y.legend), (Some("Resumen"), Some("Euros"), Some(Pos::Right)));
        // Another kind: lines, with the same title; and with no legend or title.
        e.edit_chart(&mut l, 0, k, ChartChange { kind: Some(2), ..Default::default() }).unwrap();
        assert_eq!((kind_of(&g(&l)), g(&l).title.as_deref()), (2, Some("Resumen")));
        e.edit_chart(&mut l, 0, k, ChartChange { title: Some(String::new()), legend: Some(None), ..Default::default() }).unwrap();
        assert_eq!((g(&l).title.clone(), g(&l).legend), (None, None));
        // Less data.
        e.edit_chart(&mut l, 0, k, ChartChange { data: Some((None, Range::read("A1:B5").unwrap())), ..Default::default() }).unwrap();
        assert_eq!(g(&l).groups[0].series.len(), 1);
        e.undo(&mut l, false).unwrap();
        assert_eq!(g(&l).groups[0].series.len(), 2);
    }
}

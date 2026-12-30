//! New charts, and moving or removing what floats over the sheet.
use crate::edit::{Content as Content2, Editor, R};
use crate::{Anchor, Content, Sheet, Workbook, Object, Point, Range, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Tree, Elem};
use ooxml::parts::{add_part, add_parts, edit};
use ooxml::xml::Node;
use std::sync::Arc;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const EMU: f64 = 9525.;
/// Size of a new chart, in pixels.
pub(crate) const SIZE: (f64, f64) = (480., 290.);

/// As `ooxml::chart::preset` numbers them.
pub const CHARTS: [&str; ooxml::chart::preset::COUNT] = ["Columnas", "Barras", "Líneas", "Áreas", "Circular", "Dispersión", "Anillo", "Radial", "Burbujas", "Cotización", "Columnas y líneas", "Superficie"];
/// The ones Office added in 2016, that go after those: `CHARTS.len()` and on.
pub const MODERN: [&str; ooxml::chart::modern::COUNT] = ["En cascada", "Embudo", "Histograma", "Pareto", "Cajas y bigotes", "Rectángulos", "Proyección solar"];
/// The part of a chart, what it is, and how the drawing says that it is there.
pub(crate) fn add_chart_part(q: &mut ooxml::Package, drawing: &str, xml: Vec<u8>, modern: bool) -> Result<String, ooxml::Error> {
    let (part, xml, kind, content) = chart_part(q, xml, modern, &mut Default::default());
    add_part(q, drawing, &part, xml, kind, content)
}
/// The same as `add_parts` takes it. `seen` is what `free_name_after` keeps for many of them.
pub(crate) fn chart_part(q: &ooxml::Package, xml: Vec<u8>, modern: bool, seen: &mut std::collections::HashMap<String, usize>) -> (String, Vec<u8>, &'static str, &'static str) {
    let (first, kind, content) = match modern {
        true => ("xl/charts/chartEx1.xml", ooxml::chart::modern::RELATIONSHIP, ooxml::chart::modern::CONTENT_TYPE),
        false => ("xl/charts/chart1.xml", "chart", ooxml::chart::write::CONTENT_TYPE),
    };
    (crate::sheet_copy::free_name_after(q, first, seen), xml, kind, content)
}
/// A chart to be put in a sheet, with its place and its size there.
pub(crate) struct NewChart<'a> {
    pub at: Point,
    pub size: (f64, f64),
    pub xml: Vec<u8>,
    pub description: Option<&'a str>,
}
/// The frame with a chart; `named` is its `cNvPr`.
fn frame(g: &ooxml::chart::Chart, named: &str, rel: &str, size: (f64, f64)) -> String {
    let (uri, tag, space) = if g.modern.is_some() { (ooxml::chart::modern::NAMESPACE.to_string(), "cx", ooxml::chart::modern::NAMESPACE.to_string()) } else { (format!("{DML}/chart"), "c", format!("{DML}/chart")) };
    let f = format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr>{named}<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{uri}\"><{tag}:chart xmlns:{tag}=\"{space}\" xmlns:r=\"{REL}\" r:id=\"{rel}\"/></a:graphicData></a:graphic></xdr:graphicFrame>");
    match &g.modern {
        Some(m) => ooxml::chart::modern::alternate(m, "xdr", &f, ((size.0 * EMU) as i64, (size.1 * EMU) as i64)),
        None => f,
    }
}

fn err(e: ooxml::Error) -> String {
    e.to_string()
}
/// The cell where a pixel of the sheet is.
pub fn point(h: &Sheet, x: f64, y: f64) -> Point {
    let (x, y) = (x.max(0.), y.max(0.));
    let (col, row) = (h.width.index(x, MAX_COLS), h.height.index(y, MAX_ROWS));
    Point { col, dx: (x - h.width.pos(col)).clamp(0., h.width.size(col)), row, dy: (y - h.height.pos(row)).clamp(0., h.height.size(row)) }
}
fn to_px(h: &Sheet, p: &Point) -> (f64, f64) {
    (h.width.pos(p.col) + p.dx.clamp(0., h.width.size(p.col)), h.height.pos(p.row) + p.dy.clamp(0., h.height.size(p.row)))
}
/// Left, top, width and height in sheet pixels.
pub fn bbox(h: &Sheet, a: &Anchor) -> [f64; 4] {
    match a {
        Anchor::TwoCell(a, b) => {
            let (a, b) = (to_px(h, a), to_px(h, b));
            [a.0, a.1, b.0 - a.0, b.1 - a.1]
        }
        Anchor::OneCell(a, w, al) => {
            let a = to_px(h, a);
            [a.0, a.1, *w, *al]
        }
        Anchor::Absolute(x, y, w, al) => [*x, *y, *w, *al],
        Anchor::OnSide(a, b) => crate::objects_many::on_its_side(bbox(h, &Anchor::TwoCell(*a, *b))),
        Anchor::OneCellOnSide(a, w, al) => crate::objects_many::on_its_side(bbox(h, &Anchor::OneCell(*a, *al, *w))),
    }
}
/// How many rows and columns there are up to the end of something over the cells.
pub(crate) fn end(h: &Sheet, a: &Anchor) -> (u32, u32) {
    let (p, q) = match a {
        Anchor::TwoCell(p, q) | Anchor::OnSide(p, q) => (*p, *q),
        a => {
            let seen = if let Anchor::OneCellOnSide(p, w, al) = a { Anchor::OneCell(*p, *al, *w) } else { *a };
            let [x, y, w, al] = bbox(h, &seen);
            (point(h, x, y), point(h, x + w, y + al))
        }
    };
    // What ends where a row begins does not reach it: with a hair more or less it was one row more or less.
    let past = |from: u32, to: u32, far: f64| (to + (far > 0.1) as u32).max(from + 1);
    (past(p.row, q.row, q.dy), past(p.col, q.col, q.dx))
}

fn picture_type(ext: &str) -> R<&'static str> {
    Ok(match ext {
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return Err("Esa imagen no es PNG, JPEG, GIF ni BMP".into()),
    })
}
/// Those ranges without what goes past the cells in use.
pub(crate) fn within(h: &Sheet, v: &[Range]) -> Vec<Range> {
    v.iter().map(|r| Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..*r }).collect()
}
/// The top left corner of a cell.
pub(crate) fn corner((f, c): (u32, u32)) -> Point {
    Point { col: c.min(MAX_COLS - 1), dx: 0., row: f.min(MAX_ROWS - 1), dy: 0. }
}
/// Anchors of the drawing, in the order they are read.
pub(crate) fn anchor(a: &mut Tree, n: usize) -> Option<&mut Elem> {
    a.root.elems_mut().nth(n)
}

impl Workbook {
    /// The part of a chart that was copied in this workbook, if all the cells it reads are here.
    pub(crate) fn chart_that_reads_here(&self, part: &[u8]) -> Option<Vec<u8>> {
        let xml = ooxml::chart::carry::clean(part)?;
        let g = ooxml::chart::read(&Node::read_chart(&xml).ok()?, &self.styles.theme);
        let here = |r: &String| r.rsplit_once('!').is_some_and(|(n, _)| self.sheet_index(&crate::parse::sheet_name(&format!("{n}!"))).is_some());
        let mut refs = g.series().flat_map(|s| s.refs.iter().chain([&s.size_ref]).flatten()).chain(&g.title_ref).peekable();
        (refs.peek().is_some() && refs.all(here)).then_some(xml)
    }
}

impl Editor {
    pub(crate) fn drawing(&mut self, i: usize) -> Option<String> {
        self.package.relationships(&self.parts[i]).values().find(|r| r.kind == "drawing" && !r.external).map(|r| r.target.clone())
    }
    /// The part with the drawing of the sheet, made now if it has none.
    pub(crate) fn drawing_part(&mut self, i: usize) -> R<String> {
        if let Some(d) = self.drawing(i) {
            return Ok(d);
        }
        let q = &mut self.package;
        let d = (1..).map(|k| format!("xl/drawings/drawing{k}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
        let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>");
        let rel = add_part(q, &self.parts[i], &d, b.into_bytes(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").map_err(err)?;
        self.k[i].drawing = Some(rel);
        Ok(d)
    }
    /// Plots the data of the range in a new chart, beside it. Returns its number.
    pub fn insert_chart(&mut self, l: &mut Workbook, i: usize, r: Range, kind: usize) -> R<usize> {
        self.insert_chart_of(l, i, &[r], kind)
    }
    /// The same from several ranges: columns that are not together, or rows.
    pub fn insert_chart_of(&mut self, l: &mut Workbook, i: usize, v: &[Range], kind: usize) -> R<usize> {
        let r = self.chart_data(l, i, v)?;
        let h = l.sheets[i].clone();
        let v = within(&h, v);
        let g = if let [r] = v[..] { crate::edit_chart::chart(l, &h, r, kind, None) } else { crate::edit_chart::chart_of_many(l, &h, &v, kind) }?;
        self.add_chart(l, i, r, &g)
    }
    /// The box around the data of a chart, if the sheet takes one.
    pub(crate) fn chart_data(&self, l: &Workbook, i: usize, v: &[Range]) -> R<Range> {
        if self.is_csv() {
            return Err("Un CSV no guarda gráficos: guárdalo como Excel para crearlos".into());
        }
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        Ok(within(h, v).into_iter().reduce(|a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) }).ok_or("No hay números que dibujar en lo seleccionado")?)
    }
    /// Puts a chart beside the data it is of.
    pub(crate) fn add_chart(&mut self, l: &mut Workbook, i: usize, r: Range, g: &ooxml::chart::Chart) -> R<usize> {
        let h = l.sheets[i].clone();
        let xml = ooxml::chart::parts::made(&self.package, g, &l.styles.theme);
        // To the right of the data, and of the columns that go on from them, without covering another one.
        let used = |c: u32| h.in_range(Range { f0: r.f0, f1: r.f0 + 14, c0: c, c1: c }).any(|x| x.1.kind != crate::Kind::Blank);
        let c = (r.c1 + 1..r.c1 + 9).find(|c| !used(*c)).unwrap_or(r.c1 + 1);
        let (x, mut y) = (h.width.pos(c) + 20., h.height.pos(r.f0) + 4.);
        while let Some(c) = h.objects.iter().map(|o| bbox(&h, &o.anchor)).find(|c| c[0] < x + SIZE.0 && c[0] + c[2] > x && c[1] < y + SIZE.1 && c[1] + c[3] > y) {
            y = c[1] + c[3] + 12.;
        }
        self.place_chart(l, i, r, point(&h, x, y), SIZE, xml.into_bytes(), None)
    }
    /// Puts the part of a chart in the drawing of the sheet.
    #[allow(clippy::too_many_arguments)]
    fn place_chart(&mut self, l: &mut Workbook, i: usize, r: Range, at: Point, size: (f64, f64), xml: Vec<u8>, description: Option<&str>) -> R<usize> {
        self.place_charts(l, i, r, vec![NewChart { at, size, xml, description }])?.pop().ok_or_else(Default::default)
    }
    /// Puts several, reading and writing the drawing once. Returns their numbers.
    pub(crate) fn place_charts(&mut self, l: &mut Workbook, i: usize, r: Range, v: Vec<NewChart>) -> R<Vec<usize>> {
        let read = |x: &NewChart| Ok(ooxml::chart::read(&Node::read_chart(&x.xml).map_err(err)?, &l.styles.theme));
        let all = v.iter().map(read).collect::<R<Vec<ooxml::chart::Chart>>>()?;
        self.whole(l, (i, r), |s, l| {
            s.package.refresh();
            let drawing = s.drawing_part(i)?;
            let q = &mut s.package;
            let mut taken = Default::default();
            let (mut parts, mut places) = (vec![], vec![]);
            for (x, g) in v.into_iter().zip(&all) {
                parts.push(chart_part(q, x.xml, g.modern.is_some(), &mut taken));
                places.push((x.at, x.size, x.description));
            }
            let rels = add_parts(q, &drawing, parts).map_err(err)?;
            let first = edit(q, &drawing, |a| {
                let mut id = 1;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let called = ooxml::word("Gráfico");
                let first = a.root.elems().count();
                for ((g, rel), (p, size, description)) in all.iter().zip(&rels).zip(&places) {
                    let descr = description.filter(|d| !d.is_empty()).map(|d| format!(" descr=\"{}\"", ooxml::tree::escape(d))).unwrap_or_default();
                    let e = a.from_text(&format!(
                        "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/>{}<xdr:clientData/></xdr:oneCellAnchor>",
                        p.col,
                        (p.dx * EMU) as i64,
                        p.row,
                        (p.dy * EMU) as i64,
                        (size.0 * EMU) as i64,
                        (size.1 * EMU) as i64,
                        frame(g, &format!("<xdr:cNvPr id=\"{id}\" name=\"{called} {id}\"{descr}/>"), rel, *size)
                    ));
                    a.root.children.push(ooxml::tree::Child::E(e));
                    id = id.saturating_add(1);
                }
                Ok(first)
            })
            .map_err(err)?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            let from = h.objects.len();
            for (k, (g, (p, size, _))) in all.into_iter().zip(places).enumerate() {
                h.objects.push(Object { anchor: Anchor::OneCell(p, size.0, size.1), content: Content::Chart(g.into()), n: first + k, art: false, hidden: false });
            }
            Ok((from..h.objects.len()).collect())
        })
    }
    /// The chart as one of the other family: those of Office 2016 are another kind of part, and
    /// their place in the drawing says so.
    pub(crate) fn swap_chart(&mut self, l: &mut Workbook, i: usize, k: crate::ChartAt, old: &str, g: &ooxml::chart::Chart) -> R<()> {
        let theme = l.styles.theme.clone();
        let xml = ooxml::chart::parts::made(&self.package, g, &theme).into_bytes();
        let new = ooxml::chart::read(&Node::read_chart(&xml).map_err(err)?, &theme);
        let old = old.to_string();
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            let drawing = s.drawing(i).ok_or("no se encuentra el dibujo")?;
            let q = &mut s.package;
            let rel = add_chart_part(q, &drawing, xml, new.modern.is_some()).map_err(err)?;
            let h = &l.sheets[i];
            let o = &h.objects[k.object];
            let c = bbox(h, &o.anchor);
            let was = edit(q, &drawing, |a| {
                let mut id = 0;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0)) });
                let Some(e) = anchor(a, o.n) else { return Ok(None) };
                let Some(path) = crate::chart_place::chart_elem(e, h, o, k.member).and_then(|id| e.path(id)) else { return Ok(None) };
                // What holds its frame: the anchor, or its group.
                let framed = |x: Option<&Elem>| x.is_some_and(|x| x.is("graphicFrame") || x.is("AlternateContent") && ooxml::math_run::in_pair(x).is_none());
                let Some(up) = (0..path.len()).find(|n| framed(e.at_path(&path[..=*n]))) else { return Ok(None) };
                let Some(old_frame) = e.at_path(&path[..=up]) else { return Ok(None) };
                // Its name and what it says stay.
                let (mut called, mut descr, mut was) = (format!("{} {}", ooxml::word("Gráfico"), id.saturating_add(1)), String::new(), None);
                let mut place = None;
                old_frame.walk(&mut |x| {
                    if x.is("cNvPr") && x.attr("id").is_some_and(|v| v != "0") {
                        id = x.attr("id").and_then(|v| v.parse().ok()).unwrap_or(id);
                        called = x.attr("name").map(|n| n.to_string()).unwrap_or_default();
                        descr = x.attr("descr").map(|d| format!(" descr=\"{}\"", ooxml::tree::escape(&d))).unwrap_or_default();
                    } else if x.is("chart") && was.is_none() {
                        was = x.attr("r:id").or_else(|| x.attr("id")).map(|r| r.to_string());
                    } else if x.is("xfrm") && place.is_none() && k.member.is_some() {
                        place = Some(x.clone());
                    }
                });
                let named = format!("<xdr:cNvPr id=\"{id}\" name=\"{}\"{descr}/>", ooxml::tree::escape(&called));
                let mut x = a.from_text(&format!("<xdr:x xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\">{}</xdr:x>", frame(&new, &named, &rel, (c[2], c[3]))));
                // In a group, it is where its frame said.
                if let Some(place) = place {
                    x.walk_mut(&mut |x| if x.is("xfrm") {
                        for (to, from) in x.elems_mut().zip(place.elems()) {
                            from.list().iter().for_each(|(k, v)| to.set_attr(k, v));
                        }
                    });
                }
                let Some(e) = anchor(a, o.n) else { return Ok(None) };
                e.set_attr("xmlns:xdr", &format!("{DML}/spreadsheetDrawing"));
                e.set_attr("xmlns:a", &format!("{DML}/main"));
                let Some(holder) = e.at_path_mut(&path[..up]) else { return Ok(None) };
                holder.children.splice(path[up]..=path[up], x.children);
                Ok(was)
            })
            .map_err(err)?
            .ok_or("este gráfico no se puede cambiar")?;
            // Unless something else shows it, in this drawing or in another one.
            let left = s.users(&old)?;
            let q = &mut s.package;
            if left.is_empty() {
                crate::structure::remove_whole(q, &drawing, &old).map_err(err)?;
            } else if !left.contains(&(drawing.to_lowercase(), was.clone())) {
                crate::chart_names::unlink(q, &drawing, &was)?;
            }
            Arc::make_mut(&mut l.sheets[i]).put_chart(k, new.into());
            Ok(())
        })
    }
    /// The part of the chart that is object `k`, to copy it.
    pub fn chart_source(&mut self, l: &Workbook, i: usize, k: usize) -> Option<(String, Vec<u8>)> {
        let part = self.chart_part(l, i, k).ok()?;
        self.package.refresh();
        self.chart_bytes(l, part)
    }
    pub(crate) fn chart_bytes(&mut self, l: &Workbook, part: String) -> Option<(String, Vec<u8>)> {
        let b = self.package.part(&part).ok()?;
        let b = l.chart_cells(&b).0.into_owned();
        Some((part, b))
    }
    /// The parts of several charts of a sheet, by their number.
    pub(crate) fn chart_sources(&mut self, l: &Workbook, i: usize, v: &[usize]) -> std::collections::HashMap<usize, String> {
        let all: Vec<crate::ChartAt> = v.iter().map(|k| (*k).into()).collect();
        let parts = if v.is_empty() { vec![] } else { self.chart_parts(l, i, &all).unwrap_or_default() };
        v.iter().copied().zip(parts).filter_map(|(k, p)| Some((k, p?))).collect()
    }
    pub(crate) fn takes_charts(&self, l: &Workbook, i: usize) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda gráficos: guárdalo como Excel para crearlos".into());
        }
        if l.sheets[i].forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        Ok(())
    }
    /// A copy of a chart of this workbook, on the cell `at`, that goes on reading the same cells.
    /// `None` if they are not here. `size` is in pixels.
    pub fn copy_of_chart(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), size: (f64, f64), part: &[u8], description: Option<&str>) -> R<Option<usize>> {
        self.takes_charts(l, i)?;
        let Some(xml) = l.chart_that_reads_here(part) else { return Ok(None) };
        self.place_chart(l, i, Range::single(at.0, at.1), corner(at), size, xml, description).map(Some)
    }
    /// A chart that came with its data, on the cell `at`: the data goes to a new sheet at the end,
    /// `name` or something like it. Returns the object and the name of the sheet. One step.
    #[allow(clippy::too_many_arguments)]
    pub fn paste_chart(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), size: (f64, f64), part: &[u8], name: &str, description: Option<&str>) -> R<(usize, String)> {
        self.takes_charts(l, i)?;
        self.whole(l, (i, Range::single(at.0, at.1)), |s, l| {
            s.unrecorded(|s| {
                let (xml, name) = s.chart_with_a_sheet(l, part, name)?;
                let k = s.place_chart(l, i, Range::single(at.0, at.1), corner(at), size, xml, description)?;
                Ok((k, name))
            })
        })
    }
    /// The part of a chart that came with its data, that goes to a new sheet at the end, and how the
    /// sheet is called. It is up to the caller to make one step of it.
    pub(crate) fn chart_with_a_sheet(&mut self, l: &mut Workbook, part: &[u8], name: &str) -> R<(Vec<u8>, String)> {
        use ooxml::chart::{carry, data};
        let bad = || "el gráfico copiado no se entiende".to_string();
        if part.len() > carry::MAX_XML {
            return Err(bad());
        }
        let g = ooxml::chart::read(&Node::read_chart(part).map_err(|_| bad())?, &l.styles.theme);
        let t = data::table(&g);
        let cells: Vec<(u32, u32, Option<Content2>, Option<u16>)> = t
            .rows
            .iter()
            .enumerate()
            .flat_map(|(f, r)| {
                r.iter().enumerate().filter_map(move |(c, v)| {
                    // As it is: a text that starts with `=` is not a formula.
                    let v = match v {
                        data::Value::Blank => return None,
                        data::Value::Number(n) => crate::eval::Value::Num(*n),
                        data::Value::Text(t) => crate::eval::Value::Txt(t.chars().filter(|c| !c.is_control()).take(32_767).collect()),
                    };
                    Some((f as u32, c as u32, Some(Content2::from_value(v)), None))
                })
            })
            .collect();
        if g.series().next().is_none() || cells.is_empty() {
            return Err(bad());
        }
        let last = l.sheets.len() - 1;
        let free = self.free_name_of(l, (1..1000).map(|k| if k == 1 { name.to_string() } else { format!("{name} {k}") }));
        let n = self.add_named_sheet(l, last, free)?;
        let whole = Range { f0: 0, c0: 0, f1: t.rows.len() as u32 - 1, c1: t.columns.len() as u32 - 1 };
        self.change(l, n, cells, whole)?;
        let name = l.sheets[n].name.clone();
        Ok((carry::with_data(Some(part), &g, &t, &name, &l.styles.theme), name))
    }
    /// Puts a picture with its top-left corner on cell (`f`, `c`), at most 480 pixels wide or
    /// 360 tall. `ext` is `png`, `jpeg`, `gif` or `bmp`; `w` and `al` its size in pixels.
    pub fn insert_image(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), b: Vec<u8>, ext: &str, size: (u32, u32)) -> R<usize> {
        self.insert_picture(l, i, (f, c), b, None, ext, size)
    }
    /// The same, with the SVG it was made from.
    #[allow(clippy::too_many_arguments)]
    pub fn insert_picture(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), b: Vec<u8>, svg: Option<Vec<u8>>, ext: &str, (w, al): (u32, u32)) -> R<usize> {
        if self.is_csv() {
            return Err("Un CSV no guarda imágenes: guárdalo como Excel".into());
        }
        if l.sheets[i].forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let kind = picture_type(ext)?;
        if w == 0 || al == 0 {
            return Err("La imagen está vacía".into());
        }
        let k = (480. / w as f64).min(360. / al as f64).min(1.);
        let size = ((w as f64 * k).max(1.), (al as f64 * k).max(1.));
        let p = Point { col: c.min(MAX_COLS - 1), dx: 0., row: f.min(MAX_ROWS - 1), dy: 0. };
        self.whole(l, (i, Range::single(f, c)), |s, l| {
            s.package.refresh();
            let drawing = s.drawing_part(i)?;
            let (rel, svg, data) = s.picture_parts(&drawing, b, svg, ext, kind)?;
            let n = edit(&mut s.package, &drawing, |a| {
                let mut id = 1;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let (cx, cy) = ((size.0 * EMU) as i64, (size.1 * EMU) as i64);
                let called = ooxml::word("Imagen");
                let e = a.from_text(&format!(
                    "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"{cx}\" cy=\"{cy}\"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" name=\"{called} {id}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{rel}\">{svg}</a:blip><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>",
                    p.col, p.row
                ));
                a.root.children.push(ooxml::tree::Child::E(e));
                Ok(a.root.elems().count() - 1)
            })
            .map_err(err)?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.objects.push(Object { anchor: Anchor::OneCell(p, size.0, size.1), content: Content::Image(crate::Picture::new(data)), n, art: false, hidden: false });
            Ok(h.objects.len() - 1)
        })
    }
    /// The picture that is object `k`.
    pub fn picture(l: &Workbook, i: usize, k: usize) -> Option<&crate::Picture> {
        match &l.sheets.get(i)?.objects.get(k)?.content {
            Content::Image(p) => Some(p),
            _ => None,
        }
    }
    /// Leaves a picture as `new` says, except for its bytes. What is still seen of it stays where
    /// it was.
    pub fn set_picture(&mut self, l: &mut Workbook, i: usize, k: usize, new: &crate::Picture) -> R<()> {
        let old = Self::picture(l, i, k).ok_or("eso no es una imagen")?.clone();
        // The file may hide more than what can be asked for here.
        let c = if new.crop == old.crop { old.crop } else { new.crop.map(|v| if v.is_finite() { v.clamp(0., 0.9) } else { 0. }) };
        if c != old.crop && (c[0] + c[2] > 0.95 || c[1] + c[3] > 0.95) {
            return Err("no puede quedar sin nada que ver".into());
        }
        let (look, descr) = (new.look.tidy(), new.description.chars().filter(|c| !c.is_control()).take(4_000).collect::<String>());
        let around = |p: &crate::Picture| p.frame.as_ref().map(|s| (s.fill, s.border, s.width));
        if (c, look, &descr, around(new)) == (old.crop, old.look, &old.description, around(&old)) {
            return Ok(());
        }
        let a = old.crop.map(f64::from);
        let r = c.map(f64::from);
        let [x, y, w, h] = bbox(&l.sheets[i], &l.sheets[i].objects[k].anchor);
        let (fw, fh) = (w / (1. - a[0] - a[2]).max(0.05), h / (1. - a[1] - a[3]).max(0.05));
        let (nw, nh) = (fw * (1. - r[0] - r[2]), fh * (1. - r[1] - r[3]));
        // How far its centre goes, seen as the picture is turned.
        let (dx, dy) = ((r[0] - a[0]) * fw + (nw - w) / 2., (r[1] - a[1]) * fh + (nh - h) / 2.);
        let (dx, dy) = (if old.flip.0 { -dx } else { dx }, if old.flip.1 { -dy } else { dy });
        let (sin, cos) = f64::from(old.turn).to_radians().sin_cos();
        let to = [x + w / 2. + dx * cos - dy * sin - nw / 2., y + h / 2. + dx * sin + dy * cos - nh / 2., nw, nh];
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                s.touch_object(l, i, k, |t, n, h| {
                    let mut root = std::mem::replace(&mut t.root, Elem::new(0, ""));
                    let done = root.elems_mut().nth(n).and_then(|e| e.child_mut("pic")).and_then(|p| {
                        let f = p.child_mut("blipFill")?;
                        if c != old.crop {
                            ooxml::picture::put_crop(t, f, c);
                        }
                        look.put(t, f.child_mut("blip")?);
                        if around(new) != around(&old) {
                            crate::shapes::Shape::put_frame(t, p.child_mut("spPr")?, [old.frame.as_deref(), new.frame.as_deref()]);
                        }
                        if descr != old.description {
                            let e = p.child_mut("nvPicPr")?.child_mut("cNvPr")?;
                            if descr.is_empty() { e.remove_attr("descr") } else { e.set_attr("descr", &descr) }
                        }
                        Some(())
                    });
                    t.root = root;
                    done?;
                    h.objects[k].content = Content::Image(crate::Picture { crop: c, look, description: descr, frame: new.frame.clone(), ..old.clone() });
                    Some(())
                })?;
                if c != old.crop { s.move_object(l, i, k, to) } else { Ok(()) }
            })
        })
    }
    /// Another picture in the place of one: as wide as it was, with its own proportion.
    #[allow(clippy::too_many_arguments)]
    pub fn replace_picture(&mut self, l: &mut Workbook, i: usize, k: usize, b: Vec<u8>, svg: Option<Vec<u8>>, ext: &str, size: (u32, u32)) -> R<()> {
        self.swap_picture(l, i, k, (b, svg, ext), Some(size))
    }
    /// The same picture with other colours: its box and its crop stay.
    pub fn repaint_picture(&mut self, l: &mut Workbook, i: usize, k: usize, b: Vec<u8>, ext: &str) -> R<()> {
        self.swap_picture(l, i, k, (b, None, ext), None)
    }
    fn swap_picture(&mut self, l: &mut Workbook, i: usize, k: usize, (b, svg, ext): (Vec<u8>, Option<Vec<u8>>, &str), size: Option<(u32, u32)>) -> R<()> {
        let old = Self::picture(l, i, k).ok_or("eso no es una imagen")?.clone();
        let kind = picture_type(ext)?;
        if size.is_some_and(|(w, h)| w == 0 || h == 0) {
            return Err("La imagen está vacía".into());
        }
        if l.sheets[i].forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let [x, y, bw, _] = bbox(&l.sheets[i], &l.sheets[i].objects[k].anchor);
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                let drawing = s.drawing(i).ok_or("no se encuentra el dibujo")?;
                let (rel, svg, data) = s.picture_parts(&drawing, b, svg, ext, kind)?;
                s.touch_object(l, i, k, |t, n, h| {
                    let new = (!svg.is_empty()).then(|| t.from_text(&svg.replacen("<a:extLst", &format!("<a:extLst xmlns:a=\"{DML}/main\""), 1)));
                    let f = t.root.elems_mut().nth(n)?.child_mut("pic")?.child_mut("blipFill")?;
                    // The crop was that of the old one, and so were the other forms of it.
                    if size.is_some() {
                        f.remove("srcRect");
                    }
                    let b = f.child_mut("blip")?;
                    let name = b.attributes().into_iter().map(|a| a.0).find(|a| a.ends_with(":embed")).unwrap_or_else(|| "r:embed".into());
                    b.attributes().iter().filter(|a| a.0.ends_with(":link")).for_each(|a| b.remove_attr(&a.0));
                    b.set_attr(&name, &rel);
                    b.remove("extLst");
                    b.children.extend(new.map(ooxml::tree::Child::E));
                    h.objects[k].content = Content::Image(crate::Picture { data: data.clone(), crop: if size.is_some() { [0.; 4] } else { old.crop }, outside: None, ..old });
                    Some(())
                })?;
                match size {
                    Some((w, h)) => s.move_object(l, i, k, [x, y, bw, bw * h as f64 / w as f64]),
                    None => Ok(()),
                }
            })
        })
    }
    /// Puts a picture in the file: its relationship from the drawing, and what goes in its `a:blip`
    /// for the SVG it was made from.
    fn picture_parts(&mut self, drawing: &str, data: Vec<u8>, svg: Option<Vec<u8>>, ext: &str, kind: &str) -> R<(String, String, Arc<Vec<u8>>)> {
        self.package.refresh();
        let q = &mut self.package;
        let free = |q: &ooxml::Package, n: &str, e: &str| (1..).map(|k| format!("xl/{n}{k}.{e}")).find(|p| !q.exists(p)).unwrap_or_default();
        let part = free(q, "media/image", if ext == "jpg" { "jpeg" } else { ext });
        let rel = add_part(q, drawing, &part, data, "image", kind).map_err(err)?;
        let svg = match svg {
            Some(b) => {
                let part = free(q, "media/image", "svg");
                ooxml::parts::add_svg(q, drawing, &part, b).map_err(err)?
            }
            None => String::new(),
        };
        // The one the file keeps, not another copy.
        let data = q.shared(&part).map_err(err)?;
        Ok((rel, svg, data))
    }
    pub(crate) fn touch_object(&mut self, l: &mut Workbook, i: usize, k: usize, f: impl FnOnce(&mut Tree, usize, &mut Sheet) -> Option<()>) -> R<()> {
        if l.sheets[i].forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        self.settle_cameras(l);
        let n = l.sheets[i].objects.get(k).ok_or("ese objeto ya no está")?.n;
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            s.drawn += 1;
            let h = Arc::make_mut(&mut l.sheets[i]);
            let done = edit(&mut s.package, &d, |a| {
                let lines = crate::joints::joints(a, h);
                let r = f(a, n, h);
                if r.is_some() {
                    lines.follow(a, h);
                }
                Ok(r)
            })
            .map_err(err)?;
            done.ok_or_else(|| "este objeto no se puede cambiar".to_string())
        })
    }
    pub fn remove_object(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        if l.slicer(i, k).is_some() {
            return self.whole(l, (i, Range::single(0, 0)), |s, l| s.remove_slicer(l, i, k));
        }
        self.remove_anchor(l, i, k)
    }
    /// Only what is in the drawing.
    pub(crate) fn remove_anchor(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
        self.touch_object(l, i, k, |a, n, h| {
            let id = anchor(a, n)?.id;
            a.root.children.retain(|x| !matches!(x, ooxml::tree::Child::E(e) if e.id == id));
            h.objects.remove(k);
            h.objects.iter_mut().filter(|o| o.n > n).for_each(|o| o.n -= 1);
            Some(())
        })
    }
    /// Puts it in another position and size, in sheet pixels.
    pub fn move_object(&mut self, l: &mut Workbook, i: usize, k: usize, c: [f64; 4]) -> R<()> {
        self.place_items(l, i, &[(crate::objects_many::Item::Object(k), c)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::Kind as T;
    use ooxml::Package;

    #[test]
    fn what_ends_where_a_cell_begins_does_not_reach_it() {
        let h = Sheet::default();
        let at = |col, dx, row, dy| Point { col, dx, row, dy };
        for (to, reach) in [(at(5, 0., 3, 0.), (3, 5)), (at(5, 0.05, 3, 0.), (3, 5)), (at(5, 9., 3, 4.), (4, 6)), (at(1, 0., 1, 0.), (2, 2))] {
            assert_eq!(end(&h, &Anchor::TwoCell(at(1, 0., 1, 0.), to)), reach);
        }
    }

    #[test]
    fn create_move_and_remove() {
        let mut q = crate::blank::template("Año 'x");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let t = [["Mes", "Luz", "Agua"], ["ene", "3", "1"], ["feb", "5", "2"], ["mar", "4", "x<&"]];
        e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let r = Range { f0: 0, c0: 0, f1: 3, c1: 2 };
        let open = |b: Vec<u8>| Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        for kind in 0..6 {
            assert_eq!(e.insert_chart(&mut l, 0, r, kind).unwrap(), kind);
        }
        let m = open(e.bytes(&l).unwrap());
        let charts = |l: &Workbook| l.sheets[0].objects.iter().map(|o| match &o.content { Content::Chart(g) => (**g).clone(), x => panic!("{x:?}") }).collect::<Vec<_>>();
        for (a, b) in charts(&l).iter().zip(charts(&m)) {
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
            assert_eq!(format!("{:?}", l.refreshed_chart(a, 0).groups[0].series[0].values), "[Some(3.0), Some(5.0), Some(4.0)]");
        }
        let g = charts(&m);
        assert_eq!(g.len(), 6);
        assert_eq!((g[0].groups[0].kind, g[0].groups[0].series.len(), g[0].groups[0].series[1].name.as_str()), (T::Bars { horizontal: false }, 2, "Agua"));
        assert_eq!(g[0].groups[0].series[0].categories, ["ene", "feb", "mar"]);
        assert_eq!((g[4].groups[0].series.len(), g[4].title.as_deref()), (1, Some("Luz")));
        // None covers another.
        let c: Vec<_> = l.sheets[0].objects.iter().map(|o| bbox(&l.sheets[0], &o.anchor)).collect();
        assert!((1..6).all(|i| c[i][1] >= c[i - 1][1] + c[i - 1][3]));
        e.move_object(&mut l, 0, 1, [300., 500., 200., 100.]).unwrap();
        e.remove_object(&mut l, 0, 0).unwrap();
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        let m = open(e.bytes(&l).unwrap());
        assert_eq!(m.sheets[0].objects.len(), 5);
        let v = bbox(&m.sheets[0], &m.sheets[0].objects[0].anchor);
        assert!((v[0] - 300.).abs() < 1. && (v[1] - 520.).abs() < 1. && v[2] == 200., "{v:?}");
        assert_eq!(charts(&m)[0].groups[0].series[0].refs[2].as_deref(), Some("'Año ''x'!$B$3:$B$5"));
        while e.can().0 {
            e.undo(&mut l, false);
        }
        assert!(open(e.bytes(&l).unwrap()).sheets[0].objects.is_empty());
        assert!(e.insert_chart(&mut l, 0, Range::single(9, 9), 0).is_err());
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn image_in_one_cell() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let png = b"\x89PNG\r\n\x1a\nfalso".to_vec();
        assert!(e.insert_image(&mut l, 0, (2, 1), png.clone(), "tiff", (10, 10)).is_err());
        e.insert_image(&mut l, 0, (2, 1), png.clone(), "png", (960, 100)).unwrap();
        e.insert_image(&mut l, 0, (8, 0), png.clone(), "png", (20, 20)).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let o = &m.sheets[0].objects;
        assert_eq!(o.len(), 2);
        assert!(matches!(&o[0].content, Content::Image(b) if **b == png));
        // Wide pictures are made smaller, keeping their shape.
        assert!(matches!(o[0].anchor, Anchor::OneCell(p, w, h) if p.col == 1 && p.row == 2 && (w - 480.).abs() < 1. && (h - 50.).abs() < 1.), "{:?}", o[0].anchor);
        assert!(q.exists("xl/media/image1.png") && q.exists("xl/media/image2.png"));
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].objects.len(), 1);
    }

    /// LibreOffice has wider columns than others for the same file: a picture that moves whole with
    /// its cells goes on saying where it ends, and is as big as it was in each program.
    #[test]
    fn a_picture_that_moves_whole_still_says_where_it_ends() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.insert_image(&mut l, 0, (2, 1), b"\x89PNG\r\n\x1a\nfalso".to_vec(), "png", (320, 100)).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let d = "xl/drawings/drawing1.xml";
        let x = String::from_utf8(q.part(d).unwrap()).unwrap();
        let from = x.find("<xdr:ext ").unwrap();
        let end = from + x[from..].find("/>").unwrap() + 2;
        let to = "<xdr:to><xdr:col>6</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>7</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>";
        q.set(d, format!("{}{to}{}", &x[..from], &x[end..]).replace("<xdr:oneCellAnchor", "<xdr:twoCellAnchor editAs=\"oneCell\"").replace("</xdr:oneCellAnchor>", "</xdr:twoCellAnchor>").into_bytes());
        let b = q.write().unwrap();
        let after = |axis, en, n| {
            let q = || ooxml::Package::from_bytes(b.clone()).unwrap();
            let mut l = Workbook::from_package(&mut q(), &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q()).unwrap();
            let size = |l: &Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor)[2..].to_vec();
            let was = size(&l);
            e.insert(&mut l, 0, axis, en, n).unwrap();
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            assert_eq!(size(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()), was);
            let x = String::from_utf8(q.part(d).unwrap()).unwrap();
            let end = x.find("<xdr:to>").map(|i| x[i..].split("</xdr:to>").next().unwrap().to_string())?;
            let n = |k: &str| end.split(&format!("<xdr:{k}>")).nth(1).unwrap().split('<').next().unwrap().parse::<u32>().unwrap();
            Some((n("row"), n("col")))
        };
        use crate::edit::Axis2::*;
        assert_eq!([after(Rows, 0, 3), after(Rows, 0, -1), after(Rows, 2, 1), after(Rows, 20, 1), after(Columns, 0, 2)], [(10, 6), (6, 6), (8, 6), (7, 6), (7, 8)].map(Some));
        // Through the middle it would grow or shrink: there it says its size.
        assert_eq!([after(Rows, 4, 3), after(Columns, 3, -1)], [None, None]);
    }

    fn saved(e: &mut Editor, l: &Workbook) -> (ooxml::Package, Workbook) {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (q, m)
    }
    /// A picture turned here, or turned over in the file: it stays where it was, and cropped too.
    #[test]
    fn a_turned_picture() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.insert_image(&mut l, 0, (10, 3), b"\x89PNG\r\n\x1a\nfalso".to_vec(), "png", (200, 100)).unwrap();
        let at = |l: &Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor).map(|v| v.round());
        let (was, hold) = (at(&l), l.sheets[0].objects[0].anchor.hold());
        for turn in [30., 90., 200., 300., 0.] {
            e.turn_shape(&mut l, 0, 0, turn).unwrap();
            for l in [saved(&mut e, &l).1, l.clone()] {
                assert_eq!((at(&l), l.sheets[0].objects[0].anchor.hold()), (was, hold), "{turn}");
                assert!((Editor::picture(&l, 0, 0).unwrap().turn - turn).abs() < 0.001);
            }
        }
        // On its side, its left half is what is seen above.
        e.turn_shape(&mut l, 0, 0, 90.).unwrap();
        let p = Editor::picture(&l, 0, 0).unwrap().clone();
        e.set_picture(&mut l, 0, 0, &crate::Picture { crop: [0., 0., 0.5, 0.], ..p }).unwrap();
        let [x, y, w, h] = was;
        let (cx, cy) = (x + w / 2., y + h / 2.);
        assert_eq!(at(&l), [cx - 50., cy - 50. - 50., 100., 100.]);
        assert_eq!(Editor::picture(&l, 0, 0).unwrap().turn, 90.);
        // Turned over, it is the other half.
        let (mut q, _) = saved(&mut e, &l);
        let part = "xl/drawings/drawing1.xml";
        let x = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap().replace(" rot=\"5400000\"", " rot=\"5400000\" flipH=\"1\"").replace("<a:srcRect r=\"50000\"/>", "");
        q.set(part, x.into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let p = Editor::picture(&l, 0, 0).unwrap().clone();
        assert_eq!((p.flip, p.turn, p.crop), ((true, false), 90., [0.; 4]));
        let was = at(&l);
        e.set_picture(&mut l, 0, 0, &crate::Picture { crop: [0., 0., 0.5, 0.], ..p }).unwrap();
        assert_eq!(at(&l), [was[0] + 25., was[1] + 25., 50., 100.]);
        assert_eq!(Editor::picture(&saved(&mut e, &l).1, 0, 0).unwrap().flip, (true, false));
    }
    #[test]
    fn where_it_begins_goes_away() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        // The columns have 64 pixels: from almost the end of the first to almost the beginning of the third.
        e.insert_shape(&mut l, 0, [50., 15., 90., 40.], &crate::shapes::Shape::new("ellipse")).unwrap();
        e.insert_shape(&mut l, 0, [10., 100., 40., 40.], &crate::shapes::Shape::new("ellipse")).unwrap();
        e.hold_items(&mut l, 0, &[0, 1], crate::objects_many::Hold::Cells).unwrap();
        let at = |l: &Workbook| l.sheets[0].objects.iter().map(|o| bbox(&l.sheets[0], &o.anchor).map(|v| v.round() as i32)).collect::<Vec<_>>();
        let was = at(&l);
        assert_eq!(was, [[50, 15, 90, 40], [10, 100, 40, 40]]);
        e.insert(&mut l, 0, crate::edit::Axis2::Columns, 0, -1).unwrap();
        assert_eq!([at(&l), at(&saved(&mut e, &l).1)], [[[0, 15, 76, 40], [10, 100, 40, 40]]; 2]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(at(&l), was);
        // And where it ends.
        e.insert(&mut l, 0, crate::edit::Axis2::Columns, 2, -1).unwrap();
        assert_eq!(at(&l)[0], [50, 15, 78, 40]);
    }
    #[test]
    fn turned_over_the_edge() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        // Wide and tall, in the corner of the sheet: on their side they go out of it.
        e.insert_image(&mut l, 0, (0, 0), b"\x89PNG\r\n\x1a\nfalso".to_vec(), "png", (200, 100)).unwrap();
        e.insert_image(&mut l, 0, (0, 0), b"\x89PNG\r\n\x1a\nfalso".to_vec(), "png", (60, 180)).unwrap();
        e.insert_shape(&mut l, 0, [0., 0., 150., 70.], &crate::shapes::Shape::new("rightArrow")).unwrap();
        let at = |l: &Workbook| l.sheets[0].objects.iter().map(|o| (bbox(&l.sheets[0], &o.anchor).map(|v| v.round()), o.anchor.hold())).collect::<Vec<_>>();
        let was = at(&l);
        for turn in [90., 60., 270., 30.] {
            (0..3).for_each(|k| e.turn_shape(&mut l, 0, k, turn).unwrap());
            assert_eq!([at(&l), at(&saved(&mut e, &l).1)], [was.clone(), was.clone()], "{turn}");
        }
        // Smaller cells make smaller what follows them, and it is not taken for something cut.
        e.turn_shape(&mut l, 0, 2, 90.).unwrap();
        e.height(&mut l, 0, 0, 1, 5.).unwrap();
        assert!(at(&l)[2].0[3] < 60.);
        assert_eq!(at(&saved(&mut e, &l).1)[2], at(&l)[2]);
    }
    #[test]
    fn crop_look_and_replace() {
        use ooxml::picture::{Look, Tone};
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let png = b"\x89PNG\r\n\x1a\nfalso".to_vec();
        e.insert_picture(&mut l, 0, (2, 1), png.clone(), Some(b"<svg/>".to_vec()), "png", (200, 100)).unwrap();
        let at = |l: &Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor).map(|v| v.round());
        let [x, y, w, h] = at(&l);
        assert_eq!((w, h), (200., 100.));
        let mut p = Editor::picture(&l, 0, 0).unwrap().clone();
        // As it is: not a step to undo.
        let before = e.can();
        e.set_picture(&mut l, 0, 0, &p).unwrap();
        assert_eq!(e.can(), before);
        p.crop = [0.25, 0., 0.25, 0.5];
        p.look = Look { bright: 0.2, contrast: -0.1, tone: Tone::Grey, alpha: 0.6, clear: None };
        p.description = "Una <casa> & \"árbol\"".into();
        e.set_picture(&mut l, 0, 0, &p).unwrap();
        // What is seen stays where it was.
        assert_eq!(at(&l), [x + 50., y, 100., 50.]);
        let (_, m) = saved(&mut e, &l);
        let r = Editor::picture(&m, 0, 0).unwrap();
        assert_eq!((r.crop, r.look, &r.description, at(&m)), (p.crop, p.look, &p.description, at(&l)));
        assert!(e.set_picture(&mut l, 0, 0, &crate::Picture { crop: [0.5, 0., 0.5, 0.], ..p.clone() }).is_err());
        // In one step, there and back.
        e.undo(&mut l, false).unwrap();
        assert_eq!((at(&l), Editor::picture(&l, 0, 0).unwrap().crop), ([x, y, w, h], [0.; 4]));
        e.undo(&mut l, true).unwrap();
        e.set_picture(&mut l, 0, 0, &crate::Picture { crop: [0.; 4], ..p.clone() }).unwrap();
        assert_eq!(at(&l), [x, y, w, h]);
        e.undo(&mut l, false).unwrap();
        // Another: as wide, whole, and with the rest as it was.
        let new = b"\xFF\xD8\xFFfalso".to_vec();
        assert!(e.replace_picture(&mut l, 0, 0, new.clone(), None, "tiff", (10, 30)).is_err());
        e.replace_picture(&mut l, 0, 0, new.clone(), None, "jpg", (10, 30)).unwrap();
        assert_eq!(at(&l), [x + 50., y, 100., 300.]);
        let (mut q, m) = saved(&mut e, &l);
        let r = Editor::picture(&m, 0, 0).unwrap();
        assert_eq!((&*r.data, r.crop, r.look, &r.description), (&new, [0.; 4], p.look, &p.description));
        let d = q.names().find(|n| n.starts_with("xl/drawings/drawing")).map(String::from).unwrap();
        assert!(!String::from_utf8_lossy(&q.part(&d).unwrap()).contains("svgBlip"), "the drawing of the old one is not shown again");
        e.undo(&mut l, false).unwrap();
        assert_eq!(*Editor::picture(&l, 0, 0).unwrap().data, png);
        // With an SVG too.
        e.replace_picture(&mut l, 0, 0, png.clone(), Some(b"<svg a=\"\"/>".to_vec()), "png", (30, 30)).unwrap();
        let (mut q, m) = saved(&mut e, &l);
        assert!(Editor::picture(&m, 0, 0).is_some() && String::from_utf8_lossy(&q.part(&d).unwrap()).contains("svgBlip"));
    }
    /// A day of pasting big pictures and deleting them does not keep them all, and what is left can
    /// be undone, with its pictures.
    #[test]
    fn deleted_pictures_are_let_go() {
        const BIG: usize = 10 << 20;
        let mut q = crate::blank::template("A");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let picture = |k: usize| {
            let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
            b.resize(BIG, k as u8);
            b
        };
        let media = |e: &Editor| e.package.changes.iter().filter(|(k, c)| k.contains("/media/") && c.1.is_some()).count();
        e.insert_picture(&mut l, 0, (0, 0), picture(200), None, "png", (20, 10)).unwrap();
        for k in 0..60 {
            let n = e.insert_picture(&mut l, 0, (1, 1), picture(k), None, "png", (20, 10)).unwrap();
            e.remove_object(&mut l, 0, n).unwrap();
        }
        assert!(media(&e) <= 5, "{}", media(&e));
        let mut kept: std::collections::HashMap<_, usize> = Default::default();
        e.done.iter().filter_map(|p| crate::edit::last_whole(&p.what)).for_each(|s| kept.extend(s.parts_kept()));
        assert!(kept.values().sum::<usize>() < 300 << 20 && kept.len() > 10, "{}", kept.len());
        // Every picture that is seen is in the file, wherever it is gone back to.
        let whole = |e: &mut Editor, l: &Workbook| {
            let d = e.drawing(0).unwrap();
            let rels = e.package.relationships(&d);
            let mut ids = vec![];
            ooxml::tree::Tree::read(&e.package.part(&d).unwrap()).unwrap().root.walk(&mut |x| ids.extend(x.attr("embed").filter(|_| x.is("blip"))));
            ids.len() == l.sheets[0].objects.len() && ids.iter().all(|i| rels.get(i).is_some_and(|r| e.package.exists(&r.target)))
        };
        let mut n = 0;
        while e.can().0 && n < 30 {
            e.undo(&mut l, false).unwrap();
            assert!(whole(&mut e, &l), "after undoing {n}");
            n += 1;
        }
        while e.can().1 {
            e.undo(&mut l, true).unwrap();
            assert!(whole(&mut e, &l));
        }
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        assert_eq!(q.names().filter(|n| n.contains("/media/")).count(), 1);
        let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert_eq!(types.matches("/media/").count(), 1, "{types}");
    }
}

//! New charts, and moving or removing what floats over the sheet.
use crate::edit::{Editor, R};
use crate::{letters, Anchor, Content, Sheet, Workbook, Object, Point, Range, Kind, MAX_COLS, MAX_ROWS};
use ooxml::tree::{escape, Tree, Elem};
use ooxml::parts::{add_part, edit};
use ooxml::xml::Node;
use std::fmt::Write;
use std::sync::Arc;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const EMU: f64 = 9525.;
/// Size of a new chart, in pixels.
const SIZE: (f64, f64) = (480., 290.);

pub const CHARTS: [&str; 6] = ["Columnas", "Barras", "Líneas", "Áreas", "Circular", "Dispersión"];

fn err(e: ooxml::Error) -> String {
    e.to_string()
}
fn text(h: &Sheet, f: u32, c: u32) -> bool {
    h.cell(f, c).is_some_and(|x| matches!(x.kind, Kind::SharedStr | Kind::Inline))
}
/// The point of the sheet at those pixels.
pub(crate) fn point(h: &Sheet, x: f64, y: f64) -> Point {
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
    }
}

/// XML of the chart. Each column is a series; if there are more columns than rows, each row.
pub(crate) fn chart(l: &Workbook, h: &Sheet, r: Range, kind: usize) -> R<String> {
    let dispersion = kind == 5;
    let sideways = r.c1 - r.c0 > r.f1 - r.f0 && !dispersion;
    // Everything in terms of series (s) and points (p).
    let (ns, np) = if sideways { (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1) } else { (r.c1 - r.c0 + 1, r.f1 - r.f0 + 1) };
    let cell = |s: u32, p: u32| if sideways { (r.f0 + s, r.c0 + p) } else { (r.f0 + p, r.c0 + s) };
    let is_text = |s: u32, p: u32| text(h, cell(s, p).0, cell(s, p).1);
    let date = |s: u32, p: u32| {
        let (f, c) = cell(s, p);
        h.cell(f, c).is_some_and(|x| x.kind == Kind::Num && l.styles.format(x.style).is_date())
    };
    let corner = h.cell(r.f0, r.c0).is_none_or(|x| x.kind == Kind::Blank);
    // The first series is the categories if it holds texts, dates or an empty corner.
    let header = (ns > 1 || np > 1) && np > 1 && (0..ns).any(|s| is_text(s, 0)) && (0..ns).all(|s| is_text(s, 0) || s == 0);
    let p0 = header as u32;
    let cat = ns > 1 && (dispersion || header && corner || (p0..np).take(200).any(|p| is_text(0, p) || date(0, p)));
    let s0 = cat as u32;
    if dispersion && ns < 2 {
        return Err("Para un gráfico de dispersión hacen falta dos columnas: X e Y".into());
    }
    let numbers = (s0..ns).any(|s| (p0..np).any(|p| h.cell(cell(s, p).0, cell(s, p).1).is_some_and(|x| l.number(x).is_some())));
    if !numbers {
        return Err("No hay números que dibujar en lo seleccionado".into());
    }
    if ns - s0 > 50 || np > 20_000 {
        return Err("Son demasiados datos para un gráfico".into());
    }
    let sheet = format!("'{}'", h.name.replace('\'', "''"));
    let ref_after = |s: u32, a: u32, b: u32| {
        let ((f0, c0), (f1, c1)) = (cell(s, a), cell(s, b));
        let single = format!("${}${}", letters(c0), f0 + 1);
        escape(&if a == b { format!("{sheet}!{single}") } else { format!("{sheet}!{single}:${}${}", letters(c1), f1 + 1) })
    };
    let strings = |s: u32, a: u32, b: u32| {
        let mut o = format!("<c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val=\"{}\"/>", ref_after(s, a, b), b - a + 1);
        for p in a..=b {
            let (f, c) = cell(s, p);
            let t: String = l.visible(h, f, c).chars().filter(|c| !c.is_control()).collect();
            if !t.is_empty() {
                let _ = write!(o, "<c:pt idx=\"{}\"><c:v>{}</c:v></c:pt>", p - a, escape(&t));
            }
        }
        o + "</c:strCache></c:strRef>"
    };
    let numbers = |s: u32| {
        let mut o = format!("<c:numRef><c:f>{}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", ref_after(s, p0, np - 1), np - p0);
        for p in p0..np {
            let (f, c) = cell(s, p);
            if let Some(v) = h.cell(f, c).and_then(|x| l.number(x)).filter(|v| v.is_finite()) {
                let _ = write!(o, "<c:pt idx=\"{}\"><c:v>{v}</c:v></c:pt>", p - p0);
            }
        }
        o + "</c:numCache></c:numRef>"
    };
    let circular = kind == 4;
    let until = if circular { (s0 + 1).min(ns) } else { ns };
    let mut series = String::new();
    for (i, s) in (s0..until).enumerate() {
        let _ = write!(series, "<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>");
        if header {
            let _ = write!(series, "<c:tx>{}</c:tx>", strings(s, 0, 0));
        }
        // The color is written out: not every program takes it from the theme.
        let color = |i: usize| format!("<a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", l.styles.theme.by_name(&format!("accent{}", i % 6 + 1)).unwrap_or(0x4472C4));
        let c = color(i);
        series += &match kind {
            2 => format!("<c:spPr><a:ln w=\"28575\" cap=\"rnd\">{c}<a:round/></a:ln></c:spPr>"),
            0 | 1 | 3 => format!("<c:spPr>{c}</c:spPr>"),
            _ => String::new(),
        };
        match kind {
            4 => {
                for p in 0..(np - p0).min(200) {
                    let _ = write!(series, "<c:dPt><c:idx val=\"{p}\"/><c:bubble3D val=\"0\"/><c:spPr>{}<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:ln></c:spPr></c:dPt>", color(p as usize));
                }
            }
            2 => series += "<c:marker><c:symbol val=\"none\"/></c:marker>",
            5 => series += "<c:spPr><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr><c:marker><c:symbol val=\"circle\"/><c:size val=\"6\"/><c:spPr>",
            _ => {}
        }
        match kind {
            5 => series += &format!("{c}</c:spPr></c:marker>"),
            0 | 1 => series += "<c:invertIfNegative val=\"0\"/>",
            _ => {}
        }
        if dispersion {
            let _ = write!(series, "<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal>", numbers(0), numbers(s));
        } else {
            if cat {
                let _ = write!(series, "<c:cat>{}</c:cat>", strings(0, p0, np - 1));
            }
            let _ = write!(series, "<c:val>{}</c:val>", numbers(s));
        }
        if matches!(kind, 2 | 5) {
            series += "<c:smooth val=\"0\"/>";
        }
        series += "</c:ser>";
    }
    let axes = "<c:axId val=\"111111\"/><c:axId val=\"222222\"/>";
    let (body, horizontal) = match kind {
        0 | 1 => (format!("<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>{series}<c:gapWidth val=\"80\"/>{axes}</c:barChart>", if kind == 1 { "bar" } else { "col" }), kind == 1),
        2 => (format!("<c:lineChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>{series}<c:marker val=\"1\"/>{axes}</c:lineChart>"), false),
        3 => (format!("<c:areaChart><c:grouping val=\"stacked\"/><c:varyColors val=\"0\"/>{series}{axes}</c:areaChart>"), false),
        4 => (format!("<c:pieChart><c:varyColors val=\"1\"/>{series}<c:firstSliceAng val=\"0\"/></c:pieChart>"), false),
        _ => (format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{series}{axes}</c:scatterChart>"), false),
    };
    let axis = |n: &str, id: u32, other: u32, pos: &str, rest: &str| {
        format!("<c:{n}><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{pos}\"/>{rest}<c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{other}\"/><c:crosses val=\"autoZero\"/>{}</c:{n}>", match (n, kind) { ("valAx", 3 | 5) => "<c:crossBetween val=\"midCat\"/>", ("valAx", _) => "<c:crossBetween val=\"between\"/>", _ => "" })
    };
    let (pa, pb) = if horizontal { ("l", "b") } else { ("b", "l") };
    let grid = "<c:majorGridlines><c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>";
    let axes = match kind {
        4 => String::new(),
        5 => axis("valAx", 111111, 222222, pa, "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>") + &axis("valAx", 222222, 111111, pb, grid),
        _ => axis("catAx", 111111, 222222, pa, "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>") + &axis("valAx", 222222, 111111, pb, grid),
    };
    let legend = if circular || until - s0 > 1 { "<c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend>" } else { "" };
    // With a single named series, the name is the title.
    let title = if header && until - s0 == 1 { "<c:title><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>".to_string() } else { "<c:autoTitleDeleted val=\"1\"/>".into() };
    let title = if header && until - s0 == 1 { title.replace("<c:title>", &format!("<c:title><c:tx>{}</c:tx>", strings(s0, 0, 0))) } else { title };
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"{DML}/chart\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><c:roundedCorners val=\"0\"/><c:chart>{title}<c:plotArea><c:layout/>{body}{axes}</c:plotArea>{legend}<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>"
    ))
}

/// Anchors of the drawing, in the order they are read.
pub(crate) fn anchor(a: &mut Tree, n: usize) -> Option<&mut Elem> {
    a.root.elems_mut().nth(n)
}

impl Editor {
    pub(crate) fn drawing(&mut self, i: usize) -> Option<String> {
        self.package.relationships(&self.parts[i]).values().find(|r| r.kind == "drawing" && !r.external).map(|r| r.target.clone())
    }
    /// Plots the data of the range in a new chart, beside it. Returns its number.
    pub fn insert_chart(&mut self, l: &mut Workbook, i: usize, r: Range, kind: usize) -> R<usize> {
        if self.is_csv() {
            return Err("Un CSV no guarda gráficos: guárdalo como Excel para crearlos".into());
        }
        let h = l.sheets[i].clone();
        if h.protected {
            return Err("La hoja está protegida".into());
        }
        let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
        let xml = chart(l, &h, r, kind)?;
        // To the right of the data, without covering another one.
        let (x, mut y) = (h.width.pos(r.c1 + 1) + 20., h.height.pos(r.f0) + 4.);
        while let Some(c) = h.objects.iter().map(|o| bbox(&h, &o.anchor)).find(|c| c[0] < x + SIZE.0 && c[0] + c[2] > x && c[1] < y + SIZE.1 && c[1] + c[3] > y) {
            y = c[1] + c[3] + 12.;
        }
        let p = point(&h, x, y);
        self.whole(l, (i, r), |s, l| {
            s.package.refresh();
            let q = &mut s.package;
            let free = |q: &ooxml::Package, n: &str| (1..).map(|k| format!("xl/{n}{k}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
            let drawing = match q.relationships(&s.parts[i]).values().find(|r| r.kind == "drawing" && !r.external).map(|r| r.target.clone()) {
                Some(d) => d,
                None => {
                    let d = free(q, "drawings/drawing");
                    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>");
                    let rel = add_part(q, &s.parts[i], &d, b.into_bytes(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").map_err(err)?;
                    s.k[i].drawing = Some(rel);
                    d
                }
            };
            let part = free(q, "charts/chart");
            let rel = add_part(q, &drawing, &part, xml.clone().into_bytes(), "chart", "application/vnd.openxmlformats-officedocument.drawingml.chart+xml").map_err(err)?;
            let n = edit(q, &drawing, |a| {
                let mut id = 1;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let e = a.from_text(&format!(
                    "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=\"Gráfico {id}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{DML}/chart\"><c:chart xmlns:c=\"{DML}/chart\" xmlns:r=\"{REL}\" r:id=\"{rel}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>",
                    p.col,
                    (p.dx * EMU) as i64,
                    p.row,
                    (p.dy * EMU) as i64,
                    (SIZE.0 * EMU) as i64,
                    (SIZE.1 * EMU) as i64
                ));
                a.root.children.push(ooxml::tree::Child::E(e));
                Ok(a.root.elems().count() - 1)
            })
            .map_err(err)?;
            let g = ooxml::chart::read(&Node::read(xml.as_bytes()).map_err(err)?, &l.styles.theme);
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.objects.push(Object { anchor: Anchor::OneCell(p, SIZE.0, SIZE.1), content: Content::Chart(g.into()), n });
            Ok(h.objects.len() - 1)
        })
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
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        let kind = match ext {
            "png" => "image/png",
            "jpeg" | "jpg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => return Err("Esa imagen no es PNG, JPEG, GIF ni BMP".into()),
        };
        if w == 0 || al == 0 {
            return Err("La imagen está vacía".into());
        }
        let k = (480. / w as f64).min(360. / al as f64).min(1.);
        let size = ((w as f64 * k).max(1.), (al as f64 * k).max(1.));
        let p = Point { col: c.min(MAX_COLS - 1), dx: 0., row: f.min(MAX_ROWS - 1), dy: 0. };
        let data = Arc::new(b);
        self.whole(l, (i, Range::single(f, c)), |s, l| {
            s.package.refresh();
            let q = &mut s.package;
            let free = |q: &ooxml::Package, n: &str, e: &str| (1..).map(|k| format!("xl/{n}{k}.{e}")).find(|p| !q.exists(p)).unwrap_or_default();
            let drawing = match q.relationships(&s.parts[i]).values().find(|r| r.kind == "drawing" && !r.external).map(|r| r.target.clone()) {
                Some(d) => d,
                None => {
                    let d = free(q, "drawings/drawing", "xml");
                    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>");
                    let rel = add_part(q, &s.parts[i], &d, b.into_bytes(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").map_err(err)?;
                    s.k[i].drawing = Some(rel);
                    d
                }
            };
            let part = free(q, "media/image", if ext == "jpg" { "jpeg" } else { ext });
            let rel = add_part(q, &drawing, &part, data.to_vec(), "image", kind).map_err(err)?;
            let svg = match svg {
                Some(b) => {
                    let part = free(q, "media/image", "svg");
                    ooxml::parts::add_svg(q, &drawing, &part, b).map_err(err)?
                }
                None => String::new(),
            };
            let n = edit(q, &drawing, |a| {
                let mut id = 1;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let (cx, cy) = ((size.0 * EMU) as i64, (size.1 * EMU) as i64);
                let e = a.from_text(&format!(
                    "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"{cx}\" cy=\"{cy}\"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" name=\"Imagen {id}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{rel}\">{svg}</a:blip><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>",
                    p.col, p.row
                ));
                a.root.children.push(ooxml::tree::Child::E(e));
                Ok(a.root.elems().count() - 1)
            })
            .map_err(err)?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.objects.push(Object { anchor: Anchor::OneCell(p, size.0, size.1), content: Content::Image(data), n });
            Ok(h.objects.len() - 1)
        })
    }
    pub(crate) fn touch_object(&mut self, l: &mut Workbook, i: usize, k: usize, f: impl FnOnce(&mut Tree, usize, &mut Sheet) -> Option<()>) -> R<()> {
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        let n = l.sheets[i].objects.get(k).ok_or("ese objeto ya no está")?.n;
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            let h = Arc::make_mut(&mut l.sheets[i]);
            let done = edit(&mut s.package, &d, |a| Ok(f(a, n, h))).map_err(err)?;
            done.ok_or_else(|| "este objeto no se puede cambiar".to_string())
        })
    }
    pub fn remove_object(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<()> {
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
        self.touch_object(l, i, k, |a, n, h| {
            let (w, al) = (c[2].max(16.), c[3].max(16.));
            let (p, q) = (point(h, c[0], c[1]), point(h, c[0].max(0.) + w, c[1].max(0.) + al));
            let e = anchor(a, n)?;
            let set = |e: &mut Elem, p: &Point| -> Option<()> {
                for (k, v) in [("col", p.col as i64), ("colOff", (p.dx * EMU) as i64), ("row", p.row as i64), ("rowOff", (p.dy * EMU) as i64)] {
                    e.child_mut(k)?.set_text(&v.to_string());
                }
                Some(())
            };
            let measure = |e: &mut Elem| -> Option<()> {
                let x = e.child_mut("ext")?;
                x.set_attr("cx", &((w * EMU) as i64).to_string());
                x.set_attr("cy", &((al * EMU) as i64).to_string());
                Some(())
            };
            let o = h.objects.get_mut(k)?;
            match e.local() {
                "twoCellAnchor" => {
                    set(e.child_mut("from")?, &p)?;
                    set(e.child_mut("to")?, &q)?;
                    o.anchor = Anchor::TwoCell(p, q);
                }
                "oneCellAnchor" => {
                    set(e.child_mut("from")?, &p)?;
                    measure(e)?;
                    o.anchor = Anchor::OneCell(p, w, al);
                }
                "absoluteAnchor" => {
                    let x = e.child_mut("pos")?;
                    x.set_attr("x", &((c[0].max(0.) * EMU) as i64).to_string());
                    x.set_attr("y", &((c[1].max(0.) * EMU) as i64).to_string());
                    measure(e)?;
                    o.anchor = Anchor::OneCell(p, w, al);
                }
                _ => return None,
            }
            Some(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::Kind as T;
    use ooxml::Package;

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
}

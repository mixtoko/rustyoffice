//! Pictures, shapes and charts of a sheet: the OfficeArt drawing, which comes in pieces between
//! the OBJ records, each of which belongs to the shape before it.
use super::chart::Chart;
use super::{Sheet, Workbook};
use crate::doc::image;
use crate::ppt::{child, children, geometry};
use crate::reading::{i32_, u16_, u32_, utf16};
use crate::write::xml_escape;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Objects of a workbook, depth of the groups, and bytes of all the pictures.
const MAX_OBJECTS: usize = 20_000;
const MAX_DEPTH: usize = 30;
const MAX_PICTURES: usize = 256 << 20;

/// An OBJ record and what follows it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Obj {
    pub kind: u16,
    pub text: String,
    pub chart: Option<Box<Chart>>,
    /// In Excel 95 the place is in the record itself, and the picture comes after it.
    pub anchor: Option<[u16; 8]>,
    pub picture: Option<Vec<u8>>,
}

/// Everything drawn on a sheet.
#[derive(Debug, Clone, Default)]
pub(crate) struct Drawing {
    pub art: Vec<u8>,
    pub objects: Vec<Obj>,
}
impl Drawing {
    pub fn add(&mut self, d: &[u8], biff8: bool) {
        if self.objects.len() < MAX_OBJECTS {
            let anchor = (!biff8 && d.len() >= 26).then(|| std::array::from_fn(|k| u16_(d, 10 + 2 * k)));
            self.objects.push(Obj { kind: u16_(d, 4), anchor, ..Default::default() });
        }
    }
    /// A chart without an object, that of a chart sheet, fills a page.
    pub fn whole(chart: Chart) -> Drawing {
        let o = Obj { kind: 5, chart: Some(Box::new(chart)), anchor: Some([0, 0, 0, 0, 12, 0, 32, 0]), ..Default::default() };
        Drawing { art: vec![], objects: vec![o] }
    }
}

/// Pictures of the workbook: what the drawings name, and the parts already written.
pub(crate) struct Media<'a> {
    store: Vec<&'a [u8]>,
    /// Part name of each picture, or that it cannot be read.
    done: HashMap<usize, Option<String>>,
    pub parts: Vec<(String, Vec<u8>)>,
    pub warnings: Vec<&'static str>,
    pub charts: Vec<(String, String)>,
    size: usize,
}
impl<'a> Media<'a> {
    /// `group` is the OfficeArt of the whole workbook (MSODRAWINGGROUP).
    pub fn new(group: &'a [u8]) -> Media<'a> {
        let store = child(group, 0xF000).and_then(|g| child(g, 0xF001)).map(|s| children(s).filter(|c| c.1 == 0xF007).map(|c| c.2).collect()).unwrap_or_default();
        Media { store, done: HashMap::new(), parts: vec![], warnings: vec![], charts: vec![], size: 0 }
    }
    fn warn(&mut self, w: &'static str) {
        if !self.warnings.contains(&w) {
            self.warnings.push(w);
        }
    }
    fn add(&mut self, b: Vec<u8>, ext: &str) -> Option<String> {
        self.size += b.len();
        if self.size > MAX_PICTURES {
            self.warn("hay demasiadas imágenes: algunas no se ven");
            return None;
        }
        let n = format!("image{}.{ext}", self.parts.len() + 1);
        self.parts.push((n.clone(), b));
        Some(n)
    }
    /// The `n`-th picture, counting from 1.
    fn picture(&mut self, n: u32) -> Option<String> {
        let i = (n as usize).checked_sub(1)?;
        if let Some(d) = self.done.get(&i) {
            return d.clone();
        }
        let r = self.store.get(i).copied().filter(|e| e.len() >= 36).and_then(|e| {
            let blip = e.get(36 + e[33] as usize..)?;
            match image::blip_(blip).or_else(|w| image::metafile(blip).ok_or(w)) {
                Ok((b, ext)) => {
                    if matches!(ext, "emf" | "wmf") {
                        self.warn("las imágenes WMF, EMF y PICT no se ven");
                    }
                    self.add(b, ext)
                }
                Err(w) => {
                    self.warn(w);
                    None
                }
            }
        });
        self.done.insert(i, r.clone());
        r
    }
}

/// Properties of a shape: value, and data of the ones that carry some.
struct Props<'a>(HashMap<u16, (u32, &'a [u8])>);
impl<'a> Props<'a> {
    fn read(x: &'a [u8]) -> Props<'a> {
        let mut m = HashMap::new();
        for (n, _, d) in children(x).filter(|c| matches!(c.1, 0xF00B | 0xF122)) {
            let mut p = 6 * n as usize;
            for k in 0..n as usize {
                let Some(e) = d.get(6 * k..6 * k + 6) else { break };
                let (id, v) = (u16_(e, 0), u32_(e, 2));
                let data = if id & 0x8000 != 0 {
                    let mut size = v as usize;
                    // Some programs do not count the header of an array.
                    let element = match u16_(d, p.saturating_add(4)) {
                        0xFFF0 => 4,
                        e => e as usize,
                    };
                    if matches!(id & 0x3FFF, 0x0145 | 0x0146 | 0x0151..=0x0157) && size > 0 && u16_(d, p) as usize * element == size {
                        size += 6;
                    }
                    let data = d.get(p..p.saturating_add(size)).unwrap_or(&[]);
                    p = p.saturating_add(size);
                    data
                } else {
                    &[]
                };
                m.insert(id & 0x3FFF, (v, data));
            }
        }
        Props(m)
    }
    fn get(&self, id: u16) -> Option<u32> {
        self.0.get(&id).map(|v| v.0)
    }
    fn text(&self, id: u16) -> Option<String> {
        self.0.get(&id).map(|v| utf16(v.1).trim_end_matches('\0').to_string()).filter(|s| !s.is_empty())
    }
    /// A yes or no inside a group of them: `None` if it is not said.
    fn flag(&self, id: u16, bit: u32) -> Option<bool> {
        self.get(id).filter(|v| v >> (16 + bit) & 1 != 0).map(|v| v >> bit & 1 != 0)
    }
    fn color(&self, l: &Workbook, id: u16) -> Option<u32> {
        let v = self.get(id)?;
        if v >> 24 & 0x08 != 0 {
            return l.color(v as u16);
        }
        Some((v & 0xFF) << 16 | (v & 0xFF00) | (v >> 16 & 0xFF))
    }
}

/// Writes the drawing of a sheet and collects its relationships.
struct Writer<'a, 'm, 's> {
    l: &'a Workbook,
    h: &'a Sheet,
    m: &'m mut Media<'s>,
    rels: String,
    nrel: usize,
    id: usize,
    /// Which object comes next.
    next: usize,
}

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// XML of the drawing part and its relationships; `None` if nothing is drawn.
pub(crate) fn drawing(l: &Workbook, h: &Sheet, m: &mut Media) -> Option<(String, String)> {
    let mut w = Writer { l, h, m, rels: String::new(), nrel: 0, id: 1, next: 0 };
    let mut o = String::new();
    if let Some(group) = child(&h.drawing.art, 0xF002).and_then(|d| child(d, 0xF003)) {
        for (k, (_, t, x)) in children(group).enumerate() {
            // The first one is the drawing itself.
            if k == 0 || !matches!(t, 0xF003 | 0xF004) {
                continue;
            }
            let place = if t == 0xF004 { child(x, 0xF010) } else { child(x, 0xF004).and_then(|s| child(s, 0xF010)) };
            let anchor = place.filter(|a| a.len() >= 18).map(|a| std::array::from_fn(|k| u16_(a, 2 + 2 * k)));
            let shape = if t == 0xF004 { w.shape(x, false) } else { w.group(x, false, 0) };
            if let (Some(a), Some(s)) = (anchor, shape) {
                w.place(&mut o, a, &s);
            }
        }
    }
    while let Some(obj) = h.drawing.objects.get(w.next) {
        w.next += 1;
        let Some(a) = obj.anchor else { continue };
        let s = w.chart(obj).or_else(|| {
            let p = w.m.add(obj.picture.clone()?, "bmp")?;
            Some(w.picture(&p, &Props(HashMap::new()), "<a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>", ""))
        });
        if let Some(s) = s {
            w.place(&mut o, a, &s);
        }
    }
    if o.is_empty() {
        return None;
    }
    let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{o}</xdr:wsDr>");
    Some((x, w.rels))
}

impl Writer<'_, '_, '_> {
    fn rel(&mut self, kind: &str, target: &str) -> usize {
        self.nrel += 1;
        let _ = write!(self.rels, "<Relationship Id=\"rId{}\" Type=\"{REL}{kind}\" Target=\"{target}\"/>", self.nrel);
        self.nrel
    }

    /// Between two cells. In BIFF the offsets are parts of the column (1024) and of the row (256).
    fn place(&mut self, o: &mut String, a: [u16; 8], shape: &str) {
        o.push_str("<xdr:twoCellAnchor>");
        for (tag, k) in [("from", 0), ("to", 4)] {
            let (c, dx, f, dy) = (a[k].min(255), a[k + 1].min(1024), a[k + 2], a[k + 3].min(256));
            let width = self.h.columns.iter().find(|x| x.de <= c && c <= x.a).map(|x| if x.hidden { 0. } else { x.width });
            let width = width.or(self.h.default_width).unwrap_or(self.h.base_width.unwrap_or(8) as f64 + 0.71).clamp(0., 256.);
            let height = self.h.rows.get(&f).map(|x| if x.hidden { 0. } else { x.height }).or(self.h.default_height).unwrap_or(12.75).clamp(0., 410.);
            let (x, y) = (width * 7. * 9525. * dx as f64 / 1024., height * 12_700. * dy as f64 / 256.);
            let _ = write!(o, "<xdr:{tag}><xdr:col>{c}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{f}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:{tag}>", x as i64, y as i64);
        }
        o.push_str(shape);
        o.push_str("<xdr:clientData/></xdr:twoCellAnchor>");
    }

    fn named(&mut self, p: &Props, default: &str) -> String {
        self.id += 1;
        let mut o = format!("<xdr:cNvPr id=\"{}\" name=\"", self.id);
        xml_escape(&mut o, &p.text(0x0380).unwrap_or_else(|| format!("{default} {}", self.id - 1)));
        o.push('"');
        if let Some(d) = p.text(0x0381) {
            o.push_str(" descr=\"");
            xml_escape(&mut o, &d);
            o.push('"');
        }
        o.push_str("/>");
        o
    }

    fn chart(&mut self, obj: &Obj) -> Option<String> {
        let c = obj.chart.as_ref()?;
        let n = self.m.charts.len() + 1;
        self.m.charts.push((format!("chart{n}.xml"), c.xml(self.l)));
        let r = self.rel("chart", &format!("../charts/chart{n}.xml"));
        let nv = self.named(&Props(HashMap::new()), "Gráfico");
        Some(format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr>{nv}<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"rId{r}\"/></a:graphicData></a:graphic></xdr:graphicFrame>"))
    }

    fn picture(&mut self, part: &str, p: &Props, xfrm: &str, turn: &str) -> String {
        let r = self.rel("image", &format!("../media/{part}"));
        let nv = self.named(p, "Imagen");
        let mut crop = String::new();
        for (k, id) in [("l", 0x0102), ("t", 0x0100), ("r", 0x0103), ("b", 0x0101)] {
            if let Some(v) = p.get(id).filter(|v| *v != 0) {
                let _ = write!(crop, " {k}=\"{}\"", (v as i32 as f64 / 65_536. * 100_000.).round().clamp(-1e6, 1e5) as i64);
            }
        }
        if !crop.is_empty() {
            crop = format!("<a:srcRect{crop}/>");
        }
        format!("<xdr:pic><xdr:nvPicPr>{nv}<xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"rId{r}\"/>{crop}<a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm{turn}>{xfrm}</a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>")
    }

    /// The box of a shape inside its group.
    fn inside(x: &[u8]) -> Option<[i64; 4]> {
        let a = child(x, 0xF00F).filter(|a| a.len() >= 16)?;
        let v = |i| i32_(a, i) as i64;
        Some([v(0), v(4), (v(8) - v(0)).max(0), (v(12) - v(4)).max(0)])
    }

    fn group(&mut self, x: &[u8], within: bool, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let first = child(x, 0xF004)?;
        if child(first, 0xF011).is_some() {
            self.next += 1;
        }
        let own = child(first, 0xF009).filter(|r| r.len() >= 16)?;
        let v = |i| i32_(own, i) as i64;
        let space = [v(0), v(4), (v(8) - v(0)).max(0), (v(12) - v(4)).max(0)];
        let place = within.then(|| Self::inside(first)).flatten().unwrap_or(space);
        let nv = self.named(&Props::read(first), "Grupo");
        let mut o = format!("<xdr:grpSp><xdr:nvGrpSpPr>{nv}<xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/><a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{}\" cy=\"{}\"/></a:xfrm></xdr:grpSpPr>", place[0], place[1], place[2], place[3], space[0], space[1], space[2], space[3]);
        for (_, t, c) in children(x).filter(|c| matches!(c.1, 0xF003 | 0xF004)).skip(1) {
            let s = if t == 0xF004 { self.shape(c, true) } else { self.group(c, true, depth + 1) };
            o.push_str(&s.unwrap_or_default());
        }
        o.push_str("</xdr:grpSp>");
        Some(o)
    }

    fn shape(&mut self, x: &[u8], within: bool) -> Option<String> {
        let h = self.h;
        let obj = child(x, 0xF011).and_then(|_| {
            self.next += 1;
            h.drawing.objects.get(self.next - 1)
        });
        let (kind, _, sp) = children(x).find(|c| c.1 == 0xF00A)?;
        let flags = u32_(sp, 4);
        // Deleted, or the box of a comment or of a filter.
        if flags & 8 != 0 || obj.is_some_and(|o| matches!(o.kind, 0x19 | 0x14)) {
            return None;
        }
        let p = Props::read(x);
        if let Some(c) = obj.and_then(|o| self.chart(o)) {
            return Some(c);
        }
        let b = within.then(|| Self::inside(x)).flatten().unwrap_or([0; 4]);
        let xfrm = format!("<a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/>", b[0], b[1], b[2], b[3]);
        let mut turn = String::new();
        if let Some(r) = p.get(0x0004).filter(|r| *r != 0) {
            let _ = write!(turn, " rot=\"{}\"", ((r as i32 as f64 / 65_536.).rem_euclid(360.) * 60_000.) as i64);
        }
        for (bit, k) in [(0x40, "flipH"), (0x80, "flipV")] {
            if flags & bit != 0 {
                let _ = write!(turn, " {k}=\"1\"");
            }
        }
        if let Some(part) = p.get(0x0104).and_then(|n| self.m.picture(n)) {
            return Some(self.picture(&part, &p, &xfrm, &turn));
        }
        if kind == 75 {
            return None;
        }
        // Buttons, lists and the rest of the controls.
        if obj.is_some_and(|o| matches!(o.kind, 7 | 0x0B..=0x18)) {
            self.m.warn("los controles no se traducen");
            return None;
        }
        let name = geometry(kind);
        let line = name == "line";
        let free = matches!(kind, 0 | 100 | 4095);
        let geometry = if free { outline(&p) } else { None };
        if free && geometry.is_none() {
            self.m.warn("las formas libres se ven como rectángulos");
        }
        let geometry = geometry.unwrap_or_else(|| format!("<a:prstGeom prst=\"{name}\"><a:avLst/></a:prstGeom>"));
        let nv = self.named(&p, "Forma");
        let mut o = format!("<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr>{nv}<xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm{turn}>{xfrm}</a:xfrm>{geometry}");
        if p.flag(0x01BF, 4).unwrap_or(!line) {
            let _ = write!(o, "<a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", p.color(self.l, 0x0181).unwrap_or(0xFFFFFF));
        } else {
            o.push_str("<a:noFill/>");
        }
        if p.flag(0x01FF, 3).unwrap_or(true) {
            let _ = write!(o, "<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", p.get(0x01CB).unwrap_or(9525).min(20_116_800), p.color(self.l, 0x01C0).unwrap_or(0));
            const DASHES: [&str; 11] = ["solid", "sysDash", "sysDot", "sysDashDot", "sysDashDotDot", "dot", "dash", "lgDash", "dashDot", "lgDashDot", "lgDashDotDot"];
            if let Some(d) = p.get(0x01CE).filter(|d| *d > 0).and_then(|d| DASHES.get(d as usize)) {
                let _ = write!(o, "<a:prstDash val=\"{d}\"/>");
            }
            const HEADS: [&str; 6] = ["none", "triangle", "stealth", "diamond", "oval", "arrow"];
            for (tag, id) in [("headEnd", 0x01D0), ("tailEnd", 0x01D1)] {
                if let Some(e) = p.get(id).filter(|d| *d > 0).and_then(|d| HEADS.get(d as usize)) {
                    let _ = write!(o, "<a:{tag} type=\"{e}\"/>");
                }
            }
            o.push_str("</a:ln>");
        } else {
            o.push_str("<a:ln><a:noFill/></a:ln>");
        }
        o.push_str("</xdr:spPr>");
        if let Some(t) = obj.map(|o| o.text.as_str()).filter(|t| !t.is_empty()) {
            o.push_str("<xdr:txBody><a:bodyPr/><a:lstStyle/>");
            for line in t.split('\n') {
                o.push_str("<a:p><a:r><a:rPr sz=\"1000\"/><a:t>");
                xml_escape(&mut o, line);
                o.push_str("</a:t></a:r></a:p>");
            }
            o.push_str("</xdr:txBody>");
        }
        o.push_str("</xdr:sp>");
        Some(o)
    }
}

/// The outline of a free shape: its points, and how they are joined.
fn outline(p: &Props) -> Option<String> {
    /// Most points of a shape.
    const MAX: usize = 50_000;
    let v = p.0.get(&0x0145)?.1;
    let (n, size) = (u16_(v, 0) as usize, u16_(v, 4));
    let long = size == 8;
    let step = if long { 8 } else { 4 };
    if n == 0 || n > MAX || v.len() < 6 + n * step {
        return None;
    }
    let mut points = (0..n).map(|k| {
        let i = 6 + k * step;
        let at = |i: usize| if long { i32_(v, i) as i64 } else { u16_(v, i) as i16 as i64 };
        (at(i), at(i + step / 2))
    });
    let side = |id: u16, d: i64| p.get(id).map_or(d, |v| v as i32 as i64);
    let (x0, y0) = (side(0x0140, 0), side(0x0141, 0));
    let (w, h) = (side(0x0142, 21_600) - x0, side(0x0143, 21_600) - y0);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut o = format!("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{w}\" h=\"{h}\">");
    let mut point = |o: &mut String| {
        // The numbers above this are not places, but results of formulas.
        let (x, y) = points.next().filter(|q| q.0 > i32::MIN as i64 + 0x1000 && q.1 > i32::MIN as i64 + 0x1000)?;
        let _ = write!(o, "<a:pt x=\"{}\" y=\"{}\"/>", x - x0, y - y0);
        Some(())
    };
    let segments: Vec<u16> = match p.0.get(&0x0146) {
        Some((_, s)) if s.len() > 6 => s[6..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(),
        _ => vec![0x4000, (n - 1).min(0x1FFF) as u16, 0x6000],
    };
    let mut started = false;
    for s in segments {
        let count = (s & 0x1FFF).max(1);
        match s >> 13 {
            0 | 1 if !started => return None,
            0 => {
                for _ in 0..count {
                    o.push_str("<a:lnTo>");
                    point(&mut o)?;
                    o.push_str("</a:lnTo>");
                }
            }
            1 => {
                for _ in 0..count {
                    o.push_str("<a:cubicBezTo>");
                    (0..3).try_for_each(|_| point(&mut o))?;
                    o.push_str("</a:cubicBezTo>");
                }
            }
            2 => {
                started = true;
                o.push_str("<a:moveTo>");
                point(&mut o)?;
                o.push_str("</a:moveTo>");
            }
            3 => o.push_str("<a:close/>"),
            4 => break,
            // Marks for the editor and for a path without line or fill; the arcs are not read.
            _ if matches!(s >> 8 & 0x1F, 0x0A | 0x0B | 0x0C | 0x10..=0x1F) => {}
            _ => return None,
        }
    }
    o.push_str("</a:path></a:pathLst></a:custGeom>");
    started.then_some(o)
}

/// The picture of an IMDATA record of Excel 95: only bitmaps.
pub(crate) fn bitmap(d: &[u8]) -> Option<Vec<u8>> {
    (u16_(d, 0) == 9).then(|| image::bmp(d.get(8..).unwrap_or(&[])))
}

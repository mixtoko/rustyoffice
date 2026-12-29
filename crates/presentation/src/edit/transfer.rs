//! Copied shapes as bytes, to paste them still editable in another window or program instance
//! (RustyDraw to RustyImpress and back): the shapes' XML with its namespaces, and the pictures
//! and media they use carried inside, the documents inside objects, and the charts with their workbooks. What cannot travel
//! (diagrams) is left out with the shapes that use it. The bytes come from another process: limits apply.
use super::*;
use ooxml::chart::{carry, parts};
use ooxml::tree::{escape, Tree};

pub(super) const MAGIC: &[u8] = b"RUSTYOFFICE-SHAPES\x01";
pub(super) const MAX_TOTAL: usize = 64 << 20;
const MAX_RECORDS: usize = 4096;
const MAX_THEME: usize = 4 << 20;
const MAX_CHARTS: usize = 200;
/// Relationships whose target travels with the shapes.
const CARRIED: [&str; 7] = ["image", "media", "video", "audio", TRACK, "package", "oleObject"];
/// The subtitles of a video.
const TRACK: &str = "track";
/// Extensions a carried part may have, with the content type it is saved with: neither comes
/// from the clipboard as it is.
const TYPES: [(&str, &str); 37] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("bmp", "image/bmp"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
    ("emf", "image/x-emf"),
    ("wmf", "image/x-wmf"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("mov", "video/quicktime"),
    ("webm", "video/webm"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("wav", "audio/wav"),
    ("3gp", "video/3gpp"),
    ("avi", "video/x-msvideo"),
    ("wmv", "video/x-ms-wmv"),
    ("asf", "video/x-ms-wmv"),
    ("mkv", "video/x-matroska"),
    ("mpg", "video/mpeg"),
    ("mpeg", "video/mpeg"),
    ("ogv", "video/ogg"),
    ("wma", "audio/x-ms-wma"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/opus"),
    ("aac", "audio/aac"),
    ("flac", "audio/flac"),
    ("aif", "audio/aiff"),
    ("aiff", "audio/aiff"),
    ("mid", "audio/midi"),
    ("midi", "audio/midi"),
    ("vtt", "text/vtt"),
];
/// Shapes that may be pasted (top-level elements of a slide's shape tree).
const SHAPE_ELEMENTS: [&str; 5] = ["sp", "pic", "grpSp", "cxnSp", "graphicFrame"];

pub(super) fn record(o: &mut Vec<u8>, kind: u8, b: &[u8]) {
    o.push(kind);
    o.extend((b.len() as u32).to_le_bytes());
    o.extend_from_slice(b);
}

/// The records of a kind, up to where they stop making sense.
pub(super) fn records(b: &[u8], kind: u8) -> impl Iterator<Item = &[u8]> {
    let mut r = b.strip_prefix(MAGIC).unwrap_or_default();
    let all = std::iter::from_fn(move || {
        let len = u32::from_le_bytes(r.get(1..5)?.try_into().ok()?) as usize;
        let one = (r[0], r.get(5..5usize.checked_add(len)?)?);
        r = &r[5 + len..];
        Some(one)
    });
    all.take(MAX_RECORDS).filter(move |x| x.0 == kind).map(|x| x.1)
}
/// The first record of a kind.
pub(super) fn find(b: &[u8], kind: u8) -> Option<&[u8]> {
    records(b, kind).next()
}

/// A chart as a record: the id of its relationship, its part and its workbook.
pub(super) fn chart_record(o: &mut Vec<u8>, id: &str, xml: &[u8], book: &[u8]) {
    let mut b = id.as_bytes().to_vec();
    b.push(0);
    b.extend((xml.len() as u32).to_le_bytes());
    b.extend_from_slice(xml);
    b.extend_from_slice(book);
    record(o, 6, &b);
}
pub(super) fn read_chart(b: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let n = b.iter().position(|c| *c == 0)?;
    let r = &b[n + 1..];
    let len = u32::from_le_bytes(r.get(..4)?.try_into().ok()?) as usize;
    let xml = r.get(4..4usize.checked_add(len)?)?;
    Some((&b[..n], xml, &r[4 + len..]))
}

/// A chart alone, copied in any of the programs.
pub struct ClippedChart {
    /// What `ooxml::chart::carry` makes of them has to be used, not these.
    pub xml: Vec<u8>,
    pub book: Vec<u8>,
    /// In points.
    pub size: (f32, f32),
    pub description: Option<String>,
}
impl ClippedChart {
    /// As copied shapes, to paste it with them. It goes to the middle of the slide.
    pub fn bytes(&self) -> Vec<u8> {
        let (cx, cy) = (emu(self.size.0), emu(self.size.1));
        let descr = self.description.as_ref().map(|d| format!(" descr=\"{}\"", escape(d))).unwrap_or_default();
        let called = ooxml::word("Gráfico");
        let x = format!(
            "<clip xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"{A}\" xmlns:r=\"{RNS}\" prefixes=\"p a r\" centred=\"1\"><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"2\" name=\"{called}\"{descr}/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></p:xfrm><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">{}</a:graphicData></a:graphic></p:graphicFrame></clip>",
            parts::reference("rId1")
        );
        let mut o = MAGIC.to_vec();
        record(&mut o, 1, x.as_bytes());
        chart_record(&mut o, "rId1", &self.xml, &self.book);
        o
    }
    /// Adds where its workbook is, and its part with the references to it.
    pub fn add_link(b: &mut Vec<u8>, target: &str, xml: &[u8]) {
        record(b, 8, &[target.as_bytes(), b"\0", xml].concat());
    }
    /// If its workbook has no file yet: it could be linked if it did.
    pub fn lacks_file(b: &[u8]) -> bool {
        find(b, 8).is_some_and(|r| r.first() == Some(&0))
    }
    /// The workbook of a chart alone and its part, to link it. Nobody has looked at where it leads.
    pub fn link(b: &[u8]) -> Option<(String, Vec<u8>)> {
        ClippedChart::read(b)?;
        let r = find(b, 8)?;
        let n = r.iter().position(|c| *c == 0)?;
        let target = std::str::from_utf8(&r[..n]).ok().filter(|t| ooxml::chart::link::is_target(t))?;
        Some((target.into(), r[n + 1..].to_vec()))
    }
    /// With the colours and the letters of where it was copied, to be able to keep them.
    pub fn bytes_with(&self, theme: &ooxml::theme::Theme) -> Vec<u8> {
        let mut o = self.bytes();
        let mut own = theme.colors;
        own.iter_mut().zip(theme.unmapped.iter().flatten()).for_each(|(c, was)| *c = *was);
        record(&mut o, 4, ooxml::theme::xml("", &own, &theme.major, &theme.minor).as_bytes());
        o
    }
    /// If it is one that comes from a sheet or a document, with no place of its own in a slide.
    pub fn without_place(b: &[u8]) -> bool {
        let centred = || Tree::read(find(b, 1)?).ok()?.root.attr("centred");
        ClippedChart::read(b).is_some() && centred().is_some()
    }
    /// If that is all there is in some copied shapes.
    pub fn read(b: &[u8]) -> Option<ClippedChart> {
        if b.len() > MAX_TOTAL {
            return None;
        }
        let (id, xml, book) = read_chart(find(b, 6)?)?;
        let t = Tree::read(find(b, 1)?).ok()?;
        let mut all = t.root.elems().filter(|e| !e.is("extLst"));
        let f = all.next().filter(|f| f.is("graphicFrame"))?;
        if all.next().is_some() || f.child("graphic")?.child("graphicData")?.child("chart")?.attr("id")?.as_bytes() != id {
            return None;
        }
        let ext = f.child("xfrm")?.child("ext")?;
        let side = |k: &str| ext.attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| (v / 12700.).clamp(20., 4000.));
        let description = f.child("nvGraphicFramePr").and_then(|n| n.child("cNvPr")).and_then(|c| c.attr("descr")).filter(|d| !d.is_empty() && d.len() < 4096);
        Some(ClippedChart { xml: xml.to_vec(), book: book.to_vec(), size: (side("cx")?, side("cy")?), description })
    }
}
/// Dresses the charts of Office 2016 of a shape that arrived, whose relationship is `id`.
fn dress(t: &mut Tree, f: &mut Elem, id: &str, g: &ooxml::chart::Chart, plain: &str, attr: &str) {
    if f.is("grpSp") {
        f.elems_mut().for_each(|x| dress(t, x, id, g, plain, attr));
    } else if f.child("graphic").and_then(|x| x.child("graphicData")?.child("chart")?.attr(attr)).as_deref() == Some(id) {
        if let Some(mut n) = charts::dressed(t, f, g, id, Some(plain)) {
            // With the prefix that the rest has here.
            n.walk_mut(&mut |e| if e.is("chart") {
                if let Some(v) = e.attr("r:id").filter(|_| attr != "r:id") {
                    e.remove_attr("r:id");
                    e.set_attr(attr, &v);
                }
            });
            *f = n;
        }
    }
}
/// Leaves the frame in the middle of a slide, whole in it. In points.
fn centre(f: &mut Elem, (w, h): (f32, f32)) {
    let own = if f.is("graphicFrame") { Some(f) } else { f.child_mut(if f.is("grpSp") { "grpSpPr" } else { "spPr" }) };
    let Some(x) = own.and_then(|f| f.child_mut("xfrm")) else { return };
    let side = |x: &Elem, k: &str| x.child("ext").and_then(|e| e.attr(k)).and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0. && v.is_finite()).map(|v| v / 12700.);
    let (Some(cx), Some(cy)) = (side(x, "cx"), side(x, "cy")) else { return };
    let k = (w * 0.9 / cx).min(h * 0.9 / cy).min(1.);
    let (cx, cy) = (cx * k, cy * k);
    for (n, a, b) in [("off", ("x", (w - cx) / 2.), ("y", (h - cy) / 2.)), ("ext", ("cx", cx), ("cy", cy))] {
        if let Some(e) = x.child_mut(n) {
            e.set_attr(a.0, &emu(a.1).to_string());
            e.set_attr(b.0, &emu(b.1).to_string());
        }
    }
}

/// The same with all of them, which keep the place they have among them.
fn centre_all(root: &mut Elem, page: (f32, f32)) {
    let mut g = Elem::new(0, "p:grpSp");
    let side = |f: &Elem, n: &str, k: &str| {
        let own = if f.is("graphicFrame") { Some(f) } else { f.child(if f.is("grpSp") { "grpSpPr" } else { "spPr" }) };
        own.and_then(|f| f.child("xfrm")?.child(n)?.attr(k)?.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.)
    };
    let all: Vec<[f32; 4]> = root.elems().map(|f| [side(f, "off", "x"), side(f, "off", "y"), side(f, "ext", "cx"), side(f, "ext", "cy")]).collect();
    let least = |k: usize| all.iter().map(|b| b[k]).fold(f32::MAX, f32::min);
    let most = |k: usize| all.iter().map(|b| b[k] + b[k + 2]).fold(f32::MIN, f32::max);
    let (x, y) = (least(0), least(1));
    let (w, h) = (most(0) - x, most(1) - y);
    // A line has no height.
    let (w, h) = (w.max(1.), h.max(1.));
    // As one that has them inside would be left.
    let mut p = Elem::new(0, "p:grpSpPr");
    let mut f = Elem::new(0, "a:xfrm");
    for (n, a, b) in [("a:off", ("x", 0.), ("y", 0.)), ("a:ext", ("cx", w), ("cy", h))] {
        let mut e = Elem::new(0, n);
        e.set_attr(a.0, &(a.1 as i64).to_string());
        e.set_attr(b.0, &(b.1 as i64).to_string());
        f.children.push(Child::E(e));
    }
    p.children.push(Child::E(f));
    g.children.push(Child::E(p));
    centre(&mut g, page);
    let (tx, ty, tw) = (side(&g, "off", "x"), side(&g, "off", "y"), side(&g, "ext", "cx"));
    let k = tw / w;
    for f in root.elems_mut() {
        let own = if f.is("graphicFrame") { Some(f) } else { f.child_mut(if f.is("grpSp") { "grpSpPr" } else { "spPr" }) };
        let Some(q) = own.and_then(|f| f.child_mut("xfrm")) else { continue };
        for (n, v) in [("off", [("x", x, tx), ("y", y, ty)]), ("ext", [("cx", 0., 0.), ("cy", 0., 0.)])] {
            let Some(e) = q.child_mut(n) else { continue };
            for (a, from, to) in v {
                let was = e.attr(a).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.);
                e.set_attr(a, &(((was - from) * k + to) as i64).to_string());
            }
        }
    }
}

/// Renames element and attribute prefixes inside the tags of some XML.
pub(super) fn rename_prefixes(xml: &str, map: &[(String, String)]) -> String {
    if map.iter().all(|(a, b)| a == b) {
        return xml.to_string();
    }
    let swap = |n: &str| -> String {
        match n.split_once(':') {
            Some((p, l)) => match map.iter().find(|m| m.0 == p) {
                Some((_, q)) => format!("{q}:{l}"),
                None => n.to_string(),
            },
            None => n.to_string(),
        }
    };
    let mut o = String::with_capacity(xml.len());
    let mut r = xml;
    while let Some(i) = r.find('<') {
        o += &r[..i];
        let Some(e) = r[i..].find('>').map(|e| i + e) else { break };
        let tag = &r[i + 1..e];
        if tag.starts_with(['!', '?']) {
            o += &r[i..=e];
        } else {
            o.push('<');
            let (close, t) = tag.strip_prefix('/').map_or(("", tag), |t| ("/", t));
            o += close;
            // Name, then attributes outside their quoted values.
            let mut q = None;
            let mut word = String::new();
            for c in t.chars() {
                match q {
                    Some(x) => {
                        o.push(c);
                        if c == x {
                            q = None;
                        }
                    }
                    None if c == '"' || c == '\'' => {
                        o += &swap(&word);
                        word.clear();
                        o.push(c);
                        q = Some(c);
                    }
                    None if c.is_whitespace() || c == '=' || c == '/' => {
                        o += &swap(&word);
                        word.clear();
                        o.push(c);
                    }
                    None => word.push(c),
                }
            }
            o += &swap(&word);
            o.push('>');
        }
        r = &r[e + 1..];
    }
    o += r;
    o
}

/// Whether it was made by `clip_bytes`.
pub fn is_clip(b: &[u8]) -> bool {
    b.starts_with(MAGIC)
}

impl Editor {
    /// Copied shapes of slide `i` as bytes another window can paste.
    pub fn clip_bytes(&mut self, i: usize, c: &Clip) -> R<Vec<u8>> {
        let root = &self.xml(i)?.0.root;
        let p = root.prefix().to_string();
        let a = root.namespace(A).unwrap_or_else(|| "a".into());
        let r = root.namespace(RNS).unwrap_or_else(|| "r".into());
        let mut x = format!("<clip xmlns:{p}=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:{a}=\"{A}\" xmlns:{r}=\"{RNS}\" prefixes=\"{p} {a} {r}\">");
        let mut shapes = c.shapes.clone();
        shapes.iter_mut().for_each(charts::undressed);
        for s in &shapes {
            s.write(&mut x);
        }
        x += "</clip>";
        let mut o = MAGIC.to_vec();
        record(&mut o, 1, x.as_bytes());
        record(&mut o, 2, c.text.as_bytes());
        self.q.refresh();
        let mut charts = vec![];
        for s in &shapes {
            s.walk(&mut |e| if e.is("chart") { charts.extend(e.attr("id")) });
        }
        for (id, rel) in &c.rels {
            if matches!(rel.kind.as_str(), "chart" | "chartEx") && !rel.external && charts.contains(id) {
                if let Some((xml, book)) = self.copy_chart(i, &rel.target) {
                    chart_record(&mut o, id, &xml, &book);
                }
                if o.len() > MAX_TOTAL {
                    return Err("son demasiados datos para copiar".into());
                }
            }
            let carried = !rel.external && CARRIED.contains(&rel.kind.as_str());
            if !rel.external && !carried {
                continue;
            }
            let data = if carried {
                match self.q.part(&rel.target) {
                    Ok(b) if b.len() <= MAX_TOTAL => b.to_vec(),
                    _ => continue,
                }
            } else {
                vec![]
            };
            let kind = if carried { self.kind_of(&rel.target).unwrap_or_default() } else { String::new() };
            // The picture of an object that only this program sees goes as anybody sees it.
            let (mut target, mut data) = (rel.target.clone(), data);
            if ooxml::stand_in::of(&data).is_some() {
                data = ooxml::stand_in::now(&data).map_or(ooxml::stand_in::NO_PICTURE.to_vec(), |b| b.to_vec());
                target += ".png";
            }
            let head = format!("{id}\0{}\0{target}\0{}\0{kind}\0", rel.kind, rel.external as u8);
            let mut b = head.into_bytes();
            b.extend(data);
            record(&mut o, 3, &b);
            if o.len() > MAX_TOTAL {
                return Err("son demasiados datos para copiar".into());
            }
        }
        // The colours and fonts its shapes name, for whoever has to know them.
        if let Some((theme, map)) = self.theme_and_map(i).filter(|t| t.0.len() <= MAX_THEME) {
            record(&mut o, 4, &theme);
            record(&mut o, 5, map.as_bytes());
        }
        if let Some(l) = self.looks_of(i, &shapes, &a) {
            record(&mut o, 7, l.as_bytes());
        }
        Ok(o)
    }
    /// A chart to take it somewhere else: its part and its workbook, made now if it has none.
    fn copy_chart(&mut self, i: usize, part: &str) -> Option<(Vec<u8>, Vec<u8>)> {
        let xml = self.q.part(part).ok()?;
        if let Some(b) = parts::book_of(&mut self.q, part) {
            return Some((xml, b));
        }
        let theme = self.chart_theme(i, &mut render::Fonts::default()).ok()?;
        let g = parts::chart_of(&mut self.q, part, &theme)?;
        carry::detached(Some(&xml), &g, &theme).ok()
    }
    /// Theme of a slide, and the attributes of the colour map of its master.
    pub(super) fn theme_and_map(&mut self, i: usize) -> Option<(Vec<u8>, String)> {
        // With what was changed in them.
        self.synchronize();
        let layout = self.layout_of(i).and_then(|k| self.layouts.get(k))?.part.clone();
        let master = Self::master_of_layout(&mut self.q, &layout)?;
        let theme = self.q.relationships(&master).into_values().find(|r| r.kind == "theme" && !r.external)?.target;
        let t = Tree::read(&self.q.part(&master).ok()?).ok()?;
        let map: Vec<String> = t.root.child("clrMap")?.list().iter().filter(|(k, _)| !k.contains(':')).map(|(k, v)| format!("{k}={v}")).collect();
        Some((self.q.part(&theme).ok()?, map.join(" ")))
    }
    /// Copied shapes (by `clip_bytes`) as a drawing with nothing else, with the colours and fonts
    /// they had. An error if any of them cannot go.
    pub fn clip_as_drawing(b: &[u8]) -> R<Vec<u8>> {
        let mut q = template::drawing();
        let master = "ppt/slideMasters/slideMaster1.xml";
        if let Some(theme) = find(b, 4) {
            let to = q.relationships(master).into_values().find(|r| r.kind == "theme").map(|r| r.target).ok_or("plantilla propia")?;
            q.set(&to, theme.to_vec());
        }
        if let Some(map) = find(b, 5) {
            let mut t = Tree::read(&q.part(master).map_err(err)?).map_err(err)?;
            if let Some(m) = t.root.child_mut("clrMap") {
                for (k, v) in String::from_utf8_lossy(map).split(' ').filter_map(|p| p.split_once('=')) {
                    if m.attr(k).is_some() && v.len() < 12 && v.bytes().all(|b| b.is_ascii_alphanumeric()) {
                        m.set_attr(k, v);
                    }
                }
            }
            q.set(master, t.write());
        }
        let mut e = Editor::from_package(q)?;
        let (ids, all) = e.paste_counting(0, b)?;
        if ids.len() < all {
            return Err("las formas copiadas usan algo que no se puede pegar aquí".into());
        }
        e.bytes()
    }

    /// Pastes shapes copied as bytes (by `clip_bytes`, maybe in another window) on slide `i`.
    /// Returns the new shapes.
    pub fn paste_bytes(&mut self, i: usize, b: &[u8]) -> R<Vec<u32>> {
        let (ids, all) = self.paste_counting(i, b)?;
        self.shapes_left |= ids.len() < all;
        Ok(ids)
    }
    /// Whether some shape was left out of those pasted since the last time it was asked.
    pub fn take_shapes_left(&mut self) -> bool {
        std::mem::take(&mut self.shapes_left)
    }
    /// A chart of a workbook, linked to it instead of with its data.
    pub fn paste_linked_chart(&mut self, i: usize, b: &[u8]) -> R<Vec<u32>> {
        let link = ClippedChart::link(b).ok_or("el gráfico copiado no se entiende")?;
        self.paste_records(i, b, Some(link)).map(|r| r.0)
    }
    /// The same, and how many there were.
    pub(super) fn paste_counting(&mut self, i: usize, b: &[u8]) -> R<(Vec<u32>, usize)> {
        self.paste_records(i, b, None)
    }
    fn paste_records(&mut self, i: usize, b: &[u8], linked: Option<(String, Vec<u8>)>) -> R<(Vec<u32>, usize)> {
        let bad = || "no se entienden las formas copiadas".to_string();
        let mut r = b.strip_prefix(MAGIC).ok_or_else(bad)?;
        if b.len() > MAX_TOTAL {
            return Err(bad());
        }
        let (mut xml, mut text, mut rels, mut charts) = (None, String::new(), vec![], vec![]);
        let mut n = 0;
        while !r.is_empty() {
            n += 1;
            if n > MAX_RECORDS || r.len() < 5 {
                return Err(bad());
            }
            let kind = r[0];
            let len = u32::from_le_bytes([r[1], r[2], r[3], r[4]]) as usize;
            let body = r.get(5..5 + len).ok_or_else(bad)?;
            r = &r[5 + len..];
            match kind {
                1 => xml = Some(String::from_utf8_lossy(body).into_owned()),
                2 => text = String::from_utf8_lossy(body).into_owned(),
                3 => {
                    let mut f = body.splitn(6, |c| *c == 0);
                    let mut s = || f.next().map(|x| String::from_utf8_lossy(x).into_owned());
                    let (id, kind, target, external, ctype) = (s().ok_or_else(bad)?, s().ok_or_else(bad)?, s().ok_or_else(bad)?, s().ok_or_else(bad)?, s().ok_or_else(bad)?);
                    let data = f.next().unwrap_or_default().to_vec();
                    rels.push((id, kind, target, external == "1", ctype, data));
                }
                6 => charts.extend(read_chart(body).map(|c| (String::from_utf8_lossy(c.0).into_owned(), c.1, c.2))),
                _ => {}
            }
        }
        let mut xml = xml.ok_or_else(bad)?;
        // They cannot be in a file: others would not open it.
        xml.retain(|c| c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}') || matches!(c, '\t' | '\n' | '\r'));
        // The prefixes here may not be the ones there.
        let root = &self.xml(i)?.0.root;
        let here = [root.prefix().to_string(), root.namespace(A).unwrap_or_else(|| "a".into()), root.namespace(RNS).unwrap_or_else(|| "r".into())];
        let there: Vec<String> = Tree::read(xml.as_bytes()).map_err(|_| bad())?.root.attr("prefixes").unwrap_or_default().split(' ').map(String::from).collect();
        if there.len() != 3 {
            return Err(bad());
        }
        let map: Vec<(String, String)> = there.iter().cloned().zip(here.iter().cloned()).collect();
        let mut t = Tree::read(rename_prefixes(&xml, &map).as_bytes()).ok().filter(Tree::can_go_inside).ok_or_else(bad)?;
        let rp = &here[2];
        // Pictures and media become parts of this presentation.
        let mut relationships = Relationships::new();
        let mut arrived: Vec<(String, Vec<u8>, String)> = vec![];
        for (id, kind, target, external, ctype, data) in rels {
            if external {
                if kind == "hyperlink" {
                    relationships.insert(id, ooxml::Relationship { kind, target, external });
                }
                continue;
            }
            if !CARRIED.contains(&kind.as_str()) || data.is_empty() {
                continue;
            }
            let _ = ctype;
            if matches!(kind.as_str(), "package" | "oleObject") {
                // What it is comes from what it has, not from what they say.
                let (ext, ctype) = match ooxml::embedded::format(&data) {
                    Some(f) => (f.ext, f.content),
                    None => ("bin", "application/vnd.openxmlformats-officedocument.oleObject"),
                };
                let part = self.free_part("ppt/embeddings", "objeto", ext);
                let kind = ooxml::embedded::relationship(&data).to_string();
                self.q.set(&part, data);
                self.added.push((part.clone(), ctype.to_string()));
                self.charts.push(part.clone());
                relationships.insert(id, ooxml::Relationship { kind, target: part, external: false });
                continue;
            }
            let ext = target.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
            // Only known kinds of pictures and media, with their own content type.
            let Some((ext, ctype)) = TYPES.iter().find(|t| t.0 == ext && (kind == TRACK) == (t.0 == "vtt")) else { continue };
            // A clip has two relationships with its file.
            if let Some((_, _, part)) = arrived.iter().find(|a| a.0 == target && a.1 == data) {
                relationships.insert(id, ooxml::Relationship { kind, target: part.clone(), external: false });
                continue;
            }
            let base = if kind == "image" { "imagen" } else { "medio" };
            let part = self.free_part("ppt/media", base, ext);
            self.q.set(&part, data.clone());
            self.added.push((part.clone(), ctype.to_string()));
            arrived.push((target, data, part.clone()));
            relationships.insert(id, ooxml::Relationship { kind, target: part, external: false });
        }
        drop(arrived);
        let mut modern = vec![];
        if !charts.is_empty() {
            let theme = self.chart_theme(i, &mut render::Fonts::default())?;
            for (id, xml, book) in charts.into_iter().take(MAX_CHARTS) {
                let received = match &linked {
                    Some((target, xml)) => ooxml::chart::link::received(&parts::arriving(&self.q, xml), &theme).map(|(xml, g)| (xml, g, parts::Data::Link(target.clone()))),
                    None => carry::received(&parts::arriving(&self.q, xml), book, &theme).map(|(xml, g, book)| (xml, g, parts::Data::Book(book))),
                };
                let Some((xml, g, data)) = received else { continue };
                let put = self.put_carried(xml, &g, data, &theme)?;
                let kind = if g.modern.is_some() { "chartEx" } else { "chart" };
                relationships.insert(id.clone(), ooxml::Relationship { kind: kind.into(), target: put.part, external: false });
                if let Some(target) = put.plain {
                    let other = (0..).map(|k| format!("{id}-{k}")).find(|x| !relationships.contains_key(x)).unwrap_or_default();
                    relationships.insert(other.clone(), ooxml::Relationship { kind: "chart".into(), target, external: false });
                    modern.push((id, g, other));
                }
            }
        }
        let page = self.size_of(i);
        match t.root.attr("centred").as_deref() {
            Some("1") => t.root.elems_mut().for_each(|f| centre(f, page)),
            Some("together") => centre_all(&mut t.root, page),
            _ => {}
        }
        // Links to slides of the other presentation lead nowhere here.
        let attr = format!("{rp}:id");
        // Nor do those to its custom shows.
        let mut lost = links::drop_show_links(&mut t.root, &[]);
        t.root.walk_mut(&mut |e| {
            // Neither do the labels that other programs put on them, which are not seen.
            if e.is("nvPr") {
                e.remove("custDataLst");
            }
            // What an artistic effect was made from: the picture has it already.
            e.children.retain(|h| !matches!(h, Child::E(x) if x.is("ext") && x.child("imgProps").is_some()));
            let n = e.children.len();
            e.children.retain(|h| !matches!(h, Child::E(l) if l.local().starts_with("hlink") && l.attr(&attr).is_some_and(|i| !i.is_empty() && !relationships.contains_key(&i))));
            lost |= e.children.len() < n;
        });
        // Shapes that use something that did not travel are left out: their references would
        // point at whatever has that name here.
        let refers = |e: &Elem| {
            // Compared as the reader will see it: `rId&#49;` is `rId1`.
            let (mut ok, prefixes) = (true, reference_prefixes(e, rp));
            e.walk(&mut |x| ok &= references(x, &prefixes).iter().all(|r| relationships.contains_key(&r.1)));
            ok
        };
        let all = t.root.elems().filter(|e| !e.is("extLst")).count();
        // What is written in two ways (a zoom, ink, a 3D model) comes as the picture that says what it is.
        let fallback = |e: &Elem| {
            let mut v = e.child("Fallback").filter(|_| e.is("AlternateContent"))?.elems().filter(|e| !e.is("extLst"));
            v.next().filter(|_| v.next().is_none()).cloned()
        };
        let mut shapes: Vec<Elem> = t.root.elems().filter_map(|e| fallback(e).or_else(|| Some(e.clone()))).filter(|e| SHAPE_ELEMENTS.iter().any(|n| e.is(n)) && refers(e)).collect();
        if shapes.is_empty() {
            return Err("las formas copiadas usan algo que no se puede pegar aquí".into());
        }
        for (id, g, plain) in &modern {
            shapes.iter_mut().for_each(|f| dress(&mut t, f, id, g, plain, &attr));
        }
        let ids = self.paste(i, &Clip { shapes, rels: relationships, text })?;
        self.links_left |= lost;
        Ok((ids, all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClickAction;
    use render::Fonts;

    fn part(b: &[u8], n: &str) -> String {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        String::from_utf8(q.part(n).unwrap()).unwrap()
    }

    #[test]
    fn what_is_pasted_over_itself_goes_aside() {
        let mut e = Editor::blank();
        let r = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let clip = e.copy(0, &[(r, [100., 100., 200., 100.])]).unwrap();
        let ids: Vec<u32> = (0..2).map(|_| e.paste(0, &clip).unwrap()[0]).collect();
        let place = |e: &mut Editor, i: usize, id: u32| e.draw(i, &mut Fonts::default()).unwrap().1.iter().find(|f| f.id == id).unwrap().bbox;
        assert_eq!(place(&mut e, 0, ids[0]), [112., 112., 200., 100.]);
        assert_eq!(place(&mut e, 0, ids[1]), [124., 124., 200., 100.]);
        // Where there is nothing under it, in the same place.
        e.delete_shapes(0, &[r]).unwrap();
        let id = e.paste(0, &clip).unwrap()[0];
        assert_eq!(place(&mut e, 0, id), [100., 100., 200., 100.]);
    }
    #[test]
    fn a_chart_linked_to_its_workbook() {
        use ooxml::chart::{carry, link, preset};
        let mut g = preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let (xml, book) = carry::detached(None, &g, &Default::default()).unwrap();
        let plain = ClippedChart { xml, book, size: (300., 200.), description: None }.bytes();
        link::name_book(&mut g, "a.xlsx", "x");
        let xml = link::part(None, &g, &Default::default());
        let with = |target: &str, xml: &[u8]| {
            let mut b = plain.clone();
            ClippedChart::add_link(&mut b, target, xml);
            b
        };
        assert!(ClippedChart::link(&plain).is_none() && !ClippedChart::lacks_file(&plain));
        assert!(ClippedChart::lacks_file(&with("", &xml)));
        let mut e = Editor::blank();
        for bad in ["", "http://a/b.xlsx", "file://server/b.xlsx", "file:////server/b.xlsx", "b.xlsx"] {
            assert!(e.paste_linked_chart(0, &with(bad, &xml)).is_err(), "{bad}");
        }
        assert!(e.paste_linked_chart(0, &with("file:///a.xlsx", b"<c:chartSpace")).is_err());
        assert!(e.paste_linked_chart(0, &plain).is_err() && e.linked_charts().is_empty());
        let id = e.paste_linked_chart(0, &with("file:///a.xlsx", &xml)).unwrap()[0];
        assert_eq!(e.linked_charts().into_iter().map(|l| (l.0, l.1, l.2.target)).collect::<Vec<_>>(), [(0, id, "file:///a.xlsx".to_string())]);
        let b = e.bytes().unwrap();
        testdir::package::check("linked chart", &b);
        assert!(!String::from_utf8_lossy(&b).contains("embeddings/"));
        assert_eq!(Editor::new(b).unwrap().linked_charts().len(), 1);
        // The usual paste keeps on bringing the data.
        assert!(e.paste_bytes(0, &with("file:///a.xlsx", &xml)).is_ok() && e.linked_charts().len() == 1);
    }
    /// What other programs put with a shape does not travel, but the shape does; and what cannot be left whole
    /// is told.
    #[test]
    fn a_shape_is_not_left_out_for_what_it_brings() {
        let mut e = Editor::blank();
        e.new_slide(Some(0), 1).unwrap();
        let v = [0., 100., 200.].map(|x| e.insert_shape(0, 0, [x, 100., 50., 50.]).unwrap());
        e.set_click_action(0, &[v[0]], Some(&ClickAction::Slide(1))).unwrap();
        let all: Vec<(u32, [f32; 4])> = v.iter().enumerate().map(|(k, id)| (*id, [100. * k as f32, 100., 50., 50.])).collect();
        let clip = |e: &mut Editor, v: &[(u32, [f32; 4])]| {
            let c = e.copy(0, v).unwrap();
            e.clip_bytes(0, &c).unwrap()
        };
        let whole = clip(&mut e, &all);
        let bare = clip(&mut e, &all[1..]);
        let xml = std::str::from_utf8(find(&bare, 1).unwrap()).unwrap().to_string();
        let with = |f: &dyn Fn(&str) -> String| {
            let mut b = MAGIC.to_vec();
            record(&mut b, 1, f(&xml).as_bytes());
            b
        };
        let paste = |b: &[u8]| {
            let mut o = Editor::blank();
            let n = o.paste_bytes(0, b).unwrap().len();
            testdir::package::check("pasted", &o.bytes().unwrap());
            (n, o.take_shapes_left(), o.take_links_left())
        };
        assert_eq!(paste(&whole), (3, false, true));
        assert_eq!(paste(&bare), (2, false, false));
        // The label of an add-in.
        let tags = "<p:nvPr><p:custDataLst><p:tags r:id=\"rId77\"/></p:custDataLst></p:nvPr>";
        assert!(xml.contains("<p:nvPr/>"));
        assert_eq!(paste(&with(&|x| x.replace("<p:nvPr/>", tags))), (2, false, false));
        // Two ways of being written, with a part that does not come in the first.
        let pair = |x: &str, other: &str| {
            let (a, z) = (x.find("<p:sp>").unwrap(), x.find("</p:sp>").unwrap() + 7);
            format!("{}<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" Requires=\"p14\"><p:contentPart r:id=\"rId78\"/></mc:Choice>{other}</mc:AlternateContent>{}", &x[..a], &x[z..]).replace("THE", &x[a..z])
        };
        assert_eq!(paste(&with(&|x| pair(x, "<mc:Fallback>THE</mc:Fallback>"))), (2, false, false));
        assert_eq!(paste(&with(&|x| pair(x, ""))), (1, true, false));
        // A picture with an artistic effect, as Office leaves it.
        let mut p = Editor::blank();
        const PNG: [u8; 67] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
        let id = p.insert_image(0, PNG.to_vec(), "png", 40, 30).unwrap();
        let b = clip(&mut p, &[(id, [0., 0., 40., 30.])]);
        let layer = "<a:extLst><a:ext uri=\"{BEBA8EAE-BF5A-486C-A8C5-ECC9F3942E4B}\"><a14:imgProps xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\"><a14:imgLayer r:embed=\"rId79\"/></a14:imgProps></a:ext></a:extLst></a:blip>";
        let mut o = MAGIC.to_vec();
        let x = std::str::from_utf8(find(&b, 1).unwrap()).unwrap().replace("</a:blip>", layer);
        let x = if x.contains("imgLayer") { x } else {
            let at = x.find("<a:blip ").unwrap();
            let end = at + x[at..].find("/>").unwrap();
            format!("{}>{layer}{}", &x[..end], &x[end + 2..])
        };
        record(&mut o, 1, x.as_bytes());
        records(&b, 3).for_each(|r| record(&mut o, 3, r));
        assert_eq!(paste(&o), (1, false, false));
    }
    /// Pasted, it could not be saved any more: what was read again was not the same.
    #[test]
    fn what_is_not_well_formed_is_not_pasted() {
        let mut e = Editor::blank();
        let r = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let c = e.copy(0, &[(r, [100., 100., 200., 100.])]).unwrap();
        let clip = e.clip_bytes(0, &c).unwrap();
        let xml = std::str::from_utf8(find(&clip, 1).unwrap()).unwrap();
        let with = |a: &str, b: &str| {
            assert!(xml.contains(a), "{a}");
            let mut o = MAGIC.to_vec();
            record(&mut o, 1, xml.replacen(a, b, 1).as_bytes());
            o
        };
        for (a, b) in [("cNvSpPr", "cNvS\"p\"r"), (" name=\"", "m name=\""), (" name=\"", " a=\"\"name=\""), (" name=\"", " name=\"\" name=\"")] {
            assert!(e.paste_bytes(0, &with(a, b)).is_err(), "{b}");
        }
        // Nor what other programs would not open.
        assert!(e.paste_bytes(0, &with("<a:prstGeom", "<b:x/><a:prstGeom")).is_err());
        // So deep that nobody could read the slide with it: it was pasted, and nothing could be saved.
        for (deep, taken) in [(100, true), (240, false), (251, false)] {
            let inside = format!("<a:extLst>{}{}</a:extLst><a:prstGeom", "<a:ext>".repeat(deep), "</a:ext>".repeat(deep));
            assert_eq!(e.paste_bytes(0, &with("<a:prstGeom", &inside)).is_ok(), taken, "{deep}");
            assert!(e.bytes().is_ok(), "{deep}");
        }
        // A control character in some text goes, and the rest stays.
        assert_eq!(e.paste_bytes(0, &with(" name=\"", " name=\"\u{1}")).unwrap().len(), 1);
        let slide = part(&e.bytes().unwrap(), "ppt/slides/slide1.xml");
        assert!(!slide.contains('\u{1}'), "{slide}");
    }
    /// A reference with a name that nobody knows, or with another prefix, went on naming the
    /// relationship it had where it came from.
    #[test]
    fn every_reference_is_to_something_of_this_presentation() {
        let mut a = Editor::blank();
        let pic = a.insert_image(0, b"\x89PNG\r\n\x1a\nx".to_vec(), "png", 4, 3).unwrap();
        let c = a.copy(0, &[(pic, [0., 0., 9., 9.])]).unwrap();
        let clip = a.clip_bytes(0, &c).unwrap();
        let xml = std::str::from_utf8(find(&clip, 1).unwrap()).unwrap();
        let (id, picture) = (c.rels.iter().find(|r| r.1.kind == "image").unwrap().0, find(&clip, 3).unwrap());
        assert!(xml.contains("r:embed="), "{xml}");
        for (from, to) in [("r:embed=", "r:other="), ("<a:blip r:embed=", &format!("<a:blip xmlns:q=\"{RNS}\" q:embed="))] {
            let mut o = MAGIC.to_vec();
            // With an identifier that is not free by chance.
            record(&mut o, 1, xml.replacen(from, to, 1).replace(&format!("\"{id}\""), "\"rId77\"").as_bytes());
            record(&mut o, 3, &[b"rId77", &picture[id.len()..]].concat());
            let mut b = Editor::blank();
            assert_eq!(b.paste_bytes(0, &o).unwrap().len(), 1);
            let b = b.bytes().unwrap();
            assert!(!part(&b, "ppt/slides/slide1.xml").contains("rId77"), "{to}");
            testdir::package::check(to, &b);
        }
    }
    /// What only the slide it comes from declares goes with the shape.
    #[test]
    fn shapes_take_their_namespaces() {
        let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        let shape = "<p:sp><p:nvSpPr><p:cNvPr id=\"50\" name=\"F\"><a:extLst><a:ext uri=\"{1}\"><z:own z:id=\"1\"/></a:ext></a:extLst></p:cNvPr><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"99999\" cy=\"99999\"/></a:xfrm></p:spPr></p:sp></p:spTree>";
        q.set("ppt/slides/slide1.xml", x.replacen("<p:sld ", "<p:sld xmlns:z=\"urn:z\" ", 1).replacen("</p:spTree>", shape, 1).into_bytes());
        let mut e = Editor::from_package(q).unwrap();
        e.new_slide(Some(0), 0).unwrap();
        let id = e.draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().id;
        let c = e.copy(0, &[(id, [0., 0., 8., 8.])]).unwrap();
        e.paste(1, &c).unwrap();
        let mut other = Editor::blank();
        other.paste_bytes(0, &e.clip_bytes(0, &c).unwrap()).unwrap();
        for (b, n) in [(e.bytes().unwrap(), "ppt/slides/slide2.xml"), (other.bytes().unwrap(), "ppt/slides/slide1.xml")] {
            let x = part(&b, n);
            assert!(x.contains("<z:own") && x.contains("xmlns:z=\"urn:z\""), "{x}");
        }
    }
    #[test]
    fn shapes_and_their_pictures_travel_to_another_presentation() {
        let mut a = Editor::blank();
        let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
        let pic = a.insert_image(0, png.clone(), "png", 4, 3).unwrap();
        let r = a.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        a.set_color(0, &[r], false, Some(0x00FF00)).unwrap();
        let (_, v) = a.draw(0, &mut Fonts::default()).unwrap();
        let bb = |id: u32| v.iter().find(|f| f.id == id).unwrap().bbox;
        let clip = a.copy(0, &[(pic, bb(pic)), (r, bb(r))]).unwrap();
        let bytes = a.clip_bytes(0, &clip).unwrap();
        assert!(bytes.starts_with(MAGIC));
        // Another presentation, already with a picture of its own.
        let mut b = Editor::blank();
        b.insert_image(0, png, "png", 4, 3).unwrap();
        let n = b.paste_bytes(0, &bytes).unwrap();
        assert_eq!(n.len(), 2);
        let out = b.bytes().unwrap();
        let q = Package::from_bytes(out.clone()).unwrap();
        assert!(q.exists("ppt/media/imagen1.png") && q.exists("ppt/media/imagen2.png"), "the picture travelled as a part of its own");
        let rels = part(&out, "ppt/slides/_rels/slide1.xml.rels");
        assert!(rels.contains("../media/imagen2.png"), "{rels}");
        let s = part(&out, "ppt/slides/slide1.xml");
        assert!(s.contains("00FF00") && s.matches("<p:pic>").count() == 2, "{s}");
        let p = crate::read(&mut Package::from_bytes(out).unwrap(), &mut Fonts::default(), &mut |_| {}).unwrap();
        assert!(p.warnings.is_empty());
        assert_eq!(p.pages[0].commands.iter().filter(|o| matches!(o, Command::Image { .. })).count(), 2);
        // One undo takes the pasted shapes away.
        b.undo(false);
        assert!(!part(&b.bytes().unwrap(), "ppt/slides/slide1.xml").contains("00FF00"));
    }

    #[test]
    fn a_copy_as_a_drawing_keeps_the_colours_of_its_theme() {
        let mut a = Editor::blank();
        a.set_theme(3).unwrap();
        let r = a.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
        let clip = a.copy(0, &[(r, [100., 100., 200., 100.])]).unwrap();
        let bytes = a.clip_bytes(0, &clip).unwrap();
        let d = Editor::clip_as_drawing(&bytes).unwrap();
        let theme = |b: &[u8]| {
            let mut q = Package::from_bytes(b.to_vec()).unwrap();
            let to = q.relationships("ppt/slideMasters/slideMaster1.xml").into_values().find(|r| r.kind == "theme").unwrap().target;
            q.part(&to).unwrap()
        };
        assert_eq!(theme(&d), theme(&a.bytes().unwrap()));
        assert!(part(&d, "ppt/slides/slide1.xml").contains("<p:sp>"));
        // What comes from the clipboard may say anything.
        let mut bad = bytes.clone();
        record(&mut bad, 5, b"bg1=\"/><x/> tx1=lt1 nothing");
        record(&mut bad, 4, b"<not a theme");
        let _ = Editor::clip_as_drawing(&bad);
        for n in 0..bytes.len().min(400) {
            let _ = Editor::clip_as_drawing(&bytes[..n]);
        }
        assert!(Editor::clip_as_drawing(b"").is_err());
    }
    #[test]
    fn broken_bytes_are_refused() {
        let mut b = Editor::blank();
        for x in [&b""[..], b"hello", MAGIC, &[MAGIC, &[1, 255, 255, 255, 255]].concat(), &[MAGIC, &[1, 3, 0, 0, 0, b'<', b'a', b'>']].concat()] {
            assert!(b.paste_bytes(0, x).is_err());
        }
        let shapes = "<clip xmlns:p=\"x\" prefixes=\"p a r\"><p:sp><p:nvSpPr><p:cNvPr id=\"5\" name=\"x\"/></p:nvSpPr><a:blip r:embed=\"rId9\"/></p:sp></clip>";
        let mut v = MAGIC.to_vec();
        record(&mut v, 1, shapes.as_bytes());
        assert!(b.paste_bytes(0, &v).is_err(), "a reference to nothing is not pasted");
    }

    /// Bytes as another program might write them: one picture using `embed`, and a part.
    fn hostile(embed: &str, target: &str, extra: &str) -> Vec<u8> {
        let pic = format!("<p:pic><p:nvPicPr><p:cNvPr id=\"5\" name=\"x\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{embed}\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"100\" cy=\"100\"/></a:xfrm></p:spPr></p:pic>");
        let xml = format!("<clip xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"{A}\" xmlns:r=\"{RNS}\" prefixes=\"p a r\">{extra}{pic}</clip>");
        let mut v = MAGIC.to_vec();
        record(&mut v, 1, xml.as_bytes());
        let mut rel = format!("rId1\0image\0{target}\00\0application/x-msdownload\0").into_bytes();
        rel.extend_from_slice(b"MZ not a picture");
        record(&mut v, 3, &rel);
        v
    }

    #[test]
    fn foreign_shapes_cannot_bring_any_file_or_element() {
        // An executable extension and content type from the clipboard are not saved.
        let mut b = Editor::blank();
        assert!(b.paste_bytes(0, &hostile("rId1", "../media/x.exe", "")).is_err());
        let out = b.bytes().unwrap();
        assert!(!part(&out, "[Content_Types].xml").contains("msdownload") && !String::from_utf8_lossy(&out).contains(".exe"));
        // An escaped reference is the same reference: without its part the shape is left out.
        let mut b = Editor::blank();
        assert!(b.paste_bytes(0, &hostile("rId&#49;", "../media/x.exe", "")).is_err());
        // A known picture type gets its own content type, whatever the clipboard said.
        let mut b = Editor::blank();
        assert_eq!(b.paste_bytes(0, &hostile("rId&#49;", "../media/x.png", "<p:extLst/><a:p/>")).unwrap().len(), 1, "only the picture");
        let out = b.bytes().unwrap();
        let ct = part(&out, "[Content_Types].xml");
        assert!(!ct.contains("msdownload") && ct.contains("image/png"), "{ct}");
        let s = part(&out, "ppt/slides/slide1.xml");
        assert!(!s.contains("extLst") && !s.contains("rId&#49;"), "{s}");
    }

    #[test]
    fn prefixes_are_renamed_only_in_names() {
        let m = vec![("p".to_string(), "pp".to_string()), ("r".to_string(), "rel".to_string())];
        let x = "<p:sp a=\"p:x r:y\"><p:t r:embed=\"rId2\">p:texto r:no</p:t><!-- p:c --></p:sp>";
        assert_eq!(rename_prefixes(x, &m), "<pp:sp a=\"p:x r:y\"><pp:t rel:embed=\"rId2\">p:texto r:no</pp:t><!-- p:c --></pp:sp>");
    }
}

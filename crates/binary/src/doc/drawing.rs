//! What a .doc has around its text: floating pictures and shapes (OfficeArt), text boxes and
//! comments.
use ooxml::light_sort::LightSort as _;
use super::output::{warning, Rels, Writer, HEADER, W};
use super::{chunk, image, plc, Fib};
use crate::art::{self, Props, Shape};
use crate::reading::{i32_, u16_, u32_, utf16};
use crate::write::xml_escape;
use std::collections::HashMap;
use std::fmt::Write as _;

const MAX_SHAPES: usize = 20_000;
const MAX_COMMENTS: usize = 20_000;
/// EMU in a twip, which is what the places of the shapes are in.
const TWIP: i64 = 635;

/// What a group and what it has inside are written with.
pub(crate) const GROUP_NAMES: &str = " xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"";

/// Where a floating shape goes in the page.
pub(crate) struct Place {
    pub shape: u32,
    pub rect: [i64; 4],
    pub flags: u16,
}

/// A slice of the text of the document.
type Span = (u32, u32);

pub struct Comment {
    author: String,
    initials: String,
    date: Option<String>,
    span: Span,
    /// The comment it answers.
    parent: Option<usize>,
}

#[derive(Default)]
pub struct Around<'a> {
    /// Shapes anchored at each character.
    places: HashMap<u32, Vec<Place>>,
    shapes: HashMap<u32, Shape<'a>>,
    blips: Vec<&'a [u8]>,
    /// Texts of the boxes, in the body and in the headers, with the shape of each one.
    boxes: [Vec<(Span, u32)>; 2],
    pub comments: Vec<Comment>,
    /// Marks of the comments in the body: character, kind (start, end, reference) and comment.
    pub marks: Vec<(u32, u8, usize)>,
}

impl<'a> Around<'a> {
    pub fn read(t: &'a [u8], fib: &Fib) -> Around<'a> {
        let mut o = Around::default();
        let part = |i: usize| chunk(t, fib.fclcb.get(i).copied().unwrap_or((0, 0)));
        // First character of each story and the one after the last.
        let mut begin = [0u32; 8];
        for k in 0..7 {
            begin[k + 1] = begin[k].saturating_add(fib.ccp[k]);
        }
        o.shapes(part(50));
        for (k, (spa, story)) in [(40, 0), (41, 2)].into_iter().enumerate() {
            if !o.shapes.is_empty() {
                let (cps, d) = plc(part(spa), 26);
                for (cp, d) in cps.iter().zip(d).take(MAX_SHAPES) {
                    let cp = begin[story].saturating_add(*cp);
                    if cp < begin[story + 1] {
                        let rect = [4, 8, 12, 16].map(|i| i32_(d, i) as i64 * TWIP);
                        o.places.entry(cp).or_default().push(Place { shape: u32_(d, 0), rect, flags: u16_(d, 20) });
                    }
                }
            }
            let (cps, d) = plc(part([56, 58][k]), 22);
            let base = begin[5 + k];
            for (c, d) in cps.windows(2).zip(d) {
                let span = (base.saturating_add(c[0]), base.saturating_add(c[1]).min(begin[6 + k]));
                o.boxes[k].push((span, u32_(d, 14)));
            }
        }
        o.comments(part, &begin);
        o
    }

    fn shapes(&mut self, d: &'a [u8]) {
        let Some(group) = art::child(d, 0xF000) else { return };
        if let Some(b) = art::child(group, 0xF001) {
            self.blips = art::records(b).map(|r| if r.1 == 0xF007 { r.2 } else { &[] }).collect();
        }
        // One drawing for the body and another for the headers, with a byte before each that
        // says which one it is: the shape identifiers are not repeated.
        let mut left = MAX_SHAPES;
        let mut p = 8 + u32_(d, 4) as usize;
        for _ in 0..2 {
            let Some(r) = d.get(p.saturating_add(1)..).filter(|r| r.len() > 8) else { break };
            if u16_(r, 2) != 0xF002 {
                break;
            }
            let len = 8 + u32_(r, 4) as usize;
            let container = &r[8..len.min(r.len())];
            for (_, t, x) in art::records(container) {
                if t == 0xF003 {
                    if let Some(g) = art::shape(t, x, 0, &mut left) {
                        self.shapes.extend(g.children.into_iter().map(|s| (s.id, s)));
                    }
                }
            }
            p = p.saturating_add(1 + len);
        }
    }

    fn comments(&mut self, part: impl Fn(usize) -> &'a [u8], begin: &[u32; 8]) {
        let (refs, data) = plc(part(4), 30);
        if data.is_empty() {
            return;
        }
        let (texts, _) = plc(part(5), 0);
        let mut authors = vec![];
        let b = part(36);
        let mut p = 0;
        while p + 2 <= b.len() {
            let n = 2 * u16_(b, p) as usize;
            authors.push(utf16(b.get(p + 2..p + 2 + n).unwrap_or(&[])));
            p += 2 + n;
        }
        // Bookmarks of what is commented on: each one with the number the comment knows it by.
        let b = part(37);
        let extra = u16_(b, 4) as usize;
        let mut tags = HashMap::new();
        let mut p = 6;
        for k in 0..u16_(b, 2) as usize {
            p += 2 + 2 * u16_(b, p) as usize;
            if extra < 6 || p + extra > b.len() {
                break;
            }
            tags.insert(u32_(b, p + 2), k);
            p += extra;
        }
        let (starts, ends_of) = plc(part(42), 4);
        let (ends, _) = plc(part(43), 0);
        // Date and thread, since Word 2002.
        let more = part(112);
        let last = begin[1].saturating_sub(1);
        for (k, d) in data.iter().enumerate().take(MAX_COMMENTS) {
            let (Some(&a), Some(&b)) = (texts.get(k), texts.get(k + 1)) else { break };
            let base = begin[3];
            let cp = refs[k].min(last);
            let m = more.get(18 * k..18 * k + 18).unwrap_or(&[]);
            let up = i32_(m, 10);
            let n = (u16_(d, 0) as usize).min(9);
            self.comments.push(Comment {
                author: authors.get(u16_(d, 20) as usize).cloned().unwrap_or_default(),
                initials: utf16(d.get(2..2 + 2 * n).unwrap_or(&[])),
                date: date(u32_(m, 0)),
                span: (base.saturating_add(a), base.saturating_add(b).min(begin[4])),
                parent: (u32_(m, 6) > 0 && up < 0).then(|| (k as i64 + up as i64) as usize).filter(|&p| p < k),
            });
            let i = tags.get(&u32_(d, 26));
            let range = i.and_then(|&i| Some((*starts.get(i)?, *ends.get(u16_(ends_of.get(i)?, 0) as usize)?)));
            if let Some((a, b)) = range.filter(|(a, b)| a < b && *b <= begin[1]) {
                self.marks.push((a, 0, k));
                self.marks.push((b.min(last), 1, k));
            }
            self.marks.push((cp, 2, k));
        }
        self.marks.light_sort();
    }
}

/// Date and time as Word packs it (`DTTM`).
pub(crate) fn date(v: u32) -> Option<String> {
    let (min, hour, day, month, year) = (v & 63, v >> 6 & 31, v >> 11 & 31, v >> 16 & 15, 1900 + (v >> 20 & 511));
    (min < 60 && hour < 24 && day > 0 && (1..=12).contains(&month)).then(|| format!("{year}-{month:02}-{day:02}T{hour:02}:{min:02}:00Z"))
}

/// Colour of an OfficeArt property, without a scheme (Word does not have one).
fn rgb(v: u32) -> Option<u32> {
    if v & 0x1000_0000 != 0 {
        // System colours: windows and their text, and little else in documents.
        return Some(match v & 0xFF {
            0x05 | 0x0D | 0x15 => 0xFFFFFF,
            0x0F => 0xC0C0C0,
            _ => 0,
        });
    }
    Some((v & 0xFF) << 16 | v & 0xFF00 | v >> 16 & 0xFF)
}

/// Mark of a comment in the text.
pub fn mark(x: &mut String, (_, kind, k): (u32, u8, usize)) {
    let _ = match kind {
        0 => write!(x, "<w:commentRangeStart w:id=\"{k}\"/>"),
        1 => write!(x, "<w:commentRangeEnd w:id=\"{k}\"/>"),
        _ => write!(x, "<w:r><w:commentReference w:id=\"{k}\"/></w:r>"),
    };
}

const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";

impl Writer<'_, '_> {
    /// The part with the comments and, if some answer others, the one with the threads.
    pub fn comments(&mut self, rels: &mut Rels) -> (String, Option<String>) {
        let d = self.d;
        let threads = d.around.comments.iter().any(|c| c.parent.is_some());
        let mut o = format!("{HEADER}<w:comments {W} xmlns:w14=\"{W14}\">");
        let mut more = format!("{HEADER}<w15:commentsEx xmlns:w15=\"{W15}\">");
        for (k, c) in d.around.comments.iter().enumerate() {
            let _ = write!(o, "<w:comment w:id=\"{k}\" w:author=\"");
            xml_escape(&mut o, &c.author);
            o.push_str("\" w:initials=\"");
            xml_escape(&mut o, &c.initials);
            if let Some(f) = &c.date {
                let _ = write!(o, "\" w:date=\"{f}");
            }
            o.push_str("\">");
            let n = o.len();
            self.fields.clear();
            self.blocks(&mut o, rels, c.span.0, c.span.1, None, None);
            // The thread goes by the last paragraph, which has to be outside any table.
            let last = o[n..].rfind("<w:p>").filter(|_| o.ends_with("</w:p>"));
            let at = last.map(|i| n + i).unwrap_or_else(|| {
                o.push_str("<w:p></w:p>");
                o.len() - 11
            });
            if threads {
                o.insert_str(at + 4, &format!(" w14:paraId=\"{:08X}\"", k + 1));
                let _ = write!(more, "<w15:commentEx w15:paraId=\"{:08X}\"", k + 1);
                if let Some(p) = c.parent {
                    let _ = write!(more, " w15:paraIdParent=\"{:08X}\"", p + 1);
                }
                more.push_str(" w15:done=\"0\"/>");
            }
            o.push_str("</w:comment>");
        }
        self.fields.clear();
        o.push_str("</w:comments>");
        more.push_str("</w15:commentsEx>");
        (o, threads.then_some(more))
    }

    /// The shapes anchored at a character of the text.
    pub fn floating(&mut self, x: &mut String, rels: &mut Rels, rpr: &str, cp: u32) {
        let d = self.d;
        let Some(v) = d.around.places.get(&cp) else {
            return warning(&mut self.warnings, "una forma no se encontró");
        };
        let in_line = in_line(&d.text, cp as usize);
        for p in v {
            let Some(s) = d.around.shapes.get(&p.shape) else {
                warning(&mut self.warnings, "una forma no se encontró");
                continue;
            };
            if self.drawings >= 2 * MAX_SHAPES {
                return warning(&mut self.warnings, "el documento tiene demasiadas formas: no se ven todas");
            }
            if s.props.flag(0x3BF, 2) == Some(true) {
                continue;
            }
            let header = cp >= d.fib.ccp[0];
            self.drawings += 1;
            let id = self.drawings;
            let (w, h) = ((p.rect[2] - p.rect[0]).max(0), (p.rect[3] - p.rect[1]).max(0));
            let (degrees, swapped) = art::turned(s.props.get(4));
            let (w, h) = if swapped { (h, w) } else { (w, h) };
            let Some((uri, body)) = self.shape(rels, s, [0, 0, w, h], header, degrees, true) else { continue };
            let tag = if in_line { "inline" } else { "anchor" };
            if in_line {
                let _ = write!(x, "<w:r>{rpr}<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/>");
                named(x, &s.props, id);
            } else {
                anchor(x, rpr, p, s, (w, h), swapped, id);
            }
            let _ = write!(x, "<a:graphic><a:graphicData uri=\"http://schemas.{uri}\">{body}</a:graphicData></a:graphic></wp:{tag}></w:drawing></w:r>");
        }
    }

    /// A shape with everything inside, and the kind of graphic it is.
    fn shape(&mut self, rels: &mut Rels, s: &Shape, [x, y, w, h]: [i64; 4], header: bool, degrees: f64, top: bool) -> Option<(&'static str, String)> {
        let p = &s.props;
        let mut o = String::new();
        let mut xfrm = frame(s, [x, y, w, h], degrees);
        if !s.children.is_empty() {
            let r = s.inside;
            let (tag, ns) = if top { ("wpg:wgp", GROUP_NAMES) } else { ("wpg:grpSp", "") };
            let _ = write!(o, "<{tag}{ns}><wpg:cNvGrpSpPr/><wpg:grpSpPr>{xfrm}<a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{}\" cy=\"{}\"/></a:xfrm></wpg:grpSpPr>", r[0], r[1], (r[2] - r[0]).max(1), (r[3] - r[1]).max(1));
            for c in &s.children {
                let (l, t, r, b) = (c.place[0].min(c.place[2]), c.place[1].min(c.place[3]), c.place[0].max(c.place[2]), c.place[1].max(c.place[3]));
                let (degrees, swapped) = art::turned(c.props.get(4));
                let mut place = [l, t, r - l, b - t];
                if swapped {
                    let (w, h) = (r - l, b - t);
                    place = [l + (w - h) / 2, t + (h - w) / 2, h, w];
                }
                if let Some((_, c)) = self.shape(rels, c, place, header, degrees, false) {
                    o.push_str(&c);
                }
            }
            let _ = write!(o, "</{tag}>");
            return Some(("microsoft.com/office/word/2010/wordprocessingGroup", o));
        }
        xfrm.push_str("</a:xfrm>");
        let picture = s.kind == 75;
        self.drawings += 1;
        let n = self.drawings;
        if let Some(pib) = p.get(0x104).filter(|&v| v > 0 && picture) {
            let name = self.stored(pib)?;
            rels.push(("image", format!("media/{name}")));
            picture_of(&mut o, n, &name, &format!("rIdD{}", rels.len()), s, &xfrm);
            return Some(("openxmlformats.org/drawingml/2006/picture", o));
        }
        graphic(&mut o, n, s, &xfrm, (w, h), top, &mut || self.box_text(rels, s.text.or(p.get(0x80))?, s.id, header));
        Some(("microsoft.com/office/word/2010/wordprocessingShape", o))
    }

    /// The text of a box. Each one is written once: linked boxes share the first one's.
    fn box_text(&mut self, rels: &mut Rels, reference: u32, shape: u32, header: bool) -> Option<String> {
        let v = &self.d.around.boxes[header as usize];
        let k = ((reference >> 16) as usize).wrapping_sub(1);
        let k = if v.get(k).is_some_and(|b| b.1 == shape || reference & 0xFFFF == 0) { k } else { v.iter().position(|b| b.1 == shape)? };
        if !self.boxes.insert((header, k)) {
            return None;
        }
        let ((a, b), _) = v[k];
        let mut o = String::new();
        let fields = std::mem::take(&mut self.fields);
        self.blocks(&mut o, rels, a, b, None, None);
        self.fields = fields;
        // The story of a box ends with a paragraph mark of its own.
        if o.is_empty() || !o.ends_with("</w:p>") {
            o.push_str("<w:p/>");
        }
        Some(o)
    }

    /// Name in `media` of a picture of the store (1 = the first), kept the first time.
    fn stored(&mut self, pib: u32) -> Option<String> {
        if let Some(n) = self.stored.get(&pib) {
            return n.clone();
        }
        let d = self.d;
        let blip = d.around.blips.get(pib as usize - 1).copied().filter(|b| b.len() >= 36).ok_or("una imagen no se encontró").and_then(|b| {
            // Inside its record or, almost always, in the stream of the text.
            let inside = b.get(36 + b[33] as usize..).unwrap_or(&[]);
            image::blip_(if inside.len() > 8 { inside } else { d.w.get(u32_(b, 28) as usize..).unwrap_or(&[]) })
        });
        let n = match blip {
            Ok((b, ext)) => {
                let n = format!("forma{}.{ext}", self.media.len() + 1);
                self.media.push((n.clone(), b));
                Some(n)
            }
            Err(a) => {
                warning(&mut self.warnings, a);
                None
            }
        };
        self.stored.insert(pib, n.clone());
        n
    }
}

/// The place of a shape, open: a group still adds its own units.
pub(crate) fn frame(s: &Shape, [x, y, w, h]: [i64; 4], degrees: f64) -> String {
    let mut xfrm = String::from("<a:xfrm");
    if degrees > 0.01 {
        let _ = write!(xfrm, " rot=\"{}\"", (degrees * 60_000.) as i64);
    }
    for (bit, k) in [(0x40, "flipH"), (0x80, "flipV")] {
        if s.flags & bit != 0 {
            let _ = write!(xfrm, " {k}=\"1\"");
        }
    }
    let _ = write!(xfrm, "><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/>");
    xfrm
}
fn outline(s: &Shape) -> String {
    let p = &s.props;
    let picture = s.kind == 75;
    if p.flag(0x1FF, 8).unwrap_or(!picture) {
        let color = p.get(0x1C0).and_then(rgb).unwrap_or(0);
        format!("<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{color:06X}\"/></a:solidFill>{}</a:ln>", p.get(0x1CB).unwrap_or(9525).min(20_116_800), art::line_ends(p, s.kind != 0 || p.flag(0x1BF, 0x10) == Some(false)))
    } else {
        "<a:ln><a:noFill/></a:ln>".into()
    }
}
/// A picture. `id`: its relationship.
pub(crate) fn picture_of(o: &mut String, n: usize, name: &str, id: &str, s: &Shape, xfrm: &str) {
    let (p, line) = (&s.props, outline(s));
    let _ = write!(
        o,
        "<pic:pic><pic:nvPicPr><pic:cNvPr {}/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{}\">{}</a:blip>{}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr>{xfrm}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{}</pic:spPr></pic:pic>",
        identity(p, n, name),
        id,
        art::light(p.get(0x108).map(|v| v as i32 as i64), p.get(0x109).map(|v| v as i32 as i64)),
        art::crop(p),
        if line.contains("noFill") { "" } else { &line }
    );
}
/// A shape that is neither a picture nor a group.
pub(crate) fn graphic(o: &mut String, n: usize, s: &Shape, xfrm: &str, (w, h): (i64, i64), top: bool, text: &mut dyn FnMut() -> Option<String>) {
    let p = &s.props;
    let ns = if top { " xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"" } else { "" };
    let _ = write!(o, "<wps:wsp{ns}><wps:cNvPr {}/><wps:cNvSpPr{}/><wps:spPr>{xfrm}", identity(p, n, &format!("{} {n}", ooxml::word("Forma"))), if s.kind == 202 { " txBox=\"1\"" } else { "" });
    // The letters of a WordArt are the shape: here, its text without fill or outline.
    let letters = utf16(p.data(0xC0));
    let letters = letters.trim_end_matches('\0');
    let art = (24..=31).contains(&s.kind) || (136..=175).contains(&s.kind);
    if art && !letters.is_empty() {
        o.push_str("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr>");
        let rows: Vec<&str> = letters.split(['\r', '\n', '\u{b}']).collect();
        let long = rows.iter().map(|r| r.chars().count()).max().unwrap_or(1).max(1);
        // In half points, so that it fills the rectangle in either direction.
        let size = (h as f64 / rows.len() as f64 * 0.8).min(w as f64 / (0.55 * long as f64)) / 6350.;
        let mut run = String::from("<w:rPr>");
        let font = utf16(p.data(0xC5));
        let font = font.trim_end_matches('\0');
        if !font.is_empty() {
            for (k, a) in ["w:ascii", "w:hAnsi", "w:cs"].iter().enumerate() {
                let _ = write!(run, "{}{a}=\"", if k == 0 { "<w:rFonts " } else { " " });
                xml_escape(&mut run, font);
                run.push('"');
            }
            run.push_str("/>");
        }
        let color = p.get(0x181).and_then(rgb).unwrap_or(0xFFFFFF);
        let _ = write!(run, "<w:color w:val=\"{color:06X}\"/><w:sz w:val=\"{}\"/></w:rPr>", size.clamp(2., 3276.) as u32);
        o.push_str("<wps:txbx><w:txbxContent>");
        for r in rows {
            let _ = write!(o, "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/><w:jc w:val=\"center\"/></w:pPr><w:r>{run}<w:t xml:space=\"preserve\">");
            xml_escape(o, r);
            o.push_str("</w:t></w:r></w:p>");
        }
        o.push_str("</w:txbxContent></wps:txbx><wps:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\"/></wps:wsp>");
        return;
    }
    o.push_str(&art::geometry(s.kind, p));
    let open = matches!(s.kind, 19 | 20 | 32..=40);
    if p.flag(0x1BF, 0x10).unwrap_or(!open && s.kind != 75) && !open {
        o.push_str(&art::fill(p, &rgb, 0xFFFFFF));
    } else {
        o.push_str("<a:noFill/>");
    }
    let _ = write!(o, "{}</wps:spPr>", outline(s));
    if let Some(t) = text() {
        let _ = write!(o, "<wps:txbx><w:txbxContent>{t}</w:txbxContent></wps:txbx>");
    }
    body(o, p);
    o.push_str("</wps:wsp>");
}

/// Everything of the anchor that goes before the graphic itself.
pub(crate) fn anchor(x: &mut String, rpr: &str, place: &Place, s: &Shape, (w, h): (i64, i64), swapped: bool, id: usize) {
    let p = &s.props;
    let f = place.flags;
    let wrap = f >> 5 & 15;
    let behind = p.flag(0x3BF, 0x20).unwrap_or(f & 0x4000 != 0);
    let gap = |id, d: u32| p.get(id).unwrap_or(d).min(1_584 * 12_700);
    let _ = write!(
        x,
        "<w:r>{rpr}<w:drawing><wp:anchor distT=\"{}\" distB=\"{}\" distL=\"{}\" distR=\"{}\" simplePos=\"0\" relativeHeight=\"{id}\" behindDoc=\"{}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/>",
        gap(0x385, 0),
        gap(0x387, 0),
        gap(0x384, 114_300),
        gap(0x386, 114_300),
        behind as u8
    );
    // The rectangle is of the shape already turned, around the same centre.
    let (cx, cy) = (if swapped { (h - w) / 2 } else { 0 }, if swapped { (w - h) / 2 } else { 0 });
    let axes = [
        ("positionH", p.get(0x390).unwrap_or((f >> 1 & 3) as u32), ["margin", "page", "column", "character"], p.get(0x38F), ["left", "center", "right", "inside", "outside"], place.rect[0] + cx),
        ("positionV", p.get(0x392).unwrap_or((f >> 3 & 3) as u32), ["margin", "page", "paragraph", "line"], p.get(0x391), ["top", "center", "bottom", "inside", "outside"], place.rect[1] + cy),
    ];
    for (tag, from, names, align, aligns, offset) in axes {
        let _ = write!(x, "<wp:{tag} relativeFrom=\"{}\">", names[from.min(3) as usize]);
        match align.and_then(|a| aligns.get((a as usize).wrapping_sub(1))) {
            Some(a) => { let _ = write!(x, "<wp:align>{a}</wp:align>"); }
            None => { let _ = write!(x, "<wp:posOffset>{offset}</wp:posOffset>"); }
        }
        let _ = write!(x, "</wp:{tag}>");
    }
    let _ = write!(x, "<wp:extent cx=\"{w}\" cy=\"{h}\"/>");
    let side = ["bothSides", "left", "right", "largest"][(f >> 9 & 3) as usize];
    let polygon = "<wp:wrapPolygon edited=\"0\"><wp:start x=\"0\" y=\"0\"/><wp:lineTo x=\"0\" y=\"21600\"/><wp:lineTo x=\"21600\" y=\"21600\"/><wp:lineTo x=\"21600\" y=\"0\"/><wp:lineTo x=\"0\" y=\"0\"/></wp:wrapPolygon>";
    let _ = match wrap {
        1 => write!(x, "<wp:wrapTopAndBottom/>"),
        3 => write!(x, "<wp:wrapNone/>"),
        4 => write!(x, "<wp:wrapTight wrapText=\"{side}\">{polygon}</wp:wrapTight>"),
        5 => write!(x, "<wp:wrapThrough wrapText=\"{side}\">{polygon}</wp:wrapThrough>"),
        _ => write!(x, "<wp:wrapSquare wrapText=\"{side}\"/>"),
    };
    named(x, p, id);
}
/// Whether the shape anchored at that character goes as one more letter of the text: it is then
/// the result of a field `SHAPE`.
pub(crate) fn in_line(text: &[u16], at: usize) -> bool {
    let before = &text[at.saturating_sub(64).min(text.len())..at.min(text.len())];
    let Some((0x14, code)) = before.split_last() else { return false };
    let begin = code.iter().rposition(|c| *c == 0x13).map_or(code.len(), |i| i + 1);
    String::from_utf16_lossy(&code[begin..]).split_whitespace().next() == Some("SHAPE")
}
/// The name and the description of a shape.
fn named(x: &mut String, p: &Props, id: usize) {
    let _ = write!(x, "<wp:docPr {}/><wp:cNvGraphicFramePr/>", identity(p, id, ooxml::word("Forma")));
}
/// The attributes that say which one it is. `usual`: its name if it has none.
pub(crate) fn identity(p: &Props, id: usize, usual: &str) -> String {
    let x = &mut format!("id=\"{id}\" name=\"");
    let name = utf16(p.data(0x380));
    let name = name.trim_end_matches('\0');
    xml_escape(x, if name.is_empty() { usual } else { name });
    let alt = utf16(p.data(0x381));
    let alt = alt.trim_end_matches('\0');
    if !alt.is_empty() {
        x.push_str("\" descr=\"");
        xml_escape(x, alt);
    }
    x.push('"');
    std::mem::take(x)
}

/// Margins and vertical place of the text of a shape.
fn body(o: &mut String, p: &Props) {
    let m = |id, d: u32| p.get(id).unwrap_or(d).min(20_116_800);
    let anchor = match p.get(0x87).unwrap_or(0) {
        1 | 4 => "ctr",
        2 | 5 => "b",
        _ => "t",
    };
    let vertical = match p.get(0x88).unwrap_or(0) {
        1 | 3 | 5 => " vert=\"vert\"",
        2 => " vert=\"vert270\"",
        _ => "",
    };
    let _ = write!(o, "<wps:bodyPr{vertical} wrap=\"{}\" lIns=\"{}\" tIns=\"{}\" rIns=\"{}\" bIns=\"{}\" anchor=\"{anchor}\">", if p.get(0x85) == Some(2) { "none" } else { "square" }, m(0x81, 91_440), m(0x82, 45_720), m(0x83, 91_440), m(0x84, 45_720));
    o.push_str(if p.flag(0xBF, 2) == Some(true) { "<a:spAutoFit/>" } else { "<a:noAutofit/>" });
    o.push_str("</wps:bodyPr>");
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_shape_field_keeps_its_shape_in_line() {
        let at = |t: &str| {
            let v: Vec<u16> = t.encode_utf16().collect();
            super::in_line(&v, v.iter().position(|c| *c == 8).unwrap())
        };
        assert!(at("a\u{13} SHAPE  \\* MERGEFORMAT \u{14}\u{8}\u{1}\u{15}"));
        assert!(!at("a\u{8}\u{1}") && !at("\u{8}") && !at("\u{13} PAGE \u{14}\u{8}") && !at("\u{13} SHAPE \u{14}1\u{8}"));
    }
}

//! Floating shapes of an RTF (`\shp`, `\shpgrp`): pictures, text boxes and figures with their
//! place. Their properties are those of OfficeArt by name, and are written as those of a .doc.
use super::*;
use crate::art::{self, Props};
use crate::doc::drawing;

const TWIP: i64 = 635;
/// Shapes inside groups inside groups.
const MAX_LEVEL: usize = 16;
const MAX_SHAPES: usize = 20_000;
const MAX_PROPS: usize = 256;
/// The furthest a place inside a group may be, for its EMU to be written in 32 bits.
const MAX_UNIT: i64 = 1_500_000;
const MAX_VALUE: usize = 1 << 20;
/// The longest name of a font: it is written in every line.
const MAX_FONT: usize = 64;
/// Lines of the words of all the shapes with their own paragraph and format, and the letters these take.
const MAX_LINES: usize = 10_000;
const MAX_WORDS: usize = 4 << 20;

/// Properties with a number, and theirs in OfficeArt.
const NUMBERS: [(&str, u16); 61] = [
    ("gtextSize", 0xC3),
    ("pictureContrast", 0x108), ("pictureBrightness", 0x109),
    ("rotation", 4), ("dxTextLeft", 0x81), ("dyTextTop", 0x82), ("dxTextRight", 0x83), ("dyTextBottom", 0x84), ("WrapText", 0x85), ("anchorText", 0x87), ("txflTextFlow", 0x88),
    ("cropFromTop", 0x100), ("cropFromBottom", 0x101), ("cropFromLeft", 0x102), ("cropFromRight", 0x103),
    ("geoLeft", 0x140), ("geoTop", 0x141), ("geoRight", 0x142), ("geoBottom", 0x143),
    ("adjustValue", 0x147), ("adjust2Value", 0x148), ("adjust3Value", 0x149), ("adjust4Value", 0x14A), ("adjust5Value", 0x14B), ("adjust6Value", 0x14C), ("adjust7Value", 0x14D), ("adjust8Value", 0x14E),
    ("fillType", 0x180), ("fillColor", 0x181), ("fillOpacity", 0x182), ("fillBackColor", 0x183), ("fillBackOpacity", 0x184), ("fillAngle", 0x18B), ("fillFocus", 0x18C),
    ("lineColor", 0x1C0), ("lineOpacity", 0x1C1), ("lineWidth", 0x1CB), ("lineDashing", 0x1CE), ("lineStartArrowhead", 0x1D0), ("lineEndArrowhead", 0x1D1), ("lineStartArrowWidth", 0x1D2), ("lineStartArrowLength", 0x1D3), ("lineEndArrowWidth", 0x1D4), ("lineEndArrowLength", 0x1D5),
    ("dxWrapDistLeft", 0x384), ("dyWrapDistTop", 0x385), ("dxWrapDistRight", 0x386), ("dyWrapDistBottom", 0x387), ("posh", 0x38F), ("posrelh", 0x390), ("posv", 0x391), ("posrelv", 0x392),
    ("shapeType", KIND), ("groupLeft", GROUP), ("groupTop", GROUP + 1), ("groupRight", GROUP + 2), ("groupBottom", GROUP + 3), ("relLeft", INSIDE), ("relTop", INSIDE + 1), ("relRight", INSIDE + 2), ("relBottom", INSIDE + 3),
];
/// Not in OfficeArt with a number of their own.
const KIND: u16 = 0x4000;
const GROUP: u16 = 0x4010;
const INSIDE: u16 = 0x4020;
const FLIP: u16 = 0x4030;
/// Yes or no: the property of flags and the bit.
const FLAGS: [(&str, u16, u32); 9] = [("fFilled", 0x1BF, 0x10), ("fLine", 0x1FF, 8), ("fHidden", 0x3BF, 2), ("fBehindDocument", 0x3BF, 0x20), ("fFitShapeToText", 0xBF, 2), ("fFlipH", FLIP, 0x40), ("fFlipV", FLIP, 0x80), ("fRelFlipH", FLIP, 0x40), ("fRelFlipV", FLIP, 0x80)];
const TEXTS: [(&str, u16); 4] = [("gtextUNICODE", 0xC0), ("gtextFont", 0xC5), ("wzName", 0x380), ("wzDescription", 0x381)];

/// A shape being read.
#[derive(Default)]
pub(super) struct Shp {
    /// Left, top, right and bottom, in twips.
    rect: [i64; 4],
    /// As in a .doc: what it is placed from, how the text goes around and whether it is behind.
    flags: u16,
    props: Vec<(u16, u32, Vec<u8>)>,
    /// Relationship, name and size of its picture.
    pub picture: Option<(String, String, i64, i64)>,
    pub text: Option<String>,
    group: bool,
    /// Its number in the document.
    number: usize,
    /// What a group has inside, already written, and as far as it goes, in its units.
    inside: String,
    reach: Option<[i64; 4]>,
}
impl Shp {
    /// As one of a .doc.
    fn shape<'a>(&self, props: Props<'a>) -> art::Shape<'a> {
        let kind = match self.number(KIND) {
            _ if self.picture.is_some() => 75,
            Some(75) | None => 202,
            Some(k) => k.clamp(0, 4095) as u16,
        };
        let flags = [0x40, 0x80].into_iter().filter(|b| props.flag(FLIP, *b) == Some(true)).sum();
        art::Shape { kind, flags, props, ..Default::default() }
    }
    /// A group takes one of its shapes, in its place among the others.
    fn take(&mut self, s: &Shp, props: Props) {
        // The units may be any: these are as large as they can be written.
        let place = s.four(INSIDE).unwrap_or(s.rect).map(|v| v.clamp(-MAX_UNIT, MAX_UNIT));
        let place = [place[0].min(place[2]), place[1].min(place[3]), place[0].max(place[2]), place[1].max(place[3])];
        let r = self.reach.unwrap_or(place);
        self.reach = Some([r[0].min(place[0]), r[1].min(place[1]), r[2].max(place[2]), r[3].max(place[3])]);
        let shape = s.shape(props);
        let (degrees, at) = upright(&shape, place.map(|v| v * TWIP));
        s.drawn(&mut self.inside, &shape, at, degrees, false);
    }
    /// The units of a group: those it says or, if it does not, its own place or what is inside.
    fn units(&self) -> [i64; 4] {
        let ok = |u: &[i64; 4]| u[2] > u[0] && u[3] > u[1];
        self.four(GROUP).map(|u| u.map(|v| v.clamp(-MAX_UNIT, MAX_UNIT))).filter(ok).or(Some(self.rect).filter(ok)).or(self.reach).unwrap_or_default()
    }
    /// Writes it, and says which kind of graphic it is. `top`: it is not inside a group.
    fn drawn(&self, o: &mut String, shape: &art::Shape, at: [i64; 4], degrees: f64, top: bool) -> &'static str {
        let xfrm = drawing::frame(shape, at, degrees);
        if self.group {
            let u = self.units().map(|v| v * TWIP);
            let (tag, names) = if top { ("wpg:wgp", drawing::GROUP_NAMES) } else { ("wpg:grpSp", "") };
            // The one outside has its name in the anchor.
            let name = if top { String::new() } else { format!("<wpg:cNvPr {}/>", drawing::identity(&shape.props, self.number, ooxml::word("Grupo"))) };
            let _ = write!(o, "<{tag}{names}>{name}<wpg:cNvGrpSpPr/><wpg:grpSpPr>{xfrm}<a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{}\" cy=\"{}\"/></a:xfrm></wpg:grpSpPr>{}</{tag}>", u[0], u[1], (u[2] - u[0]).max(1), (u[3] - u[1]).max(1), self.inside);
            return "microsoft.com/office/word/2010/wordprocessingGroup";
        }
        let xfrm = xfrm + "</a:xfrm>";
        if let Some((id, name, ..)) = &self.picture {
            drawing::picture_of(o, self.number, name, id, shape, &xfrm);
            return "openxmlformats.org/drawingml/2006/picture";
        }
        drawing::graphic(o, self.number, shape, &xfrm, (at[2], at[3]), top, &mut || self.text.clone());
        "microsoft.com/office/word/2010/wordprocessingShape"
    }
    fn number(&self, id: u16) -> Option<i64> {
        self.props.iter().rev().find(|p| p.0 == id).map(|p| p.1 as i32 as i64)
    }
    fn words(&self, id: u16) -> String {
        let mut t = self.props.iter().rev().find(|p| p.0 == id).map(|p| utf16(&p.2)).unwrap_or_default();
        t.truncate(t.trim_end_matches('\0').len());
        t
    }
    /// `gtextUNICODE` as the text of a shape that is not fontwork. `used` is what those before took:
    /// past the most there may be, the text goes on in one line and without format.
    fn plain_words(&self, used: &mut (usize, usize)) -> Option<String> {
        let text = self.words(0xC0);
        if text.trim().is_empty() {
            return None;
        }
        let mut format = String::new();
        let font = self.words(0xC5);
        if !font.is_empty() && font.chars().count() <= MAX_FONT {
            format.push_str("<w:rFonts");
            for k in ["ascii", "hAnsi", "cs"] {
                let _ = write!(format, " w:{k}=\"");
                xml_escape(&mut format, &font);
                format.push('"');
            }
            format.push_str("/>");
        }
        // In points, with 16 bits of fraction.
        if let Some(v) = self.number(0xC3).map(|v| v * 2 / 65_536).filter(|v| (2..=3276).contains(v)) {
            let _ = write!(format, "<w:sz w:val=\"{v}\"/>");
        }
        let mut o = String::new();
        let breaks = ['\n', '\r', '\u{b}'];
        let mut rest = Some(text.as_str());
        while let Some(t) = rest.filter(|_| used.0 < MAX_LINES && used.1 < MAX_WORDS) {
            let (line, after) = t.split_once(breaks).map_or((t, None), |(a, b)| (a, Some(b)));
            let from = o.len();
            let _ = write!(o, "<w:p><w:r><w:rPr>{format}</w:rPr><w:t xml:space=\"preserve\">");
            xml_escape(&mut o, line);
            o.push_str("</w:t></w:r></w:p>");
            *used = (used.0 + 1, used.1 + o.len() - from);
            rest = after;
        }
        if let Some(t) = rest {
            o.push_str("<w:p><w:r><w:t xml:space=\"preserve\">");
            xml_escape(&mut o, &t.replace(breaks, " "));
            o.push_str("</w:t></w:r></w:p>");
        }
        Some(o)
    }
    fn four(&self, id: u16) -> Option<[i64; 4]> {
        Some([self.number(id)?, self.number(id + 1)?, self.number(id + 2)?, self.number(id + 3)?])
    }
    pub fn word(&mut self, w: &str, v: i32) {
        let v64 = (v as i64).clamp(-31_680, 31_680);
        let bits = |f: &mut u16, at: u16, mask: u16, v: i32| *f = *f & !(mask << at) | (v.clamp(0, mask as i32) as u16) << at;
        let f = &mut self.flags;
        match w {
            "shpleft" => self.rect[0] = v64,
            "shptop" => self.rect[1] = v64,
            "shpright" => self.rect[2] = v64,
            "shpbottom" => self.rect[3] = v64,
            "shpbxmargin" => bits(f, 1, 3, 0),
            "shpbxpage" => bits(f, 1, 3, 1),
            "shpbxcolumn" => bits(f, 1, 3, 2),
            "shpbymargin" => bits(f, 3, 3, 0),
            "shpbypage" => bits(f, 3, 3, 1),
            "shpbypara" => bits(f, 3, 3, 2),
            "shpwr" => bits(f, 5, 15, v),
            "shpwrk" => bits(f, 9, 3, v),
            "shpfblwtxt" => bits(f, 14, 1, v),
            _ => {}
        }
    }
    pub fn property(&mut self, name: &str, value: &str) {
        if self.props.len() >= MAX_PROPS {
            return;
        }
        let number = || value.trim().parse::<i64>().ok().map(|v| v.clamp(i32::MIN as i64, u32::MAX as i64) as u32);
        if let Some((_, id)) = NUMBERS.iter().find(|n| n.0 == name) {
            self.props.extend(number().map(|v| (*id, v, vec![])));
        } else if let Some((_, id, bit)) = FLAGS.iter().find(|n| n.0 == name) {
            let no = number() == Some(0);
            // Said of the group, it does not undo what the shape says of itself.
            if !no || !name.starts_with("fRel") {
                self.props.push((*id, bit << 16 | if no { 0 } else { *bit }, vec![]));
            }
        } else if let Some((_, id)) = TEXTS.iter().find(|n| n.0 == name) {
            self.props.push((*id, 0, value.encode_utf16().flat_map(u16::to_le_bytes).collect()));
        } else if name == "pVertices" || name == "pSegmentInfo" {
            // `size;count;item;item…`, where a point is `(x,y)`.
            let mut parts = value.split(';').skip(2);
            let points = name == "pVertices";
            let mut d = vec![0; 6];
            let mut n = 0u16;
            for p in parts.by_ref().take(u16::MAX as usize) {
                let mut p = p.trim_matches(['(', ')', ' ']).split(',').map(|v| v.trim().parse::<i32>().unwrap_or(0));
                if points {
                    let (x, y) = (p.next().unwrap_or(0), p.next().unwrap_or(0));
                    d.extend([x, y].iter().flat_map(|v| v.to_le_bytes()));
                } else {
                    d.extend((p.next().unwrap_or(0) as u16).to_le_bytes());
                }
                n += 1;
            }
            d[..2].copy_from_slice(&n.to_le_bytes());
            d[2..4].copy_from_slice(&n.to_le_bytes());
            d[4..6].copy_from_slice(&(if points { 8u16 } else { 2 }).to_le_bytes());
            self.props.push((if points { 0x145 } else { 0x146 }, d.len() as u32, d));
        }
    }
}

impl Reader<'_> {
    pub(super) fn open_shape(&mut self, group: bool) {
        self.state.dest = Dest::Shape;
        if self.state.opened != Opened::Nothing {
            return;
        }
        if self.shapes.len() >= MAX_LEVEL || self.shape_count >= MAX_SHAPES {
            self.state.dest = Dest::Skip;
            return self.warn("el documento tiene demasiadas formas: no se ven todas");
        }
        self.shape_count += 1;
        self.state.opened = Opened::Shape;
        // Without saying anything, square and from the column and the paragraph.
        self.shapes.push(Shp { flags: 2 << 1 | 2 << 3 | 2 << 5, group, number: 100_000 + self.shape_count, ..Shp::default() });
    }
    /// A word inside a shape.
    pub(super) fn shape_word(&mut self, w: &str, v: i32) {
        let free = self.state.opened == Opened::Nothing;
        match w {
            "shp" | "shpgrp" => self.open_shape(w == "shpgrp"),
            "shprslt" => self.state.dest = Dest::Skip,
            "shptxt" if free => self.new_story(StoryKind::TextBox, Opened::TextBox),
            "pict" if free => self.start_picture(),
            "sp" if free => {
                self.state.opened = Opened::Property;
                self.property = Default::default();
            }
            "sn" => self.state.dest = Dest::ShapeName,
            "sv" => self.state.dest = Dest::ShapeValue,
            _ => {
                if let Some(s) = self.shapes.last_mut() {
                    s.word(w, v);
                }
            }
        }
    }
    pub(super) fn shape_char(&mut self, name: bool, c: char) {
        let (n, v) = &mut self.property;
        let (s, max) = if name { (n, 64) } else { (v, MAX_VALUE) };
        if s.len() < max {
            s.push(c);
        }
    }
    pub(super) fn end_property(&mut self) {
        let (n, v) = std::mem::take(&mut self.property);
        if let Some(s) = self.shapes.last_mut() {
            s.property(n.trim(), &v);
        }
    }
    /// The end of a shape, already out of its group of braces.
    pub(super) fn end_shape(&mut self) {
        let Some(mut s) = self.shapes.pop() else { return };
        if self.extra_data.in_background {
            if let Some(c) = s.number(0x181).filter(|_| self.shapes.is_empty()) {
                self.extra_data.background = Some(((c & 255) << 16 | c & 0xFF00 | c >> 16 & 255) as u32);
            }
            return;
        }
        // LibreOffice writes so what is in its shapes: words only, and one format for them all.
        if s.text.is_none() && s.picture.is_none() && !s.group && !matches!(s.number(KIND), Some(75 | 136)) {
            s.text = s.plain_words(&mut self.shape_words);
        }
        if s.group && self.story().kind == StoryKind::TextBox {
            return;
        }
        // Word does not have shapes inside a text box: they go as part of the text.
        if self.story().kind == StoryKind::TextBox {
            if let Some((id, _, w, h)) = s.picture {
                let n = self.media.len();
                self.push_run(self.state.chars, |o| o.push_str(&output::drawing(n, &id, w, h, "", "", "")));
            }
            if let Some(t) = s.text {
                self.story().after.push_str(&t);
            }
            return;
        }
        let mut props = Props::default();
        for (id, v, d) in &s.props {
            props.set(*id, *v, d);
        }
        // A picture that is not here, and a group with nothing in it.
        let empty = if s.group { s.inside.is_empty() } else { s.picture.is_none() && s.text.is_none() && matches!(s.number(KIND), None | Some(75 | 202)) };
        let hidden = props.flag(0x3BF, 2) == Some(true);
        if empty {
            return;
        }
        if let Some(g) = self.shapes.last_mut().filter(|g| g.group) {
            if !hidden {
                g.take(&s, props);
            }
            return;
        }
        if hidden && s.number(KIND) == Some(136) {
            return;
        }
        if s.number(KIND) == Some(136) && s.picture.is_none() && s.text.is_none() && !s.words(0xC0).is_empty() && self.stories.len() < 3 {
            let x = label(&s, self.shape_count, &props, &s.words(0xC0), &s.words(0xC5), s.words(0x380).contains("WaterMark"));
            return self.element(&x);
        }
        let mut rect = s.rect.map(|v| v * TWIP);
        if let Some((_, _, w, h)) = s.picture.as_ref().filter(|_| rect[2] <= rect[0] || rect[3] <= rect[1]) {
            (rect[2], rect[3]) = (rect[0] + w, rect[1] + h);
        }
        let shape = s.shape(props);
        let (degrees, [_, _, w, h]) = upright(&shape, rect);
        let swapped = art::turned(shape.props.get(4)).1;
        let mut o = String::new();
        drawing::anchor(&mut o, "", &drawing::Place { shape: 0, rect, flags: s.flags }, &shape, (w, h), swapped, s.number);
        if hidden {
            o = o.replacen("<wp:docPr ", "<wp:docPr hidden=\"1\" ", 1);
        }
        let mut body = String::new();
        let uri = s.drawn(&mut body, &shape, [0, 0, w, h], degrees, true);
        let _ = write!(o, "<a:graphic><a:graphicData uri=\"http://schemas.{uri}\">{body}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>");
        self.flush_text();
        self.push_run(self.state.chars, |x| x.push_str(&o));
    }
}

/// How much it is turned, and its place without turning it: a rectangle is of the shape already
/// turned, around the same centre. Left, top, width and height.
fn upright(s: &art::Shape, r: [i64; 4]) -> (f64, [i64; 4]) {
    let (w, h) = ((r[2] - r[0]).max(0), (r[3] - r[1]).max(0));
    match art::turned(s.props.get(4)) {
        (d, true) => (d, [r[0] + (w - h) / 2, r[1] + (h - w) / 2, h, w]),
        (d, false) => (d, [r[0], r[1], w, h]),
    }
}

fn utf16(b: &[u8]) -> String {
    String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
}

/// Text that is a shape, as Word keeps it.
fn label(s: &Shp, n: usize, props: &Props, text: &str, font: &str, watermark: bool) -> String {
    let (w, h) = ((s.rect[2] - s.rect[0]).max(20) as f64 / 20., (s.rect[3] - s.rect[1]).max(20) as f64 / 20.);
    let (degrees, swapped) = art::turned(props.get(4));
    let (w, h, x, y) = if swapped { (h, w, (w - h) / 2., (h - w) / 2.) } else { (w, h, 0., 0.) };
    let mut style = format!("position:absolute;width:{w:.1}pt;height:{h:.1}pt");
    if degrees > 0.01 {
        let _ = write!(style, ";rotation:{degrees:.2}");
    }
    let from = |id, usual: u16| s.number(id).unwrap_or((s.flags >> usual & 3) as i64).clamp(0, 3) as usize;
    let sides = [("horizontal", "left", ["margin", "page", "text", "char"][from(0x390, 1)], ["left", "center", "right"], s.number(0x38F), s.rect[0] as f64 / 20. + x), ("vertical", "top", ["margin", "page", "text", "line"][from(0x392, 3)], ["top", "center", "bottom"], s.number(0x391), s.rect[1] as f64 / 20. + y)];
    for (axis, side, rel, names, align, at) in sides {
        let _ = match align.and_then(|a| names.get((a as usize).wrapping_sub(1))) {
            Some(a) => write!(style, ";mso-position-{axis}:{a}"),
            None => write!(style, ";margin-{side}:{at:.1}pt"),
        };
        let _ = write!(style, ";mso-position-{axis}-relative:{rel}");
    }
    if props.flag(0x3BF, 0x20).unwrap_or(s.flags & 0x4000 != 0) {
        style.push_str(";z-index:-251657216");
    }
    let color = s.number(0x181).unwrap_or(0xFF_FFFF);
    let opacity = s.number(0x182).map_or(1., |v| v as f64 / 65_536.).clamp(0., 1.);
    let mut o = format!("<w:pict><v:shape id=\"{}{n}\" type=\"#_x0000_t136\" style=\"{style}\" o:allowincell=\"f\" fillcolor=\"#{:02X}{:02X}{:02X}\" stroked=\"f\"><v:fill opacity=\"{opacity:.2}\"/><v:textpath on=\"t\" style=\"font-family:&quot;", if watermark { "PowerPlusWaterMarkObject" } else { "Label" }, color & 255, color >> 8 & 255, color >> 16 & 255);
    xml_escape(&mut o, font);
    o.push_str("&quot;;font-size:1pt\" string=\"");
    xml_escape(&mut o, text);
    o + "\"/></v:shape></w:pict>"
}

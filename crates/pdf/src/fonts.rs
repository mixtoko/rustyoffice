//! Fonts inside the PDF: only the glyphs that are used.
use crate::{compressed, content::Content, n, Writer};
use render::Face;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;
use swash::scale::{image, Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Command, PathData};
use swash::{tag_from_bytes, FontRef};

/// How a font is stored.
enum Class {
    /// TrueType: each code is the glyph number.
    TrueType,
    /// The others are drawn glyph by glyph, in groups of 256.
    Drawn { order: Vec<u16>, codes: HashMap<u16, (usize, u8)> },
}
pub struct Font {
    face: Arc<Face>,
    class: Class,
    used: BTreeMap<u16, String>,
    /// Glyphs that already have their text in `used`: asked once per letter.
    with_text: Vec<bool>,
    /// Advance per glyph; negative until looked up.
    widths: Vec<f32>,
    /// Reserved objects: one per group.
    pub objects: Vec<usize>,
}

/// Code of a glyph: two bytes, or one in the fonts that are drawn.
pub struct Code(u16, bool);
impl Code {
    /// In hexadecimal: once per letter.
    #[inline]
    pub fn write(&self, s: &mut Content) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let of = |shift: u32| HEX[(self.0 >> shift & 15) as usize];
        if self.1 {
            s.put(&[of(12), of(8), of(4), of(0)]);
        } else {
            s.put(&[of(4), of(0)]);
        }
    }
}

fn table<'a>(f: &FontRef<'a>, t: &[u8; 4]) -> Option<&'a [u8]> {
    f.table(tag_from_bytes(t)).filter(|t| !t.is_empty())
}
const COLOR_TABLES: [&[u8; 4]; 4] = [b"COLR", b"CBDT", b"sbix", b"SVG "];

impl Font {
    /// With `redrawn`, nothing of the font itself goes in the file: which glyphs it has, their
    /// numbers and their widths tell the letters of the document it was made for.
    pub fn fresh(c: &Arc<Face>, w: &mut Writer, redrawn: bool) -> Font {
        let f = c.font();
        let tt = [b"glyf", b"loca", b"head", b"hhea", b"hmtx", b"maxp"].iter().all(|t| table(&f, t).is_some());
        let class = if !redrawn && tt && table(&f, b"fvar").is_none() && COLOR_TABLES.iter().all(|t| table(&f, t).is_none()) { Class::TrueType } else { Class::Drawn { order: vec![], codes: HashMap::new() } };
        let objects = if matches!(class, Class::TrueType) { vec![w.reserve()] } else { vec![] };
        Font { face: c.clone(), class, used: BTreeMap::new(), with_text: vec![], widths: vec![], objects }
    }
    pub fn drawn(&self) -> bool {
        matches!(self.class, Class::Drawn { .. })
    }
    pub fn face(&self) -> &Face {
        &self.face
    }
    /// Whether it is known already what a glyph says.
    #[inline]
    pub fn has_text(&self, g: u16) -> bool {
        self.with_text.get(g as usize).copied().unwrap_or(false)
    }
    /// Records that a glyph is used. Returns its group and its code.
    pub fn use_glyphs(&mut self, g: u16, text: &str, w: &mut Writer) -> (usize, Code) {
        let i = g as usize;
        if !self.has_text(g) {
            let t = self.used.entry(g).or_default();
            if t.is_empty() {
                t.push_str(text);
            }
            if !t.is_empty() {
                if self.with_text.len() <= i {
                    self.with_text.resize(i + 1, false);
                }
                self.with_text[i] = true;
            }
        }
        match &mut self.class {
            Class::TrueType => (0, Code(g, true)),
            Class::Drawn { order, codes } => {
                let (k, c) = *codes.entry(g).or_insert_with(|| {
                    order.push(g);
                    ((order.len() - 1) / 256, ((order.len() - 1) % 256) as u8)
                });
                while self.objects.len() <= k {
                    self.objects.push(w.reserve());
                }
                (k, Code(c as u16, false))
            }
        }
    }
    /// The text a glyph stands for in the whole file: that of its first use.
    pub fn says(&self, g: u16) -> &str {
        self.used.get(&g).map_or("", |t| t)
    }
    /// Advance in ems.
    pub fn width(&mut self, g: u16) -> f32 {
        let i = g as usize;
        if let Some(a) = self.widths.get(i).filter(|a| **a >= 0.) {
            return *a;
        }
        let c = &self.face;
        let f = c.font();
        let coords: Vec<_> = f.variations().normalized_coords(c.variations()).collect();
        let m = f.glyph_metrics(&coords);
        let a = (m.advance_width(g) / f.metrics(&[]).units_per_em.max(1) as f32 * 1000.).round() / 1000.;
        if self.widths.len() <= i {
            self.widths.resize(i + 1, -1.);
        }
        // A negative advance (odd fonts) is just recomputed each time, with the same result.
        self.widths[i] = a;
        a
    }
    pub fn write(&mut self, w: &mut Writer) {
        match &self.class {
            Class::TrueType => self.truetype(w),
            Class::Drawn { order, .. } => {
                let order = order.clone();
                for (k, g) in order.chunks(256).enumerate() {
                    self.kind3(k, g, w);
                }
            }
        }
    }
    fn truetype(&mut self, w: &mut Writer) {
        let f = self.face.font();
        let used: Vec<u16> = self.used.keys().copied().collect();
        let data = crop(&f, &used, None);
        let file = w.stream(&format!("/Length1 {}", data.len()), &data);
        let m = f.metrics(&[]);
        let k = 1000. / m.units_per_em.max(1) as f32;
        // Prefixed name: it is a subset of the font.
        let mut p = self.face.key;
        let pre: String = (0..6).map(|_| { let c = (b'A' + (p % 26) as u8) as char; p /= 26; c }).collect();
        let family: String = self.face.family.chars().filter(char::is_ascii_alphanumeric).collect();
        // Its style too: readers that edit the PDF tell the fonts of a family apart by it.
        let at = f.attributes();
        let (bold, italic) = (at.weight().0 >= 600, at.style() != swash::Style::Normal);
        let style = ["", "-Bold", "-Italic", "-BoldItalic"][usize::from(bold) + 2 * usize::from(italic)];
        let name = format!("{pre}+{}{style}", if family.is_empty() { "Fuente" } else { &family });
        let (flags, slant, stem) = (if italic { 68 } else { 4 }, if italic { -12 } else { 0 }, if bold { 140 } else { 80 });
        let desc = w.object(&format!(
            "<</Type/FontDescriptor/FontName/{name}/Flags {flags}/FontBBox[{} {} {} {}]/ItalicAngle {slant}/Ascent {}/Descent {}/CapHeight {}/StemV {stem}/FontFile2 {file} 0 R>>",
            -500, n(-m.descent * k), 1500, n(m.ascent * k), n(m.ascent * k), n(-m.descent * k), n(m.cap_height * k)
        ));
        let mut widths = String::new();
        for g in &used {
            let a = self.width(*g) * 1000.;
            let _ = write!(widths, "{g}[{}]", n(a));
        }
        let cid = w.object(&format!("<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor {desc} 0 R/CIDToGIDMap/Identity/DW 0/W[{widths}]>>"));
        let uni = unicode(self.used.iter().map(|(g, t)| (format!("{g:04X}"), t.as_str())), 2, w);
        w.set(self.objects[0], &format!("<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H/DescendantFonts[{cid} 0 R]/ToUnicode {uni} 0 R>>"));
    }
    fn kind3(&mut self, k: usize, glyphs: &[u16], w: &mut Writer) {
        let mut cx = ScaleContext::new();
        let (mut procs, mut dxf, mut widths, mut images) = (String::new(), String::new(), String::new(), String::new());
        for (i, g) in glyphs.iter().enumerate() {
            let a = self.width(*g) * 1000.;
            let _ = write!(widths, "{} ", n(a));
            let _ = write!(dxf, "/g{i}");
            let c = &self.face;
            let color = COLOR_TABLES.iter().any(|t| table(&c.font(), t).is_some());
            let mut s = String::new();
            if color {
                const T: f32 = 160.;
                let mut e = cx.builder(c.font()).size(T).build();
                let im = Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit)]).render(&mut e, *g);
                if let Some(im) = im.filter(|i| i.content == image::Content::Color && i.placement.width > 0 && i.placement.height > 0) {
                    let p = im.placement;
                    let o = w.image_rgba(p.width, p.height, &im.data, None);
                    let _ = write!(images, "/i{i} {o} 0 R");
                    let z = 1000. / T;
                    let _ = write!(s, "{} 0 d0 q {} 0 0 {} {} {} cm /i{i} Do Q", n(a), n(p.width as f32 * z), n(p.height as f32 * z), n(p.left as f32 * z), n((p.top as f32 - p.height as f32) * z));
                }
            }
            if s.is_empty() {
                let mut e = cx.builder(c.font()).size(1000.).hint(false).variations(c.variations()).build();
                let _ = write!(s, "{} 0 -1000 -1000 3000 2000 d1 ", n(a));
                if let Some(o) = e.scale_outline(*g) {
                    path(&mut s, o.path().commands());
                    s += if c.fake_bold { "40 w B" } else { "f" };
                }
            }
            let o = w.stream("", s.as_bytes());
            let _ = write!(procs, "/g{i} {o} 0 R");
        }
        let uni = unicode(glyphs.iter().enumerate().map(|(i, g)| (format!("{i:02X}"), self.used[g].as_str())), 1, w);
        w.set(
            self.objects[k],
            &format!(
                "<</Type/Font/Subtype/Type3/FontBBox[-1000 -1000 3000 2000]/FontMatrix[.001 0 0 .001 0 0]/CharProcs<<{procs}>>/Encoding<</Type/Encoding/Differences[0{dxf}]>>/FirstChar 0/LastChar {}/Widths[{widths}]/Resources<</XObject<<{images}>>>>/ToUnicode {uni} 0 R>>",
                glyphs.len() - 1
            ),
        );
    }
}

/// A font to type with, whole for the letters of the Windows code page: one byte each. `None` if it
/// lacks some, or it may not go in a document that is changed.
pub fn to_type(face: &Face, w: &mut Writer) -> Option<usize> {
    let f = face.font();
    let whole = [b"glyf", b"loca", b"head", b"hhea", b"hmtx", b"maxp"].iter().all(|t| table(&f, t).is_some()) && table(&f, b"fvar").is_none();
    // Installable, or editable once it is in the document.
    let allowed = table(&f, b"OS/2").is_none_or(|t| matches!(u16_at(t, 8) & 15, 0 | 8));
    if !whole || !allowed {
        return None;
    }
    let map = f.charmap();
    let (mut chars, mut widths) = (BTreeMap::new(), String::new());
    let (m, glyphs) = (f.metrics(&[]), f.glyph_metrics(&[]));
    let k = 1000. / m.units_per_em.max(1) as f32;
    for code in 0x20..=0xFFu8 {
        let c = crate::forms::windows(code);
        let g = c.map_or(0, |c| map.map(c));
        // A space that does not break the line and a hyphen that is not seen may be missing.
        if g == 0 && c.is_some_and(|c| !matches!(c, '\u{A0}' | '\u{AD}')) {
            return None;
        }
        if let Some(c) = c.filter(|_| g != 0) {
            chars.insert(c as u16, g);
        }
        let _ = write!(widths, "{} ", n(if g == 0 { 0. } else { glyphs.advance_width(g) * k }));
    }
    let used: Vec<u16> = chars.values().copied().collect();
    let data = crop(&f, &used, Some(charmap(&chars)));
    let file = w.stream(&format!("/Length1 {}", data.len()), &data);
    let family: String = face.family.chars().filter(char::is_ascii_alphanumeric).collect();
    let name = format!("ROFORM+{family}");
    let desc = w.object(&format!(
        "<</Type/FontDescriptor/FontName/{name}/Flags 32/FontBBox[-500 {} 1500 {}]/ItalicAngle 0/Ascent {}/Descent {}/CapHeight {}/StemV 80/FontFile2 {file} 0 R>>",
        n(-m.descent * k), n(m.ascent * k), n(m.ascent * k), n(-m.descent * k), n(m.cap_height * k)
    ));
    Some(w.object(&format!("<</Type/Font/Subtype/TrueType/BaseFont/{name}/Encoding/WinAnsiEncoding/FirstChar 32/LastChar 255/Widths[{}]/FontDescriptor {desc} 0 R>>", widths.trim_end())))
}

/// A `cmap` with these characters (Windows, Unicode): each one is a segment.
fn charmap(chars: &BTreeMap<u16, u16>) -> Vec<u8> {
    let all: Vec<(u16, u16)> = chars.iter().map(|(c, g)| (*c, g.wrapping_sub(*c))).chain([(0xFFFF, 1)]).collect();
    let count = all.len() as u16;
    let log = count.ilog2() as u16;
    let search = 2 << log;
    // How many tables, its platform, encoding and offset (four bytes); its format, length and language.
    let mut o = vec![0, 1, 3, 1, 0, 12, 4, 16 + 8 * count, 0, 2 * count, search, log, 2 * count - search];
    o.extend(all.iter().map(|s| s.0));
    o.push(0);
    o.extend(all.iter().map(|s| s.0));
    o.extend(all.iter().map(|s| s.1));
    o.extend(all.iter().map(|_| 0));
    o.into_iter().flat_map(u16::to_be_bytes).collect()
}

fn path(s: &mut String, v: impl Iterator<Item = Command>) {
    let (mut x, mut y) = (0f32, 0f32);
    for c in v {
        match c {
            Command::MoveTo(p) => {
                let _ = write!(s, "{} {} m ", n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::LineTo(p) => {
                let _ = write!(s, "{} {} l ", n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::QuadTo(c, p) => {
                let t = |a: f32, b: f32| a + (b - a) * 2. / 3.;
                let _ = write!(s, "{} {} {} {} {} {} c ", n(t(x, c.x)), n(t(y, c.y)), n(t(p.x, c.x)), n(t(p.y, c.y)), n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::CurveTo(a, b, p) => {
                let _ = write!(s, "{} {} {} {} {} {} c ", n(a.x), n(a.y), n(b.x), n(b.y), n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::Close => s.push_str("h "),
        }
    }
}

/// The letters of a character that is several of them together, as the texts of other PDFs have: some viewers
/// do not find `final` where it is said with one.
fn apart(c: char) -> &'static str {
    match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        _ => "",
    }
}
/// Which text each code stands for, so it can be searched and copied.
fn unicode<'a>(v: impl Iterator<Item = (String, &'a str)>, bytes: usize, w: &mut Writer) -> usize {
    let end = "F".repeat(bytes * 2);
    let mut s = format!("/CIDInit/ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def /CMapName/Adobe-Identity-UCS def /CMapType 2 def 1 begincodespacerange <{}><{end}> endcodespacerange\n", "0".repeat(bytes * 2));
    let v: Vec<_> = v.filter(|x| !x.1.is_empty()).collect();
    for g in v.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", g.len());
        for (c, t) in g {
            let whole: String;
            let t = if t.chars().any(|c| !apart(c).is_empty()) {
                whole = t.chars().map(|c| if apart(c).is_empty() { c.to_string() } else { apart(c).to_string() }).collect();
                &whole
            } else {
                *t
            };
            let h: String = t.encode_utf16().take(32).map(|u| format!("{u:04X}")).collect();
            let _ = writeln!(s, "<{c}><{h}>");
        }
        s += "endbfchar\n";
    }
    s += "endcmap CMapName currentdict/CMap defineresource pop end end";
    let z = compressed(s.as_bytes());
    w.finish_stream("/Filter/FlateDecode", &z)
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}
/// The font with the same glyph numbers and without the outlines of those not used.
/// `chars`: its table of characters.
fn crop(f: &FontRef, used: &[u16], chars: Option<Vec<u8>>) -> Vec<u8> {
    let t = |n: &[u8; 4]| table(f, n).unwrap_or(&[]);
    let (glyf, loca, mut head) = (t(b"glyf"), t(b"loca"), t(b"head").to_vec());
    let len = u16_at(&head, 50) == 1;
    let num = u16_at(t(b"maxp"), 4) as usize;
    let position = |g: usize| if len { u32_at(loca, g * 4) as usize } else { u16_at(loca, g * 2) as usize * 2 };
    let drawing = |g: usize| if g < num { glyf.get(position(g)..position(g + 1)).unwrap_or(&[]) } else { &[] };
    // Composite glyphs pull in their components.
    let mut all_items: BTreeSet<usize> = [0].into();
    let mut queue: Vec<usize> = used.iter().map(|g| *g as usize).collect();
    while let Some(g) = queue.pop() {
        if !all_items.insert(g) && g != 0 {
            continue;
        }
        let d = drawing(g);
        if d.len() < 10 || (u16_at(d, 0) as i16) >= 0 {
            continue;
        }
        let mut i = 10;
        while i + 4 <= d.len() {
            let b = u16_at(d, i);
            let part = u16_at(d, i + 2) as usize;
            if !all_items.contains(&part) {
                queue.push(part);
            }
            i += 4 + if b & 1 != 0 { 4 } else { 2 } + if b & 8 != 0 { 2 } else if b & 0x40 != 0 { 4 } else if b & 0x80 != 0 { 8 } else { 0 };
            if b & 0x20 == 0 {
                break;
            }
        }
    }
    let (mut g2, mut l2) = (vec![], Vec::with_capacity(num * 4 + 4));
    for g in 0..num {
        l2.extend((g2.len() as u32).to_be_bytes());
        if all_items.contains(&g) {
            g2.extend_from_slice(drawing(g));
            g2.resize(g2.len().next_multiple_of(4), 0);
        }
    }
    l2.extend((g2.len() as u32).to_be_bytes());
    // Without outlines, as when only spaces are used, the table is still needed.
    if g2.is_empty() {
        g2.resize(4, 0);
    }
    if head.len() >= 54 {
        head[8..12].fill(0);
        head[50..52].copy_from_slice(&1u16.to_be_bytes());
    }
    let mut v: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"cvt ", t(b"cvt ").to_vec()), (b"fpgm", t(b"fpgm").to_vec()), (b"glyf", g2), (b"head", head), (b"hhea", t(b"hhea").to_vec()), (b"hmtx", t(b"hmtx").to_vec()), (b"loca", l2), (b"maxp", t(b"maxp").to_vec()), (b"prep", t(b"prep").to_vec())];
    v.insert(0, (b"cmap", chars.unwrap_or_default()));
    v.retain(|x| !x.1.is_empty());
    let sum = |b: &[u8]| b.chunks(4).fold(0u32, |s, c| {
        let mut x = [0; 4];
        x[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(x))
    });
    let k = v.len() as u16;
    let pot = 1u16 << k.ilog2();
    let mut o = vec![0, 1, 0, 0];
    for x in [k, pot * 16, k.ilog2() as u16, (k - pot) * 16] {
        o.extend(x.to_be_bytes());
    }
    let mut pos = 12 + v.len() * 16;
    let mut head_offset = 0;
    for (n, d) in &v {
        if *n == b"head" {
            head_offset = pos;
        }
        o.extend_from_slice(*n);
        o.extend(sum(d).to_be_bytes());
        o.extend((pos as u32).to_be_bytes());
        o.extend((d.len() as u32).to_be_bytes());
        pos += d.len().next_multiple_of(4);
    }
    for (_, d) in &v {
        o.extend_from_slice(d);
        o.resize(o.len().next_multiple_of(4), 0);
    }
    let total = 0xB1B0AFBAu32.wrapping_sub(sum(&o));
    if let Some(c) = o.get_mut(head_offset + 8..head_offset + 12) {
        c.copy_from_slice(&total.to_be_bytes());
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{create_with, Options, Page};
    use render::Fonts;

    /// What is written with the character of a ligature says its letters: in a font that goes in the file, and in
    /// one that is drawn.
    #[test]
    fn a_ligature_says_its_letters() {
        let square = fontfile::Outline { contours: vec![[(0., 0.), (500., 0.), (500., 500.), (0., 500.)].map(|(x, y)| fontfile::Point { x, y, on: true }).to_vec()] };
        let own = |c: u32| {
            let n = fontfile::NewFont { family: "x".into(), bold: false, italic: false, units: 1000, ascent: 0.8, descent: 0.2, gap: 0., glyphs: vec![(Default::default(), 0.5), (square.clone(), 0.5)], chars: [(c, 1)].into(), ligatures: vec![] };
            Fonts::embedded(n.build().unwrap(), "x", false, false, None).unwrap()
        };
        for (c, said) in [('\u{FB01}', "00660069"), ('\u{FB04}', "00660066006C"), ('\u{E9}', "00E9")] {
            for only_seen in [false, true] {
                let mut fonts = Fonts::default();
                let mut p = Page { width: 200., height: 100., ..Default::default() };
                p.commands.push(render::Command::Text { x: 10., y: 40., size: 12., color: 0, shape: fonts.shape_text(&own(c as u32), &c.to_string()), rotation: 0. });
                let (_, streams) = crate::tags_tests::read(&create_with(&[p], &Options { only_seen, ..Default::default() }, &Default::default()).unwrap());
                let code = if only_seen { "00" } else { "0001" };
                assert!(streams.iter().any(|s| s.contains(&format!("<{code}><{said}>"))), "{c} {only_seen}: {streams:?}");
            }
        }
    }
    /// A font of which only spaces are used has no outlines: it keeps the table for them, or some
    /// readers do not open it. Its spaces are still text, that is found and copied.
    #[test]
    fn a_font_of_which_only_spaces_are_used() {
        let b = fontfile::rebuild(fontfile::samples::space_and_square(), "Invented", false, false, &mut 1_000_000).unwrap();
        let f = FontRef::from_index(&b, 0).unwrap();
        let (space, square) = (f.charmap().map(' '), f.charmap().map('A'));
        assert_eq!((space, square), (1, 2));
        for (used, empty) in [(vec![], true), (vec![space], true), (vec![space, square], false)] {
            let small = crop(&f, &used, None);
            let r = FontRef::from_index(&small, 0).unwrap();
            let glyf = table(&r, b"glyf").expect("the table is there");
            assert_eq!((glyf.iter().all(|b| *b == 0), glyf.len() % 4), (empty, 0), "{used:?}");
            assert_eq!(table(&r, b"loca").unwrap().iter().all(|b| *b == 0), empty);
        }
        let (own, mut fonts) = (Fonts::embedded(b.clone(), "Invented", false, false, None).unwrap(), Fonts::default());
        let mut p = Page { width: 200., height: 100., ..Default::default() };
        p.commands.push(render::Command::Text { x: 10., y: 40., size: 12., color: 0, shape: fonts.shape_text(&own, "  "), rotation: 0. });
        let (_, streams) = crate::tags_tests::read(&create_with(&[p], &Options::default(), &Default::default()).unwrap());
        assert!(streams.iter().any(|s| s.contains("<0001><0020>")), "it says that they are spaces");
        assert!(streams.iter().any(|s| s.contains("00010001")), "and they are written: {streams:?}");
    }
}

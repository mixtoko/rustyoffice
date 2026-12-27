//! PowerPoint 97-2003 (.ppt) to PPTX: slides with their OfficeArt shapes (position,
//! size, fill, line), text with basic styling, images from the `Pictures` stream, backgrounds,
//! masters, notes, tables and transitions. Animations are not read, and of an embedded object only
//! its picture is seen.
use crate::art;
use crate::cfb::Cfb;
use crate::reading::{i32_, u16_, u32_};
use crate::{ConvResult, ENCRYPTED_MSG};
use std::collections::HashMap;

mod output;
mod extras;
mod links;
mod table;

const MAX_SLIDES: usize = 5000;
const MAX_SHAPES: usize = 50_000;
/// Depth of groups inside groups.
const MAX_LEVEL: usize = 16;
/// EMU per master unit (576 per inch).
const EMU: f64 = 914_400.0 / 576.0;

/// Translates a .ppt into PPTX in memory.
pub fn to_pptx(b: &[u8]) -> ConvResult {
    let c = Cfb::open(b)?;
    let w = c.stream("PowerPoint Document").ok_or("No es una presentación de PowerPoint.")?;
    let user = c.stream("Current User");
    let photos = c.stream("Pictures");
    let d = read(&w, user.as_deref(), photos.as_deref().unwrap_or(&[]))?;
    output::pptx(&d)
}

/// `headerToken` of the current user: of an encrypted file, and of one that is not.
const ENCRYPTED_TOKEN: u32 = 0xF3D1_C4DF;
pub(crate) const CLEAR_TOKEN: u32 = 0xE391_C05F;
/// `CryptSession10Container`: the encryption header.
pub(crate) const CRYPT_SESSION: u16 = 0x2F14;

/// Is it encrypted? The current user or the last edit says so.
pub(crate) fn encrypted(c: &Cfb) -> bool {
    let Some(u) = c.stream("Current User") else { return false };
    if u32_(&u, 12) == ENCRYPTED_TOKEN {
        return true;
    }
    let Some(w) = c.stream("PowerPoint Document") else { return false };
    let p = u32_(&u, 16) as usize;
    // SoftMaker leaves a reference to an object that is not there in files without a password.
    let index = Index::read(&w, p);
    index.session.is_some_and(|s| index.objects.contains_key(&s))
}

/// Position of the last edit, from the current user.
pub(crate) fn last_edit(c: &Cfb) -> Option<usize> {
    c.stream("Current User").map(|u| u32_(&u, 16) as usize)
}

/// Object with the encryption header, from the data of a `UserEditAtom`.
fn session(edit: &[u8]) -> Option<u32> {
    Some(u32_(edit, 28)).filter(|&s| edit.len() >= 32 && s != 0)
}

/// The persist objects of the file, from its last edit backwards: the newest wins.
#[derive(Default)]
pub(crate) struct Index {
    pub objects: HashMap<u32, u32>,
    /// The `UserEditAtom`s of an encrypted file.
    pub edits: Vec<usize>,
    pub session: Option<u32>,
    document: Option<u32>,
}

impl Index {
    pub fn read(w: &[u8], mut p: usize) -> Index {
        let mut x = Index::default();
        // Each entry takes four bytes, and no two directories of a good file share them: a broken
        // one can point every edit to the same directory.
        let mut budget = w.len() / 4;
        for _ in 0..256 {
            let Some((_, 0x0FF5, d)) = record(w, p) else { break };
            if let Some(s) = session(d) {
                x.session.get_or_insert(s);
                x.edits.push(p);
            }
            x.document.get_or_insert(u32_(d, 16));
            if let Some((_, 0x1772, dir)) = record(w, u32_(d, 12) as usize) {
                let mut i = 0;
                while i + 4 <= dir.len() {
                    let e = u32_(dir, i);
                    let (id, n) = (e & 0xF_FFFF, (e >> 20) as usize);
                    let Some(left) = budget.checked_sub(1 + n) else { return x };
                    budget = left;
                    for k in 0..n {
                        let o = u32_(dir, i + 4 + 4 * k);
                        x.objects.entry(id + k as u32).or_insert(o);
                    }
                    i += 4 + 4 * n;
                }
            }
            let before = u32_(d, 8) as usize;
            if before == 0 || before >= p {
                break;
            }
            p = before;
        }
        x
    }
    fn object<'a>(&self, w: &'a [u8], id: u32) -> Option<(u16, u16, &'a [u8])> {
        self.objects.get(&id).and_then(|&o| record(w, o as usize))
    }
    /// Contents of the `DocumentContainer`.
    fn document<'a>(&self, w: &'a [u8]) -> Option<&'a [u8]> {
        self.object(w, self.document?).filter(|r| r.1 == 0x03E8).map(|r| r.2)
    }
}

/// The password to modify, as it was typed: `ModifyPasswordAtom` ([MS-PPT] 2.4.7), in what
/// PowerPoint 2002 and later keep of the document.
pub(crate) fn modify_password(c: &Cfb) -> Option<String> {
    const MODIFY_PASSWORD: u16 = 3;
    const MAX_BYTES: usize = 510;
    let w = c.stream("PowerPoint Document")?;
    let index = Index::read(&w, last_edit(c)?);
    let lists = children(index.document(&w)?).filter(|r| r.1 == 0x07D0).flat_map(|r| children(r.2)).filter(|r| r.1 == 0x1388);
    let mut kept = lists.filter_map(|r| extras::tag(r.2, "___PPT10"));
    let text = kept.find_map(|d| children(d).find(|r| r.1 == 0x0FBA && r.0 == MODIFY_PASSWORD))?.2;
    Some(crate::reading::utf16(&text[..text.len().min(MAX_BYTES)])).filter(|s| !s.is_empty())
}

/// Positions in `Pictures` of the pictures the document has.
pub(crate) fn picture_places(w: &[u8], i: &Index) -> Vec<u32> {
    let store = i.document(w).and_then(|d| child(d, 0x040B)).and_then(|g| child(g, 0xF000)).and_then(|g| child(g, 0xF001));
    store.map_or(vec![], |s| children(s).filter(|h| h.1 == 0xF007 && h.2.len() >= 36).map(|h| u32_(h.2, 28)).collect())
}

/// Record at `p`: version and instance, type and data (clipped to what is there).
pub(crate) fn record(w: &[u8], p: usize) -> Option<(u16, u16, &[u8])> {
    let header = w.get(p..p.checked_add(8)?)?;
    let len = u32_(header, 4) as usize;
    let begin = p + 8;
    let end = begin.saturating_add(len).min(w.len());
    Some((u16_(header, 0), u16_(header, 2), &w[begin..end]))
}

/// Consecutive records of a container: (instance, type, data).
pub(crate) struct Children<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> Iterator for Children<'a> {
    type Item = (u16, u16, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let (vi, t, d) = record(self.b, self.p)?;
        self.p = self.p.saturating_add(8 + u32_(self.b, self.p + 4) as usize);
        Some((vi >> 4, t, d))
    }
}
pub(crate) fn children(b: &[u8]) -> Children<'_> {
    Children { b, p: 0 }
}
pub(crate) fn child(b: &[u8], kind: u16) -> Option<&[u8]> {
    children(b).find(|h| h.1 == kind).map(|h| h.2)
}

/// Paragraph properties (TextPFException); `None` = not specified.
#[derive(Clone, Default, Debug)]
pub(crate) struct Pf {
    pub bullet: Option<bool>,
    pub bullet_font: Option<bool>,
    pub own_bullet_color: Option<bool>,
    pub own_bullet_size: Option<bool>,
    pub character: Option<u16>,
    pub font: Option<u16>,
    pub size: Option<i16>,
    pub color: Option<u32>,
    pub align: Option<u16>,
    pub line_spacing: Option<i16>,
    pub before: Option<i16>,
    pub after: Option<i16>,
    pub margin: Option<i16>,
    pub indent: Option<i16>,
}

/// Character properties (TextCFException).
#[derive(Clone, Default, Debug)]
pub(crate) struct Cf {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub font: Option<u16>,
    pub size: Option<u16>,
    /// Colour in OfficeArtCOLORREF form (bit 0x08 of the high byte: from the scheme).
    pub color: Option<u32>,
    pub pos: Option<i16>,
    /// Which of the entries of the text's `StyleTextProp9Atom` this span has.
    pub extra: Option<u8>,
}

macro_rules! over {
    ($a:expr, $b:expr, $($c:ident),*) => {{ $( if $b.$c.is_some() { $a.$c = $b.$c; } )* }};
}
impl Pf {
    fn overlay(&mut self, o: &Pf) {
        over!(self, o, bullet, bullet_font, own_bullet_color, own_bullet_size, character, font, size, color, align, line_spacing, before, after, margin, indent);
    }
}
impl Cf {
    fn overlay(&mut self, o: &Cf) {
        over!(self, o, bold, italic, underline, font, size, color, pos, extra);
    }
}

/// ColorIndexStruct colour (r, g, b, index) converted to OfficeArtCOLORREF form.
fn index_color(v: u32) -> Option<u32> {
    match v >> 24 {
        0xFE => Some(v & 0xFF_FFFF),
        i @ 0..=7 => Some(0x0800_0000 | i),
        _ => None,
    }
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}
impl Reader<'_> {
    fn u16(&mut self) -> u16 {
        let v = u16_(self.b, self.p);
        self.p += 2;
        v
    }
    fn u32(&mut self) -> u32 {
        let v = u32_(self.b, self.p);
        self.p += 4;
        v
    }
    fn outside(&self) -> bool {
        self.p > self.b.len()
    }
    fn pf(&mut self) -> Pf {
        let m = self.u32();
        let mut f = Pf::default();
        if m & 0xF != 0 {
            let v = self.u16();
            let on = |b: u32, k: u16| (m & b != 0).then_some(v & k != 0);
            f.bullet = on(1, 1);
            f.bullet_font = on(2, 2);
            f.own_bullet_color = on(4, 4);
            f.own_bullet_size = on(8, 8);
        }
        if m & 0x80 != 0 {
            f.character = Some(self.u16());
        }
        if m & 0x10 != 0 {
            f.font = Some(self.u16());
        }
        if m & 0x40 != 0 {
            f.size = Some(self.u16() as i16);
        }
        if m & 0x20 != 0 {
            f.color = index_color(self.u32());
        }
        if m & 0x800 != 0 {
            f.align = Some(self.u16());
        }
        if m & 0x1000 != 0 {
            f.line_spacing = Some(self.u16() as i16);
        }
        if m & 0x2000 != 0 {
            f.before = Some(self.u16() as i16);
        }
        if m & 0x4000 != 0 {
            f.after = Some(self.u16() as i16);
        }
        if m & 0x100 != 0 {
            f.margin = Some(self.u16() as i16);
        }
        if m & 0x400 != 0 {
            f.indent = Some(self.u16() as i16);
        }
        if m & 0x8000 != 0 {
            self.p += 2;
        }
        if m & 0x10_0000 != 0 {
            let n = self.u16() as usize;
            self.p += 4 * n;
        }
        if m & 0x1_0000 != 0 {
            self.p += 2;
        }
        if m & 0xE_0000 != 0 {
            self.p += 2;
        }
        if m & 0x20_0000 != 0 {
            self.p += 2;
        }
        f
    }
    fn cf(&mut self) -> Cf {
        let m = self.u32();
        let mut f = Cf::default();
        if m & 0x0000_FFFF & !0x0000_C140 != 0 || m & 0x3C00 != 0 {
            let v = self.u16();
            let on = |b: u32, k: u16| (m & b != 0).then_some(v & k != 0);
            f.bold = on(1, 1);
            f.italic = on(2, 2);
            f.underline = on(4, 4);
            f.extra = (m & 0x3C00 != 0).then_some((v >> 10 & 0xF) as u8);
        }
        if m & 0x1_0000 != 0 {
            f.font = Some(self.u16());
        }
        for b in [0x20_0000, 0x40_0000, 0x80_0000] {
            if m & b != 0 {
                self.p += 2;
            }
        }
        if m & 0x2_0000 != 0 {
            f.size = Some(self.u16());
        }
        if m & 0x4_0000 != 0 {
            f.color = index_color(self.u32());
        }
        if m & 0x8_0000 != 0 {
            f.pos = Some(self.u16() as i16);
        }
        f
    }
}

/// Master styles by text type (0..9) and level (0..5).
pub(crate) type Styles = Vec<[Option<(Pf, Cf)>; 5]>;

fn empty_styles() -> Styles {
    vec![Default::default(); 9]
}

fn read_style(e: &mut Styles, inst: u16, d: &[u8]) {
    let Some(t) = e.get_mut(inst as usize) else { return };
    let mut l = Reader { b: d, p: 0 };
    let n = l.u16().min(5);
    for k in 0..n as usize {
        let level = if inst >= 5 { l.u16() as usize } else { k };
        let pf = l.pf();
        let cf = l.cf();
        if l.outside() {
            break;
        }
        if let Some(x) = t.get_mut(level) {
            *x = Some((pf, cf));
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Text {
    pub kind: u32,
    pub chars: Vec<u16>,
    /// Paragraph spans: characters, level and properties.
    pub pf: Vec<(u32, u16, Pf)>,
    pub cf: Vec<(u32, Cf)>,
    /// Language spans: characters and tag.
    pub languages: Vec<(u32, Option<&'static str>)>,
    /// Fields (slide number, date) by position.
    pub fields: Vec<(u32, &'static str)>,
    /// Margin and indent of each level in this text.
    pub ruler: [(Option<i16>, Option<i16>); 5],
    /// Numbering of its paragraphs: from which character, scheme and first number.
    pub numbers: Vec<(u32, Option<(u16, u16)>)>,
    /// What a click does on some of its characters: from which one, until which one.
    pub links: Vec<(u32, u32, links::Click)>,
}

/// Text of a sequence of records (text box or text list of the outline).
fn texts<'a>(regs: impl Iterator<Item = (u16, u16, &'a [u8])>) -> Vec<Text> {
    let mut v: Vec<Text> = vec![];
    let mut click = None;
    for (i, t, d) in regs {
        match t {
            0x0FF2 => click = links::click(i, d),
            0x0FDF => {
                if let (Some(c), Some(x)) = (click.take(), v.last_mut()) {
                    x.links.push((u32_(d, 0), u32_(d, 4), c));
                }
            }
            0x0F9F => v.push(Text { kind: u32_(d, 0), ..Default::default() }),
            0x0FA0 | 0x0FA8 => {
                if let Some(x) = v.last_mut() {
                    x.chars = if t == 0x0FA0 { d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() } else { d.iter().map(|&c| c as u16).collect() };
                }
            }
            0x0FA1 => {
                if let Some(x) = v.last_mut() {
                    text_style(x, d);
                }
            }
            0x0FAA => {
                if let Some(x) = v.last_mut() {
                    x.languages = extras::languages(d);
                }
            }
            0x0FA6 => {
                if let Some(x) = v.last_mut() {
                    x.ruler = extras::ruler(d);
                }
            }
            0x0FD8 | 0x0FF7..=0x0FFA => {
                if let Some(x) = v.last_mut() {
                    x.fields.push((u32_(d, if t == 0x0FF7 { 4 } else { 0 }), match t {
                        0x0FD8 => "slidenum",
                        0x0FF7 => "datetime",
                        0x0FF8 => extras::DATE,
                        0x0FF9 => extras::HEADER,
                        _ => extras::FOOTER,
                    }));
                }
            }
            _ => {}
        }
    }
    v
}

fn text_style(x: &mut Text, d: &[u8]) {
    let total = x.chars.len() as u32 + 1;
    let mut l = Reader { b: d, p: 0 };
    let mut n = 0;
    while n < total && !l.outside() && l.p < d.len() {
        let c = l.u32();
        let level = l.u16();
        let pf = l.pf();
        if c == 0 || l.outside() {
            break;
        }
        x.pf.push((c, level.min(4), pf));
        n = n.saturating_add(c);
    }
    let mut n = 0;
    while n < total && l.p < d.len() {
        let c = l.u32();
        let cf = l.cf();
        if c == 0 || l.outside() {
            break;
        }
        x.cf.push((c, cf));
        n = n.saturating_add(c);
    }
}

#[derive(Clone, Default)]
pub(crate) enum Fill<'a> {
    #[default]
    Nothing,
    Color(u32),
    /// One of the store, and whether it is repeated.
    Image(u32, bool),
    /// The same with a picture of its own.
    Own(&'a [u8], bool),
    Gradient(art::Props<'a>),
    Pattern(art::Props<'a>),
}

#[derive(Clone, Default)]
pub(crate) struct Shape<'a> {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub kind: u16,
    pub flips: (bool, bool),
    pub rotation: i32,
    pub fill: Fill<'a>,
    /// Line colour and width (EMU).
    pub line: Option<(u32, i64)>,
    pub image: Option<u32>,
    pub text: Option<Text>,
    pub placeholder: Option<u8>,
    pub anchor: u32,
    pub margins: [i64; 4],
    pub no_wrap: bool,
    /// What the shape says of itself: its outline, crop and line ends come from here.
    pub art: art::Props<'a>,
    pub table: Option<Box<table::Table<'a>>>,
    pub click: Option<links::Click>,
}

/// OfficeArt properties in use; not specified = `None`.
#[derive(Clone, Copy, Default)]
struct Props {
    fill_type: Option<u32>,
    fill_color_val: Option<u32>,
    fill_image: Option<u32>,
    fill: Option<bool>,
    line_color: Option<u32>,
    line_width: Option<u32>,
    line: Option<bool>,
    image: Option<u32>,
    rotation: Option<i32>,
    margins: [Option<u32>; 4],
    fitting: Option<u32>,
    anchor: Option<u32>,
}
impl Props {
    fn read(&mut self, n: u16, d: &[u8]) {
        for k in 0..n as usize {
            let i = k * 6;
            if i + 6 > d.len() {
                break;
            }
            let id = u16_(d, i) & 0x3FFF;
            let v = u32_(d, i + 2);
            match id {
                0x0004 => self.rotation = Some(v as i32),
                0x0081..=0x0084 => self.margins[(id - 0x81) as usize] = Some(v),
                0x0085 => self.fitting = Some(v),
                0x0087 => self.anchor = Some(v),
                0x0104 => self.image = Some(v),
                0x0180 => self.fill_type = Some(v),
                0x0181 => self.fill_color_val = Some(v),
                0x0186 => self.fill_image = Some(v),
                0x01BF if v & 0x10_0000 != 0 => self.fill = Some(v & 0x10 != 0),
                0x01C0 => self.line_color = Some(v),
                0x01CB => self.line_width = Some(v),
                0x01FF if v & 0x8_0000 != 0 => self.line = Some(v & 0x8 != 0),
                _ => {}
            }
        }
    }
}

pub(crate) struct Master<'a> {
    pub id: u32,
    /// That of the title slides.
    pub title: bool,
    pub styles: Styles,
    pub outline: [u32; 8],
    pub shapes: Vec<Shape<'a>>,
    pub background: Fill<'a>,
}

pub(crate) struct Slide<'a> {
    pub master: usize,
    pub outline: [u32; 8],
    pub shapes: Vec<Shape<'a>>,
    /// Date, footer and slide number: they are in the master and the slide says which ones it has.
    pub footers: Vec<Shape<'a>>,
    pub background: Option<Fill<'a>>,
    pub hidden: bool,
    pub show_master: bool,
    pub notes: String,
    pub comments: Vec<links::Comment>,
    /// `SSSlideInfoAtom`: how the slide comes in and when it leaves.
    pub show: &'a [u8],
}

pub(crate) struct Doc<'a> {
    pub width: i64,
    pub height: i64,
    pub fonts: Vec<String>,
    /// Images in the store: (position in `Pictures`, image embedded in the FBSE).
    pub blips: Vec<(u32, &'a [u8])>,
    pub photos: &'a [u8],
    pub masters: Vec<Master<'a>>,
    pub slides: Vec<Slide<'a>>,
    /// Address and place inside it of each link.
    pub links: HashMap<u32, (String, String)>,
    /// Position of each slide by its identifier.
    pub places: HashMap<u32, usize>,
    pub warnings: Vec<String>,
    /// Language of the text that does not say its own.
    pub language: Option<&'static str>,
}

const SCHEME: [u32; 8] = [0xFFFFFF, 0x000000, 0x808080, 0x000000, 0xBBE0E3, 0x333399, 0x009999, 0x99CC00];

fn outline(c: &[u8]) -> Option<[u32; 8]> {
    let d = children(c).find(|h| h.1 == 0x07F0 && h.0 == 1)?.2;
    if d.len() < 32 {
        return None;
    }
    let mut e = [0; 8];
    for (k, x) in e.iter_mut().enumerate() {
        let v = u32_(d, k * 4);
        *x = ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF);
    }
    Some(e)
}

/// OfficeArtCOLORREF colour to RGB (0xRRGGBB) using the slide's scheme.
pub(crate) fn rgb(v: u32, e: &[u32; 8]) -> Option<u32> {
    let f = v >> 24;
    if f & 0x08 != 0 {
        return e.get((v & 0xFF) as usize).copied();
    }
    if f & 0x10 != 0 {
        return None;
    }
    Some(((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF))
}

fn warning(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

fn read<'a>(w: &'a [u8], user: Option<&[u8]>, photos: &'a [u8]) -> Result<Doc<'a>, String> {
    // Object directory: from the last edit backwards; the newest wins.
    let mut edit = user.map(|u| u32_(u, 16) as usize).filter(|&p| matches!(record(w, p), Some((_, 0x0FF5, _))));
    if user.is_some_and(|u| u32_(u, 12) == ENCRYPTED_TOKEN) {
        return Err(ENCRYPTED_MSG.into());
    }
    if edit.is_none() {
        // No valid current user: the last edit found in the stream.
        let mut p = 0;
        for _ in 0..1_000_000 {
            let Some((_, t, d)) = record(w, p) else { break };
            if t == 0x0FF5 {
                edit = Some(p);
            }
            p = p.saturating_add(8 + d.len());
        }
    }
    let index = Index::read(w, edit.ok_or("La presentación está dañada: no se encuentra su índice.")?);
    if index.session.is_some_and(|s| index.objects.contains_key(&s)) {
        return Err(ENCRYPTED_MSG.into());
    }
    let obj = |id: u32| index.object(w, id);
    let Some(document_atom) = index.document(w) else {
        return Err("La presentación está dañada o es de una versión anterior a PowerPoint 97.".into());
    };
    let mut d = Doc { width: 9_144_000, height: 6_858_000, fonts: vec![], blips: vec![], photos, masters: vec![], slides: vec![], links: links::addresses(document_atom), places: HashMap::new(), warnings: vec![], language: None };
    if let Some(a) = child(document_atom, 0x03E9) {
        let (x, y) = (i32_(a, 0) as i64, i32_(a, 4) as i64);
        if (100..=1_000_000).contains(&x) && (100..=1_000_000).contains(&y) {
            d.width = (x as f64 * EMU) as i64;
            d.height = (y as f64 * EMU) as i64;
        }
    }
    let mut base = empty_styles();
    if let Some(env) = child(document_atom, 0x03F2) {
        if let Some(f) = child(env, 0x07D5) {
            d.fonts = children(f).filter(|h| h.1 == 0x0FB7).map(|h| crate::reading::utf16(&h.2[..h.2.len().min(64)]).trim_end_matches('\0').split('\0').next().unwrap_or("").to_string()).collect();
        }
        d.language = child(env, 0x0FA9).and_then(|x| extras::language(&mut Reader { b: x, p: 0 }));
        for (i, t, x) in children(env) {
            if t == 0x0FA3 {
                read_style(&mut base, i, x);
            }
        }
    }
    let mut default = Props::default();
    if let Some(dgg) = child(document_atom, 0x040B).and_then(|g| child(g, 0xF000)) {
        for (i, t, x) in children(dgg) {
            if t == 0xF001 {
                d.blips = children(x).filter(|h| h.1 == 0xF007).map(|h| (if h.2.len() >= 36 { u32_(h.2, 28) } else { u32::MAX }, h.2)).collect();
            } else if t == 0xF00B {
                default.read(i, x);
            }
        }
    }
    // Lists of slides, masters and notes: (object, identifier, outline texts).
    let mut lists: [Vec<(u32, u32, Vec<Text>)>; 3] = Default::default();
    for (i, t, x) in children(document_atom) {
        if t != 0x0FF0 || i > 2 {
            continue;
        }
        let l = &mut lists[i as usize];
        let mut regs = children(x).peekable();
        while let Some((_, t, a)) = regs.next() {
            if t != 0x03F3 || l.len() >= MAX_SLIDES {
                continue;
            }
            let mut own_items = vec![];
            while let Some(r) = regs.next_if(|r| r.1 != 0x03F3) {
                own_items.push(r);
            }
            l.push((u32_(a, 0), u32_(a, 12), texts(own_items.into_iter())));
        }
    }
    extras::number_outline(document_atom, &mut lists[0]);
    let no_title = child(document_atom, 0x03E9).and_then(|a| a.get(37)).is_some_and(|b| *b != 0);
    let general = children(document_atom).find(|r| r.0 == 3 && r.1 == 0x0FD9).map(|r| r.2);
    let mut ctx = Context { default, warnings: vec![], shapes: 0 };
    for (obj_id, id, _) in &lists[1] {
        let Some((_, t, c)) = obj(*obj_id) else { continue };
        if t != 0x03F8 && t != 0x03EE {
            continue;
        }
        let mut styles = base.clone();
        for (i, t, x) in children(c) {
            if t == 0x0FA3 {
                read_style(&mut styles, i, x);
            }
        }
        let mut p = Master { id: *id, title: t == 0x03EE, styles, outline: outline(c).unwrap_or(SCHEME), shapes: vec![], background: Fill::Color(0xFFFFFF) };
        let (shapes, background) = ctx.drawing(c, &[], true);
        p.shapes = shapes;
        if let Some(f) = background {
            p.background = f;
        }
        d.masters.push(p);
    }
    if d.masters.is_empty() {
        d.masters.push(Master { id: 0, title: false, styles: base, outline: SCHEME, shapes: vec![], background: Fill::Color(0xFFFFFF) });
    }
    // Notes by the identifier of their slide.
    let mut notes: HashMap<u32, String> = HashMap::new();
    for (obj_id, _, txt) in &lists[2] {
        let Some((_, 0x03F0, c)) = obj(*obj_id) else { continue };
        let slide = child(c, 0x03F1).map_or(0, |a| u32_(a, 0));
        let (shapes, _) = ctx.drawing(c, txt, false);
        let t: Vec<String> = shapes.iter().filter(|f| f.placeholder == Some(0x0C) || f.text.as_ref().is_some_and(|t| t.kind == 2)).filter_map(|f| f.text.as_ref()).map(|t| plain(&t.chars)).filter(|t| !t.is_empty()).collect();
        if !t.is_empty() {
            notes.insert(slide, t.join("\n"));
        }
    }
    for (obj_id, id, txt) in &lists[0] {
        let Some((_, 0x03EE, c)) = obj(*obj_id) else {
            warning(&mut ctx.warnings, "alguna diapositiva está dañada");
            continue;
        };
        let atom = child(c, 0x03EF).unwrap_or(&[]);
        let flags = u16_(atom, 20);
        let master = d.masters.iter().position(|p| p.id == u32_(atom, 12)).unwrap_or(0);
        let scheme = if flags & 2 != 0 { None } else { outline(c) }.unwrap_or(d.masters[master].outline);
        let (shapes, background) = ctx.drawing(c, txt, true);
        let title = d.masters[master].title;
        let said = child(c, 0x0FD9).or(general.filter(|_| !title || !no_title));
        let footers = said.map_or(vec![], |h| extras::footers(h, &d.masters[master].shapes, &shapes));
        let show = child(c, 0x03F9).unwrap_or(&[]);
        let hidden = show.get(10).is_some_and(|b| b & 4 != 0);
        let added = children(c).filter(|r| r.1 == 0x1388).find_map(|r| extras::tag(r.2, "___PPT10")).unwrap_or(&[]);
        if links::is_animated(added) {
            warning(&mut ctx.warnings, "las animaciones no se leen");
        }
        d.places.insert(*id, d.slides.len());
        d.slides.push(Slide {
            master,
            outline: scheme,
            shapes,
            footers,
            background: if flags & 4 != 0 { None } else { background },
            hidden,
            show_master: flags & 1 != 0 || atom.is_empty(),
            notes: notes.remove(id).unwrap_or_default(),
            comments: links::comments(added),
            show,
        });
    }
    if ctx.shapes >= MAX_SHAPES {
        warning(&mut ctx.warnings, "la presentación tiene demasiadas formas: no se ven todas");
    }
    d.warnings = ctx.warnings;
    Ok(d)
}

fn plain(c: &[u16]) -> String {
    char::decode_utf16(c.iter().map(|&c| if c == 13 || c == 11 { 10 } else { c })).map(|c| c.unwrap_or('\u{FFFD}')).collect::<String>().trim().to_string()
}

struct Context {
    default: Props,
    warnings: Vec<String>,
    shapes: usize,
}

/// Affine transform from group coordinates to slide EMU.
#[derive(Clone, Copy)]
struct Tr {
    ox: f64,
    sx: f64,
    oy: f64,
    sy: f64,
}

impl Context {
    /// Shapes and background of the drawing of a slide, master or notes. `outline_texts`: the texts
    /// stored separately (OutlineTextRefAtom points to them).
    fn drawing<'a>(&mut self, c: &'a [u8], outline_texts: &[Text], warn: bool) -> (Vec<Shape<'a>>, Option<Fill<'a>>) {
        let mut v = vec![];
        let mut background = None;
        let Some(dg) = child(c, 0x040C).and_then(|p| child(p, 0xF002)) else { return (v, background) };
        for (_, t, x) in children(dg) {
            if t == 0xF003 {
                self.group(x, Tr { ox: 0., sx: EMU, oy: 0., sy: EMU }, outline_texts, 0, &mut v, warn);
            } else if t == 0xF004 {
                // The background shape sits loose in the drawing.
                let mut f = Shape::default();
                let mut p = self.default;
                if self.shape(x, &mut p, &mut f, None, outline_texts, warn).1 {
                    background = Some(match p.fill_type {
                        Some(2 | 3) => image_fill(&f.art, p.fill_image),
                        Some(4..=8) => Fill::Gradient(f.art),
                        Some(1) => Fill::Pattern(f.art),
                        _ => p.fill_color_val.map_or(Fill::Color(0xFFFFFF), Fill::Color),
                    });
                }
            }
        }
        (v, background)
    }

    fn group<'a>(&mut self, g: &'a [u8], tr: Tr, txt: &[Text], level: usize, v: &mut Vec<Shape<'a>>, warn: bool) {
        // A table says so in the shape that describes its group.
        let head = child(g, 0xF004).map(props).unwrap_or_default();
        if head.get(0x39F).is_some_and(|t| t & 1 != 0) {
            let mut shapes = vec![];
            self.members(g, tr, txt, level, &mut shapes, warn);
            match table::build(shapes) {
                Ok(t) => v.push(t),
                Err(shapes) => v.extend(shapes),
            }
        } else {
            self.members(g, tr, txt, level, v, warn);
        }
    }

    fn members<'a>(&mut self, g: &'a [u8], tr: Tr, txt: &[Text], level: usize, v: &mut Vec<Shape<'a>>, warn: bool) {
        if level > MAX_LEVEL {
            return;
        }
        let mut first = true;
        let mut child_tr = tr;
        for (_, t, x) in children(g) {
            if self.shapes >= MAX_SHAPES {
                return;
            }
            match t {
                0xF004 if first => {
                    // The first shape describes the group: its own rectangle and where it goes.
                    first = false;
                    let Some(r) = child(x, 0xF009) else { continue };
                    let gr = [i32_(r, 0) as f64, i32_(r, 4) as f64, i32_(r, 8) as f64, i32_(r, 12) as f64];
                    let Some(a) = anchor(x) else { continue };
                    let (gw, gh) = (gr[2] - gr[0], gr[3] - gr[1]);
                    let (kx, ky) = (if gw != 0. { (a[2] - a[0]) / gw } else { 1. }, if gh != 0. { (a[3] - a[1]) / gh } else { 1. });
                    child_tr = Tr { ox: tr.ox + tr.sx * (a[0] - gr[0] * kx), sx: tr.sx * kx, oy: tr.oy + tr.sy * (a[1] - gr[1] * ky), sy: tr.sy * ky };
                }
                0xF004 => {
                    first = false;
                    self.shapes += 1;
                    let mut f = Shape::default();
                    let mut p = self.default;
                    if self.shape(x, &mut p, &mut f, Some(child_tr), txt, warn).0 {
                        v.push(f);
                    }
                }
                0xF003 => {
                    first = false;
                    self.group(x, child_tr, txt, level + 1, v, warn);
                }
                _ => {}
            }
        }
    }

    /// Reads a shape. Returns (is it drawn?, is it the background?).
    fn shape<'a>(&mut self, x: &'a [u8], p: &mut Props, f: &mut Shape<'a>, tr: Option<Tr>, txt: &[Text], warn: bool) -> (bool, bool) {
        let mut flags = 0;
        // What the shape itself says, apart from what it inherits from the drawing.
        let mut own = Props::default();
        let mut anchor_atom = None;
        let mut numbers = None;
        for (i, t, d) in children(x) {
            match t {
                0xF00A => {
                    f.kind = i;
                    flags = u32_(d, 4);
                }
                0xF00B | 0xF122 => {
                    p.read(i, d);
                    own.read(i, d);
                    f.art.read(i, d);
                }
                0xF011 => {
                    f.click = children(d).filter(|r| r.1 == 0x0FF2).find_map(|r| links::click(r.0, r.2));
                    numbers = extras::entries(d).or(numbers);
                    if let Some(a) = child(d, 0x0BC3) {
                        f.placeholder = a.get(4).copied();
                    }
                }
                0xF00D => {
                    let mut t = texts(children(d));
                    if let Some(r) = child(d, 0x0F9E) {
                        if let Some(x) = txt.get(u32_(r, 0) as usize) {
                            t.push(x.clone());
                        }
                    }
                    f.text = t.into_iter().next();
                }
                0xF010 | 0xF00F => anchor_atom = anchor(x),
                0xF121 => f.art.read(i, d),
                _ => {}
            }
        }
        if let (Some(e), Some(t)) = (numbers, &mut f.text) {
            t.number(&e);
        }
        if flags & 0x400 != 0 {
            return (false, true);
        }
        if flags & 0x8 != 0 || flags & 0x1 != 0 {
            return (false, false);
        }
        let (Some(a), Some(tr)) = (anchor_atom, tr) else { return (false, false) };
        let (x0, y0) = (tr.ox + tr.sx * a[0], tr.oy + tr.sy * a[1]);
        let (x1, y1) = (tr.ox + tr.sx * a[2], tr.oy + tr.sy * a[3]);
        f.x = x0.min(x1) as i64;
        f.y = y0.min(y1) as i64;
        f.w = (x1 - x0).abs() as i64;
        f.h = (y1 - y0).abs() as i64;
        f.flips = (flags & 0x40 != 0, flags & 0x80 != 0);
        if let Some(g) = p.rotation {
            let degrees = (g as f64 / 65536.).rem_euclid(360.);
            // Between 45 and 135 degrees (and the opposite) the anchor is stored already rotated.
            if (45. ..135.).contains(&degrees) || (225. ..315.).contains(&degrees) {
                let (cx, cy) = (f.x + f.w / 2, f.y + f.h / 2);
                std::mem::swap(&mut f.w, &mut f.h);
                f.x = cx - f.w / 2;
                f.y = cy - f.h / 2;
            }
            f.rotation = (degrees * 60000.) as i32;
        }
        // Placeholders and text boxes are not filled unless they say so; the rest, as in OfficeArt.
        let empty = f.placeholder.is_some() || f.kind == 202 || f.kind == 75;
        let fill = own.fill.unwrap_or(!empty && p.fill.unwrap_or(true));
        let fill_kind = p.fill_type.unwrap_or(0);
        f.fill = if !fill {
            Fill::Nothing
        } else if matches!(fill_kind, 2 | 3) {
            image_fill(&f.art, p.fill_image)
        } else if fill_kind == 1 {
            Fill::Pattern(f.art.clone())
        } else if matches!(fill_kind, 4..=8) {
            Fill::Gradient(f.art.clone())
        } else {
            Fill::Color(p.fill_color_val.unwrap_or(0xFFFFFF))
        };
        if own.line.unwrap_or(!empty && p.line.unwrap_or(true)) {
            f.line = Some((p.line_color.unwrap_or(0), p.line_width.unwrap_or(9525) as i64));
        }
        // Pictures, and the embedded objects by the picture they keep of themselves.
        let object = flags & 0x10 != 0;
        if f.kind == 75 || object {
            f.image = p.image;
            if object && warn {
                warning(&mut self.warnings, if p.image.is_none() { "los objetos incrustados (OLE) no se ven" } else { "los objetos incrustados se convierten en imágenes" });
            }
        }
        letters(f);
        f.anchor = p.anchor.unwrap_or(if f.text.as_ref().is_some_and(|t| t.kind == 0 || t.kind == 6) { 1 } else { 0 });
        let m = [91440, 45720, 91440, 45720];
        for k in 0..4 {
            f.margins[k] = p.margins[k].map_or(m[k], |v| v as i64);
        }
        f.no_wrap = p.fitting == Some(2);
        (true, false)
    }
}

/// The picture of a fill: the shape may keep it instead of saying which one of the store it is.
fn image_fill<'a>(art: &art::Props<'a>, stored: Option<u32>) -> Fill<'a> {
    let tile = art.get(0x180) == Some(2);
    match art.data(0x186) {
        [] => stored.map_or(Fill::Nothing, |n| Fill::Image(n, tile)),
        own => Fill::Own(own, tile),
    }
}
/// The properties a shape carries.
fn props(x: &[u8]) -> art::Props<'_> {
    let mut p = art::Props::default();
    children(x).filter(|r| matches!(r.1, 0xF00B | 0xF121 | 0xF122)).for_each(|(i, _, d)| p.read(i, d));
    p
}

/// The letters of a WordArt are its shape: here, the text of a shape without fill or line.
fn letters(f: &mut Shape) {
    let chars: Vec<u16> = f.art.data(0xC0).chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    if chars.is_empty() || f.text.is_some() || !matches!(f.kind, 24..=31 | 136..=175) {
        return;
    }
    let rows: Vec<usize> = chars.split(|c| matches!(c, 10 | 11 | 13)).map(|r| r.len()).collect();
    let long = rows.iter().max().copied().unwrap_or(1).max(1);
    // In points, so that they fill the rectangle in either direction.
    let size = (f.h as f64 / rows.len() as f64 * 0.8).min(f.w as f64 / (0.55 * long as f64)) / 12_700.;
    let color = match &f.fill {
        Fill::Color(c) => Some(*c),
        Fill::Gradient(p) => p.get(0x181),
        _ => None,
    };
    let n = chars.len() as u32 + 1;
    let cf = Cf { size: Some(size.clamp(1., 4000.) as _), color, ..Default::default() };
    let pf = Pf { align: Some(1), bullet: Some(false), ..Default::default() };
    f.text = Some(Text { kind: 4, chars, pf: vec![(n, 0, pf)], cf: vec![(n, cf)], ..Default::default() });
    (f.kind, f.fill, f.line) = (1, Fill::Nothing, None);
    (f.anchor, f.no_wrap) = (1, true);
}

/// Anchor of a shape: [left, top, right, bottom] in the units of its group.
fn anchor(x: &[u8]) -> Option<[f64; 4]> {
    for (_, t, d) in children(x) {
        match (t, d.len()) {
            (0xF010, 8) => {
                let v = |i| u16_(d, i) as i16 as f64;
                return Some([v(2), v(0), v(4), v(6)]);
            }
            (0xF010, 16..) => {
                let v = |i| i32_(d, i) as f64;
                return Some([v(4), v(0), v(8), v(12)]);
            }
            (0xF00F, 16..) => {
                let v = |i| i32_(d, i) as f64;
                return Some([v(0), v(4), v(8), v(12)]);
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_that_share_a_directory_are_bounded() {
        let atom = |t: u16, d: &[u8]| {
            let mut v = vec![0, 0];
            v.extend_from_slice(&t.to_le_bytes());
            v.extend_from_slice(&(d.len() as u32).to_le_bytes());
            v.extend_from_slice(d);
            v
        };
        // One directory of 100 runs of 4095 objects, and 256 edits that all use it.
        let mut runs = vec![];
        for k in 0..100u32 {
            runs.extend_from_slice(&(k * 4095 + 1 | 4095 << 20).to_le_bytes());
            runs.resize(runs.len() + 4 * 4095, 0);
        }
        let mut w = atom(0, &[]);
        let dir = w.len() as u32;
        w.extend(atom(0x1772, &runs));
        let mut last = 0u32;
        for _ in 0..256 {
            let mut d = [0u8; 32];
            d[8..12].copy_from_slice(&last.to_le_bytes());
            d[12..16].copy_from_slice(&dir.to_le_bytes());
            d[28] = 1;
            last = w.len() as u32;
            w.extend(atom(0x0FF5, &d));
        }
        let x = Index::read(&w, last as usize);
        assert_eq!(x.objects.len(), 100 * 4095, "a whole directory fits");
        assert_eq!(x.edits.len(), 2, "and the second time it stops");
    }

    #[test]
    fn text_properties() {
        // Centred paragraph of 5 characters and a bold 16-point span.
        let mut d = vec![];
        d.extend(5u32.to_le_bytes());
        d.extend(0u16.to_le_bytes());
        d.extend(0x800u32.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(5u32.to_le_bytes());
        d.extend(0x2_0001u32.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(16u16.to_le_bytes());
        let mut t = Text { chars: "Hola".encode_utf16().collect(), ..Default::default() };
        text_style(&mut t, &d);
        assert_eq!(t.pf.len(), 1);
        assert_eq!(t.pf[0].2.align, Some(1));
        assert_eq!(t.cf[0].1.bold, Some(true));
        assert_eq!(t.cf[0].1.size, Some(16));
        // Scheme: index 3 of the scheme; direct RGB.
        let e = [0, 1, 2, 0x112233, 4, 5, 6, 7];
        assert_eq!(rgb(0x0800_0003, &e), Some(0x112233));
        assert_eq!(rgb(0x0033_2211, &e), Some(0x112233));
        assert_eq!(index_color(0xFE33_2211), Some(0x33_2211));
    }

    #[test]
    fn rejects_other_files() {
        assert!(to_pptx(b"hola").is_err());
        assert!(read(&[0; 64], None, &[]).is_err());
    }
}

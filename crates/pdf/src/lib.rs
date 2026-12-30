//! Writes already laid-out pages into a PDF with text that can be searched and copied.
mod archive;
mod content;
mod late;
pub mod curves;
mod options;
mod view;
pub use view::{Arrangement, Entry, PageShow, Panel, View, Zoom};
pub mod redact;
mod run;
mod fonts;
pub mod tags;
pub mod forms;
pub use tags::{Structure, Role};
pub use forms::{FormField, FieldKind};
pub use encryption::pdf as lock;
pub use options::{Quality, Images, Bookmark, Note, Options};
use render::look::{Budget, Filter};
use render::{Figure, Command, Dash, Paint};
use layout::{Page, PageList};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::io::Write as _;
#[cfg(test)]
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use content::Content;
use fonts::Font;

/// Short number for the PDF.
fn n(x: f32) -> String {
    let mut s = Content::default();
    s.digit(x);
    // Only digits, point and sign: it is always text.
    String::from_utf8(s.0).unwrap_or_default()
}
/// The way along some points, with y downwards from `h`.
fn outline(s: &mut Content, v: &[(f32, f32)], h: f32) {
    let Some(q) = v.first() else { return };
    s.digits(&[q.0, h - q.1]);
    s.push_str("m ");
    curves::trace(v, |p| match p {
        curves::Piece::Line(q) => {
            s.digits(&[q.0, h - q.1]);
            s.push_str("l ");
        }
        curves::Piece::Curve(a, b, q) => {
            s.digits(&[a.0, h - a.1, b.0, h - b.1, q.0, h - q.1]);
            s.push_str("c ");
        }
    });
}
fn compressed(b: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    // It cannot fail in memory.
    let _ = z.write_all(b);
    z.finish().unwrap_or_default()
}

#[inline(never)]
fn put_stream(o: &mut Vec<u8>, id: usize, dict: &str, b: &[u8]) {
    let _ = write!(o, "{id} 0 obj\n<<{dict}/Length {}>>\nstream\n", b.len());
    o.extend_from_slice(b);
    o.extend_from_slice(b"\nendstream\nendobj\n");
}

pub struct Writer {
    o: Vec<u8>,
    /// Where each object starts. Zero if it is only reserved.
    positions: Vec<usize>,
    /// Everything goes in greys.
    grey: bool,
    /// Strings and streams are encrypted as they are written.
    lock: Option<Arc<lock::Keys>>,
    /// Something could not be encrypted: the file is not given.
    failed: bool,
    /// Pages being compressed by other threads.
    late: late::Late,
}
impl Writer {
    fn reserve(&mut self) -> usize {
        self.positions.push(0);
        self.positions.len()
    }
    fn set(&mut self, id: usize, s: &str) {
        if let Some(k) = self.lock.clone() {
            let s = self.sealed_strings(s, &k);
            return self.set_as_is(id, &s);
        }
        self.set_as_is(id, s);
    }
    /// Where the object is written: behind what is not ready yet.
    #[inline(never)]
    fn begin(&mut self, id: usize) -> &mut Vec<u8> {
        match self.late.waiting.back_mut() {
            Some(w) => {
                w.starts.push((id, w.after.len()));
                &mut w.after
            }
            None => {
                self.positions[id - 1] = self.o.len();
                &mut self.o
            }
        }
    }
    /// The drawing of a page, which another thread may compress.
    #[inline(never)]
    fn page_stream(&mut self, b: Vec<u8>) -> usize {
        if !self.late.takes() || self.lock.is_some() {
            return self.stream("", &b);
        }
        if self.late.is_full() {
            self.settle();
        }
        let id = self.reserve();
        self.late.add(id, b);
        id
    }
    /// Writes the first of those that were waiting, with what goes behind it.
    #[inline(never)]
    fn settle(&mut self) {
        let Some((mut w, b)) = self.late.next() else { return };
        self.positions[w.id - 1] = self.o.len();
        put_stream(&mut self.o, w.id, "/Filter/FlateDecode", &b);
        for (id, at) in w.starts {
            self.positions[id - 1] = self.o.len() + at;
        }
        self.o.append(&mut w.after);
    }
    fn set_as_is(&mut self, id: usize, s: &str) {
        let o = self.begin(id);
        let _ = write!(o, "{id} 0 obj\n{s}\nendobj\n");
    }
    fn object(&mut self, s: &str) -> usize {
        let id = self.reserve();
        self.set(id, s);
        id
    }
    fn finish_stream(&mut self, dict: &str, b: &[u8]) -> usize {
        let id = self.reserve();
        let sealed = self.lock.clone().map(|k| self.seal(b, &k));
        let b = sealed.as_deref().unwrap_or(b);
        put_stream(self.begin(id), id, dict, b);
        id
    }
    fn stream(&mut self, dict: &str, b: &[u8]) -> usize {
        self.finish_stream(&format!("{dict}/Filter/FlateDecode"), &compressed(b))
    }
    /// With `quality`, colour goes as JPEG; transparency is always lossless.
    fn image_rgba(&mut self, w: u32, h: u32, d: &[u8], quality: Option<u8>) -> usize {
        let opaque = d.chunks_exact(4).all(|p| p[3] == 255);
        let mut dict = format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8");
        if !opaque {
            let a: Vec<u8> = d.chunks_exact(4).map(|p| p[3]).collect();
            let m = self.stream(&format!("{dict}/ColorSpace/DeviceGray"), &a);
            let _ = write!(dict, "/SMask {m} 0 R");
        }
        let (c, space, kind): (Vec<u8>, _, _) = if self.grey {
            (d.chunks_exact(4).map(|p| luma((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32)).collect(), "DeviceGray", image::ExtendedColorType::L8)
        } else {
            (d.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(), "DeviceRGB", image::ExtendedColorType::Rgb8)
        };
        if let Some(q) = quality {
            if let Some(j) = render::image_write::jpeg(&c, w, h, kind, q.clamp(1, 100)) {
                return self.finish_stream(&format!("{dict}/ColorSpace/{space}/Filter/DCTDecode"), &j);
            }
        }
        self.stream(&format!("{dict}/ColorSpace/{space}"), &c)
    }
    fn seal(&mut self, b: &[u8], k: &lock::Keys) -> Vec<u8> {
        k.seal(b).unwrap_or_else(|_| {
            self.failed = true;
            vec![]
        })
    }
    /// An object with its strings encrypted. All of it is written here, so nothing but
    /// strings has parentheses or single angle brackets.
    fn sealed_strings(&mut self, s: &str, k: &lock::Keys) -> String {
        let b = s.as_bytes();
        let mut o = String::with_capacity(s.len() * 2);
        let (mut i, mut from) = (0, 0);
        while i < b.len() {
            let plain = match b[i] {
                b'<' if b.get(i + 1) == Some(&b'<') => {
                    i += 2;
                    continue;
                }
                b'<' => {
                    let end = b[i..].iter().position(|c| *c == b'>').map_or(b.len(), |n| i + n);
                    let h = &b[i + 1..end];
                    let v = h.chunks(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect::<Vec<_>>();
                    (v, end + 1)
                }
                b'(' => {
                    // Never written with escapes or parentheses inside.
                    let end = b[i..].iter().position(|c| *c == b')').map_or(b.len(), |n| i + n);
                    (b[i + 1..end].to_vec(), end + 1)
                }
                _ => {
                    i += 1;
                    continue;
                }
            };
            o.push_str(&s[from..i]);
            o.push('<');
            for x in self.seal(&plain.0, k) {
                let _ = write!(o, "{x:02X}");
            }
            o.push('>');
            i = plain.1.min(b.len());
            from = i;
        }
        o.push_str(&s[from..]);
        o
    }
}

type ImageKey = (usize, [u32; 4], u32, u32, Filter);
/// See `State::tiled`.
type Repeated = (usize, Option<[u32; 4]>, [u32; 2], [u32; 2], [Option<bool>; 2]);
/// Gradients that fade made into pictures of a good size: any other is a small one.
const MANY_FADES: usize = 100;

/// How many pixels a gradient has along so many points.
fn pixels(long: f32) -> u32 {
    // Also with one that is not a number.
    (long * 1.5).clamp(32., 600.).max(32.) as u32
}

/// The fonts a page uses: their name in it and their object.
#[derive(Default)]
struct Letters {
    all: BTreeMap<String, usize>,
    /// Font and group of the last text: nearly always the ones of the next.
    last: Option<(usize, usize)>,
}

struct State<'a> {
    w: Writer,
    op: &'a Options,
    /// Object and height of each page, reserved in advance for internal links.
    pages: Vec<(usize, f32)>,
    fonts: Vec<Font>,
    by_key: ooxml::fast_hash::FastMap<u64, usize>,
    /// By the address of its data, which is kept so that no other image can take it.
    images: HashMap<ImageKey, (Arc<Vec<u8>>, Option<(usize, bool)>)>,
    looks: Budget,
    /// Gradients already made into a picture.
    fades: HashMap<Vec<u32>, usize>,
    /// Those that are repeated, by the image, its crop, how many times and which are turned over.
    tiled: HashMap<Repeated, usize>,
    /// Fonts of the metafiles, if there are any.
    metafile_fonts: Option<Box<render::Fonts>>,
    /// For an archive, how the notes look.
    note_drawing: Option<usize>,
    /// Tagged PDF: the structure and what goes in it.
    tagger: Option<tags::Tagger>,
    /// Form fields: the font they are typed in, and their objects.
    helv: Option<usize>,
    /// Of the letters with a line around, if there are any.
    outlines: Option<Box<render::letter_look::Outlines>>,
    fields: Vec<usize>,
}

fn rgb(c: u32) -> String {
    let mut s = Content::default();
    rgb_at(&mut s, c);
    String::from_utf8(s.0).unwrap_or_default()
}
/// How light a colour is, from 0 to 255.
fn luma(c: u32) -> u8 {
    (((c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114 + 500) / 1000) as u8
}
/// A colour and the operator that sets it, to fill or to stroke.
fn paint_at(s: &mut Content, c: u32, stroke: bool, grey: bool) {
    if grey {
        s.digit(luma(c) as f32 / 255.);
        s.push_str(if stroke { " G" } else { " g" });
    } else {
        rgb_at(s, c);
        s.push_str(if stroke { " RG" } else { " rg" });
    }
}
/// The three components from 0 to 1, from a table: there are only 256 possible values.
fn rgb_at(s: &mut Content, c: u32) {
    static TABLE: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| (0..256).map(|x| format!("{:.3}", x as f32 / 255.).replace(".000", "")).collect());
    for (i, x) in [c >> 16, c >> 8, c].into_iter().enumerate() {
        if i > 0 {
            s.push(b' ');
        }
        s.push_str(&t[(x & 255) as usize]);
    }
}
/// Text for the info dictionary.
fn string(s: &str) -> String {
    let h: String = s.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{h}>")
}

/// Whether the letters of that script are written with glyphs that are in other letters as well.
fn shares_glyphs(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{900}'..='\u{10FF}' | '\u{1780}'..='\u{1CFF}' | '\u{A800}'..='\u{ABFF}' | '\u{10A00}'..='\u{11FFF}')
}

/// `None` if cancelled.
pub fn create(page_list: &[Page], title: &str, cancel: &AtomicBool) -> Option<Vec<u8>> {
    create_with(page_list, &Options::with_title(title), cancel)
}

/// Like `create`, with bookmarks, metadata and whatever else is chosen.
pub fn create_with(page_list: &[Page], op: &Options, cancel: &AtomicBool) -> Option<Vec<u8>> {
    create_from(&page_list, op, cancel)
}

/// Like `create_with`, with pages that may be made as they are asked for: each one is asked for
/// once, in order, and dropped when it is written.
pub fn create_from(page_list: &dyn PageList, op: &Options, cancel: &AtomicBool) -> Option<Vec<u8>> {
    // An encrypted file is never an archive one: the standard forbids it.
    let archive = op.archive && op.lock.is_none();
    let w = Writer { o: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), positions: vec![], grey: op.grey, lock: op.lock.clone(), failed: false, late: late::Late::with_pages(page_list.len()) };
    let tagger = op.tags.as_ref().map(|s| tags::Tagger::new((**s).clone(), page_list.len()));
    let mut e = State { w, op, pages: vec![], fonts: vec![], by_key: Default::default(), images: HashMap::new(), fades: HashMap::new(), tiled: HashMap::new(), looks: Default::default(), note_drawing: None, metafile_fonts: None, tagger, helv: None, outlines: None, fields: vec![] };
    let catalog = e.w.reserve();
    let root = e.w.reserve();
    if archive {
        e.note_drawing = Some(archive::note_drawing(&mut e.w));
    }
    e.pages = (0..page_list.len()).map(|i| (e.w.reserve(), page_list.size(i).map_or(0., |s| s.1))).collect();
    for i in 0..page_list.len() {
        if cancel.load(Relaxed) {
            return None;
        }
        let p = page_list.page(i).unwrap_or_default();
        e.page(&p, i, root);
    }
    while !e.w.late.waiting.is_empty() {
        e.w.settle();
    }
    let State { mut w, mut fonts, pages, mut tagger, helv, fields, .. } = e;
    fonts.iter_mut().for_each(|f| f.write(&mut w));
    let list: String = pages.iter().map(|h| format!("{} 0 R ", h.0)).collect();
    w.set(root, &format!("<</Type/Pages/Count {}/Kids[{list}]>>", pages.len()));
    let index = match options::outline(&mut w, &op.bookmarks, &pages) {
        Some(i) => format!("/Outlines {i} 0 R"),
        None => String::new(),
    };
    let view = op.view.catalog(!index.is_empty(), op.tags.is_some(), &pages);
    let tagged = tagger.is_some();
    let mut lang = "es-ES".to_string();
    let mut more = String::new();
    if let Some(t) = &mut tagger {
        let root = t.finish(&mut w, &pages);
        let _ = write!(more, "/StructTreeRoot {root} 0 R/MarkInfo<</Marked true>>");
        if !t.lang().is_empty() {
            lang = t.lang().to_string();
        }
    }
    // PDF/UA is only claimed when every figure says what it shows.
    let ua = tagger.as_ref().is_some_and(|t| !t.missing_alt);
    if archive || tagged {
        more += &archive::catalog(&mut w, op, archive, ua);
    }
    if let Some(h) = helv.filter(|_| !fields.is_empty()) {
        let list: String = fields.iter().map(|i| format!("{i} 0 R ")).collect();
        let _ = write!(more, "/AcroForm<</Fields[{}]/DR<</Font<</Helv {h} 0 R>>>>/DA(/Helv 0 Tf 0 g)>>", list.trim_end());
    }
    let mut trailer = String::new();
    if let Some(k) = &op.lock {
        // AES-256 with this kind of key came to PDF 1.7 as an extension.
        more += "/Extensions<</ADBE<</BaseVersion/1.7/ExtensionLevel 8>>>>";
        let id = w.reserve();
        w.set_as_is(id, k.dictionary());
        let _ = write!(trailer, "/Encrypt {id} 0 R");
    }
    if archive || op.lock.is_some() {
        let id = archive::identifier(&w.positions, op);
        let _ = write!(trailer, "/ID[<{id}><{id}>]");
    }
    let lang: String = lang.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(35).collect();
    w.set(catalog, &format!("<</Type/Catalog/Pages {root} 0 R{index}{more}/Lang({lang}){view}>>"));
    let info = w.object(&options::info(op));
    let end = w.o.len();
    let _ = write!(w.o, "xref\n0 {}\n0000000000 65535 f \n", w.positions.len() + 1);
    for s in &w.positions {
        let _ = write!(w.o, "{s:010} 00000 n \n");
    }
    let _ = write!(w.o, "trailer\n<</Size {}/Root {catalog} 0 R/Info {info} 0 R{trailer}>>\nstartxref\n{end}\n%%EOF\n", w.positions.len() + 1);
    (!w.failed).then_some(w.o)
}

impl State<'_> {
    fn page(&mut self, p: &Page, num: usize, root: usize) {
        let h = p.height;
        let mut s = Content::default();
        // Current fill and stroke colours, and the ones outside each clip.
        let mut col: (Option<u32>, Option<u32>) = (None, None);
        let mut stack = vec![];
        let (mut letters, mut overlays, mut drawings): (Letters, BTreeMap<u32, f32>, BTreeMap<usize, ()>) = Default::default();
        let mut shadows: Vec<usize> = vec![];
        let grey = self.w.grey;
        let fill = |s: &mut Content, col: &mut (Option<u32>, Option<u32>), c: u32| {
            if col.0 != Some(c) {
                paint_at(s, c, false, grey);
                s.push(b'\n');
                col.0 = Some(c);
            }
        };
        let stroke = |s: &mut Content, col: &mut (Option<u32>, Option<u32>), c: u32| {
            if col.1 != Some(c) {
                paint_at(s, c, true, grey);
                s.push(b'\n');
                col.1 = Some(c);
            }
        };
        // Metafiles go as vectors.
        let expanded = render::metafile::expand(&p.commands, &mut self.metafile_fonts);
        let mut tagger = self.tagger.take();
        let mut marks = tagger.as_ref().map(|t| t.begin_page(p, num));
        let mut only_screen = false;
        let mut run = run::Run::default();
        for o in expanded.as_ref().unwrap_or(&p.commands) {
            if let Command::ScreenOnly(on) = o {
                only_screen = *on;
            }
            if only_screen {
                continue;
            }
            if let (Some(t), Some(m)) = (&mut tagger, &mut marks) {
                let tag = t.tag_of(o, p, m, self.op.links);
                if !run.is_empty() && m.open != tag {
                    stroke(&mut s, &mut col, run.color);
                    run.write(&mut s, h);
                }
                t.switch(&mut self.w, m, tag, &mut s);
            }
            if !run.is_empty() && !run.goes_on(o) {
                stroke(&mut s, &mut col, run.color);
                run.write(&mut s, h);
            }
            if run.take(o) {
                continue;
            }
            match o {
                Command::Rect { x, y, w, h: a, color } => {
                    fill(&mut s, &mut col, *color);
                    s.digits(&[*x, h - y - a, *w, *a]);
                    s.push_str("re f\n");
                }
                Command::Overlay { x, y, w, h: a, color, alpha } => {
                    let k = (alpha.clamp(0., 1.) * 100.).round() as u32;
                    overlays.insert(k, k as f32 / 100.);
                    let _ = write!(s, "q /V{k} gs ");
                    paint_at(&mut s, *color, false, grey);
                    s.push(b' ');
                    s.digits(&[*x, h - y - a, *w, *a]);
                    s.push_str("re f Q\n");
                }
                Command::Line { x0, y0, x1, y1, thickness, color, dash } => {
                    stroke(&mut s, &mut col, *color);
                    let g = thickness.max(0.25);
                    // Whole ones went to the run.
                    if let Some(v) = dash.rhythm() {
                        // The dots of a very fine line could not be told apart.
                        let k = if *dash == Dash::Points { g.max(1.) } else { g };
                        s.push(b'[');
                        match v {
                            [a, b] if a == b => s.digit(*a as f32 * k),
                            v => s.digits(&v.iter().map(|x| *x as f32 * k).collect::<Vec<_>>()),
                        }
                        s.push_str("] 0 d ");
                    }
                    s.digit(g);
                    s.push_str(" w ");
                    s.digits(&[*x0, h - y0]);
                    s.push_str("m ");
                    s.digits(&[*x1, h - y1]);
                    s.push_str("l S\n[] 0 d\n");
                }
                Command::Polygon { points, color } if points.len() > 2 => {
                    fill(&mut s, &mut col, *color);
                    outline(&mut s, points, h);
                    s += "h f\n";
                }
                Command::Polygon { .. } => {}
                Command::Text { x, y, size, color, shape, rotation } => {
                    let faint = shape.look.opacity < 100;
                    if faint {
                        for k in [shape.look.opacity as u32, 100] {
                            overlays.insert(k, k as f32 / 100.);
                        }
                        let _ = writeln!(s, "/V{} gs", shape.look.opacity);
                    }
                    if let Some((d, under)) = shape.look.under(*color) {
                        // Drawn twice and read once.
                        fill(&mut s, &mut col, under);
                        let _ = write!(s, "/Span<</ActualText()>>BDC ");
                        self.text(&mut s, &mut letters, (*x + d * size, h - y - d * size), *size, shape, *rotation);
                        s.push_str("EMC\n");
                    }
                    let inside = &shape.look.inside(*color);
                    fill(&mut s, &mut col, *inside);
                    if shape.faces.iter().any(|c| c.fake_bold) {
                        stroke(&mut s, &mut col, *inside);
                    }
                    self.text(&mut s, &mut letters, (*x, h - y), *size, shape, *rotation);
                    if let Some((color, thickness)) = shape.look.contour(*color) {
                        stroke(&mut s, &mut col, color);
                        let v = self.outlines.get_or_insert_with(Default::default).letters(shape, (*x, *y), *size, *rotation);
                        let _ = write!(s, "[] 0 d ");
                        s.digit(thickness * size);
                        s.push_str(" w ");
                        for c in v.iter().flatten() {
                            outline(&mut s, &c.0, h);
                            s.push_str("h ");
                        }
                        s.push_str("S\n");
                    }
                    if faint {
                        s.push_str("/V100 gs\n");
                    }
                }
                Command::Image { x, y, w, h: a, data, clip } if *w > 0. && *a > 0. => {
                    let r = clip.map(|v| v.clamp(0., 0.99));
                    let Some((id, whole)) = self.image(data, r, *w, *a, Filter::default()) else {
                        let _ = writeln!(s, "q .91 .91 .91 rg {} {} {} {} re f Q", n(*x), n(h - y - a), n(*w), n(*a));
                        continue;
                    };
                    drawings.insert(id, ());
                    let (mut q, mut clips) = ([*x, h - y - a, *w, *a], String::new());
                    if whole && r != [0.; 4] {
                        // The image is embedded whole: it is scaled up and the excess is clipped.
                        clips = format!("{} {} {} {} re W n ", n(q[0]), n(q[1]), n(q[2]), n(q[3]));
                        let (fw, fh) = (w / (1. - r[0] - r[2]).max(0.01), a / (1. - r[1] - r[3]).max(0.01));
                        q = [x - r[0] * fw, h - y - a - r[3] * fh, fw, fh];
                    }
                    let _ = writeln!(s, "q {clips}{} 0 0 {} {} {} cm /I{id} Do Q", n(q[2]), n(q[3]), n(q[0]), n(q[1]));
                }
                Command::Image { .. } => {}
                Command::Figure(g) => self.figure(&mut s, g, h, &mut overlays, &mut drawings, &mut shadows),
                Command::Clip { x, y, w, h: a } => {
                    stack.push(col);
                    s.push_str("q ");
                    s.digits(&[*x, h - y - a, w.max(0.), a.max(0.)]);
                    s.push_str("re W n\n");
                }
                Command::ScreenOnly(_) => {}
                Command::EndClip => {
                    if let Some(c) = stack.pop() {
                        col = c;
                        s += "Q\n";
                    }
                }
            }
        }
        if !run.is_empty() {
            stroke(&mut s, &mut col, run.color);
            run.write(&mut s, h);
        }
        if let (Some(t), Some(m)) = (&mut tagger, marks.take()) {
            t.end_page(&mut self.w, m, &mut s);
        }
        stack.iter().for_each(|_| s += "Q\n");
        self.watermark(&mut s, &mut letters, &mut overlays, (p.width, h));
        let content = self.w.page_stream(s.0);
        let mut links = String::new();
        // For an archive every note says that it is printed, and has its own drawing.
        let (print, drawn) = match self.note_drawing {
            Some(i) => ("/F 4", Some(i)),
            None => ("", None),
        };
        let action = |l: &layout::PageLink| {
            if ooxml::is_safe_link(&l.target) {
                // The address only carries the characters it allows.
                let d: String = l.target.bytes().map(|b| if b.is_ascii_graphic() && !b"()\\<>".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                Some(format!("/A<</S/URI/URI({d})>>"))
            } else {
                self.op.targets.get(&*l.target).and_then(|d| options::target(&self.pages, d.0, d.1)).map(|d| format!("/Dest{d}"))
            }
        };
        let place = |l: &layout::PageLink| {
            let [x, y, w, a] = l.around();
            let mut s = format!("/Rect[{} {} {} {}]", n(x), n(h - y - a), n(x + w), n(h - y));
            if l.turn != 0. {
                // Only its text, and not all that is in the box with it: above, from side to side, and below.
                let [p, q, r, b] = l.corners();
                let v: Vec<String> = [p, q, b, r].iter().map(|c| format!("{} {}", n(c.0), n(h - c.1))).collect();
                let _ = write!(s, "/QuadPoints[{}]", v.join(" "));
            }
            s
        };
        if let Some(t) = &mut tagger {
            // Each annotation is an object of its own, which its element points to.
            for (i, l) in p.links.iter().enumerate().filter(|_| self.op.links) {
                let place = place(l);
                let Some(action) = action(l) else { continue };
                let node = t.link(num, i, 0);
                let id = self.w.reserve();
                let sp = t.annotation(&mut self.w, id, num, node);
                let what: String = l.target.trim_start_matches('#').chars().take(500).collect();
                self.w.set(id, &format!("<</Type/Annot/Subtype/Link/Border[0 0 0]{print}{place}{action}/Contents {}/StructParent {sp}>>", string(&what)));
                let _ = write!(links, "{id} 0 R ");
            }
            for c in self.op.notes.iter().filter(|c| c.page == num).take(500) {
                let node = t.element(Role::Annot, 0);
                let id = self.w.reserve();
                let sp = t.annotation(&mut self.w, id, num, node);
                let d = options::note(c, h, drawn);
                self.w.set(id, &format!("{}/StructParent {sp}>>", d.strip_suffix(">>").unwrap_or(&d)));
                let _ = write!(links, "{id} 0 R ");
            }
        } else {
            for l in p.links.iter().filter(|_| self.op.links) {
                let place = place(l);
                let Some(action) = action(l) else { continue };
                let _ = write!(links, "<</Type/Annot/Subtype/Link/Border[0 0 0]{print}{place}{action}>>");
            }
            for c in self.op.notes.iter().filter(|c| c.page == num).take(500) {
                links += &options::note(c, h, drawn);
            }
        }
        // Form fields, if there is a font to type in them.
        if self.op.forms.iter().any(|f| f.page == num) {
            let op: &Options = self.op;
            let helv = self.typed_in();
            for (f, helv) in op.forms.iter().filter(|f| f.page == num).filter_map(|f| Some((f, helv?))) {
                let id = self.w.reserve();
                let f = &self.fitted(f);
                let other = self.other_letters(f);
                let mut d = forms::widget(&mut self.w, f, h, self.pages[num].0, helv, other, self.note_drawing.is_some());
                if let Some(t) = &mut tagger {
                    let up = t.node_of_paragraph(f.paragraph).unwrap_or(0);
                    let node = t.element(Role::Form, up);
                    let sp = t.annotation(&mut self.w, id, num, node);
                    let _ = write!(d, "/StructParent {sp}");
                }
                d.push_str(">>");
                self.w.set(id, &d);
                self.fields.push(id);
                let _ = write!(links, "{id} 0 R ");
            }
        }
        let tags = if tagger.is_some() { format!("/StructParents {num}/Tabs/S") } else { String::new() };
        self.tagger = tagger;
        let f: String = letters.all.iter().map(|(k, v)| format!("/{k} {v} 0 R")).collect();
        let g: String = overlays.iter().map(|(k, v)| format!("/V{k}<</ca {0}/CA {0}>>", n(*v))).collect();
        let sh: String = shadows.iter().map(|i| format!("/S{i} {i} 0 R")).collect();
        let i: String = drawings.keys().map(|i| format!("/I{i} {i} 0 R")).collect();
        let show = self.op.show.get(num).map(crate::PageShow::text).unwrap_or_default();
        self.w.set(self.pages[num].0, &format!(
            "<</Type/Page{show}/Parent {root} 0 R/MediaBox[0 0 {} {}]/Contents {content} 0 R/Resources<</Font<<{f}>>/ExtGState<<{g}>>/XObject<<{i}>>/Shading<<{sh}>>>>/Annots[{links}]{tags}>>",
            n(p.width), n(h)
        ));
    }
    #[allow(clippy::too_many_arguments)]
    fn figure(&mut self, s: &mut Content, g: &Figure, h: f32, overlays: &mut BTreeMap<u32, f32>, drawings: &mut BTreeMap<usize, ()>, shadows: &mut Vec<usize>) {
        let mut overlay = |s: &mut Content, a: f32| {
            let k = (a.clamp(0., 1.) * 100.).round() as u32;
            if k < 100 {
                overlays.insert(k, k as f32 / 100.);
                let _ = write!(s, "/V{k} gs ");
            }
        };
        if g.contours.iter().all(|c| c.0.len() < 2) || g.fill.is_none() && g.stroke.is_none() {
            return;
        }
        let mut path = Content::default();
        for (v, closes) in &g.contours {
            outline(&mut path, v, h);
            if *closes {
                path.push_str("h ");
            }
        }
        match &g.fill {
            None => {}
            Some(Paint::Solid(c, a)) => {
                s.push_str("q ");
                overlay(s, *a);
                paint_at(s, *c, false, self.w.grey);
                s.push(b' ');
                s.0.extend_from_slice(&path.0);
                s.push_str("f* Q\n");
            }
            // Without width or height there is nothing to see.
            Some(Paint::Oval { m, .. }) if m[0] * m[3] == m[1] * m[2] => {}
            Some(p @ (Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. })) if !stops.is_empty() => {
                s.push_str("q ");
                s.0.extend_from_slice(&path.0);
                s.push_str("W* n ");
                // If the opacity changes, in bands side by side dots would be seen where they meet: a picture.
                // There is no shading for the way an ellipse goes either.
                let picture = if matches!(p, Paint::Oval { .. }) || stops.iter().any(|q| q.2 != stops[0].2) { self.fading_under(p, stops, &g.contours) } else { None };
                if let Some((id, [o, x, y])) = picture {
                    drawings.insert(id, ());
                    let _ = write!(s, "{} {} {} {} {} {} cm /I{id} Do ", n(x.0 - o.0), n(o.1 - x.1), n(y.0 - o.0), n(o.1 - y.1), n(o.0), n(h - o.1));
                } else {
                    let (kind, position) = match p {
                        Paint::Radial { center, radio, .. } => {
                            let c = format!("{} {}", n(center.0), n(h - center.1));
                            (3, format!("{c} 0 {c} {}", n(*radio)))
                        }
                        Paint::Linear { a, b, .. } => (2, format!("{} {} {} {}", n(a.0), n(h - a.1), n(b.0), n(h - b.1))),
                        _ => (2, "0 0 1 0".into()),
                    };
                    let (function, space) = (self.function(stops), if self.w.grey { "DeviceGray" } else { "DeviceRGB" });
                    let o = self.w.object(&format!("<</ShadingType {kind}/ColorSpace/{space}/Coords[{position}]/Function {function}/Extend[true true]>>"));
                    shadows.push(o);
                    overlay(s, stops[0].2);
                    let _ = write!(s, "/S{o} sh ");
                }
                s.push_str("Q\n");
            }
            // In pieces side by side a line would be seen where they meet: a picture.
            Some(Paint::Rectangular { m, focus, stops }) if stops.iter().any(|q| q.2 != stops[0].2) => {
                let id = self.fading(m, focus, stops);
                drawings.insert(id, ());
                let e = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], h - (m[1] * u + m[3] * v + m[5]));
                let (o, x, y) = (e(0., 1.), e(1., 1.), e(0., 0.));
                s.push_str("q ");
                s.0.extend_from_slice(&path.0);
                let _ = writeln!(s, "W* n {} {} {} {} {} {} cm /I{id} Do Q", n(x.0 - o.0), n(x.1 - o.1), n(y.0 - o.0), n(y.1 - o.1), n(o.0), n(o.1));
            }
            Some(Paint::Rectangular { m, focus, stops }) if !stops.is_empty() => {
                s.push_str("q ");
                s.0.extend_from_slice(&path.0);
                s.push_str("W* n ");
                let space = if self.w.grey { "DeviceGray" } else { "DeviceRGB" };
                if focus[2] > focus[0] && focus[3] > focus[1] {
                    // Inside, all of the first colour.
                    let at = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], h - (m[1] * u + m[3] * v + m[5]));
                    s.push_str("q ");
                    overlay(s, stops[0].2);
                    paint_at(s, stops[0].1, false, self.w.grey);
                    s.push(b' ');
                    for (k, q) in [at(focus[0], focus[1]), at(focus[2], focus[1]), at(focus[2], focus[3]), at(focus[0], focus[3])].into_iter().enumerate() {
                        s.digits(&[q.0, q.1]);
                        s.push_str(if k == 0 { "m " } else { "l " });
                    }
                    s.push_str("f Q ");
                }
                let function = self.function(stops);
                for (v, a, b) in Paint::sides(m, focus, 0., 1., stops[0].2 >= 1.) {
                    let o = self.w.object(&format!("<</ShadingType 2/ColorSpace/{space}/Coords[{} {} {} {}]/Function {function}/Extend[true true]>>", n(a.0), n(h - a.1), n(b.0), n(h - b.1)));
                    shadows.push(o);
                    s.push_str("q ");
                    for (k, q) in v.iter().enumerate() {
                        s.digits(&[q.0, h - q.1]);
                        s.push_str(if k == 0 { "m " } else { "l " });
                    }
                    s.push_str("W n ");
                    overlay(s, stops[0].2);
                    let _ = write!(s, "/S{o} sh Q ");
                }
                s.push_str("Q\n");
            }
            Some(Paint::Image { data, clip, m, alpha, look }) => {
                let (w, a) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
                let r = clip.map(|v| v.clamp(0., 0.99));
                if let Some((id, whole)) = self.image(data, r, w, a, *look) {
                    drawings.insert(id, ());
                    // With a crop, the unit square is only part of the whole image.
                    let (kx, ky) = if whole { (1. / (1. - r[0] - r[2]).max(0.01), 1. / (1. - r[1] - r[3]).max(0.01)) } else { (1., 1.) };
                    let (ox, oy) = if whole { (-r[0] * kx, -r[1] * ky) } else { (0., 0.) };
                    let e = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], h - (m[1] * u + m[3] * v + m[5]));
                    let (o, x, y) = (e(ox, oy + ky), e(ox + kx, oy + ky), e(ox, oy));
                    s.push_str("q ");
                    overlay(s, *alpha);
                    s.0.extend_from_slice(&path.0);
                    let _ = writeln!(s, "W* n {} {} {} {} {} {} cm /I{id} Do Q", n(x.0 - o.0), n(x.1 - o.1), n(y.0 - o.0), n(y.1 - o.1), n(o.0), n(o.1));
                }
            }
            Some(Paint::Tiled(t)) => {
                if let Some(id) = self.tiled(t) {
                    drawings.insert(id, ());
                    let m = &t.m;
                    s.push_str("q ");
                    overlay(s, t.alpha);
                    s.0.extend_from_slice(&path.0);
                    // With its sides in points, two decimals are enough for its place but not for a turn.
                    let (w, a) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
                    let _ = writeln!(s, "W* n {:.6} {:.6} {:.6} {:.6} {} {} cm /I{id} Do Q", m[0] / w, -m[1] / w, -m[2] / a, m[3] / a, n(m[4]), n(h - m[5]));
                }
            }
            Some(_) => {}
        }
        if let Some(t) = &g.stroke {
            s.push_str("q ");
            overlay(s, t.alpha);
            let g2 = t.thickness.max(0.25);
            let mut rule = match t.dash {
                Dash::Solid => String::new(),
                _ if t.cap != render::LineCap::Flat || matches!(t.dash, Dash::Own(..)) => format!("[{}] 0 d ", t.dashes(g2).into_iter().map(n).collect::<Vec<_>>().join(" ")),
                Dash::Points | Dash::Own(..) => format!("[{}] 0 d ", n(g2)),
                Dash::Dashed => format!("[{} {}] 0 d ", n(g2 * 4.), n(g2 * 3.)),
                Dash::Pattern(v) => format!("[{}] 0 d ", v.iter().map(|k| n(g2 * *k as f32)).collect::<Vec<_>>().join(" ")),
            };
            for (k, what) in [(t.cap as u8, "J"), (t.join.index() as u8, "j")] {
                if k > 0 {
                    let _ = write!(rule, "{k} {what} ");
                }
            }
            if let render::LineJoin::Miter(limit) = t.join {
                // Only the corners that are sharper than a right one get to it.
                if limit < 142 || t.has_sharp(&g.contours) {
                    let _ = write!(rule, "{} M ", n(limit as f32 / 100.));
                }
            }
            paint_at(s, t.color, true, self.w.grey);
            let _ = write!(s, " {} w {rule}", n(g2));
            s.0.extend_from_slice(&path.0);
            s.push_str("S Q\n");
        }
    }
    /// A rectangular gradient whose opacity changes, as a picture of its whole box.
    fn fading(&mut self, m: &[f32; 6], focus: &[f32; 4], stops: &[render::figure::GradientStop]) -> usize {
        let [l, t, r, b] = *focus;
        // How far out it is between the focus and each side.
        let out = |v: f32, a: f32, b: f32| if v < a { (a - v) / a } else if v > b { (v - b) / (1. - b) } else { 0. };
        self.faded([pixels(m[0].hypot(m[1])), pixels(m[2].hypot(m[3]))], *focus, stops, |u, v| out(u, l, r).max(out(v, t, b)))
    }
    /// A straight or round one, as a picture of what is under a shape, and where it goes: its corner
    /// at the bottom on the left, that on the right and that at the top. `None` for one without size.
    fn fading_under(&mut self, p: &Paint, stops: &[render::figure::GradientStop], shape: &[(Vec<(f32, f32)>, bool)]) -> Option<(usize, [(f32, f32); 3])> {
        // The box of the shape in the axes of the gradient.
        let around = |f: &dyn Fn((f32, f32)) -> (f32, f32)| {
            let v = shape.iter().flat_map(|c| &c.0).map(|q| f(*q));
            let [a, b, c, d] = v.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, q| [b[0].min(q.0), b[1].min(q.1), b[2].max(q.0), b[3].max(q.1)]);
            [a, b, c, d].iter().all(|v| v.is_finite()).then_some([a, b, c, d]).filter(|b| b[2] > b[0] && b[3] > b[1])
        };
        match p {
            Paint::Linear { a, b, .. } => {
                let d = (b.0 - a.0, b.1 - a.1);
                let long = d.0 * d.0 + d.1 * d.1;
                if !(long > 1e-6 && long.is_finite()) {
                    return None;
                }
                let [t0, s0, t1, s1] = around(&|q| {
                    let v = (q.0 - a.0, q.1 - a.1);
                    ((v.0 * d.0 + v.1 * d.1) / long, (v.1 * d.0 - v.0 * d.1) / long)
                })?;
                let at = |t: f32, s: f32| (a.0 + d.0 * t - d.1 * s, a.1 + d.1 * t + d.0 * s);
                // All its rows are the same.
                let id = self.faded([pixels((t1 - t0) * long.sqrt()), 1], [t0, t1, 0., 0.], stops, |u, _| t0 + (t1 - t0) * u);
                Some((id, [at(t0, s1), at(t1, s1), at(t0, s0)]))
            }
            Paint::Radial { center, radio, .. } if *radio > 0. => {
                let [l, t, r, b] = around(&|q| ((q.0 - center.0) / radio, (q.1 - center.1) / radio))?;
                let at = |x: f32, y: f32| (center.0 + x * radio, center.1 + y * radio);
                let id = self.faded([pixels((r - l) * radio), pixels((b - t) * radio)], [l, t, r, b], stops, |u, v| (l + (r - l) * u).hypot(t + (b - t) * v));
                Some((id, [at(l, b), at(r, b), at(l, t)]))
            }
            Paint::Oval { m, .. } => {
                let way = render::figure::oval_way(m)?;
                // How long it is tells it from others of the same size.
                let long = 16. * m[0].hypot(m[1]) / m[2].hypot(m[3]);
                let det = m[0] * m[3] - m[1] * m[2];
                let [l, t, r, b] = around(&|q| {
                    let (x, y) = (q.0 - m[4], q.1 - m[5]);
                    ((x * m[3] - y * m[2]) / det, (y * m[0] - x * m[1]) / det)
                })?;
                let at = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
                let id = self.faded([pixels((r - l) * m[0].hypot(m[1])), pixels((b - t) * m[2].hypot(m[3]))], [l, t, r + long, b], stops, |u, v| {
                    let p = at(l + (r - l) * u, t + (b - t) * v);
                    way(p.0, p.1)
                });
                Some((id, [at(l, b), at(r, b), at(l, t)]))
            }
            _ => None,
        }
    }
    /// The picture of a gradient whose opacity changes: `way` says how far each point of the box is,
    /// and `like` what makes it different from others with the same colours.
    fn faded(&mut self, [w, h]: [u32; 2], like: [f32; 4], stops: &[render::figure::GradientStop], way: impl Fn(f32, f32) -> f32) -> usize {
        let key: Vec<u32> = [w, h].into_iter().chain(like.iter().map(|v| v.to_bits())).chain(stops.iter().flat_map(|q| [q.0.to_bits(), q.1, q.2.to_bits()])).collect();
        if let Some(id) = self.fades.get(&key) {
            return *id;
        }
        // A file may bring thousands, all different.
        let most = if self.fades.len() < MANY_FADES { 600 } else { 48 };
        let (w, h) = (w.min(most), h.min(most));
        let table: Vec<[u8; 4]> = (0..=1023).map(|i| {
            let (c, a) = render::figure::color_at(stops, i as f32 / 1023.);
            [(c >> 16) as u8, (c >> 8) as u8, c as u8, (a.clamp(0., 1.) * 255.).round() as u8]
        }).collect();
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let k = way((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32).clamp(0., 1.);
                px.extend(table[(k * 1023.).round() as usize]);
            }
        }
        self.unseen_pixels(&mut px);
        let id = self.w.image_rgba(w, h, &px, None);
        self.fades.insert(key, id);
        id
    }
    /// The copies of a picture, as something that is drawn at once: the same for all the shapes that
    /// have as many. Down from the origin, in points.
    fn tiled(&mut self, t: &render::tiles::Tiled) -> Option<usize> {
        let (w, h) = (t.m[0].hypot(t.m[1]), t.m[2].hypot(t.m[3]));
        if !(w > 0. && h > 0. && w.is_finite() && h.is_finite()) || t.count.contains(&0) {
            return None;
        }
        let r = t.clip.map(|v| v.clamp(0., 0.99));
        let (id, whole) = self.image(&t.data, r, w, h, t.look)?;
        let key = (id, whole.then(|| r.map(f32::to_bits)), [w, h].map(f32::to_bits), t.count, t.flips);
        if let Some(id) = self.tiled.get(&key) {
            return Some(*id);
        }
        let mut s = Content::default();
        let crop = whole && r != [0.; 4];
        let one = render::tiles::Tiled { m: [w, 0., 0., h, 0., 0.], ..t.clone() };
        for m in one.places() {
            let (x, y) = (m[4].min(m[4] + m[0]), m[5].min(m[5] + m[3]));
            s.push_str("q ");
            if crop {
                // It is there whole: what is cropped would be over the ones around.
                s.digits(&[x, -y - h, w, h]);
                s.push_str("re W n ");
            }
            let (kx, ky) = if crop { (m[0] / (1. - r[0] - r[2]).max(0.01), m[3] / (1. - r[1] - r[3]).max(0.01)) } else { (m[0], m[3]) };
            let (ox, oy) = if crop { (m[4] - r[0] * kx, m[5] - r[1] * ky) } else { (m[4], m[5]) };
            let _ = writeln!(s, "{} 0 0 {} {} {} cm /I{id} Do Q", n(kx), n(ky), n(ox), n(-oy - ky));
        }
        let form = self.w.stream(&format!("/Type/XObject/Subtype/Form/BBox[0 {} {} 0]/Resources<</XObject<</I{id} {id} 0 R>>>>", n(-h * t.count[1] as f32), n(w * t.count[0] as f32)), &s.0);
        self.tiled.insert(key, form);
        Some(form)
    }
    /// Colour function of a gradient.
    fn function(&mut self, v: &[render::figure::GradientStop]) -> String {
        let tone = |c: u32| if self.w.grey { n(luma(c) as f32 / 255.) } else { rgb(c) };
        let single = |a: u32, b: u32| format!("<</FunctionType 2/Domain[0 1]/N 1/C0[{}]/C1[{}]>>", tone(a), tone(b));
        if v.len() < 2 {
            return single(v[0].1, v[0].1);
        }
        let mut v = v.to_vec();
        if v[0].0 > 0. {
            v.insert(0, (0., v[0].1, v[0].2));
        }
        let u = v[v.len() - 1];
        if u.0 < 1. {
            v.push((1., u.1, u.2));
        }
        // The bounds must increase.
        for i in 1..v.len() {
            v[i].0 = v[i].0.max(v[i - 1].0 + 0.01);
        }
        let f = v[v.len() - 1].0;
        v.iter_mut().for_each(|p| p.0 /= f);
        let chunks: String = v.windows(2).map(|p| single(p[0].1, p[1].1)).collect();
        let lim: String = v[1..v.len() - 1].iter().map(|p| format!("{:.4} ", p.0)).collect();
        format!("<</FunctionType 3/Domain[0 1]/Functions[{chunks}]/Bounds[{lim}]/Encode[{}]>>", "0 1 ".repeat(v.len() - 1))
    }
    fn text(&mut self, s: &mut Content, letters: &mut Letters, (x, y): (f32, f32), size: f32, shape: &render::Shape, rotation: f32) {
        if size <= 0. || shape.glyphs.is_empty() {
            return;
        }
        let (sn, cs) = if rotation == 0. { (0., 1.) } else { rotation.to_radians().sin_cos() };
        let wide = shape.look.stretch;
        // Right-to-left glyphs go in visual order, which readers put back. But letters share
        // glyphs (Arabic dots are often one of their own): those that would be read as another
        // letter say theirs.
        let rtl = render::bidi::has_rtl(&shape.text);
        // In Thai or in the scripts of India too: the marks of one syllable are in others.
        let shared = rtl || !shape.text.is_ascii() && shape.text.chars().any(shares_glyphs);
        let mut span = false;
        s.put(b"BT ");
        // Font, group, height and expected advance of the open run.
        let mut open_call: Option<(usize, usize, f32, f32)> = None;
        // Start byte of each glyph, sorted, to find the next one without walking them all: only if
        // they are not in the order of the text, as they nearly always are.
        let mut starts: Vec<u32> = vec![];
        if !shape.glyphs.is_sorted_by_key(|g| g.byte) {
            starts.extend(shape.glyphs.iter().map(|g| g.byte));
            starts.sort_unstable();
        }
        // Font of the previous glyph: almost always the same one.
        let mut last = (u64::MAX, 0);
        for (i, g) in shape.glyphs.iter().enumerate() {
            let face = &shape.faces[g.face as usize];
            let k = if last.0 == face.key {
                last.1
            } else {
                let k = *self.by_key.entry(face.key).or_insert_with(|| {
                    self.fonts.push(Font::fresh(face, &mut self.w, self.op.only_seen));
                    self.fonts.len() - 1
                });
                last = (face.key, k);
                k
            };
            // What it spans up to the next glyph of another character.
            let a = g.byte as usize;
            let repeated = if rtl {
                // The letter is its widest glyph, and what goes with it (dots, points) says
                // nothing: readers measure the letter by the glyph that says it.
                let from = shape.glyphs[..i].iter().rposition(|q| q.byte != g.byte).map_or(0, |k| k + 1);
                let mut base = from;
                for (k, q) in shape.glyphs.iter().enumerate().skip(from).take_while(|(_, q)| q.byte == g.byte) {
                    if q.advance > shape.glyphs[base].advance {
                        base = k;
                    }
                }
                base != i
            } else {
                i > 0 && shape.glyphs[i - 1].byte == g.byte
            };
            let fu = &mut self.fonts[k];
            // Asked for once per letter of the font, but where what each glyph says is written.
            let t = if repeated || !shared && fu.has_text(g.id) {
                ""
            } else {
                let next = if starts.is_empty() { shape.glyphs[i + 1..].iter().map(|q| q.byte).find(|b| *b > g.byte) } else { starts.get(starts.partition_point(|o| *o <= g.byte)).copied() };
                shape.text.get(a..next.map_or(shape.text.len(), |b| b as usize)).unwrap_or("")
            };
            let (group, code) = fu.use_glyphs(g.id, t, &mut self.w);
            let width = fu.width(g.id);
            // From left to right the glyphs of a syllable say it together: that way it is as wide as all of them.
            if shared && (rtl || !repeated) {
                let several = !rtl && shape.glyphs.get(i + 1).is_some_and(|q| q.byte == g.byte);
                let own = several || fu.says(g.id) != t || t.is_empty();
                if own || span {
                    if open_call.take().is_some() {
                        s.push_str(">]TJ ");
                    }
                    if span {
                        s.push_str("EMC ");
                    }
                    if own {
                        let _ = write!(s, "/Span<</ActualText {}>>BDC ", string(t));
                    }
                    span = own;
                }
            }
            match &mut open_call {
                Some((f, q, height, end)) if (*f, *q) == (k, group) && *height == g.y => {
                    let d = (*end - g.x) / wide * 1000.;
                    let d = if d.abs() < 0.5 { 0. } else { d.round() };
                    if d != 0. {
                        s.push(b'>');
                        s.digit(d);
                        s.push(b'<');
                    }
                    code.write(s);
                    *end = g.x + width * wide - if d == 0. { g.x - *end } else { 0. };
                }
                _ => {
                    if open_call.is_some() {
                        s.push_str(">]TJ ");
                    }
                    s.put(b"/F");
                    s.whole(k);
                    s.push(b'x');
                    s.whole(group);
                    if letters.last != Some((k, group)) {
                        letters.last = Some((k, group));
                        letters.all.entry(format!("F{k}x{group}")).or_insert(fu.objects[group]);
                    }
                    let c = fu.face();
                    let skew = if c.fake_italic { 12f32.to_radians().tan() } else { 0. };
                    let (px, py) = (x + (g.x * cs - g.y * sn) * size, y + (g.x * sn + g.y * cs) * size);
                    s.push(b' ');
                    s.digit(size);
                    s.put(b" Tf ");
                    if c.fake_bold && !fu.drawn() {
                        s.push_str("2 Tr ");
                        s.digit(size / 25.);
                        s.push_str(" w ");
                    } else {
                        s.put(b"0 Tr ");
                    }
                    let plain = rotation == 0. && wide == 1. && skew == 0.;
                    if plain {
                        s.put(b"1 0 0 1 ");
                    }
                    for v in [cs * wide, sn * wide, cs * skew * wide - sn, sn * skew * wide + cs].into_iter().filter(|_| !plain) {
                        if rotation == 0. {
                            s.digit(v);
                        } else {
                            let _ = write!(s, "{v:.5}");
                        }
                        s.push(b' ');
                    }
                    s.digits(&[px, py]);
                    s.put(b"Tm [<");
                    code.write(s);
                    open_call = Some((k, group, g.y, g.x + width * wide));
                }
            }
        }
        s.push_str(if span { ">]TJ EMC ET\n" } else { ">]TJ ET\n" });
    }
    /// Object of the image, and whether it is embedded whole.
    fn image(&mut self, d: &Arc<Vec<u8>>, r: [f32; 4], w: f32, h: f32, look: Filter) -> Option<(usize, bool)> {
        let jpeg = d.starts_with(&[0xFF, 0xD8]);
        let dpi = self.op.images.dpi.clamp(36, 1200) as f32;
        let (pw, ph) = ((w / 72. * dpi).clamp(1., 6000.) as u32, (h / 72. * dpi).clamp(1., 6000.) as u32);
        let as_is = look.is_plain() && jpeg && self.op.images.quality == Quality::Lossless && !self.w.grey;
        let k = if as_is { (Arc::as_ptr(d) as usize, [0; 4], 0, 0, look) } else { (Arc::as_ptr(d) as usize, r.map(f32::to_bits), pw, ph, look) };
        if let Some(i) = self.images.get(&k) {
            return i.1;
        }
        let allowed = self.looks.allows(d, look);
        if allowed != look {
            return self.image(d, r, w, h, allowed);
        }
        // A JPEG that is not oversized is not recompressed: it would lose quality for nothing.
        let header = render::image_read::header(d);
        let fits = || header.is_some_and(|(iw, ih, _)| iw as f32 * (1. - r[0] - r[2]) <= pw as f32 * 1.1 && ih as f32 * (1. - r[1] - r[3]) <= ph as f32 * 1.1);
        let direct = as_is || look.is_plain() && jpeg && fits();
        let i = header.and_then(|h| self.new_image(d, h, r, pw, ph, direct, look));
        self.images.insert(k, (d.clone(), i));
        i
    }
    /// Pixels that are not seen at all still have a colour in the file.
    fn unseen_pixels(&self, p: &mut [u8]) {
        if self.op.only_seen {
            p.chunks_exact_mut(4).filter(|p| p[3] == 0).for_each(|p| p.fill(0));
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn new_image(&mut self, d: &[u8], (iw, ih, colors): (u32, u32, image::ExtendedColorType), r: [f32; 4], pw: u32, ph: u32, direct: bool, look: Filter) -> Option<(usize, bool)> {
        use image::{DynamicImage, ExtendedColorType as C};
        if iw == 0 || ih == 0 || iw as u64 * ih as u64 > 100_000_000 {
            return None;
        }
        if direct {
            let space = match colors {
                // A print JPEG (CMYK) is shown as RGB, but it is not RGB inside.
                _ if !matches!(jpeg_components(d), Some(1 | 3)) => None,
                C::Rgb8 if self.w.grey => None,
                C::Rgb8 => Some("DeviceRGB"),
                C::L8 => Some("DeviceGray"),
                _ => None,
            };
            if let Some(e) = space {
                return Some((self.w.finish_stream(&format!("/Type/XObject/Subtype/Image/Width {iw}/Height {ih}/BitsPerComponent 8/ColorSpace/{e}/Filter/DCTDecode"), d), true));
            }
        }
        let im = look.cleared(d, render::image_read::decode(d)?);
        let quality = match self.op.images.quality {
            Quality::Jpeg(q) => Some(q),
            // A photo that has to be changed would be huge without loss.
            Quality::Lossless => ((self.w.grey || !look.is_plain()) && d.starts_with(&[0xFF, 0xD8])).then_some(92),
        };
        if direct {
            let mut p = im.into_rgba8();
            self.unseen_pixels(&mut p);
            return Some((self.w.image_rgba(iw, ih, &p, quality), true));
        }
        let c = |v: f32, n: u32| (v * n as f32) as u32;
        let (x, y) = (c(r[0], iw), c(r[1], ih));
        let (cw, ch) = ((iw - x).saturating_sub(c(r[2], iw)).max(1), (ih - y).saturating_sub(c(r[3], ih)).max(1));
        let mut im: DynamicImage = if (x, y, cw, ch) == (0, 0, iw, ih) { im } else { im.crop_imm(x, y, cw, ch) };
        if cw > pw && ch > ph {
            im = look.resized(im, pw, ph);
        }
        let mut p = im.into_rgba8();
        look.apply_rgba(&mut p);
        self.unseen_pixels(&mut p);
        Some((self.w.image_rgba(p.width(), p.height(), &p, quality), false))
    }
}

/// Colour channels of a JPEG, according to its header.
fn jpeg_components(d: &[u8]) -> Option<u8> {
    let mut i = 2;
    loop {
        while *d.get(i)? != 0xFF {
            i += 1;
        }
        let m = *d.get(i + 1)?;
        if m == 0xFF || m == 0 || m == 1 || (0xD0..=0xD8).contains(&m) {
            i += if m == 0xFF { 1 } else { 2 };
            continue;
        }
        if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            return d.get(i + 9).copied();
        }
        i += 2 + u16::from_be_bytes([*d.get(i + 2)?, *d.get(i + 3)?]) as usize;
    }
}

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod lock_tests;
#[cfg(test)]
mod tags_tests;
#[cfg(test)]
mod tests {
    #[test]
    fn jpeg_channels() {
        let j = |m: u8, n: u8| [&[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, m, 0, 11, 8, 0, 1, 0, 1, n][..]].concat();
        assert_eq!([j(0xC0, 4), j(0xC2, 3), j(0xC4, 1)].map(|d| jpeg_components(&d)), [Some(4), Some(3), None]);
        assert_eq!(jpeg_components(b"\xFF\xD8\xFF"), None);
    }
    use super::*;
    #[test]
    fn thousands_of_gradients_that_fade_do_not_make_a_huge_file() {
        let figure = |k: usize| {
            let fill = Some(Paint::Rectangular { m: [900., 0., 0., 600., 0., 0.], focus: [0.5; 4], stops: vec![(0., k as u32, 1.), (1., 0xFF, 0.)] });
            Command::Figure(Box::new(Figure { contours: vec![(vec![(0., 0.), (90., 0.), (90., 60.), (0., 60.)], true)], fill, stroke: None }))
        };
        let write = |n: usize| {
            let page = Page { width: 200., height: 200., commands: (0..n).map(figure).collect(), ..Default::default() };
            create_with(&[page], &Options::default(), &AtomicBool::new(false)).unwrap().len()
        };
        let (few, many) = (write(MANY_FADES), write(3 * MANY_FADES));
        assert!(many < few + few / 2, "{few} {many}");
    }
    #[test]
    fn straight_lines_keep_their_dashes() {
        let write = |dash, thickness| {
            let line = Command::Line { x0: 0., y0: 9., x1: 90., y1: 9., thickness, color: 0, dash };
            let page = Page { width: 200., height: 200., commands: vec![line], ..Default::default() };
            let (_, streams) = crate::tags_tests::read(&create_with(&[page], &Options::default(), &AtomicBool::new(false)).unwrap());
            let s = streams.concat();
            s.split_once('[').map(|x| x.1.split(']').next().unwrap().trim().to_string())
        };
        let numbers = |s: Option<String>| s.map(|s| s.split(' ').map(|x| x.parse::<f32>().unwrap()).collect::<Vec<_>>());
        assert_eq!(numbers(write(Dash::Solid, 1.)), None);
        assert_eq!(numbers(write(Dash::Points, 0.5)), Some(vec![1.]));
        assert_eq!(numbers(write(Dash::Dashed, 1.)), Some(vec![3.]));
        assert_eq!(numbers(write(Dash::Pattern(&[4, 2, 1, 2]), 2.)), Some(vec![8., 4., 2., 4.]));
        assert_eq!(numbers(write(Dash::Pattern(&[]), 1.)), None);
    }
    /// Thousands of shapes with a repeated picture have it once, and their outline once each.
    #[test]
    fn a_repeated_picture_is_there_once() {
        let png = |w: u32, h: u32| Arc::new(render::image_write::png_of(&image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255])).into()).unwrap());
        let data = png(20, 20);
        let figure = |k: usize, clip: [f32; 4]| {
            let t = render::tiles::Tiled { data: data.clone(), clip, m: [10., 0., 0., 10., k as f32, 0.], count: [20, 20], flips: [Some(false), None], alpha: 0.5, look: Default::default() };
            Command::Figure(Box::new(Figure { contours: vec![(vec![(0., 0.), (150., 0.), (150., 150.), (0., 150.)], true)], fill: Some(Paint::Tiled(Box::new(t))), stroke: None }))
        };
        let write = |n: usize, clip: [f32; 4]| {
            let page = Page { width: 200., height: 200., commands: (0..n).map(|k| figure(k, clip)).collect(), ..Default::default() };
            create_with(&[page], &Options::default(), &AtomicBool::new(false)).unwrap()
        };
        let (one, many) = (write(1, [0.; 4]), write(2000, [0.; 4]));
        assert!(many.len() < one.len() + 60_000, "{} {}", one.len(), many.len());
        let times = |b: &[u8], w: &[u8]| b.windows(w.len()).filter(|x| *x == w).count();
        assert_eq!((times(&many, b"/Subtype/Form"), times(&many, b"/Subtype/Image")), (1, 1));
        // Nonsense draws nothing, and does not fail.
        for m in [[0.; 6], [f32::NAN, 0., 0., 1., 0., 0.], [1e30, 0., 0., 1e30, 0., 0.]] {
            let mut c = figure(0, [0.; 4]);
            if let Command::Figure(g) = &mut c {
                if let Some(Paint::Tiled(t)) = &mut g.fill {
                    t.m = m;
                }
            }
            create_with(&[Page { width: 200., height: 200., commands: vec![c], ..Default::default() }], &Options::default(), &AtomicBool::new(false)).unwrap();
        }
        assert!(!write(1, [0.2, 0.1, 0., 0.3]).is_empty());
    }
    #[test]
    fn a_gradient_that_fades_is_a_single_picture_under_its_shape() {
        let write = |fill: Paint| {
            let c = vec![(10., 20.), (110., 20.), (110., 70.), (10., 70.)];
            let page = Page { width: 200., height: 200., commands: vec![Command::Figure(Box::new(Figure { contours: vec![(c, true)], fill: Some(fill), stroke: None }))], ..Default::default() };
            let (objects, streams) = tags_tests::read(&create_with(&[page], &Options::default(), &AtomicBool::new(false)).unwrap());
            objects + &streams.concat()
        };
        let stops = |a: f32| vec![(0., 0xFF0000, a), (1., 0xFF, 1.)];
        // From right to left, half out of the shape: one row, as wide as the shape, the other way round.
        let t = write(Paint::Linear { a: (110., 0.), b: (-90., 0.), stops: stops(0.) });
        assert!(t.contains("/Width 150/Height 1/") && t.contains(" -100 0 0 -50 110 180 cm "), "{t}");
        let t = write(Paint::Radial { center: (10., 20.), radio: 100., stops: stops(0.) });
        assert!(t.contains("/Width 150/Height 75/") && t.contains(" 100 0 0 50 10 130 cm "), "{t}");
        // Twice as wide as high: a picture of the part under the shape, even with one opacity.
        let oval = [100., 0., 0., 50., 10., 20.];
        let t = write(Paint::Oval { m: oval, stops: stops(0.) });
        assert!(t.contains("/Width 150/Height 75/") && t.contains(" 100 0 0 50 10 130 cm "), "{t}");
        let t = write(Paint::Oval { m: oval, stops: stops(1.) });
        assert!(t.contains("/Width 150/Height 75/") && !t.contains("/ShadingType"), "{t}");
        for m in [[0.; 6], [f32::NAN; 6], [f32::MAX; 6], [1e-30, 0., 0., 1e-30, 0., 0.]] {
            write(Paint::Oval { m, stops: stops(0.) });
            write(Paint::Oval { m, stops: stops(1.) });
        }
        // With the same opacity all along, a shading.
        let t = write(Paint::Linear { a: (110., 0.), b: (-90., 0.), stops: stops(1.) });
        assert!(!t.contains("/Subtype/Image") && t.contains("/Coords[110 200 -90 200]"), "{t}");
        // Those without size do not break it.
        for (a, b) in [((5., 5.), (5., 5.)), ((f32::NAN, 0.), (1., 1.)), ((0., 0.), (f32::MAX, f32::MAX))] {
            write(Paint::Linear { a, b, stops: stops(0.) });
        }
        write(Paint::Radial { center: (0., 0.), radio: f32::MIN_POSITIVE, stops: stops(0.) });
    }
    #[test]
    fn a_rectangular_gradient_that_fades_is_a_single_picture() {
        let figure = |a: f32| {
            let c = vec![(0., 0.), (90., 0.), (90., 60.), (0., 60.)];
            let fill = Some(Paint::Rectangular { m: [90., 0., 0., 60., 0., 0.], focus: [0.5; 4], stops: vec![(0., 0xFF0000, 1.), (1., 0xFF, a)] });
            Command::Figure(Box::new(Figure { contours: vec![(c, true)], fill, stroke: None }))
        };
        let write = |a: f32| {
            let page = Page { width: 200., height: 200., commands: vec![figure(a), figure(a)], ..Default::default() };
            String::from_utf8_lossy(&create_with(&[page], &Options::default(), &AtomicBool::new(false)).unwrap()).matches("/Subtype/Image").count()
        };
        // The picture and its mask, once for both.
        assert_eq!([write(0.), write(1.)], [2, 0]);
    }
    #[test]
    fn numbers() {
        assert_eq!([n(1.), n(-0.001), n(2.5), n(f32::NAN), n(100.)], ["1", "0", "2.5", "0", "100"]);
        // The same as with `format!`, which is how it used to be done: ties, signs, limits and random values.
        let before = |x: f32| {
            if !x.is_finite() {
                return "0".to_string();
            }
            let s = format!("{:.2}", x.clamp(-1e6, 1e6));
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" || s.is_empty() { "0".into() } else { s.to_string() }
        };
        let mut v: Vec<f32> = (-5000..5000).map(|i| i as f32 / 1000.).collect();
        v.extend((-4000..4000).map(|i| i as f32 / 800.));
        v.extend([0.125, -0.125, 0.375, 0.005, -0.005, 1e6, -1e6, 2e7, -2e7, 999999.99, 0.0049, -0.0049, f32::MIN_POSITIVE, f32::INFINITY]);
        let mut a = 0x12345678u32;
        for _ in 0..200_000 {
            a ^= a << 13;
            a ^= a >> 17;
            a ^= a << 5;
            v.push(f32::from_bits(a));
            v.push((a % 2_000_000_000) as f32 / 1000. - 1e6);
        }
        for x in v {
            assert_eq!(n(x), before(x), "{x:e}");
        }
        for c in [0, 0xFFFFFF, 0x123456, 0x808080, 0x010203] {
            let before = [c >> 16, c >> 8, c].map(|x| format!("{:.3}", (x & 255) as f32 / 255.)).join(" ").replace(".000", "");
            assert_eq!(rgb(c), before);
        }
    }
    #[test]
    fn valid_structure() {
        let mut f = render::Fonts::default();
        let mut p = Page { width: 200., height: 100., ..Default::default() };
        for (i, (c, t)) in [("Carlito", "Hola ñ fi"), ("Liberation Serif", "Otra 😀 €")].iter().enumerate() {
            let c = f.find(c, i == 1, i == 1);
            p.commands.push(Command::Text { x: 10., y: 20. + 30. * i as f32, size: 12., color: 0xFF, shape: f.shape_text(&c, t), rotation: 30. * i as f32 });
        }
        p.commands.push(Command::Clip { x: 0., y: 0., w: 5., h: 5. });
        p.commands.push(Command::Overlay { x: 0., y: 0., w: 9., h: 9., color: 1, alpha: 0.5 });
        let mut png = vec![];
        image::RgbaImage::from_pixel(3, 3, image::Rgba([1, 2, 3, 128])).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        p.commands.push(Command::Image { x: 0., y: 0., w: 9., h: 9., data: Arc::new(png), clip: [0., 0.5, 0., 0.] });
        let b = create(&[p.clone(), p], "Título", &AtomicBool::new(false)).unwrap();
        // Each object is where the index says.
        let t = String::from_utf8_lossy(&b).into_owned();
        let x: usize = t.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let table = std::str::from_utf8(&b[x..]).unwrap();
        for (i, l) in table.lines().skip(3).take_while(|l| l.ends_with("n ")).enumerate() {
            let s: usize = l[..10].parse().unwrap();
            assert!(b[s..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {}", i + 1);
        }
        // Opacity for fills and for strokes.
        assert!(table.is_ascii() && t.contains("/V50<</ca 0.5/CA 0.5>>"));
        assert!(create(&[], "", &AtomicBool::new(true)).is_some());
    }
}

//! Font lookup and conversion of text into glyphs.
#[cfg(not(all(unix, not(target_os = "macos"))))]
use crate::catalog::{Fontconfig, Pattern, UnicodeCoverage, FC_FAMILY, FC_SLANT, FC_WEIGHT};
#[cfg(all(unix, not(target_os = "macos")))]
use fontconfig::{Fontconfig, Pattern, UnicodeCoverage, FC_FAMILY, FC_SLANT, FC_WEIGHT};
use ooxml::fast_hash::FastMap;
use ooxml::light_sort::LightSort;
use std::collections::{BTreeSet, HashMap};
use std::ffi::CString;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock, RwLockReadGuard};
use swash::shape::{Direction, ShapeContext};
use swash::text::{Codepoint, Script};
use swash::{CacheKey, FontRef};

mod described;
pub use described::WithTable;

enum Data {
    Fixed(&'static [u8]),
    Map(memmap2::Mmap),
    Owned(Vec<u8>),
}
impl Data {
    fn bytes(&self) -> &[u8] {
        match self {
            Data::Fixed(b) => b,
            Data::Map(m) => m,
            Data::Owned(v) => v,
        }
    }
}
/// An installed font looked for only if a character needs it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StandIn {
    family: String,
    /// If that one is not installed: `serif`, `monospace`.
    generic: Option<&'static str>,
    bold: bool,
    italic: bool,
}
pub struct Face {
    data: Data,
    offset: u32,
    cache: CacheKey,
    pub key: u64,
    pub family: String,
    /// The family has no bold or italic of its own: it is synthesised.
    pub fake_bold: bool,
    pub fake_italic: bool,
    pub weight: Option<f32>,
    /// Proportions relative to the font size.
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub x_height: f32,
    /// For a font carried by a document: what draws the characters it lacks.
    stand_in: Option<StandIn>,
    /// It takes the place of one that is not here and whose measures nobody knows.
    pub unknown: bool,
}
/// The height PowerPoint gives to a line of most fonts, for a size of 1.
const USUAL_LINE: f32 = 1.212;
/// How the names of fonts begin whose own lines are taller than that.
const TALL: [&str; 11] = ["noto", "open sans", "segoe", "arial black", "meiryo", "malgun gothic", "microsoft yahei", "microsoft jhenghei", "nirmala", "leelawadee", "poppins"];
impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Cara({})", self.family)
    }
}
impl Face {
    fn fresh(data: Data, index: usize, family: String, bold: bool, italic: bool) -> Option<Face> {
        static KEY: AtomicU64 = AtomicU64::new(1);
        let f = FontRef::from_index(data.bytes(), index)?;
        let m = f.metrics(&[]);
        let em = m.units_per_em as f32;
        if em <= 0. {
            return None;
        }
        let at = f.attributes();
        let axis = f.variations().find(|v| v.tag() == swash::tag_from_bytes(b"wght"));
        let weight = axis.map(|v| if bold { 700f32 } else { 400. }.clamp(v.min_value(), v.max_value()));
        let (offset, cache) = (f.offset, f.key);
        Some(Face {
            offset,
            cache,
            key: KEY.fetch_add(1, Ordering::Relaxed),
            family,
            fake_bold: bold && weight.is_none() && at.weight().0 < 600,
            fake_italic: italic && at.style() == swash::Style::Normal,
            weight,
            ascent: m.ascent / em,
            descent: m.descent / em,
            line_gap: m.leading / em,
            x_height: if m.x_height > 0. { m.x_height / em } else { 0.5 },
            stand_in: None,
            unknown: false,
            data,
        })
    }
    /// Whether its letters are seen bold and italic, of their own or synthesised.
    pub fn bold_italic(&self) -> (bool, bool) {
        let at = self.font().attributes();
        (self.fake_bold || self.weight.map_or(at.weight().0 >= 600, |w| w >= 600.), self.fake_italic || at.style() != swash::Style::Normal)
    }
    /// How much a line of a slide takes over and under its base. Unless it goes as it is, one that takes
    /// the place of another does not bring lines taller than those of nearly all fonts, that the text
    /// was not made for. As it is, as in LibreOffice, that leaves out the gap the font asks for.
    pub fn line(&self, as_it_is: bool) -> (f32, f32) {
        if as_it_is && self.ascent + self.descent > 0. {
            return (self.ascent, self.descent);
        }
        let (up, down) = (self.ascent + self.line_gap, self.descent);
        let k = if self.unknown { (USUAL_LINE / (up + down)).min(1.) } else { 1. };
        (up * k, down * k)
    }
    pub fn font(&self) -> FontRef<'_> {
        FontRef { data: self.data.bytes(), offset: self.offset, key: self.cache }
    }
    /// The font as a file of its own, of at most `most` bytes, and whether it has all the weights.
    /// `None` if it is larger, or if its owner does not let it go in documents.
    pub fn file(&self, most: usize) -> Option<(Vec<u8>, bool)> {
        // Those of a collection share tables: what counts is the font on its own.
        let b = fontfile::alone(self.data.bytes(), self.offset as usize).filter(|b| b.len() <= most && fontfile::may_be_carried(b))?;
        Some((b, self.weight.is_some()))
    }
    /// Average width of its letters, relative to the font size.
    pub fn average_width(&self) -> f32 {
        let m = self.font().metrics(&[]);
        m.average_width / (m.units_per_em as f32).max(1.)
    }
    /// Whether it draws `c` itself.
    pub fn has(&self, c: char) -> bool {
        self.font().charmap().map(c) != 0
    }
    pub fn variations(&self) -> impl Iterator<Item = (&'static str, f32)> {
        self.weight.map(|p| ("wght", p)).into_iter()
    }
    pub fn height(&self) -> f32 {
        self.ascent + self.descent + self.line_gap
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub id: u16,
    /// Position and advance in ems (multiply by the size).
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    /// Byte of the text it comes from.
    pub byte: u32,
    pub face: u8,
}
/// Most bytes of a font name looked up. Names come from files; real families are far shorter,
/// and fontconfig takes seconds to match a name of a megabyte.
const MAX_FONT_NAME: usize = 256;

/// `n` cut to `MAX_FONT_NAME` bytes, at a character boundary.
fn font_name(n: &str) -> &str {
    if n.len() <= MAX_FONT_NAME {
        return n;
    }
    let mut i = MAX_FONT_NAME;
    while !n.is_char_boundary(i) {
        i -= 1;
    }
    &n[..i]
}

/// The name of a font without the mark of the fonts taken from a PDF: `Garamond (PDF 2)` is
/// `Garamond` where the document that carries it is not at hand.
pub fn without_mark(n: &str) -> &str {
    let Some((base, mark)) = n.trim_end().rsplit_once(" (PDF") else { return n };
    let own = mark.strip_suffix(')').is_some_and(|m| m.is_empty() || m.strip_prefix(' ').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())));
    if own && !base.is_empty() { base } else { n }
}

#[derive(Debug)]
pub struct Shape {
    pub text: Box<str>,
    pub faces: Vec<Arc<Face>>,
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    /// Right to left: the glyphs are in visual order, and the text starts on the right.
    pub rtl: bool,
    pub look: crate::LetterLook,
}
impl Shape {
    /// Bytes it takes in the cache, its text twice.
    fn weight(&self) -> usize {
        160 + 2 * self.text.len() + self.glyphs.capacity() * std::mem::size_of::<Glyph>() + self.faces.capacity() * 8
    }
    /// Distance from the left to the place before byte `b` (after the end for `b` past it), in ems.
    pub fn x_of(&self, b: usize) -> f32 {
        if self.reordered() {
            return self.caret(b);
        }
        self.glyphs.iter().filter(|g| (g.byte as usize) < b).map(|g| g.advance).sum()
    }
    /// Whether some letters do not follow the order of the text: it is right to left, or has a part that is.
    fn reordered(&self) -> bool {
        self.rtl || crate::bidi::has_rtl(&self.text)
    }
    /// The stretches, from left to right and in ems, that the bytes from `a` to `b` take: more than
    /// one when the text goes in both directions.
    pub fn spans(&self, a: usize, b: usize) -> Vec<(f32, f32)> {
        if !self.reordered() {
            return vec![(self.x_of(a), self.x_of(b))];
        }
        let mut v: Vec<(f32, f32)> = vec![];
        let mut x = 0.;
        for g in &self.glyphs {
            let (l, r) = (x, x + g.advance);
            x = r;
            if (a..b).contains(&(g.byte as usize)) {
                match v.last_mut() {
                    Some(s) if s.1 >= l - 1e-4 => s.1 = r,
                    _ => v.push((l, r)),
                }
            }
        }
        v
    }
    /// Width of the text before byte `b`, in whatever direction it runs, in ems.
    pub fn advance_to(&self, b: usize) -> f32 {
        self.glyphs.iter().filter(|g| (g.byte as usize) < b).map(|g| g.advance).sum()
    }
    /// Whether the glyph at `k` runs right to left, judged by its neighbours (shapes of a
    /// mixed line hold runs of both directions).
    fn glyph_rtl(&self, k: usize) -> bool {
        let b = self.glyphs[k].byte;
        if let Some(p) = self.glyphs[..k].iter().rev().find(|g| g.byte != b) {
            return p.byte > b;
        }
        if let Some(n) = self.glyphs[k + 1..].iter().find(|g| g.byte != b) {
            return n.byte < b;
        }
        self.rtl
    }
    /// The caret before byte `b` of a shape in visual order: by the character that starts
    /// there (its start edge), or after the end, by the last one before it (its end edge).
    fn caret(&self, b: usize) -> f32 {
        // (byte, left, right, glyph) of the closest character at or after `b`, and before it.
        let mut next: Option<(u32, f32, f32, usize)> = None;
        let mut prev: Option<(u32, f32, f32, usize)> = None;
        let mut x = 0.;
        for (k, g) in self.glyphs.iter().enumerate() {
            let (l, r) = (x, x + g.advance);
            x = r;
            let slot = if g.byte as usize >= b { &mut next } else { &mut prev };
            let better = |s: &Option<(u32, f32, f32, usize)>| s.is_none_or(|s| if g.byte as usize >= b { g.byte < s.0 } else { g.byte > s.0 });
            match slot {
                Some(s) if s.0 == g.byte => {
                    s.1 = s.1.min(l);
                    s.2 = s.2.max(r);
                }
                _ if better(slot) => *slot = Some((g.byte, l, r, k)),
                _ => {}
            }
        }
        match (next, prev) {
            (Some((_, l, r, k)), _) => if self.glyph_rtl(k) { r } else { l },
            (None, Some((_, l, r, k))) => if self.glyph_rtl(k) { l } else { r },
            _ => if self.rtl { self.width } else { 0. },
        }
    }
    /// The part from byte `b` on, taken from these glyphs without shaping again. Only for text
    /// in order (left to right) cut where a glyph begins; `None` otherwise.
    pub fn tail(&self, b: usize) -> Option<Shape> {
        let k = self.glyphs.partition_point(|g| (g.byte as usize) < b);
        let at_glyph = self.glyphs.get(k).is_some_and(|g| g.byte as usize == b);
        if self.rtl || !at_glyph || !self.text.is_char_boundary(b) || self.glyphs.windows(2).any(|w| w[0].byte > w[1].byte) {
            return None;
        }
        let x0: f32 = self.glyphs[..k].iter().map(|g| g.advance).sum();
        let glyphs = self.glyphs[k..].iter().map(|g| Glyph { x: g.x - x0, byte: g.byte - b as u32, ..*g }).collect();
        Some(Shape { text: self.text[b..].into(), faces: self.faces.clone(), glyphs, width: self.width - x0, rtl: false, look: self.look })
    }
    /// Byte closest to distance `x`, in ems.
    pub fn byte_at(&self, x: f32) -> usize {
        if self.reordered() {
            // Each glyph offers the caret on both of its edges: before its character on its
            // start edge, and before the next character on the other.
            let mut bytes: Vec<u32> = self.glyphs.iter().map(|g| g.byte).collect();
            bytes.sort_unstable();
            bytes.dedup();
            let after = |b: u32| bytes.get(bytes.partition_point(|x| *x <= b)).map_or(self.text.len(), |x| *x as usize);
            let (mut best, mut dist) = (0, f32::INFINITY);
            let mut a = 0.;
            for (k, g) in self.glyphs.iter().enumerate() {
                let rtl = self.glyph_rtl(k);
                let (start, end) = if rtl { (a + g.advance, a) } else { (a, a + g.advance) };
                for (edge, byte) in [(start, g.byte as usize), (end, after(g.byte))] {
                    if (edge - x).abs() < dist {
                        (best, dist) = (byte, (edge - x).abs());
                    }
                }
                a += g.advance;
            }
            return best;
        }
        let mut a = 0.;
        for g in &self.glyphs {
            if a + g.advance / 2. > x {
                return g.byte as usize;
            }
            a += g.advance;
        }
        self.text.len()
    }
}

macro_rules! bundled {
    ($f:literal) => {
        include_bytes!(concat!("../fonts/", $f)) as &'static [u8]
    };
}

/// A bundled face that few documents use, deflated by `build.rs`: inflated the first time, in one
/// or two milliseconds.
macro_rules! rare {
    ($f:literal) => {{
        static FACE: OnceLock<Vec<u8>> = OnceLock::new();
        &FACE.get_or_init(|| inflate(include_bytes!(concat!(env!("OUT_DIR"), "/", $f, ".z"))))[..]
    }};
}
pub(crate) fn inflate(z: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(3 * z.len());
    // It is in the program itself: it cannot be wrong.
    let _ = std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(z), &mut o);
    o
}

type FaceKey = (String, bool, bool);

/// Characters of numbers, dates and times. Shaped once each per face: a sheet has thousands
/// of different numbers, and shaping every one was a good part of exporting it.
const FAST_CHARS: &[u8; 20] = b"0123456789.,-+%:/() ";
const NR: usize = FAST_CHARS.len();
/// Those glyphs alone, and the advance of each one before each other (kerning), shaped the
/// first time they are needed: a face only pays for the pairs its numbers use.
struct Fast {
    /// `None` until needed; `Some(None)` if that character needs swash (missing, several glyphs).
    singles: [Option<Option<Glyph>>; NR],
    /// NaN until needed; infinite if that pair is shaped in some other way (a ligature, an
    /// alternate) and needs swash.
    before: [[f32; NR]; NR],
}

/// Built by `tools/symbols.py`.
const SYMBOLS: &[u8] = bundled!("Symbols.ttf");

/// Whether the bundled symbol font draws `c`.
pub fn has_symbol(c: char) -> bool {
    static S: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    S.get_or_init(|| FontRef::from_index(SYMBOLS, 0)).is_some_and(|f| f.charmap().map(c) != 0)
}

/// Whether the interface can draw `c` with the bundled fonts alone, without fontconfig.
pub fn no_fallback(c: char) -> bool {
    static C: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    let carlito = C.get_or_init(|| FontRef::from_index(bundled!("Carlito-Regular.ttf"), 0));
    carlito.is_some_and(|f| f.charmap().map(c) != 0) || has_symbol(c)
}

/// Whether `c` is shown as an emoji on its own; others are only before U+FE0F.
fn is_emoji(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f300}'..='\u{1f64f}' | '\u{1f680}'..='\u{1f6ff}' | '\u{1f900}'..='\u{1faff}')
}

pub struct Fonts {
    faces: FastMap<FaceKey, Arc<Face>>,
    /// The last ones that `find` gave, by the name as it was asked for: a sheet or a slide asks
    /// for the same few again and again, once for each text.
    recent: [Option<(FaceKey, Arc<Face>)>; 4],
    oldest: usize,
    reserved: HashMap<(u32, bool), Option<Arc<Face>>>,
    near: HashMap<StandIn, Arc<Face>>,
    /// The bundled symbol font, regular and bold, opened on first use.
    symbols: [Option<Arc<Face>>; 2],
    /// The font of emoji, or that there is none, once looked for.
    emoji: Option<Option<Arc<Face>>>,
    cx: ShapeContext,
    shapes: FastMap<u64, FastMap<Box<str>, Arc<Shape>>>,
    /// Per face: the glyph of each character of `FAST_CHARS`, if they never affect each other.
    fast: FastMap<u64, Box<Fast>>,
    num_shapes: usize,
    /// Bytes they take.
    shapes_weight: usize,
    /// The fonts carried by documents that `shapes` keeps in memory.
    own: Vec<Arc<Face>>,
    of_document: Option<described::OfDocument>,
    /// Requested fonts that are missing, with the one used in their place.
    pub substituted: BTreeSet<(String, String)>,
    pub(crate) charts: crate::charts::Cache,
    pub(crate) fontwork: crate::fontwork::Cache,
    /// The texts that ask something of their font.
    pub(crate) featured: Option<Box<crate::featured::Cache>>,
}
/// What says that pairs of letters do not come closer.
fn no_kern(kern: bool) -> &'static [([u8; 4], u16)] {
    const NO: &[([u8; 4], u16)] = &[([b'k', b'e', b'r', b'n'], 0)];
    if kern { &[] } else { NO }
}

impl Default for Fonts {
    fn default() -> Self {
        Fonts {
            faces: Default::default(),
            recent: Default::default(),
            oldest: 0,
            reserved: HashMap::new(),
            near: HashMap::new(),
            symbols: [None, None],
            emoji: None,
            cx: ShapeContext::with_max_entries(16),
            shapes: Default::default(),
            fast: Default::default(),
            num_shapes: 0,
            shapes_weight: 0,
            own: vec![],
            of_document: None,
            substituted: BTreeSet::new(),
            charts: Default::default(),
            fontwork: Default::default(),
            featured: None,
        }
    }
}

/// Fontconfig, shared by every `Fonts`: loading its configuration takes 10 to 20 ms. Whoever asks it
/// something holds it, and it is started only once each time: each start needs an end of its own.
static FC: RwLock<Option<Fontconfig>> = RwLock::new(None);
struct Installed(RwLockReadGuard<'static, Option<Fontconfig>>);
impl std::ops::Deref for Installed {
    type Target = Fontconfig;
    fn deref(&self) -> &Fontconfig {
        self.0.as_ref().expect("it is started")
    }
}
fn fc() -> Option<Installed> {
    // Between starting it and holding it somebody may let it go: once more, then.
    for _ in 0..8 {
        let held = FC.read().unwrap_or_else(|e| e.into_inner());
        if held.is_some() {
            return Some(Installed(held));
        }
        drop(held);
        let mut own = FC.write().unwrap_or_else(|e| e.into_inner());
        if own.is_none() {
            *own = Some(Fontconfig::new()?);
        }
    }
    None
}
/// Lets go of what fontconfig keeps, with nothing open: some 50,000 pieces, that loaded in the middle of
/// a session lie between what is freed later and keep it from going back to the system. It is loaded
/// again when a font is looked for.
pub fn let_go_of_installed() {
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Ok(mut own) = FC.try_write() {
        if own.take().is_some() {
            // SAFETY: it was started once, and nobody has anything of it, or `FC` would be held.
            unsafe { fontconfig_sys::FcFini() };
        }
    }
}

/// The installed font nearest to what is asked. That of the library (0.11) keeps for ever each one it finds.
#[cfg(all(unix, not(target_os = "macos")))]
fn nearest<'a>(fc: &'a Fontconfig, p: &mut Pattern) -> Option<Pattern<'a>> {
    p.config_substitute().ok()?;
    p.default_substitute();
    // SAFETY: the pattern lives while it is asked; what comes is ours, and `from_pattern` holds it for
    // itself, so ours is let go of.
    unsafe {
        let mut said = fontconfig_sys::FcResultNoMatch;
        let found = fontconfig_sys::FcFontMatch(std::ptr::null_mut(), p.as_mut_ptr(), &mut said);
        if found.is_null() {
            return None;
        }
        let m = Pattern::from_pattern(fc, found);
        fontconfig_sys::FcPatternDestroy(found);
        Some(m)
    }
}
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn nearest<'a>(_: &'a Fontconfig, p: &mut Pattern<'a>) -> Option<Pattern<'a>> {
    p.font_match().ok()
}

/// Marks the shapes that go right to left.
const RTL: u64 = 1 << 63;
/// Families drawn with the bundled fonts, whatever is installed.
const BUNDLED_FAMILIES: [&str; 4] = ["Calibri", "Cambria", "Carlito", "Caladea"];
/// Bytes of shaped words that are kept.
const MAX_SHAPES: usize = 8 << 20;
/// More families than this are not listed.
const MAX_FAMILIES: usize = 20_000;

/// Every font family that can be used, bundled ones included, sorted by name. It asks the
/// system (tens of milliseconds with many fonts): call it from another thread.
pub fn families() -> Vec<String> {
    let mut v = installed();
    v.extend(BUNDLED_FAMILIES.map(String::from));
    v.retain(|f| !f.trim().is_empty() && f.len() <= MAX_FONT_NAME && !f.starts_with('.') && !f.contains(char::is_control));
    v.light_sort_by_cached_key(|f| f.to_lowercase());
    v.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    v.truncate(MAX_FAMILIES);
    v
}
#[cfg(all(unix, not(target_os = "macos")))]
fn installed() -> Vec<String> {
    use fontconfig::{ObjectSet, FC_FONTFORMAT};
    let list = || {
        let fc = fc()?;
        let mut o = ObjectSet::new(&fc).ok()?;
        o.add(FC_FAMILY).ok()?;
        o.add(FC_FONTFORMAT).ok()?;
        let set = fontconfig::list_fonts(&Pattern::new(&fc).ok()?, Some(&o)).ok()?;
        // Bitmap and PostScript Type 1 fonts are not read here (`Face::fresh`).
        let read = |p: &Pattern| p.get_string(FC_FONTFORMAT).is_ok_and(|f| matches!(f, "TrueType" | "CFF"));
        Some(set.iter().filter(read).filter_map(|p| p.get_string(FC_FAMILY).ok().map(String::from)).collect())
    };
    list().unwrap_or_default()
}
#[cfg(not(all(unix, not(target_os = "macos"))))]
fn installed() -> Vec<String> {
    fc().map(|f| f.families()).unwrap_or_default()
}

/// A font that may have a character the requested one lacks.
struct Candidate {
    path: Option<String>,
    index: usize,
    family: Option<String>,
}
impl Candidate {
    fn of(m: &Pattern) -> Self {
        Candidate { path: m.filename().ok().map(String::from), index: (m.face_index().unwrap_or(0) & 0xFFFF) as usize, family: m.get_string(FC_FAMILY).ok().map(String::from) }
    }
}
/// Asks `sort_fonts` to drop fonts that add no coverage (see `candidates`).
#[cfg(all(unix, not(target_os = "macos")))]
const CROP: UnicodeCoverage = UnicodeCoverage::NoTrim;
#[cfg(not(all(unix, not(target_os = "macos"))))]
const CROP: UnicodeCoverage = UnicodeCoverage::Trim;
/// System fonts sorted by closeness to sans-serif, as fontconfig gives them; computed once.
fn candidates(bold: bool) -> &'static [Candidate] {
    static C: [OnceLock<Vec<Candidate>>; 2] = [OnceLock::new(), OnceLock::new()];
    C[bold as usize].get_or_init(|| {
        let Some(fc) = fc() else { return vec![] };
        let Ok(mut p) = Pattern::new(&fc) else { return vec![] };
        if p.add_string(FC_FAMILY, c"sans-serif").is_err() || p.add_integer(FC_WEIGHT, if bold { 200 } else { 80 }).is_err() {
            return vec![];
        }
        // sort_fonts does the substitutions fontconfig needs before sorting. The trimmed list
        // (fonts that add coverage) is what we want, but fontconfig 0.11 passes the enum's
        // discriminant as FcBool, so `NoTrim` (1) is the one that trims. `trim_is_inverted`
        // fails if a later release fixes that.
        let Ok(s) = p.sort_fonts(CROP) else { return vec![] };
        s.iter().take(400).map(|m| Candidate::of(&m)).collect()
    })
}
/// The first of `candidates` that gives something. With files still to read, the usual fonts are
/// tried before asking for all of them: they have most characters, and they are the first ones.
fn first_of<T>(bold: bool, mut f: impl FnMut(&Candidate) -> Option<T>) -> Option<T> {
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    if let Some(r) = fc().filter(|fc| fc.partly()).and_then(|fc| fc.usual(if bold { 200 } else { 80 }).find_map(|m| f(&Candidate::of(&m)))) {
        return Some(r);
    }
    candidates(bold).iter().find_map(&mut f)
}

fn open(p: &str) -> Option<Data> {
    let f = std::fs::File::open(p).ok()?;
    // SAFETY: installed fonts, opened read-only; they are not modified in normal use.
    unsafe { memmap2::Mmap::map(&f) }.ok().map(Data::Map)
}

/// Arial, Times and Courier have metric-compatible equivalents. `n` in lower case.
fn same_widths(n: &str, family: &str) -> bool {
    matches!(n, "arial" | "times new roman" | "courier new") && family.starts_with("Liberation")
}
/// Reasonable equivalents for modern Office fonts that do not exist here. `n` in lower case.
fn similar(n: &str) -> Option<&'static str> {
    match n {
        "aptos" | "aptos narrow" | "aptos display" | "segoe ui" | "candara" | "corbel" => Some("carlito"),
        "garamond" | "book antiqua" | "palatino linotype" | "georgia" | "constantia" => Some("caladea"),
        "helvetica neue" | "helvetica neue light" | "helvetica" | "verdana" | "tahoma" => Some("liberation sans"),
        _ => None,
    }
}

impl Fonts {
    fn bundled(n: &str, b: bool, i: bool) -> Option<(&'static [u8], &'static str)> {
        Some(match n {
            "carlito" | "calibri" | "calibri light" => (
                match (b, i) {
                    (false, false) => bundled!("Carlito-Regular.ttf"),
                    (true, false) => bundled!("Carlito-Bold.ttf"),
                    (false, true) => bundled!("Carlito-Italic.ttf"),
                    _ => rare!("Carlito-BoldItalic"),
                },
                "Carlito",
            ),
            "caladea" | "cambria" => (
                match (b, i) {
                    (false, false) => bundled!("Caladea-Regular.ttf"),
                    (true, false) => bundled!("Caladea-Bold.ttf"),
                    (false, true) => rare!("Caladea-Italic"),
                    _ => rare!("Caladea-BoldItalic"),
                },
                "Caladea",
            ),
            _ => return None,
        })
    }

    fn system(&self, n: &str, b: bool, i: bool) -> Option<(Arc<Face>, bool)> {
        let fc = fc()?;
        let mut p = Pattern::new(&fc).ok()?;
        p.add_string(FC_FAMILY, &CString::new(n).ok()?).ok()?;
        p.add_integer(FC_WEIGHT, if b { 200 } else { 80 }).ok()?;
        p.add_integer(FC_SLANT, if i { 100 } else { 0 }).ok()?;
        let m = nearest(&fc, &mut p)?;
        let family = m.get_string(FC_FAMILY).ok()?.to_string();
        let exact = family.eq_ignore_ascii_case(n);
        let face = Face::fresh(open(m.filename().ok()?)?, (m.face_index().unwrap_or(0) & 0xFFFF) as usize, family, b, i)?;
        Some((Arc::new(face), exact))
    }

    /// The requested font or the best substitute.
    pub fn find(&mut self, name: &str, bold: bool, italic: bool) -> Arc<Face> {
        if let Some((_, f)) = self.recent.iter().flatten().find(|(k, _)| k.0 == name && k.1 == bold && k.2 == italic) {
            return f.clone();
        }
        let f = self.described(name, bold, italic).unwrap_or_else(|| self.find_by_name(name, bold, italic));
        self.recent[self.oldest] = Some(((name.to_string(), bold, italic), f.clone()));
        self.oldest = (self.oldest + 1) % self.recent.len();
        f
    }
    fn find_by_name(&mut self, name: &str, bold: bool, italic: bool) -> Arc<Face> {
        let name = without_mark(font_name(name));
        let k = (name.to_lowercase(), bold, italic);
        if let Some(c) = self.faces.get(&k) {
            return c.clone();
        }
        let n = k.0.trim();
        let fixed_layout = |n: &str| {
            let (d, family) = Self::bundled(n, bold, italic)?;
            Face::fresh(Data::Fixed(d), 0, family.into(), bold, italic).map(Arc::new)
        };
        let face = fixed_layout(n).or_else(|| {
            let similar = similar(n);
            let r = self.system(name, bold, italic);
            let c = match (r, similar) {
                (Some((c, true)), _) => return Some(c),
                (r, Some(p)) => fixed_layout(p).or_else(|| self.system(p, bold, italic).map(|x| x.0)).or(r.map(|x| x.0)),
                (Some((c, _)), None) => Some(c),
                _ => None,
            }?;
            let same = same_widths(n, &c.family);
            if !same {
                self.substituted.insert((name.to_string(), c.family.clone()));
            }
            // Those that are tall themselves, and the ones of scripts that need the height.
            let tall = TALL.iter().any(|t| n.starts_with(t))
                || c.family.strip_prefix("Noto ").is_some_and(|f| !matches!(f, "Sans" | "Serif" | "Sans Mono") && !f.contains("CJK"));
            let mut c = c;
            if let Some(f) = Arc::get_mut(&mut c).filter(|_| !same && !tall && similar.is_none()) {
                f.unknown = true;
            }
            Some(c)
        });
        let face = face.or_else(|| fixed_layout("carlito")).expect("la fuente incluida es válida");
        self.faces.insert(k, face.clone());
        face
    }

    /// A font carried by a document. The characters it lacks are drawn with the installed one of
    /// the same name, or with one like `generic` (a name fontconfig knows) if there is none.
    /// The bytes are given to the font engine as they are: they must come from
    /// `fontfile::rebuild` or `fontfile::NewFont`, not from the file.
    pub fn embedded(data: Vec<u8>, family: &str, bold: bool, italic: bool, generic: Option<&'static str>) -> Option<Arc<Face>> {
        let mut f = Face::fresh(Data::Owned(data), 0, family.into(), bold, italic)?;
        f.stand_in = Some(StandIn { family: without_mark(family).into(), generic, bold, italic });
        Some(Arc::new(f))
    }
    fn near(&mut self, s: &StandIn) -> Arc<Face> {
        if let Some(f) = self.near.get(s) {
            return f.clone();
        }
        // The document has its font: nothing is reported as missing.
        let before = self.substituted.clone();
        let mut f = self.find_by_name(&s.family, s.bold, s.italic);
        if let Some(g) = s.generic.filter(|_| self.substituted.iter().any(|x| x.0 == font_name(&s.family))) {
            f = self.find_by_name(g, s.bold, s.italic);
        }
        self.substituted = before;
        self.near.insert(s.clone(), f.clone());
        f
    }

    /// A system font only if it is installed under that name. Does not record substitutions.
    pub fn exact(&mut self, name: &str) -> Option<Arc<Face>> {
        let name = font_name(name);
        let k = (format!("={}", name.to_lowercase()), false, false);
        if let Some(c) = self.faces.get(&k) {
            return Some(c.clone());
        }
        // The family is checked before opening anything: a substitute is not wanted here.
        let same = {
            let fc = fc()?;
            let mut p = Pattern::new(&fc).ok()?;
            p.add_string(FC_FAMILY, &CString::new(name).ok()?).ok()?;
            let m = nearest(&fc, &mut p)?;
            let on = m.get_string(FC_FAMILY).is_ok_and(|f| f.eq_ignore_ascii_case(name));
            on
        };
        if !same {
            return None;
        }
        let (c, exact) = self.system(name, false, false)?;
        exact.then(|| {
            self.faces.insert(k, c.clone());
            c
        })
    }

    /// The bundled symbol font (arrows, triangles, check marks, boxes): the interface uses
    /// them and asking fontconfig for them would delay the first frame by 10 to 20 ms.
    fn symbols(&mut self, bold: bool) -> Arc<Face> {
        self.symbols[bold as usize]
            .get_or_insert_with(|| Arc::new(Face::fresh(Data::Fixed(SYMBOLS), 0, "RustyOffice Symbols".into(), bold, false).expect("la fuente incluida es válida")))
            .clone()
    }

    /// Another system font that has the character.
    fn reserved(&mut self, c: char, bold: bool) -> Option<Arc<Face>> {
        if has_symbol(c) {
            return Some(self.symbols(bold));
        }
        let k = (c as u32, bold);
        if let Some(r) = self.reserved.get(&k) {
            return r.clone();
        }
        let already = self.reserved.values().flatten().find(|f| f.has(c)).cloned();
        let r = already.or_else(|| {
            first_of(bold, |m| {
                let d = open(m.path.as_deref()?)?;
                let face = Face::fresh(d, m.index, m.family.clone()?, bold, false)?;
                face.has(c).then(|| Arc::new(face))
            })
        });
        if self.reserved.len() > 4096 {
            self.reserved.clear();
        }
        self.reserved.insert(k, r.clone());
        r
    }

    /// A font of emoji: the first plain one that has them draws a face as an odd black sign.
    fn emoji(&mut self, c: char) -> Option<Arc<Face>> {
        self.emoji
            .get_or_insert_with(|| {
                first_of(false, |m| {
                    m.family.as_deref().filter(|f| f.to_ascii_lowercase().contains("emoji"))?;
                    Some(Arc::new(Face::fresh(open(m.path.as_deref()?)?, m.index, m.family.clone()?, false, false)?))
                })
            })
            .clone()
            .filter(|f| f.has(c))
    }

    pub fn shape_text(&mut self, face: &Arc<Face>, text: &str) -> Arc<Shape> {
        self.shape_kern(face, text, true)
    }
    /// The same, bringing pairs of letters closer (`kern`) or not, as text documents may ask.
    #[inline]
    pub fn shape_kern(&mut self, face: &Arc<Face>, text: &str, kern: bool) -> Arc<Shape> {
        let key = if kern { face.key } else { !face.key };
        if let Some(f) = self.shapes.get(&key).and_then(|m| m.get(text)) {
            return f.clone();
        }
        self.new_shape(key, face, text, kern)
    }
    /// The first time that it is asked for. Apart, so that finding the others is a few instructions
    /// where each word is laid out.
    #[cold]
    #[inline(never)]
    fn new_shape(&mut self, key: u64, face: &Arc<Face>, text: &str, kern: bool) -> Arc<Shape> {
        let f = Arc::new(self.shape_text_uncached(face, text, kern));
        if text.len() <= 64 {
            self.keep_shape(key, face, text, &f);
        }
        f
    }

    fn keep_shape(&mut self, key: u64, face: &Arc<Face>, text: &str, f: &Arc<Shape>) {
        if self.num_shapes > 20_000 || self.shapes_weight > MAX_SHAPES {
            self.shapes.clear();
            self.own.clear();
            (self.num_shapes, self.shapes_weight) = (0, 0);
        }
        if matches!(face.data, Data::Owned(_)) && !self.own.iter().any(|o| o.key == face.key) {
            self.forget_closed();
            self.own.push(face.clone());
        }
        self.num_shapes += 1;
        self.shapes_weight += f.weight();
        self.shapes.entry(key).or_default().insert(text.into(), f.clone());
    }
    /// Lets go of the fonts of documents that are no longer open: those held only by the shapes
    /// kept here (one reference each) and by `own`.
    pub fn forget_closed(&mut self) {
        self.featured = None;
        // The names of the last document laid out keep its fonts.
        if self.of_document.as_ref().is_some_and(|d| d.is_closed()) {
            self.of_document = None;
            self.recent = Default::default();
        }
        let Fonts { own, shapes, fast, num_shapes, shapes_weight, .. } = self;
        own.retain(|c| {
            let keys = [c.key, !c.key, c.key ^ RTL, !c.key ^ RTL];
            let kept: usize = keys.iter().filter_map(|k| shapes.get(k)).map(HashMap::len).sum();
            let open = Arc::strong_count(c) > kept + 1;
            if !open {
                let gone: usize = keys.iter().filter_map(|k| shapes.remove(k)).flat_map(HashMap::into_values).map(|f| f.weight()).sum();
                *shapes_weight = shapes_weight.saturating_sub(gone);
                fast.remove(&c.key);
                *num_shapes = num_shapes.saturating_sub(kept);
            }
            open
        });
    }

    /// Nothing is open: what is kept of the texts that there were goes. It is not much, but it is in
    /// small pieces among all that the documents took, and none of that could be given back. The
    /// fonts stay, as they are the files themselves.
    pub fn forget_texts(&mut self) {
        (self.shapes, self.fast, self.own) = Default::default();
        (self.num_shapes, self.shapes_weight) = (0, 0);
        self.cx = ShapeContext::with_max_entries(16);
        (self.charts, self.fontwork) = Default::default();
        self.substituted = BTreeSet::new();
        self.forget_closed();
    }
    /// The fonts carried by documents that are kept here.
    pub fn own(&self) -> &[Arc<Face>] {
        &self.own
    }

    /// One run of `text` in `face`, as `shape_text_uncached` shapes it, without fallbacks.
    fn run(&mut self, face: &Face, text: &str) -> Vec<swash::shape::cluster::Glyph> {
        let mut sh = self.cx.builder(face.font()).script(Script::Latin).direction(Direction::LeftToRight).size(1.).variations(face.variations()).build();
        sh.add_str(text);
        let mut v = vec![];
        sh.shape_with(|g| v.extend_from_slice(g.glyphs));
        v
    }
    /// The glyph of `FAST_CHARS[a]` alone in `face`, if swash gives one glyph for it.
    fn only(&mut self, face: &Face, r: &mut Fast, a: usize) -> Option<Glyph> {
        if r.singles[a].is_none() {
            let c = FAST_CHARS[a] as char;
            r.singles[a] = Some(match self.run(face, c.encode_utf8(&mut [0; 4]))[..] {
                [q] if c == ' ' || face.has(c) => Some(Glyph { id: q.id, x: q.x, y: q.y, advance: q.advance, byte: 0, face: 0 }),
                _ => None,
            });
        }
        r.singles[a].flatten()
    }
    /// The advance of `FAST_CHARS[a]` before `FAST_CHARS[b]`, if the pair is shaped as the two
    /// glyphs alone and only that advance changes (kerning).
    fn before(&mut self, face: &Face, r: &mut Fast, a: usize, b: usize) -> Option<f32> {
        if r.before[a][b].is_nan() {
            let (ga, gb) = (self.only(face, r, a), self.only(face, r, b));
            let para = [FAST_CHARS[a], FAST_CHARS[b]];
            let v = self.run(face, std::str::from_utf8(&para).unwrap_or_default());
            let same = |q: &swash::shape::cluster::Glyph, g: Option<Glyph>, advance: bool| {
                g.is_some_and(|g| q.id == g.id && q.x.to_bits() == g.x.to_bits() && q.y.to_bits() == g.y.to_bits() && (!advance || q.advance.to_bits() == g.advance.to_bits()))
            };
            let valid = v.len() == 2 && same(&v[0], ga, false) && same(&v[1], gb, true);
            r.before[a][b] = if valid { v[0].advance } else { f32::INFINITY };
        }
        r.before[a][b].is_finite().then_some(r.before[a][b])
    }
    /// `text` (only `FAST_CHARS`) from the glyphs alone and the kerning of each pair, without
    /// shaping it. Pairs are checked; no default feature of these faces looks further.
    fn fast(&mut self, face: &Face, text: &str, kern: bool) -> Option<(Vec<Glyph>, f32)> {
        let mut r = self.fast.remove(&face.key).unwrap_or_else(|| Box::new(Fast { singles: [None; NR], before: [[f32::NAN; NR]; NR] }));
        let k: Vec<usize> = text.bytes().map(|b| FAST_CHARS.iter().position(|r| *r == b).unwrap_or(0)).collect();
        let mut glyphs = Vec::with_capacity(k.len());
        let mut x = 0.;
        for (i, a) in k.iter().enumerate() {
            let Some(g) = self.only(face, &mut r, *a) else { break };
            let Some(advance) = k.get(i + 1).map_or(Some(g.advance), |b| self.before(face, &mut r, *a, *b).map(|v| if kern { v } else { g.advance })) else { break };
            glyphs.push(Glyph { x: g.x + x, byte: i as u32, advance, ..g });
            x += advance;
        }
        self.fast.insert(face.key, r);
        (glyphs.len() == k.len()).then_some((glyphs, x))
    }

    fn shape_text_uncached(&mut self, face: &Arc<Face>, text: &str, kern: bool) -> Shape {
        if !text.is_empty() && text.len() <= 64 && text.bytes().all(|b| FAST_CHARS.contains(&b)) {
            if let Some((glyphs, x)) = self.fast(face, text, kern) {
                return Shape { text: text.into(), faces: vec![face.clone()], glyphs, width: x, rtl: false, look: Default::default() };
            }
        }
        self.shape_runs(face, text, text, no_kern(kern), false)
    }

    /// `text` at an odd embedding level: right to left as a whole, mirrored brackets, glyphs in
    /// visual order. Cached like `shape_kern`.
    #[inline]
    pub fn shape_dir(&mut self, face: &Arc<Face>, text: &str, kern: bool, rtl: bool) -> Arc<Shape> {
        if rtl { self.shape_rtl(face, text, kern) } else { self.shape_kern(face, text, kern) }
    }
    #[inline(never)]
    fn shape_rtl(&mut self, face: &Arc<Face>, text: &str, kern: bool) -> Arc<Shape> {
        let key = if kern { face.key } else { !face.key } ^ RTL;
        if let Some(f) = self.shapes.get(&key).and_then(|m| m.get(text)) {
            return f.clone();
        }
        let mirrored = crate::bidi::mirrored(text);
        let f = Arc::new(self.shape_runs(face, text, &mirrored, no_kern(kern), true));
        if text.len() <= 64 {
            self.keep_shape(key, face, text, &f);
        }
        f
    }

    /// A whole line of mixed directions in visual order (Unicode's bidirectional algorithm, rules
    /// L1 and L2): for single-line texts such as cells and labels. `rtl`: the direction of the
    /// paragraph, or `None` to take it from the text. Text with nothing right to left is shaped
    /// as always.
    pub fn shape_line(&mut self, face: &Arc<Face>, text: &str, rtl: Option<bool>) -> Arc<Shape> {
        if rtl != Some(true) && !crate::bidi::has_rtl(text) {
            return self.shape_text(face, text);
        }
        let (base, mut levels) = crate::bidi::levels(text, rtl);
        crate::bidi::reset_trailing(text, &mut levels, base);
        // Runs of one level, in logical order.
        let runs = crate::bidi::runs(text, &levels);
        let order = crate::bidi::visual(&runs.iter().map(|r| r.2).collect::<Vec<_>>());
        let mut faces: Vec<Arc<Face>> = vec![face.clone()];
        let mut glyphs = Vec::with_capacity(text.len());
        let mut x = 0.;
        for k in order {
            let (a, b, l) = runs[k];
            let f = self.shape_dir(face, &text[a..b], true, l % 2 == 1);
            let map: Vec<u8> = f
                .faces
                .iter()
                .map(|c| {
                    let i = faces.iter().position(|o| Arc::ptr_eq(o, c)).unwrap_or_else(|| {
                        faces.push(c.clone());
                        faces.len() - 1
                    });
                    i.min(255) as u8
                })
                .collect();
            for g in &f.glyphs {
                glyphs.push(Glyph { x: g.x + x, byte: g.byte + a as u32, face: map.get(g.face as usize).copied().unwrap_or(0), ..*g });
            }
            x += f.width;
        }
        Arc::new(Shape { text: text.into(), faces, glyphs, width: x, rtl: base == 1, look: Default::default() })
    }

    /// Shapes `text` by runs of one font and script. `shaped` is the text given to the shaper
    /// (the same, or with mirrored brackets): same length, character by character. With
    /// `rtl`, every run goes right to left and the glyphs end in visual order.
    pub(crate) fn shape_runs(&mut self, face: &Arc<Face>, text: &str, shaped: &str, features: &[([u8; 4], u16)], rtl_all: bool) -> Shape {
        let mut faces = vec![face.clone()];
        // Runs with the same font and script.
        let mut runs: Vec<(usize, usize, usize, Script)> = vec![];
        // Which of the faces has the emoji: its space is as wide as they are.
        let mut pictures = None;
        for (i, c) in text.char_indices() {
            let end = i + c.len_utf8();
            let common = c.is_whitespace() || c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}');
            let s = c.script();
            let s = if matches!(s, Script::Common | Script::Inherited | Script::Unknown) { None } else { Some(s) };
            let emoji = (is_emoji(c) && !face.has(c) || c > '\u{a8}' && text[end..].starts_with('\u{fe0f}')).then(|| self.emoji(c)).flatten();
            if let Some(f) = emoji {
                let k = faces.iter().position(|x| x.key == f.key).unwrap_or_else(|| {
                    faces.push(f);
                    faces.len() - 1
                });
                pictures = Some(k);
                match runs.last_mut() {
                    Some(u) if u.2 == k => u.1 = end,
                    _ => runs.push((i, end, k, Script::Latin)),
                }
                continue;
            }
            if let Some(u) = runs.last_mut() {
                // A space after a fallback run stays in it only if that face has one: the
                // symbols face has none, and `✓ ` drew a missing-glyph box.
                let merges = if c.is_whitespace() { u.2 == 0 || faces[u.2].has(c) && !(pictures == Some(u.2) && face.has(c)) } else { common };
                if merges || (faces[u.2].has(c) && s.is_none_or(|s| s == u.3)) && (u.2 == 0 || !face.has(c)) {
                    u.1 = end;
                    continue;
                }
            }
            let k = if common || face.has(c) {
                0
            } else if let Some(k) = faces.iter().position(|x| x.has(c)) {
                k
            } else {
                let near = face.stand_in.as_ref().map(|s| self.near(s)).filter(|f| f.has(c));
                match near.or_else(|| self.reserved(c, face.fake_bold || face.weight == Some(700.))) {
                    Some(r) if faces.len() < 255 => {
                        faces.push(r);
                        faces.len() - 1
                    }
                    _ => 0,
                }
            };
            runs.push((i, end, k, s.unwrap_or(Script::Latin)));
        }
        let mut glyphs: Vec<Glyph> = Vec::with_capacity(text.len());
        let mut x = 0.;
        for (a, b, k, s) in runs {
            let f = faces[k].clone();
            // The digits of Arabic go from left to right, as all numbers do.
            let rtl = rtl_all || matches!(s, Script::Arabic | Script::Hebrew | Script::Syriac | Script::Thaana) && text[a..b].chars().any(crate::bidi::is_rtl_letter);
            let mut sh = self
                .cx
                .builder(f.font())
                .script(s)
                .direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight })
                .size(1.)
                .variations(f.variations())
                .features(features)
                .build();
            sh.add_str(shaped.get(a..b).unwrap_or(&text[a..b]));
            let begin = glyphs.len();
            sh.shape_with(|g| {
                for q in g.glyphs {
                    glyphs.push(Glyph {
                        id: q.id,
                        x: q.x,
                        y: q.y,
                        advance: q.advance,
                        byte: a as u32 + g.source.start,
                        face: k as u8,
                    });
                }
            });
            if rtl_all {
                continue;
            }
            if rtl {
                reverse_clusters(&mut glyphs[begin..]);
            }
            for g in &mut glyphs[begin..] {
                g.x += x;
                x += g.advance;
            }
        }
        if rtl_all {
            // Every run in logical order, each glyph too: all of it is turned at once.
            reverse_clusters(&mut glyphs);
            for g in &mut glyphs {
                g.x += x;
                x += g.advance;
            }
        }
        Shape { text: text.into(), faces, glyphs, width: x, rtl: rtl_all, look: Default::default() }
    }

    pub fn width(&mut self, face: &Arc<Face>, text: &str) -> f32 {
        self.shape_text(face, text).width
    }
}

/// Right-to-left order of glyphs shaped in logical order: the clusters are turned round, but
/// the glyphs of each one (a letter and its marks) stay in order, so marks find their base.
fn reverse_clusters(v: &mut [Glyph]) {
    v.reverse();
    let mut i = 0;
    while i < v.len() {
        let mut j = i + 1;
        while j < v.len() && v[j].byte == v[i].byte {
            j += 1;
        }
        v[i..j].reverse();
        i = j;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn installed_families() {
        let v = super::families();
        for f in super::BUNDLED_FAMILIES {
            assert!(v.iter().any(|x| x == f), "{f}");
        }
        assert!(v.windows(2).all(|w| w[0].to_lowercase() < w[1].to_lowercase()), "sorted and without repeats");
    }
    use super::*;
    #[test]
    fn rare_faces_are_whole() {
        let mut f = Fonts::default();
        for n in ["Calibri", "Cambria"] {
            for (b, i) in [(true, false), (false, true), (true, true)] {
                let c = f.find(n, b, i);
                assert_eq!((c.fake_bold, c.fake_italic), (false, false), "{n}");
                assert!(f.width(&c, "Hola") > 1., "{n}");
            }
        }
        assert_eq!(rare!("Carlito-BoldItalic"), include_bytes!("../fonts/Carlito-BoldItalic.ttf"));
    }
    /// The figures of Arabic and Persian too go from left to right, alone or among letters.
    #[test]
    fn arabic_figures_go_from_left_to_right() {
        let mut f = Fonts::default();
        let c = f.find("DejaVu Sans", false, false);
        let order = |s: &Shape, from: usize| s.glyphs.iter().map(|g| g.byte as usize).filter(|b| *b >= from).collect::<Vec<_>>();
        for t in ["\u{661}\u{662}\u{663}", "\u{6F1}\u{6F2}\u{6F3}"] {
            assert_eq!(order(&f.shape_text(&c, t), 0), [0, 2, 4], "{t}");
            assert_eq!(order(&f.shape_line(&c, t, None), 0), [0, 2, 4], "{t}");
            let word = "\u{645}\u{631}\u{62D} ";
            assert_eq!(order(&f.shape_line(&c, &format!("{word}{t}"), None), word.len()), [7, 9, 11], "{t}");
        }
        let word = order(&f.shape_text(&c, "\u{645}\u{631}\u{62D}"), 0);
        assert!(word.windows(2).all(|w| w[0] >= w[1]), "{word:?}");
    }
    #[test]
    fn calibri_is_carlito() {
        let mut f = Fonts::default();
        let c = f.find("Calibri", true, false);
        assert_eq!((c.family.as_str(), c.fake_bold), ("Carlito", false));
        assert!(f.substituted.is_empty());
        // Width of a digit in Calibri: 1038/2048.
        let r = f.find("calibri", false, false);
        assert!((f.width(&r, "0000") - 4. * 1038. / 2048.).abs() < 0.002);
    }
    /// Found by the fuzzer: a DOCX whose font name was a megabyte long took minutes in
    /// fontconfig's matching.
    #[test]
    fn huge_font_name_is_cut() {
        let mut f = Fonts::default();
        let n = "ñ".repeat(500_000);
        let t = testdir::CpuTimer::start();
        for (b, i) in [(false, false), (true, false), (false, true), (true, true)] {
            f.find(&n, b, i);
        }
        f.exact(&n);
        assert!(t.elapsed().as_secs_f64() < 2., "{:?}", t.elapsed());
        assert!(f.substituted.iter().all(|(a, _)| a.len() <= MAX_FONT_NAME));
        assert_eq!(font_name(&n).len(), MAX_FONT_NAME);
        assert_eq!(font_name(&format!("a{}", "ñ".repeat(200))).len(), 255);
    }
    /// All the parts of an emoji go to the same font, one of colours if there is one.
    #[test]
    fn emoji_have_their_font() {
        let mut f = Fonts::default();
        let c = f.find("Carlito", false, false);
        if f.emoji('🙂').is_none() {
            return;
        }
        let g = f.shape_text(&c, "a 🙂 b 👍🏽 ❤️");
        assert_eq!(g.faces.len(), 2);
        assert!(g.faces[1].family.to_lowercase().contains("emoji"));
        // The space after one is that of the letters, not one as wide as they are.
        let space = f.width(&c, "a b") - f.width(&c, "ab");
        assert!((f.width(&c, "🙂 b") - f.width(&c, "🙂b") - space).abs() < 0.02);
        let of = |s: &str| g.glyphs.iter().filter(|q| s.contains(&g.text[q.byte as usize..].chars().next().unwrap().to_string())).all(|q| q.face == 1);
        assert!(of("🙂👍🏽❤"));
        // In macOS only the font of emoji has it.
        assert!(cfg!(target_os = "macos") || !f.shape_text(&c, "❤").faces.last().unwrap().family.to_lowercase().contains("emoji"));
    }
    #[test]
    fn positions() {
        let mut f = Fonts::default();
        let c = f.find("Carlito", false, false);
        let g = f.shape_text(&c, "añb");
        assert_eq!(g.byte_at(0.), 0);
        assert_eq!(g.byte_at(99.), 4);
        assert!((g.x_of(4) - g.width).abs() < 1e-4);
        assert!(Arc::ptr_eq(&g, &f.shape_text(&c, "añb")));
        // A tail taken from the glyphs is like the tail shaped again.
        let whole = f.shape_text(&c, "Palabra larguísima, sin espacios");
        let b = whole.byte_at(3.);
        let (t, again) = (whole.tail(b).unwrap(), f.shape_text(&c, &whole.text[b..]));
        assert_eq!(&*t.text, &*again.text);
        assert!((t.width - again.width).abs() < 1e-3, "{} {}", t.width, again.width);
        assert!(t.glyphs.iter().zip(&again.glyphs).all(|(a, b)| a.id == b.id && a.byte == b.byte && (a.x - b.x).abs() < 1e-3));
        assert!(whole.tail(whole.text.len() + 1).is_none());
        for t in ["", "\n", "日本", "שלום", "😀", "\u{301}", "\0"] {
            f.shape_text(&c, t);
        }
    }
    #[test]
    fn fonts_of_closed_documents_are_let_go() {
        let mut f = Fonts::default();
        let own = || Fonts::embedded(include_bytes!("../fonts/Carlito-Regular.ttf").to_vec(), "Own", false, false, None).unwrap();
        let open = own();
        let kept = f.shape_text(&open, "still open");
        let mut closed = vec![];
        for _ in 0..5 {
            let c = own();
            closed.push(Arc::downgrade(&c));
            for t in ["Some text", "12,5"] {
                f.shape_text(&c, t);
                f.shape_kern(&c, t, false);
                f.shape_dir(&c, t, true, true);
            }
        }
        // Only the last one, until another comes.
        assert_eq!(closed.iter().filter(|c| c.strong_count() > 0).count(), 1);
        assert_eq!((f.own.len(), f.fast.len(), f.num_shapes), (2, 1, 7));
        assert!(Arc::ptr_eq(&kept, &f.shape_text(&open, "still open")));
    }
    /// The table of a document has the fonts it carries: it goes with the document.
    #[test]
    fn the_table_of_a_closed_document_is_let_go() {
        let mut f = Fonts::default();
        let t = Arc::new(ooxml::font_table::FontTable::default());
        f.of_document(Some(&t)).find("Carlito", false, false);
        f.forget_closed();
        assert_eq!(Arc::strong_count(&t), 2, "still open");
        let gone = Arc::downgrade(&t);
        drop(t);
        f.forget_closed();
        assert!(gone.upgrade().is_none());
    }
    /// With nothing open nothing is kept of the texts there were, and they come out the same again.
    #[test]
    fn with_nothing_open_the_texts_go() {
        let mut f = Fonts::default();
        let c = f.find("Carlito", false, false);
        let widths = |f: &mut Fonts| ["uno", "dos ☐", "AVA"].map(|t| f.shape_text(&c, t).glyphs.iter().map(|g| g.advance.to_bits()).collect::<Vec<_>>());
        let was = widths(&mut f);
        assert!(f.num_shapes > 0 && f.shapes_weight > 0);
        f.forget_texts();
        assert!(f.shapes.is_empty() && f.own.is_empty() && (f.num_shapes, f.shapes_weight) == (0, 0));
        assert_eq!(widths(&mut f), was);
    }
    #[test]
    fn included_symbols() {
        let mut f = Fonts::default();
        let c = f.find("Carlito", true, false);
        let g = f.shape_text(&c, "Archivo ▾ ✓ ☐ ⇄");
        for (i, ch) in g.text.char_indices().filter(|x| !x.1.is_ascii()) {
            let gl = g.glyphs.iter().find(|x| x.byte as usize == i).unwrap();
            assert_eq!(g.faces[gl.face as usize].family, "RustyOffice Symbols", "{ch}");
            assert_ne!(gl.id, 0, "{ch}");
            assert!(gl.advance > 0.3, "{ch}");
        }
        assert!(no_fallback('▾') && no_fallback('á') && !no_fallback('日'));
        // The spaces after the symbols are real spaces, not missing glyphs.
        assert!(g.glyphs.iter().filter(|x| g.text[x.byte as usize..].starts_with(' ')).all(|x| x.id != 0));
    }
    #[test]
    fn numbers_match_shaping() {
        let mut f = Fonts::default();
        for (n, b, i) in [("Carlito", false, false), ("Carlito", true, false), ("Caladea", false, true)] {
            let c = f.find(n, b, i);
            for (t, kern) in ["12.345,67", "-0,5 %", "01/02/2024 10:30", "(3)", " 7 ", "9", "1.-2", "++3", "-.5", "0123456789.,-+%:/() "].into_iter().flat_map(|t| [(t, false), (t, true)]) {
                let (glyphs, width) = f.fast(&c, t, kern).unwrap_or_else(|| panic!("{n} {t}"));
                // A table where every character needs swash: the ordinary path.
                let table = f.fast.insert(c.key, Box::new(Fast { singles: [Some(None); NR], before: [[f32::NAN; NR]; NR] }));
                let slow = f.shape_text_uncached(&c, t, kern);
                f.fast.insert(c.key, table.unwrap());
                assert_eq!(format!("{glyphs:?}"), format!("{:?}", slow.glyphs), "{n} {t}");
                assert_eq!(width.to_bits(), slow.width.to_bits(), "{n} {t}");
            }
        }
    }
    #[test]
    fn missing_font() {
        let mut f = Fonts::default();
        f.find("Fuente Que No Existe", false, true);
        assert_eq!(f.substituted.len(), 1);
    }
    /// Its lines are not those of the font that happens to be here, taller than nearly all.
    #[test]
    fn lines_of_a_missing_font() {
        let mut f = Fonts::default();
        let known = f.find("Carlito", false, false);
        let own = |c: &Face| (c.ascent + c.line_gap, c.descent);
        assert_eq!(known.line(false), own(&known));
        let total = |c: &Face| c.line(false).0 + c.line(false).1;
        assert!(total(&known) > USUAL_LINE, "it is itself: as tall as it is");
        assert!(total(&f.find("Nothing Like It", false, false)) <= USUAL_LINE + 0.001);
        // In the place of another, less, and with its base in the same proportion.
        let c = Face { unknown: true, ..Face::fresh(Data::Fixed(Fonts::bundled("carlito", false, false).unwrap().0), 0, "Carlito".into(), false, false).unwrap() };
        assert!((total(&c) - USUAL_LINE).abs() < 0.001 && (c.line(false).0 / c.line(false).1 - own(&c).0 / own(&c).1).abs() < 0.001);
        assert_eq!(c.line(true), (c.ascent, c.descent));
        // The gap a font asks for is only for PowerPoint.
        let gap = Face { ascent: 0.9, descent: 0.2, line_gap: 0.1, unknown: false, ..Face::fresh(Data::Fixed(Fonts::bundled("carlito", false, false).unwrap().0), 0, "Carlito".into(), false, false).unwrap() };
        assert_eq!((gap.line(false), gap.line(true)), ((1., 0.2), (0.9, 0.2)));
        // Nor are lower ones made taller.
        let low = Face { ascent: 0.7, descent: 0.2, line_gap: 0., ..c };
        assert_eq!(low.line(false), (0.7, 0.2));
    }
    #[test]
    fn recent_fonts_are_the_same() {
        let mut f = Fonts::default();
        let names = ["Carlito", "carlito", "Caladea", "Liberation Sans", "Carlito (PDF)", "Nothing Like It"];
        let first: Vec<_> = names.iter().flat_map(|n| [(false, false), (true, false), (false, true)].map(|(b, i)| (*n, b, i, f.find(n, b, i)))).collect();
        for (n, b, i, c) in first.iter().chain(first.iter().rev()).chain(first.iter().step_by(2)) {
            assert!(Arc::ptr_eq(c, &f.find(n, *b, *i)), "{n} {b} {i}");
        }
    }
    #[test]
    fn names_of_fonts_from_a_pdf() {
        for (n, base) in [("Lato (PDF)", "Lato"), ("Lato (PDF 12)", "Lato"), ("Lato (PDF x)", "Lato (PDF x)"), (" (PDF)", " (PDF)"), ("Lato", "Lato")] {
            assert_eq!(super::without_mark(n), base);
        }
    }
    /// Fontconfig is let go of and comes back when it is needed.
    #[test]
    fn the_installed_fonts_come_back() {
        let was = super::families();
        super::let_go_of_installed();
        assert_eq!(super::families(), was);
        let mut f = super::Fonts::default();
        let a = f.find("sans-serif", true, false).key;
        super::let_go_of_installed();
        assert_eq!(f.find("sans-serif", true, false).key, a);
        super::let_go_of_installed();
        super::let_go_of_installed();
        super::Fonts::default().find("serif", false, true);
    }
    /// fontconfig 0.11 inverts `UnicodeCoverage` (see `candidates`): the "NoTrim" list must be
    /// the shorter one. If this fails, a fixed fontconfig is in use and `CROP` must be `Trim`.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn trim_is_inverted() {
        let Some(fc) = super::fc() else { return };
        let tally = |r| {
            let mut p = super::Pattern::new(&fc).unwrap();
            p.add_string(super::FC_FAMILY, c"sans-serif").unwrap();
            p.sort_fonts(r).map(|s| s.iter().count()).unwrap_or(0)
        };
        let (clipped, full) = (tally(super::UnicodeCoverage::NoTrim), tally(super::UnicodeCoverage::Trim));
        assert!(clipped <= full, "NoTrim gave {clipped} fonts and Trim {full}");
    }

}

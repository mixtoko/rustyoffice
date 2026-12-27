//! The fonts inside the PDF. The glyphs its text uses are gathered into new fonts, which go in
//! the drawing: text keeps its letters (it can be read, searched and edited) and looks as in the
//! PDF. Nothing is installed.
//!
//! What a PDF carries is usually a subset, with codes of its own: each glyph is given the
//! character it stands for. Several subsets of one font become one; a second drawing of the same
//! character goes to another font (`Garamond (PDF 2)`). Glyphs nobody named get a private
//! character. Characters the subset lacks are drawn, when typed, with an installed font of the
//! same name or kind (see `render::fonts`).
use ooxml::light_sort::LightSort;
use crate::file::File;
use crate::font::{glyph_unicode, Font, Glyph};
use crate::object::{Obj, Stream};
use fontfile::{NewFont, Outline, Program};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// No font of the PDF: an installed one.
pub const NONE: u16 = u16::MAX;
/// A space: in the font of the letters around it.
pub const ANY: u16 = u16::MAX - 1;
/// Above and below the baseline and between lines, in ems: the same for all, so that a line of
/// several fonts is as high as one of any.
pub const ASCENT: f32 = 0.905;
pub const DESCENT: f32 = 0.212;
const GAP: f32 = 0.033;

/// Fonts made for one drawing.
const MAX_VARIANTS: usize = 512;
/// Fonts made out of the subsets of one.
const MAX_GROUP: usize = 24;
/// Glyphs in one of them.
const MAX_GLYPHS: usize = 60_000;
/// Points kept for the whole drawing. Glyphs and contours count as some of them, so that the
/// fonts written are never more bytes than five times this: all of them fit in the drawing, and
/// whoever opens it has work enough for them (`fontfile::MAX_WORK`).
pub const MAX_POINTS: usize = 4 << 20;
const GLYPH_POINTS: usize = 16;
const CONTOUR_POINTS: usize = 4;
/// Blocks of 256 codes kept with what each came to, for all the fonts.
const MAX_BLOCKS: usize = 4096;
/// Fonts of the PDF looked at.
const MAX_OWN: usize = 4096;
/// Work for looking for a glyph, and for its outline.
const LOOK_WORK: usize = 256;
const GLYPH_WORK: usize = 100_000;
/// Work for the character maps of one program.
const PARSE_WORK: usize = 4 << 20;
/// Characters of a font added without being used in the text.
const MAX_REST: usize = 512;

/// Where a font of the PDF has its program, and how its codes lead to glyphs.
#[derive(Debug)]
pub struct Source {
    pub file: Rc<Stream>,
    /// The PostScript name, without the mark of a subset.
    pub name: String,
    pub codes: Codes,
}
#[derive(Debug)]
pub enum Codes {
    /// One byte: the names of `Differences`, the characters of the encoding, whether that
    /// encoding is written in the PDF, whether the font has its own, and for which codes the
    /// character is only a guess.
    Simple { names: Vec<(u8, Vec<u8>)>, enc: Vec<Option<char>>, given: bool, symbolic: bool, guess: Vec<bool> },
    /// By character identifier, through a map to glyphs if there is one.
    Cid { map: Option<Rc<Vec<u8>>> },
}

#[derive(Clone)]
struct Entry {
    text: Rc<str>,
    width: f64,
    space: bool,
    variant: u16,
}

/// A program with the characters of its glyphs, for all the fonts that use it.
struct Shared {
    program: Program,
    by_unicode: OnceCell<HashMap<char, u16>>,
    by_glyph: OnceCell<HashMap<u16, char>>,
}
impl std::ops::Deref for Shared {
    type Target = Program;
    fn deref(&self) -> &Program {
        &self.program
    }
}

type Block = Box<[Option<Entry>; 256]>;

/// What fonts share to be one: the name, the units, bold and italic.
type Group = (String, u16, bool, bool);

/// A font of the PDF with its program read.
pub struct Own {
    font: Rc<Font>,
    program: Rc<Shared>,
    /// What each code came to, filled as they are used, by their high byte.
    seen: RefCell<Vec<Option<Block>>>,
    /// The font made of it its letters go to first.
    home: Cell<u16>,
    /// Advance of the space, in ems.
    pub space: f32,
}

/// A font being made.
struct Variant {
    family: String,
    name: String,
    number: usize,
    bold: bool,
    italic: bool,
    serif: bool,
    fixed: bool,
    units: u16,
    glyphs: Vec<(Outline, f32)>,
    chars: BTreeMap<u32, u16>,
    ligatures: HashMap<Rc<str>, (Vec<u16>, u16)>,
    /// Next private character.
    private: u32,
}

#[derive(Default)]
pub struct Embed {
    variants: Vec<Variant>,
    /// By the PostScript name and the units of the outlines.
    groups: HashMap<Group, Vec<u16>>,
    programs: HashMap<usize, (Rc<Stream>, Option<Rc<Shared>>)>,
    own: ooxml::fast_hash::FastMap<usize, (Rc<Font>, Option<Rc<Own>>)>,
    pub points: usize,
    blocks: usize,
    /// Segments of paths that came out of clips, for all the pages (`content::MAX_MADE`).
    pub clipped: usize,
    /// Letters of Type 3 fonts drawn as shapes.
    pub drawn: usize,
    /// Some letters did not fit: they are shown with an installed font.
    pub full: bool,
}

/// What an outline counts of `MAX_POINTS`.
fn weight(o: &Outline) -> usize {
    GLYPH_POINTS + o.contours.len() * CONTOUR_POINTS + o.points()
}

/// A file made, for the drawing.
pub struct Made {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub fixed: bool,
    pub data: Vec<u8>,
}

/// Scripts whose letters change with their neighbours or go from right to left: the glyphs of
/// the PDF are already placed, and the text engine would shape them again.
fn shaped(c: char) -> bool {
    matches!(c as u32, 0x590..=0xDFF | 0x1000..=0x109F | 0x1780..=0x18AF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

enum Key<'a> {
    Char(char),
    Ligature(&'a str),
    Private,
}

impl Embed {
    /// The program of a font, read once.
    pub fn own(&mut self, f: &File, font: &Rc<Font>) -> Option<Rc<Own>> {
        let k = Rc::as_ptr(font) as usize;
        if let Some(o) = self.own.get(&k) {
            return o.1.clone();
        }
        let s = font.source.as_ref()?;
        if self.own.len() >= MAX_OWN {
            return None;
        }
        let p = Rc::as_ptr(&s.file) as usize;
        let program = match self.programs.get(&p) {
            Some(x) => x.1.clone(),
            None => {
                let b = f.decode(&s.file).filter(|x| x.1 == crate::filters::Codec::None).map(|x| x.0);
                let b = b.filter(|b| f.spend(b.len()));
                let x = b.and_then(|b| {
                    let mut work = PARSE_WORK;
                    let program = Program::parse(b, &mut work);
                    f.spend(PARSE_WORK - work).then_some(())?;
                    Some(Rc::new(Shared { program: program?, by_unicode: OnceCell::new(), by_glyph: OnceCell::new() }))
                });
                self.programs.insert(p, (s.file.clone(), x.clone()));
                x
            }
        };
        let own = program.map(|program| Rc::new(Own { font: font.clone(), program, seen: Default::default(), home: Cell::new(NONE), space: font.space() }));
        self.own.insert(k, (font.clone(), own.clone()));
        own
    }

    pub fn family(&self, v: u16) -> Option<(&str, bool, bool)> {
        self.variants.get(v as usize).map(|v| (&*v.family, v.bold, v.italic))
    }

    fn variant(&mut self, o: &Own, group: &Group) -> Option<u16> {
        let n = self.groups.get(group).map_or(0, |g| g.len());
        if self.variants.len() >= MAX_VARIANTS || n >= MAX_GROUP {
            return None;
        }
        let st = &o.font.style;
        let (bold, italic) = (group.2, group.3);
        let mut name: String = st.name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')).take(64).collect();
        name = name.trim().to_string();
        if name.is_empty() {
            name = "Font".into();
        }
        let taken = |k: usize| self.variants.iter().any(|v| v.number == k && (v.bold, v.italic) == (bold, italic) && v.name.eq_ignore_ascii_case(&name));
        let number = (1..).find(|k| !taken(*k))?;
        let family = if number == 1 { format!("{name} (PDF)") } else { format!("{name} (PDF {number})") };
        let i = self.variants.len() as u16;
        // Glyph 0 is for what the font lacks; the space is always there.
        let glyphs = vec![(Outline::default(), 0.5), (Outline::default(), o.space)];
        let chars = [(0x20, 1), (0xA0, 1)].into();
        self.variants.push(Variant { family, name, number, bold, italic, serif: st.serif, fixed: st.fixed, units: group.1, glyphs, chars, ligatures: HashMap::new(), private: 0xE000 });
        self.groups.entry(group.clone()).or_default().push(i);
        Some(i)
    }

    /// Puts a glyph in one of the fonts made of `o`. Gives which, and the character for it.
    fn place(&mut self, o: &Own, key: Key, outline: Outline, advance: f32, parts: &[(char, Outline, f32)]) -> Option<(u16, Option<char>)> {
        let n = weight(&outline) + parts.iter().map(|p| weight(&p.1)).sum::<usize>();
        if self.points + n > MAX_POINTS {
            self.full = true;
            return None;
        }
        // Some programs give the bold and the italic of a family the same name.
        let (st, own) = (&o.font.style, o.program.program.style());
        let group = (o.font.source.as_ref()?.name.clone(), o.program.units(), st.bold || own.0, st.italic || own.1);
        let home = o.home.get();
        let mut order: Vec<u16> = (home != NONE).then_some(home).into_iter().collect();
        order.extend(self.groups.get(&group).into_iter().flatten().filter(|v| **v != home));
        let mut at = order.into_iter();
        loop {
            let v = match at.next() {
                Some(v) => v,
                None => self.variant(o, &group)?,
            };
            if let Some(c) = self.variants[v as usize].put(&key, &outline, advance, parts) {
                if home == NONE {
                    o.home.set(v);
                }
                self.points += n;
                return Some((v, c));
            }
            if self.variants[v as usize].glyphs.len() <= 2 {
                // Nothing goes in an empty one: not a matter of room.
                return None;
            }
        }
    }

    /// The fonts made, with the letters of the PDF not used in its text (they can be typed).
    pub fn finish(mut self, f: &File) -> Vec<Made> {
        let mut own: Vec<Rc<Own>> = std::mem::take(&mut self.own).into_values().filter_map(|o| o.1).filter(|o| o.home.get() != NONE).collect();
        // Not in the order of the map: the same file gives the same drawing.
        own.light_sort_by_key(|o| o.home.get());
        for o in &own {
            for (code, cid, c) in o.font.letters(MAX_REST) {
                let v = &self.variants[o.home.get() as usize];
                if v.chars.contains_key(&(c as u32)) || shaped(c) || c.is_control() || c.is_whitespace() {
                    continue;
                }
                let Some((outline, width)) = o.glyph(f, code, cid, Some(c)) else { continue };
                if outline.is_empty() || self.points + weight(&outline) > MAX_POINTS {
                    continue;
                }
                self.points += weight(&outline);
                self.variants[o.home.get() as usize].put(&Key::Char(c), &outline, width, &[]);
            }
        }
        let mut out = vec![];
        for v in self.variants {
            let mut n = NewFont { family: v.family.clone(), bold: v.bold, italic: v.italic, units: v.units, ascent: ASCENT, descent: DESCENT, gap: GAP, glyphs: v.glyphs, chars: v.chars, ligatures: v.ligatures.into_values().collect() };
            n.ligatures.light_sort();
            // The hyphens a keyboard or another program may give.
            for (c, like) in [(0x2010, 0x2D), (0x2011, 0x2D), (0x2D, 0x2010)] {
                if let (Some(g), false) = (n.chars.get(&like).copied(), n.chars.contains_key(&c)) {
                    n.chars.insert(c, g);
                }
            }
            let Some(data) = n.build() else { continue };
            out.push(Made { family: v.family, bold: v.bold, italic: v.italic, serif: v.serif, fixed: v.fixed, data });
        }
        out
    }
}

impl Variant {
    fn add(&mut self, o: &Outline, advance: f32) -> Option<u16> {
        if self.glyphs.len() >= MAX_GLYPHS {
            return None;
        }
        self.glyphs.push((o.clone(), advance));
        Some(self.glyphs.len() as u16 - 1)
    }
    fn same(&self, g: u16, o: &Outline, advance: f32) -> bool {
        self.glyphs.get(g as usize).is_some_and(|x| (x.1 - advance).abs() < 0.003 && x.0 == *o)
    }
    /// The glyph of a character, if it is this one or there was none.
    fn char(&mut self, c: char, o: &Outline, advance: f32) -> Option<u16> {
        match self.chars.get(&(c as u32)) {
            Some(g) => self.same(*g, o, advance).then_some(*g),
            None => {
                let g = self.add(o, advance)?;
                self.chars.insert(c as u32, g);
                Some(g)
            }
        }
    }
    /// `None` if there is no place for it here.
    fn put(&mut self, k: &Key, o: &Outline, advance: f32, parts: &[(char, Outline, f32)]) -> Option<Option<char>> {
        match k {
            Key::Char(c) => self.char(*c, o, advance).map(|_| None),
            Key::Ligature(t) => {
                if let Some(l) = self.ligatures.get(*t) {
                    return self.same(l.1, o, advance).then_some(None);
                }
                if self.ligatures.len() >= fontfile::MAX_LIGATURES {
                    return None;
                }
                let v = parts.iter().map(|p| self.char(p.0, &p.1, p.2)).collect::<Option<Vec<u16>>>()?;
                let g = self.add(o, advance)?;
                self.ligatures.insert((*t).into(), (v, g));
                Some(None)
            }
            Key::Private => {
                let c = char::from_u32(self.private).filter(|c| (*c as u32) < 0xF000)?;
                let g = self.add(o, advance)?;
                self.chars.insert(c as u32, g);
                self.private += 1;
                Some(Some(c))
            }
        }
    }
}

/// The character for some ligatures of Latin letters, if the letters alone are not known.
fn joined(t: &str) -> Option<char> {
    Some(match t {
        "ff" => '\u{FB00}',
        "fi" => '\u{FB01}',
        "fl" => '\u{FB02}',
        "ffi" => '\u{FB03}',
        "ffl" => '\u{FB04}',
        "st" => '\u{FB06}',
        _ => return None,
    })
}

impl Own {
    /// What a code came to before.
    pub fn seen(&self, code: u32) -> Option<Glyph> {
        let v = self.seen.borrow();
        let e = v.get(code as usize >> 8)?.as_ref()?[code as usize & 0xFF].as_ref()?;
        Some(Glyph { text: e.text.clone(), width: e.width, space: e.space, variant: e.variant })
    }

    /// Finds the glyph of a code and gives it a place, the first time it is used.
    pub fn assign(&self, f: &File, embed: &RefCell<Embed>, code: u32, cid: u32, g: &mut Glyph) {
        self.place(f, embed, code, cid, g);
        // Codes are two bytes at most in practice; the others are looked for each time.
        if code < 1 << 16 {
            let mut v = self.seen.borrow_mut();
            let (high, low) = (code as usize >> 8, code as usize & 0xFF);
            if v.len() <= high {
                v.resize_with(high + 1, || None);
            }
            if v[high].is_none() {
                let mut e = embed.borrow_mut();
                if e.blocks >= MAX_BLOCKS {
                    return;
                }
                e.blocks += 1;
            }
            v[high].get_or_insert_with(|| Box::new([const { None }; 256]))[low] = Some(Entry { text: g.text.clone(), width: g.width, space: g.space, variant: g.variant });
        }
    }

    fn place(&self, f: &File, embed: &RefCell<Embed>, code: u32, cid: u32, g: &mut Glyph) {
        let found = self.outline(f, code, cid, single(&g.text));
        if !g.text.is_empty() && g.text.chars().all(|c| c.is_whitespace()) && found.as_ref().is_none_or(|x| x.1.is_empty()) {
            (g.variant, g.text) = (ANY, " ".into());
            return;
        }
        let Some((gid, outline)) = found else { return };
        let mut text: String = g.text.chars().filter(|c| !matches!(c, '\0'..='\u{8}' | '\u{200b}'..='\u{200f}' | '\u{feff}'..='\u{ffff}')).map(|c| if c.is_whitespace() || c.is_control() { ' ' } else if c == '\u{ad}' { '-' } else { c }).collect();
        // The bytes of a symbol font, as some programs name them.
        if let Some(c @ '\u{f020}'..='\u{f0ff}') = single(&text) {
            text = crate::font::symbol_text(&self.font.style.name, c as u32 as u8).map(String::from).unwrap_or_default();
        }
        if matches!(&self.font.source, Some(Source { codes: Codes::Simple { guess, .. }, .. }) if guess.get(code as usize) == Some(&true)) {
            text = self.meaning(f, gid).map_or(text, String::from);
        }
        if text.is_empty() {
            text = self.meaning(f, gid).map(String::from).unwrap_or_default();
        }
        let blank = outline.is_empty();
        let advance = g.width as f32;
        if text.chars().all(|c| c == ' ') {
            // Something drawn that calls itself a space.
            text.clear();
        }
        if blank || text.chars().any(shaped) {
            return;
        }
        let mut e = embed.borrow_mut();
        let placed = match single(&text) {
            Some(c) => e.place(self, Key::Char(c), outline, advance, &[]),
            None if text.is_empty() => e.place(self, Key::Private, outline, advance, &[]),
            None => {
                let parts = (text.len() <= 16).then(|| self.parts(f, &text)).flatten();
                match (parts, joined(&text)) {
                    (Some(p), _) => e.place(self, Key::Ligature(&text), outline, advance, &p),
                    (None, Some(c)) => {
                        text = c.into();
                        e.place(self, Key::Char(c), outline, advance, &[])
                    }
                    // Its letters, which are what is read, looked for and corrected, with an installed font: the drawing
                    // alone would be a word with a hole (`objetivos` where no other `i` was used).
                    _ if text.len() <= 16 && text.chars().all(char::is_alphabetic) => {
                        g.text = text.into();
                        return;
                    }
                    _ => e.place(self, Key::Private, outline, advance, &[]),
                }
            }
        };
        let Some((variant, private)) = placed else { return };
        g.variant = variant;
        g.text = private.map_or(text, String::from).into();
    }

    /// The letters a ligature stands for, each with its own glyph.
    fn parts(&self, f: &File, text: &str) -> Option<Vec<(char, Outline, f32)>> {
        text.chars()
            .map(|c| {
                let (code, cid) = self.font.code_of(c)?;
                let (o, w) = self.glyph(f, code, cid, Some(c))?;
                (!o.is_empty()).then_some((c, o, w))
            })
            .collect()
    }

    /// The outline and the advance of a code.
    fn glyph(&self, f: &File, code: u32, cid: u32, c: Option<char>) -> Option<(Outline, f32)> {
        Some((self.outline(f, code, cid, c)?.1, self.font.advance(code, cid) as f32))
    }

    fn outline(&self, f: &File, code: u32, cid: u32, c: Option<char>) -> Option<(u16, Outline)> {
        // Looking for it costs, there or not.
        f.spend(LOOK_WORK).then_some(())?;
        let g = self.gid(f, code, cid, c).filter(|g| self.real(g) && (*g as usize) < self.program.count())?;
        let mut work = GLYPH_WORK;
        let o = self.program.outline(g, &mut work);
        f.spend(GLYPH_WORK - work).then_some(())?;
        Some((g, o?))
    }

    /// Characters by the names of the glyphs.
    fn by_unicode(&self, f: &File, c: char) -> Option<u16> {
        let m = self.program.by_unicode.get_or_init(|| {
            let mut m = HashMap::new();
            let n = self.program.count().min(1 << 16);
            for g in 0..if f.spend(n * 8) { n as u32 } else { 0 } {
                if let Some(c) = self.program.name(g as u16).and_then(glyph_unicode) {
                    m.entry(c).or_insert(g as u16);
                }
            }
            m
        });
        m.get(&c).copied()
    }

    /// The character of a glyph the PDF says nothing about, by the font.
    fn meaning(&self, f: &File, g: u16) -> Option<char> {
        let fit = |c: &char| !c.is_control() && !matches!(*c as u32, 0xE000..=0xF8FF);
        match &self.program.program {
            Program::TrueType(t) => {
                let m = self.program.by_glyph.get_or_init(|| {
                    let mut m = HashMap::new();
                    for (c, g) in t.chars().iter().take_while(|_| f.spend(8)) {
                        if let Some(c) = char::from_u32(*c).filter(fit) {
                            m.entry(*g).or_insert(c);
                        }
                    }
                    m
                });
                m.get(&g).copied()
            }
            p => p.name(g).and_then(glyph_unicode).filter(fit),
        }
    }

    /// Not `.notdef`, which is the first one except in Type 1, where it may be any.
    fn real(&self, g: &u16) -> bool {
        match &self.program.program {
            Program::Type1(t) => t.name(*g) != Some(b".notdef"),
            _ => *g != 0,
        }
    }

    fn gid(&self, f: &File, code: u32, cid: u32, text: Option<char>) -> Option<u16> {
        let some = |g: &u16| self.real(g);
        match (&self.font.source.as_ref()?.codes, &self.program.program) {
            (Codes::Cid { map: Some(m) }, _) => {
                let i = cid as usize * 2;
                Some(u16::from_be_bytes([*m.get(i)?, *m.get(i + 1)?]))
            }
            (Codes::Cid { .. }, Program::Cff(c, _)) => c.by_cid(cid),
            (Codes::Cid { .. }, _) => u16::try_from(cid).ok(),
            (Codes::Simple { enc, given, symbolic, .. }, Program::TrueType(t)) => {
                let code = code as u8;
                let by_char = |c: Option<char>| c.and_then(|c| t.by_char(c as u32)).filter(some);
                let own = || t.by_symbol(code).filter(some).or_else(|| t.by_mac(code).filter(some));
                let named = || by_char(enc.get(code as usize).copied().flatten());
                if *given && !*symbolic { named().or_else(own) } else { own().or_else(named) }.or_else(|| by_char(text))
            }
            (Codes::Simple { names, enc, given, .. }, p) => {
                let code = code as u8;
                let named = |n: &[u8]| p.by_name(n).filter(some).or_else(|| glyph_unicode(n).and_then(|c| self.by_unicode(f, c)));
                if let Some(n) = names.iter().rev().find(|n| n.0 == code) {
                    return named(&n.1);
                }
                let by_enc = || enc.get(code as usize).copied().flatten().and_then(|c| self.by_unicode(f, c));
                let own = || p.by_code(code).filter(some);
                if *given { by_enc().or_else(own) } else { own().or_else(by_enc) }
            }
        }
    }
}

fn single(t: &str) -> Option<char> {
    let mut c = t.chars();
    c.next().filter(|_| c.next().is_none())
}

/// The program of a font descriptor.
pub fn file(f: &File, desc: &crate::object::Dict) -> Option<Rc<Stream>> {
    [&b"FontFile2"[..], b"FontFile3", b"FontFile"].into_iter().find_map(|k| match &*f.resolve(desc.get(k)?) {
        Obj::Stream(s) => Some(s.clone()),
        _ => None,
    })
}

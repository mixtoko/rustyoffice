//! PDF forms: the form fields of a text document as AcroForm fields that can be filled in,
//! each with its own appearance over the value printed on the page.
use ooxml::light_sort::LightSort;
use crate::{n, string, Writer};
use document::edit::forms::{FormField as Source, FormKind};
use layout::Page;
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq)]
pub enum FieldKind {
    Text(String),
    Check(bool),
    /// Items and the chosen one; with `free`, other text can be typed.
    Choice { items: Vec<String>, chosen: Option<usize>, free: bool },
}
#[derive(Clone, Debug, PartialEq)]
pub struct FormField {
    pub page: usize,
    /// x, y, width and height; y from the top.
    pub bbox: [f32; 4],
    /// Unique in the document.
    pub name: String,
    pub kind: FieldKind,
    pub read_only: bool,
    /// It takes a date written like this, as the scripts of the PDF forms say it.
    pub date: Option<String>,
    /// Size of the letters.
    pub size: f32,
    /// How wide it can be without touching what follows.
    pub room: f32,
    /// Paragraph it is in, to tag it.
    pub paragraph: u32,
}

/// A field name: no dots (they separate levels) and not empty.
fn clean(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c == '.' || c.is_control() { '_' } else { c }).take(120).collect();
    if t.is_empty() { "Campo".into() } else { t }
}

/// The words written for who fills it in, as they are said without the box.
fn said(s: &str) -> Option<String> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '(' | ')' | '?' | '¿' | '%' | '€' | '$'));
    t.chars().any(char::is_alphanumeric).then(|| t.chars().take(60).collect())
}
/// What a field with no name asks for: what is written before it in its paragraph, after it if it is
/// a box to tick, or at its left on the page, as in a table. `from` and `until` are the ends of the
/// fields around it and `first` the start of the first one of the paragraph.
fn label(f: &Source, [first, from, until]: [u32; 3], bbox: [f32; 4], pages: &[Page], (page, list): (usize, &[(usize, usize)])) -> Option<String> {
    let between = |a: u32, b: u32| {
        let mut o = String::new();
        for &(k, i) in list {
            let t = &pages[k].texts[i];
            let (x, y) = (t.source.begin.max(a), t.until().min(b));
            if x < y && !t.source.fixed {
                o += t.shape.text.get(t.byte_of(x)..t.byte_of(y)).unwrap_or("");
            }
        }
        said(&o)
    };
    // In a paragraph that begins with a box, each one is followed by its words.
    if matches!(f.kind, FormKind::Check(_)) && between(0, first).is_none() {
        if let Some(s) = between(f.end.i, until) {
            return Some(s);
        }
    }
    // The nearest text of another paragraph that is at the same height.
    let beside = || {
        let left = pages[page].texts.iter().filter(|t| t.source.p != f.start.p && t.x + t.w <= bbox[0] + 1. && t.y < bbox[1] + bbox[3] && t.y + t.h > bbox[1]);
        let p = left.max_by(|a, b| (a.x + a.w).total_cmp(&(b.x + b.w)))?.source.p;
        let all: Vec<&str> = pages[page].texts.iter().filter(|t| p != 0 && t.source.p == p).map(|t| &*t.shape.text).collect();
        said(&all.concat())
    };
    between(from, f.start.i).or_else(beside)
}

/// How many fields without a name get one: looking around each takes a while, and in a form there are a few.
const MAX_NAMED: usize = 2000;

/// What a field leaves free at the edge of the page.
const EDGE: f32 = 20.;
/// How wide one with nothing in it is made if there is room, by the size of its letters: a name and two surnames.
const EMPTY: f32 = 18.;

/// Where each field is on the pages: the boxes of its text on the page it starts on.
pub fn from_fields(fields: &[(Source, String)], pages: &[Page]) -> Vec<FormField> {
    // Texts of each paragraph: page and position.
    let mut by_paragraph: HashMap<u32, Vec<(usize, usize)>> = HashMap::new();
    for (k, p) in pages.iter().enumerate() {
        for (i, t) in p.texts.iter().enumerate() {
            if t.source.p != 0 {
                by_paragraph.entry(t.source.p).or_default().push((k, i));
            }
        }
    }
    let mut v = vec![];
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut named = 0;
    let mut sorted: Vec<&(Source, String)> = fields.iter().collect();
    sorted.light_sort_by_key(|f| (f.0.start.p, f.0.start.i));
    for (at, (f, text)) in sorted.iter().enumerate() {
        let Some(list) = by_paragraph.get(&f.start.p) else { continue };
        let (a, b) = (f.start.i, if f.end.p == f.start.p { f.end.i } else { u32::MAX });
        let mut found: Option<(usize, [f32; 4], f32)> = None;
        for &(k, i) in list {
            let t = &pages[k].texts[i];
            let (from, until) = (t.source.begin, t.until());
            // Inside the field, or the empty place where an empty one is.
            let inside = from < b && until > a || a == b && from == a;
            if !inside || found.is_some_and(|x| x.0 != k) {
                continue;
            }
            let [x, y, w, high] = t.around();
            let (x0, x1) = if t.source.fixed || !t.is_level() {
                (x, x + w)
            } else {
                let lo = a.saturating_sub(from) as usize;
                let hi = (b.min(until) - from) as usize;
                (t.x + t.shape.x_of(lo) * t.size, t.x + t.shape.x_of(hi) * t.size)
            };
            let r = [x0, y, (x1 - x0).max(0.), high];
            found = Some(match found {
                None => (k, r, t.size),
                Some((k, q, s)) => {
                    let (l, top) = (q[0].min(r[0]), q[1].min(r[1]));
                    (k, [l, top, (q[0] + q[2]).max(r[0] + r[2]) - l, (q[1] + q[3]).max(r[1] + r[3]) - top], s)
                }
            });
        }
        let Some((page, mut bbox, size)) = found else { continue };
        let date = match &f.kind {
            FormKind::Date { picture, language } => script_picture(picture, language),
            _ => None,
        };
        let kind = match &f.kind {
            FormKind::Check(on) => FieldKind::Check(*on),
            FormKind::List { items, free } => FieldKind::Choice { chosen: items.iter().position(|x| x == text), items: items.clone(), free: *free },
            _ => FieldKind::Text(if f.hint { String::new() } else { text.clone() }),
        };
        // Room to click and type when it shows nothing; a check box covers its whole symbol.
        let min = match &kind {
            FieldKind::Check(_) => size * 0.8,
            _ if bbox[2] < size => size * 4.,
            _ => 0.,
        };
        if bbox[2] < min {
            bbox[2] = min;
        }
        let right = bbox[0] + bbox[2];
        let follows = |t: &&layout::PageText| t.y < bbox[1] + bbox[3] && t.y + t.h > bbox[1] && t.x + t.w > right + 0.5;
        // Where what is seen of it begins: the spaces after the field do not take its room.
        let seen = |t: &layout::PageText| {
            let all = &*t.shape.text;
            let own = t.source.p == f.end.p && !t.source.fixed && t.is_level() && t.source.begin < b && b < t.until();
            let from = if own { t.byte_of(b) } else { 0 };
            let rest = all.get(from..).unwrap_or(all);
            let blank = rest.len() - rest.trim_start().len();
            (blank < rest.len()).then(|| if own { t.x + t.shape.x_of(from + blank) * t.size } else { t.x })
        };
        // Only the first ones: each one looks at the whole page.
        let next = if v.len() < MAX_NAMED { pages[page].texts.iter().filter(follows).filter_map(seen).min_by(f32::total_cmp) } else { Some(right) };
        // Nor out of its cell, or into the margin.
        let tables = if v.len() < MAX_NAMED { &pages[page].tables[..] } else { &[] };
        let cells = tables.iter().flat_map(|t| &t.cells).map(|c| c.bbox);
        let cell = cells.filter(|c| c[0] <= bbox[0] + 1. && right <= c[0] + c[2] + 1. && c[1] <= bbox[1] + 1. && bbox[1] < c[1] + c[3]).map(|c| c[0] + c[2]).min_by(f32::total_cmp);
        let edge = cell.unwrap_or(pages[page].width - pages[page].margin[1].max(EDGE));
        let room = (next.map_or(edge, |x| x.min(edge)) - 1. - bbox[0]).max(bbox[2]);
        let base = if f.name.trim().is_empty() {
            let near = |k: Option<usize>| k.and_then(|k| sorted.get(k)).filter(|x| x.0.start.p == f.start.p);
            let from = near(at.checked_sub(1)).map_or(0, |x| if x.0.end.p == f.start.p { x.0.end.i } else { 0 });
            let until = near(Some(at + 1)).map_or(u32::MAX, |x| x.0.start.i);
            let first = sorted[..at].iter().rev().take_while(|x| x.0.start.p == f.start.p).last().map_or(f.start.i, |x| x.0.start.i);
            named += 1;
            clean(&Some(()).filter(|_| named <= MAX_NAMED).and_then(|_| label(f, [first, from, until], bbox, pages, (page, list))).unwrap_or_default())
        } else {
            clean(&f.name)
        };
        let k = names.entry(base.clone()).or_insert(0);
        *k += 1;
        let name = if *k == 1 { base } else { format!("{base}_{k}") };
        v.push(FormField { page, bbox, name, kind, read_only: f.locked, date, size: size.clamp(4., 24.), room, paragraph: f.start.p });
    }
    // A name made for a repeat may be someone's own name: those get one more number.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for f in &mut v {
        while seen.contains_key(&f.name) {
            f.name.push('_');
        }
        seen.insert(f.name.clone(), 1);
    }
    v
}

/// The character of a code of the Windows code page of the standard fonts.
pub(crate) fn windows(code: u8) -> Option<char> {
    const ODD: [u16; 32] = [
        0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, //
        0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
    ];
    match code {
        0x20..=0x7E | 0xA0..=0xFF => Some(code as char),
        0x80..=0x9F => char::from_u32(ODD[code as usize - 0x80] as u32).filter(|c| *c != '\0'),
        _ => None,
    }
}
/// Text in that code page, as a hexadecimal string. `None`: it has something else.
fn win_ansi(s: &str) -> Option<String> {
    let mut o = String::from("<");
    for c in s.chars() {
        let b = match c {
            ' '..='~' | '\u{A0}'..='\u{FF}' => c as u8,
            c => (0x80..=0x9F).find(|b| windows(*b) == Some(c))?,
        };
        let _ = write!(o, "{b:02X}");
    }
    Some(o + ">")
}

/// The picture of a date (`dd/MM/yyyy`) as the scripts of the PDF forms write it (`dd/mm/yyyy`): only
/// those that everybody writes the same, with numbers or with the names of the months in English.
fn script_picture(picture: &str, language: &str) -> Option<String> {
    let english = language.get(..2).is_some_and(|l| l.eq_ignore_ascii_case("en"));
    let (mut o, mut parts) = (String::new(), [0; 3]);
    let mut rest = picture.trim();
    while let Some(c) = rest.chars().next() {
        let n = rest.chars().take_while(|x| *x == c).count();
        match (c, n) {
            ('d', 1 | 2) => parts[0] += 1,
            ('M', 1 | 2) => parts[1] += 1,
            ('M', 3 | 4) if english => parts[1] += 1,
            ('y', 2 | 4) => parts[2] += 1,
            (' ' | '/' | '-' | '.' | ',', _) => {}
            _ => return None,
        }
        o.extend(std::iter::repeat_n(c.to_ascii_lowercase(), n));
        rest = &rest[n * c.len_utf8()..];
    }
    (parts == [1; 3]).then_some(o)
}

impl FieldKind {
    /// The text it shows, if it is one.
    fn text(&self) -> Option<&str> {
        match self {
            FieldKind::Text(t) => Some(t),
            FieldKind::Choice { items, chosen, .. } => Some(chosen.and_then(|i| items.get(i)).map_or("", |s| s)),
            FieldKind::Check(_) => None,
        }
    }
}

/// Size of the letters of a field and where they stand, from its bottom.
fn letters(f: &FormField) -> (f32, f32) {
    let bh = f.bbox[3].max(1.);
    let size = f.size.min(bh * 0.8).max(4.);
    (size, ((bh - size) / 2. + size * 0.22).max(0.5))
}

impl crate::State<'_> {
    /// The font the fields are typed in: one that every reader has, or in an archive one that is
    /// in the file. `None` if there is none that can be.
    pub(crate) fn typed_in(&mut self) -> Option<usize> {
        if self.helv.is_none() {
            self.helv = if self.note_drawing.is_none() {
                Some(self.w.object("<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>"))
            } else {
                let fonts = self.metafile_fonts.get_or_insert_with(Default::default);
                ["Liberation Sans", "Carlito"].iter().find_map(|n| crate::fonts::to_type(&fonts.find(n, false, false), &mut self.w))
            };
        }
        self.helv
    }
    /// The field with its text whole, which is not as wide in the font it is typed in as in that of the
    /// page: wider if there is room, and if not with smaller letters.
    pub(crate) fn fitted(&mut self, f: &FormField) -> FormField {
        let mut f = f.clone();
        let Some(t) = f.kind.text() else { return f };
        let fonts = self.metafile_fonts.get_or_insert_with(Default::default);
        let face = fonts.find("Liberation Sans", false, false);
        let mut ems = |t: &str| fonts.shape_text(&face, &t.chars().take(500).collect::<String>()).width;
        // What will be put in it is not what it has now: any of its items, or a name in one with nothing.
        let later = match &f.kind {
            FieldKind::Choice { items, .. } => items.iter().take(500).max_by_key(|x| x.chars().count()).map_or(0., |x| ems(x)),
            _ if t.is_empty() && f.date.is_none() => EMPTY,
            _ => 0.,
        };
        if later > 0. && !f.read_only {
            f.bbox[2] = f.bbox[2].max((later * letters(&f).0 + 4.5).min(f.room));
        }
        if t.is_empty() {
            return f;
        }
        let ems = ems(t);
        // What is left at each side.
        let wanted = ems * letters(&f).0 + 4.5;
        f.bbox[2] = f.bbox[2].max(wanted.min(f.room));
        if f.bbox[2] < wanted && ems > 0. {
            // Not so small that it cannot be read: a text that long is seen by moving along it.
            f.size = ((f.bbox[2] - 4.5) / ems).clamp(f.size * 0.6, f.size).max(4.);
        }
        f
    }
    /// How the text of a field looks if it has letters that font does not: with the fonts that have
    /// them, as the text of the pages.
    pub(crate) fn other_letters(&mut self, f: &FormField) -> Option<(Vec<u8>, String)> {
        let t: String = f.kind.text()?.chars().take(500).collect();
        if win_ansi(&t).is_some() {
            return None;
        }
        let fonts = self.metafile_fonts.get_or_insert_with(Default::default);
        let face = fonts.find("Liberation Sans", false, false);
        let shape = fonts.shape_text(&face, &t);
        let (size, base) = letters(f);
        let (mut s, mut used) = (crate::Content::default(), crate::Letters::default());
        s.push_str("0 g ");
        self.text(&mut s, &mut used, (2., base), size, &shape, 0.);
        Some((s.0, used.all.iter().map(|(k, v)| format!("/{k} {v} 0 R")).collect()))
    }
}

/// Writes the appearance and the field; returns the annotation's dictionary without `>>`,
/// so that the caller can add what it needs.
/// `helv`: the font it is typed in; `other`: its text drawn with others, and which. `archive`: it runs nothing.
pub(crate) fn widget(w: &mut Writer, f: &FormField, height: f32, page: usize, helv: usize, other: Option<(Vec<u8>, String)>, archive: bool) -> String {
    let (bw, bh) = (f.bbox[2].max(1.), f.bbox[3].max(1.));
    let frame = format!("1 g 0 0 {} {} re f .55 G .6 w .3 .3 {} {} re S", n(bw), n(bh), n(bw - 0.6), n(bh - 0.6));
    let form = |w: &mut Writer, body: &[u8], fonts: &str| w.stream(&format!("/Type/XObject/Subtype/Form/BBox[0 0 {} {}]/Resources<</Font<</Helv {helv} 0 R{fonts}>>>>", n(bw), n(bh)), body);
    let text_look = |w: &mut Writer, t: &str| {
        let (size, base) = letters(f);
        let t: String = t.chars().take(500).collect();
        let (body, fonts) = match win_ansi(&t) {
            Some(t) => (format!("BT /Helv {} Tf 0 g 2 {} Td {t} Tj ET", n(size), n(base)).into_bytes(), String::new()),
            None => other.clone().unwrap_or_default(),
        };
        form(w, &[format!("/Tx BMC q {frame} ").as_bytes(), &body, b" Q EMC"].concat(), &fonts)
    };
    let mut flags = f.read_only as u32;
    let rect = crate::tags::rect(f.bbox, height);
    let said = match &f.date {
        Some(p) => format!("{} ({p})", f.name),
        None => f.name.clone(),
    };
    let mut s = format!("<</Type/Annot/Subtype/Widget/F 4/P {page} 0 R/Rect{rect}/T {}/TU {}/MK<</BG[1]/BC[.55]>>", string(&f.name), string(&said));
    if let Some(p) = f.date.as_deref().filter(|_| !archive) {
        // What everybody understands, and only to write it well: nothing here runs it.
        let run = |what: &str| format!("<</S/JavaScript/JS {}>>", string(&format!("AFDate_{what}Ex(\"{p}\");")));
        let _ = write!(s, "/AA<</K{}/F{}>>", run("Keystroke"), run("Format"));
    }
    match &f.kind {
        FieldKind::Text(t) => {
            let ap = text_look(w, t);
            let _ = write!(s, "/FT/Tx/V {}/DA(/Helv {} Tf 0 g)/AP<</N {ap} 0 R>>", string(t), n(f.size));
        }
        FieldKind::Check(on) => {
            let m = bw.min(bh);
            let check = format!("0 g {} w 1 J 1 j {} {} m {} {} l {} {} l S", n(m / 10.), n(m * 0.22), n(m * 0.52), n(m * 0.42), n(m * 0.28), n(m * 0.8), n(m * 0.76));
            let yes = form(w, format!("q {frame} {check} Q").as_bytes(), "");
            let off = form(w, format!("q {frame} Q").as_bytes(), "");
            let state = if *on { "Yes" } else { "Off" };
            let _ = write!(s, "/FT/Btn/V/{state}/AS/{state}/DA(/Helv 0 Tf 0 g)/AP<</N<</Yes {yes} 0 R/Off {off} 0 R>>>>");
        }
        FieldKind::Choice { items, chosen, free } => {
            // A drop-down list; with `free`, editable.
            flags |= 1 << 17;
            if *free {
                flags |= 1 << 18;
            }
            let value = chosen.and_then(|i| items.get(i)).cloned().unwrap_or_default();
            let ap = text_look(w, &value);
            let opt: String = items.iter().take(500).map(|x| string(x)).collect();
            let _ = write!(s, "/FT/Ch/Opt[{opt}]/V {}/DA(/Helv {} Tf 0 g)/AP<</N {ap} 0 R>>", string(&value), n(f.size));
            if let Some(i) = chosen {
                let _ = write!(s, "/I[{i}]");
            }
        }
    }
    if flags != 0 {
        let _ = write!(s, "/Ff {flags}");
    }
    s
}

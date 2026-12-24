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
    /// Size of the letters.
    pub size: f32,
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
        v.push(FormField { page, bbox, name, kind, read_only: f.locked, size: size.clamp(4., 24.), paragraph: f.start.p });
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

/// Text in the Windows code page of the standard fonts, as a hexadecimal string.
fn win_ansi(s: &str) -> String {
    let mut o = String::from("<");
    for c in s.chars().take(500) {
        let b = match c as u32 {
            0x20..=0x7E | 0xA0..=0xFF => c as u32 as u8,
            0x20AC => 0x80,
            0x2013 => 0x96,
            0x2014 => 0x97,
            0x2018 => 0x91,
            0x2019 => 0x92,
            0x201C => 0x93,
            0x201D => 0x94,
            0x2022 => 0x95,
            0x2026 => 0x85,
            _ => b'?',
        };
        let _ = write!(o, "{b:02X}");
    }
    o + ">"
}

/// Writes the appearance and the field; returns the annotation's dictionary without `>>`,
/// so that the caller can add what it needs.
pub(crate) fn widget(w: &mut Writer, f: &FormField, height: f32, page: usize, helv: usize) -> String {
    let (bw, bh) = (f.bbox[2].max(1.), f.bbox[3].max(1.));
    let frame = format!("1 g 0 0 {} {} re f .55 G .6 w .3 .3 {} {} re S", n(bw), n(bh), n(bw - 0.6), n(bh - 0.6));
    let form = |w: &mut Writer, body: &str| w.stream(&format!("/Type/XObject/Subtype/Form/BBox[0 0 {} {}]/Resources<</Font<</Helv {helv} 0 R>>>>", n(bw), n(bh)), body.as_bytes());
    let text_look = |w: &mut Writer, t: &str| {
        let size = f.size.min(bh * 0.8).max(4.);
        let base = ((bh - size) / 2. + size * 0.22).max(0.5);
        form(w, &format!("/Tx BMC q {frame} BT /Helv {} Tf 0 g 2 {} Td {} Tj ET Q EMC", n(size), n(base), win_ansi(t)))
    };
    let mut flags = f.read_only as u32;
    let rect = crate::tags::rect(f.bbox, height);
    let mut s = format!("<</Type/Annot/Subtype/Widget/F 4/P {page} 0 R/Rect{rect}/T {}/TU {}/MK<</BG[1]/BC[.55]>>", string(&f.name), string(&f.name));
    match &f.kind {
        FieldKind::Text(t) => {
            let ap = text_look(w, t);
            let _ = write!(s, "/FT/Tx/V {}/DA(/Helv {} Tf 0 g)/AP<</N {ap} 0 R>>", string(t), n(f.size));
        }
        FieldKind::Check(on) => {
            let m = bw.min(bh);
            let check = format!("0 g {} w 1 J 1 j {} {} m {} {} l {} {} l S", n(m / 10.), n(m * 0.22), n(m * 0.52), n(m * 0.42), n(m * 0.28), n(m * 0.8), n(m * 0.76));
            let yes = form(w, &format!("q {frame} {check} Q"));
            let off = form(w, &format!("q {frame} Q"));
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

/// The font the fields are typed in.
pub(crate) fn helvetica(w: &mut Writer) -> usize {
    w.object("<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>")
}

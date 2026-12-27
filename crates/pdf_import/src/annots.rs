//! Annotations (ISO 32000-2, 12.5): what is drawn over a page and is not in its content, such
//! as the fields of a form, the marks of a reviewer or a stamp. Each is drawn with its own
//! appearance (`/AP`); the marks without one, from what they say of themselves. The text of a
//! note becomes a comment of the page.
//!
//! No action is read here, and nothing is run or opened: the actions, sounds, films and files
//! of an annotation are left out, with a warning.
use ooxml::light_sort::LightSort;
use crate::content::{bbox_of, mul, Interp, Item, Paint, M};
use crate::file::{File, Res};
use crate::object::{Dict, Obj};
use std::fmt::Write;

/// Most annotations looked at on one page.
pub const MAX_ANNOTS: usize = 10_000;
/// Work counted for each, besides what is drawn.
const ANNOT_WORK: usize = 2048;
/// Most comments on one page (what the drawing reads), and characters of each.
const MAX_NOTES: usize = 2000;
const MAX_NOTE: usize = 20_000;
/// Most numbers of the lines and marks drawn from their description on one page, and the work
/// each counts as.
const MAX_POINTS: usize = 40_000;
const POINT_WORK: usize = 1024;
/// Opacity of a marker that cannot go under what it marks.
const MARKER: f32 = 0.4;

pub const ATTACHED: &str = "los archivos, sonidos, vídeos y objetos 3D adjuntos a las páginas del PDF no se conservan";
pub const UNKNOWN: &str = "algunas anotaciones del PDF no se entienden y no se muestran";
pub const VALUES: &str = "algunos campos rellenos del PDF no dicen cómo se dibujan y no se muestran";
pub const LINKS: &str = "los enlaces del PDF no se conservan";
pub const MANY: &str = "el PDF tiene demasiadas anotaciones: se han dejado algunas fuera";
pub const XFA: &str = "el PDF tiene un formulario XFA, que no se entiende: se ve lo que trae para los demás programas";

/// The text of a note, as a comment.
#[derive(Debug, PartialEq)]
pub struct Note {
    /// Its top left corner, in points of the page.
    pub at: (f64, f64),
    pub author: String,
    /// `2026-12-22T10:30:00`, or nothing.
    pub date: String,
    pub text: String,
}

/// Bytes looked at for that many characters: four each, a mark and a language.
fn text_bytes(most: usize) -> usize {
    most.saturating_mul(4).saturating_add(64)
}
/// The characters of PDFDocEncoding that are not those of Latin-1.
const DOC: [(u8, &str); 2] = [(0x18, "˘ˇˆ˙˝˛˚˜"), (0x80, "•†‡…—–ƒ⁄‹›−‰„“”‘’‚™ﬁﬂŁŒŠŸŽıłœšž\u{fffd}€")];

/// A text string (7.9.2.2), of at most `most` characters. Of a longer one, only its beginning
/// is looked at: whoever calls may do it again for each time the string is used.
pub fn text(b: &[u8], most: usize) -> String {
    let b = &b[..b.len().min(text_bytes(most))];
    if let Some(u) = b.strip_prefix(&[0xFE, 0xFF]) {
        let v = u.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]));
        let mut language = false;
        // A language between two escapes is not text.
        return char::decode_utf16(v).map(|c| c.unwrap_or('\u{fffd}')).filter(|c| {
            language ^= *c == '\u{1b}';
            !language && *c != '\u{1b}'
        }).take(most).collect();
    }
    if let Some(u) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(u).chars().take(most).collect();
    }
    b.iter().take(most).map(|&c| DOC.iter().find_map(|(from, s)| s.chars().nth(c.checked_sub(*from)? as usize)).unwrap_or(c as char)).collect()
}

/// `D:20261222103000+01'00'` as a date of a comment.
fn date(s: &str) -> String {
    let s = s.strip_prefix("D:").unwrap_or(s);
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    // Only digits up to `n`, one byte each.
    let two = |i: usize, or: &'static str| if n >= i + 2 { s[i..i + 2].to_string() } else { or.to_string() };
    if n < 4 {
        return String::new();
    }
    let (month, day) = (two(4, "01"), two(6, "01"));
    let (h, m, sec) = (two(8, "00"), two(10, "00"), two(12, "00"));
    if !("01"..="12").contains(&&*month) || !("01"..="31").contains(&&*day) || &*h > "23" || &*m > "59" || &*sec > "59" {
        return String::new();
    }
    format!("{}-{month}-{day}T{h}:{m}:{sec}", &s[..4])
}

/// The value of `k`, resolved.
pub fn get<'a>(f: &File, d: &'a Dict, k: &[u8]) -> Option<Res<'a>> {
    d.get(k).map(|o| f.resolve(o))
}
pub fn name<'a>(d: &'a Dict, k: &[u8]) -> Option<&'a [u8]> {
    d.get(k)?.as_name()
}
/// Some numbers, all of them finite and not huge.
pub fn numbers(f: &File, o: Option<&Obj>, most: usize) -> Option<Vec<f64>> {
    let o = f.resolve(o?);
    let a = o.as_array()?;
    a.iter().take(most).map(|x| f.resolve(x).as_f64().filter(|v| v.abs() < 1e7)).collect()
}
/// `/Rect`, from its bottom left corner.
pub fn rect(f: &File, d: &Dict) -> Option<[f64; 4]> {
    let r = numbers(f, d.get(b"Rect"), 5)?;
    let [a, b, c, e] = r[..] else { return None };
    Some([a.min(c), b.min(e), a.max(c), b.max(e)])
}

/// The stream that draws an annotation now, if it has one.
pub fn appearance(f: &File, d: &Dict) -> Option<Obj> {
    let ap = get(f, d, b"AP")?;
    let n = ap.as_dict()?.get(b"N")?;
    let o = f.resolve(n);
    match &*o {
        Obj::Stream(_) => Some(n.clone()),
        // One for each state, and the state it is in.
        Obj::Dict(states) => {
            let s = states.get(get(f, d, b"AS")?.as_name()?)?;
            f.resolve(s).as_stream().map(|_| s.clone())
        }
        _ => None,
    }
}

/// From the space of the form of an appearance (its `/Matrix` aside) to that of the page
/// (12.5.5): its box, once turned, is made to fill the rectangle.
fn placed(f: &File, form: &Obj, r: [f64; 4]) -> Option<M> {
    let o = f.resolve(form);
    let d = o.as_dict()?;
    let b = numbers(f, d.get(b"BBox"), 5)?;
    let [x0, y0, x1, y1] = b[..] else { return None };
    let m = match numbers(f, d.get(b"Matrix"), 7).as_deref() {
        Some(&[a, b, c, d, e, f]) => [a, b, c, d, e, f],
        _ => crate::content::ID,
    };
    let p = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| crate::content::apply(&m, x, y));
    let of = |v: [f64; 4]| (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
    let ((bx0, bx1), (by0, by1)) = (of(p.map(|p| p.0)), of(p.map(|p| p.1)));
    let (w, h) = (bx1 - bx0, by1 - by0);
    if !(w > 1e-6 && h > 1e-6 && r[2] > r[0] && r[3] > r[1]) {
        return None;
    }
    let (sx, sy) = ((r[2] - r[0]) / w, (r[3] - r[1]) / h);
    Some([sx, 0., 0., sy, r[0] - bx0 * sx, r[1] - by0 * sy])
}

/// The operands of a colour and its operator, for lines or for fills.
fn colour(f: &File, d: &Dict, k: &[u8], line: bool) -> Option<String> {
    let c = numbers(f, d.get(k), 5)?;
    let op = match (c.len(), line) {
        (1, true) => "G",
        (3, true) => "RG",
        (4, true) => "K",
        (1, _) => "g",
        (3, _) => "rg",
        (4, _) => "k",
        _ => return None,
    };
    Some(c.iter().map(|v| format!("{v} ")).collect::<String>() + op + "\n")
}

/// The points of a list of numbers, taken from the `left` ones that may still be read. All of
/// it is counted before reading it, and an empty or a wrong list too.
fn points(f: &File, o: Option<&Obj>, left: &mut usize) -> Option<Vec<(f64, f64)>> {
    let o = f.resolve(o?);
    let n = o.as_array()?.len().min(*left);
    let cost = n.max(8);
    if *left == 0 || !f.spend(cost.saturating_mul(POINT_WORK)) {
        *left = 0;
        return None;
    }
    *left = left.saturating_sub(cost);
    let v = numbers(f, Some(&o), n)?;
    Some(v.chunks_exact(2).map(|p| (p[0], p[1])).collect())
}

/// The width of the border, and its dashes.
fn border(f: &File, d: &Dict) -> (f64, Option<Vec<f64>>) {
    if let Some(b) = get(f, d, b"BS") {
        let Some(b) = b.as_dict() else { return (1., None) };
        let w = get(f, b, b"W").and_then(|w| w.as_f64()).unwrap_or(1.);
        let dash = (name(b, b"S") == Some(b"D")).then(|| numbers(f, b.get(b"D"), 8).filter(|v| !v.is_empty()).unwrap_or_else(|| vec![3.]));
        return (w.clamp(0., 1000.), dash);
    }
    match get(f, d, b"Border").as_deref().and_then(Obj::as_array) {
        Some(a) => {
            let dash = a.get(3).and_then(|x| numbers(f, Some(x), 8)).filter(|v| !v.is_empty());
            (a.get(2).and_then(|w| f.resolve(w).as_f64()).unwrap_or(1.).clamp(0., 1000.), dash)
        }
        None => (1., None),
    }
}

/// The content that draws a mark from what it says, in the space of the page. `None`: it is
/// not known how. Empty: there is nothing to see. `left`: numbers that may still be read.
fn described(f: &File, d: &Dict, kind: &[u8], r: [f64; 4], left: &mut usize) -> Option<String> {
    let mut o = String::new();
    let line = |o: &mut String, v: &[(f64, f64)]| {
        for (i, (x, y)) in v.iter().enumerate() {
            let _ = write!(o, "{x} {y} {} ", if i == 0 { "m" } else { "l" });
        }
    };
    match kind {
        b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly" => {
            let q = points(f, d.get(b"QuadPoints"), left);
            if q.is_none() && *left == 0 {
                return Some(o);
            }
            let q = q.filter(|q| q.len() >= 4).unwrap_or_else(|| vec![(r[0], r[3]), (r[2], r[3]), (r[0], r[1]), (r[2], r[1])]);
            let marker = kind == b"Highlight";
            o += &colour(f, d, b"C", !marker).unwrap_or_else(|| if marker { "1 1 0 rg\n".into() } else { "0 G\n".into() });
            // As every program writes them: both ends of the top, then of the bottom.
            for q in q.chunks_exact(4) {
                let (a, b, c, e) = (q[0], q[1], q[2], q[3]);
                if marker {
                    line(&mut o, &[a, b, e, c]);
                    o += "f\n";
                    continue;
                }
                let up = if kind == b"StrikeOut" { 0.45 } else { 0.08 };
                let at = |low: (f64, f64), high: (f64, f64)| (low.0 + (high.0 - low.0) * up, low.1 + (high.1 - low.1) * up);
                let _ = write!(o, "{} w ", ((a.0 - c.0).hypot(a.1 - c.1) * 0.06).clamp(0.3, 10.));
                line(&mut o, &[at(c, a), at(e, b)]);
                o += "S\n";
            }
        }
        b"Square" | b"Circle" | b"Line" | b"PolyLine" | b"Polygon" | b"Ink" => {
            let (w, dash) = border(f, d);
            let inside = colour(f, d, b"IC", false).filter(|_| !matches!(kind, b"Line" | b"PolyLine" | b"Ink"));
            let edge = (w > 0.).then(|| colour(f, d, b"C", true).unwrap_or_else(|| "0 G\n".into()));
            let _ = write!(o, "{}{}{w} w ", inside.as_deref().unwrap_or(""), edge.as_deref().unwrap_or(""));
            if let Some(v) = dash {
                let _ = write!(o, "[{}] 0 d ", v.iter().map(|x| format!("{x} ")).collect::<String>());
            }
            let paint = match (inside.is_some(), edge.is_some()) {
                (true, true) => "b",
                (true, false) => "f",
                (false, true) if matches!(kind, b"Square" | b"Circle" | b"Polygon") => "s",
                (false, true) => "S",
                (false, false) => return Some(String::new()),
            };
            match kind {
                b"Square" | b"Circle" => {
                    let e = numbers(f, d.get(b"RD"), 4).filter(|v| v.len() == 4).unwrap_or(vec![0.; 4]);
                    let (x0, y0, x1, y1) = (r[0] + e[0] + w / 2., r[1] + e[1] + w / 2., r[2] - e[2] - w / 2., r[3] - e[3] - w / 2.);
                    if x0 >= x1 || y0 >= y1 {
                        return Some(String::new());
                    }
                    if kind == b"Square" {
                        line(&mut o, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
                    } else {
                        let (cx, cy, rx, ry) = ((x0 + x1) / 2., (y0 + y1) / 2., (x1 - x0) / 2., (y1 - y0) / 2.);
                        let (kx, ky) = (rx * 0.5523, ry * 0.5523);
                        let _ = write!(o, "{x1} {cy} m {x1} {} {} {y1} {cx} {y1} c {} {y1} {x0} {} {x0} {cy} c {x0} {} {} {y0} {cx} {y0} c {} {y0} {x1} {} {x1} {cy} c ", cy + ky, cx + kx, cx - kx, cy + ky, cy - ky, cx - kx, cx + kx, cy - ky);
                    }
                    o += paint;
                }
                b"Ink" => {
                    let list = get(f, d, b"InkList")?;
                    for s in list.as_array()?.iter().take(MAX_POINTS / 8) {
                        if *left == 0 {
                            break;
                        }
                        line(&mut o, &points(f, Some(s), left).unwrap_or_default());
                    }
                    o += paint;
                }
                _ => {
                    line(&mut o, &points(f, d.get(if kind == b"Line" { b"L" } else { b"Vertices" }), left)?);
                    o += paint;
                }
            }
        }
        _ => return None,
    }
    Some(o)
}

/// The box of what was drawn.
fn bounds(v: &[Item]) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    for i in v {
        if let Some(x) = bounds_of(i) {
            b = Some(b.map_or(x, |b| [b[0].min(x[0]), b[1].min(x[1]), b[2].max(x[2]), b[3].max(x[3])]));
        }
    }
    b
}
fn bounds_of(i: &Item) -> Option<[f64; 4]> {
    match i {
        Item::Text(r) => {
            let (ex, ey) = (r.x + r.width * r.angle.cos(), r.y + r.width * r.angle.sin());
            // Up from the baseline, whatever its direction.
            let (ux, uy) = (0.7 * r.size * r.angle.sin(), -0.7 * r.size * r.angle.cos());
            let (x, y) = ([r.x, ex, r.x + ux, ex + ux], [r.y, ey, r.y + uy, ey + uy]);
            let of = |v: [f64; 4]| (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
            let ((a, c), (b, d)) = (of(x), of(y));
            Some([a, b, c, d])
        }
        Item::Path(p) => bbox_of(&p.segs),
        Item::Image(i) => {
            let c = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)].map(|(x, y)| crate::content::apply(&i.m, x, y));
            bbox_of(&[crate::content::Seg::M(c[0].0, c[0].1), crate::content::Seg::L(c[1].0, c[1].1), crate::content::Seg::L(c[2].0, c[2].1), crate::content::Seg::L(c[3].0, c[3].1)])
        }
        Item::Break => None,
    }
}

/// Where a marker goes among what the page has so that the text shows over it: before the
/// first text it touches. `boxes`: those of the items. The second is whether something it
/// touches would be covered there.
fn under(page: &[Item], boxes: &[Option<[f64; 4]>], b: [f64; 4]) -> (usize, bool) {
    let touches = |k: usize| boxes[k].is_some_and(|x| x[0] < b[2] && b[0] < x[2] && x[1] < b[3] && b[1] < x[3]);
    let dark = |p: Paint| [16, 8, 0].iter().map(|s| (p.rgb >> s) & 255).sum::<u32>() < 384;
    let mut covers = false;
    for (k, i) in page.iter().enumerate() {
        if !touches(k) {
            continue;
        }
        match i {
            Item::Text(_) => {
                // Before all the text that comes together: the paragraph stays one.
                let k = page[..k].iter().rposition(|i| !matches!(i, Item::Text(_))).map_or(0, |j| j + 1);
                return (k, covers);
            }
            Item::Image(_) => covers = true,
            Item::Path(p) => covers |= p.shade.is_some() || p.fill.is_some_and(dark) || p.stroke.as_ref().is_some_and(|s| dark(s.paint)),
            Item::Break => {}
        }
    }
    (page.len(), covers)
}

/// Draws the annotations of a page over what it already has, and gives their notes.
/// `m`: the space of the page to the one it is shown in; `turn`: how much the page is turned.
pub fn draw(f: &File, it: &mut Interp, list: &Obj, m: &M, turn: i64) -> Vec<Note> {
    let list = f.resolve(list);
    let list = list.as_array().unwrap_or_default();
    let mut notes = vec![];
    let content = it.items.len();
    // Markers, and before which item of the page each goes.
    let mut markers: Vec<(usize, Vec<Item>)> = vec![];
    let mut boxes = vec![];
    let mut left = MAX_POINTS;
    let mut fonts = crate::field_look::Fonts::default();
    let mut warn: Vec<&'static str> = vec![];
    if list.len() > MAX_ANNOTS {
        warn.push(MANY);
    }
    for a in list.iter().take(MAX_ANNOTS) {
        if !f.spend(ANNOT_WORK) {
            break;
        }
        let a = f.resolve(a);
        let Some(d) = a.as_dict() else { continue };
        let kind = name(d, b"Subtype").unwrap_or_default();
        let flags = get(f, d, b"F").and_then(|x| x.as_i64()).unwrap_or(0);
        // Hidden, or not shown on a screen: no program shows it. The window of a comment is
        // not something of the page.
        if flags & (2 | 32) != 0 || kind == b"Popup" {
            continue;
        }
        let Some(r) = rect(f, d) else { continue };
        let known = matches!(kind, b"Text" | b"Link" | b"FreeText" | b"Line" | b"Square" | b"Circle" | b"Polygon" | b"PolyLine" | b"Highlight" | b"Underline" | b"Squiggly" | b"StrikeOut" | b"Caret" | b"Stamp" | b"Ink" | b"Widget" | b"Redact" | b"Watermark");
        if matches!(kind, b"FileAttachment" | b"Sound" | b"Movie" | b"Screen" | b"3D" | b"RichMedia") {
            warn.push(ATTACHED);
        } else if !known && flags & 1 != 0 {
            // Of a kind not known, which asks not to be shown then.
            continue;
        }
        // Those that do not turn with the page: about their top left corner. The icon of a note never does.
        let m = match (flags & 16 != 0 || kind == b"Text", turn) {
            (true, 90 | 180 | 270) => {
                let (s, c) = [(1., 0.), (0., -1.), (-1., 0.)][turn as usize / 90 - 1];
                let (x, y) = (r[0], r[3]);
                mul(&[c, s, -s, c, x - c * x + s * y, y - s * x - c * y], m)
            }
            _ => *m,
        };
        let from = it.items.len();
        it.items.push(Item::Break);
        let was = std::mem::take(&mut it.multiplied);
        let alpha = get(f, d, b"CA").and_then(|x| x.as_f64()).unwrap_or(1.).clamp(0., 1.) as f32;
        // LibreOffice leaves that of a field with nothing inside, for the reader to make.
        // The icon of a note is that of its comment, which every program draws in its own way: as a drawing of the page
        // too, there would be one more each time the page is saved.
        let comment = || kind == b"Text" && d.get(b"State").is_none() && get(f, d, b"Contents").is_some_and(|b| !text(b.as_str().unwrap_or_default(), 200).trim().is_empty());
        let own = appearance(f, d).filter(|o| (kind != b"Widget" || !crate::field_look::blank(f, o)) && !comment());
        let mut marker = false;
        if let Some(form) = &own {
            if let Some(p) = placed(f, form, r) {
                it.over_page(Err(form), &mul(&p, &m), 1.);
            }
            marker = it.multiplied;
        } else if let Some(c) = described(f, d, kind, r, &mut left) {
            marker = kind == b"Highlight";
            it.over_page(Ok(c.as_bytes()), &m, alpha);
        } else if kind == b"Widget" {
            match crate::field_look::missing(f, d, r, &mut fonts) {
                Ok(Some(s)) => it.over_page(Err(&Obj::Stream(std::rc::Rc::new(s))), &mul(&[1., 0., 0., 1., r[0], r[1]], &m), 1.),
                Ok(None) => {}
                Err(()) => warn.push(VALUES),
            }
        } else if kind == b"Link" && (d.get(b"A").is_some() || d.get(b"Dest").is_some()) {
            warn.push(LINKS);
        } else if !known || matches!(kind, b"FreeText" | b"Stamp") {
            warn.push(UNKNOWN);
        }
        if left == 0 {
            warn.push(MANY);
        }
        it.multiplied = was;
        if it.items.len() == from + 1 {
            it.items.pop();
        } else if marker && f.spend(content) {
            let mut v = it.items.split_off(from);
            // Once for all the markers: a path may be long.
            if boxes.is_empty() {
                boxes = it.items[..content].iter().map(bounds_of).collect();
            }
            if let Some(b) = bounds(&v) {
                let (k, covers) = under(&it.items[..content], &boxes, b);
                if covers {
                    for i in &mut v {
                        if let Item::Path(p) = i {
                            p.fill.iter_mut().for_each(|x| x.alpha = x.alpha.min(MARKER));
                        }
                    }
                }
                // The text around it goes on as it was.
                v.retain(|i| !matches!(i, Item::Break));
                markers.push((k, v));
            }
        }
        // What was written about it. The text of the others is what they show, or a
        // description of them.
        if matches!(kind, b"Widget" | b"Link" | b"FreeText" | b"Watermark" | b"Redact") || d.get(b"State").is_some() {
            continue;
        }
        let Some(b) = get(f, d, b"Contents") else { continue };
        if !f.spend(text_bytes(MAX_NOTE).min(b.as_str().map_or(0, <[u8]>::len))) {
            break;
        }
        let t = text(b.as_str().unwrap_or_default(), MAX_NOTE).replace("\r\n", "\n").replace('\r', "\n");
        if t.trim().is_empty() {
            continue;
        }
        if notes.len() >= MAX_NOTES || !f.spend_note(t.len()) {
            warn.push(MANY);
            continue;
        }
        // The corner that is seen at the top left, whichever it is of a page that is turned.
        let (a, b) = (crate::content::apply(&m, r[0], r[3]), crate::content::apply(&m, r[2], r[1]));
        let at = (a.0.min(b.0), a.1.min(b.1));
        let string = |k: &[u8], most: usize| get(f, d, k).and_then(|x| x.as_str().map(|s| text(s, most))).unwrap_or_default();
        let when = [&b"M"[..], b"CreationDate"].map(|k| date(&string(k, 40))).into_iter().find(|s| !s.is_empty()).unwrap_or_default();
        notes.push(Note { at: (at.0.max(0.), at.1.max(0.)), author: string(b"T", 200), date: when, text: t });
    }
    if !markers.is_empty() {
        // All at once, each before its item, in the order they were drawn.
        markers.light_sort_by_key(|x| x.0);
        let mut markers = markers.into_iter().peekable();
        let old = std::mem::take(&mut it.items);
        let mut v = Vec::with_capacity(old.len() + 16);
        for (k, i) in old.into_iter().enumerate() {
            while let Some((_, x)) = markers.next_if(|x| x.0 <= k) {
                v.extend(x);
            }
            v.push(i);
        }
        v.extend(markers.flat_map(|x| x.1));
        it.items = v;
    }
    for w in warn {
        if !it.warnings.contains(&w) {
            it.warnings.push(w);
        }
    }
    notes
}

#[cfg(test)]
#[path = "annots_tests.rs"]
mod tests;

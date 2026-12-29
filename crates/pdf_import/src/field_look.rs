//! How a form field is drawn (ISO 32000-2, 12.7.4.3): its box, its text, its list or its mark,
//! made from what the field says of itself. Of its default appearance, only the font, the size
//! and the colour are taken: nothing written by the file goes into the content made here.
use crate::annots::{get, name, numbers, text};
use crate::file::{File, Res};
use crate::font::Font;
use crate::object::{Dict, Lexer, Obj, Stream, Tok};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

/// The kind of letter wanted for a text drawn as shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Face {
    pub serif: bool,
    pub fixed: bool,
    pub bold: bool,
    pub italic: bool,
}

/// Draws a line of text for a font that has no codes for it: its width and the path operators
/// of its letters, at size 1 and with the baseline at 0.
pub type Outlines<'a> = &'a dyn Fn(&str, Face) -> Option<(f64, String)>;

/// What a field shows.
pub enum Show<'a> {
    Line(&'a str),
    Lines(&'a str),
    /// One letter in each of so many cells.
    Comb(&'a str, usize),
    /// The rows of a list, and the chosen ones.
    List(&'a [String], &'a [usize]),
    /// The mark of a box, or without it; `true` if it is one of several to choose from.
    Mark(bool, bool),
}

/// Longest side of a field drawn, in points.
const MAX_SIDE: f64 = 20_000.;
/// Work of loading a font, and of each letter measured.
const FONT_WORK: usize = 4096;
/// The smallest letter of a size chosen here.
const SMALL: f64 = 4.;
/// Space between lines, by the size of the letter.
const LEADING: f64 = 1.15;

/// The fonts of the fields of a file.
#[derive(Default)]
pub struct Fonts {
    /// `/DR/Font` of the form; without it, only the standard ones.
    given: Option<Dict>,
    known: HashMap<Vec<u8>, Option<Rc<Loaded>>>,
    own: HashMap<Face, Rc<Loaded>>,
    /// `/DA` of the form, once looked for.
    da: Option<Vec<u8>>,
}
struct Loaded {
    font: Font,
    obj: Obj,
}

fn face(name: &[u8]) -> Face {
    // `HeBO`, `TiIt`, `CoBo`: the short names forms use, besides the whole ones.
    let short = name.len() == 4;
    let has = |v: &[&str]| v.iter().any(|x| name.windows(x.len()).any(|w| w.eq_ignore_ascii_case(x.as_bytes())));
    let ends = |v: &[&[u8]]| short && v.contains(&&name[2..]);
    Face { serif: name.starts_with(b"Ti") || has(&["times", "serif", "roman", "georgia"]), fixed: name.starts_with(b"Co") || has(&["mono"]), bold: has(&["bold"]) || ends(&[b"Bo", b"BO", b"BI"]), italic: has(&["italic", "oblique"]) || ends(&[b"Ob", b"BO", b"It", b"BI"]) }
}

impl Fonts {
    pub fn new(given: Option<Dict>) -> Fonts {
        Fonts { given, ..Default::default() }
    }
    fn given(&mut self, f: &File, n: &[u8]) -> Option<Rc<Loaded>> {
        let o = self.given.as_ref()?.get(n)?.clone();
        if let Some(x) = self.known.get(n) {
            return x.clone();
        }
        let made = f.spend(FONT_WORK).then(|| f.resolve(&o)).and_then(|r| {
            let d = r.as_dict()?;
            // Of several bytes for each letter, or drawn by the file: not to write with. And
            // part of a font has only the letters it was made for.
            let part = name(d, b"BaseFont").is_some_and(|b| b.get(6) == Some(&b'+'));
            if part || !matches!(name(d, b"Subtype"), Some(b"Type1" | b"TrueType" | b"MMType1")) {
                return None;
            }
            Some(Rc::new(Loaded { font: Font::load(f, d), obj: o.clone() }))
        });
        self.known.insert(n.to_vec(), made.clone());
        made
    }
    fn own(&mut self, f: &File, face: Face) -> Rc<Loaded> {
        self.own.entry(face).or_insert_with(|| {
            f.spend(FONT_WORK);
            let base = match (face.fixed, face.serif, face.bold, face.italic) {
                (true, _, false, false) => "Courier",
                (true, _, true, false) => "Courier-Bold",
                (true, _, false, true) => "Courier-Oblique",
                (true, _, true, true) => "Courier-BoldOblique",
                (_, true, false, false) => "Times-Roman",
                (_, true, true, false) => "Times-Bold",
                (_, true, false, true) => "Times-Italic",
                (_, true, true, true) => "Times-BoldItalic",
                (_, _, false, false) => "Helvetica",
                (_, _, true, false) => "Helvetica-Bold",
                (_, _, false, true) => "Helvetica-Oblique",
                (_, _, true, true) => "Helvetica-BoldOblique",
            };
            let mut d = Dict::default();
            for (k, v) in [("Type", "Font"), ("Subtype", "Type1"), ("BaseFont", base), ("Encoding", "WinAnsiEncoding")] {
                d.insert(k.as_bytes(), Obj::Name(v.as_bytes().to_vec()));
            }
            Rc::new(Loaded { font: Font::load(f, &d), obj: Obj::Dict(d) })
        }).clone()
    }
    /// The default appearance of the whole form.
    pub fn da(&mut self, f: &File) -> Vec<u8> {
        self.da.get_or_insert_with(|| {
            let form = f.catalog().get(b"AcroForm").cloned();
            let form = form.as_ref().map(|o| f.resolve(o));
            let da = form.as_ref().and_then(|o| get(f, o.as_dict()?, b"DA"));
            da.and_then(|x| x.as_str().map(|s| s[..s.len().min(MAX_DA + 1)].to_vec())).unwrap_or_default()
        }).clone()
    }
}

/// What writes a text: a font with codes for all of it, or shapes.
enum Pen<'a> {
    Codes(Rc<Loaded>),
    Shapes(Outlines<'a>, Face),
}
impl Pen<'_> {
    /// The width of a line at size 1, and how it is drawn.
    fn line(&self, s: &str) -> Option<(f64, String)> {
        match self {
            Pen::Codes(l) => {
                let (mut w, mut o) = (0., String::new());
                for c in s.chars() {
                    let (code, cid) = l.font.code_of(c)?;
                    w += l.font.advance(code, cid);
                    let _ = write!(o, "{code:02X}");
                }
                Some((w, o))
            }
            Pen::Shapes(d, face) => d(s, *face).filter(|x| x.0.is_finite()),
        }
    }
    fn width(&self, s: &str) -> Option<f64> {
        Some(self.line(s)?.0)
    }
    fn draw(&self, o: &mut String, s: &str, size: f64, x: f64, y: f64) -> Option<()> {
        let (_, t) = self.line(s)?;
        let _ = match self {
            _ if t.is_empty() => Ok(()),
            Pen::Codes(_) => writeln!(o, "BT /F0 {size:.3} Tf {x:.3} {y:.3} Td <{t}> Tj ET"),
            Pen::Shapes(..) => writeln!(o, "q {size:.3} 0 0 {size:.3} {x:.3} {y:.3} cm\n{t}f Q"),
        };
        Some(())
    }
    /// The lines a text takes in that width, both at size 1.
    fn wrap(&self, s: &str, width: f64) -> Option<Vec<String>> {
        let mut out = vec![];
        for p in s.split('\n') {
            let (mut line, mut w) = (String::new(), 0.);
            for word in p.split_inclusive(' ') {
                let full = self.width(word)?;
                let seen = self.width(word.trim_end_matches(' '))?;
                if w > 0. && w + seen > width {
                    out.push(std::mem::take(&mut line));
                    w = 0.;
                }
                if seen <= width {
                    line.push_str(word);
                    w += full;
                    continue;
                }
                // Longer than the field: by letters.
                for c in word.chars() {
                    let cw = self.width(c.encode_utf8(&mut [0; 4]))?;
                    if w > 0. && w + cw > width {
                        out.push(std::mem::take(&mut line));
                        w = 0.;
                    }
                    line.push(c);
                    w += cw;
                }
            }
            out.push(line);
        }
        Some(out)
    }
}

/// Bytes read of a default appearance. One more is kept, to know that it was longer.
const MAX_DA: usize = 1000;

/// The font, the size (0: the one that fits) and the colour of a default appearance.
fn default_appearance(da: &[u8]) -> (Vec<u8>, f64, String) {
    let mut l = Lexer::new(&da[..da.len().min(MAX_DA)], 0);
    let (mut font, mut size, mut colour) = (vec![], 0., "0 g\n".to_string());
    let mut args: Vec<Obj> = vec![];
    while let Some(t) = l.token() {
        match t {
            Tok::Obj(o) => args.push(o),
            Tok::Keyword(k) => {
                let n: Vec<f64> = args.iter().filter_map(Obj::as_f64).filter(|v| v.is_finite()).collect();
                match (&k[..], n.len()) {
                    (b"Tf", 1..) => {
                        font = args.iter().rev().find_map(|a| a.as_name()).unwrap_or_default().to_vec();
                        size = n[n.len() - 1].abs().min(1000.);
                    }
                    (b"g", 1) | (b"rg", 3) | (b"k", 4) => {
                        colour = n.iter().map(|v| format!("{:.3} ", v.clamp(0., 1.))).collect::<String>() + &String::from_utf8_lossy(&k) + "\n";
                    }
                    _ => {}
                }
                args.clear();
            }
            _ => {}
        }
    }
    (font, size, colour)
}

fn colour(f: &File, mk: Option<&Dict>, k: &[u8], line: bool) -> Option<String> {
    let c = numbers(f, mk?.get(k), 5)?;
    let op = match (c.len(), line) {
        (1, true) => "G",
        (3, true) => "RG",
        (4, true) => "K",
        (1, _) => "g",
        (3, _) => "rg",
        (4, _) => "k",
        _ => return None,
    };
    Some(c.iter().map(|v| format!("{:.3} ", v.clamp(0., 1.))).collect::<String>() + op + "\n")
}

fn ellipse(o: &mut String, [x0, y0, x1, y1]: [f64; 4]) {
    let (cx, cy, rx, ry) = ((x0 + x1) / 2., (y0 + y1) / 2., (x1 - x0) / 2., (y1 - y0) / 2.);
    let (kx, ky) = (rx * 0.5523, ry * 0.5523);
    let _ = writeln!(o, "{x1:.3} {cy:.3} m {x1:.3} {:.3} {:.3} {y1:.3} {cx:.3} {y1:.3} c {:.3} {y1:.3} {x0:.3} {:.3} {x0:.3} {cy:.3} c", cy + ky, cx + kx, cx - kx, cy + ky);
    let _ = writeln!(o, "{x0:.3} {:.3} {:.3} {y0:.3} {cx:.3} {y0:.3} c {:.3} {y0:.3} {x1:.3} {:.3} {x1:.3} {cy:.3} c h", cy - ky, cx - kx, cx + kx, cy - ky);
}

/// The mark of a box, by the letter of ZapfDingbats the field asks for.
fn mark(o: &mut String, ca: &[u8], w: f64, h: f64) {
    let s = w.min(h) * 0.7;
    let (x, y) = ((w - s) / 2., (h - s) / 2.);
    let mut shape = |p: &[(f64, f64)]| {
        for (i, (a, b)) in p.iter().enumerate() {
            let _ = write!(o, "{:.3} {:.3} {} ", x + a * s, y + b * s, if i == 0 { "m" } else { "l" });
        }
        o.push_str("h f\n");
    };
    match ca {
        b"l" => {
            let q = s * 0.15;
            ellipse(o, [x + q, y + q, x + s - q, y + s - q]);
            o.push_str("f\n");
        }
        b"8" => shape(&[(0.12, 0.), (0.5, 0.38), (0.88, 0.), (1., 0.12), (0.62, 0.5), (1., 0.88), (0.88, 1.), (0.5, 0.62), (0.12, 1.), (0., 0.88), (0.38, 0.5), (0., 0.12)]),
        b"n" => shape(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)]),
        b"u" => shape(&[(0.5, 0.), (0.95, 0.5), (0.5, 1.), (0.05, 0.5)]),
        b"H" => {
            let p: Vec<(f64, f64)> = (0..10).map(|k| {
                let (a, r) = (std::f64::consts::PI * (0.5 + k as f64 / 5.), if k % 2 == 0 { 0.5 } else { 0.2 });
                (0.5 + r * a.cos(), 0.5 + r * a.sin())
            }).collect();
            shape(&p);
        }
        _ => shape(&[(0., 0.45), (0.14, 0.58), (0.38, 0.3), (0.86, 0.95), (1., 0.84), (0.4, 0.02)]),
    }
}

/// Whether what is written with that default appearance is seen: dark letters on a light box.
/// One that is not read whole may change the colour in what is left.
pub fn legible(f: &File, mk: Option<&Dict>, da: &[u8]) -> bool {
    let light = |s: &str| {
        let n: Vec<f64> = s.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        match n[..] {
            [g] => Some(g),
            [r, g, b] => Some(0.3 * r + 0.59 * g + 0.11 * b),
            [c, m, y, k] => Some((1. - 0.3 * c - 0.59 * m - 0.11 * y) * (1. - k)),
            _ => None,
        }
    };
    let dark = light(&default_appearance(da).2).is_some_and(|v| v <= 0.5);
    da.len() <= MAX_DA && dark && colour(f, mk, b"BG", false).is_none_or(|c| light(&c).is_some_and(|v| v >= 0.75))
}

/// The appearance of a field of that rectangle: a form with its font.
/// `None` if there is no way to write its text.
pub fn make(f: &File, widget: &Dict, r: [f64; 4], da: &[u8], q: i64, fonts: &mut Fonts, show: &Show, shapes: Outlines) -> Option<Stream> {
    look(f, widget, r, da, q, fonts, show, shapes).map(|x| x.0)
}

/// The same, and whether all of it is surely in sight: written with the letters of a font, and
/// inside the box.
#[allow(clippy::too_many_arguments)]
pub fn look(f: &File, widget: &Dict, r: [f64; 4], da: &[u8], q: i64, fonts: &mut Fonts, show: &Show, shapes: Outlines) -> Option<(Stream, bool)> {
    let (rw, rh) = (r[2] - r[0], r[3] - r[1]);
    if !(rw <= MAX_SIDE && rh <= MAX_SIDE) {
        return None;
    }
    let mk = get(f, widget, b"MK");
    let mk = mk.as_ref().and_then(|m| m.as_dict());
    let turn = mk.and_then(|m| get(f, m, b"R")).and_then(|x| x.as_i64()).unwrap_or(0).rem_euclid(360);
    let (w, h, matrix) = match turn {
        90 => (rh, rw, Some([0., 1., -1., 0., rw, 0.])),
        180 => (rw, rh, Some([-1., 0., 0., -1., rw, rh])),
        270 => (rh, rw, Some([0., -1., 1., 0., 0., rh])),
        _ => (rw, rh, None),
    };
    let ca = mk.and_then(|m| get(f, m, b"CA")).and_then(|x| x.as_str().map(|s| s[..s.len().min(8)].to_vec()));
    let ca = ca.unwrap_or_else(|| if matches!(show, Show::Mark(_, true)) { b"l".to_vec() } else { b"4".to_vec() });
    let round = matches!(show, Show::Mark(_, true)) && ca == b"l";
    let mut o = String::new();
    // The box.
    let line = colour(f, mk, b"BC", true);
    let bs = get(f, widget, b"BS");
    let bs = bs.as_ref().and_then(|b| b.as_dict());
    let bw = match (&line, bs.and_then(|b| get(f, b, b"W")).and_then(|x| x.as_f64())) {
        (None, _) => 0.,
        (_, Some(v)) if v.is_finite() => v.clamp(0., w.min(h) / 4.),
        _ => 1f64.min(w.min(h) / 4.),
    };
    let style = bs.and_then(|b| name(b, b"S")).unwrap_or(b"S");
    if let Some(c) = colour(f, mk, b"BG", false) {
        o += &c;
        if round {
            ellipse(&mut o, [0., 0., w, h]);
        } else {
            let _ = write!(o, "0 0 {w:.3} {h:.3} re ");
        }
        o.push_str("f\n");
    }
    if let (Some(c), true) = (line, bw > 0.) {
        let _ = write!(o, "{bw:.3} w\n{c}");
        if style == b"D" {
            o.push_str("[3] 0 d\n");
        }
        let b = bw / 2.;
        if round {
            ellipse(&mut o, [b, b, w - b, h - b]);
        } else if style == b"U" {
            let _ = write!(o, "0 {b:.3} m {w:.3} {b:.3} l ");
        } else {
            let _ = write!(o, "{b:.3} {b:.3} {:.3} {:.3} re ", w - bw, h - bw);
        }
        o.push_str("S\n");
        if matches!(style, b"B" | b"I") && !round {
            // The light and the shadow of a box that stands out, or that is sunk.
            let (a, z) = (bw, 2. * bw);
            let lit = if style == b"B" { "1 g" } else { "0.5 g" };
            let _ = writeln!(o, "{lit} {a:.3} {a:.3} m {a:.3} {:.3} l {:.3} {:.3} l {:.3} {:.3} l {z:.3} {:.3} l {z:.3} {z:.3} l h f", h - a, w - a, h - a, w - z, h - z, h - z);
            let _ = writeln!(o, "0.75 g {:.3} {:.3} m {:.3} {a:.3} l {a:.3} {a:.3} l {z:.3} {z:.3} l {:.3} {z:.3} l {:.3} {:.3} l h f", w - a, h - a, w - a, w - z, w - z, h - z);
        }
    }
    let (font, size, ink) = default_appearance(da);
    let (mut used, mut all_seen) = (None, true);
    if let Show::Mark(on, _) = show {
        if *on {
            o += &ink;
            mark(&mut o, &ca, w, h);
        }
    } else {
        let all: String = match show {
            Show::Line(s) | Show::Lines(s) | Show::Comb(s, _) => s.to_string(),
            Show::List(rows, _) => rows.concat(),
            Show::Mark(..) => String::new(),
        };
        // Measured some times over, to see how it fits.
        if !f.spend(all.len().saturating_mul(64)) {
            return None;
        }
        let writes = |l: &Rc<Loaded>| all.chars().all(|c| c == '\n' || l.font.code_of(c).is_some());
        let given = fonts.given(f, &font);
        let look = given.as_ref().map_or_else(|| face(&font), |l| Face { serif: l.font.style.serif, fixed: l.font.style.fixed, bold: l.font.style.bold, italic: l.font.style.italic });
        let pen = match given.filter(|l| writes(l)).or_else(|| Some(fonts.own(f, look)).filter(|l| writes(l))) {
            Some(l) => {
                used = Some(l.obj.clone());
                Pen::Codes(l)
            }
            None => Pen::Shapes(shapes, look),
        };
        let fits = |size: f64, line: f64, room: f64| size >= SMALL && size * 0.9 <= h && line * size <= room + 0.01;
        all_seen = matches!(pen, Pen::Codes(_));
        let edge = if matches!(style, b"B" | b"I") { 2. * bw } else { bw };
        let pad = (2. * edge).max(2.).min(w / 4.);
        let (tw, top) = ((w - 2. * pad).max(1.), h - (2. * edge).max(1.).min(h / 4.));
        let place = |line: f64| match q {
            1 => pad + (tw - line) / 2.,
            2 => pad + tw - line,
            _ => pad,
        };
        o.push_str("/Tx BMC\nq\n");
        let _ = writeln!(o, "{edge:.3} {edge:.3} {:.3} {:.3} re W n", (w - 2. * edge).max(0.), (h - 2. * edge).max(0.));
        o += &ink;
        match show {
            Show::Line(s) => {
                let line = pen.width(s)?;
                let size = if size > 0. { size } else { (h * 0.67).min(tw / line.max(1e-3)).max(SMALL) };
                all_seen &= fits(size, line, tw);
                pen.draw(&mut o, s, size, place(line * size), (h - 0.7 * size) / 2.)?;
            }
            Show::Comb(s, cells) => {
                let cell = w / *cells as f64;
                let size = if size > 0. { size } else { (h * 0.67).min(cell).max(SMALL) };
                let n = s.chars().count();
                all_seen &= n <= *cells;
                let first = match q {
                    1 => cells.saturating_sub(n) / 2,
                    2 => cells.saturating_sub(n),
                    _ => 0,
                };
                for (k, c) in s.chars().take(*cells).enumerate() {
                    let c = c.to_string();
                    let line = pen.width(&c)?;
                    all_seen &= fits(size, line, cell);
                    let x = (first + k) as f64 * cell + (cell - line * size) / 2.;
                    pen.draw(&mut o, &c, size, x, (h - 0.7 * size) / 2.)?;
                }
            }
            Show::Lines(s) => {
                let sizes: Vec<f64> = if size > 0. { vec![size] } else { (SMALL as u32..=12).rev().map(f64::from).collect() };
                let mut made = (vec![], 12.);
                for size in sizes {
                    made = (pen.wrap(s, tw / size)?, size);
                    if made.0.len() as f64 * size * LEADING <= top {
                        break;
                    }
                }
                let (lines, size) = made;
                all_seen &= lines.len() as f64 * size * LEADING <= top;
                for (k, l) in lines.iter().enumerate() {
                    let y = top - size * (0.95 + k as f64 * LEADING);
                    if y < -size {
                        break;
                    }
                    let line = pen.width(l.trim_end_matches(' '))?;
                    all_seen &= fits(size, line, tw);
                    pen.draw(&mut o, l, size, place(line * size), y)?;
                }
            }
            Show::List(rows, chosen) => {
                let size = if size > 0. { size } else { 12. };
                let row = size * LEADING;
                let fit = ((top - edge) / row).max(1.) as usize;
                // From the first one, unless what is chosen would not be seen.
                all_seen &= rows.len() <= fit;
                let first = chosen.iter().min().map_or(0, |c| (c + 1).saturating_sub(fit));
                for (k, s) in rows.iter().enumerate().skip(first).take(fit + 1) {
                    let y = top - row * (k - first + 1) as f64;
                    if chosen.contains(&k) {
                        let _ = writeln!(o, "0.6 0.757 0.855 rg {edge:.3} {y:.3} {:.3} {row:.3} re f", w - 2. * edge);
                        o += &ink;
                    }
                    all_seen &= fits(size, pen.width(s)?, tw);
                    pen.draw(&mut o, s, size, pad, y + size * 0.25)?;
                }
            }
            Show::Mark(..) => {}
        }
        o.push_str("Q\nEMC\n");
    }
    let reals = |v: &[f64]| Obj::Array(v.iter().map(|x| Obj::Real((x * 1000.).round() / 1000.)).collect());
    let mut d = Dict::default();
    d.insert(b"Type", Obj::Name(b"XObject".to_vec()));
    d.insert(b"Subtype", Obj::Name(b"Form".to_vec()));
    d.insert(b"BBox", reals(&[0., 0., w, h]));
    if let Some(m) = matrix {
        d.insert(b"Matrix", reals(&m));
    }
    let mut res = Dict::default();
    if let Some(font) = used {
        let mut fs = Dict::default();
        fs.insert(b"F0", font);
        res.insert(b"Font", Obj::Dict(fs));
    }
    d.insert(b"Resources", Obj::Dict(res));
    d.insert(b"Length", Obj::Int(o.len() as i64));
    Some((Stream { dict: d, raw: o.into_bytes() }, all_seen))
}

/// A text to show: without what cannot be drawn.
pub fn clean(s: &str) -> String {
    s.replace("\r\n", "\n").chars().map(|c| if c == '\r' { '\n' } else if c == '\t' { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).collect()
}

/// Whether an appearance draws nothing at all: only the marks of where a text goes.
pub fn blank(f: &File, o: &Obj) -> bool {
    let o = f.resolve(o);
    // Longer than that, compressed or not, it has something.
    let Some(s) = o.as_stream().filter(|s| s.raw.len() <= 64) else { return false };
    f.decode(s).is_some_and(|(b, _)| b.len() <= 256 && b.split(u8::is_ascii_whitespace).all(|w| matches!(w, b"" | b"/Tx" | b"BMC" | b"EMC" | b"q" | b"Q")))
}

/// The options of a list, as they are seen, and which of them are chosen: one or several. `None`
/// if it has none, or if its value is not one of them.
fn rows(f: &File, opt: Option<&Obj>, v: Option<&Obj>) -> Result<Option<(Vec<String>, Vec<usize>)>, ()> {
    const MOST: usize = 2000;
    let opt = opt.and_then(|o| o.as_array()).unwrap_or_default();
    let opt = &opt[..opt.len().min(MOST)];
    if opt.is_empty() {
        return Ok(None);
    }
    let given: Vec<Res> = match v {
        Some(Obj::Array(a)) => a.iter().take(MOST).map(|x| f.resolve(x)).collect(),
        Some(v) => vec![f.resolve(v)],
        None => vec![],
    };
    let given: Vec<&[u8]> = given.iter().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).collect();
    if !f.spend(opt.len().saturating_mul(given.len() + 8).saturating_add(given.iter().map(|g| g.len().min(4000)).sum())) {
        return Err(());
    }
    // Each program may write the same text in its own way.
    let given: Vec<String> = given.iter().map(|g| text(g, 1000)).collect();
    let (mut rows, mut chosen) = (vec![], vec![]);
    for (k, o) in opt.iter().enumerate() {
        let o = f.resolve(o);
        let (value, seen) = match o.as_array() {
            Some([a, b, ..]) => (f.resolve(a), f.resolve(b)),
            _ => (f.resolve(&o), f.resolve(&o)),
        };
        let (value, seen) = (value.as_str().unwrap_or_default(), seen.as_str().unwrap_or_default());
        if !f.spend(value.len().min(4000) + seen.len().min(4000)) {
            return Err(());
        }
        let seen = text(seen, 1000);
        if given.contains(&text(value, 1000)) || given.contains(&seen) {
            chosen.push(k);
        }
        rows.push(clean(&seen).replace('\n', " "));
    }
    if chosen.is_empty() && !given.is_empty() {
        return Ok(None);
    }
    Ok(Some((rows, chosen)))
}

/// The appearance of a field that has a text and does not say how it is drawn, for whoever only
/// looks: only its box if it has none, and an error if there is no way to draw it. `d`: the widget; what it does not say is looked for in the fields above it.
pub fn missing(f: &File, d: &Dict, r: [f64; 4], fonts: &mut Fonts) -> Result<Option<Stream>, ()> {
    /// Longest text drawn, and most fields above.
    const MOST: usize = 20_000;
    const ABOVE: usize = 16;
    let mut above: Vec<Rc<Obj>> = vec![];
    while above.len() < ABOVE {
        let last = above.last().map_or(Some(d), |o| o.as_dict());
        let Some(Obj::Ref(n, _)) = last.and_then(|d| d.get(b"Parent")) else { break };
        let Some(o) = f.get(*n) else { break };
        above.push(o);
    }
    let look = |k: &[u8]| get(f, d, k).or_else(|| above.iter().find_map(|o| get(f, o.as_dict()?, k)));
    let whole = |k: &[u8]| look(k).and_then(|x| x.as_i64()).unwrap_or(0);
    let flags = whole(b"Ff");
    let v = look(b"V");
    if flags & (1 << 17) == 0 && look(b"FT").is_some_and(|x| x.as_name() == Some(b"Ch")) {
        if let Some((rows, chosen)) = rows(f, look(b"Opt").as_deref(), v.as_deref())? {
            let da = look(b"DA").and_then(|x| x.as_str().map(|s| s[..s.len().min(MAX_DA + 1)].to_vec()));
            let da = da.unwrap_or_else(|| fonts.da(f));
            return make(f, d, r, &da, whole(b"Q"), fonts, &Show::List(&rows, &chosen), &|_, _| None).map(Some).ok_or(());
        }
    }
    let Some(v) = v.as_ref().and_then(|v| v.as_str()).filter(|v| !v.is_empty()) else {
        // One to fill in or to sign: its box, if it says that it has one and not that nothing is drawn.
        let mk = get(f, d, b"MK");
        let boxed = mk.as_ref().and_then(|m| m.as_dict()).is_some_and(|m| [&b"BC"[..], b"BG"].iter().any(|k| get(f, m, k).is_some_and(|c| c.as_array().is_some_and(|c| !c.is_empty()))));
        let kind = look(b"FT").is_some_and(|x| matches!(x.as_name(), Some(b"Sig" | b"Tx" | b"Ch")));
        if v.is_some_and(|v| v.as_dict().is_some()) || !boxed || !kind || d.get(b"AP").is_some() {
            return Ok(None);
        }
        return make(f, d, r, b"", 0, fonts, &Show::Line(""), &|_, _| None).map(Some).ok_or(());
    };
    if !f.spend(v.len().min(4 * MOST)) {
        return Err(());
    }
    let mut s = clean(&text(v, MOST));
    let most = usize::try_from(whole(b"MaxLen")).unwrap_or(0);
    let ft = look(b"FT");
    let show = match ft.as_ref().and_then(|x| x.as_name()).unwrap_or_default() {
        b"Tx" if flags & (1 << 13) != 0 => {
            s = "*".repeat(s.chars().count());
            Show::Line(&s)
        }
        b"Tx" if flags & (1 << 12) != 0 => Show::Lines(&s),
        b"Tx" if flags & (1 << 24) != 0 && (1..=1000).contains(&most) => Show::Comb(&s, most),
        b"Tx" => Show::Line(&s),
        b"Ch" => {
            // What is seen of an option may not be its value.
            if let Some(o) = look(b"Opt") {
                let a = o.as_array().unwrap_or_default();
                let n = a.len().min(2000);
                if !f.spend(n * 8) {
                    return Err(());
                }
                let seen = a[..n].iter().map(|x| f.resolve(x)).find_map(|p| {
                    let p = p.as_array()?;
                    if f.resolve(p.first()?).as_str()? != v {
                        return None;
                    }
                    f.resolve(p.get(1)?).as_str().map(|s| clean(&text(s, 1000)))
                });
                s = seen.unwrap_or(s);
            }
            Show::Line(&s)
        }
        _ => return Ok(None),
    };
    let da = look(b"DA").and_then(|x| x.as_str().map(|s| s[..s.len().min(MAX_DA + 1)].to_vec()));
    let da = da.unwrap_or_else(|| fonts.da(f));
    make(f, d, r, &da, whole(b"Q"), fonts, &show, &|_, _| None).map(Some).ok_or(())
}

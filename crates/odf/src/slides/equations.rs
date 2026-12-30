//! Equations between ODF and PowerPoint. In ODF one is a whole object (a formula of LibreOffice, with its
//! MathML and what was typed for it) that goes on its own on the page; in PowerPoint it goes among the letters.
//!
//! A shape with nothing but an equation is such an object. LibreOffice has no place for one among the words of a
//! slide: there it goes as the text it says, with the equation behind for this program.
use super::dom::{xml_escape, El, Xml};
use super::model::*;
use super::Zip;
use equations::{mathml, omml, syntax, Equation};
use ooxml::math_run::{SPACE_A14, SPACE_MC};
use ooxml::xml::Node;
use render::Fonts;
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

/// What a formula of LibreOffice says and is not in the equation (`extras`): `size;width;height;settings;typed`.
pub(crate) const KEY: &str = "formula";
/// Longest one kept.
pub(crate) const MAX: usize = 8_000;
/// Biggest `content.xml` of a formula, and all those of a file, each time one is used.
const MAX_FORMULA: usize = 1 << 20;
const MAX_ALL: usize = 16 << 20;
/// Most pictures made for the programs that do not know the equations. The rest say them.
pub(crate) const MAX_PICTURES: usize = 1000;
/// Pixels of all of them: a thousand formulas of the size of a text, or a few as big as the slide.
pub(crate) const MAX_PIXELS: usize = 64 << 20;
/// Size of the letters of a formula that does not say it, and of the text of a slide.
const ODF_SIZE: f32 = 12.;
const PPTX_SIZE: f32 = 18.;
/// The settings of a formula that are of the program, and not of how it looks.
const OF_PROGRAM: [&str; 8] = ["WindowState", "PrinterName", "PrinterSetup", "SaveThumbnail", "LoadReadonly", "SaveLinkUpdateMode", "BaseFontHeight", "Preamble"];
/// Pixels per point of a picture, its longest side, and what is left around, in points.
const DETAIL: f32 = 3.;
const MAX_SIDE: f32 = 2000.;
const AROUND: f32 = 1.;
pub(crate) const POINT: f64 = 12_700.;

pub(crate) fn said(e: &Equation) -> String {
    e.said()
}
/// How big it is drawn: its width, and what goes over and under the base.
pub(crate) fn natural(e: &Equation, size: f32, f: &mut Fonts) -> (Emu, Emu) {
    let d = equations::layout(e, size, 0, f);
    let emu = |v: f32| (v as f64 * POINT).round().clamp(1., 1e11) as Emu;
    (emu(d.width), emu(d.height + d.depth))
}

// ---------- From ODF ----------

/// A formula of a file.
pub(crate) struct Formula {
    pub equation: Equation,
    /// Of its letters, and how big it is with it.
    size: f32,
    pub natural: (Emu, Emu),
    pub color: u32,
    settings: String,
    typed: Option<String>,
    bytes: usize,
}
/// Those of a file, as they are found.
#[derive(Default)]
pub(crate) struct Formulas {
    seen: HashMap<String, Option<Rc<Formula>>>,
    taken: usize,
    fonts: Fonts,
}
fn local(e: &El) -> &str {
    e.n.rsplit(':').next().unwrap_or("")
}
/// The settings that say how it looks, and the size of its letters.
fn settings(b: &[u8]) -> (String, Option<f32>) {
    let (mut o, mut size) = (String::new(), None);
    let Ok(n) = Node::read(b) else { return (o, size) };
    n.walk(&mut |i| {
        let (Some(k), Some(t)) = (i.attr("name").filter(|_| i.is("config-item")), i.attr("type")) else { return };
        if k == "BaseFontHeight" {
            size = i.text.trim().parse::<f32>().ok().filter(|v| (1. ..=400.).contains(v));
        }
        if !OF_PROGRAM.contains(&k) && !k.starts_with("ViewArea") && [k, t, &i.text].iter().all(|s| s.len() < 200 && !s.contains([';', '~', '|']) && !s.contains(char::is_control)) {
            let _ = write!(o, "{k}~{t}~{}|", i.text);
        }
    });
    (o, size)
}
/// What was typed without the colour of all of it, and that colour.
fn uncoloured(s: &str) -> (&str, Option<u32>) {
    let t = s.trim();
    let whole = |r: &'_ str| -> Option<usize> {
        // The first brace ends where the text does.
        let r = r.trim_start();
        let mut depth = 0usize;
        let mut quoted = false;
        let mut before = ' ';
        for (i, c) in r.char_indices() {
            match c {
                '"' => quoted = !quoted,
                '{' if !quoted && before != '\\' => depth += 1,
                '}' if !quoted && before != '\\' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return (i + 1 == r.len()).then_some(r.len());
                    }
                }
                _ if depth == 0 => return None,
                _ => {}
            }
            before = c;
        }
        None
    };
    let read = || {
        let r = t.strip_prefix("color")?.strip_prefix(' ')?.trim_start();
        let (name, rest) = r.split_once(|c: char| c.is_whitespace() || c == '{').map(|(n, _)| (n, &r[n.len()..]))?;
        let (color, rest) = match name {
            "rgb" => {
                let mut v = rest.trim_start();
                let mut c = 0;
                for _ in 0..3 {
                    let n = v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len());
                    c = c << 8 | v[..n].parse::<u8>().ok()? as u32;
                    v = v[n..].trim_start();
                }
                (c, v)
            }
            "hex" => {
                let v = rest.trim_start();
                (u32::from_str_radix(v.get(..6)?, 16).ok()?, &v[6..])
            }
            n => (NAMES.iter().find(|x| x.0 == n)?.1, rest),
        };
        let n = whole(rest)?;
        let r = rest.trim_start();
        Some((r[1..n - 1].trim(), Some(color)))
    };
    read().unwrap_or((t, None))
}
/// Those of LibreOffice Math.
const NAMES: [(&str, u32); 16] = [
    ("black", 0), ("white", 0xFFFFFF), ("red", 0xFF0000), ("green", 0x008000), ("blue", 0x0000FF), ("cyan", 0x00FFFF), ("magenta", 0xFF00FF), ("yellow", 0xFFFF00),
    ("gray", 0x808080), ("lime", 0x00FF00), ("maroon", 0x800000), ("navy", 0x000080), ("olive", 0x808000), ("purple", 0x800080), ("silver", 0xC0C0C0), ("teal", 0x008080),
];

impl Formulas {
    /// The formula of a `draw:frame`, if it holds one.
    pub fn of_frame(&mut self, e: &El, z: &mut Zip) -> Option<Rc<Formula>> {
        let o = e.child("draw:object")?;
        let f = if let Some(m) = o.elems().find(|e| local(e) == "math") {
            let mut s = String::new();
            super::charts::xml(m, &mut s);
            Rc::new(self.read_bytes(s.as_bytes(), None)?)
        } else {
            let h = o.attr("xlink:href")?.trim().trim_start_matches("./").trim_end_matches('/');
            if h.is_empty() || h.starts_with('/') || h.contains("://") || h.split('/').any(|p| p == "..") {
                return None;
            }
            match self.seen.get(h) {
                Some(f) => f.clone()?,
                None => {
                    let path = format!("{h}/content.xml");
                    // A chart that could not be read is not a formula, and it may be a big one.
                    let b = if z.exists(&path) && !z.start(&path, 64 << 10).is_some_and(|b| crate::chart::begins(&b)) { z.read(&path) } else { None };
                    let f = b.and_then(|b| self.read_bytes(&b, z.read(&format!("{h}/settings.xml")))).map(Rc::new);
                    self.seen.insert(h.into(), f.clone());
                    f?
                }
            }
        };
        self.taken += f.bytes;
        (self.taken <= MAX_ALL).then_some(f)
    }
    fn read_bytes(&mut self, b: &[u8], own: Option<Vec<u8>>) -> Option<Formula> {
        if b.len() > MAX_FORMULA {
            return None;
        }
        Some(Formula { bytes: b.len(), ..self.read(&Node::read(b).ok().filter(|n| n.is("math"))?, own) })
    }
    /// From its `math`, and the `settings.xml` beside it.
    pub fn read(&mut self, m: &Node, own: Option<Vec<u8>>) -> Formula {
        let mut equation = mathml::read(m);
        // It is on its own.
        equation.block = true;
        let (settings, size) = own.filter(|b| b.len() <= MAX_FORMULA).map(|b| settings(&b)).unwrap_or_default();
        let size = size.unwrap_or(ODF_SIZE);
        let typed = mathml::typed(m);
        let color = typed.as_deref().and_then(|t| uncoloured(t).1).unwrap_or(0);
        Formula { natural: natural(&equation, size, &mut self.fonts), equation, size, color, settings, typed, bytes: 0 }
    }
}
impl Formula {
    /// The size of its letters in a frame of that size: LibreOffice stretches it to it. Its letters are not those
    /// of here, and the space it leaves between them is less: a little is not said.
    pub fn fitted(&self, (w, h): (Emu, Emu)) -> f32 {
        let k = (w as f64 / self.natural.0 as f64 * 1.6).min(h as f64 / self.natural.1 as f64) as f32;
        if (0.75..=1.33).contains(&k) { self.size } else { ((self.size * k * 2.).round() / 2.).clamp(1., 400.) }
    }
    /// What has no place in its equation, to write it again as it was (see `KEY`).
    pub fn kept(&self, size: f32, (w, h): (Emu, Emu)) -> Option<String> {
        let t = self.typed.as_deref().filter(|t| !t.contains("%%"))?.replace(|c: char| c.is_control(), " ");
        Some(format!("{size};{w};{h};{};{t}", self.settings)).filter(|v| v.len() <= MAX)
    }
}
/// Makes the frame a box with the formula and nothing else, in the same place.
pub(super) fn into_shape(f: &mut Shape, r: &Formula) {
    let (w, h) = r.natural;
    // One that was never laid out says no size.
    if f.bbox.w < 36_000 || f.bbox.h < 36_000 {
        (f.bbox.w, f.bbox.h) = (w, h);
    }
    let size = r.fitted((f.bbox.w, f.bbox.h));
    f.extras.extend(r.kept(size, (f.bbox.w, f.bbox.h)).map(|v| (KEY.to_string(), v)));
    let c = Char { size: Some(size), color: Some(Color::from_rgb(r.color)), ..Default::default() };
    let zero = Some(Space::Pt(0.));
    let p = Paragraph { align: Some(Align::Center), bullet: Some(Bullet::Nothing), margin_left: Some(0), indent: Some(0), before: zero, after: zero, runs: vec![Run::Equation(Box::new(r.equation.clone()), c.clone())], end: c, ..Default::default() };
    f.text = Some(Box::new(Body { paragraphs: vec![p], anchor: Some(TextAnchor::Medium), margins: Some([0; 4]), wrap: Some(false), ..Default::default() }));
    f.kind = Kind::Geom { prst: "rect".into(), aj: vec![] };
    f.fill = f.fill.take().or(Some(Fill::Nothing));
    f.line = f.line.take().filter(|l| l.color.is_some());
    f.placeholder = None;
}
/// The equation behind a `text:span` that says the same as when it was written.
pub(super) fn of_span(s: &El) -> Option<Equation> {
    behind_of(s.attr("ro:math")?, &s.text())
}
/// The one that a `ro:math` says, if the letters it is behind of are still its own.
pub(crate) fn behind_of(x: &str, text: &str) -> Option<Equation> {
    if x.len() > MAX_FORMULA {
        return None;
    }
    let n = Node::read(x.as_bytes()).ok()?;
    let e = match n.child("oMath") {
        Some(m) => Equation { block: true, ..omml::read(m) },
        None if n.is("oMath") => omml::read(&n),
        None => return None,
    };
    let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    (bare(&said(&e)) == bare(text)).then_some(e)
}

// ---------- To ODF ----------

/// The `ro:math` of a `text:span`.
pub(crate) fn behind(e: &Equation) -> String {
    let m = omml::write_with(&e.root, &|_| String::new());
    let (a, b) = if e.block { ("<m:oMathPara", "</m:oMathPara>") } else { ("<m:oMath", "") };
    let inside = if e.block { format!("><m:oMath>{m}</m:oMath>") } else { format!(">{m}</m:oMath>") };
    format!(" ro:math=\"{}\"", xml_escape(&format!("{a} xmlns:m=\"{}\"{inside}{b}", omml::SPACE_M)))
}
/// An equation that is all there is in a shape.
struct Alone<'a> {
    e: &'a Equation,
    c: &'a Char,
    p: &'a Paragraph,
    t: &'a Body,
}
fn alone(f: &Shape) -> Option<Alone<'_>> {
    let box_only = matches!(&f.kind, Kind::Geom { prst, .. } if prst == "rect") && f.fill.as_ref().is_none_or(|r| *r == Fill::Nothing) && f.line.as_ref().is_none_or(|l| l.color.is_none());
    let t = f.text.as_deref().filter(|t| box_only && t.warp.is_none() && !t.vertical && t.turn == 0. && !(t.upright && f.bbox.rot != 0.))?;
    let [p] = t.paragraphs.as_slice() else { return None };
    let mut runs = p.runs.iter().filter(|r| !matches!(r, Run::Text(s, _) if s.trim().is_empty()));
    match (runs.next(), runs.next()) {
        (Some(Run::Equation(e, c)), None) if c.link.is_none() && !e.root.is_empty() => Some(Alone { e, c, p, t }),
        _ => None,
    }
}
impl Alone<'_> {
    /// Where something of that size goes in the shape.
    fn place(&self, b: &Rect, (w, h): (Emu, Emu)) -> Rect {
        let [l, t, r, d] = self.t.margins.unwrap_or([91_440, 45_720, 91_440, 45_720]);
        let l = l.saturating_add(self.p.margin_left.unwrap_or(0));
        let (free, high) = (b.w.saturating_sub(l).saturating_sub(r).saturating_sub(w), b.h.saturating_sub(t).saturating_sub(d).saturating_sub(h));
        let x = l.saturating_add(match self.p.align {
            _ if self.t.centered => free / 2,
            Some(Align::Center) => free / 2,
            Some(Align::Right) => free,
            _ => 0,
        });
        let y = t.saturating_add(match self.t.anchor {
            Some(TextAnchor::Medium) => high / 2,
            Some(TextAnchor::Bottom) => high,
            _ => 0,
        });
        // Its middle, turned around that of the shape.
        let (dx, dy) = (x as f64 + w as f64 / 2. - b.w as f64 / 2., y as f64 + h as f64 / 2. - b.h as f64 / 2.);
        let (sn, co) = b.rot.to_radians().sin_cos();
        let (cx, cy) = (b.x as f64 + b.w as f64 / 2. + dx * co - dy * sn, b.y as f64 + b.h as f64 / 2. + dx * sn + dy * co);
        let at = |v: f64| v.round().clamp(-1e12, 1e12) as Emu;
        Rect { x: at(cx - w as f64 / 2.), y: at(cy - h as f64 / 2.), w, h, rot: b.rot, fh: false, fv: false }
    }
    fn size(&self) -> f32 {
        self.c.size.unwrap_or(PPTX_SIZE).clamp(1., 400.)
    }
    fn color(&self) -> u32 {
        self.c.color.as_ref().map_or(0, |c| c.rgb & 0xFF_FFFF)
    }
}

/// What an object has not of the shape that had only an equation: where it was, how its text went in it and its
/// bullet. It goes beside the object (`ro:alone`), with where that one was put.
pub(super) const ALONE: &str = "alone";
const MAX_FONT: usize = 200;
fn has_bullet(p: &Paragraph) -> bool {
    p.bullet.as_ref().is_some_and(|b| *b != Bullet::Nothing)
}
fn alone_said(a: &Alone, b: &Rect, at: &Rect) -> String {
    let maybe = |v: Option<String>| v.unwrap_or_else(|| "-".into());
    let space = |s: Option<Space>| maybe(s.and_then(|s| match s {
        Space::Pct(v) => Some(format!("p{v}")),
        Space::Pt(v) => Some(format!("t{v}")),
        _ => None,
    }));
    let size = |s: Option<BulletSize>| maybe(s.map(|s| match s {
        BulletSize::Part(v) => format!("p{v}"),
        BulletSize::Points(v) => format!("t{v}"),
    }));
    let color = |c: Option<Color>| maybe(c.map(|c| c.rgb.to_string()));
    let [l, t, r, d] = a.t.margins.unwrap_or([91_440, 45_720, 91_440, 45_720]);
    let anchor = match a.t.anchor { Some(TextAnchor::Medium) => "m", Some(TextAnchor::Bottom) => "b", _ => "t" };
    let align = match a.p.align { Some(Align::Left) => "l", Some(Align::Center) => "c", Some(Align::Right) => "r", Some(Align::Just) => "j", None => "-" };
    let bullet = match &a.p.bullet {
        None => "-".into(),
        Some(Bullet::Nothing) => "n".into(),
        Some(Bullet::CharProps { c, font, color: k, size: s }) => format!("c {c} {} {} {}", size(*s), color(*k), font.as_deref().unwrap_or("")),
        // The picture is not in the file.
        Some(Bullet::Image { .. }) => "c \u{2022} - - ".into(),
        Some(Bullet::Num { kind, start, color: k, size: s }) => format!("a {kind} {start} {} {}", size(*s), color(*k)),
    };
    let wrap = maybe(a.t.wrap.map(|w| (w as u8).to_string()));
    let p = a.p;
    let [left, indent] = [p.margin_left, p.indent].map(|v| maybe(v.map(|v| v.to_string())));
    format!(
        "{} {} {} {} {} {} {} {} {l} {t} {r} {d} {anchor} {wrap} {} {align} {} {left} {indent} {} {} {};{bullet}",
        b.x, b.y, b.w, b.h, at.x, at.y, at.w, at.h, a.t.centered as u8, p.level, space(p.before), space(p.after), space(p.line_spacing)
    )
}
/// Puts it back in a shape made by [`into_shape`], if the object has the size it was given.
pub(super) fn alone_again(f: &mut Shape, said: &str) -> Option<()> {
    let (v, bullet) = said.split_once(';')?;
    let v: Vec<&str> = v.split(' ').collect();
    let [bx, by, bw, bh, x, y, w, h, l, t, r, d, anchor, wrap, centered, align, level, left, indent, before, after, line] = v[..] else { return None };
    let emu = |s: &str| s.parse::<Emu>().ok().filter(|v| v.abs() <= 1_000_000_000_000);
    let (at, was) = ([emu(x)?, emu(y)?, emu(w)?, emu(h)?], [emu(bx)?, emu(by)?, emu(bw)?, emu(bh)?]);
    // A length in centimetres is not so exact.
    if was[2] < 0 || was[3] < 0 || (f.bbox.w - at[2]).abs() > 1000 || (f.bbox.h - at[3]).abs() > 1000 {
        return None;
    }
    let measure = |s: &str| -> Option<(u8, f32)> { Some((*s.as_bytes().first()?, s.get(1..)?.parse::<f32>().ok().filter(|v| (0. ..=4000.).contains(v))?)) };
    let space = |s: &str| measure(s).and_then(|(k, v)| match k { b'p' => Some(Space::Pct(v)), b't' => Some(Space::Pt(v)), _ => None });
    let size = |s: &str| measure(s).and_then(|(k, v)| match k { b'p' => Some(BulletSize::Part(v)), b't' => Some(BulletSize::Points(v)), _ => None });
    let color = |s: &str| s.parse::<u32>().ok().map(Color::from_rgb);
    let b: Vec<&str> = bullet.splitn(5, ' ').collect();
    let bullet = match b[..] {
        ["n"] => Some(Bullet::Nothing),
        ["c", c, s, k, font] => {
            let c = c.chars().next().filter(|c| !c.is_control())?;
            let font = Some(font).filter(|f| !f.is_empty() && f.len() <= MAX_FONT && !f.contains(char::is_control)).map(String::from);
            Some(Bullet::CharProps { c: c.into(), font, color: color(k), size: size(s) })
        }
        ["a", kind, start, s, k] if !kind.is_empty() && kind.len() <= 40 && kind.bytes().all(|b| b.is_ascii_alphanumeric()) => Some(Bullet::Num { kind: kind.into(), start: start.parse().ok().filter(|n| (1..=32_767).contains(n))?, color: color(k), size: size(s) }),
        _ => None,
    };
    let margins = [emu(l)?, emu(t)?, emu(r)?, emu(d)?];
    let body = f.text.as_deref_mut()?;
    let p = body.paragraphs.first_mut()?;
    p.align = match align { "l" => Some(Align::Left), "c" => Some(Align::Center), "r" => Some(Align::Right), "j" => Some(Align::Just), _ => None };
    (p.level, p.bullet) = (level.parse::<u8>().ok()?.min(8), bullet);
    (p.margin_left, p.indent) = (emu(left), emu(indent));
    (p.before, p.after, p.line_spacing) = (space(before), space(after), space(line));
    body.anchor = Some(match anchor { "m" => TextAnchor::Medium, "b" => TextAnchor::Bottom, _ => TextAnchor::Top });
    (body.margins, body.centered) = (Some(margins), centered == "1");
    body.wrap = match wrap { "0" => Some(false), "1" => Some(true), _ => None };
    // It goes with the object if somebody moved it, but not for what a length in centimetres rounds.
    let moved = |now: Emu, at: Emu| if (now - at).abs() > 1000 { now - at } else { 0 };
    let (dx, dy) = (moved(f.bbox.x, at[0]), moved(f.bbox.y, at[1]));
    (f.bbox.x, f.bbox.y, f.bbox.w, f.bbox.h) = (was[0] + dx, was[1] + dy, was[2], was[3]);
    Some(())
}

/// The parts of an object: `content.xml` and `settings.xml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub content: String,
    pub settings: String,
}
/// The folder of the object with that number.
pub(crate) fn folder(i: usize) -> String {
    format!("Formula {}", i + 1)
}
pub(crate) fn object(i: usize) -> String {
    format!("<draw:object xlink:href=\"./{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>", folder(i))
}
pub(crate) fn manifest(i: usize) -> String {
    let d = folder(i);
    format!("<manifest:file-entry manifest:full-path=\"{d}/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.formula\"/><manifest:file-entry manifest:full-path=\"{d}/content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"{d}/settings.xml\" manifest:media-type=\"text/xml\"/>")
}
/// The shapes that are only an equation become the objects of ODF, each in its place on the page.
pub(super) fn to_objects(p: &mut Pres) {
    let mut fonts = Fonts::default();
    let mut made = std::mem::take(&mut p.formulas);
    let mut bullets = false;
    for l in &mut p.slides {
        // An effect on a paragraph needs a paragraph.
        let built: std::collections::HashSet<u32> = super::animations::paragraph_targets(&l.animations).into_iter().map(|t| t.0).collect();
        let master = p.masters.get(l.master.min(p.masters.len().saturating_sub(1)));
        each(&mut l.shapes, &mut |f| {
            if f.id.is_none_or(|i| !built.contains(&i)) {
                bullets |= to_object(f, master, &mut made, &mut fonts);
            }
        });
        plain(&mut l.notes);
    }
    p.formulas = made;
    if bullets {
        p.warnings.insert("las viñetas de las ecuaciones que van solas se guardan, pero otros programas no las enseñan".into());
    }
}
fn each(v: &mut [Shape], g: &mut dyn FnMut(&mut Shape)) {
    for f in v {
        g(f);
        if let Kind::Group(v) = &mut f.kind {
            each(v, g);
        }
    }
}
/// The paragraphs with the equations as the text they say, where there is no place for them.
pub(super) fn plain(v: &mut [Paragraph]) {
    for r in v.iter_mut().flat_map(|p| &mut p.runs) {
        if let Run::Equation(e, c) = r {
            *r = Run::Text(said(e), std::mem::take(c));
        }
    }
}
/// What was kept of a formula, from `KEY`.
pub(crate) struct Was<'a> {
    pub size: f32,
    pub w: Emu,
    pub h: Emu,
    settings: &'a str,
    typed: &'a str,
}
pub(crate) fn was(v: &str) -> Option<Was<'_>> {
    let mut v = v.splitn(5, ';');
    let mut n = || v.next()?.parse::<f64>().ok();
    let (size, w, h) = (n()? as f32, n()? as Emu, n()? as Emu);
    Some(Was { size, w, h, settings: v.next()?, typed: v.next()? })
}
/// The object of an equation with letters of that size and that colour, and whether it is still the one that was.
pub(crate) fn part(e: &Equation, size: f32, color: u32, was: Option<&Was>) -> (Part, bool) {
    let typed = was.and_then(|w| Some(uncoloured(w.typed)).filter(|t| syntax::write(&syntax::read(t.0)) == syntax::write(&e.root)).map(|t| (w.typed, t)));
    let text = match typed {
        Some((all, t)) if t.1.unwrap_or(0) == color => all.to_string(),
        _ => {
            let t = typed.map_or_else(|| syntax::write(&e.root), |t| t.1 .0.to_string());
            if color == 0 { t } else { format!("color rgb {} {} {} {{{t}}}", color >> 16, color >> 8 & 0xFF, color & 0xFF) }
        }
    };
    (Part { content: mathml::write_typed(e, &text, (color != 0).then_some(color)), settings: settings_xml(size, was.map_or("", |w| w.settings)) }, typed.is_some())
}
/// Whether it had a bullet, which an object has not.
fn to_object(f: &mut Shape, master: Option<&Master>, made: &mut Vec<Part>, fonts: &mut Fonts) -> bool {
    if alone(f).is_none() {
        return false;
    }
    if let Some(m) = master.filter(|_| f.placeholder.is_some()) {
        expand(f, m);
    }
    let Some(a) = alone(f) else { return false };
    let (size, color) = (a.size(), a.color());
    // As it was, if it is the same.
    let was = super::extras::get(&f.extras, KEY).and_then(was);
    let (object, own) = part(a.e, size, color, was.as_ref());
    let same = own && was.is_some_and(|w| w.size == size && (w.w, w.h) == (f.bbox.w, f.bbox.h));
    let place = if same { f.bbox } else { a.place(&f.bbox, natural(a.e, size, fonts)) };
    let bullet = has_bullet(a.p);
    let said = (bullet || !same && a.t.anchor != Some(TextAnchor::Medium)).then(|| alone_said(&a, &f.bbox, &place));
    made.push(object);
    f.kind = Kind::Formula(made.len() - 1);
    f.bbox = place;
    f.extras.retain(|e| e.0 != KEY && e.0 != ALONE);
    f.extras.extend(said.map(|s| (ALONE.to_string(), s)));
    (f.text, f.placeholder) = (None, None);
    bullet
}
fn settings_xml(size: f32, own: &str) -> String {
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" office:version=\"1.3\"><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\">");
    let mut item = |k: &str, t: &str, v: &str| _ = write!(o, "<config:config-item config:name=\"{}\" config:type=\"{}\">{}</config:config-item>", xml_escape(k), xml_escape(t), xml_escape(v));
    // It has no halves.
    item("BaseFontHeight", "short", &format!("{}", size.round().max(1.)));
    for i in own.split('|') {
        if let [k, t, v] = i.split('~').collect::<Vec<_>>()[..] {
            item(k, t, v);
        }
    }
    o + "</config:config-item-set></office:settings></office:document-settings>"
}

// ---------- To PowerPoint ----------

/// The pictures of the equations of a document, by what they are of: which of the media, and how big.
pub type Pictures = HashMap<(u64, u32, u32), (usize, (Emu, Emu))>;

/// For what has none.
pub(super) fn none() -> &'static Pictures {
    static NONE: std::sync::OnceLock<Pictures> = std::sync::OnceLock::new();
    NONE.get_or_init(HashMap::new)
}
fn key(a: &Alone) -> (u64, u32, u32) {
    (a.e.key(), a.size().to_bits(), a.color())
}
/// Makes the pictures of the equations that are on their own, for the programs that do not know them.
pub(super) fn draw(p: &mut Pres, z: &mut Zip) {
    let mut wanted = vec![];
    for f in super::write_odp::every(p) {
        if let Some(a) = alone(f).filter(|a| !p.equations.contains_key(&key(a))) {
            wanted.push((key(&a), a.e.clone()));
        }
        if wanted.len() >= MAX_PICTURES {
            break;
        }
    }
    p.slides.iter_mut().for_each(|l| plain(&mut l.notes));
    let (mut fonts, mut painter, mut left) = (Fonts::default(), render::Painter::default(), MAX_PIXELS);
    for (k, e) in wanted {
        if p.equations.contains_key(&k) {
            continue;
        }
        let Some((size, png)) = picture(&e, f32::from_bits(k.1), k.2, &mut fonts, &mut painter, &mut left) else { continue };
        let name = z.drawn(&format!("equation {k:x?}"), png);
        let m = p.middle(&name);
        p.equations.insert(k, (m, size));
    }
}
pub(crate) fn picture(e: &Equation, size: f32, color: u32, f: &mut Fonts, painter: &mut render::Painter, left: &mut usize) -> Option<((Emu, Emu), Vec<u8>)> {
    let d = equations::layout(e, size, color, f);
    let (w, h) = (d.width + 2. * AROUND, d.height + d.depth + 2. * AROUND);
    if !(w.is_finite() && h.is_finite()) || d.commands.is_empty() {
        return None;
    }
    let k = DETAIL.min(MAX_SIDE / w.max(h));
    let (pw, ph) = (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1));
    *left = left.checked_sub(pw * ph)?;
    let mut over = |behind: u32| {
        let mut px = vec![behind; pw * ph];
        painter.paint(&mut render::Canvas::new(&mut px, pw, ph), &d.commands, k, AROUND * k, (AROUND + d.height) * k);
        px
    };
    let (light, dark) = (over(0xFFFFFF), over(0));
    let png = render::image_write::fast_png(&render::clear::pixels(&light, &dark), pw as u32, ph as u32)?;
    Some((((w as f64 * POINT) as Emu, (h as f64 * POINT) as Emu), png))
}
/// The equation of an `a14:m` read, how its letters look, and how it is aligned if it is on its own.
pub(crate) fn from_pptx(r: &Node) -> Option<(Equation, Option<&Node>, Option<Align>)> {
    let m = ooxml::math_run::of_node(r)?;
    let e = omml::read_all(m);
    let jc = m.child("oMathPara").map(|o| match o.child("oMathParaPr").and_then(|p| p.child("jc")).and_then(|j| j.attr("val")) {
        Some("left") => Align::Left,
        Some("right") => Align::Right,
        _ => Align::Center,
    });
    Some((e, ooxml::math_run::letters(m), jc))
}
/// The `a14:m` of an equation, with the properties that `look` gives to its letters.
pub(crate) fn to_pptx(e: &Equation, align: Option<Align>, look: &dyn Fn(equations::Style) -> String) -> String {
    let m = omml::write_with(&e.root, look);
    let space = omml::SPACE_M;
    let inside = if e.block {
        let jc = match align {
            Some(Align::Right) => "right",
            Some(Align::Center) => "centerGroup",
            _ => "left",
        };
        format!("<m:oMathPara xmlns:m=\"{space}\"><m:oMathParaPr><m:jc m:val=\"{jc}\"/></m:oMathParaPr><m:oMath>{m}</m:oMath></m:oMathPara>")
    } else {
        format!("<m:oMath xmlns:m=\"{space}\">{m}</m:oMath>")
    };
    format!("<a14:m xmlns:a14=\"{SPACE_A14}\">{inside}</a14:m>")
}
/// Whether there is some in a shape itself, and not in those it has inside.
pub(super) fn has(f: &Shape) -> bool {
    let some = |t: &Body| t.paragraphs.iter().flat_map(|p| &p.runs).any(|r| matches!(r, Run::Equation(..)));
    f.text.as_deref().is_some_and(some) || matches!(&f.kind, Kind::Table(t) if t.rows.iter().flat_map(|r| &r.1).any(|c| some(&c.body)))
}
/// The picture of a shape that is only an equation, and where it goes.
pub(super) fn stand_in(f: &Shape, v: &Pictures) -> Option<(usize, Rect)> {
    let a = alone(f)?;
    let (m, size) = v.get(&key(&a))?;
    Some((*m, a.place(&f.bbox, *size)))
}
/// Writes the shape `s` as a pair: as it is, and what is seen where equations are not known: `instead`, or the
/// same with each of its equations (as they were written, and the text for each).
pub(super) fn pair(x: &mut Xml, s: &str, written: &[(String, String)], instead: Option<String>) {
    x.0 += &both(s, &instead.unwrap_or_else(|| with_letters(s, written)));
}
/// The same with the letters of each of its equations, in the order they are in.
pub(crate) fn with_letters(s: &str, written: &[(String, String)]) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    for (m, t) in written {
        let Some(i) = rest.find(m.as_str()) else { continue };
        o += &rest[..i];
        o += t;
        rest = &rest[i + m.len()..];
    }
    o + rest
}
/// What is seen where equations are known, and where they are not.
pub(crate) fn both(s: &str, instead: &str) -> String {
    format!( "<mc:AlternateContent xmlns:mc=\"{SPACE_MC}\"><mc:Choice xmlns:a14=\"{SPACE_A14}\" Requires=\"a14\">{s}</mc:Choice><mc:Fallback>{instead}</mc:Fallback></mc:AlternateContent>")
}

#[cfg(test)]
#[path = "equations_tests.rs"]
mod tests;

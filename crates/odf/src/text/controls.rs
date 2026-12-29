//! The controls of the forms of a text: buttons, boxes to tick, lists, fields. Word has none like them, so
//! each is a picture of how it is seen, with what it is beside (`ro:control`): from there it goes back to
//! the ODT. They cannot be filled in here.
use super::dom::{self, xml_escape, E, H};
use crate::sheets::controls::{written, MAX_ALL_KEPT, MAX_KEPT};
use crate::sheets::escaped;
use ooxml::light_sort::LightSort as _;
use ooxml::xml::Node;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

/// Said of a DOCX that has some.
pub const PICTURES: &str = "Los controles de formulario quedan en un DOCX como una imagen: en otros programas no se pueden rellenar.";
/// Said if some goes as its picture: LibreOffice has none in a header.
pub const AS_PICTURES: &str = "Algún control de formulario se guarda en ODT como una imagen, que no se puede rellenar.";
/// Said when some of a file is not seen, and saving it would lose it.
const LOST: &str = "Algún control de formulario no se ha podido leer, y no se conserva.";
const DEEDS: &str = "Lo que hacen los controles de formulario (macros, direcciones y sucesos) no se conserva.";

/// How the picture of a control starts: another one put in its place is only a picture.
const MARK: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" data-ro=\"control\"";
/// The most controls of a document, forms one inside another, and what is kept of a style.
const MAX: usize = 10_000;
const MAX_FORMS: usize = 8;
const MAX_STYLE: usize = 4_000;
const MAX_LOOK: usize = 3 * MAX_STYLE;
/// Attributes that are looked at in one.
const MAX_ATTRIBUTES: usize = 80;
/// Of a list or a text, what is drawn.
const MAX_LINES: usize = 200;
const MAX_LINE: usize = 500;

/// Whether that is the picture of a control.
pub fn is_picture(b: &[u8]) -> bool {
    b.starts_with(MARK.as_bytes())
}

/// Whether some went to an ODT as a picture.
pub fn left_as_pictures(media: &[(String, Vec<u8>)], odt: &[u8]) -> bool {
    if !media.iter().any(|m| is_picture(&m.1)) {
        return false;
    }
    let Ok(mut q) = ooxml::Package::from_bytes(odt.to_vec()) else { return false };
    let names: Vec<String> = q.names().filter(|n| n.to_ascii_lowercase().starts_with("pictures/") && n.ends_with(".svg")).map(String::from).collect();
    names.iter().any(|n| q.part(n).is_ok_and(|b| is_picture(&b)))
}

/// The controls of the forms of a file by the name that their drawings use.
#[derive(Default)]
pub struct Found {
    all: HashMap<String, (String, Node)>,
    seen: HashSet<String>,
    left: usize,
    /// What may still be given out, for many drawings may have the same one.
    room: usize,
    lost: bool,
    /// Something is done with them: a macro or an address.
    macros: bool,
    addresses: bool,
}
impl Found {
    pub fn read(forms: Option<&E>) -> Found {
        let mut f = Found { left: MAX_ALL_KEPT, room: 2 * MAX_ALL_KEPT, ..Default::default() };
        if let Some(forms) = forms {
            f.form(forms, &mut vec![], &mut 0);
        }
        f
    }
    fn form(&mut self, e: &E, within: &mut Vec<(usize, String)>, n: &mut usize) {
        for (place, c) in e.elems().enumerate() {
            if c.is("office:event-listeners") {
                self.macros = true;
            }
            let Some(name) = c.n.strip_prefix("form:").filter(|n| !matches!(*n, "properties" | "hidden" | "connection-resource")) else { continue };
            self.addresses |= c.attr("xlink:href").is_some_and(|h| !h.is_empty());
            // What a form has of its own goes with each of its controls.
            let head = if name == "form" { E { n: c.n.clone(), a: c.a.clone(), h: c.h.iter().filter(|h| matches!(h, H::E(e) if e.is("form:properties") || e.is("form:hidden"))).cloned().collect() } } else { c.clone() };
            let node = super::formulas::node(&head);
            let mut x = String::new();
            if let Some(node) = &node {
                written(node, 0, &mut x);
            }
            if name == "form" {
                if within.len() >= MAX_FORMS || x.is_empty() || x.len() > MAX_KEPT {
                    self.lost = true;
                    continue;
                }
                within.push((place, x));
                let before = *n;
                self.form(c, within, n);
                // With nothing to see, there is nothing to keep what is hidden with.
                self.lost |= *n == before && c.child("form:hidden").is_some();
                within.pop();
                continue;
            }
            self.macros |= c.child("office:event-listeners").is_some();
            *n += 1;
            let place = place_of(*n, within);
            let long = place.len() + within.iter().map(|w| w.1.len()).sum::<usize>() + x.len();
            match (c.attr("xml:id").or(c.attr("form:id")), node) {
                (Some(id), Some(node)) if !x.is_empty() && long <= MAX_KEPT.min(self.left) && self.all.len() < MAX => {
                    let whole = place + &within.iter().map(|w| w.1.as_str()).collect::<String>() + &x;
                    self.left -= long;
                    self.all.insert(id.to_string(), (whole, node));
                }
                _ => self.lost = true,
            }
        }
    }
    /// Whether there is one with that name and room for it; if not, that is told.
    pub fn has(&mut self, id: Option<&str>) -> bool {
        let there = id.and_then(|id| self.all.get(id)).is_some_and(|c| c.0.len() + MAX_LOOK <= self.room);
        self.lost |= !there;
        there
    }
    /// What is kept of a control and its picture, with what its styles say and that size in points.
    pub fn at(&mut self, id: Option<&str>, look: &Look, size: (f32, f32)) -> Option<(Arc<str>, Vec<u8>)> {
        let found = id.and_then(|id| self.all.get_key_value(id));
        let Some((id, (x, n))) = found else {
            self.lost = true;
            return None;
        };
        self.seen.insert(id.clone());
        // Also what it costs to draw one that says little.
        self.room = self.room.saturating_sub(x.len() + look.odf.len() + 256);
        Some(((x.clone() + &look.odf).into(), picture(n, look, size).into_bytes()))
    }
    /// What there is to say of them once all has been read. `kept`: the file has the macros, which are told apart.
    pub fn warnings(&self, kept: bool) -> impl Iterator<Item = &'static str> {
        let lost = self.lost || self.seen.len() < self.all.len();
        [(lost, LOST), (self.addresses || self.macros && !kept, DEEDS)].into_iter().filter(|w| w.0).map(|w| w.1)
    }
}
/// The number of a control in its file and those of the forms it is in.
fn place_of(n: usize, within: &[(usize, String)]) -> String {
    format!("{n} {} ", within.iter().map(|w| w.0.to_string()).collect::<Vec<_>>().join("."))
}

/// What the styles of a control say.
#[derive(Default)]
pub struct Look {
    odf: String,
    align: Option<String>,
    ink: Option<String>,
    paper: Option<String>,
    border: Option<String>,
    /// How far down its words go, from 0 to 1.
    down: Option<f32>,
    font: Option<String>,
    size: Option<f32>,
    /// Bold, italic, underlined and struck through.
    marks: [bool; 4],
    /// How a date or an hour is written.
    data: Option<E>,
}
/// Attributes of a style, as they may go again to an ODT.
fn attributes(e: &E, o: &mut String) {
    for (k, v) in &e.a {
        let known = k.split_once(':').is_some_and(|(p, k)| matches!(p, "fo" | "style" | "number" | "svg" | "loext" | "draw") && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
        if known && v.len() <= 300 && !matches!(k.as_str(), "style:name" | "style:font-name") {
            let _ = write!(o, " {k}=\"{}\"", escaped(v));
        }
    }
}
/// The style of a date, an hour or a number, without its name.
fn data_style(e: &E, depth: usize, o: &mut String) {
    let good = |n: &str| n.strip_prefix("number:").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'));
    if depth > 3 || o.len() > MAX_STYLE || !good(&e.n) {
        return;
    }
    let _ = write!(o, "<{}", e.n);
    attributes(e, o);
    o.push('>');
    for h in &e.h {
        match h {
            H::T(t) => o.push_str(&escaped(t)),
            H::E(c) => data_style(c, depth + 1, o),
        }
    }
    let _ = write!(o, "</{}>", e.n);
}
impl Look {
    /// From its graphic styles and those of its text, the nearest first, and the style of its data. `font`
    /// says what a font is called.
    pub fn new(graphic: &[&E], text: &[&E], data: Option<&E>, font: impl Fn(&str) -> String) -> Look {
        let gather = |v: &[&E], n: &str| {
            let mut all = E { n: n.into(), ..Default::default() };
            for a in v.iter().filter_map(|s| s.child(n)).flat_map(|p| p.a.iter().take(MAX_ATTRIBUTES)) {
                if !all.a.iter().any(|x| x.0 == a.0) {
                    all.a.push(a.clone());
                }
            }
            all
        };
        let mut g = gather(graphic, "style:graphic-properties");
        g.a.retain(|a| matches!(a.0.as_str(), "fo:border" | "fo:background-color" | "draw:textarea-vertical-align"));
        let p = gather(text, "style:paragraph-properties");
        let mut t = gather(text, "style:text-properties");
        if let Some(n) = t.attr("style:font-name").map(&font) {
            t.a.retain(|a| a.0 != "fo:font-family");
            t.a.push(("fo:font-family".into(), format!("'{}'", n.replace('\'', ""))));
        }
        let mut odf = String::new();
        for e in [&g, &p, &t].into_iter().filter(|e| !e.a.is_empty()) {
            let mut one = format!("<{}", e.n);
            attributes(e, &mut one);
            one.push_str("/>");
            if odf.len() + one.len() <= MAX_LOOK - MAX_STYLE {
                odf.push_str(&one);
            }
        }
        let mut own = String::new();
        if let Some(d) = data {
            data_style(d, 0, &mut own);
        }
        if own.len() <= MAX_STYLE {
            odf.push_str(&own);
        }
        let say = |e: &E, k: &str| e.attr(k).map(String::from);
        let color = |e: &E, k: &str| e.attr(k).and_then(super::odt_read::hex);
        let on = |k: &str| t.attr(k).is_some_and(|v| !matches!(v, "none" | "normal" | "400"));
        Look {
            odf,
            align: say(&p, "fo:text-align"),
            ink: color(&t, "fo:color"),
            paper: color(&g, "fo:background-color"),
            border: say(&g, "fo:border"),
            down: g.attr("draw:textarea-vertical-align").and_then(|v| Some(match v { "top" => 0., "middle" => 0.5, "bottom" => 1., _ => return None })),
            font: say(&t, "fo:font-family").map(|f| f.trim_matches(['\'', '"']).to_string()),
            size: t.attr("fo:font-size").and_then(super::model::length).filter(|s| (1. ..=200.).contains(s)),
            marks: ["fo:font-weight", "fo:font-style", "style:text-underline-style", "style:text-line-through-style"].map(on),
            data: data.cloned(),
        }
    }
}

/// A control as it goes in an ODT.
pub struct Written {
    /// The attributes that tie a drawing to its control and to the style of its text.
    pub graphic: String,
    pub text: Option<String>,
    pub data: Option<(String, String)>,
}
/// Those of a document that is being written.
#[derive(Default)]
pub struct Forms(Vec<(Vec<(usize, String)>, usize, String)>);
impl Forms {
    /// The identifier of one more and what its styles have, if what is kept can be understood.
    pub fn set(&mut self, kept: &str) -> Option<(String, Written)> {
        let mut parts = kept.splitn(3, ' ');
        let n = parts.next()?.parse().ok()?;
        let places: Vec<usize> = parts.next()?.split('.').filter_map(|p| p.parse().ok()).collect();
        let x = parts.next().filter(|x| x.len() <= MAX_KEPT + 4 * MAX_STYLE && self.0.len() < MAX)?;
        let x = format!("<r>{x}</r>");
        let (forms, all) = (Node::read(x.as_bytes()).ok()?, dom::read(x.as_bytes()).ok()?);
        let id = format!("control{}", self.0.len() + 1);
        let (mut within, mut control) = (vec![], None);
        for (c, e) in forms.children.iter().zip(all.elems()).filter(|(_, e)| e.n.starts_with("form:")) {
            let mut o = String::new();
            written(c, 0, &mut o);
            if e.is("form:form") {
                within.push((places.get(within.len()).copied().unwrap_or(0), o));
            } else {
                o.insert_str(6 + c.name.len(), &format!(" xml:id=\"{id}\" form:id=\"{id}\""));
                control = Some(o);
            }
        }
        let control = control.filter(|_| (1..=MAX_FORMS).contains(&within.len()))?;
        let attrs = |n: &str| {
            let mut o = String::new();
            attributes(all.child(n)?, &mut o);
            Some(o)
        };
        let text: String = ["style:paragraph-properties", "style:text-properties"].iter().filter_map(|n| Some(format!("<{n}{}/>", attrs(n)?))).collect();
        let data = all.elems().find(|e| e.n.starts_with("number:")).and_then(|d| {
            let mut o = String::new();
            data_style(d, 0, &mut o);
            Some((d.n.clone(), o.strip_prefix(&format!("<{}", d.n))?.to_string()))
        });
        self.0.push((within, n, control));
        Some((id, Written { graphic: attrs("style:graphic-properties").unwrap_or_default(), text: (!text.is_empty()).then_some(text), data }))
    }
    /// `office:forms`, with those that are in the text: each in its form, in the order that they had.
    pub fn odf(mut self, text: &[&str]) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        const TIED: &str = " draw:control=\"control";
        let there: HashSet<usize> = text.iter().flat_map(|t| t.match_indices(TIED).filter_map(|(i, _)| t[i + TIED.len()..].split('"').next()?.parse().ok())).collect();
        let mut k = 0;
        self.0.retain(|_| {
            k += 1;
            there.contains(&k)
        });
        if self.0.is_empty() {
            return String::new();
        }
        self.0.light_sort_by_key(|c| c.1);
        let mut o = String::from("<office:forms form:automatic-focus=\"false\" form:apply-design-mode=\"false\">");
        nested(&self.0.iter().collect::<Vec<_>>(), 0, &mut o);
        o + "</office:forms>"
    }
}
type OfForm<'a> = Vec<&'a (Vec<(usize, String)>, usize, String)>;
fn nested(v: &OfForm, depth: usize, o: &mut String) {
    let mut forms: HashMap<&(usize, String), OfForm> = HashMap::new();
    for c in v {
        if let Some(form) = c.0.get(depth) {
            forms.entry(form).or_default().push(c);
        }
    }
    for c in v {
        let Some(form) = c.0.get(depth) else {
            o.push_str(&c.2);
            continue;
        };
        // All of them where the first one is.
        if let Some(inside) = forms.remove(form) {
            o.push_str(form.1.strip_suffix("</form:form>").unwrap_or(&form.1));
            nested(&inside, depth + 1, o);
            o.push_str("</form:form>");
        }
    }
}

/// Whether the text of a DOCX has controls.
pub fn any_in_docx(b: &[u8]) -> bool {
    // Each has its picture.
    if !ooxml::archive(b).is_ok_and(|z| z.file_names().any(|n| n.is_ok_and(|n| n.ends_with(".svg")))) {
        return false;
    }
    let Ok(mut q) = ooxml::Package::from_bytes(b.to_vec()) else { return false };
    let parts: Vec<String> = q.names().filter(|n| n.starts_with("word/") && n.ends_with(".xml")).map(String::from).collect();
    parts.iter().any(|n| q.part(n).is_ok_and(|b| memchr::memmem::find(&b, b" ro:control=\"").is_some()))
}

// ---------- How they are seen ----------

/// What LibreOffice writes a control with if its style does not say it.
const FONT: &str = "DejaVu Sans";
const SIZE: f32 = 8.;
const FACE: &str = "#c0c0c0";

struct Pen<'l> {
    o: String,
    look: &'l Look,
    size: (f32, f32),
    ink: String,
}
impl Pen<'_> {
    fn letters(&self) -> f32 {
        self.look.size.unwrap_or(SIZE)
    }
    fn line(&self) -> f32 {
        self.letters() * 1.164
    }
    fn rect(&mut self, [x, y, w, h]: [f32; 4], fill: &str) {
        let _ = write!(self.o, "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{fill}\"/>", w.max(0.), h.max(0.));
    }
    /// The line around a box, all inside.
    fn edge(&mut self, [x, y, w, h]: [f32; 4], width: f32, color: &str) {
        let k = width / 2.;
        let _ = write!(self.o, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\"/>", x + k, y + k, (w - width).max(0.), (h - width).max(0.));
    }
    fn path(&mut self, d: &str, look: &str) {
        let _ = write!(self.o, "<path d=\"{d}\" {look}/>");
    }
    /// One line of text whose box begins at `y`; `side` is where it goes from `x` to `x + w`.
    fn text(&mut self, s: &str, [x, y, w]: [f32; 3], side: &str, color: &str) {
        let s: String = s.chars().take(MAX_LINE).collect();
        if s.trim().is_empty() {
            return;
        }
        let (at, anchor) = match side {
            "center" => (x + w / 2., "middle"),
            "end" | "right" => (x + w, "end"),
            _ => (x, "start"),
        };
        let m = self.look.marks;
        let marks = [(m[0], " font-weight=\"bold\""), (m[1], " font-style=\"italic\""), (m[2], " text-decoration=\"underline\""), (m[3] && !m[2], " text-decoration=\"line-through\"")];
        let marks: String = marks.iter().filter(|x| x.0).map(|x| x.1).collect();
        let _ = write!(self.o, "<text xml:space=\"preserve\" x=\"{at:.2}\" y=\"{:.2}\" text-anchor=\"{anchor}\" font-family=\"{}\" font-size=\"{}\" fill=\"{color}\"{marks}>{}</text>", y + self.letters() * 0.928, escaped(self.look.font.as_deref().unwrap_or(FONT)), self.letters(), escaped(&s));
    }
    /// Several lines, so far down in the box.
    fn lines(&mut self, v: &[&str], [x, y, w, h]: [f32; 4], side: &str, down: f32) {
        let step = self.line();
        let first = y + ((h - step * v.len() as f32) * down).max(0.);
        let ink = self.ink.clone();
        for (i, l) in v.iter().take(MAX_LINES).enumerate().take_while(|l| l.0 == 0 || first + (l.0 as f32 + 0.5) * step < y + h) {
            self.text(l, [x, first + i as f32 * step, w], side, &ink);
        }
    }
    /// The box of what is written in, and what is left inside of it.
    fn field(&mut self) -> [f32; 4] {
        let (w, h) = self.size;
        let paper = self.look.paper.as_ref().map_or("#ffffff".into(), |p| format!("#{p}"));
        self.rect([0., 0., w, h], &paper);
        let border = self.look.border.as_deref().unwrap_or("groove");
        if border != "none" {
            let color = border.split_whitespace().find_map(super::odt_read::hex).map_or("#000000".into(), |c| format!("#{c}"));
            self.edge([0., 0., w, h], 0.75, &color);
        }
        [2., 1.5, w - 4., h - 3.]
    }
    /// An arrow in the middle of that box, to one of the four sides.
    fn arrow(&mut self, [x, y, w, h]: [f32; 4], to: (f32, f32), color: &str) {
        let (cx, cy, r) = (x + w / 2., y + h / 2., (w.min(h) / 3.).min(9.));
        let p = |along: f32, across: f32| format!("{:.2} {:.2}", cx + r * (along * to.0 + across * to.1), cy + r * (along * to.1 + across * to.0));
        let d = format!("M{} L{} L{} Z", p(0.6, 0.), p(-0.6, -1.), p(-0.6, 1.));
        self.path(&d, &format!("fill=\"{color}\""));
    }
    fn plate(&mut self, b: [f32; 4], fill: &str) {
        self.rect(b, fill);
        let [x, y, w, h] = b;
        self.path(&format!("M{:.2} {y:.2} V{:.2} H{x:.2}", x + w - 0.35, y + h - 0.35), "fill=\"none\" stroke=\"#808080\" stroke-width=\"0.7\"");
    }
}
/// A number as it is written where the program is.
fn number(v: &str, decimals: usize, thousands: bool) -> String {
    let Some(n) = v.trim().parse::<f64>().ok().filter(|n| n.is_finite() && n.abs() < 1e15) else { return v.into() };
    let c = ooxml::regional::current();
    let s = format!("{:.decimals$}", n.abs());
    let (whole, rest) = s.split_once('.').unwrap_or((&s, ""));
    let mut o = String::from(if n < 0. { "-" } else { "" });
    for (i, d) in whole.chars().enumerate() {
        if i > 0 && thousands && ooxml::regional::separates(whole.len() - i, c.indian) {
            o.push(c.thousands);
        }
        o.push(d);
    }
    if !rest.is_empty() {
        o.push(c.decimal);
        o.push_str(rest);
    }
    o
}
/// Year, month and day of `2026-12-29`, or hours, minutes and seconds of `PT17H45M00S`.
fn three(v: &str) -> Option<[u32; 3]> {
    let mut o = [0; 3];
    let mut digits = String::new();
    if let Some(t) = v.strip_prefix("PT") {
        for c in t.chars().take(40) {
            match c {
                '0'..='9' | '.' => digits.push(c),
                _ => {
                    let i = "HMS".find(c)?;
                    o[i] = std::mem::take(&mut digits).parse::<f32>().ok()?.min(9_999.) as u32;
                }
            }
        }
        return Some(o);
    }
    let mut p = v.get(..10)?.split('-');
    for x in &mut o {
        *x = p.next()?.parse().ok()?;
    }
    (1..=12).contains(&o[1]).then_some(o)
}
/// From 0, a Sunday. The month is from 1 to 12.
fn week_day(year: u32, month: u32, day: u32) -> usize {
    let y = (year % 400 + 400 - (month < 3) as u32) as usize;
    (y + y / 4 - y / 100 + y / 400 + [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month as usize % 13 - 1] + day as usize % 100) % 7
}
/// A date or an hour with the style of the control, or with the short one of here.
fn moment(v: &str, style: Option<&E>, date: bool) -> String {
    let Some([a, b, c]) = three(v) else { return v.into() };
    let here = ooxml::regional::current();
    let Some(s) = style.filter(|s| s.elems().next().is_some()) else {
        let k = here.date_separator;
        return match (date, here.day_first) {
            (false, _) => format!("{a:02}:{b:02}"),
            (_, true) => format!("{c:02}{k}{b:02}{k}{:02}", a % 100),
            _ => format!("{b:02}{k}{c:02}{k}{:02}", a % 100),
        };
    };
    let half = s.child("number:am-pm").is_some();
    let mut o = String::new();
    for p in s.elems().take(20) {
        let long = p.attr("number:style") == Some("long");
        let two = |n: u32| if long { format!("{n:02}") } else { n.to_string() };
        match p.n.as_str() {
            "number:text" => o.extend(p.text().chars().take(100)),
            "number:day" => o += &two(c),
            "number:month" if p.attr("number:textual") == Some("true") => o += (if long { here.months } else { here.months_short }).get((b as usize).wrapping_sub(1)).copied().unwrap_or_default(),
            "number:month" => o += &two(b),
            "number:year" => o += &if long { format!("{a:04}") } else { format!("{:02}", a % 100) },
            "number:day-of-week" if date => o += if long { here.days } else { here.days_short }[week_day(a, b, c)],
            "number:hours" if half => o += &two((a + 11) % 12 + 1),
            "number:hours" => o += &two(a),
            "number:am-pm" => o += if a < 12 { "AM" } else { "PM" },
            "number:minutes" => o += &two(b),
            "number:seconds" => o += &two(c),
            _ => {}
        }
    }
    o
}
/// Letters that are written like the words of a text of several lines, in that width.
fn wrapped(s: &str, room: f32, letters: f32) -> Vec<String> {
    // The width of a letter, more or less.
    let most = ((room / (letters * 0.56)) as usize).max(1);
    let mut v: Vec<String> = vec![];
    for l in s.lines().take(MAX_LINES) {
        let mut now = String::new();
        for w in l.split(' ').take(MAX_LINE) {
            if !now.is_empty() && now.chars().count() + 1 + w.chars().count() > most {
                v.push(std::mem::take(&mut now));
            }
            if !now.is_empty() {
                now.push(' ');
            }
            now.push_str(w);
        }
        v.push(now);
    }
    v
}

/// A control as LibreOffice prints it.
fn picture(n: &Node, look: &Look, (w, h): (f32, f32)) -> String {
    let yes = |k: &str| n.attr(k) == Some("true");
    let property = |k: &str| n.child("properties").and_then(|p| p.all_items("property").find(|p| p.attr("property-name") == Some(k)));
    let flag = |k: &str| property(k).is_some_and(|p| p.attr("boolean-value") == Some("true"));
    let ink = if yes("disabled") { "#808080".into() } else { look.ink.as_ref().map_or("#000000".into(), |c| format!("#{c}")) };
    let mut p = Pen { o: format!("{MARK} width=\"{w:.2}pt\" height=\"{h:.2}pt\" viewBox=\"0 0 {w:.2} {h:.2}\">"), look, size: (w, h), ink: ink.clone() };
    // There is always something, or it would not be a picture.
    p.o.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\" fill-opacity=\"0\"/>");
    let side = |usual: &'static str| look.align.clone().unwrap_or_else(|| usual.into());
    let label = n.attr("label").unwrap_or_default();
    let value = n.attr("current-value").or(n.attr("value")).unwrap_or_default();
    let what = n.attr("control-implementation").unwrap_or_default();
    let whole = [0., 0., w, h];
    match &*n.name {
        "button" => {
            p.plate(whole, &look.paper.as_ref().map_or(FACE.into(), |c| format!("#{c}")));
            p.lines(&label.lines().collect::<Vec<_>>(), [2., 0., w - 4., h], &side("center"), look.down.unwrap_or(0.5));
        }
        "checkbox" | "radio" => {
            if let Some(c) = &look.paper {
                p.rect(whole, &format!("#{c}"));
            }
            let state = n.attr("current-state").or(n.attr("state"));
            let (s, on) = (9f32.min(h), state == Some("checked") || yes("current-selected"));
            let down = look.down.unwrap_or(0.);
            let y = (h - s) * down;
            if &*n.name == "radio" {
                let c = s / 2.;
                let _ = write!(p.o, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"0.75\"/>", c, y + c, c - 0.4);
                if on {
                    let _ = write!(p.o, "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"#000000\"/>", c, y + c, c * 0.6);
                }
            } else {
                p.rect([0., y, s, s], if state == Some("unknown") { FACE } else { "#ffffff" });
                p.edge([0., y, s, s], 0.75, "#000000");
                if on {
                    let (a, b, c, d) = (1.7, s - 1.7, y + 1.7, y + s - 1.7);
                    p.path(&format!("M{a:.2} {c:.2} L{b:.2} {d:.2} M{b:.2} {c:.2} L{a:.2} {d:.2}"), "fill=\"none\" stroke=\"#000000\" stroke-width=\"1\"");
                }
            }
            let v = if flag("MultiLine") { wrapped(label, w - s - 3., p.letters()) } else { vec![label.replace('\n', " ")] };
            p.lines(&v.iter().map(String::as_str).collect::<Vec<_>>(), [s + 3., 0., w - s - 3., h], &side("start"), down);
        }
        "fixed-text" => {
            if let Some(c) = &look.paper {
                p.rect(whole, &format!("#{c}"));
            }
            let v = if flag("MultiLine") { wrapped(label, w, p.letters()) } else { vec![label.replace('\n', " ")] };
            p.lines(&v.iter().map(String::as_str).collect::<Vec<_>>(), whole, &side("start"), look.down.unwrap_or(0.));
        }
        "frame" => {
            let y = p.line() / 2.;
            p.edge([0., y, w, h - y], 0.5, "#a0a0a0");
            if !label.is_empty() {
                let wide = (label.chars().count() as f32 * p.letters() * 0.62).min(w - 8.);
                p.rect([4., 0., wide, p.line()], "#ffffff");
                p.text(label, [5., 0., w - 10.], "start", &ink);
            }
        }
        "listbox" if !yes("dropdown") => {
            let [x, y, w, h] = p.field();
            let step = p.line();
            for (i, o) in n.all_items("option").take(MAX_LINES).enumerate().take_while(|o| (o.0 as f32 + 0.5) * step < h) {
                let y = y + i as f32 * step;
                let on = o.attr("current-selected") == Some("true");
                if on {
                    p.rect([0.75, y, w + 2.5, step.min(h + 2. - y)], "#000000");
                }
                p.text(o.attr("label").unwrap_or_default(), [x, y, w], &side("start"), if on { "#ffffff" } else { &ink });
            }
        }
        "value-range" => {
            let tall = n.attr("orientation").map_or(h > w, |o| o == "vertical");
            let long = if tall { h } else { w };
            let across = if tall { w } else { h };
            let spin = what.ends_with("SpinButton");
            let end = if spin { long / 2. } else { across.min(long / 3.) };
            let bar = |from: f32, len: f32| if tall { [0., from, w, len] } else { [from, 0., len, h] };
            let to = |k: f32| if tall { (0., k) } else { (k, 0.) };
            p.rect(whole, "#d8d8d8");
            for (from, k) in [(0., -1.), (long - end, 1.)] {
                p.plate(bar(from, end), "#f0f0f0");
                p.arrow(bar(from, end), to(k), "#000000");
            }
            if !spin {
                let number = |k: &str, usual: f32| n.attr(k).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(usual);
                let (min, max) = (number("min-value", 0.), number("max-value", 100.));
                let k = if max > min { ((number(if n.attr("current-value").is_some() { "current-value" } else { "value" }, 0.) - min) / (max - min)).clamp(0., 1.) } else { 0. };
                let thumb = end.min((long - 2. * end) / 2.);
                p.plate(bar(end + k * (long - 2. * end - thumb), thumb), "#f0f0f0");
            }
        }
        "generic-control" => p.plate(whole, "#f0f0f0"),
        "grid" => {
            p.field();
            let head = (p.line() + 4.).min(h);
            p.rect([0.75, 0.75, w - 1.5, head], "#f0f0f0");
            let v: Vec<&Node> = n.all_items("column").take(50).collect();
            let each = (w - 12.) / v.len().max(1) as f32;
            for (i, c) in v.iter().enumerate() {
                let x = 12. + i as f32 * each;
                p.path(&format!("M{x:.2} 0 V{h:.2}"), "fill=\"none\" stroke=\"#a0a0a0\" stroke-width=\"0.5\"");
                p.text(c.attr("label").unwrap_or_default(), [x + 2., 2., each - 4.], "start", &ink);
            }
        }
        name => {
            let b = p.field();
            let many = name == "textarea" || flag("MultiLine");
            let decimals = property("DecimalAccuracy").and_then(|p| p.attr("value")?.parse::<usize>().ok()).unwrap_or(2).min(20);
            let amount = |s: &str| number(s, decimals, flag("ShowThousandsSeparator"));
            let s = match name {
                _ if value.is_empty() && name != "listbox" && name != "password" => String::new(),
                // Not what it is, nor how long.
                "password" => {
                    let there = !value.is_empty() || property("Text").is_some_and(|p| p.attr("string-value").is_some_and(|v| !v.is_empty()));
                    if there { n.attr("echo-char").and_then(|c| c.chars().next()).unwrap_or('*').to_string().repeat(8) } else { String::new() }
                }
                "listbox" => n.all_items("option").find(|o| o.attr("current-selected") == Some("true")).and_then(|o| o.attr("label")).unwrap_or_default().to_string(),
                "date" => moment(value, look.data.as_ref(), true),
                "time" => moment(value, look.data.as_ref(), false),
                "number" => amount(value),
                "formatted-text" if what.ends_with("NumericField") => amount(value),
                "formatted-text" if what.ends_with("CurrencyField") => {
                    let sign = property("CurrencySymbol").and_then(|p| p.attr("string-value")).unwrap_or(ooxml::regional::current().currency).trim();
                    if flag("PrependCurrencySymbol") { format!("{sign} {}", amount(value)) } else { format!("{} {sign}", amount(value)) }
                }
                _ => value.to_string(),
            };
            if many {
                let v = wrapped(&s, b[2], p.letters());
                p.lines(&v.iter().map(String::as_str).collect::<Vec<_>>(), b, &side("start"), 0.);
            } else {
                p.lines(&[&s.replace('\n', " ")], b, &side("start"), 0.5);
            }
        }
    }
    p.o + "</svg>"
}

/// As it goes in the properties of a drawing of Word.
pub fn attr(kept: &Option<Arc<str>>) -> String {
    kept.as_ref().map(|c| format!(" ro:control=\"{}\"", xml_escape(c))).unwrap_or_default()
}

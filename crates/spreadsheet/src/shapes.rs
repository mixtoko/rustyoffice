//! Shapes drawn over a sheet: how they are read, and creating and changing them.
use crate::edit::{err, Editor, R};
use crate::objects::{anchor, point};
use crate::{Anchor, Content, Object, Range, Workbook};
use ooxml::parts::{add_part, edit};
use ooxml::shapes::LineJoin;
use ooxml::theme::next::{Kind, Next};
use ooxml::theme::picked::{dml, plain};
use ooxml::theme::{Color, Theme};
pub use ooxml::word_art::{Shadow, Warp};
use ooxml::tree::{escape, insert, Child, Elem, Tree};
use ooxml::xml::Node;
use std::fmt::Write;
use std::sync::Arc;

const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const EMU: f64 = 9525.;

#[derive(Clone, Debug)]
pub enum Outline {
    /// Its name in Excel and its adjust values.
    Preset(String, Vec<(String, f32)>),
    /// A `custGeom`.
    Custom(Arc<Node>),
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Place {
    #[default]
    Start,
    Middle,
    End,
}
#[derive(Clone, Debug)]
pub struct Shape {
    pub outline: Outline,
    pub text: String,
    pub fill: Option<Color>,
    pub border: Option<Color>,
    /// How much of the fill and of the border is there, from 0 (nothing is seen) to 1.
    pub opacity: (f32, f32),
    /// Width of the border, in pixels.
    pub width: f32,
    /// How Excel calls its dashes, if it has any.
    pub dash: Option<&'static str>,
    pub join: LineJoin,
    /// Colour, size in points and weight of the letters.
    pub color: Color,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub across: Place,
    pub down: Place,
    pub flip: (bool, bool),
    /// Clockwise, in degrees.
    pub rotation: f32,
    /// How much more its letters turn, clockwise, and whether they stay level when it turns.
    pub turn: f32,
    pub upright: bool,
    /// A line, not something with an inside.
    pub line: bool,
    /// Made to be written in, not to be seen.
    pub text_box: bool,
    /// Arrow heads at the start and at the end.
    pub heads: (bool, bool),
    pub warp: Option<Warp>,
    /// What the ends of a line are glued to: the number of the shape in the drawing, and which of its sites.
    pub joins: [Option<(u32, u32)>; 2],
    /// Its text as the file has it, that says more than the above. What is made here and is not in a
    /// file yet has none.
    pub written: Option<Arc<Written>>,
    /// Where all of it leads.
    pub link: Option<Arc<crate::ObjectLink>>,
    /// Its `spPr`, if it says more of how it looks than a colour and a line: a gradient, a pattern, dashes,
    /// a shadow, or that something is seen through it.
    pub look: Option<Arc<Node>>,
    /// The picture that fills it, as `look` says.
    pub picture: Option<Arc<Vec<u8>>>,
    /// What gives it its text, as a formula would say it: `$A$1`, or a name.
    pub cell: Option<Arc<str>>,
}
/// Most links of the text of a shape.
const MOST_LINKS: usize = 2000;
/// Where the links of a text lead: to an address, or to a place of the workbook as `#Sheet!A1`.
fn links(body: &Node, rels: &ooxml::Relationships) -> Vec<(String, Arc<str>)> {
    let mut v: Vec<(String, Arc<str>)> = vec![];
    let runs = body.all_items("p").flat_map(|p| &p.children);
    for id in runs.filter_map(|r| r.path(&["rPr", "hlinkClick"])?.rel("id")) {
        if v.len() < MOST_LINKS && v.last().is_none_or(|l| l.0 != id) {
            let to = rels.get(id).filter(|r| r.kind == "hyperlink" && (r.external || r.target.starts_with('#')));
            v.extend(to.map(|r| (id.to_string(), r.target.as_str().into())));
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}
/// The text of a shape with all its letters and its paragraphs.
#[derive(Debug)]
pub struct Written {
    /// Its `txBody`.
    pub body: Node,
    /// Where the links of its letters lead, by the number they have in it.
    pub links: Vec<(String, Arc<str>)>,
    /// What the style of the shape says of its letters: their colour, and if they are those of the headings.
    pub color: Option<Color>,
    pub major: bool,
}
impl Content {
    /// How many degrees it is turned, clockwise, if it is something that can be.
    pub fn turn(&self) -> Option<f32> {
        match self {
            Content::Shape(s) if s.can_turn() => Some(s.rotation),
            Content::Image(p) => Some(p.turn),
            Content::Group(g) => g.turn,
            _ => None,
        }
    }
    /// Whether it turns with others: a line does, though not alone.
    pub fn turns_with_others(&self) -> bool {
        self.turn().is_some() || matches!(self, Content::Shape(_))
    }
}
impl Shape {
    /// The colour of its fill as it is seen on white paper.
    pub fn background(&self) -> Option<Color> {
        self.fill.map(|c| if self.opacity.0 < 1. { ooxml::theme::mix(0xFFFFFF, plain(c), self.opacity.0 as f64) } else { c })
    }
    /// Whether it can be turned: a line is slanted by its ends.
    pub fn can_turn(&self) -> bool {
        !self.line
    }
    pub fn new(preset: &str) -> Shape {
        let line = ooxml::shapes::is_line(preset);
        Shape {
            outline: Outline::Preset(preset.into(), vec![]),
            text: String::new(),
            fill: (!line).then_some(0xDDE8F7),
            border: Some(0x3A6EA5),
            opacity: (1., 1.),
            width: 4. / 3.,
            dash: None,
            join: LineJoin::SHARP,
            color: 0,
            size: 11.,
            bold: false,
            italic: false,
            across: Place::Middle,
            down: Place::Middle,
            flip: (false, false),
            rotation: 0.,
            turn: 0.,
            upright: false,
            line,
            text_box: false,
            heads: (false, false),
            warp: None,
            joins: [None; 2],
            written: None,
            link: None,
            look: None,
            picture: None,
            cell: None,
        }
    }
    /// The background and the border of a picture, as a rectangle.
    pub(crate) fn frame(x: &Node, theme: &Theme) -> Option<Arc<Shape>> {
        let sp = x.child("spPr")?;
        if sp.child("solidFill").is_none() && sp.child("ln").and_then(|l| l.child("solidFill")).is_none() {
            return None;
        }
        let s = Shape::read(x, theme);
        let none = |k: &str| sp.child(k).is_none();
        let (fill, border) = (s.background().filter(|_| !none("solidFill")), s.border.filter(|_| !none("ln")));
        (fill.is_some() || border.is_some()).then(|| Shape { fill, border, width: s.width, join: s.join, ..Shape::new("rect") }.into())
    }
    /// Writes that of a picture in its `spPr`, where it is another one than before.
    pub(crate) fn put_frame(t: &mut ooxml::tree::Tree, sp: &mut Elem, [old, new]: [Option<&Shape>; 2]) {
        let mut put = |names: &[&str], xml: Option<String>| {
            sp.children.retain(|c| !matches!(c, Child::E(e) if names.contains(&e.local())));
            if let Some(x) = xml {
                let e = t.from_text(&x);
                insert(sp, e, ORDER);
            }
        };
        if old.and_then(|s| s.fill) != new.and_then(|s| s.fill) {
            put(&["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"], new.filter(|s| s.fill.is_some()).map(Shape::inside));
        }
        let line = |s: Option<&Shape>| s.and_then(|s| Some((s.border?, s.width)));
        if line(old) != line(new) {
            put(&["ln"], new.filter(|s| s.border.is_some()).map(Shape::stroke));
        }
    }
    /// Reads `xdr:sp` or `xdr:cxnSp`.
    pub fn read(x: &Node, theme: &Theme) -> Shape {
        let sp = x.child("spPr");
        let solid = |n: Option<&Node>| n.and_then(|s| s.child("solidFill")).and_then(|f| theme.color_alpha(f, None)).map(|(c, a)| (c, a as f32));
        let of_style = |k: &str| x.path(&["style", k]).filter(|r| r.attr("idx") != Some("0")).and_then(|f| theme.color_dml(f)).map(|c| (c, 1.));
        let none = |n: Option<&Node>| n.is_some_and(|s| s.child("noFill").is_some());
        let ln = sp.and_then(|s| s.child("ln"));
        let geo = sp.and_then(|s| s.children.iter().find(|h| h.is("prstGeom") || h.is("custGeom")));
        let outline = match geo {
            Some(g) if g.is("custGeom") => Outline::Custom(Arc::new(g.clone())),
            Some(g) => {
                let v = g.child("avLst").into_iter().flat_map(|l| l.all_items("gd")).take(50);
                Outline::Preset(g.attr("prst").unwrap_or("rect").into(), v.filter_map(|d| Some((d.attr("name")?.to_string(), d.attr("fmla")?.strip_prefix("val ")?.trim().parse().ok()?))).collect())
            }
            None => Outline::Preset("rect".into(), vec![]),
        };
        let line = x.is("cxnSp") || matches!(&outline, Outline::Preset(p, _) if matches!(p.as_str(), "line" | "straightConnector1"));
        let body = x.child("txBody");
        let first = body.and_then(|b| b.find("rPr").or(b.find("endParaRPr")));
        let on = |k: &str| first.and_then(|r| r.attr(k)).is_some_and(|v| v == "1" || v == "true");
        let place = |v: Option<&str>| match v {
            Some("ctr") => Place::Middle,
            Some("r" | "b") => Place::End,
            _ => Place::Start,
        };
        let f = sp.and_then(|s| s.child("xfrm"));
        let box_ = body.and_then(|b| b.child("bodyPr"));
        let vertical = match box_.and_then(|p| p.attr("vert")) {
            Some("vert" | "eaVert") => 90.,
            Some("vert270") => 270.,
            _ => 0.,
        };
        let turned = |k: &str| f.and_then(|f| f.attr(k)).is_some_and(|v| v == "1" || v == "true");
        let head = |k: &str| ln.and_then(|l| l.child(k)).and_then(|h| h.attr("type")).is_some_and(|t| t != "none");
        // A gradient or a picture is shown with its first colour.
        let other = sp.and_then(|s| s.path(&["gradFill", "gsLst", "gs"]).or(s.path(&["pattFill", "fgClr"]))).and_then(|f| theme.color_alpha(f, None)).map(|(c, a)| (c, a as f32));
        let fill = if none(sp) || line { None } else { solid(sp).or(other).or_else(|| of_style("fillRef")) };
        let border = if none(ln) { None } else { solid(ln).or_else(|| of_style("lnRef")).or((ln.is_some() || line).then_some((0, 1.))) };
        let opacity = (fill.map_or(1., |f| f.1), border.map_or(1., |b| b.1));
        let dash = ln.and_then(ooxml::dash::of).and_then(|d| ooxml::dash::DASHES.iter().find(|x| x.0 == d)).map(|x| x.0);
        let shines = sp.and_then(|s| s.child("effectLst")).is_some_and(|l| !l.children.is_empty());
        let more = shines || !line && sp.is_some_and(|s| s.child("blipFill").is_some()) || opacity != (1., 1.) || border.is_some() && dash.is_some() || fill.is_some() && sp.is_some_and(|s| s.child("gradFill").or(s.child("pattFill")).is_some());
        let color = first.and_then(|r| r.child("solidFill")).and_then(|f| theme.color_dml(f)).or_else(|| x.path(&["style", "fontRef"]).and_then(|f| theme.color_dml(f))).unwrap_or(0);
        let warp = box_.and_then(|b| Warp::read(b, first, color, theme));
        Shape {
            outline,
            text: body.map(ooxml::chart::dml_text).unwrap_or_default(),
            fill: fill.map(|f| f.0),
            border: border.map(|b| b.0),
            opacity,
            dash,
            width: ln.and_then(|l| l.num::<f32>("w")).map(|w| w / EMU as f32).or_else(|| Some(theme.line_width(x.path(&["style", "lnRef"]))? * 4. / 3.)).map_or(4. / 3., |w| ooxml::shapes::seen_width(w * 0.75, 0.1875, 75.) * 4. / 3.),
            join: LineJoin::of_shape(ln, x.path(&["style", "lnRef"]).is_some_and(|r| r.attr("idx") != Some("0"))),
            color: warp.as_ref().and_then(|w| w.fill).map_or(color, |f| f.0),
            size: first.and_then(|r| r.num::<f32>("sz")).map_or(11., |s| s / 100.).clamp(1., 400.),
            bold: on("b"),
            italic: on("i"),
            across: place(body.and_then(|b| b.find("pPr")).and_then(|p| p.attr("algn"))),
            down: place(body.and_then(|b| b.child("bodyPr")).and_then(|p| p.attr("anchor"))),
            flip: (turned("flipH"), turned("flipV")),
            rotation: f.and_then(|f| f.num::<f32>("rot")).map_or(0., |r| r / 60_000. % 360.),
            turn: vertical + box_.and_then(|p| p.num::<f32>("rot")).map_or(0., |r| r / 60_000. % 360.),
            upright: box_.is_some_and(|p| matches!(p.attr("upright"), Some("1" | "true"))),
            line,
            text_box: x.path(&["nvSpPr", "cNvSpPr"]).is_some_and(|c| matches!(c.attr("txBox"), Some("1" | "true"))),
            heads: (head("headEnd"), head("tailEnd")),
            warp,
            joins: ["stCxn", "endCxn"].map(|k| x.path(&["nvCxnSpPr", "cNvCxnSpPr", k]).and_then(|c| Some((c.num("id")?, c.num("idx").unwrap_or(0))))),
            written: body.filter(|_| !line).map(|b| {
                let of_font = x.path(&["style", "fontRef"]);
                Written { body: b.clone(), links: vec![], color: of_font.and_then(|f| theme.color_dml(f)), major: of_font.is_some_and(|f| f.attr("idx") == Some("major")) }.into()
            }),
            link: None,
            look: sp.filter(|_| more).map(|s| Arc::new(s.clone())),
            picture: None,
            cell: x.attr("textlink").filter(|t| !t.is_empty() && body.is_some() && !line).map(Arc::from),
        }
    }
    /// With where it and the links of its text lead, as the drawing it is in says. `x`: what it was read from.
    pub fn linked(mut self, x: &Node, rels: &ooxml::Relationships) -> Shape {
        self.link = crate::ObjectLink::read(x, rels);
        if let Some(w) = self.written.as_mut().and_then(Arc::get_mut) {
            w.links = links(&w.body, rels);
        }
        self
    }
    /// The same when it is another version of `old`, in the same drawing.
    fn linked_as(mut self, old: &Shape) -> Shape {
        self.link = old.link.clone();
        // Unless it has another fill now.
        self.picture = old.picture.clone().filter(|_| self.look.as_ref().is_some_and(|l| l.child("blipFill").is_some()));
        if let (Some(w), Some(old)) = (self.written.as_mut().and_then(Arc::get_mut), &old.written) {
            w.links = old.links.clone();
        }
        self
    }
    /// Degrees its letters are turned, clockwise, and whether their lines go along its height.
    pub fn letters(&self) -> (f32, bool) {
        let quarter = |a: f32| (a.rem_euclid(180.) - 90.).abs() < 45.;
        // Turned over, they are upside down.
        let own = self.turn + if self.flip.1 { 180. } else { 0. };
        if self.upright {
            (own.rem_euclid(360.), quarter(self.turn) != quarter(self.rotation))
        } else {
            ((self.rotation + own).rem_euclid(360.), quarter(self.turn))
        }
    }
    /// Its text to draw it, also if it is not in a file yet.
    pub fn text_written(&self) -> Option<Arc<Written>> {
        self.written.clone().or_else(|| Some(Written { body: Node::read(self.body().as_bytes()).ok()?, links: vec![], color: None, major: false }.into()))
    }
    fn every_color(&self) -> impl Iterator<Item = Color> + '_ {
        let letters = self.warp.iter().flat_map(|w| w.fill.into_iter().flat_map(|f| [f.0, f.1]).chain(w.outline.map(|o| o.0)));
        [self.fill, self.border, Some(self.color)].into_iter().flatten().chain(letters)
    }
    /// What its outline is, as the file says it.
    pub fn outline_node(&self) -> Option<Arc<Node>> {
        match &self.outline {
            Outline::Custom(n) => Some(n.clone()),
            Outline::Preset(..) => Node::read(self.geometry().as_bytes()).ok().map(Arc::new),
        }
    }
    fn geometry(&self) -> String {
        let (name, adjust) = match &self.outline {
            Outline::Preset(n, v) => (n.as_str(), v.as_slice()),
            Outline::Custom(_) => ("rect", &[][..]),
        };
        let v: String = adjust.iter().map(|(n, x)| format!("<a:gd name=\"{}\" fmla=\"val {}\"/>", escape(n), *x as i64)).collect();
        format!("<a:prstGeom xmlns:a=\"{DML}/main\" prst=\"{}\"><a:avLst>{v}</a:avLst></a:prstGeom>", escape(name))
    }
    fn inside(&self) -> String {
        match self.fill {
            Some(c) => format!("<a:solidFill xmlns:a=\"{DML}/main\">{}</a:solidFill>", dml("a:", c, &alpha(self.opacity.0))),
            None => format!("<a:noFill xmlns:a=\"{DML}/main\"/>"),
        }
    }
    fn stroke(&self) -> String {
        let color = match self.border {
            Some(c) => format!("<a:solidFill>{}</a:solidFill>", dml("a:", c, &alpha(self.opacity.1))),
            None => "<a:noFill/>".into(),
        };
        let dash = self.dash.map_or(String::new(), |d| format!("<a:prstDash val=\"{d}\"/>"));
        let head = |k: &str, on: bool| if on { format!("<a:{k} type=\"triangle\"/>") } else { String::new() };
        format!("<a:ln xmlns:a=\"{DML}/main\" w=\"{}\">{color}{dash}{}{}</a:ln>", (self.width as f64 * EMU) as i64, head("headEnd", self.heads.0), head("tailEnd", self.heads.1))
    }
    pub(crate) fn body(&self) -> String {
        let (h, v) = (["l", "ctr", "r"][self.across as usize], ["t", "ctr", "b"][self.down as usize]);
        let paint = self.warp.as_ref().map_or_else(|| format!("<a:solidFill>{}</a:solidFill>", dml("a:", self.color, "")), Warp::paint);
        let face = escape(self.warp.as_ref().and_then(|w| w.font.as_deref()).unwrap_or("+mn-lt"));
        let font = |tag: &str| format!("<a:{tag} sz=\"{}\"{}{}>{paint}<a:latin typeface=\"{face}\"/></a:{tag}>", (self.size * 100.).round() as i64, if self.bold { " b=\"1\"" } else { "" }, if self.italic { " i=\"1\"" } else { "" });
        let box_ = match &self.warp {
            Some(w) => format!("<a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"{v}\">{}<a:noAutofit/></a:bodyPr>", w.xml()),
            None => {
                let turn = match self.turn {
                    t if t == 0. => String::new(),
                    t if t == 90. => " vert=\"vert\"".into(),
                    t if t == 270. => " vert=\"vert270\"".into(),
                    t => format!(" rot=\"{}\"", (t * 60_000.) as i64),
                };
                let level = if self.upright { " upright=\"1\"" } else { "" };
                format!("<a:bodyPr{turn} vertOverflow=\"clip\" horzOverflow=\"clip\" wrap=\"square\" anchor=\"{v}\"{level}/>")
            }
        };
        let mut o = format!("<xdr:txBody xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\">{box_}<a:lstStyle/>");
        for p in self.text.split('\n') {
            let _ = write!(o, "<a:p><a:pPr algn=\"{h}\"/>");
            if p.is_empty() {
                o += &font("endParaRPr");
            } else {
                let _ = write!(o, "<a:r>{}<a:t>{}</a:t></a:r>", font("rPr"), escape(p));
            }
            o += "</a:p>";
        }
        o + "</xdr:txBody>"
    }
    /// The whole `xdr:sp`, or `xdr:cxnSp` for a line.
    fn xml(&self, id: u32, name: &str, (w, h): (f64, f64)) -> String {
        let flip = |on: bool, k: &str| if on { format!(" {k}=\"1\"") } else { String::new() };
        let frame = format!(
            "<a:xfrm{}{}{}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>",
            if self.rotation == 0. { String::new() } else { format!(" rot=\"{}\"", (self.rotation * 60_000.) as i64) },
            flip(self.flip.0, "flipH"),
            flip(self.flip.1, "flipV"),
            (w * EMU) as i64,
            (h * EMU) as i64
        );
        let geometry = self.geometry();
        let (who, name) = (format!("<xdr:cNvPr id=\"{id}\" name=\"{}\"/>", escape(name)), DML);
        if self.line {
            return format!("<xdr:cxnSp xmlns:xdr=\"{name}/spreadsheetDrawing\" xmlns:a=\"{name}/main\" macro=\"\"><xdr:nvCxnSpPr>{who}<xdr:cNvCxnSpPr/></xdr:nvCxnSpPr><xdr:spPr>{frame}{geometry}{}</xdr:spPr></xdr:cxnSp>", self.stroke());
        }
        format!("<xdr:sp xmlns:xdr=\"{name}/spreadsheetDrawing\" xmlns:a=\"{name}/main\" macro=\"\" textlink=\"\"><xdr:nvSpPr>{who}<xdr:cNvSpPr{}/></xdr:nvSpPr><xdr:spPr>{frame}{geometry}{}{}</xdr:spPr>{}</xdr:sp>", if self.text_box { " txBox=\"1\"" } else { "" }, self.inside(), self.stroke(), self.body())
    }
}

/// The `xdr:sp` of what was drawn by hand.
fn ink_xml(s: &ooxml::ink::Stroke, id: u32) -> String {
    let [_, _, w, h] = s.bbox().map(|v| (v as f64 * 12_700.) as i64);
    let (name, geometry, line) = (ooxml::word("Línea a mano alzada"), s.geometry(), s.line("a"));
    format!("<xdr:sp xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"{name} {id}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>{geometry}<a:noFill/>{line}</xdr:spPr></xdr:sp>")
}
/// What a colour says of how much of it is there.
fn alpha(seen: f32) -> String {
    if seen >= 1. { String::new() } else { format!("<a:alpha val=\"{}\"/>", (seen.max(0.) * 100_000.).round() as i64) }
}
/// Another opacity for the colours of a fill, a gradient or a pattern, that stay as they were said. Whether there was any.
fn see_through(a: &mut Tree, of: Option<&mut Elem>, seen: f32) -> bool {
    let first = |e: &mut Elem| e.children.iter_mut().position(|c| matches!(c, Child::E(_)));
    let mut set = |f: &mut Elem| {
        let Some(k) = first(f) else { return false };
        let Child::E(c) = &mut f.children[k] else { return false };
        c.children.retain(|c| !matches!(c, Child::E(e) if matches!(e.local(), "alpha" | "alphaMod" | "alphaOff")));
        if seen < 1. {
            let e = a.from_text(&alpha(seen).replace("<a:alpha", &format!("<a:alpha xmlns:a=\"{DML}/main\"")));
            c.children.push(Child::E(e));
        }
        true
    };
    let Some(of) = of else { return false };
    for x in &mut of.children {
        let Child::E(x) = x else { continue };
        match x.local() {
            "solidFill" => return set(x),
            "gradFill" => return x.child_mut("gsLst").is_some_and(|l| l.children.iter_mut().fold(false, |done, g| if let Child::E(g) = g { set(g) || done } else { done })),
            "pattFill" => return ["fgClr", "bgClr"].iter().fold(false, |done, k| x.child_mut(k).is_some_and(&mut set) || done),
            _ => {}
        }
    }
    false
}
/// Changes in an `a:ln` what is another in the shape: the rest of what it says stays.
fn put_line(a: &mut Tree, ln: &mut Elem, old: &Shape, new: &Shape) {
    const FILLS: [&str; 4] = ["noFill", "solidFill", "gradFill", "pattFill"];
    const ORDER: &[&str] = &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"];
    let now = a.from_text(&new.stroke());
    let mut put = |names: &[&str]| {
        ln.children.retain(|c| !matches!(c, Child::E(e) if names.contains(&e.local())));
        for e in now.elems().filter(|e| names.contains(&e.local())) {
            insert(ln, e.clone(), ORDER);
        }
    };
    if (old.border, old.opacity.1) != (new.border, new.opacity.1) {
        put(&FILLS);
    }
    if old.dash != new.dash {
        put(&["prstDash", "custDash"]);
    }
    for (k, changed) in [("headEnd", old.heads.0 != new.heads.0), ("tailEnd", old.heads.1 != new.heads.1)] {
        if changed {
            put(&[k]);
        }
    }
    if old.width != new.width {
        ln.set_attr("w", &((new.width as f64 * EMU) as i64).to_string());
    }
}

/// Order of the children of `spPr`.
const ORDER: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];

impl Editor {
    /// Puts a shape at those pixels of the sheet: left, top, width and height. Returns its number.
    pub fn insert_shape(&mut self, l: &mut Workbook, i: usize, at: [f64; 4], shape: &Shape) -> R<usize> {
        self.put_shape(l, i, at, shape, None)
    }
    /// Puts what was drawn by hand, a line in points from the corner of the sheet. Returns its number.
    pub fn insert_ink(&mut self, l: &mut Workbook, i: usize, s: &ooxml::ink::Stroke) -> R<usize> {
        let s = s.sound().ok_or("no hay nada dibujado")?;
        self.put_shape(l, i, s.bbox().map(|v| v as f64 * 4. / 3.), &Shape::new("rect"), Some(&s))
    }
    fn put_shape(&mut self, l: &mut Workbook, i: usize, [x, y, w, h]: [f64; 4], shape: &Shape, ink: Option<&ooxml::ink::Stroke>) -> R<usize> {
        if self.is_csv() {
            return Err("Un CSV no guarda formas: guárdalo como Excel u ODS".into());
        }
        let sheet = l.sheets.get(i).cloned().ok_or("No existe esa hoja")?;
        if sheet.forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        if sheet.objects.len() >= 5000 {
            return Err("Ya hay demasiados objetos en la hoja".into());
        }
        // A line may go straight across or down.
        let least = if shape.line || ink.is_some() { 0. } else { 1. };
        let (w, h) = (w.max(least), h.max(least));
        let ends = |[x, y, w, h]: [f64; 4]| (point(&sheet, x, y), point(&sheet, x.max(0.) + w, y.max(0.) + h));
        let (from, to) = ends([x, y, w, h]);
        // Other cells are said of a shape on its side.
        let side = ooxml::on_its_side(shape.rotation.into());
        let place = Anchor::TwoCell(from, to).lying(&sheet, crate::objects_many::Hold::Cells, side);
        self.theme_for(shape.every_color())?;
        // Bent letters bring their own look.
        let next = if shape.warp.is_none() && ink.is_none() { self.usual_shape(shape) } else { None };
        let theme = l.styles.theme.clone();
        self.whole(l, (i, Range::single(from.row, from.col)), |s, l| {
            s.package.refresh();
            let q = &mut s.package;
            let drawing = match q.relationships(&s.parts[i]).values().find(|r| r.kind == "drawing" && !r.external).map(|r| r.target.clone()) {
                Some(d) => d,
                None => {
                    let d = (1..).map(|k| format!("xl/drawings/drawing{k}.xml")).find(|p| !q.exists(p)).unwrap_or_default();
                    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>");
                    let rel = add_part(q, &s.parts[i], &d, b.into_bytes(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").map_err(err)?;
                    s.k[i].drawing = Some(rel);
                    d
                }
            };
            let mut painted = None;
            let n = edit(q, &drawing, |a| {
                let mut id = 1;
                a.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let cell = |k: &str, p: &crate::Point| format!("<xdr:{k}><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:{k}>", p.col, (p.dx * EMU) as i64, p.row, (p.dy * EMU) as i64);
                let mut e = a.from_text(&format!(
                    "<xdr:twoCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\">{}{}{}<xdr:clientData/></xdr:twoCellAnchor>",
                    cell("from", &from),
                    cell("to", &to),
                    ink.map_or_else(|| shape.xml(id, &ooxml::numbered("Forma", id), (w, h)), |s| ink_xml(s, id))
                ));
                if side {
                    crate::objects_many::put_anchor(a, &mut e, &place, &sheet, None);
                }
                if let (Some(next), Some(x)) = (&next, crate::equations::held_mut(&mut e, |e| e.is("sp") || e.is("cxnSp"))) {
                    next.put(a, x);
                    next.put_letters(a, x);
                    painted = Some(Shape::read(&x.to_node(), &theme));
                }
                if painted.is_none() && (shape.opacity != (1., 1.) || shape.dash.is_some() || ink.is_some()) {
                    painted = crate::equations::held(&e, |e| e.is("sp") || e.is("cxnSp")).map(|x| Shape::read(&x.to_node(), &theme));
                }
                a.root.children.push(Child::E(e));
                Ok(a.root.elems().count() - 1)
            })
            .map_err(err)?;
            // As it will be read from the file.
            let written = shape.text_written().filter(|_| !shape.line);
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.objects.push(Object { anchor: place, content: Content::Shape(painted.unwrap_or_else(|| Shape { written, fill: shape.fill.map(plain), border: shape.border.map(plain), color: plain(shape.color), ..shape.clone() }).into()), n, art: false, hidden: false });
            Ok(h.objects.len() - 1)
        })
    }
    /// How the theme says that new ones like this are.
    fn usual_shape(&mut self, s: &Shape) -> Option<Next> {
        let b = self.theme_part()?;
        Next::of_part(&b, if s.line { Kind::Line } else if s.text_box { Kind::Text } else { Kind::Shape })
    }
    /// The next shapes, lines or text boxes will look like this one. Tells which of them.
    pub fn make_usual(&mut self, l: &mut Workbook, i: usize, k: usize) -> R<Kind> {
        const BAD: &str = "Eso no es una forma";
        let n = l.sheets.get(i).and_then(|h| h.objects.get(k)).filter(|o| matches!(o.content, Content::Shape(_))).ok_or(BAD)?.n;
        let d = self.drawing(i).ok_or(BAD)?;
        self.package.refresh();
        let mut t = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let shape = anchor(&mut t, n).and_then(|e| crate::equations::held(e, |e| e.is("sp") || e.is("cxnSp")).cloned()).ok_or(BAD)?;
        self.with_theme()?;
        self.whole(l, (i, Range::single(0, 0)), |s, _| {
            let from = s.workbook_part.clone();
            let part = s.package.relationships(&from).into_values().find(|r| r.kind == "theme" && !r.external).ok_or("el tema está dañado")?.target;
            edit(&mut s.package, &part, |t| Ok(ooxml::theme::next::remember(t, &shape, None))).map_err(err)?.ok_or("el tema está dañado")?;
            Ok(Kind::of(&shape))
        })
    }
    /// Changes the text and the look of a shape. What stays the same is left as it was in the file.
    pub fn change_shape(&mut self, l: &mut Workbook, i: usize, k: usize, new: &Shape) -> R<()> {
        let old = match l.sheets.get(i).and_then(|h| h.objects.get(k)).map(|o| &o.content) {
            Some(Content::Shape(s)) => s.clone(),
            _ => return Err("Eso no es una forma".into()),
        };
        let theme = l.styles.theme.clone();
        self.theme_for(new.every_color())?;
        self.touch_object(l, i, k, |a, n, h| {
            let e = anchor(a, n)?;
            let mut x = crate::equations::held(e, |e| e.is("sp") || e.is("cxnSp"))?.clone();
            let sp = x.child_mut("spPr")?;
            let put = |a: &mut Tree, sp: &mut Elem, names: &[&str], xml: String| {
                sp.children.retain(|c| !matches!(c, Child::E(e) if names.contains(&e.local())));
                let e = a.from_text(&xml);
                insert(sp, e, ORDER);
            };
            if let (Outline::Preset(p, _), Outline::Preset(q, _)) = (&old.outline, &new.outline) {
                if p != q {
                    put(a, sp, &["prstGeom"], new.geometry());
                }
            }
            if old.fill != new.fill || old.opacity.0 != new.opacity.0 && new.fill.is_some() && !see_through(a, Some(sp), new.opacity.0) {
                put(a, sp, &["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"], new.inside());
            }
            let line = |s: &Shape| (s.border, s.opacity.1, s.width, s.heads, s.dash);
            if line(&old) != line(new) {
                // The same colour stays as it was said.
                let same = old.border == new.border && new.border.is_some();
                let done = !same || old.opacity.1 == new.opacity.1 || see_through(a, sp.child_mut("ln"), new.opacity.1);
                let was = Shape { opacity: if done && same { new.opacity } else { old.opacity }, ..Shape::clone(&old) };
                match sp.child_mut("ln").filter(|l| l.child("noFill").is_none() || new.border.is_none()) {
                    Some(ln) => put_line(a, ln, &was, new),
                    None => put(a, sp, &["ln"], new.stroke()),
                }
            }
            let letters = |s: &Shape| (s.text.clone(), s.color, s.size, s.bold, s.italic, s.across, s.down, s.warp.clone());
            if old.text != new.text {
                crate::linked_text::unlink(&mut x);
            }
            if letters(&old) != letters(new) && !new.line && !crate::shape_text::change(a, &mut x, &old, new) {
                let mut body = a.from_text(&new.body());
                // WordArt stays bent, and turned letters turned.
                let was = x.child("txBody").and_then(|t| t.child("bodyPr")).cloned();
                if let Some(b) = body.child_mut("bodyPr") {
                    for k in ["rot", "vert", "upright"] {
                        if let Some(v) = was.as_ref().and_then(|w| w.attr(k)) {
                            b.set_attr(k, &v);
                        }
                    }
                }
                let warp = was.and_then(|b| b.child("prstTxWarp").cloned()).filter(|_| new.warp.as_ref().map(|w| &w.preset) == old.warp.as_ref().map(|w| &w.preset));
                if let (Some(w), Some(b)) = (warp, body.child_mut("bodyPr")) {
                    b.remove("prstTxWarp");
                    b.children.insert(0, Child::E(w));
                }
                x.children.retain(|c| !matches!(c, Child::E(e) if e.is("txBody")));
                insert(&mut x, body, &["nvSpPr", "spPr", "style", "txBody", "extLst"]);
            }
            let read = Shape::read(&x.to_node(), &theme).linked_as(&old);
            let e = anchor(a, n)?;
            *crate::equations::held_mut(e, |e| e.is("sp") || e.is("cxnSp"))? = x;
            h.objects.get_mut(k)?.content = Content::Shape(read.into());
            Some(())
        })
    }
    /// Turns a shape or a picture about its centre, clockwise: that many degrees from the way it
    /// stands level.
    pub fn turn_shape(&mut self, l: &mut Workbook, i: usize, k: usize, degrees: f32) -> R<()> {
        l.sheets.get(i).and_then(|h| h.objects.get(k)).filter(|o| o.content.turn().is_some()).ok_or("este objeto no se puede cambiar")?;
        self.stand_shapes(l, i, &[(k, degrees, None, None)])
    }
    /// How much some objects are turned, and if it is said, over which sides before and in which box
    /// of the sheet: the drawing is read once for all.
    #[allow(clippy::type_complexity)]
    pub(crate) fn stand_shapes(&mut self, l: &mut Workbook, i: usize, to: &[(usize, f32, Option<(bool, bool)>, Option<[f64; 4]>)]) -> R<()> {
        if to.iter().any(|x| !x.1.is_finite()) {
            return Err("Escribe un número".into());
        }
        self.touch_drawing(l, i, |t, h| to.iter().try_for_each(|x| stand(t, h, *x).ok_or("este objeto no se puede cambiar".into())))
    }
}
fn stand(t: &mut ooxml::tree::Tree, h: &mut crate::Sheet, (k, degrees, flip, to): (usize, f32, Option<(bool, bool)>, Option<[f64; 4]>)) -> Option<()> {
    let turn = degrees.rem_euclid(360.);
    let mut o = h.objects.get(k).filter(|o| o.content.turns_with_others())?.clone();
    let n = o.n;
    if let Some(to) = to {
        crate::objects_many::set_box(t, n, h, &mut o, to)?;
    }
    let drawn = |e: &Elem| crate::objects_many::is_drawn(e);
    let mut e = std::mem::replace(anchor(t, n)?, Elem::new(0, ""));
    let done = crate::equations::held_mut(&mut e, drawn).and_then(|x| {
        let f = crate::objects_many::frame_of(t, x)?;
        match (turn * 60_000.).round() as i64 {
            0 => f.remove_attr("rot"),
            r => f.set_attr("rot", &r.to_string()),
        }
        if let Some(flip) = flip {
            for (k, on) in [("flipH", flip.0), ("flipV", flip.1)] {
                if on { f.set_attr(k, "1") } else { f.remove_attr(k) }
            }
        }
        Some(())
    });
    // Turned, only between two cells do the others put it in the same place.
    if done.is_some() && !e.is("twoCellAnchor") {
        crate::objects_many::put_anchor(t, &mut e, &o.anchor, h, None);
    }
    *anchor(t, n)? = e;
    done?;
    // The cells it says are others when it is left on its side.
    let at = crate::objects::bbox(h, &o.anchor);
    crate::objects_many::set_box(t, n, h, &mut o, at)?;
    o.content = match o.content {
        Content::Shape(s) => Content::Shape(Shape { rotation: turn, flip: flip.unwrap_or(s.flip), ..*s }.into()),
        Content::Image(p) => Content::Image(crate::Picture { turn, flip: flip.unwrap_or(p.flip), ..p }),
        Content::Group(g) => Content::Group(crate::Group { turn: Some(turn), flip: flip.unwrap_or(g.flip), ..crate::Group::clone(&g) }.into()),
        _ => return None,
    };
    h.objects[k] = o;
    Some(())
}

#[cfg(test)]
#[path = "shape_looks_tests.rs"]
mod looks_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn shape(l: &Workbook, k: usize) -> Shape {
        match &l.sheets[0].objects[k].content {
            Content::Shape(s) => (**s).clone(),
            x => panic!("{x:?}"),
        }
    }
    #[test]
    fn one_can_be_the_usual() {
        let (mut l, mut e) = workbook(&["1"]);
        let at = [10., 10., 80., 40.];
        let one = e.insert_shape(&mut l, 0, at, &Shape { fill: Some(101 << 24 | 0xED7D31), size: 20., bold: true, text: "a".into(), ..Shape::new("rect") }).unwrap();
        assert_eq!(e.make_usual(&mut l, 0, one).unwrap(), Kind::Shape);
        let two = e.insert_shape(&mut l, 0, at, &Shape::new("ellipse")).unwrap();
        let of = |l: &Workbook, k: usize| match &l.sheets[0].objects[k].content {
            Content::Shape(s) => (**s).clone(),
            _ => panic!(),
        };
        let s = of(&l, two);
        assert_eq!((s.fill, s.size, s.bold), (Some(0xED7D31), 20., true));
        let frame = e.insert_shape(&mut l, 0, at, &Shape { text_box: true, ..Shape::new("rect") }).unwrap();
        assert_ne!(of(&l, frame).fill, s.fill);
        let b = e.bytes(&l).unwrap();
        testdir::package::check("usual shape", &b);
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
        assert!(x.matches("schemeClr val=\"accent2\"").count() == 2 && x.contains("txBox=\"1\""), "{x}");
        // Undone, the next ones are as they were.
        for _ in 0..3 {
            e.undo(&mut l, false);
        }
        let last = e.insert_shape(&mut l, 0, at, &Shape::new("ellipse")).unwrap();
        assert_ne!(of(&l, last).fill, s.fill);
    }
    #[test]
    fn a_line_of_the_width_of_the_theme() {
        let read = |x: &str| Node::read(x.as_bytes()).unwrap();
        let theme = Theme::read(&read("<a:theme><a:lnStyleLst><a:ln w='6350'/><a:ln w='25400'/></a:lnStyleLst></a:theme>"));
        let of = |ln: &str, idx: u8| Shape::read(&read(&format!("<xdr:sp><xdr:spPr><a:prstGeom prst='rect'/>{ln}</xdr:spPr><xdr:style><a:lnRef idx='{idx}'><a:srgbClr val='112233'/></a:lnRef></xdr:style></xdr:sp>")), &theme);
        // In pixels: 2 points, its own, and the usual one if the theme does not say.
        assert_eq!([of("", 2).width, of("<a:ln w='9525'/>", 2).width, of("", 3).width], [8. / 3., 1., 4. / 3.]);
        assert_eq!(of("", 2).border, Some(0x112233));
        // One with no width, as LibreOffice writes them, is thin but it is seen.
        assert_eq!(of("<a:ln w='0'/>", 2).width, 2. / 3.);
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
    }

    #[test]
    fn insert_change_move_and_undo() {
        let (mut l, mut e) = workbook(&["1;2"]);
        let mut s = Shape::new("ellipse");
        s.text = "Uno & dos\nTres".into();
        assert_eq!(e.insert_shape(&mut l, 0, [10., 10., 100., 50.], &s).unwrap(), 0);
        let mut line = Shape::new("straightConnector1");
        line.heads.1 = true;
        e.insert_shape(&mut l, 0, [200., 10., 60., 40.], &line).unwrap();
        let r = reread(&mut e, &l);
        let t = shape(&r, 0);
        assert!(matches!(&t.outline, Outline::Preset(p, _) if p == "ellipse"));
        assert_eq!((t.text.as_str(), t.fill, t.border, t.across, t.down), ("Uno & dos\nTres", Some(0xDDE8F7), Some(0x3A6EA5), Place::Middle, Place::Middle));
        let t = shape(&r, 1);
        assert!(t.line && t.heads == (false, true) && t.fill.is_none());
        let b = crate::objects::bbox(&r.sheets[0], &r.sheets[0].objects[0].anchor);
        assert!((b[0] - 10.).abs() < 0.1 && (b[2] - 100.).abs() < 0.1 && (b[3] - 50.).abs() < 0.1, "{b:?}");

        s.fill = None;
        s.text = "Otra".into();
        s.bold = true;
        e.change_shape(&mut l, 0, 0, &s).unwrap();
        e.move_object(&mut l, 0, 0, [50., 60., 80., 40.]).unwrap();
        let r = reread(&mut e, &l);
        let t = shape(&r, 0);
        assert_eq!((t.text.as_str(), t.fill, t.bold), ("Otra", None, true));
        let b = crate::objects::bbox(&r.sheets[0], &r.sheets[0].objects[0].anchor);
        assert!((b[0] - 50.).abs() < 0.1 && (b[1] - 60.).abs() < 0.1);
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!(shape(&l, 0).text, "Uno & dos\nTres");
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert!(l.sheets[0].objects.is_empty() && reread(&mut e, &l).sheets[0].objects.is_empty());
    }

    #[test]
    fn bent_text() {
        let (mut l, mut e) = workbook(&["1"]);
        let shadow = Shadow { color: 0, alpha: 0.4, offset: (3., 4.) };
        let w = Warp { adjust: vec![("adj1".into(), 9000.)], fill: Some((0xFFD320, 0xFF8000)), outline: Some((0x7F4000, 1.)), shadow: Some(shadow), font: Some("A & B".into()), ..Warp::new("textWave1") };
        let s = Shape { text: "Dos\nlíneas".into(), fill: None, border: None, color: 0xFFD320, size: 36., warp: Some(w.clone()), ..Shape::new("rect") };
        e.insert_shape(&mut l, 0, [10., 10., 200., 80.], &s).unwrap();
        testdir::package::check("fontwork", &e.bytes(&l).unwrap());
        let t = shape(&reread(&mut e, &l), 0);
        let near = |t: &Warp| t.shadow.is_some_and(|s| (s.offset.0 - 3.).abs() < 0.01 && (s.offset.1 - 4.).abs() < 0.01 && s.alpha == 0.4);
        assert!(near(t.warp.as_ref().unwrap()), "{t:?}");
        assert_eq!((t.text.as_str(), t.color, t.size, t.fill, t.border), ("Dos\nlíneas", 0xFFD320, 36., None, None));
        assert_eq!(t.warp.map(|t| Warp { shadow: w.shadow, ..t }), Some(w.clone()));
        // Another text keeps its paint, and another colour is that of all its letters.
        let other = Shape { text: "Otro".into(), ..s.clone() };
        e.change_shape(&mut l, 0, 0, &other).unwrap();
        let t = shape(&reread(&mut e, &l), 0);
        assert_eq!((t.text.as_str(), t.warp.unwrap().fill), ("Otro", w.fill));
        let other = Shape { warp: Some(Warp { fill: Some((0xFF, 0xFF)), ..w }), ..other };
        e.change_shape(&mut l, 0, 0, &other).unwrap();
        let t = shape(&reread(&mut e, &l), 0);
        assert_eq!((t.color, t.warp.map(|w| (w.preset, w.adjust, w.fill))), (0xFF, Some(("textWave1".into(), vec![("adj1".into(), 9000.)], Some((0xFF, 0xFF))))));
    }
    /// WordArt of Excel keeps its text warp when its text changes.
    #[test]
    fn turned_letters() {
        let mut s = Shape::new("rect");
        assert_eq!(s.letters(), (0., false));
        s.rotation = 90.;
        assert_eq!(s.letters(), (90., false));
        // Level in a shape that lies on its side, they have its height for their lines.
        s.upright = true;
        assert_eq!(s.letters(), (0., true));
        (s.upright, s.rotation, s.turn) = (false, 0., 270.);
        assert_eq!(s.letters(), (270., true));
        s.flip.1 = true;
        assert_eq!(s.letters(), (90., true));
    }
    #[test]
    fn wordart_keeps_its_warp() {
        let (mut l, mut e) = workbook(&["1"]);
        let mut s = Shape::new("rect");
        s.text = "Arco".into();
        e.insert_shape(&mut l, 0, [10., 10., 200., 80.], &s).unwrap();
        e.touch_object(&mut l, 0, 0, |a, n, _| {
            let w = a.from_text("<a:prstTxWarp prst=\"textArchUp\"><a:avLst/></a:prstTxWarp>");
            let sp = anchor(a, n)?.elems_mut().find(|e| e.is("sp"))?;
            sp.child_mut("txBody")?.child_mut("bodyPr")?.children.insert(0, Child::E(w));
            Some(())
        })
        .unwrap();
        s.text = "Otro arco".into();
        e.change_shape(&mut l, 0, 0, &s).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
        assert!(x.contains("prstTxWarp prst=\"textArchUp\"") && x.contains("Otro arco"), "{x}");
    }
}

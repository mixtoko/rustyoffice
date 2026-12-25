//! The connectors over the cells and what they are glued to, between `stCxn`/`endCxn` and the shapes and glue points
//! of ODF. How they go is worked out as in the slides.
use super::shapes::{cm, yes, EMU};
use crate::slides::model::{Kind, Line, Link, Rect, Shape};
use crate::slides::{connectors, glue, read_odp, write_odp};
use ooxml::theme::Theme;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;

fn emu(v: f64) -> i64 {
    (v.clamp(-1e7, 1e7) * EMU).round() as i64
}
/// The numbers of the presets that go from one shape to another.
pub fn is_connector(prst: &str) -> bool {
    prst.starts_with("bentConnector") || prst.starts_with("curvedConnector")
}

// ---------- To ODF ----------

/// The shapes of a drawing that some line is glued to, by their number, and the lines.
#[derive(Default)]
pub struct Glued {
    shapes: HashMap<u32, Shape>,
    /// What the ends of the lines say, and what that is in ODF.
    lines: HashMap<[End; 2], Link>,
    /// The ones that have been named: two shapes of a damaged file can have the same number.
    done: std::cell::RefCell<std::collections::HashSet<u32>>,
    /// To tell them from those of other sheets.
    sheet: usize,
}
type End = Option<(u32, u32)>;
/// What the ends of a line are glued to.
fn said(x: &Node) -> [End; 2] {
    let c = x.path(&["nvCxnSpPr", "cNvCxnSpPr"]);
    ["stCxn", "endCxn"].map(|k| c.and_then(|c| c.child(k)).and_then(|e| Some((e.num("id")?, e.num("idx").unwrap_or(0)))))
}
fn number(x: &Node) -> Option<u32> {
    x.children.iter().find(|e| e.name.starts_with("nv"))?.child("cNvPr")?.num("id")
}
fn preset(x: &Node) -> &str {
    x.path(&["spPr", "prstGeom"]).and_then(|g| g.attr("prst")).unwrap_or("rect")
}
fn line(width: Option<f64>) -> Option<Line> {
    width.map(|w| Line { color: Some(crate::slides::model::Color::from_rgb(0)), width: emu(w), dash: Default::default(), begin: None, end: None, heads: Default::default(), cap: None, join: None, double: false })
}
impl Glued {
    pub fn read(n: &Node, theme: &Theme, sheet: usize) -> Glued {
        let mut o = Glued { sheet, ..Default::default() };
        let mut v: Vec<Shape> = vec![];
        fn look(n: &Node, theme: &Theme, v: &mut Vec<Shape>) {
            for x in &n.children {
                let kind = match &*x.name {
                    "cxnSp" => Kind::Connector(preset(x).into()),
                    "sp" | "pic" | "graphicFrame" => Kind::Geom { prst: if x.is("sp") { preset(x).into() } else { "rect".into() }, aj: vec![] },
                    _ if matches!(&*x.name, "grpSp" | "AlternateContent" | "Choice") || x.name.ends_with("Anchor") => {
                        look(x, theme, v);
                        continue;
                    }
                    _ => continue,
                };
                let mut s = Shape::fresh(kind);
                s.id = number(x);
                let f = x.path(&["spPr", "xfrm"]);
                (s.bbox.fh, s.bbox.fv) = (yes(f, "flipH"), yes(f, "flipV"));
                if x.is("cxnSp") {
                    let [begin, end] = said(x);
                    s.link = Some(Link { begin, end }).filter(|l| l.begin.is_some() || l.end.is_some());
                } else if x.is("sp") {
                    s.line = line(super::shapes::outline(x, theme));
                }
                v.push(s);
            }
        }
        look(n, theme, &mut v);
        if v.iter().all(|s| s.link.is_none()) {
            return o;
        }
        let said: Vec<_> = v.iter().map(|s| s.link.map(|l| [l.begin, l.end])).collect();
        glue::from_sites(&mut v);
        let mut named = std::collections::HashSet::new();
        for (s, said) in v.iter_mut().zip(said) {
            if let (Some(said), Some(l)) = (said, s.link.take()) {
                named.extend([l.begin, l.end].into_iter().flatten().map(|e| e.0));
                o.lines.insert(said, l);
            }
        }
        for s in v {
            if let Some(id) = s.id.filter(|id| named.contains(id) && !matches!(s.kind, Kind::Connector(_))) {
                o.shapes.entry(id).or_insert(s);
            }
        }
        o
    }
    /// What a shape says to have lines glued: its attributes, and its own points.
    pub fn named(&self, x: Option<&Node>) -> (String, String) {
        let Some(s) = x.and_then(number).and_then(|id| self.shapes.get(&id)) else { return Default::default() };
        let id = s.id.unwrap_or(0);
        if !self.done.borrow_mut().insert(id) {
            return Default::default();
        }
        let id = self.id(id);
        (format!(" xml:id=\"{id}\" draw:id=\"{id}\""), glue::write(s))
    }
    /// Its outline, with those points.
    pub fn in_geometry(&self, x: &Node, geometry: String) -> String {
        match number(x).and_then(|id| self.shapes.get(&id)) {
            Some(s) => glue::in_geometry(s, geometry),
            None => geometry,
        }
    }
    fn id(&self, n: u32) -> String {
        format!("sh{}n{n}", self.sheet)
    }
    /// The `draw:connector` of a line, but for its text. `None` if it can be a `draw:line`. `x`, `y`, `w`, `h` in points.
    pub fn connector(&self, x: &Node, who: &str, (px, py): (f64, f64), (w, h): (f64, f64), rot: f64) -> Option<String> {
        let link = self.lines.get(&said(x)).copied().unwrap_or_default();
        let there = |e: Option<(u32, u32)>| e.filter(|e| self.shapes.contains_key(&e.0));
        let link = Link { begin: there(link.begin), end: there(link.end) };
        let prst = preset(x);
        let glued = link.begin.is_some() || link.end.is_some();
        if !x.is("cxnSp") || !glued && !is_connector(prst) {
            return None;
        }
        let mut s = Shape::fresh(Kind::Connector(prst.into()));
        let f = x.path(&["spPr", "xfrm"]);
        s.bbox = Rect { x: emu(px), y: emu(py), w: emu(w), h: emu(h), rot, fh: yes(f, "flipH"), fv: yes(f, "flipV") };
        s.link = glued.then_some(link);
        let v: Vec<String> = x.path(&["spPr", "prstGeom", "avLst"]).into_iter().flat_map(|l| l.all_items("gd")).take(3).filter_map(|g| g.attr("fmla")?.strip_prefix("val ")?.trim().parse::<i64>().ok()).map(|v| v.to_string()).collect();
        if !v.is_empty() && !prst.ends_with('2') {
            s.extras.push((if prst.ends_with('3') { "bend" } else { "bends" }.into(), v.join(",")));
        }
        let lines = [link.begin, link.end].map(|e| e.and_then(|e| self.shapes.get(&e.0)).map_or(0., connectors::out_of));
        let kind = if prst.starts_with("bent") { "standard" } else if prst.starts_with("curved") { "curve" } else { "line" };
        let mut o = format!("<draw:connector {who} draw:type=\"{kind}\"{}{}", connectors::written_skew(&s, lines), connectors::route(&s));
        for (k, l) in [("start", link.begin), ("end", link.end)] {
            let Some((id, idx)) = l else { continue };
            let _ = write!(o, " draw:{k}-shape=\"{}\"", self.id(id));
            if let Some(g) = write_odp::odf_point(idx) {
                let _ = write!(o, " draw:{k}-glue-point=\"{g}\"");
            }
        }
        let (a, b) = s.bbox.ends();
        let _ = write!(o, " svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\"><text:p/></draw:connector>", cm(a.0 / EMU), cm(a.1 / EMU), cm(b.0 / EMU), cm(b.1 / EMU));
        Some(o)
    }
}

// ---------- From ODF ----------

/// What an object of an ODS says to be joined to others.
pub struct Joint {
    id: String,
    ends: [String; 2],
    shape: Shape,
}
impl Joint {
    pub fn is_connector(&self) -> bool {
        matches!(self.shape.kind, Kind::Connector(_))
    }
}
/// `xml`: the shape as it goes to the XLSX, if it is one. `width`: that of its line, in points.
pub fn read(m: &Node, xml: Option<&str>, width: Option<f64>) -> Option<Box<Joint>> {
    let id: String = m.attr("id").unwrap_or("").chars().take(200).collect();
    if !m.is("connector") {
        if id.is_empty() {
            return None;
        }
        let of = |k: &str| xml.and_then(|x| x.split_once(k)).and_then(|x| x.1.split('"').next());
        let mut shape = Shape::fresh(Kind::Geom { prst: of("prstGeom prst=\"").unwrap_or("rect").into(), aj: vec![] });
        (shape.bbox.fh, shape.bbox.fv) = (of("flipH=\"").is_some(), of("flipV=\"").is_some());
        shape.line = line(width);
        shape.glue = glue::points(m.all_items("glue-point").map(|g| [g.attr("id"), g.attr("x"), g.attr("y")]));
        return Some(Box::new(Joint { id, ends: Default::default(), shape }));
    }
    let kind = match m.attr("type") {
        Some("line" | "lines") => "straightConnector1",
        Some("curve") => "curvedConnector3",
        _ => "bentConnector3",
    };
    let mut shape = Shape::fresh(Kind::Connector(kind.into()));
    let v = |k: &str| m.attr(k).and_then(super::points).map_or(0, emu);
    let (a, b) = ((v("x1"), v("y1")), (v("x2"), v("y2")));
    shape.bbox = Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 };
    if let Some(r) = m.attr("ro:route").or(m.attr("route")) {
        connectors::follow(&mut shape, r);
    }
    connectors::said(&mut shape, m.attr("line-skew").unwrap_or(""), m.attr("d").unwrap_or(""));
    let ends = ["start-shape", "end-shape"].map(|k| m.attr(k).unwrap_or("").chars().take(200).collect::<String>());
    let point = |n: usize, k: &str| (!ends[n].is_empty()).then(|| (0, read_odp::connection(m.attr(k))));
    shape.link = Some(Link { begin: point(0, "start-glue-point"), end: point(1, "end-glue-point") }).filter(|l| l.begin.is_some() || l.end.is_some());
    Some(Box::new(Joint { id, ends, shape }))
}
/// A shape of a sheet, for its connectors: its box in points of the sheet and in degrees, and what it says.
pub struct Placed<'a> {
    pub at: [f64; 4],
    pub turn: f64,
    pub flip: (bool, bool),
    pub joint: Option<&'a Joint>,
    /// The one it will have in the drawing.
    pub number: u32,
}
/// How a connector is in the XLSX.
pub struct Way {
    pub at: [f64; 4],
    pub turn: f64,
    /// `xfrm` with its flips, without its place, and its geometry.
    turned: String,
    geometry: String,
    ends: String,
}
/// How the connectors go, once everything has its place and its number: one for each that has something to say.
pub fn settle(all: &[Placed]) -> Vec<Option<Way>> {
    let is = |p: &Placed| p.joint.is_some_and(Joint::is_connector);
    if !all.iter().any(is) {
        return vec![];
    }
    let mut names: HashMap<&str, u32> = HashMap::new();
    for p in all {
        if let Some(j) = p.joint.filter(|j| !j.id.is_empty()) {
            names.entry(&j.id).or_insert(p.number);
        }
    }
    let mut v: Vec<Shape> = all
        .iter()
        .map(|p| {
            let Some(j) = p.joint else { return Shape::fresh(Kind::Connector(String::new())) };
            let mut s = j.shape.clone();
            s.id = Some(p.number);
            if is(p) {
                // Its place may be that of a cell: its ends come from it.
                (s.bbox.x, s.bbox.y) = (s.bbox.x + emu(p.at[0]), s.bbox.y + emu(p.at[1]));
                s.link = s.link.and_then(|l| {
                    let end = |k: usize, e: Option<(u32, u32)>| Some((*names.get(&*j.ends[k])?, e?.1));
                    Some(Link { begin: end(0, l.begin), end: end(1, l.end) }).filter(|l| l.begin.is_some() || l.end.is_some())
                });
            } else {
                let [x, y, w, h] = p.at.map(emu);
                s.bbox = Rect { x, y, w, h, rot: p.turn, fh: s.bbox.fh || p.flip.0, fv: s.bbox.fv || p.flip.1 };
            }
            s
        })
        .collect();
    read_odp::resolve_links(&mut v);
    let by: HashMap<u32, &Shape> = v.iter().filter(|s| !matches!(s.kind, Kind::Connector(_))).filter_map(|s| Some((s.id?, s))).collect();
    let way = |(p, s): (&Placed, &Shape)| {
        let Kind::Connector(prst) = &s.kind else { return None };
        if !is(p) {
            return None;
        }
        let b = s.bbox;
        let get = |k: &str| s.extras.iter().find(|e| e.0 == k).map(|e| &*e.1);
        let adj = get("bend").or(get("bends")).unwrap_or("");
        let adj: String = adj.split(',').filter_map(|v| v.parse::<i64>().ok()).enumerate().map(|(k, v)| format!("<a:gd name=\"adj{}\" fmla=\"val {v}\"/>", k + 1)).collect();
        let rot = (b.rot.rem_euclid(360.) * 60_000.).round() as i64;
        let mut turned = String::from("<a:xfrm");
        for (k, v) in [("rot", rot), ("flipH", b.fh as i64), ("flipV", b.fv as i64)] {
            if v != 0 {
                let _ = write!(turned, " {k}=\"{v}\"");
            }
        }
        let geometry = format!("<a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{prst}\"><a:avLst>{adj}</a:avLst></a:prstGeom>", b.w, b.h);
        let mut ends = String::new();
        for (k, e) in [("stCxn", s.link.and_then(|l| l.begin)), ("endCxn", s.link.and_then(|l| l.end))] {
            // At a point that has no number in an XLSX, it goes on being where it is, by itself.
            if let Some((id, site)) = e.and_then(|(id, idx)| Some((id, by.get(&id).map_or(Some(idx % 4), |t| glue::exact_site(t, idx))?))) {
                let _ = write!(ends, "<a:{k} id=\"{id}\" idx=\"{site}\"/>");
            }
        }
        Some(Way { at: [b.x, b.y, b.w, b.h].map(|v| v as f64 / EMU), turn: b.rot, turned, geometry, ends })
    };
    all.iter().zip(&v).map(way).collect()
}
impl Way {
    /// Its XML, from the one it had, with its corner at `x`, `y`: in a group it is told from the same place as that of the group.
    pub fn put(&self, xml: &str, (x, y): (f64, f64)) -> String {
        let (Some(a), Some(b)) = (xml.find("<a:xfrm"), xml.find("</a:prstGeom>")) else { return xml.into() };
        let o = format!("{}{}><a:off x=\"{}\" y=\"{}\"/>{}{}", &xml[..a], self.turned, emu(x), emu(y), self.geometry, &xml[b + "</a:prstGeom>".len()..]);
        if self.ends.is_empty() { o } else { o.replacen("<xdr:cNvCxnSpPr/>", &format!("<xdr:cNvCxnSpPr>{}</xdr:cNvCxnSpPr>", self.ends), 1) }
    }
}

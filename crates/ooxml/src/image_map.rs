//! Image maps: areas of a picture that lead somewhere, each to its own place. HTML and ODF have them
//! and OOXML does not, so in DOCX and PPTX they go in an extension of our own of the properties of
//! the picture, which Office skips. An area is where it is of the box of the picture, from 0 to 1.
use crate::tree::{escape, insert, Child, Elem, Tree};
use crate::xml::Node;
use std::fmt::Write as _;
use std::sync::Arc;

/// Most areas of a picture, and corners of one of them.
pub const MAX_AREAS: usize = 500;
pub const MAX_POINTS: usize = 1_000;
const MAX_TEXT: usize = 2_000;
/// Uri of the extension and namespace of what it has.
const URI: &str = crate::chart::ODF_URI;
/// Rectangles one that is not a rectangle becomes, for what only knows them: at most, and the
/// height that is not worth cutting.
const STRIPS: f32 = 16.;
const STRIP: f32 = 6.;
const MAX_LINKS: usize = 10_000;
pub const LOST: &str = "Hay zonas con enlace en alguna imagen que no se conservan: son demasiadas o no se entienden.";

#[derive(Clone, Debug, PartialEq)]
pub enum Zone {
    /// Left, top, width and height.
    Rect([f32; 4]),
    /// Centre and radius; this one is a part of the width.
    Circle([f32; 3]),
    Polygon(Vec<[f32; 2]>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub zone: Zone,
    /// As ODF has it: an address, or `#` and a bookmark or a slide.
    pub href: String,
    pub name: String,
    pub title: String,
    pub description: String,
    /// It is there, but leads nowhere.
    pub off: bool,
}
impl Area {
    pub fn new(zone: Zone, href: &str) -> Area {
        Area { zone, href: href.into(), name: String::new(), title: String::new(), description: String::new(), off: false }
    }
    fn tidy(mut self) -> Option<Area> {
        for s in [&mut self.href, &mut self.name, &mut self.title, &mut self.description] {
            if s.len() > MAX_TEXT || s.chars().any(char::is_control) {
                *s = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_TEXT).collect();
            }
        }
        let fine = |v: &[f32]| v.iter().all(|x| x.is_finite() && x.abs() < 1e4);
        let ok = match &self.zone {
            Zone::Rect(r) => fine(r) && r[2] > 0. && r[3] > 0.,
            Zone::Circle(c) => fine(c) && c[2] > 0.,
            Zone::Polygon(p) => p.len() > 2 && p.len() <= MAX_POINTS && p.iter().all(|p| fine(p)),
        };
        ok.then_some(self)
    }
    /// Its corners in a box of that size; those of a circle, enough to look round.
    pub fn outline(&self, w: f32, h: f32) -> Vec<[f32; 2]> {
        match &self.zone {
            Zone::Rect([x, y, a, b]) => vec![[x * w, y * h], [(x + a) * w, y * h], [(x + a) * w, (y + b) * h], [x * w, (y + b) * h]],
            Zone::Circle([x, y, r]) => (0..32).map(|i| (i as f32 / 32. * std::f32::consts::TAU).sin_cos()).map(|(s, c)| [x * w + r * w * c, y * h + r * w * s]).collect(),
            Zone::Polygon(p) => p.iter().map(|p| [p[0] * w, p[1] * h]).collect(),
        }
    }
}

/// The first area at a place is the one that counts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImageMap(pub Vec<Area>);

impl ImageMap {
    /// Without what cannot be, and whether it had too many.
    pub fn tidy(v: impl IntoIterator<Item = Area>) -> (ImageMap, bool) {
        let mut v = v.into_iter().filter_map(Area::tidy);
        let kept: Vec<Area> = v.by_ref().take(MAX_AREAS).collect();
        (ImageMap(kept), v.next().is_some())
    }
    /// What the properties of a picture (`docPr` or `cNvPr`) say of it.
    pub fn read(props: &Node) -> Option<ImageMap> {
        let map = props.child("extLst")?.all_items("ext").filter(|e| e.attr("uri") == Some(URI)).find_map(|e| e.child("map"))?;
        ImageMap::of(map.all_items("area").take(MAX_AREAS).map(|a| move |k: &str| a.attr(k).map(String::from)))
    }
    /// The same, given how to look for the attributes of each `ro:area`.
    pub fn of<F: Fn(&str) -> Option<String>>(areas: impl Iterator<Item = F>) -> Option<ImageMap> {
        let one = |get: F| {
            let v: Vec<f32> = get("at")?.split([',', ' ']).filter(|s| !s.is_empty()).take(2 * MAX_POINTS + 2).map(|n| n.parse().ok()).collect::<Option<_>>()?;
            let zone = match (get("kind")?.as_str(), &v[..]) {
                ("rect", &[x, y, w, h]) => Zone::Rect([x, y, w, h]),
                ("circle", &[x, y, r]) => Zone::Circle([x, y, r]),
                ("polygon", v) => Zone::Polygon(v.chunks_exact(2).map(|p| [p[0], p[1]]).collect()),
                _ => return None,
            };
            let text = |k: &str| get(k).unwrap_or_default();
            Some(Area { zone, href: text("href"), name: text("name"), title: text("title"), description: text("descr"), off: get("off").as_deref() == Some("1") })
        };
        Some(ImageMap::tidy(areas.filter_map(one)).0).filter(|m| !m.0.is_empty())
    }
    /// The extension for the properties of a picture, with that prefix for DrawingML.
    fn ext(&self, a: &str) -> String {
        let mut o = format!("<{a}ext uri=\"{URI}\"><ro:map xmlns:ro=\"{URI}\">");
        for x in &self.0 {
            let (kind, at) = match &x.zone {
                Zone::Rect(v) => ("rect", v.to_vec()),
                Zone::Circle(v) => ("circle", v.to_vec()),
                Zone::Polygon(p) => ("polygon", p.concat()),
            };
            let at = at.iter().map(|v| ((*v as f64 * 1e6).round() / 1e6).to_string()).collect::<Vec<_>>().join(",");
            let _ = write!(o, "<ro:area kind=\"{kind}\" at=\"{at}\"");
            for (k, v) in [("href", &x.href), ("name", &x.name), ("title", &x.title), ("descr", &x.description)] {
                if !v.is_empty() {
                    let _ = write!(o, " {k}=\"{}\"", escape(v));
                }
            }
            o.push_str(if x.off { " off=\"1\"/>" } else { "/>" });
        }
        o + &format!("</ro:map></{a}ext>")
    }
    /// Its extension alone, or nothing.
    pub fn one(&self) -> String {
        if self.0.is_empty() { String::new() } else { self.ext("a:") }
    }
    /// The whole `a:extLst`, or nothing.
    pub fn ext_list(&self) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        format!("<a:extLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{}</a:extLst>", self.ext("a:"))
    }
    /// Of the properties of a picture that is being edited.
    pub fn of_elem(props: &Elem) -> Option<ImageMap> {
        let list = props.child("extLst")?;
        let map = list.elems().filter(|e| e.is("ext") && e.attr("uri").as_deref() == Some(URI)).find_map(|e| e.child("map"))?;
        ImageMap::of(map.elems().filter(|e| e.is("area")).take(MAX_AREAS).map(|a| move |k: &str| a.attr(k)))
    }
    /// Leaves it in them, in place of the one there was.
    pub fn put(&self, x: &mut Tree, props: &mut Elem) {
        if let Some(l) = props.child_mut("extLst") {
            l.children.retain(|c| !matches!(c, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(URI) && e.child("map").is_some()));
            if l.elems().next().is_none() {
                props.remove("extLst");
            }
        }
        if self.0.is_empty() {
            return;
        }
        if let Some(l) = props.child_mut("extLst") {
            let pre = if l.prefix().is_empty() { String::new() } else { format!("{}:", l.prefix()) };
            let e = x.from_text(&self.ext(&pre));
            l.children.push(Child::E(e));
        } else {
            let e = x.from_text(&self.ext_list());
            insert(props, e, &["hlinkClick", "hlinkHover", "extLst"]);
        }
    }
    /// Where each address is reached in a box of that size, turned by so many degrees over its centre
    /// and mirrored before that. In the order to look: the first at a place counts.
    /// All the pieces of one area share its address, and a picture has no more than `MAX_LINKS` pieces.
    pub fn links(&self, w: f32, h: f32, turn: f32, flip: [bool; 2]) -> Vec<([f32; 4], Arc<str>)> {
        let mut o = vec![];
        if !(w > 0. && h > 0. && turn.is_finite()) {
            return o;
        }
        let (s, c) = turn.to_radians().sin_cos();
        for a in self.0.iter().filter(|a| !a.off && !a.href.is_empty()) {
            if o.len() >= MAX_LINKS {
                break;
            }
            let to: Arc<str> = a.href.as_str().into();
            // What is out of the picture is not seen.
            let mut p = a.outline(w, h);
            for q in &mut p {
                let (x, y) = (q[0].clamp(0., w) - w / 2., q[1].clamp(0., h) - h / 2.);
                let (x, y) = (if flip[0] { -x } else { x }, if flip[1] { -y } else { y });
                *q = [w / 2. + x * c - y * s, h / 2. + x * s + y * c];
            }
            let side = |k: usize, f: fn(f32, f32) -> f32, z: f32| p.iter().map(|q| q[k]).fold(z, f);
            let (x0, x1) = (side(0, f32::min, f32::MAX), side(0, f32::max, f32::MIN));
            let (y0, y1) = (side(1, f32::min, f32::MAX), side(1, f32::max, f32::MIN));
            if x1 - x0 < 0.1 || y1 - y0 < 0.1 {
                continue;
            }
            if matches!(a.zone, Zone::Rect(_)) && (turn % 90.).abs() < 0.01 {
                o.push(([x0, y0, x1 - x0, y1 - y0], to));
                continue;
            }
            let n = ((y1 - y0) / STRIP).ceil().clamp(1., STRIPS);
            let step = (y1 - y0) / n;
            for i in 0..n as usize {
                let top = y0 + i as f32 * step;
                let y = top + step / 2.;
                let mut cuts: Vec<f32> = p.iter().zip(p.iter().cycle().skip(1)).filter(|(a, b)| (a[1] <= y) != (b[1] <= y)).map(|(a, b)| a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).collect();
                cuts.sort_by(f32::total_cmp);
                // A star has more than two in a row, but not so many that they matter.
                o.extend(cuts.chunks_exact(2).take(8).filter(|c| c[1] - c[0] > 0.1).map(|c| ([c[0], top, c[1] - c[0], step], to.clone())));
            }
        }
        o
    }

    /// `draw:image-map`; `natural` is what the picture measures by itself, in points: ODF says it there.
    pub fn odf(&self, natural: (f64, f64)) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        // In hundredths of a millimetre, as whole numbers: LibreOffice has no more.
        let unit = |v: f32, k: f64| (v as f64 * k / 72. * 2540.).round() as i64;
        let cm = |v: i64| format!("{}cm", v as f64 / 1000.);
        let mut o = String::from("<draw:image-map>");
        for a in &self.0 {
            let (tag, at) = match &a.zone {
                Zone::Rect([x, y, w, h]) => ("rectangle", format!("svg:x=\"{}\" svg:y=\"{}\" svg:width=\"{}\" svg:height=\"{}\"", cm(unit(*x, natural.0)), cm(unit(*y, natural.1)), cm(unit(*w, natural.0).max(1)), cm(unit(*h, natural.1).max(1)))),
                Zone::Circle([x, y, r]) => ("circle", format!("svg:cx=\"{}\" svg:cy=\"{}\" svg:r=\"{}\"", cm(unit(*x, natural.0)), cm(unit(*y, natural.1)), cm(unit(*r, natural.0).max(1)))),
                Zone::Polygon(p) => {
                    let p: Vec<(i64, i64)> = p.iter().map(|p| (unit(p[0], natural.0), unit(p[1], natural.1))).collect();
                    let (w, h) = (p.iter().map(|p| p.0).max().unwrap_or(1).max(1), p.iter().map(|p| p.1).max().unwrap_or(1).max(1));
                    let points = p.iter().map(|p| format!("{},{}", p.0, p.1)).collect::<Vec<_>>().join(" ");
                    ("polygon", format!("svg:x=\"0cm\" svg:y=\"0cm\" svg:width=\"{}\" svg:height=\"{}\" svg:viewBox=\"0 0 {w} {h}\" draw:points=\"{points}\"", cm(w), cm(h)))
                }
            };
            let _ = write!(o, "<draw:area-{tag} xlink:href=\"{}\" xlink:type=\"simple\"", escape(&a.href));
            if !a.name.is_empty() {
                let _ = write!(o, " office:name=\"{}\"", escape(&a.name));
            }
            let _ = write!(o, "{} {at}>", if a.off { " draw:nohref=\"nohref\"" } else { "" });
            for (k, v) in [("title", &a.title), ("desc", &a.description)] {
                if !v.is_empty() {
                    let _ = write!(o, "<svg:{k}>{}</svg:{k}>", escape(v));
                }
            }
            let _ = write!(o, "</draw:area-{tag}>");
        }
        o + "</draw:image-map>"
    }
    /// The area of one of those elements, given its name and how to look for its attributes.
    pub fn odf_area<'a>(tag: &str, get: impl Fn(&str) -> Option<&'a str>, title: String, description: String, natural: (f64, f64)) -> Option<Area> {
        let x = |k: &str| Some((points(get(k)?)? / natural.0) as f32);
        let y = |k: &str| Some((points(get(k)?)? / natural.1) as f32);
        let zone = match tag {
            "draw:area-rectangle" => Zone::Rect([x("svg:x")?, y("svg:y")?, x("svg:width")?, y("svg:height")?]),
            "draw:area-circle" => Zone::Circle([x("svg:cx")?, y("svg:cy")?, x("svg:r")?]),
            "draw:area-polygon" => {
                let seen: Vec<f64> = get("svg:viewBox")?.split([',', ' ']).filter(|s| !s.is_empty()).take(4).map(|v| v.parse().ok()).collect::<Option<_>>()?;
                let &[vx, vy, vw, vh] = &seen[..] else { return None };
                let (left, top, w, h) = (x("svg:x")? as f64, y("svg:y")? as f64, x("svg:width")? as f64, y("svg:height")? as f64);
                let n: Vec<f64> = get("draw:points")?.split([',', ' ']).filter(|s| !s.is_empty()).take(2 * MAX_POINTS + 2).map(|v| v.parse().ok()).collect::<Option<_>>()?;
                Zone::Polygon(n.chunks_exact(2).map(|p| [(left + (p[0] - vx) * w / vw) as f32, (top + (p[1] - vy) * h / vh) as f32]).collect())
            }
            _ => return None,
        };
        let text = |k: &str| get(k).unwrap_or("").to_string();
        Area { zone, href: text("xlink:href"), name: text("office:name"), title, description, off: get("draw:nohref").is_some() }.tidy()
    }
    /// `<map>` for a page, of a picture seen in so many pixels.
    pub fn html(&self, name: &str, w: f32, h: f32) -> String {
        let mut o = format!("<map name=\"{name}\">");
        let n = |v: f32| (v.round() as i64).to_string();
        for a in &self.0 {
            let (shape, at) = match &a.zone {
                Zone::Rect([x, y, b, c]) => ("rect", vec![x * w, y * h, (x + b) * w, (y + c) * h]),
                Zone::Circle([x, y, r]) => ("circle", vec![x * w, y * h, r * w]),
                Zone::Polygon(_) => ("poly", a.outline(w, h).concat()),
            };
            let _ = write!(o, "<area shape=\"{shape}\" coords=\"{}\"", at.into_iter().map(n).collect::<Vec<_>>().join(","));
            if !a.off && (a.href.starts_with('#') || crate::is_safe_link(&a.href)) {
                let _ = write!(o, " href=\"{}\"", escape(&a.href));
            }
            let said = [&a.title, &a.description, &a.name].into_iter().find(|s| !s.is_empty()).unwrap_or(&a.href);
            let _ = write!(o, " alt=\"{}\"", escape(said));
            if !a.title.is_empty() {
                let _ = write!(o, " title=\"{}\"", escape(&a.title));
            }
            o.push('>');
        }
        o + "</map>"
    }
}
/// A length of ODF, in points.
fn points(s: &str) -> Option<f64> {
    let s = s.trim();
    let k = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let one = match &s[k..] {
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "in" | "inch" => 72.,
        "pt" => 1.,
        "pc" => 12.,
        "px" => 0.75,
        _ => return None,
    };
    s[..k].trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * one)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ImageMap {
        let mut r = Area::new(Zone::Rect([0.1, 0.2, 0.3, 0.4]), "https://a.es/?a=1&b=2");
        (r.name, r.title, r.description) = ("n\"1".into(), "<t>".into(), "d & e".into());
        let mut p = Area::new(Zone::Polygon(vec![[0.5, 0.5], [1., 0.5], [0.75, 1.]]), "#x");
        p.off = true;
        ImageMap(vec![r, Area::new(Zone::Circle([0.75, 0.25, 0.125]), "https://c.es"), p])
    }
    fn near(a: &ImageMap, b: &ImageMap) {
        assert_eq!(a.0.len(), b.0.len());
        for (a, b) in a.0.iter().zip(&b.0) {
            let (p, q) = (a.outline(100., 100.), b.outline(100., 100.));
            assert!(p.len() == q.len() && p.iter().flatten().zip(q.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.05), "{p:?} {q:?}");
            assert_eq!((&a.href, &a.name, &a.title, &a.description, a.off), (&b.href, &b.name, &b.title, &b.description, b.off));
        }
    }
    #[test]
    fn in_the_properties_of_a_picture() {
        let m = sample();
        let mut t = Tree::read(b"<x xmlns:q='q'><cNvPr id='1'><hlinkClick/><q:extLst><q:ext uri='other'/></q:extLst></cNvPr></x>").unwrap();
        let mut e = t.root.children.remove(0);
        let Child::E(p) = &mut e else { panic!() };
        assert_eq!(ImageMap::of_elem(p), None);
        m.put(&mut t, p);
        near(&ImageMap::of_elem(p).unwrap(), &m);
        near(&ImageMap::read(&p.to_node()).unwrap(), &m);
        ImageMap::default().put(&mut t, p);
        assert!(p.child("extLst").is_some_and(|l| l.elems().count() == 1));
        let mut bare = t.from_text("<cNvPr/>");
        m.put(&mut t, &mut bare);
        near(&ImageMap::of_elem(&bare).unwrap(), &m);
        ImageMap::default().put(&mut t, &mut bare);
        assert!(bare.children.is_empty());
    }
    #[test]
    fn as_odf_and_html() {
        let m = sample();
        let natural = (144., 72.);
        let x = m.odf(natural);
        let n = Node::read(x.replace("draw:", "draw_").replace("svg:", "svg_").replace("xlink:", "xlink_").replace("office:", "office_").as_bytes()).unwrap();
        let v = n.children.iter().filter_map(|e| {
            let text = |k: &str| e.child(k).map(|c| c.text.clone()).unwrap_or_default();
            ImageMap::odf_area(&e.name.replace('_', ":"), |k| e.attr(&k.replace(':', "_")), text("svg_title"), text("svg_desc"), natural)
        });
        near(&ImageMap(v.collect()), &m);
        let h = m.html("m1", 200., 100.);
        assert!(h.contains("<area shape=\"rect\" coords=\"20,20,80,60\" href=\"https://a.es/?a=1&amp;b=2\" alt=\"&lt;t&gt;\""), "{h}");
        assert!(h.contains("shape=\"circle\" coords=\"150,25,25\"") && h.contains("shape=\"poly\" coords=\"100,50,200,50,150,100\" alt"), "{h}");
        let bad = ImageMap(vec![Area::new(Zone::Rect([0., 0., 1., 1.]), "javascript:x")]).html("m", 9., 9.);
        assert!(!bad.contains("href"), "{bad}");
    }
    #[test]
    fn places_to_click() {
        let m = sample();
        let at = |v: &[([f32; 4], Arc<str>)], x: f32, y: f32| v.iter().find(|l| x >= l.0[0] && x <= l.0[0] + l.0[2] && y >= l.0[1] && y <= l.0[1] + l.0[3]).map(|l| l.1.to_string());
        let v = m.links(200., 100., 0., [false; 2]);
        assert!(v[0].0.iter().zip([20., 20., 60., 40.]).all(|(a, b)| (a - b).abs() < 0.01), "{:?}", v[0]);
        assert_eq!(at(&v, 150., 25.).as_deref(), Some("https://c.es"));
        // A corner of the box of the circle is not in it, nor is one that is off.
        assert_eq!((at(&v, 127., 2.), at(&v, 150., 70.)), (None, None));
        let v = m.links(200., 100., 0., [true, false]);
        assert_eq!(at(&v, 50., 25.).as_deref(), Some("https://c.es"));
        // Upright, over the same centre.
        let v = m.links(200., 100., 90., [false; 2]);
        assert!(v[0].0.iter().zip([90., -30., 40., 60.]).all(|(a, b)| (a - b).abs() < 0.01), "{:?}", v[0]);
    }
    #[test]
    fn what_cannot_be_is_left_out() {
        let nan = Area::new(Zone::Rect([f32::NAN, 0., 1., 1.]), "a");
        let long = Area::new(Zone::Polygon(vec![[0., 0.]; MAX_POINTS + 1]), "a");
        assert_eq!(ImageMap::tidy([nan, long, Area::new(Zone::Circle([0., 0., -1.]), "a")]), (ImageMap::default(), false));
        let (m, over) = ImageMap::tidy((0..MAX_AREAS + 5).map(|_| Area::new(Zone::Rect([0., 0., 1., 1.]), "a")));
        assert!(over && m.0.len() == MAX_AREAS);
        assert!(ImageMap::odf_area("draw:area-polygon", |k| Some(if k == "svg:viewBox" { "0 0 0 0" } else if k == "draw:points" { "1,1 2,2 3,3" } else { "1cm" }), String::new(), String::new(), (1., 1.)).is_none());
    }
}

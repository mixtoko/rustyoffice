//! SmartArt: the finished drawing that Office saves next to its data or, without it, a plain one
//! made from the data.
use crate::light_sort::LightSort;
use crate::theme::Theme;
use crate::tree::escape;
use crate::xml::Node;
use std::fmt::Write;

mod words;
pub use words::{agree, changed, replace, texts, Changed, Found, Text};

const EMU: f32 = 12_700.;
const MAX_POINTS: usize = 200;
/// What can be read of the diagrams of a file, in bytes, and what each one counts for at least.
const MAX_BYTES: usize = 64 << 20;
const MIN_BYTES: usize = 64 << 10;
/// Farther than this, in EMU, there is no paper.
const FAR: f32 = 1e12;
const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

pub struct SmartArt {
    /// Its shapes (`sp`), measured from the corner of its box.
    pub tree: Node,
    /// The part they come from, for its pictures; none if they were made here.
    pub part: Option<String>,
}

/// What is left to read of the diagrams of a file: many frames can ask for the same big part.
pub struct Budget(usize);
impl Default for Budget {
    fn default() -> Self {
        Budget(MAX_BYTES)
    }
}
impl Budget {
    fn spend(&mut self, n: usize) -> bool {
        let some = self.0 > 0;
        self.0 = self.0.saturating_sub(n);
        some
    }
}

/// Leaves in a drawing only what it can have: a frame inside could be the diagram itself.
fn only_shapes(n: &mut Node) {
    n.children.retain(|c| matches!(&*c.name, "nvGrpSpPr" | "grpSpPr" | "sp" | "cxnSp" | "pic" | "grpSp"));
    n.children.iter_mut().filter(|c| c.is("grpSp")).for_each(only_shapes);
}

/// The drawing of a `dgm:relIds`. `part` reads a part and `target` finds the one of a relationship;
/// `size` is that of the box, in points.
pub fn read(rel_ids: &Node, left: &mut Budget, part: &mut dyn FnMut(&str) -> Option<Vec<u8>>, target: &dyn Fn(&str) -> Option<String>, size: (f32, f32)) -> Option<SmartArt> {
    if !left.spend(MIN_BYTES) {
        return None;
    }
    let mut xml = |p: &str| {
        let b = part(p)?;
        left.spend(b.len()).then(|| Node::read(&b).ok())?
    };
    let data = xml(&target(rel_ids.rel("dm")?)?)?;
    let saved = data.find("dataModelExt").and_then(|e| e.attr("relId")).and_then(target);
    if let Some(p) = saved {
        if let Some(mut tree) = xml(&p).and_then(|mut n| Some(n.children.swap_remove(n.children.iter().position(|c| c.is("spTree"))?))) {
            if tree.child("sp").is_some() {
                only_shapes(&mut tree);
                // The caller reads its relationships.
                let (dir, base) = p.rsplit_once('/').unwrap_or(("", &p));
                let rels = part(&format!("{dir}/_rels/{base}.rels")).map_or(0, |b| b.len());
                left.spend(rels);
                return Some(SmartArt { tree, part: Some(p) });
            }
        }
    }
    Some(SmartArt { tree: arranged(&data, size)?, part: None })
}

/// A text of the data and what hangs from it.
struct Item {
    text: String,
    under: Vec<Item>,
}
fn items(data: &Node) -> Vec<Item> {
    let points: Vec<(&str, &Node)> = data.find("ptLst").into_iter().flat_map(|l| l.all_items("pt")).filter(|p| matches!(p.attr("type"), None | Some("node" | "asst" | "doc"))).filter_map(|p| Some((p.attr("modelId")?, p))).take(MAX_POINTS).collect();
    let mut links: Vec<(&str, &str, u32)> = data
        .find("cxnLst")
        .into_iter()
        .flat_map(|l| l.all_items("cxn"))
        .filter(|c| matches!(c.attr("type"), None | Some("parOf")))
        .filter_map(|c| Some((c.attr("srcId")?, c.attr("destId")?, c.num("srcOrd").unwrap_or(0))))
        .take(MAX_POINTS * 2)
        .collect();
    links.light_sort_by_key(|l| l.2);
    // Each point once: a loop in the links must not go on for ever.
    let mut left: Vec<&str> = points.iter().map(|p| p.0).collect();
    fn of<'a>(id: &str, points: &[(&'a str, &'a Node)], links: &[(&'a str, &'a str, u32)], left: &mut Vec<&'a str>, depth: usize) -> Vec<Item> {
        if depth > 20 {
            return vec![];
        }
        let mut v = vec![];
        for l in links.iter().filter(|l| l.0 == id) {
            let (Some(k), Some(p)) = (left.iter().position(|x| *x == l.1), points.iter().find(|p| p.0 == l.1)) else { continue };
            left.swap_remove(k);
            v.push(Item { text: p.1.child("t").map(crate::chart::dml_text).unwrap_or_default().trim().to_string(), under: of(l.1, points, links, left, depth + 1) });
        }
        v
    }
    let Some(root) = points.iter().find(|p| p.1.attr("type") == Some("doc")) else { return vec![] };
    of(root.0, &points, &links, &mut left, 0)
}

/// The shapes made here, as XML.
struct Shapes(String);
impl Shapes {
    fn sp(&mut self, [x, y, w, h]: [f32; 4], shape: &str, rotation: f32, look: &str, text: &str) {
        let e = |v: f32| (v * EMU).round() as i64;
        let _ = write!(
            self.0,
            "<sp><nvSpPr><cNvPr id=\"0\" name=\"\"/><cNvSpPr/></nvSpPr><spPr><a:xfrm rot=\"{}\"><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{shape}\"><a:avLst/></a:prstGeom>{look}</spPr>{text}</sp>",
            (rotation * 60_000.) as i64,
            e(x),
            e(y),
            e(w.max(0.)),
            e(h.max(0.))
        );
    }
    /// A filled box with its title and, under it, a list.
    fn node(&mut self, at: [f32; 4], shape: &str, item: &Item, list: &[(usize, &str)]) {
        let all: Vec<&str> = std::iter::once(item.text.as_str()).chain(list.iter().map(|l| l.1)).collect();
        let z = fitting(&all, at[2] - 8., at[3] - 8.);
        self.sp(at, shape, 0., "<a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill><a:ln w=\"12700\"><a:solidFill><a:schemeClr val=\"lt1\"/></a:solidFill></a:ln>", &body(&item.text, list, z, "lt1", list.is_empty()));
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.sp([a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs()], "line", 0., "<a:noFill/><a:ln w=\"12700\"><a:solidFill><a:schemeClr val=\"accent1\"/></a:solidFill></a:ln>", "");
    }
    fn arrow(&mut self, at: [f32; 4], rotation: f32) {
        self.sp(at, "rightArrow", rotation, "<a:solidFill><a:schemeClr val=\"accent1\"><a:tint val=\"60000\"/></a:schemeClr></a:solidFill><a:ln><a:noFill/></a:ln>", "");
    }
}
/// Size of the letters with which those paragraphs fit in a box, more or less.
fn fitting(texts: &[&str], w: f32, h: f32) -> f32 {
    let fits = |z: f32| {
        let row = (w / (z * 0.52)).max(1.);
        let lines: f32 = texts.iter().map(|t| (t.chars().count() as f32 / row).ceil().max(1.)).sum();
        let word = texts.iter().flat_map(|t| t.split_whitespace()).map(|p| p.chars().count()).max().unwrap_or(0);
        lines * z * 1.2 <= h && word as f32 <= row
    };
    (5..=32).rev().map(|z| z as f32).find(|z| fits(*z)).unwrap_or(5.)
}
fn body(title: &str, list: &[(usize, &str)], size: f32, color: &str, centered: bool) -> String {
    let run = |t: &str| t.split('\n').map(|t| format!("<a:r><a:rPr sz=\"{}\"><a:solidFill><a:schemeClr val=\"{color}\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r>", (size * 100.) as i64, escape(t))).collect::<Vec<_>>().join("<a:br/>");
    let mut o = format!("<txBody><a:bodyPr wrap=\"square\" lIns=\"45720\" tIns=\"45720\" rIns=\"45720\" bIns=\"45720\" anchor=\"{}\"/><a:lstStyle/>", if centered { "ctr" } else { "t" });
    if !title.is_empty() || list.is_empty() {
        let _ = write!(o, "<a:p><a:pPr algn=\"ctr\"><a:buNone/></a:pPr>{}</a:p>", run(title));
    }
    for (level, t) in list {
        let _ = write!(o, "<a:p><a:pPr marL=\"{}\" indent=\"-114300\" algn=\"l\"><a:buChar char=\"•\"/></a:pPr>{}</a:p>", 114_300 * (level + 1), run(t));
    }
    o + "</txBody>"
}
fn flat<'a>(v: &'a [Item], level: usize, o: &mut Vec<(usize, &'a str)>) {
    for i in v {
        o.push((level.min(6), &i.text));
        flat(&i.under, level + 1, o);
    }
}
fn listed(i: &Item) -> Vec<(usize, &str)> {
    let mut v = vec![];
    flat(&i.under, 0, &mut v);
    v
}

/// The usual kinds of SmartArt, without their decoration: the texts are where they are looked for.
fn arranged(data: &Node, (w, h): (f32, f32)) -> Option<Node> {
    let v = items(data);
    if v.is_empty() || w < 1. || h < 1. {
        return None;
    }
    let mut kind = String::new();
    data.walk(&mut |n| if n.is("prSet") && kind.is_empty() { kind = format!("{} {}", n.attr("loCatId").unwrap_or(""), n.attr("loTypeId").unwrap_or("").rsplit('/').next().unwrap_or("")).trim().to_lowercase() });
    let has = |k: &[&str]| k.iter().any(|k| kind.contains(k));
    let mut s = Shapes(format!("<spTree {NS}>"));
    let n = v.len() as f32;
    if has(&["hierarchy", "orgchart"]) && v.iter().any(|i| !i.under.is_empty()) {
        hierarchy(&v, w, h, &mut s);
    } else if has(&["cycle", "radial"]) && v.len() > 2 && v.iter().all(|i| i.under.is_empty()) {
        let side = w.min(h);
        let d = side * (1.9 / n).min(0.36);
        let r = (side - d) / 2.;
        let turn = std::f32::consts::TAU / n;
        for (k, i) in v.iter().enumerate() {
            let a = turn * k as f32 - std::f32::consts::FRAC_PI_2;
            s.node([w / 2. + r * a.cos() - d / 2., h / 2. + r * a.sin() - d / 2., d, d], "ellipse", i, &[]);
            let (b, q) = (a + turn / 2., d * 0.22);
            s.arrow([w / 2. + r * b.cos() - q / 2., h / 2. + r * b.sin() - q / 2., q, q], (b.to_degrees() + 90.).rem_euclid(360.));
        }
    } else if has(&["process", "chevron", "arrow", "timeline"]) && v.len() <= 8 && w > h * 0.8 {
        // One after another, with an arrow between them.
        let bw = w / (n + 0.4 * (n - 1.));
        for (k, i) in v.iter().enumerate() {
            let list = listed(i);
            let bh = if list.is_empty() { h.min(bw * 0.6) } else { h.min(bw * 1.4) };
            let x = bw * 1.4 * k as f32;
            s.node([x, (h - bh) / 2., bw, bh], "roundRect", i, &list);
            if k > 0 {
                s.arrow([x - bw * 0.31, h / 2. - bw * 0.12, bw * 0.22, bw * 0.24], 0.);
            }
        }
    } else {
        // Each title in a bar and what hangs from it in a list below.
        let lists: Vec<_> = v.iter().map(listed).collect();
        let rows: f32 = lists.iter().map(|l| 1.7 + l.len() as f32).sum();
        let u = h / rows;
        let mut y = 0.;
        for (i, l) in v.iter().zip(&lists) {
            s.node([0., y, w, u * 1.5], "roundRect", i, &[]);
            if !l.is_empty() {
                let texts: Vec<&str> = l.iter().map(|x| x.1).collect();
                let at = [0., y + u * 1.55, w, u * l.len() as f32];
                s.sp(at, "rect", 0., "<a:noFill/><a:ln><a:noFill/></a:ln>", &body("", l, fitting(&texts, w - 20., at[3]), "dk1", false));
            }
            y += u * (1.7 + l.len() as f32);
        }
    }
    Node::read((s.0 + "</spTree>").as_bytes()).ok()
}

/// A tree from the top down, its leaves side by side.
fn hierarchy(v: &[Item], w: f32, h: f32, s: &mut Shapes) {
    fn leaves(i: &Item) -> usize {
        i.under.iter().map(leaves).sum::<usize>().max(1)
    }
    fn levels(i: &Item) -> usize {
        1 + i.under.iter().map(levels).max().unwrap_or(0)
    }
    let across = w / v.iter().map(leaves).sum::<usize>().max(1) as f32;
    let down = h / v.iter().map(levels).max().unwrap_or(1) as f32;
    let (bw, bh) = (across * 0.88, (down * 0.68).min(across * 0.6));
    fn place(v: &[Item], x: f32, level: usize, parent: Option<(f32, f32)>, m: [f32; 4], s: &mut Shapes) {
        let [across, down, bw, bh] = m;
        let mut x = x;
        for i in v {
            let wide = across * leaves(i) as f32;
            let (c, y) = (x + wide / 2., down * level as f32);
            if let Some((px, py)) = parent {
                let middle = (py + y) / 2.;
                s.line((px, py), (px, middle));
                s.line((px.min(c), middle), (px.max(c), middle));
                s.line((c, middle), (c, y));
            }
            place(&i.under, x, level + 1, Some((c, y + bh)), m, s);
            s.node([c - bw / 2., y, bw, bh], "rect", i, &[]);
            x += wide;
        }
    }
    place(v, 0., 0, None, [across, down, bw, bh], s);
}

fn num(n: Option<&Node>, k: &str) -> f32 {
    n.and_then(|n| n.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.)
}
/// Left, top, right and bottom margins of the text of a shape, in EMU, with the box that the
/// SmartArt gives it (`txXfrm`).
pub fn text_margins(sp: &Node) -> [f32; 4] {
    let b = sp.path(&["txBody", "bodyPr"]);
    let m = |k: &str, d: f32| b.and_then(|b| b.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(d);
    let mut v = [m("lIns", 91_440.), m("tIns", 45_720.), m("rIns", 91_440.), m("bIns", 45_720.)];
    if let (Some(t), Some(f)) = (sp.child("txXfrm"), sp.path(&["spPr", "xfrm"])) {
        let of = |n: &Node| {
            let (o, e) = (n.child("off"), n.child("ext"));
            [num(o, "x"), num(o, "y"), num(o, "x") + num(e, "cx"), num(o, "y") + num(e, "cy")]
        };
        let (t, f) = (of(t), of(f));
        for (k, d) in [t[0] - f[0], t[1] - f[1], f[2] - t[2], f[3] - t[3]].into_iter().enumerate() {
            v[k] = (v[k] + d).max(0.);
        }
    }
    v
}

/// Puts the place of each text in its margins, for those who do not know `txXfrm`.
pub fn settle(tree: &mut Node) {
    for s in tree.children.iter_mut().filter(|c| c.is("sp") && c.child("txXfrm").is_some()) {
        let m = text_margins(s);
        s.children.retain(|c| !c.is("txXfrm"));
        let body = s.children.iter_mut().find(|c| c.is("txBody")).and_then(|t| t.children.iter_mut().find(|c| c.is("bodyPr")));
        if let Some(b) = body {
            ["lIns", "tIns", "rIns", "bIns"].iter().zip(m).for_each(|(k, v)| b.set_attr(k, &(v as i64).to_string()));
        }
    }
}

/// What a group (`xdr:grpSp`) has, also in the groups inside it: shapes, pictures and frames, each with
/// its box as parts of the whole, that measures `size` in any unit. How the groups inside are turned
/// goes to what they have; that of the group itself is [`stands`], unless it is `all` of it.
pub fn members(group: &Node, (w, h): (f32, f32), all: bool) -> Vec<([f32; 4], Node)> {
    let side = |v: f32| if v.is_finite() { v.clamp(0.01, FAR) } else { 1. };
    let (w, h) = (side(w), side(h));
    let mut v = placed(group, (w, h));
    if all {
        let how = stands(group.child("grpSpPr").and_then(|p| p.child("xfrm")));
        v.iter_mut().for_each(|m| stand(m, [0., 0., w, h], how));
    }
    v.iter_mut().for_each(|m| m.0 = [m.0[0] / w, m.0[1] / h, m.0[2] / w, m.0[3] / h]);
    v.retain(near);
    v
}
/// How many degrees something is turned, by its `xfrm`, and over which sides it was before.
pub fn stands(f: Option<&Node>) -> (f32, (bool, bool)) {
    let on = |k: &str| f.is_some_and(|f| matches!(f.attr(k), Some("1" | "true")));
    (f.and_then(|f| f.num::<f32>("rot")).filter(|r| r.is_finite()).map_or(0., |r| (r / 60_000.).rem_euclid(360.)), (on("flipH"), on("flipV")))
}
/// The box, the turn and the sides of something in a group that is turned over and then turned
/// around its centre: `b` and `whole` are the boxes of both before it.
pub fn stood(b: [f32; 4], own: (f32, (bool, bool)), whole: [f32; 4], (turn, flip): (f32, (bool, bool))) -> ([f32; 4], f32, (bool, bool)) {
    let (mut dx, mut dy) = (b[0] + b[2] / 2. - whole[0] - whole[2] / 2., b[1] + b[3] / 2. - whole[1] - whole[3] / 2.);
    if flip.0 {
        dx = -dx;
    }
    if flip.1 {
        dy = -dy;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let to = [whole[0] + whole[2] / 2. + dx * cos - dy * sin - b[2] / 2., whole[1] + whole[3] / 2. + dx * sin + dy * cos - b[3] / 2., b[2], b[3]];
    (to, (if flip.0 != flip.1 { -own.0 } else { own.0 } + turn).rem_euclid(360.), (own.1 .0 != flip.0, own.1 .1 != flip.1))
}
fn stand(m: &mut ([f32; 4], Node), whole: [f32; 4], how: (f32, (bool, bool))) {
    if how == (0., (false, false)) {
        return;
    }
    if m.1.is("graphicFrame") {
        // A chart goes with the group, but it is always upright.
        m.0 = stood(m.0, (0., (false, false)), whole, how).0;
        return;
    }
    let Some(f) = m.1.children.iter_mut().find(|p| p.is("spPr")).and_then(|p| p.children.iter_mut().find(|f| f.is("xfrm"))) else { return };
    let (to, turn, flip) = stood(m.0, stands(Some(f)), whole, how);
    m.0 = to;
    f.set_attr("rot", &((turn * 60_000.).round() as i64).to_string());
    f.set_attr("flipH", if flip.0 { "1" } else { "0" });
    f.set_attr("flipV", if flip.1 { "1" } else { "0" });
}
/// Not so far from the group, or so big, that it cannot be meant.
fn near(m: &([f32; 4], Node)) -> bool {
    m.0.iter().all(|v| v.abs() <= 1000.)
}
/// What is seen of an `mc:AlternateContent` in a drawing: a chart of Office 2016, or else what there is
/// for the programs that do not know the rest.
fn chosen(n: &Node) -> &[Node] {
    let chart = |c: &&Node| c.children.iter().any(|f| f.is("graphicFrame") && f.path(&["graphic", "graphicData", "chart"]).is_some());
    let valid = |c: &&Node| !c.children.is_empty();
    // One with equations is itself, and not its picture.
    if let Some(s) = crate::math_run::in_pair_node(n) {
        return std::slice::from_ref(s);
    }
    n.child("Choice").filter(chart).or(n.child("Fallback").filter(valid)).or(n.child("Choice")).map_or(&[], |c| &c.children)
}
fn placed(group: &Node, (w, h): (f32, f32)) -> Vec<([f32; 4], Node)> {
    let pair = |n: Option<&Node>, k: &str, a: &str, b: &str| {
        let q = n.and_then(|n| n.child(k));
        let v = |k: &str| q.and_then(|q| q.num::<f32>(k)).filter(|v| v.abs() <= FAR);
        (v(a).unwrap_or(0.), v(b).unwrap_or(0.))
    };
    fn walk(g: &Node, inside: [f32; 4], to: [f32; 4], pair: &dyn Fn(Option<&Node>, &str, &str, &str) -> (f32, f32), o: &mut Vec<([f32; 4], Node)>, depth: usize) {
        let scale = (to[2] / inside[2].max(1.), to[3] / inside[3].max(1.));
        let all = g.children.iter().flat_map(|s| if s.is("AlternateContent") { chosen(s) } else { std::slice::from_ref(s) });
        for s in all {
            let (group, frame) = (s.is("grpSp"), s.is("graphicFrame"));
            if o.len() >= 2000 || !group && !frame && !s.is("sp") && !s.is("cxnSp") && !s.is("pic") {
                continue;
            }
            let f = if frame { s.child("xfrm") } else { s.child(if group { "grpSpPr" } else { "spPr" }).and_then(|p| p.child("xfrm")) };
            let ((x, y), (w, h)) = (pair(f, "off", "x", "y"), pair(f, "ext", "cx", "cy"));
            let how = stands(f);
            // What is on its side is as wide as it was high: with the group a little wider it gets
            // longer, not thicker. As the programs do, nearer to a quarter of a turn than to none.
            let own = if (45. ..135.).contains(&how.0.rem_euclid(180.)) { (scale.1, scale.0) } else { scale };
            let (w1, h1) = (w * own.0, h * own.1);
            let at = [to[0] + (x + w / 2. - inside[0]) * scale.0 - w1 / 2., to[1] + (y + h / 2. - inside[1]) * scale.1 - h1 / 2., w1, h1].map(|v| v.clamp(-FAR, FAR));
            if !group {
                o.push((at, s.clone()));
            } else if depth < 20 {
                let ((x, y), (w, h)) = (pair(f, "chOff", "x", "y"), pair(f, "chExt", "cx", "cy"));
                let first = o.len();
                walk(s, [x, y, w, h], at, pair, o, depth + 1);
                o[first..].iter_mut().for_each(|m| stand(m, at, how));
            }
        }
    }
    let f = group.child("grpSpPr").and_then(|p| p.child("xfrm"));
    let ((x, y), inside) = (pair(f, "chOff", "x", "y"), pair(f, "chExt", "cx", "cy"));
    let mut o = vec![];
    walk(group, [x, y, inside.0, inside.1], [0., 0., w, h], &pair, &mut o, 0);
    o
}
/// The shapes of a SmartArt of that size, in points, as [`members`], and the part they are in.
pub fn shapes(ids: &Node, left: &mut Budget, q: &mut crate::Package, rels: &crate::Relationships, (w, h): (f32, f32)) -> Option<(Vec<([f32; 4], Node)>, Option<String>)> {
    let mut a = read(ids, left, &mut |p| q.part(p).ok(), &|i| rels.get(i).filter(|r| !r.external).map(|r| r.target.clone()), (w, h))?;
    Some((laid(&mut a.tree, (w, h)), a.part))
}
/// Its shapes, each with its box as parts of the whole.
fn laid(tree: &mut Node, (w, h): (f32, f32)) -> Vec<([f32; 4], Node)> {
    settle(tree);
    let mut v = placed(tree, (1., 1.));
    // A tree without a box of its own is measured in EMU. It was drawn for a box as big as this
    // one, unless the cells below have changed: then it shrinks with them.
    let end = |k: usize| v.iter().map(|m| m.0[k] + m.0[k + 2]).fold(0f32, f32::max);
    let (w, h) = ((w * EMU).max(end(0)).max(1.), (h * EMU).max(end(1)).max(1.));
    v.iter_mut().for_each(|m| m.0 = [m.0[0] / w, m.0[1] / h, m.0[2] / w, m.0[3] / h]);
    v.retain(near);
    v
}

/// The same drawing as a group of shapes of a text document (`wpg:wgp`), of `w` x `h` points.
pub fn to_word(tree: &Node, theme: &Theme, (w, h): (f32, f32)) -> String {
    let (w, h) = ((w * EMU) as i64, (h * EMU) as i64);
    let mut o = format!(
        "<wpg:wgp {NS} xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{w}\" cy=\"{h}\"/></a:xfrm></wpg:grpSpPr>"
    );
    // One that is not seen, as big as the whole: a group is only as big as what it has.
    let _ = write!(o, "<wps:wsp><wps:cNvPr id=\"0\" name=\"\"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></wps:spPr><wps:bodyPr/></wps:wsp>");
    for (i, s) in tree.all_items("sp").take(2000).enumerate() {
        let _ = write!(o, "<wps:wsp><wps:cNvPr id=\"{}\" name=\"\"/><wps:cNvSpPr/>", i + 1);
        if let Some(p) = s.child("spPr") {
            p.write_as("wps", &mut o);
        }
        if let Some(p) = s.child("style") {
            p.write_as("wps", &mut o);
        }
        let text = s.child("txBody").filter(|t| !crate::chart::dml_text(t).trim().is_empty());
        if let Some(t) = text {
            o += "<wps:txbx><w:txbxContent>";
            let usual = s.path(&["style", "fontRef"]).and_then(|f| theme.color_dml(f));
            t.all_items("p").for_each(|p| paragraph(p, theme, usual, &mut o));
            o += "</w:txbxContent></wps:txbx>";
        }
        let [l, t, r, b] = text_margins(s).map(|v| v as i64);
        let body = s.path(&["txBody", "bodyPr"]);
        let _ = write!(o, "<wps:bodyPr wrap=\"square\" lIns=\"{l}\" tIns=\"{t}\" rIns=\"{r}\" bIns=\"{b}\" vert=\"{}\" anchor=\"{}\"/></wps:wsp>", escape(body.and_then(|b| b.attr("vert")).unwrap_or("horz")), escape(body.and_then(|b| b.attr("anchor")).unwrap_or("t")));
    }
    o + "</wpg:wgp>"
}

/// A paragraph of a drawing in the markup of text documents.
fn paragraph(p: &Node, theme: &Theme, color: Option<u32>, o: &mut String) {
    let pr = p.child("pPr");
    let twips = |k: &str| (num(pr, k) / 635.).clamp(-30_000., 30_000.) as i64;
    let first = p.find("rPr").or(p.child("endParaRPr"));
    let size = first.and_then(|r| r.num::<f32>("sz")).filter(|v| v.is_finite()).unwrap_or(1800.).clamp(100., 40_000.) / 100.;
    let space = |k: &str| {
        let s = pr.and_then(|p| p.child(k));
        let points = s.and_then(|s| s.child("spcPts")).map(|x| num(Some(x), "val") / 100.);
        (points.unwrap_or_else(|| s.map_or(0., |s| num(s.child("spcPct"), "val") / 100_000. * size * 1.2)).clamp(0., 1000.) * 20.) as i64
    };
    let bullet = pr.and_then(|p| p.child("buChar")).and_then(|b| b.attr("char"));
    let line = pr.and_then(|p| p.path(&["lnSpc", "spcPct"])).map_or(100_000., |s| num(Some(s), "val")).clamp(10_000., 1_000_000.) * 0.0024;
    let side = match pr.and_then(|p| p.attr("algn")) {
        Some("ctr") => "center",
        Some("r") => "right",
        Some("just") => "both",
        _ => "left",
    };
    let (left, indent) = (twips("marL"), twips("indent"));
    let _ = write!(o, "<w:p><w:pPr>");
    if bullet.is_some() && indent < 0 {
        let _ = write!(o, "<w:tabs><w:tab w:val=\"left\" w:pos=\"{left}\"/></w:tabs>");
    }
    let _ = write!(o, "<w:spacing w:before=\"{}\" w:after=\"{}\" w:line=\"{}\" w:lineRule=\"auto\"/><w:ind w:left=\"{left}\" {}/><w:jc w:val=\"{side}\"/></w:pPr>", space("spcBef"), space("spcAft"), line as i64, if indent < 0 { format!("w:hanging=\"{}\"", -indent) } else { format!("w:firstLine=\"{indent}\"") });
    let look = |r: Option<&Node>| {
        let on = |k: &str| r.and_then(|r| r.attr(k)).is_some_and(|v| v == "1" || v == "true");
        let face = r.and_then(|r| r.child("latin")).and_then(|l| l.attr("typeface")).map_or(theme.minor.as_str(), |f| if f.starts_with("+mj") { &theme.major } else if f.starts_with('+') { &theme.minor } else { f });
        let mut s = String::from("<w:rPr>");
        if !face.is_empty() {
            let _ = write!(s, "<w:rFonts w:ascii=\"{0}\" w:hAnsi=\"{0}\"/>", escape(face));
        }
        for (k, t) in [("b", "<w:b/>"), ("i", "<w:i/>")] {
            if on(k) {
                s += t;
            }
        }
        if let Some(c) = r.and_then(|r| r.child("solidFill")).and_then(|f| theme.color_dml(f)).or(color) {
            let _ = write!(s, "<w:color w:val=\"{:06X}\"/>", c & 0xFF_FFFF);
        }
        let z = r.and_then(|r| r.num::<f32>("sz")).filter(|v| v.is_finite()).map_or(size, |v| v / 100.).clamp(1., 400.);
        let _ = write!(s, "<w:sz w:val=\"{}\"/></w:rPr>", (z * 2.).round() as i64);
        s
    };
    if let Some(b) = bullet {
        let _ = write!(o, "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t>{}</w:r>", look(first), escape(b), if indent < 0 { "<w:tab/>" } else { "" });
    }
    for r in &p.children {
        match &*r.name {
            "r" | "fld" => {
                let _ = write!(o, "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>", look(r.child("rPr")), escape(r.child("t").map_or("", |t| &t.text)));
            }
            "br" => *o += "<w:r><w:br/></w:r>",
            _ => {}
        }
    }
    *o += "</w:p>";
}

#[cfg(test)]
mod tests {
    use super::*;
    fn data(layout: &str, items: &[(&str, Option<usize>)]) -> String {
        let mut pts = format!("<dgm:pt modelId=\"D\" type=\"doc\"><dgm:prSet loTypeId=\"urn:microsoft.com/office/officeart/2005/8/layout/{layout}\" loCatId=\"\"/></dgm:pt>");
        let mut links = String::new();
        for (i, (t, up)) in items.iter().enumerate() {
            pts += &format!("<dgm:pt modelId=\"{i}\"><dgm:t><a:p><a:r><a:t>{t}</a:t></a:r></a:p></dgm:t></dgm:pt><dgm:pt modelId=\"p{i}\" type=\"parTrans\"/>");
            links += &format!("<dgm:cxn modelId=\"c{i}\" srcId=\"{}\" destId=\"{i}\" srcOrd=\"{i}\"/>", up.map_or("D".to_string(), |u| u.to_string()));
        }
        format!("<dgm:dataModel xmlns:dgm=\"d\" xmlns:a=\"a\"><dgm:ptLst>{pts}</dgm:ptLst><dgm:cxnLst>{links}</dgm:cxnLst></dgm:dataModel>")
    }
    fn made(layout: &str, items: &[(&str, Option<usize>)]) -> Option<Node> {
        let d = data(layout, items);
        let ids = Node::read(b"<dgm:relIds xmlns:r=\"r\" r:dm=\"x\"/>").unwrap();
        read(&ids, &mut Budget::default(), &mut |_| Some(d.clone().into_bytes()), &|_| Some("data".into()), (400., 200.)).map(|a| a.tree)
    }
    fn texts(n: &Node) -> Vec<String> {
        n.all_items("sp").map(crate::chart::dml_text).filter(|t| !t.is_empty()).collect()
    }
    #[test]
    fn without_a_drawing_the_data_are_arranged() {
        let tree = [("Boss", None), ("One", Some(0)), ("Two", Some(0)), ("Three", Some(1))];
        let n = made("orgChart1", &tree).unwrap();
        assert_eq!(texts(&n), ["Three", "One", "Two", "Boss"]);
        let x = |t: &str| num(n.all_items("sp").find(|s| crate::chart::dml_text(s) == t).unwrap().path(&["spPr", "xfrm", "off"]), "y");
        assert!(x("Boss") < x("One") && x("One") == x("Two") && x("Two") < x("Three"));
        let steps = [("A", None), ("B", None), ("C", None)];
        for (k, n_shapes) in [("process1", 5), ("cycle2", 6), ("vList2", 3)] {
            let n = made(k, &steps).unwrap();
            assert_eq!((texts(&n).join(""), n.all_items("sp").count()), ("ABC".into(), n_shapes), "{k}");
        }
        assert_eq!(texts(&made("vList2", &tree[..3]).unwrap()), ["Boss", "One\nTwo"]);
        assert!(made("list", &[]).is_none());
        // A point that hangs from itself.
        assert!(made("list", &[("A", Some(1)), ("B", Some(0))]).is_none());
    }
    #[test]
    fn a_drawing_becomes_a_group_of_a_text() {
        let x = "<dsp:spTree xmlns:dsp='d' xmlns:a='a'><dsp:sp><dsp:spPr><a:xfrm><a:off x='100' y='0'/><a:ext cx='1270000' cy='635000'/></a:xfrm><a:prstGeom prst='roundRect'/><a:blipFill><a:blip xmlns:r='r' r:embed='rId1'/></a:blipFill></dsp:spPr>\
                 <dsp:txBody><a:bodyPr lIns='1000' anchor='ctr'/><a:p><a:pPr algn='ctr' marL='127000' indent='-127000'><a:buChar char='-'/></a:pPr><a:r><a:rPr sz='1200' b='1'><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></a:rPr><a:t>A &amp; B</a:t></a:r></a:p></dsp:txBody>\
                 <dsp:txXfrm><a:off x='12800' y='0'/><a:ext cx='1244600' cy='635000'/></dsp:txXfrm></dsp:sp></dsp:spTree>";
        let w = to_word(&Node::read(x.as_bytes()).unwrap(), &Theme::default(), (100., 50.));
        for k in ["<a:blip r:embed=\"rId1\"/>", "lIns=\"13700\"", "<w:jc w:val=\"center\"/>", "<w:sz w:val=\"24\"/>", "<w:b/>", "<w:color w:val=\"FF0000\"/>", "A &amp; B", "w:hanging=\"200\"", "prst=\"roundRect\""] {
            assert!(w.contains(k), "{k} in {w}");
        }
        assert!(Node::read(w.as_bytes()).is_ok());
    }
    #[test]
    fn a_big_part_is_not_read_for_ever() {
        let big = (data("list", &[("A", None)]) + &" ".repeat(8 << 20)).into_bytes();
        let ids = Node::read(b"<dgm:relIds xmlns:r=\"r\" r:dm=\"x\"/>").unwrap();
        let (mut left, mut times, mut made) = (Budget::default(), 0, 0);
        for _ in 0..200 {
            made += read(&ids, &mut left, &mut |_| { times += 1; Some(big.clone()) }, &|_| Some("data".into()), (400., 200.)).is_some() as usize;
        }
        assert_eq!((times, made), (8, 8));
    }
    #[test]
    fn huge_places_leave_no_infinite_boxes() {
        let at = |x: &str, w: &str| format!("<a:xfrm><a:off x='{x}' y='{x}'/><a:ext cx='{w}' cy='{w}'/><a:chOff x='-{x}' y='-{x}'/><a:chExt cx='1' cy='1'/></a:xfrm>");
        for (x, w) in [("0", "0"), ("3e38", "3e38"), ("-3e38", "3e38"), ("1e30", "1e-30"), ("1e999", "1e999"), ("NaN", "inf")] {
            let mut g = format!("<sp><spPr>{}</spPr></sp>", at(x, w));
            for _ in 0..10 {
                g = format!("<grpSp><grpSpPr>{}</grpSpPr>{g}</grpSp>", at(x, w));
            }
            let g = Node::read(g.replace("<grpSp>", "<grpSp xmlns:a='a'>").as_bytes()).unwrap();
            assert!(members(&g, (100., 100.), true).iter().all(|m| m.0.iter().all(|v| v.abs() <= 1000.)), "{x} {w}");
        }
    }
}

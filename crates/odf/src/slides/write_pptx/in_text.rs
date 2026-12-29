//! Shapes of a text document as Word writes them: `wps:wsp`, and `wpg:wgp` for a group.
use super::*;

/// What a shape needs from the document it goes to.
pub trait Host {
    /// The contents of `w:txbxContent` of the shape with that number.
    fn text(&mut self, id: u32) -> Option<String>;
    /// The relationship of a picture.
    fn image(&mut self, m: usize) -> Option<String>;
    /// The name of the pattern (`Zip::pattern`) that a picture is.
    fn pattern(&self, _m: usize) -> Option<String> {
        None
    }
    /// The relationship of the chart with that number.
    fn chart(&mut self, _i: usize) -> Option<String> {
        None
    }
    /// A new drawing identifier.
    fn next(&mut self) -> u32;
    /// The drawing identifier of a shape that some line is glued to.
    fn number(&mut self, _id: u32) -> Option<u32> {
        None
    }
    /// How a point of that shape is called, if it has one there.
    fn site(&self, _id: u32, _point: u32) -> Option<u32> {
        None
    }
    /// Whether the links of its lines are by the number of the shapes.
    fn keeps_glue(&self) -> bool {
        false
    }
}

pub const SHAPE: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
const PICTURE: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub const GROUP: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";

/// The `a:graphic` of the shape; its place on the page is that of the drawing that holds it.
pub fn graphic(f: &Shape, h: &mut dyn Host) -> String {
    let mut x = Xml::default();
    let mut f = f.clone();
    let uri = match f.kind {
        Kind::Group(_) => GROUP,
        _ => {
            (f.bbox.x, f.bbox.y) = (0, 0);
            // What is inside has to be what the name says.
            if matches!(f.kind, Kind::Image { .. }) { PICTURE } else { SHAPE }
        }
    };
    let _ = write!(x.0, "<a:graphic><a:graphicData uri=\"{uri}\">");
    let mut numbers = HashMap::new();
    if h.keeps_glue() {
        number(&f, h, &mut numbers);
    }
    write_shape(&mut x, &f, h, &numbers, true);
    x.raw("</a:graphicData></a:graphic>");
    x.0
}

/// The identifiers of the drawing for the shapes in it, which its lines refer to.
fn number(f: &Shape, h: &mut dyn Host, o: &mut HashMap<u32, u32>) {
    if let Some(id) = f.id {
        o.insert(id, h.next());
    }
    if let Kind::Group(v) = &f.kind {
        v.iter().for_each(|s| number(s, h, o));
    }
}
/// What the ends of a line are glued to.
fn glue(f: &Shape, numbers: &HashMap<u32, u32>, h: &mut dyn Host) -> String {
    let ends = f.link.map_or([None; 2], |l| [l.begin, l.end]);
    let said = ["a:stCxn", "a:endCxn"].into_iter().zip(ends).filter_map(|(k, e)| {
        let (id, site) = e?;
        if let Some(n) = h.number(id) {
            return Some(format!("<{k} id=\"{n}\" idx=\"{}\"/>", h.site(id, site)?));
        }
        Some(format!("<{k} id=\"{}\" idx=\"{}\"/>", numbers.get(&id)?, if super::super::glue::own(site).is_some() { site % 1000 } else { site }))
    });
    said.collect()
}
fn write_shape(x: &mut Xml, f: &Shape, h: &mut dyn Host, numbers: &HashMap<u32, u32>, top: bool) {
    let id = f.id.and_then(|i| numbers.get(&i)).copied().or_else(|| h.number(f.id?)).unwrap_or_else(|| h.next());
    let name = if f.name.is_empty() { ooxml::numbered("Forma", &id) } else { f.name.clone() };
    let descr = f.description.as_ref().map(|d| format!(" descr=\"{}\"", super::super::dom::xml_escape(d))).unwrap_or_default();
    let nv = |tag: &str| format!("<{tag} id=\"{id}\" name=\"{}\"{descr}/>", super::super::dom::xml_escape(&name));
    match &f.kind {
        Kind::Group(v) => {
            let tag = if top { "wpg:wgp" } else { "wpg:grpSp" };
            let (b, o) = (&f.bbox, if top { (0, 0) } else { (f.bbox.x, f.bbox.y) });
            let _ = write!(x.0, "<{tag}>{}<wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"{}\" y=\"{}\"/><a:chExt cx=\"{w}\" cy=\"{h}\"/></a:xfrm></wpg:grpSpPr>", if top { String::new() } else { nv("wpg:cNvPr") }, o.0, o.1, b.x, b.y, w = b.w.max(0), h = b.h.max(0));
            for s in v {
                write_shape(x, s, h, numbers, false);
            }
            let _ = write!(x.0, "</{tag}>");
        }
        Kind::Image { middle, clip } => {
            let Some(r) = h.image(*middle) else { return };
            let nv = |tag: &str| match super::super::extras::get(&f.extras, super::super::extras::CONTROL) {
                Some(c) => nv(tag).replacen(" id=", &format!(" ro:control=\"{}\" id=", super::super::dom::xml_escape(c)), 1),
                None => nv(tag),
            };
            let _ = write!(x.0, "<pic:pic><pic:nvPicPr>{}<pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{r}\">{}</a:blip>", nv("pic:cNvPr"), f.look.seen.xml());
            if clip.iter().any(|v| *v != 0.) {
                let v = |i: usize| (clip[i] * 100_000.).round() as i64;
                let _ = write!(x.0, "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v(0), v(1), v(2), v(3));
            }
            x.raw("<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr>");
            xfrm(x, &f.bbox, "a:xfrm");
            x.raw(&super::super::look::pptx_outline(&f.look));
            looks(x, f, h);
            x.raw("</pic:spPr></pic:pic>");
        }
        Kind::Chart(i) => {
            let Some(r) = h.chart(*i) else { return };
            let _ = write!(x.0, "<wpg:graphicFrame>{}<wpg:cNvFrPr/>", nv("wpg:cNvPr"));
            xfrm(x, &Rect { rot: 0., fh: false, fv: false, ..f.bbox }, "wpg:xfrm");
            let _ = write!(x.0, "<a:graphic><a:graphicData uri=\"{CHART}\"><c:chart xmlns:c=\"{CHART}\" r:id=\"{r}\"/></a:graphicData></a:graphic></wpg:graphicFrame>");
        }
        Kind::Table(_) => {}
        _ => {
            let line = matches!(f.kind, Kind::Connector(_)) || matches!(&f.kind, Kind::Geom { prst, .. } if ooxml::shapes::is_line(prst));
            let mut text = f.id.filter(|_| f.text.is_some()).and_then(|i| h.text(i));
            // A WordArt's fill, line and shadow are those of its letters.
            let warp = f.text.as_ref().is_some_and(|t| t.warp.is_some());
            if let Some(t) = text.as_mut().filter(|_| warp) {
                let mut p = Xml::default();
                if let Some(l) = &f.line {
                    super::line(&mut p, l, "a:ln");
                }
                if let Some(r) = f.fill.as_ref().filter(|r| !matches!(r, Fill::Image { .. })) {
                    fill(&mut p, r, &mut Ctx::new(Rels::default(), &[]));
                }
                p.raw(&super::super::look::pptx_effects(&f.look));
                *t = super::super::fontwork::paint_word_runs(t, &super::super::fontwork::word_paint(&p.0));
            }
            // Word does not take text in a connector.
            let _ = write!(x.0, "<wps:wsp>{}{}<wps:spPr>", if top { String::new() } else { nv("wps:cNvPr") }, if line && text.is_none() { format!("<wps:cNvCnPr>{}</wps:cNvCnPr>", glue(f, numbers, h)).replace("<wps:cNvCnPr></wps:cNvCnPr>", "<wps:cNvCnPr/>") } else { "<wps:cNvSpPr/>".into() });
            xfrm(x, &f.bbox, "a:xfrm");
            outline(x, f);
            if warp {
                x.raw("<a:noFill/><a:ln><a:noFill/></a:ln>");
            } else if !line {
                looks(x, f, h);
            } else if let Some(l) = &f.line {
                super::line(x, l, "a:ln");
            }
            x.raw("</wps:spPr>");
            if let Some(t) = &text {
                let _ = write!(x.0, "<wps:txbx><w:txbxContent>{t}</w:txbxContent></wps:txbx>");
            }
            let mut b = Xml::default();
            let body = Body { paragraphs: vec![], ..f.text.as_deref().cloned().unwrap_or_default() };
            body_inner(&mut b, &body, &mut Ctx::new(Rels::default(), &[]), false, "wps:bodyPr");
            // Only the properties: the text is in `wps:txbx`.
            x.raw(b.0.split("<a:lstStyle/>").next().unwrap_or(""));
            x.raw("</wps:wsp>");
        }
    }
}

/// The fill of a shape, for a text box.
pub fn fill_xml(f: &Shape, h: &mut dyn Host) -> String {
    let mut x = Xml::default();
    paint(&mut x, f, h);
    x.0
}
fn paint(x: &mut Xml, f: &Shape, h: &mut dyn Host) {
    match &f.fill {
        Some(Fill::Image { middle, tile, alpha }) => {
            if let Some(name) = h.pattern(*middle).filter(|_| tile.as_ref().is_some_and(super::super::pictures::of_pattern)) {
                fill(x, &Fill::Image { middle: 0, tile: None, alpha: *alpha }, &mut Ctx::new(Rels::default(), &[name]));
            } else if let Some(r) = h.image(*middle) {
                x.raw(&super::blip_fill(&r, tile.as_ref(), *alpha, Some(super::super::pictures::around(&f.bbox))));
            }
        }
        Some(r) => fill(x, r, &mut Ctx::new(Rels::default(), &[])),
        None => {}
    }
}
/// Fill and line of a shape.
fn looks(x: &mut Xml, f: &Shape, h: &mut dyn Host) {
    paint(x, f, h);
    if let Some(l) = &f.line {
        super::line(x, l, "a:ln");
    }
    x.raw(&super::super::look::pptx_effects(&f.look));
}

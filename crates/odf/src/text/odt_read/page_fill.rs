//! The picture, gradient or hatch behind a page, and the colour behind its header and footer. Word
//! has none of them: they go as a rectangle behind the text, anchored to the page in its header.
use super::*;
use crate::slides::dom::{El, Node};
use crate::slides::model::{Color, Emu, Fill, Kind, Rect, Shape, PT};

/// Most page styles whose fill is looked at.
const MAX_PAGES: usize = 1000;

/// How far from each edge of the paper: top, right, bottom and left.
type Edges = [f32; 4];

fn emu(v: f32) -> Emu {
    (v as f64 * PT).round() as Emu
}
/// The shape as a rectangle of the page, behind its text.
fn behind(mut shape: Shape, page: &Page, e: Edges) -> Option<Ins> {
    let (w, h) = (page.width - e[1] - e[3], page.height - e[0] - e[2]);
    if !(w > 1. && h > 1.) {
        return None;
    }
    shape.bbox = Rect { x: emu(e[3]), y: emu(e[0]), w: emu(w), h: emu(h), ..Default::default() };
    shape.id = None;
    let anchor = Anchor { x: e[3], y: e[0], rel_h: RelH::Page, rel_v: RelV::Page, h_align: None, v_align: None, fitting: Wrap::Behind, side: Default::default(), margin: [0.; 4], depth: Some(0), contour: None };
    Some(Ins::Figure(Box::new(Figure { shape, charts: vec![], texts: vec![], anchor: Some(anchor), room: [0.; 4], kept: Default::default() })))
}

/// Puts it in the first paragraph, which is made if there is none.
fn put(b: &mut Option<Vec<Block>>, f: Ins) {
    let b = b.get_or_insert_default();
    if let Some(p) = b.iter_mut().find_map(|b| if let Block::P(p) = b { Some(p) } else { None }) {
        p.ins.insert(0, f);
    } else {
        let pp = PropP { line_spacing: Some(LineRule::Exact(1.)), before: Some(0.), after: Some(0.), ..Default::default() };
        b.push(Block::P(Paragraph { pp, ins: vec![f], ..Default::default() }));
    }
}
/// In the header of the first page or, if not, in that of the others.
fn in_header(set: &mut HeaderSet, f: Ins, first: bool, others: bool) {
    if first {
        // The first page is another one because of its footer.
        if set.first_line.is_none() {
            set.first_line = set.normal.clone();
        }
        put(&mut set.first_line, f.clone());
    }
    if others {
        if set.even_pages.is_some() {
            put(&mut set.even_pages, f.clone());
        }
        put(&mut set.normal, f);
    }
}
/// Frames of a header or footer at the top or the bottom of the text of the page: in LibreOffice it is
/// that of the header or footer, `area` points from the top of the paper.
fn hold_frames(blocks: &mut [Block], area: (f32, f32)) {
    for b in blocks {
        let Block::P(p) = b else { continue };
        for i in &mut p.ins {
            let (a, h) = match i {
                Ins::Image(m) => (&mut m.anchor, m.height),
                Ins::TextBox(m) => (&mut m.anchor, m.height),
                _ => continue,
            };
            let Some(a) = a.as_mut().filter(|a| a.rel_v == RelV::Margin && !matches!(a.fitting, Wrap::Behind | Wrap::InFront)) else { continue };
            a.y = match a.v_align {
                Some(VAlign::Top) => area.0,
                Some(VAlign::Bottom) => (area.1 - h).max(0.),
                _ => continue,
            };
            (a.rel_v, a.v_align) = (RelV::Page, None);
        }
    }
}

/// `props` has the fill, or the style of drawing page `page`.
fn page_fill_job(props: &E, page: Option<&E>, [w, h]: [String; 2], number: usize, styles: &mut El) -> Option<El> {
    let rich = |e: &&E| matches!(e.attr("draw:fill"), Some("bitmap" | "gradient" | "hatch"));
    let mut own = El::new("style:graphic-properties");
    let mut set = |k: &str, v: &str| own.a.push((k.into(), v.to_string()));
    set("draw:stroke", "none");
    if let Some(e) = Some(props).filter(rich).or_else(|| page.filter(rich)) {
        let all = e.a.iter().map(|(k, v)| (k.as_str(), v.as_str()));
        let known = all.filter(|(k, _)| k.starts_with("draw:fill") || k.starts_with("draw:opacity") || k.starts_with("draw:gradient") || matches!(*k, "style:repeat" | "draw:tile-repeat-offset"));
        crate::sound::attributes(known).into_iter().for_each(|(k, v)| set(k, v));
    } else {
        // As files before draw:fill say it, and other programs.
        let i = props.child("style:background-image").filter(|i| i.attr("xlink:href").is_some_and(|h| !h.is_empty()) || i.child("office:binary-data").is_some())?;
        let name = format!("page background {number}");
        let repeat = i.attr("style:repeat").unwrap_or("repeat");
        let place = i.attr("style:position").unwrap_or(if repeat == "repeat" { "top left" } else { "center" });
        let (v, h) = (["top", "bottom"].iter().find(|s| place.contains(**s)), ["left", "right"].iter().find(|s| place.contains(**s)));
        let place = match (v, h) {
            (Some(v), Some(h)) => format!("{v}-{h}"),
            (Some(s), None) | (None, Some(s)) => s.to_string(),
            _ => "center".into(),
        };
        for (k, v) in [("draw:fill", "bitmap"), ("draw:fill-image-name", &name), ("style:repeat", repeat), ("draw:fill-image-ref-point", &place)] {
            set(k, v);
        }
        if let Some(o) = i.attr("draw:opacity") {
            set("draw:opacity", o);
        }
        let mut image = shapes::copy(i);
        image.n = "draw:fill-image".into();
        image.a.push(("draw:name".into(), name));
        styles.h.push(Node::E(image));
    }
    let name = format!("page fill {number}");
    let mut style = El::new("style:style");
    style.a = vec![("style:name".into(), name.clone()), ("style:family".into(), "graphic".into())];
    style.h.push(Node::E(own));
    styles.h.push(Node::E(style));
    let mut r = El::new("draw:rect");
    r.a = vec![("draw:style-name".into(), name), ("svg:x".into(), "0cm".into()), ("svg:y".into(), "0cm".into()), ("svg:width".into(), w), ("svg:height".into(), h)];
    let mut job = El::new("office:text");
    job.h.push(Node::E(r));
    Some(job)
}

impl<'a> Reader<'a> {
    /// The properties of the style of drawing page of a master page.
    fn drawing_page(&self, m: &E) -> Option<&'a E> {
        let n = m.attr("draw:style-name")?;
        self.roots_s.iter().flat_map(|r| r.elems()).find(|x| x.attr("style:family") == Some("drawing-page") && x.attr("style:name") == Some(n))?.child("style:drawing-page-properties")
    }

    /// The fills of the pages, headers and footers as the reader of drawings takes them: rectangles
    /// that have as style those that are added to `styles`. Each one with the element it is of.
    pub(super) fn page_fill_jobs(&self, first: usize, styles: &mut El) -> Vec<(&'a E, El)> {
        let mut v: Vec<(&'a E, El)> = vec![];
        for m in self.master_pages.iter().take(MAX_PAGES) {
            let Some(layout) = m.attr("style:page-layout-name").and_then(|l| self.layout(l)) else { continue };
            let Some(props) = layout.child("style:page-layout-properties") else { continue };
            let size = |k: &str, d: &str| props.attr(k).filter(|v| length(v).is_some()).unwrap_or(d).to_string();
            let (w, h) = (size("fo:page-width", "21cm"), size("fo:page-height", "29.7cm"));
            if let Some(job) = page_fill_job(props, self.drawing_page(m), [w.clone(), h], first + v.len(), styles) {
                v.push((m, job));
            }
            for k in ["style:header-style", "style:footer-style"] {
                let Some(b) = layout.child(k).and_then(|h| h.child("style:header-footer-properties")).filter(|b| !v.iter().any(|x| std::ptr::eq(x.0, *b))) else { continue };
                if let Some(job) = page_fill_job(b, None, [w.clone(), "2cm".into()], first + v.len(), styles) {
                    v.push((b, job));
                }
            }
        }
        v
    }

    /// What is behind the page `m`, and the next one if this is only the first; `bands` are from
    /// where to where the header and the footer of each one go, from their edge.
    pub(super) fn page_fills(&mut self, p: &mut Page, pages: [(Option<&'a E>, Option<&'a E>); 2], bands: [[Option<(f32, f32)>; 2]; 2]) {
        let two = pages[1].0.is_some();
        for (k, (m, layout)) in pages.into_iter().enumerate() {
            let (Some(m), Some(layout)) = (m, layout) else { continue };
            let Some(props) = layout.child("style:page-layout-properties") else { continue };
            let margins = ["fo:margin-top", "fo:margin-right", "fo:margin-bottom", "fo:margin-left"].map(|k| props.attr(k).or(props.attr("fo:margin")).and_then(length).unwrap_or(56.7).max(0.));
            let (first, others) = (if two { k == 0 } else { p.header.first_line.is_some() || p.footer.first_line.is_some() }, !two || k == 1);
            for (i, set) in [&mut p.header, &mut p.footer].into_iter().enumerate() {
                let Some((from, to)) = bands[i][k] else { continue };
                let area = if i == 0 { (from, to) } else { (p.height - to, p.height - from) };
                for (_, b) in [(first, &mut set.first_line), (others, &mut set.normal), (others, &mut set.even_pages)].into_iter().filter(|b| b.0) {
                    hold_frames(b.as_deref_mut().unwrap_or_default(), area);
                }
            }
            // Each one goes before what is already there: the page is the last.
            for (i, kind) in ["style:header-style", "style:footer-style"].iter().enumerate() {
                let Some(b) = layout.child(kind).and_then(|h| h.child("style:header-footer-properties")) else { continue };
                let color = b.attr("fo:background-color").and_then(hex).filter(|c| p.background.as_ref() != Some(c));
                let Some((from, to)) = bands[i][k] else { continue };
                let (left, right) = (p.margin[3] + p.gutter, p.margin[1]);
                let edges = if i == 0 { [from, right, p.height - to, left] } else { [p.height - to, right, from, left] };
                let mut shape = self.shape_of(b);
                if let (None, Some(c)) = (&shape, color.and_then(|c| u32::from_str_radix(&c, 16).ok())) {
                    let mut s = Shape::fresh(Kind::Geom { prst: "rect".into(), aj: vec![] });
                    s.fill = Some(Fill::Solid(Color::from_rgb(c)));
                    shape = Some(s);
                }
                if let Some(f) = shape.and_then(|s| behind(s, p, edges)) {
                    in_header(if i == 0 { &mut p.header } else { &mut p.footer }, f, first, others);
                }
            }
            if let Some(f) = self.page_fill(m, p, margins) {
                in_header(&mut p.header, f, first, others);
            }
        }
    }

    /// The fill of a master page, if it is not just a colour; `margins` are those the file says.
    fn page_fill(&mut self, m: &'a E, p: &Page, margins: Edges) -> Option<Ins> {
        let shape = self.shape_of(m)?;
        let whole = self.drawing_page(m).and_then(|d| d.attr("draw:background-size")) == Some("full");
        behind(shape, p, if whole { [0.; 4] } else { margins })
    }
}

//! Drawing shapes of an ODT. They are read all together, the first time one is found, by the
//! reader of ODF drawings; their text is read here, as the rest of the document.
use super::*;
use crate::slides::dom::{El, Node};
use crate::slides::model::{Kind, Link, Shape};
use crate::slides::read_odp::in_text;
use crate::slides::Zip;

/// Most shapes of a document, counting those inside groups.
const MAX_SHAPES: usize = 20_000;

/// Shapes already read, waiting for the place where they are.
#[derive(Default)]
pub(super) struct Shapes<'a> {
    by_element: HashMap<*const E, Shape>,
    /// The element of each shape, by the number it has in `Shape::id`.
    elements: Vec<&'a E>,
    /// Index in `Doc::media` of each picture; `usize::MAX` if it could not be read.
    media: Vec<usize>,
    /// Taken by the group that has them.
    charts: Vec<Option<Chart>>,
    /// The number in `elements` of those that some line is glued to, by how the file calls them.
    glued: HashMap<&'a str, u32>,
}

/// Is it a drawing shape? Frames are not, except inside a group.
pub(super) fn is_shape(n: &str) -> bool {
    matches!(
        n,
        "draw:custom-shape" | "draw:rect" | "draw:ellipse" | "draw:circle" | "draw:line" | "draw:g" | "draw:polygon" | "draw:regular-polygon" | "draw:path" | "draw:connector" | "draw:polyline" | "draw:measure" | "draw:caption" | "dr3d:scene"
    )
}

/// Top-level shapes under `e`: also those in the text of another shape.
fn find<'a>(e: &'a E, in_group: bool, v: &mut Vec<&'a E>) {
    for c in e.elems() {
        if is_shape(&c.n) {
            if !in_group && !is_watermark(c) {
                v.push(c);
            }
            find(c, c.is("draw:g"), v);
        } else {
            find(c, in_group && c.is("draw:a"), v);
        }
    }
}

/// A shape as the reader of drawings wants it: numbered, and with its text only as a sign that
/// there is some.
fn drawing<'a>(e: &'a E, elements: &mut Vec<&'a E>) -> El {
    let mut r = El { n: e.n.as_str().into(), a: vec![], h: vec![] };
    let shape = is_shape(&e.n) || e.is("draw:frame") || e.is("draw:control");
    r.a = e.a.iter().filter(|(k, _)| !shape || !matches!(k.as_str(), "draw:id" | "xml:id" | "draw:start-shape" | "draw:end-shape" | "draw:layer")).map(|(k, v)| (k.as_str().into(), v.clone())).collect();
    if shape {
        r.a.push(("draw:id".into(), elements.len().to_string()));
        elements.push(e);
    }
    for h in &e.h {
        match h {
            H::T(t) => r.h.push(Node::T(t.clone())),
            H::E(c) if c.n.starts_with("text:") || c.is("table:table") => {
                if !c.h.is_empty() {
                    let mut p = El::new("text:p");
                    p.h.push(Node::T("x".into()));
                    r.h.push(Node::E(p));
                }
            }
            // A chart of a flat file is inside, with its table.
            H::E(c) if c.is("draw:object") => r.h.push(Node::E(copy(c))),
            H::E(c) if elements.len() < MAX_SHAPES || !is_shape(&c.n) && !c.is("draw:control") => r.h.push(Node::E(drawing(c, elements))),
            _ => {}
        }
    }
    r
}

/// The graphic styles and the definitions they name.
fn styles(root: Option<&E>, name: &str) -> El {
    let mut r = El::new(name);
    for e in root.into_iter().flat_map(|r| r.elems()) {
        let graphic = e.attr("style:family") == Some("graphic");
        if graphic || e.n.starts_with("draw:") {
            r.h.push(Node::E(copy(e)));
        }
    }
    r
}
pub(super) fn copy(e: &E) -> El {
    let mut r = El { n: e.n.as_str().into(), a: e.a.iter().map(|(k, v)| (k.as_str().into(), v.clone())).collect(), h: e.h.iter().map(|h| match h { H::E(c) => Node::E(copy(c)), H::T(t) => Node::T(t.clone()) }).collect() };
    crate::slides::dom::join_theme(&mut r);
    r
}

/// Calls `g` with a shape and all those inside it.
pub(in crate::text) fn each(f: &mut Shape, g: &mut dyn FnMut(&mut Shape)) {
    g(f);
    if let Kind::Group(v) = &mut f.kind {
        v.iter_mut().for_each(|h| each(h, g));
    }
}

/// Changes the index of every picture of a shape.
pub(in crate::text) fn remap(f: &mut Shape, m: &dyn Fn(usize) -> usize) {
    each(f, &mut |f| {
        if let Kind::Image { middle, .. } = &mut f.kind {
            *middle = m(*middle);
        }
        if let Some(crate::slides::model::Fill::Image { middle, .. }) = &mut f.fill {
            *middle = m(*middle);
        }
    });
}

/// ODF does not say the box of a group: it is that of its shapes, turned as they are seen. Returns
/// whether any of them is.
fn turned_group(f: &mut Shape) -> bool {
    let r = f.bbox;
    let Kind::Group(v) = &mut f.kind else { return r.rot % 180. != 0. };
    if v.iter_mut().fold(false, |any, x| turned_group(x) || any) {
        let ends = v.iter().map(|x| {
            let b = x.bbox;
            let (sin, cos) = b.rot.to_radians().sin_cos();
            let (w, h) = (b.w as f64, b.h as f64);
            let (across, down) = ((w * cos.abs() + h * sin.abs()) / 2., (w * sin.abs() + h * cos.abs()) / 2.);
            let (x, y) = (b.x as f64 + w / 2., b.y as f64 + h / 2.);
            [x - across, y - down, x + across, y + down]
        });
        if let Some(e) = ends.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).filter(|e| e.iter().all(|v| v.is_finite())) {
            let e = e.map(|v| v.round() as i64);
            f.bbox = crate::slides::model::Rect { x: e[0], y: e[1], w: e[2].saturating_sub(e[0]), h: e[3].saturating_sub(e[1]), ..r };
            return true;
        }
    }
    false
}

/// The frames with text under `e`.
fn frames<'a>(e: &'a E, v: &mut Vec<&'a E>) {
    for c in e.elems() {
        if c.is("draw:frame") && c.child("draw:text-box").is_some() {
            v.push(c);
        }
        frames(c, v);
    }
}

impl<'a> Reader<'a> {
    /// Whether a frame is filled with more than a colour.
    pub(super) fn has_rich_fill(&self, f: &E) -> bool {
        let chain = self.graphic(f);
        let fill = chain.iter().find_map(|s| s.child("style:graphic-properties")?.attr("draw:fill"));
        matches!(fill, Some("gradient" | "bitmap" | "hatch"))
    }

    fn read_shapes(&mut self) {
        let mut tops = vec![];
        if let Some(b) = self.content.child("office:body") {
            find(b, false, &mut tops);
        }
        let body = tops.len();
        self.master_pages.iter().for_each(|m| find(m, false, &mut tops));
        if tops.len() > MAX_SHAPES {
            self.doc.warn("El documento tiene demasiadas formas: algunas no se ven.");
            tops.truncate(MAX_SHAPES);
        }
        let mut found = Shapes::default();
        let flat = self.q.is_none();
        let mut jobs: Vec<(El, bool)> = vec![];
        for (i, e) in tops.iter().enumerate() {
            let mut job = El::new("office:text");
            job.h.push(Node::E(drawing(e, &mut found.elements)));
            jobs.push((job, i >= body && !flat));
        }
        let root = |automatic: Option<&E>, common: Option<&E>| {
            let mut r = El::new("office:document");
            r.h = vec![Node::E(styles(common, "office:styles")), Node::E(styles(automatic, "office:automatic-styles"))];
            r
        };
        let find_root = |n: &str| self.roots_s.iter().find(|r| r.is(n)).copied();
        let mut content = root(self.auto_c, None);
        let mut common = root(find_root("office:automatic-styles"), find_root("office:styles"));
        if let Some(Node::E(of_pages)) = common.h.last_mut() {
            for (e, job) in self.page_fill_jobs(tops.len(), of_pages) {
                tops.push(e);
                jobs.push((job, true));
            }
        }
        // The fills of the frames, as rectangles with their style.
        let mut boxes = vec![];
        if let Some(b) = self.content.child("office:body") {
            frames(b, &mut boxes);
        }
        let in_body = boxes.len();
        self.master_pages.iter().for_each(|m| frames(m, &mut boxes));
        for (i, f) in boxes.into_iter().enumerate().filter(|(_, f)| self.has_rich_fill(f)).take(MAX_SHAPES) {
            let mut r = El::new("draw:rect");
            r.a = vec![("svg:x".into(), "0cm".into()), ("svg:y".into(), "0cm".into())];
            for (k, usual) in [("draw:style-name", None), ("svg:width", Some("4cm")), ("svg:height", Some("2cm"))] {
                r.a.extend(f.attr(k).or(usual).map(|v| (k.into(), v.to_string())));
            }
            let mut job = El::new("office:text");
            job.h.push(Node::E(r));
            tops.push(f);
            jobs.push((job, i >= in_body && !flat));
        }
        // The pictures of a flat ODT are in the XML: they are taken out to a package.
        let package;
        let bytes: &[u8] = match self.bytes {
            Some(b) => b,
            None => {
                let (mut images, mut total) = (vec![], 0);
                let mut all = jobs.iter_mut().map(|j| &mut j.0).chain([&mut content, &mut common]);
                if all.any(|e| crate::slides::extract_binaries(e, &mut images, &mut total).is_err()) {
                    self.doc.warn("Las formas de dibujo no se ven.");
                    return;
                }
                package = crate::text::zip(images, false).unwrap_or_default();
                &package
            }
        };
        let Ok(mut z) = Zip::from_bytes(bytes) else { return };
        let r = in_text::read(&content, &common, &jobs, &mut z);
        for m in &r.media {
            let i = match (self.media.get(&m.origin), z.read(&m.origin)) {
                (Some(i), _) => *i,
                (None, Some(data)) => {
                    let i = self.add_media(data, Some(&m.origin));
                    if !flat {
                        self.media.insert(m.origin.clone(), i);
                    }
                    i
                }
                _ => usize::MAX,
            };
            found.media.push(i);
        }
        found.charts = r.charts.into_iter().map(|c| Some(c.into())).collect();
        for w in r.warnings {
            let mut c = w.chars();
            let w: String = c.next().into_iter().flat_map(|f| f.to_uppercase()).chain(c).chain(['.']).collect();
            self.doc.warn(&w);
        }
        for (e, f) in tops.into_iter().zip(r.shapes) {
            if let Some(f) = f {
                found.by_element.insert(e, f);
            }
        }
        let wanted: HashSet<&str> = found.elements.iter().filter(|e| e.is("draw:connector")).flat_map(|e| [e.attr("draw:start-shape"), e.attr("draw:end-shape")]).flatten().collect();
        for (i, e) in found.elements.iter().enumerate().filter(|_| !wanted.is_empty()) {
            for name in [e.attr("draw:id"), e.attr("xml:id")].into_iter().flatten().filter(|n| wanted.contains(n)) {
                found.glued.entry(name).or_insert(i as u32);
            }
        }
        self.joined = !found.glued.is_empty();
        self.shapes = Some(found);
    }

    /// What was read for an element, with the pictures of the document.
    pub(super) fn shape_of(&mut self, e: &'a E) -> Option<Shape> {
        if self.shapes.is_none() {
            self.read_shapes();
        }
        let all = self.shapes.get_or_insert_default();
        // The same element may come twice: in a deletion, or in the header of several pages.
        let mut shape = all.by_element.get(&(e as *const E)).cloned()?;
        remap(&mut shape, &|i| all.media.get(i).copied().unwrap_or(usize::MAX));
        Some(shape)
    }

    /// The shape of an element, with its text and its place.
    pub(super) fn figure(&mut self, e: &'a E) -> Option<Ins> {
        let Some(mut shape) = self.shape_of(e) else {
            self.doc.warn("Alguna forma de dibujo no se ve.");
            return None;
        };
        turned_group(&mut shape);
        let elements = std::mem::take(&mut self.shapes.get_or_insert_default().elements);
        let mut own = std::mem::take(&mut self.shapes.get_or_insert_default().charts);
        let glued = std::mem::take(&mut self.shapes.get_or_insert_default().glued);
        let (mut with_text, mut charts, mut controls) = (vec![], vec![], vec![]);
        each(&mut shape, &mut |f| {
            if let Kind::Connector(_) = f.kind {
                crate::slides::read_odp::resolve_links(std::slice::from_mut(f));
            }
            if let Kind::Chart(i) = &mut f.kind {
                let c = own.get_mut(*i).and_then(Option::take);
                *i = charts.len();
                charts.push(c.unwrap_or_default());
            }
            if let Some((i, e)) = f.id.take().and_then(|i| Some((i, *elements.get(i as usize)?))) {
                if e.is("draw:control") {
                    f.extras.push((crate::slides::extras::CONTROL.into(), controls.len().to_string()));
                    controls.push(e);
                }
                if f.text.is_some() {
                    f.id = Some(i);
                    with_text.push((i, e));
                }
                if !glued.is_empty() {
                    let end = |k: &str, at: &str| Some((*glued.get(e.attr(k)?)?, crate::slides::read_odp::connection(e.attr(at))));
                    let link = Link { begin: end("draw:start-shape", "draw:start-glue-point"), end: end("draw:end-shape", "draw:end-glue-point") };
                    f.link = Some(link).filter(|l| e.is("draw:connector") && (l.begin.is_some() || l.end.is_some()));
                    f.id = Some(i);
                }
            }
            if let Some(t) = &mut f.text {
                t.paragraphs.clear();
            }
            // As in frames, the title when there is no description.
            if f.description.is_none() {
                f.description = f.extras.iter().find(|x| x.0 == "title").map(|x| x.1.clone());
            }
        });
        if let Some(s) = &mut self.shapes {
            (s.elements, s.charts, s.glued) = (elements, own, glued);
        }
        let texts = with_text.into_iter().map(|(i, e)| (i, self.shape_text(e))).collect();
        let mut controls = controls.into_iter().map(|e| self.control(e));
        each(&mut shape, &mut |f| {
            let Some(x) = f.extras.iter_mut().find(|x| x.0 == crate::slides::extras::CONTROL) else { return };
            if let (Some(Some(Ins::Image(im))), Kind::Image { middle, .. }) = (controls.next(), &mut f.kind) {
                *middle = im.middle;
                x.1 = im.kept.control.as_deref().unwrap_or_default().to_string();
            }
        });
        drop(controls);
        let mut anchor = self.anchor_of(e);
        if let Some(a) = &mut anchor {
            // Lines, groups and turned shapes say where they are in other ways.
            let points = |v: i64| (v as f64 / crate::slides::model::PT) as f32;
            (a.x, a.y) = (points(shape.bbox.x), points(shape.bbox.y));
            if self.graphic(e).iter().all(|s| s.child("style:graphic-properties").is_none_or(|p| p.attr("style:wrap").is_none())) {
                a.fitting = Wrap::InFront;
            }
        }
        let mut room = [0.; 4];
        if anchor.is_none() && shape.bbox.rot == 0. {
            let styles = self.graphic(e);
            let margin = |k: &str| styles.iter().find_map(|s| s.child("style:graphic-properties")?.attr(k)).and_then(length);
            room = ["top", "right", "bottom", "left"].map(|k| margin(&format!("fo:margin-{k}")).or_else(|| margin("fo:margin")).unwrap_or(0.).clamp(0., 500.));
        }
        let kept = crate::text::kept::FrameKept { word: super::word_kept::frame_from_odf(&said_of(e), &self.frame_says(e)), ..Default::default() };
        Some(Ins::Figure(Box::new(Figure { shape, charts, texts, anchor, room, kept })))
    }

    /// Once all is read, what the lines are glued to.
    pub(super) fn settle_lines(&mut self) {
        if self.joined {
            crate::text::joints::settle(&mut self.doc, false, &Some);
        }
    }
    /// The graphic style of a shape and those it comes from.
    pub(super) fn graphic(&self, e: &E) -> Vec<&'a E> {
        let mut v = vec![];
        let mut g = e.attr("draw:style-name").and_then(|s| self.style_el("graphic", s));
        while let Some(s) = g.filter(|_| v.len() < 12) {
            v.push(s);
            g = s.attr("style:parent-style-name").and_then(|p| self.common.get(&("graphic", p)).copied());
        }
        v
    }

    /// Paragraphs of a shape. Those without a style of the document take the formatting of the shape.
    fn shape_text(&mut self, e: &'a E) -> Vec<Block> {
        let mut chain: Vec<&'a E> = e.attr("draw:text-style-name").and_then(|n| self.style_el("paragraph", n)).into_iter().collect();
        chain.extend(self.graphic(e));
        let (mut pp, mut pc) = (PropP::default(), PropC::default());
        for s in chain.iter().rev() {
            if let Some(p) = s.child("style:paragraph-properties") {
                let p = self.para_props_of(p, None, None, None);
                pp.align = p.align.or(pp.align);
                pp.left = p.left.or(pp.left);
                pp.right = p.right.or(pp.right);
                pp.first_line = p.first_line.or(pp.first_line);
            }
            if let Some(t) = s.child("style:text-properties") {
                let t = self.rp_of(t, 12.);
                pc.over(&t);
            }
        }
        let outside = std::mem::take(&mut self.loose);
        let mut v = vec![];
        let inside = e.elems().find(|c| c.n.ends_with(":text-box")).unwrap_or(e);
        for c in inside.elems().filter(|c| !is_shape(&c.n)) {
            let own = match c.attr("text:style-name") {
                Some(n) => self.auto("paragraph", n).is_none_or(|a| a.attr("style:parent-style-name").is_some()),
                None => !matches!(c.n.as_str(), "text:p" | "text:h"),
            };
            let mut b = self.block(c);
            if !own {
                for x in &mut b {
                    if let Block::P(p) = x {
                        inherit(p, &pp, &pc);
                    }
                }
            }
            v.extend(b);
        }
        self.loose = outside;
        v
    }
}

/// Puts under the formatting of a paragraph that of its shape.
fn inherit(p: &mut Paragraph, pp: &PropP, pc: &PropC) {
    p.pp.align = p.pp.align.or(pp.align);
    p.pp.left = p.pp.left.or(pp.left);
    p.pp.right = p.pp.right.or(pp.right);
    p.pp.first_line = p.pp.first_line.or(pp.first_line);
    let under = |x: &mut PropC| {
        let mut b = pc.clone();
        b.over(x);
        *x = b;
    };
    under(&mut p.pc);
    for i in &mut p.ins {
        if let Ins::Text { pc, .. } | Ins::Tab { pc } | Ins::Field { pc, .. } = i {
            under(pc);
        }
    }
}

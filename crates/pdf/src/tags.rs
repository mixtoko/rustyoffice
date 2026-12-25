//! Tagged PDF: the logical structure of the document (headings, paragraphs, lists, tables,
//! figures, links and notes) and what on each page belongs to what. Whatever is not content
//! (headers, footers, page numbers, rules and backgrounds) is marked as an artifact.
use crate::{n, string, Writer};
use document::{Block, Document, Drawing, Paragraph, RunContent};
use layout::{After, Page};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// No document needs more; past this, the rest is left as plain content of the root.
const MAX_NODES: usize = 1_000_000;
const MAX_DEPTH: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Document,
    /// Level 1 to 6.
    H(u8),
    P,
    L,
    LI,
    LBody,
    Table,
    TR,
    TH,
    TD,
    Figure,
    Link,
    Note,
    Form,
    Annot,
    Div,
}
impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Document => "Document",
            Role::H(1) => "H1",
            Role::H(2) => "H2",
            Role::H(3) => "H3",
            Role::H(4) => "H4",
            Role::H(5) => "H5",
            Role::H(_) => "H6",
            Role::P => "P",
            Role::L => "L",
            Role::LI => "LI",
            Role::LBody => "LBody",
            Role::Table => "Table",
            Role::TR => "TR",
            Role::TH => "TH",
            Role::TD => "TD",
            Role::Figure => "Figure",
            Role::Link => "Link",
            Role::Note => "Note",
            Role::Form => "Form",
            Role::Annot => "Annot",
            Role::Div => "Div",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub role: Role,
    /// The root is its own parent.
    pub parent: u32,
    pub alt: Option<String>,
}

/// The logical structure, and how to find what each page shows in it.
#[derive(Clone, Debug, Default)]
pub struct Structure {
    /// Language of the document, such as `es-ES`.
    pub lang: String,
    /// The first one is the root (`Document`).
    pub nodes: Vec<Node>,
    /// Node of the text of each paragraph, by its identifier.
    pub paragraphs: HashMap<u32, u32>,
    /// Paragraphs that are not content: headers and footers.
    pub artifacts: HashSet<u32>,
    /// Figure of each object: paragraph and position in it.
    pub figures: HashMap<(u32, u32), u32>,
}
impl Structure {
    /// A root and nothing else: each page's text is grouped by paragraphs as it comes, which is
    /// what slides and drawings have.
    pub fn plain(lang: &str) -> Structure {
        Structure { lang: lang.into(), nodes: vec![Node { role: Role::Document, parent: 0, alt: None }], ..Default::default() }
    }
    fn add(&mut self, role: Role, parent: u32) -> u32 {
        if self.nodes.len() >= MAX_NODES {
            return parent;
        }
        self.nodes.push(Node { role, parent, alt: None });
        self.nodes.len() as u32 - 1
    }
}

/// What a drawing is for a reader: a figure, a box with paragraphs, or nothing.
enum Kind<'a> {
    Figure,
    Text(&'a [Block]),
    Decoration,
}
fn kind(d: &Drawing) -> Kind<'_> {
    match d {
        Drawing::Image { .. } | Drawing::Chart(_) | Drawing::Group(_) => Kind::Figure,
        Drawing::Rect { blocks, .. } => Kind::Text(blocks),
        Drawing::Figure { inside: Some(d), .. } | Drawing::Washout(d) | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => kind(d),
        Drawing::Art(a) => a.inside.iter().map(|d| kind(d)).find(|k| !matches!(k, Kind::Decoration)).unwrap_or(Kind::Decoration),
        Drawing::Label(l) if l.watermark => Kind::Decoration,
        Drawing::Label(_) => Kind::Figure,
        _ => Kind::Decoration,
    }
}

struct Builder<'a> {
    s: Structure,
    d: &'a Document,
    depth: usize,
}
impl Builder<'_> {
    fn blocks(&mut self, v: &[Block], parent: u32) {
        if self.depth > MAX_DEPTH {
            return;
        }
        self.depth += 1;
        // Open lists: level and node of the list and of its last item.
        let mut lists: Vec<(usize, u32, u32)> = vec![];
        for b in v.iter().filter(|b| !b.is_deleted()) {
            match b {
                Block::Paragraph(p) => match p.prop.num.filter(|_| p.mark.is_some()) {
                    Some((_, level)) => {
                        let level = level.min(8);
                        while lists.last().is_some_and(|l| l.0 > level) {
                            lists.pop();
                        }
                        if lists.last().is_none_or(|l| l.0 < level) {
                            let up = lists.last().map_or(parent, |l| l.2);
                            let l = self.s.add(Role::L, up);
                            lists.push((level, l, l));
                        }
                        let Some(top) = lists.last_mut() else { continue };
                        let li = self.s.add(Role::LI, top.1);
                        top.2 = li;
                        let body = self.s.add(Role::LBody, li);
                        self.paragraph(p, body, parent);
                    }
                    None => {
                        lists.clear();
                        let role = match p.prop.outline {
                            Some(k) if k < 6 && !p.text().trim().is_empty() => Role::H(k + 1),
                            _ => Role::P,
                        };
                        let n = self.s.add(role, parent);
                        self.paragraph(p, n, parent);
                    }
                },
                Block::Table(t) => {
                    lists.clear();
                    let table = self.s.add(Role::Table, parent);
                    let rows: Vec<_> = t.rows.iter().filter(|r| !r.deleted).collect();
                    let header = rows.iter().take_while(|r| r.header).count();
                    for (i, r) in rows.iter().enumerate() {
                        let tr = self.s.add(Role::TR, table);
                        for c in r.cells.iter().filter(|c| c.union != document::UnionV::Continue) {
                            let td = self.s.add(if i < header && header < rows.len() { Role::TH } else { Role::TD }, tr);
                            self.blocks(&c.blocks, td);
                        }
                    }
                }
            }
        }
        self.depth -= 1;
    }
    /// The text of a paragraph goes in `node`; its figures inside it, its boxes after it.
    fn paragraph(&mut self, p: &Paragraph, node: u32, parent: u32) {
        if p.id != 0 {
            self.s.paragraphs.insert(p.id, node);
        }
        let mut at = 0u32;
        for t in &p.chunks {
            match &t.content {
                RunContent::Object(o) => match kind(&o.drawing) {
                    Kind::Figure => {
                        let f = self.s.add(Role::Figure, node);
                        let alt = o.alt.trim();
                        if let Some(x) = self.s.nodes.get_mut(f as usize).filter(|_| !alt.is_empty() && f != node) {
                            x.alt = Some(alt.chars().take(2000).collect());
                        }
                        self.s.figures.insert((p.id, at), f);
                    }
                    Kind::Text(b) => {
                        let div = self.s.add(Role::Div, parent);
                        self.blocks(b, div);
                    }
                    Kind::Decoration => {}
                },
                RunContent::Note(i) => {
                    if let Some(x) = self.d.notes.get(*i) {
                        let note = self.s.add(Role::Note, node);
                        self.blocks(&x.blocks, note);
                    }
                }
                _ => {}
            }
            at += t.content.len() as u32;
        }
    }
}

/// The structure of a text document.
pub fn from_document(d: &Document, lang: &str) -> Structure {
    let mut b = Builder { s: Structure::plain(lang), d, depth: 0 };
    for s in &d.sections {
        b.blocks(&s.blocks, 0);
    }
    // Headers and footers are repeated on every page: they are not content.
    let mut seen = HashSet::new();
    for s in &d.sections {
        for z in s.headers.iter().chain(&s.footers).flatten() {
            if seen.insert(std::sync::Arc::as_ptr(z)) {
                document::paragraphs(z, &mut |p| {
                    b.s.artifacts.insert(p.id);
                });
            }
        }
    }
    b.s.artifacts.remove(&0);
    b.s
}

// ---------- While writing ----------

/// What a part of a page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tag {
    Artifact,
    Node(u32),
}
/// A child of an element, in reading order.
enum Kid {
    Node(u32),
    /// Page and MCID.
    Content(usize, u32),
    /// Annotation object and its page.
    Object(usize, usize),
}
struct Out {
    role: Role,
    parent: u32,
    alt: Option<String>,
    /// Its object, once it has something.
    id: usize,
    kids: Vec<Kid>,
}
/// What is known of a page while it is written.
pub(crate) struct PageTags {
    /// Paragraph of each text of the page, and the number of that paragraph on the page.
    texts: Vec<(u32, u32)>,
    /// Texts and their commands come in the same order: where the last one was found.
    cursor: usize,
    mcid: u32,
    /// Element of each MCID.
    parents: Vec<u32>,
    /// What is open in the content stream.
    pub open: Option<Tag>,
    page: usize,
}

pub(crate) struct Tagger {
    s: Structure,
    out: Vec<Option<Out>>,
    /// Elements of the MCIDs of each page.
    parent_tree: Vec<Vec<u32>>,
    /// Elements of the annotations, by their `StructParent`.
    annotations: Vec<u32>,
    /// Paragraphs without an identifier on each page: page and number.
    loose: HashMap<(usize, u32), u32>,
    links: HashMap<(usize, usize), u32>,
    /// Some figure has no alternative text.
    pub missing_alt: bool,
}

impl Tagger {
    pub(crate) fn new(s: Structure, pages: usize) -> Tagger {
        let out = (0..s.nodes.len()).map(|_| None).collect();
        Tagger { s, out, parent_tree: vec![vec![]; pages], annotations: vec![], loose: HashMap::new(), links: HashMap::new(), missing_alt: false }
    }
    fn new_node(&mut self, role: Role, parent: u32) -> u32 {
        if self.s.nodes.len() >= MAX_NODES {
            return parent;
        }
        self.s.nodes.push(Node { role, parent, alt: None });
        self.out.push(None);
        self.s.nodes.len() as u32 - 1
    }
    /// Gives the element and its parents an object, linking each one to its parent the first
    /// time: so the children go in the order their content comes.
    fn reach(&mut self, w: &mut Writer, n: u32) {
        let i = n as usize;
        if self.out.get(i).is_none_or(|o| o.is_some()) {
            return;
        }
        let x = &self.s.nodes[i];
        let up = x.parent;
        self.out[i] = Some(Out { role: x.role, parent: up, alt: x.alt.clone(), id: w.reserve(), kids: vec![] });
        if n == 0 {
            return;
        }
        self.reach(w, up);
        if let Some(Some(o)) = self.out.get_mut(up as usize) {
            o.kids.push(Kid::Node(n));
        }
    }
    pub(crate) fn begin_page(&self, p: &Page, page: usize) -> PageTags {
        let mut texts = Vec::with_capacity(p.texts.len());
        // Paragraph of each run of texts up to an end of paragraph: what has no paragraph of
        // its own (a list marker, a note's mark) is part of the one it is drawn with.
        let (mut first, mut from, mut k) = (0, 0, 0);
        for (i, t) in p.texts.iter().enumerate() {
            if first == 0 {
                first = t.source.p;
            }
            texts.push((t.source.p, k));
            if t.following == After::Paragraph || i + 1 == p.texts.len() {
                for x in &mut texts[from..] {
                    if x.0 == 0 {
                        x.0 = first;
                    }
                }
                (first, from, k) = (0, i + 1, k + 1);
            }
        }
        PageTags { texts, cursor: 0, mcid: 0, parents: vec![], open: None, page }
    }
    /// The text of the page a text command draws: the same shape (repeated words share it) at
    /// the same place, looked for near the last one found.
    fn text_of(p: &Page, t: &mut PageTags, shape: &std::sync::Arc<render::Shape>, (x, y): (f32, f32)) -> Option<(u32, u32)> {
        const NEAR: usize = 256;
        let n = p.texts.len();
        let is = |i: usize| std::sync::Arc::ptr_eq(&p.texts[i].shape, shape) && p.texts[i].along(x, y).abs() < 0.05;
        let ahead = t.cursor..n.min(t.cursor + NEAR);
        let found = ahead.clone().find(|i| is(*i)).or_else(|| (t.cursor.saturating_sub(NEAR)..t.cursor).rev().find(|i| is(*i))).or_else(|| (0..n).find(|i| !ahead.contains(i) && is(*i)))?;
        t.cursor = found + 1;
        t.texts.get(found).copied()
    }
    /// The figure an object of the page is, if a point falls inside it.
    fn figure_at(&self, p: &Page, x: f32, y: f32) -> Option<u32> {
        let within = |o: &&layout::PageObject| {
            let (x, y) = o.flat(x, y);
            x >= o.bbox[0] - 0.5 && y >= o.bbox[1] - 0.5 && x <= o.bbox[0] + o.bbox[2] + 0.5 && y <= o.bbox[1] + o.bbox[3] + 0.5
        };
        p.objects.iter().rev().filter(within).find_map(|o| self.s.figures.get(&(o.source.p, o.source.begin)).copied())
    }
    /// What a command belongs to.
    pub(crate) fn tag_of(&mut self, o: &render::Command, p: &Page, t: &mut PageTags, links: bool) -> Option<Tag> {
        use render::Command as C;
        let (x, y) = match o {
            C::Clip { .. } | C::EndClip | C::ScreenOnly(_) => return None,
            C::Text { shape, x, y, size, rotation, .. } => {
                if let Some((para, k)) = Self::text_of(p, t, shape, (*x, *y)) {
                    if self.s.artifacts.contains(&para) {
                        return Some(Tag::Artifact);
                    }
                    let node = match self.s.paragraphs.get(&para) {
                        Some(n) => *n,
                        None if para == 0 => match self.loose.get(&(t.page, k)) {
                            Some(n) => *n,
                            None => {
                                let n = self.new_node(Role::P, 0);
                                self.loose.insert((t.page, k), n);
                                n
                            }
                        },
                        // A paragraph of something not in the structure (a header in a box).
                        None => return Some(Tag::Artifact),
                    };
                    // A link inside the paragraph.
                    let (sin, cos) = rotation.to_radians().sin_cos();
                    let (cx, cy) = (*x + size * 0.3 * (cos - sin), *y - size * 0.3 * (cos + sin));
                    if links {
                        if let Some(i) = p.links.iter().position(|l| l.holds(cx, cy)) {
                            return Some(Tag::Node(self.link(t.page, i, node)));
                        }
                    }
                    return Some(Tag::Node(node));
                }
                (*x, *y)
            }
            C::Rect { x, y, w, h, .. } | C::Overlay { x, y, w, h, .. } => (x + w / 2., y + h / 2.),
            C::Image { x, y, w, h, .. } => (x + w / 2., y + h / 2.),
            C::Line { x0, y0, x1, y1, .. } => ((x0 + x1) / 2., (y0 + y1) / 2.),
            C::Polygon { points, .. } => points.first().copied().unwrap_or_default(),
            C::Figure(g) => g.contours.iter().flat_map(|c| c.0.first()).next().copied().unwrap_or_default(),
        };
        Some(self.figure_at(p, x, y).map_or(Tag::Artifact, Tag::Node))
    }
    /// The element of a link of the page, inside the element of its text.
    pub(crate) fn link(&mut self, page: usize, i: usize, parent: u32) -> u32 {
        if let Some(n) = self.links.get(&(page, i)) {
            return *n;
        }
        let n = self.new_node(Role::Link, parent);
        self.links.insert((page, i), n);
        n
    }
    /// Opens what the next command belongs to, closing what was open.
    pub(crate) fn switch(&mut self, w: &mut Writer, t: &mut PageTags, tag: Option<Tag>, s: &mut crate::Content) {
        if t.open == tag {
            return;
        }
        if t.open.is_some() {
            s.push_str("EMC\n");
        }
        t.open = tag;
        match tag {
            None => {}
            Some(Tag::Artifact) => s.push_str("/Artifact BMC\n"),
            Some(Tag::Node(n)) => {
                self.reach(w, n);
                let role = self.s.nodes.get(n as usize).map_or(Role::P, |x| x.role);
                let _ = writeln!(s, "/{} <</MCID {}>> BDC", role.name(), t.mcid);
                if let Some(Some(o)) = self.out.get_mut(n as usize) {
                    o.kids.push(Kid::Content(t.page, t.mcid));
                }
                t.parents.push(n);
                t.mcid += 1;
            }
        }
    }
    /// Closes the page; its entry in the parent tree.
    pub(crate) fn end_page(&mut self, w: &mut Writer, mut t: PageTags, s: &mut crate::Content) {
        self.switch(w, &mut t, None, s);
        if let Some(v) = self.parent_tree.get_mut(t.page) {
            *v = t.parents;
        }
    }
    /// An annotation of a page, as a child of `parent` (or of a new element of `role`).
    /// Returns its `StructParent`.
    pub(crate) fn annotation(&mut self, w: &mut Writer, annot: usize, page: usize, node: u32) -> usize {
        self.reach(w, node);
        if let Some(Some(o)) = self.out.get_mut(node as usize) {
            o.kids.push(Kid::Object(annot, page));
        }
        self.annotations.push(node);
        self.parent_tree.len() + self.annotations.len() - 1
    }
    /// A new element for an annotation that has none of its own.
    pub(crate) fn element(&mut self, role: Role, parent: u32) -> u32 {
        self.new_node(role, parent)
    }
    pub(crate) fn node_of_paragraph(&self, p: u32) -> Option<u32> {
        self.s.paragraphs.get(&p).copied()
    }
    pub(crate) fn lang(&self) -> &str {
        &self.s.lang
    }
    /// Writes the elements and the root; returns the root's object.
    pub(crate) fn finish(&mut self, w: &mut Writer, pages: &[(usize, f32)]) -> usize {
        self.reach(w, 0);
        let mut ids: Vec<usize> = Vec::with_capacity(self.out.len());
        for o in &self.out {
            ids.push(o.as_ref().map_or(0, |o| o.id));
        }
        let root = w.reserve();
        for i in 0..self.out.len() {
            let Some(o) = self.out[i].take() else { continue };
            // The page of the element is that of its first content.
            let pg = o.kids.iter().find_map(|k| match k {
                Kid::Content(p, _) | Kid::Object(_, p) => Some(*p),
                Kid::Node(_) => None,
            });
            let mut k = String::new();
            for kid in &o.kids {
                match kid {
                    Kid::Node(c) => {
                        let _ = write!(k, "{} 0 R ", ids[*c as usize]);
                    }
                    Kid::Content(p, m) if Some(*p) == pg => {
                        let _ = write!(k, "{m} ");
                    }
                    Kid::Content(p, m) => {
                        let _ = write!(k, "<</Type/MCR/Pg {} 0 R/MCID {m}>> ", pages.get(*p).map_or(0, |x| x.0));
                    }
                    Kid::Object(a, p) => {
                        let _ = write!(k, "<</Type/OBJR/Obj {a} 0 R/Pg {} 0 R>> ", pages.get(*p).map_or(0, |x| x.0));
                    }
                }
            }
            let parent = if i == 0 { root } else { ids[o.parent as usize] };
            let mut s = format!("<</Type/StructElem/S/{}/P {parent} 0 R/K[{}]", o.role.name(), k.trim_end());
            if let Some(p) = pg.and_then(|p| pages.get(p)) {
                let _ = write!(s, "/Pg {} 0 R", p.0);
            }
            if o.role == Role::Figure {
                match &o.alt {
                    Some(a) => {
                        let _ = write!(s, "/Alt {}", string(a));
                    }
                    None => self.missing_alt = true,
                }
            }
            if i == 0 && !self.s.lang.is_empty() {
                let _ = write!(s, "/Lang {}", string(&self.s.lang));
            }
            s.push_str(">>");
            w.set(o.id, &s);
        }
        let mut nums = String::new();
        for (i, v) in self.parent_tree.iter().enumerate() {
            let list: String = v.iter().map(|n| format!("{} 0 R ", ids.get(*n as usize).copied().unwrap_or(0))).collect();
            let _ = write!(nums, "{i} [{}] ", list.trim_end());
        }
        let first = self.parent_tree.len();
        for (k, a) in self.annotations.iter().enumerate() {
            let _ = write!(nums, "{} {} 0 R ", first + k, ids.get(*a as usize).copied().unwrap_or(0));
        }
        let tree = w.object(&format!("<</Nums[{}]>>", nums.trim_end()));
        w.set(root, &format!("<</Type/StructTreeRoot/K {} 0 R/ParentTree {tree} 0 R/ParentTreeNextKey {}/RoleMap<<>>>>", ids[0], first + self.annotations.len()));
        root
    }
}

/// The rectangle of an annotation, in PDF coordinates.
pub(crate) fn rect(b: [f32; 4], height: f32) -> String {
    format!("[{} {} {} {}]", n(b[0]), n(height - b[1] - b[3]), n(b[0] + b[2]), n(height - b[1]))
}

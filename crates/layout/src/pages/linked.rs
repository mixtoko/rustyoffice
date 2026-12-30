//! Text boxes whose text goes on from one to the next. The first one of a chain has all the text;
//! each one shows the part that falls to it, with lines of its own width.
use super::{Engine, Piece};
use crate::paragraph::Break;
use document::{Block, BoxLink, Document, Drawing, Paragraph, RunContent, Table};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The boxes of a chain, by their order, with the width and height for the text.
#[derive(Default)]
struct Chain<'a> {
    text: Option<&'a [Block]>,
    /// Its text is in a header or a footer, which is laid out again on each page.
    area: bool,
    boxes: BTreeMap<u32, (f32, f32)>,
}
#[derive(Default)]
pub(super) struct Chains<'a> {
    found: HashMap<u32, Chain<'a>>,
    /// What each box of a chain shows. Those being laid out are here too, still empty.
    laid: HashMap<u32, HashMap<u32, Vec<Piece>>>,
}
/// Deeper than any drawing that is drawn.
const DEEP: usize = 60;
/// Higher than any page.
const MOST: f32 = 5000.;

/// The chain whose text has a paragraph.
pub(super) fn chain_of(d: &Document, p: u32) -> Option<u32> {
    if p == 0 || !d.linked_boxes {
        return None;
    }
    let mut chain = None;
    let mut look = |b: &[Block]| boxes(b, 0, &mut |l, text, _| {
        if l.seq == 0 && chain.is_none() {
            document::paragraphs(text, &mut |q| if q.id == p { chain = Some(l.id) });
        }
    });
    for s in &d.sections {
        look(&s.blocks);
        s.headers.iter().chain(&s.footers).flatten().for_each(|z| look(z));
    }
    d.notes.iter().for_each(|n| look(&n.blocks));
    chain
}
/// Whether a drawing has a box of that chain.
pub(super) fn has_chain(d: &Drawing, id: u32) -> bool {
    let mut has = false;
    drawing(d, (0., 0.), 0, &mut |l, _, _| has |= l.id == id);
    has
}
/// Goes through the text boxes of a drawing and those of some blocks, with their size.
fn drawing<'a>(d: &'a Drawing, (w, h): (f32, f32), depth: usize, f: &mut dyn FnMut(BoxLink, &'a [Block], (f32, f32))) {
    if depth > DEEP {
        return;
    }
    match d {
        Drawing::Rect { blocks, margin, linked, .. } => {
            if let Some(l) = linked {
                f(*l, blocks, ((w - margin[1] - margin[3]).max(4.), h - margin[0] - margin[2]));
            }
            boxes(blocks, depth + 1, f);
        }
        Drawing::Group(v) => v.iter().for_each(|(c, d)| drawing(d, (c[2], c[3]), depth + 1, f)),
        Drawing::Figure { inside: Some(d), .. } | Drawing::Grows(d) => drawing(d, (w, h), depth + 1, f),
        Drawing::Art(a) => a.inside.iter().for_each(|d| drawing(d, if a.letters.across { (h, w) } else { (w, h) }, depth + 1, f)),
        Drawing::Placed(d, ..) => drawing(d, (w, h), depth + 1, f),
        Drawing::Turned(d, _) => drawing(d, (h, w), depth + 1, f),
        _ => {}
    }
}
fn boxes<'a>(b: &'a [Block], depth: usize, f: &mut dyn FnMut(BoxLink, &'a [Block], (f32, f32))) {
    if depth > DEEP {
        return;
    }
    for x in b {
        match x {
            Block::Paragraph(p) => {
                for r in &p.chunks {
                    if let RunContent::Object(o) = &r.content {
                        drawing(&o.drawing, (o.width, o.height), depth + 1, f);
                    }
                }
            }
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| boxes(&c.blocks, depth + 1, f)),
        }
    }
}

impl<'a> Chains<'a> {
    fn of(d: &'a Document) -> Chains<'a> {
        let mut found: HashMap<u32, Chain> = HashMap::new();
        let mut add = |b: &'a [Block], area: bool| {
            boxes(b, 0, &mut |l, text, size| {
                let c = found.entry(l.id).or_default();
                // Of two with the same place, the first one counts.
                if l.seq == 0 && c.text.is_none() {
                    (c.text, c.area) = (Some(text), area);
                }
                c.boxes.entry(l.seq).or_insert(size);
            })
        };
        let mut seen = HashSet::new();
        for s in &d.sections {
            add(&s.blocks, false);
            for z in s.headers.iter().chain(&s.footers).flatten() {
                if seen.insert(z.as_ptr()) {
                    add(z, true);
                }
            }
        }
        d.notes.iter().for_each(|n| add(&n.blocks, false));
        found.retain(|_, c| c.text.is_some() && c.boxes.len() > 1);
        Chains { found, laid: HashMap::new() }
    }
}

/// Whether some box of the blocks from `from` to `until` of a section goes on in, or comes from,
/// one that is somewhere else: a change there reaches further than its own place.
pub(crate) fn reaches_out(d: &Document, sec: usize, from: usize, until: usize) -> bool {
    let Some(s) = d.sections.get(sec).filter(|_| d.linked_boxes) else { return false };
    let mut here = HashSet::new();
    let inside = from..until.min(s.blocks.len());
    boxes(s.blocks.get(inside.clone()).unwrap_or_default(), 0, &mut |l, _, _| {
        here.insert(l.id);
    });
    if here.is_empty() {
        return false;
    }
    let mut out = false;
    let mut look = |b: &[Block]| boxes(b, 0, &mut |l, _, _| out |= here.contains(&l.id));
    for (i, s) in d.sections.iter().enumerate() {
        if i == sec {
            look(&s.blocks[..inside.start]);
            look(&s.blocks[inside.end..]);
        } else {
            look(&s.blocks);
        }
        s.headers.iter().chain(&s.footers).flatten().for_each(|z| look(z));
    }
    d.notes.iter().for_each(|n| look(&n.blocks));
    out
}

/// Where the text goes while a chain is laid out.
struct Flow {
    boxes: Vec<(u32, f32, f32)>,
    out: Vec<Vec<Piece>>,
    at: usize,
    used: f32,
}
impl Flow {
    fn width(&self) -> f32 {
        self.boxes[self.at].1
    }
    /// Goes on to the next box if `height` more does not fit in this one. An empty one takes at
    /// least a line, and the last one all that is left.
    fn makes_room(&mut self, height: f32) -> bool {
        !self.out[self.at].is_empty() && self.used + height > self.boxes[self.at].2 + 0.5 && self.next()
    }
    fn next(&mut self) -> bool {
        let more = self.at + 1 < self.boxes.len();
        if more {
            self.at += 1;
            self.used = 0.;
        }
        more
    }
    fn put(&mut self, v: Vec<Piece>) {
        self.used += v.iter().map(|p| p.height).sum::<f32>();
        self.out[self.at].extend(v);
    }
}

impl<'a> Engine<'a> {
    fn chains(&mut self) -> &mut Chains<'a> {
        let doc = self.doc;
        self.chains.get_or_insert_with(|| Box::new(Chains::of(doc)))
    }
    /// Whether the text of a box goes on in another one.
    pub(super) fn goes_on(&mut self, l: Option<BoxLink>) -> bool {
        self.doc.linked_boxes && l.is_some_and(|l| self.chains().found.contains_key(&l.id))
    }
    /// The part of the text of its chain that a box shows. Nothing if it has only its own.
    pub(super) fn linked_part(&mut self, l: BoxLink, own: &[Block]) -> Option<Vec<Piece>> {
        if !self.doc.linked_boxes {
            return None;
        }
        let c = self.chains();
        let chain = c.found.get(&l.id)?;
        let text = chain.text?;
        // Another box that says to be the first one has a text of its own.
        if l.seq == 0 && !std::ptr::eq(text.as_ptr(), own.as_ptr()) {
            return None;
        }
        if let Some(v) = c.laid.get(&l.id) {
            return Some(v.get(&l.seq).cloned().unwrap_or_default());
        }
        let area = chain.area;
        let boxes = chain.boxes.iter().map(|(n, s)| (*n, s.0, s.1)).collect();
        // A box of the chain inside its own text shows nothing.
        c.laid.insert(l.id, HashMap::new());
        let v = self.flow(text, boxes, area);
        let part = v.get(&l.seq).cloned().unwrap_or_default();
        self.chains().laid.insert(l.id, v);
        Some(part)
    }
    /// The header and the footer of another page: their fields may show something else.
    pub(super) fn forget_areas(&mut self) {
        if let Some(c) = &mut self.chains {
            let found = &c.found;
            c.laid.retain(|id, _| found.get(id).is_none_or(|c| !c.area));
        }
    }

    fn flow(&mut self, b: &[Block], boxes: Vec<(u32, f32, f32)>, area: bool) -> HashMap<u32, Vec<Piece>> {
        self.depth += 1;
        let cell = std::mem::take(&mut self.in_cell);
        let body = self.in_body;
        self.in_body &= !area;
        let grown = std::mem::take(&mut self.in_grown);
        let grid = std::mem::take(&mut self.grid);
        let mut f = Flow { out: vec![vec![]; boxes.len()], boxes, at: 0, used: 0. };
        if self.depth < DEEP {
            let mut ant: Option<&Paragraph> = None;
            for (i, x) in b.iter().enumerate() {
                // On every page, only what can be seen.
                if self.stopped() || area && f.used > MOST {
                    break;
                }
                if self.doc.is_unseen(x) {
                    continue;
                }
                match x {
                    Block::Paragraph(p) => {
                        self.flow_paragraph(p, ant, b.get(i + 1), &mut f);
                        ant = Some(p);
                    }
                    Block::Table(t) => {
                        let x = &Block::Table(Table { float: None, ..t.clone() });
                        // Its rows go whole.
                        for r in self.stack_waiting(std::slice::from_ref(x), f.width()) {
                            f.makes_room(r.height);
                            f.put(vec![r]);
                        }
                        ant = None;
                    }
                }
            }
        }
        (self.in_cell, self.in_body, self.in_grown, self.grid) = (cell, body, grown, grid);
        self.depth -= 1;
        f.boxes.iter().map(|b| b.0).zip(f.out).collect()
    }
    fn flow_paragraph(&mut self, p: &Paragraph, ant: Option<&Paragraph>, next: Option<&Block>, f: &mut Flow) {
        let e = super::Edges::of(super::spaces(p, ant, next, self.doc.add_spacing), p, ant, next);
        self.says_page = false;
        let mut at = self.atoms(p);
        let says = std::mem::take(&mut self.says_page);
        let own = says.then(|| (std::sync::Arc::new(p.clone()), super::page_fields::Fields::of(p, self.doc)));
        let (mut i, mut first) = (0, true);
        loop {
            let w = f.width();
            let (mut l, mut j) = if at.is_empty() { (self.empty_line(p, w), 1) } else { self.line(p, &mut at, i, 0., w, w) };
            let above = if first { e.before } else { 0. };
            if f.makes_room(above + l.height - l.lead) && f.width() != w && !at.is_empty() {
                let w = f.width();
                (l, j) = self.line(p, &mut at, i, 0., w, w);
            }
            let says_it = self.in_body && !at.is_empty() && own.as_ref().is_some_and(|(_, f)| f.in_atoms(p, &at[i..j]));
            let atoms = if says_it { at[i..j].to_vec() } else { vec![] };
            // Always forwards.
            i = j.max(i + 1);
            let last = i >= at.len();
            let column = l.brk == Some(Break::Column);
            let mut v = vec![];
            let w = f.width();
            self.stack_line(p, l, &e, (first, last), (0., 0.), w, &mut 0, &mut v);
            if let Some(p) = own.as_ref().filter(|_| !atoms.is_empty()) {
                self.keep_line(p, (super::page_fields::Atoms::of(atoms), (0., w)), &e, (first, last), (0., 0.), w, 0, &mut v);
            }
            f.put(v);
            first = false;
            if last {
                break;
            }
            self.says_page |= says;
            // A column break goes to the next box.
            if column {
                f.next();
            }
        }
    }
}

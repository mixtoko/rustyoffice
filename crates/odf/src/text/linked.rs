//! Text boxes whose text goes on in the next one: `draw:chain-next-name` in ODF, and in Word a
//! number for the chain and the place of each box. The first one has all the text.
use super::dom::E;
use super::model::*;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The largest number both attributes of Word can have.
const MOST: u32 = 65_535;

/// The place in its chain of each frame with a name.
#[derive(Default)]
pub(super) struct Chains(HashMap<String, BoxLink>);
impl Chains {
    /// Goes through the frames once. What makes no sense gives no link: names that are not there,
    /// two boxes that go on in the same one, circles, and boxes with a text of their own.
    pub fn read(roots: &[&E]) -> Chains {
        fn frames<'e>(e: &'e E, boxes: &mut HashMap<&'e str, &'e E>, order: &mut Vec<&'e str>) {
            for x in e.elems() {
                if let (true, Some(n), Some(t)) = (x.is("draw:frame"), x.attr("draw:name"), x.child("draw:text-box")) {
                    if !boxes.contains_key(n) {
                        order.push(n);
                        boxes.insert(n, t);
                    }
                }
                frames(x, boxes, order);
            }
        }
        let (mut boxes, mut order) = (HashMap::new(), vec![]);
        roots.iter().for_each(|r| frames(r, &mut boxes, &mut order));
        let next: HashMap<&str, &str> = boxes.iter().filter_map(|(n, t)| Some((*n, t.attr("draw:chain-next-name")?))).collect();
        let empty = |t: &E| t.text().trim().is_empty() && t.find("draw:frame").is_none() && t.find("table:table").is_none();
        let mut before: HashMap<&str, &str> = HashMap::new();
        let mut looked = HashSet::new();
        for n in &order {
            if let Some(t) = next.get(n).filter(|t| **t != *n && looked.insert(**t) && boxes.get(**t).is_some_and(|b| empty(b))) {
                before.insert(t, n);
            }
        }
        let mut found = HashMap::new();
        let mut chain = 0;
        for first in order.iter().filter(|n| !before.contains_key(**n)) {
            let (mut at, mut seq) = (*first, 0);
            while let Some(t) = next.get(at).filter(|t| before.get(**t) == Some(&at)) {
                if seq == 0 {
                    if chain == MOST {
                        return Chains(found);
                    }
                    chain += 1;
                    found.insert(at.to_string(), BoxLink { chain, seq });
                } else if seq == MOST {
                    break;
                }
                seq += 1;
                found.insert(t.to_string(), BoxLink { chain, seq });
                at = t;
            }
        }
        Chains(found)
    }
    pub fn of(&self, frame: Option<&str>) -> Option<BoxLink> {
        self.0.get(frame?).copied()
    }
}

/// The chains of a document that is being written.
#[derive(Default)]
pub(super) struct Names {
    all: BTreeSet<(u32, u32)>,
    written: HashSet<BoxLink>,
}
impl Names {
    pub fn of(d: &Doc) -> Names {
        fn blocks(b: &[Block], v: &mut BTreeSet<(u32, u32)>) {
            for x in b {
                match x {
                    Block::T(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| blocks(&c.blocks, v)),
                    Block::Index(x) => blocks(&x.blocks, v),
                    Block::P(p) => {
                        for i in &p.ins {
                            match i {
                                Ins::TextBox(b) => {
                                    v.extend(b.link.map(|l| (l.chain, l.seq)));
                                    blocks(&b.blocks, v);
                                }
                                Ins::Note { body, .. } => blocks(body, v),
                                Ins::Figure(f) => f.texts.iter().for_each(|t| blocks(&t.1, v)),
                                _ => {}
                            }
                        }
                    }
                    Block::Open(_) | Block::Close(_) => {}
                }
            }
        }
        let mut all = BTreeSet::new();
        for s in &d.sections {
            blocks(&s.blocks, &mut all);
            for h in [&s.page.header, &s.page.footer] {
                [&h.normal, &h.first_line, &h.even_pages].into_iter().flatten().for_each(|z| blocks(z, &mut all));
            }
        }
        Names { all, written: HashSet::new() }
    }
    fn name(l: BoxLink) -> String {
        format!("Enlazado{}-{}", l.chain, u64::from(l.seq) + 1)
    }
    /// The name of a box and that of the one where its text goes on; nothing if it is not linked.
    pub fn next(&mut self, l: BoxLink) -> Option<(String, Option<String>)> {
        // Two in the same place would have the same name.
        if !self.all.contains(&(l.chain, 0)) || !self.written.insert(l) {
            return None;
        }
        let next = self.all.range((l.chain, l.seq.saturating_add(1))..=(l.chain, u32::MAX)).next().filter(|_| l.seq < u32::MAX);
        if l.seq == 0 && next.is_none() {
            return None;
        }
        Some((Self::name(l), next.map(|(chain, seq)| Self::name(BoxLink { chain: *chain, seq: *seq }))))
    }
}

/// The place that a box of Word says.
pub(super) fn of_word(w: &E) -> Option<BoxLink> {
    let n = |e: &E, k: &str| e.attr(k)?.trim().parse::<u32>().ok();
    match w.child("wps:linkedTxbx") {
        Some(l) => Some(BoxLink { chain: n(l, "id")?, seq: n(l, "seq").filter(|s| *s > 0)? }),
        None => Some(BoxLink { chain: n(w.child("wps:txbx")?, "id")?, seq: 0 }),
    }
}

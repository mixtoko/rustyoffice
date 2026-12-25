//! What the lines of a text document are glued to: `draw:start-shape` and `draw:end-shape` in an ODT, `a:stCxn` and
//! `a:endCxn` in a DOCX. A line and its shape may be in different places of the text, or in a group.
use super::model::*;
use crate::slides::model::{Kind, Link, Shape};
use crate::slides::{glue, read_odp};
use std::collections::{HashMap, HashSet};

/// The shapes that some line is glued to, by their number, without what they have inside.
pub type Glued = HashMap<u32, Shape>;
type End = Option<(u32, u32)>;

fn ends(f: &Shape) -> [End; 2] {
    f.link.map_or([None; 2], |l| [l.begin, l.end])
}
/// Every shape of the document.
fn each(d: &mut Doc, g: &mut dyn FnMut(&mut Shape)) {
    let mut look = |b: &mut Vec<Block>| {
        each_block(b, true, &mut |b, _| {
            let Block::P(p) = b else { return };
            for i in &mut p.ins {
                if let Ins::Figure(f) = i {
                    super::odt_read::each(&mut f.shape, g);
                }
            }
        }, &|_| false);
    };
    for s in &mut d.sections {
        let stories = [&mut s.page.header, &mut s.page.footer].into_iter().flat_map(|h| [&mut h.normal, &mut h.first_line, &mut h.even_pages]).flatten();
        std::iter::once(&mut s.blocks).chain(stories).for_each(&mut look);
    }
}
/// Once all is read, gives each end of a line the number and the point of its shape: `find` has the number of what
/// the file calls something. `sites`: the points are those of OOXML, and not those of ODF.
pub fn settle(d: &mut Doc, sites: bool, find: &dyn Fn(u32) -> Option<u32>) {
    let mut wanted = HashSet::new();
    each(d, &mut |f| {
        let [begin, end] = ends(f).map(|e| e.and_then(|e| Some((find(e.0)?, e.1))));
        f.link = Some(Link { begin, end }).filter(|l| l.begin.is_some() || l.end.is_some());
        wanted.extend(ends(f).into_iter().flatten().map(|e| e.0));
    });
    // The shapes, and then the lines.
    let (mut known, mut all, mut lines) = (HashSet::new(), vec![], vec![]);
    each(d, &mut |f| {
        let line = f.link.is_some();
        let id = f.id.filter(|i| !line && wanted.contains(i) && known.insert(*i));
        if line || id.is_some() {
            let kind = if let Kind::Group(_) = f.kind { Kind::Group(vec![]) } else { f.kind.clone() };
            let s = Shape { id, bbox: f.bbox, link: f.link, glue: f.glue.clone(), line: f.line.clone(), ..Shape::fresh(kind) };
            if line { &mut lines } else { &mut all }.push(s);
        }
    });
    let n = all.len();
    all.append(&mut lines);
    // What is not there cannot be glued to.
    for f in &mut all[n..] {
        let [begin, end] = ends(f).map(|e| e.filter(|e| known.contains(&e.0)));
        f.link = Some(Link { begin, end });
    }
    if sites {
        glue::from_sites(&mut all);
    } else {
        read_odp::resolve_links(&mut all);
    }
    let mut links = all.split_off(n).into_iter().map(|f| f.link.filter(|l| l.begin.is_some() || l.end.is_some()));
    let glued: Glued = all.into_iter().filter_map(|f| Some((f.id?, f))).collect();
    each(d, &mut |f| {
        if f.link.is_some() {
            f.link = links.next().flatten();
        } else if let Some(s) = f.id.and_then(|i| glued.get(&i)) {
            f.glue.clone_from(&s.glue);
        }
    });
    d.glued = glued;
}

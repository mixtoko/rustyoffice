//! The pictures put in while a document is edited. What is deleted stays in the package, because
//! undoing may ask for it, and pasting big pictures for a whole day would keep them all: the editors
//! look from time to time at which ones nothing of theirs names any more, and let them go.
//!
//! Only what came in here is ever let go: what the file had stays as it was until it is written.
use crate::parts::rels_path;
use crate::tree::{Child, Elem, Tree};
use crate::{normal, Package};
use std::collections::{HashMap, HashSet};

/// Bytes of new pictures between one look and the next.
pub const LOOK: usize = 16 << 20;
const TYPES: &str = "[Content_Types].xml";

#[derive(Default)]
pub(crate) struct Recent {
    names: HashSet<String>,
    /// Bytes put in since the last look.
    new: usize,
}
impl Recent {
    pub(crate) fn note(&mut self, name: &str, bytes: usize) {
        if name.contains("/media/") {
            self.names.insert(name.into());
            self.new += bytes;
        }
    }
}

/// Which step is the last that needs a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Nobody,
    Step(usize),
    Now,
}

/// How many of the oldest steps have to go for the rest, with the pictures that only they need, to
/// take at most `most` bytes. The last one always stays.
pub fn steps_to_forget(weights: &[usize], media: &[(usize, Need)], most: usize) -> usize {
    let mut held = vec![0; weights.len()];
    for (bytes, need) in media {
        if let Need::Step(k) = need {
            held[*k] += bytes;
        }
    }
    let mut total: usize = weights.iter().chain(&held).sum();
    let mut n = 0;
    while total > most && n + 1 < weights.len() {
        total -= weights[n] + held[n];
        n += 1;
    }
    n
}
/// Calls `f` with what `ids` says of each identifier that some attribute of the tree is.
pub fn each_named(root: &Elem, ids: &HashMap<String, Vec<usize>>, f: &mut dyn FnMut(usize)) {
    root.walk(&mut |e| {
        for (_, v) in e.list().into_iter().filter(|(k, _)| k.contains(':') && !k.starts_with("xmlns")) {
            ids.get(v).into_iter().flatten().for_each(|k| f(*k));
        }
    });
}

impl Package {
    /// From now on, what is put in is known from what was there.
    pub fn watch_media(&mut self) {
        self.recent = Some(Recent::default());
    }
    /// Whether that part is one of those put in since.
    pub fn came_in(&self, part: &str) -> bool {
        self.recent.as_ref().is_some_and(|r| r.names.contains(&normal(part)))
    }
    /// The pictures that have come in, by their name in lower case, and their bytes: when enough of
    /// them have since the last time, and nothing otherwise.
    pub fn media_to_look_at(&mut self) -> Vec<(String, usize)> {
        let Some(r) = self.recent.as_mut().filter(|r| r.new >= LOOK) else { return vec![] };
        r.new = 0;
        let (changes, index) = (&self.changes, &self.index);
        r.names.retain(|n| !index.contains_key(n) && changes.get(n).is_some_and(|c| c.1.is_some()));
        let mut v: Vec<_> = r.names.iter().filter_map(|n| Some((n.clone(), changes.get(n)?.1.as_ref()?.len()))).collect();
        v.sort();
        v
    }
    /// The parts with relationships written here, with the identifier and the target, in lower case,
    /// of each one.
    pub fn relationships_written(&mut self) -> Vec<(String, Vec<(String, String)>)> {
        let owners: Vec<String> = self.changes.iter().filter(|(k, c)| k.ends_with(".rels") && c.1.is_some()).filter_map(|(k, _)| owner(k)).collect();
        owners.into_iter().map(|o| {
            let v = self.relationships(&o).into_iter().filter(|(_, r)| !r.external).map(|(id, r)| (id, normal(&r.target))).collect();
            (o, v)
        }).collect()
    }
    /// Takes out those parts, that came in here, and what leads to them.
    pub fn let_go(&mut self, gone: &HashSet<String>) {
        if gone.is_empty() {
            return;
        }
        for (part, v) in self.relationships_written() {
            let ids: HashSet<String> = v.into_iter().filter(|x| gone.contains(&x.1)).map(|x| x.0).collect();
            if !ids.is_empty() {
                self.without_children(&rels_path(&part), |e| e.attr("Id").is_some_and(|i| ids.contains(&i)));
            }
        }
        self.without_children(TYPES, |e| e.attr("PartName").is_some_and(|n| gone.contains(&normal(&n))));
        for n in gone {
            self.changes.remove(n);
            self.recent.iter_mut().for_each(|r| {
                r.names.remove(n);
            });
        }
    }
    /// For who keeps the parts with each step: those that no drawing names now go at once, as each
    /// step has its own. Who else leads to one (a sheet, a list) may not be written yet, so it stays.
    pub fn let_go_of_unnamed(&mut self) {
        let media: HashSet<String> = self.media_to_look_at().into_iter().map(|x| x.0).collect();
        if media.is_empty() {
            return;
        }
        let mut used = HashSet::new();
        for (part, v) in self.relationships_written() {
            let ours: Vec<_> = v.into_iter().filter(|x| media.contains(&x.1)).collect();
            if ours.is_empty() {
                continue;
            }
            let b = self.changes.get(&normal(&part)).filter(|_| part.contains("/drawings/")).and_then(|c| c.1.clone());
            let mut out: HashSet<String> = ours.iter().map(|x| x.0.clone()).collect();
            match b {
                Some(b) => crate::linked::take_named(&b, &mut out),
                None => out.clear(),
            }
            used.extend(ours.into_iter().filter(|x| !out.contains(&x.0)).map(|x| x.1));
        }
        self.let_go(&media.into_iter().filter(|n| !used.contains(n)).collect());
    }
    fn without_children(&mut self, part: &str, gone: impl Fn(&Elem) -> bool) {
        let Some(mut t) = self.part(part).ok().and_then(|b| Tree::read(&b).ok()) else { return };
        let had = t.root.children.len();
        t.root.children.retain(|h| !matches!(h, Child::E(e) if gone(e)));
        if t.root.children.len() < had {
            self.set(part, t.write());
        }
    }
}
/// The part whose relationships are in that file.
fn owner(rels: &str) -> Option<String> {
    let (dir, name) = rels.strip_suffix(".rels")?.rsplit_once("_rels/")?;
    Some(format!("{dir}{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_steps_go_until_it_fits() {
        use Need::*;
        let w = [1, 1, 1, 1];
        assert_eq!(steps_to_forget(&w, &[(100, Now), (100, Nobody)], 10), 0);
        assert_eq!(steps_to_forget(&w, &[(100, Step(1)), (5, Step(3))], 10), 2);
        // The last one stays whatever it takes.
        assert_eq!(steps_to_forget(&w, &[(100, Step(3))], 10), 3);
        assert_eq!(steps_to_forget(&[], &[(100, Now)], 10), 0);
    }
    #[test]
    fn only_what_came_in_and_nothing_names_goes() {
        let rel = |id: &str, to: &str| format!("<Relationship Id=\"{id}\" Type=\"t/image\" Target=\"{to}\"/>");
        let mut q = Package::new(&[(TYPES, "<Types/>"), ("w/drawings/doc.xml", "<d xmlns:r=\"r\"/>"), ("w/drawings/_rels/doc.xml.rels", &format!("<Relationships>{}</Relationships>", rel("rId1", "/w/media/old.png"))), ("w/media/old.png", "old")]);
        q.watch_media();
        for n in ["a", "b", "c"] {
            crate::parts::add_part(&mut q, "w/drawings/doc.xml", &format!("w/media/{n}.png"), vec![0; 1000], "image", "image/png").unwrap();
        }
        // Two places lead to the last one, and only one of them names it.
        q.set("w/drawings/head.xml", b"<h r:embed=\"rId1\"/>".to_vec());
        q.set("w/drawings/_rels/head.xml.rels", format!("<Relationships>{}</Relationships>", rel("rId1", "/w/media/C.png")).into_bytes());
        q.set("w/drawings/doc.xml", b"<d r:embed=\"rId2\"/>".to_vec());
        q.let_go_of_unnamed();
        assert!(q.exists("w/media/b.png"), "not enough yet to look");
        crate::parts::add_part(&mut q, "w/drawings/doc.xml", "w/media/big.png", vec![0; LOOK], "image", "image/png").unwrap();
        q.let_go_of_unnamed();
        let there = |q: &Package| ["old", "a", "b", "c", "big"].map(|n| q.exists(&format!("w/media/{n}.png")));
        assert_eq!(there(&q), [true, true, false, true, false]);
        assert_eq!(q.relationships("w/drawings/doc.xml").len(), 3, "the one nobody names of another that stays is left");
        let types = String::from_utf8(q.part(TYPES).unwrap()).unwrap();
        assert!(types.contains("/w/media/a.png") && !types.contains("b.png") && !types.contains("big.png"), "{types}");
    }
}

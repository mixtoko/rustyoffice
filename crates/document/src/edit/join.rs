//! Puts whole documents in the places marked for them, all in one step: the chapters of a master
//! document. Each one is brought as `insert_document` does.
use super::*;
use crate::compare::{self, Snapshot, Task};
use ooxml::Package;

impl Editor {
    /// Each document goes in the place of the first paragraph of the body with only that text.
    /// Returns, for each one, whether something could not be brought; without a place it is lost.
    pub fn join_documents(&mut self, v: Vec<(String, Package)>) -> R<Vec<bool>> {
        // Another text that is a mark by chance is not one: the first is taken.
        let mut places: HashMap<&str, Option<u32>> = v.iter().map(|x| (x.0.as_str(), None)).collect();
        for s in &self.doc.sections {
            crate::paragraphs(&s.blocks, &mut |p| {
                if p.chunks.len() < 4 {
                    if let Some(x @ None) = places.get_mut(p.text().as_str()) {
                        *x = Some(p.id);
                    }
                }
            });
        }
        let places: Vec<Option<u32>> = v.iter().map(|x| places.get_mut(x.0.as_str()).and_then(Option::take)).collect();
        let start = (self.start(), self.start());
        let mut ok = vec![];
        self.step(start, false, |e| {
            // The relationships are read once: with many pictures it takes long.
            e.q.refresh();
            let mut rels = compare::rels_of(&mut e.q, &e.part.clone());
            for ((_, q), p) in v.into_iter().zip(places) {
                let Some(p) = p else {
                    ok.push(false);
                    continue;
                };
                let s = e.light_snapshot(rels.clone());
                let r = match compare::run(s, q, Task::Insert) {
                    Ok(x) => {
                        for n in x.brought.rels.iter().filter(|r| r.from == e.part) {
                            rels.insert(n.id.clone(), compare::Rel { kind: n.kind.clone(), target: n.target.clone(), external: n.external, print: 0 });
                        }
                        let lost = x.report.lost;
                        e.put_pieces(x).map(|new| (new, lost == 0))
                    }
                    Err(e) => Err(e),
                };
                let (new, whole) = r.unwrap_or_default();
                ok.push(whole);
                let (parent, i, mut x) = e.place(p)?;
                if sections::ends_section(&x) {
                    // The end of a section stays, without the mark.
                    x.children.retain(|h| matches!(h, Child::E(y) if y.is("pPr")));
                    e.subst(parent, i, 1, new.into_iter().chain([Child::E(x)]).collect());
                } else {
                    e.subst(parent, i, 1, new);
                }
            }
            // There is always somewhere to write.
            let end = e.tree.root.child("body").map(|b| (b.id, b.children.iter().position(|h| matches!(h, Child::E(x) if x.is("sectPr"))).unwrap_or(b.children.len()), b.elems().rfind(|x| !x.is("sectPr")).is_some_and(|x| x.is("p"))));
            if let Some((body, i, false)) = end {
                let p = e.e("p", &[]);
                e.subst(body, i, 0, vec![Child::E(p)]);
            }
            e.pending.all = true;
            e.reread()?;
            let s = e.start();
            Ok((s, s))
        })?;
        Ok(ok)
    }
    /// What bringing a document needs to know of this one: everything but its text.
    fn light_snapshot(&mut self, rels: compare::Rels) -> Snapshot {
        self.parsed_parts();
        let mut root = self.tree.root.childless();
        root.children = self.tree.root.child("body").map(|b| Child::E(b.childless())).into_iter().collect();
        let mut parts = vec![(self.part.clone(), root)];
        parts.extend(self.others.iter().filter(|p| matches!(p.tree.root.local(), "footnotes" | "endnotes")).map(|p| (p.name.clone(), p.tree.root.clone())));
        let mut all = vec![rels];
        all.extend(parts.iter().skip(1).map(|p| compare::rels_of(&mut self.q, &p.0)));
        self.snapshot_of(parts, all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(lines: &[&str]) -> Editor {
        let mut e = Editor::blank();
        let mut s = (e.start(), e.start());
        for (i, l) in lines.iter().enumerate() {
            if i > 0 {
                s = e.split(s).unwrap();
            }
            s = e.write(s, l, &[]).unwrap();
        }
        e
    }
    fn package(e: &mut Editor) -> Package {
        Package::from_bytes(e.bytes().unwrap()).unwrap()
    }
    fn texts(e: &Editor) -> Vec<String> {
        let mut v = vec![];
        e.doc.sections.iter().for_each(|s| crate::paragraphs(&s.blocks, &mut |p| v.push(p.text())));
        v
    }
    #[test]
    fn in_their_places_with_what_they_need() {
        let mut e = with(&["Title", "<0>", "between", "<1>", "<2>"]);
        let mut a = with(&["one", "two"]);
        let s = (a.start(), a.start());
        a.insert_note(s, false).unwrap();
        let mut b = with(&["three"]);
        let s = (b.start(), b.start());
        b.insert_note(s, false).unwrap();
        let r = e.join_documents(vec![("<1>".into(), package(&mut a)), ("<0>".into(), package(&mut b)), ("<9>".into(), package(&mut with(&["lost"]))), ("<2>".into(), package(&mut with(&["last"])))]).unwrap();
        assert_eq!(r, [true, true, false, true]);
        let all = texts(&e).join("|");
        assert!(all.ends_with("last") && !all.contains('<') && all.find("three") < all.find("between") && all.find("between") < all.find("one") && all.find("one") < all.find("two"), "{all}");
        assert_eq!(e.doc.notes.len(), 2);
        let again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!((texts(&again), again.doc.notes.len()), (texts(&e), 2));
    }
    #[test]
    fn many_long_ones() {
        let long: Vec<String> = (0..300).map(|i| format!("Paragraph {i}")).collect();
        let long: Vec<&str> = long.iter().map(String::as_str).collect();
        let b = with(&long).bytes().unwrap();
        let time = |n: usize| {
            let marks: Vec<String> = (0..n).map(|k| format!("<{k}>")).collect();
            let mut e = with(&marks.iter().map(String::as_str).collect::<Vec<_>>());
            let t = testdir::CpuTimer::start();
            e.join_documents(marks.into_iter().map(|m| (m, Package::from_bytes(b.clone()).unwrap())).collect()).unwrap();
            assert_eq!(texts(&e).len(), 300 * n);
            t.elapsed().as_secs_f64()
        };
        time(2);
        let (few, many) = (time(5), time(40));
        assert!(many < 25. * few + 0.5, "{few} {many}");
    }
}

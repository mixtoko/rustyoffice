//! The marks for the indexes (`XE`, `TC`): nothing is seen of them, but they go with the text they
//! are in when it is deleted, and only with it when it is copied.
use super::*;

/// What a selection takes of a paragraph: all it takes is there, or it goes on in others.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Taken {
    /// It begins and ends in it.
    Only,
    /// Only between two letters that go, although the whole paragraph is taken: something else will
    /// be written there.
    Between,
    First,
    Last,
}
impl Taken {
    /// The one of a paragraph of a selection.
    pub(super) fn of(p: u32, (a, b): Selection) -> Taken {
        match (p == a.p, p == b.p) {
            (true, false) => Taken::First,
            (false, true) => Taken::Last,
            _ => Taken::Only,
        }
    }
    /// Whether a mark is in the selection. One beside its first letter or its last one is not, unless
    /// there is nothing more on that side.
    fn takes(self, o: u32, (a, b): (u32, u32), len: u32) -> bool {
        match self {
            Taken::Only => a < o && o < b || a == 0 && b >= len && len > 0,
            Taken::Between => a < o && o < b,
            Taken::First => o > a || a == 0,
            Taken::Last => o < b || b >= len && b > 0,
        }
    }
}
fn is_mark(instr: &str) -> bool {
    let w = instr.split_whitespace().next().unwrap_or("");
    w.eq_ignore_ascii_case("XE") || w.eq_ignore_ascii_case("TC")
}
fn any(p: &Elem) -> bool {
    p.elems().any(|x| match x.local() {
        "instrText" => is_mark(&x.text()),
        "fldSimple" if x.attr("instr").is_some_and(|i| is_mark(&i)) => true,
        "pPr" | "rPr" | "t" => false,
        _ => any(x),
    })
}
/// The marks of a paragraph that a selection takes, or those it does not: what each one is made of,
/// and whether it is a single element.
pub(super) fn found(p: &Elem, f: &[Font], at: (u32, u32), what: Taken, inside: bool) -> Vec<(bool, Vec<u32>)> {
    if !any(p) {
        return vec![];
    }
    let ends: HashMap<u32, u32> = runs(f).filter(|(_, x)| x.id != 0).map(|(a, x)| (x.id, a + x.len)).collect();
    // A run may be seen in several pieces: what counts is where the last one ends.
    let (mut now, mut places) = (0, HashMap::new());
    p.walk(&mut |x| {
        now = ends.get(&x.id).copied().unwrap_or(now);
        places.insert(x.id, now);
    });
    let shown: HashSet<u32> = runs(f).filter(|(_, x)| x.len > 0).map(|(_, x)| x.id).collect();
    let len = len(f);
    fields(p)
        .into_iter()
        .filter(|c| c.end.is_some() && !c.inside.iter().any(|i| shown.contains(i)) && is_mark(&references::instruction(p, c)))
        .filter_map(|c| Some((places.get(&c.begin?).copied()?, c)))
        .filter(|(o, _)| what.takes(*o, at, len) == inside)
        .map(|(_, c)| (c.simple, if c.simple { c.begin.into_iter().collect() } else { c.marks }))
        .collect()
}
/// Takes away those that a selection takes, or those it does not.
pub(super) fn drop_marks(p: &mut Elem, f: &[Font], at: (u32, u32), what: Taken, inside: bool) {
    let v = found(p, f, at, what, inside);
    if !v.is_empty() {
        many::remove_all(p, &v.into_iter().flat_map(|x| x.1).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XE: &str = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> XE \"word\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    fn open() -> Editor {
        let mut q = crate::blank::template();
        let t = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
        let p = |s: String| format!("<w:p>{s}</w:p>");
        let body = [p(t("one")), p(t("a word") + XE + &t(" more")), p(t("word") + XE), p(t("last"))].concat();
        q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
        Editor::new(q.write().unwrap()).unwrap()
    }
    fn at(e: &Editor, p: usize, i: u32) -> TextPos {
        TextPos { p: e.ids[p], i }
    }
    /// How many are left once it is deleted, and how many there are in what is copied.
    #[test]
    fn a_mark_of_the_index_goes_with_its_text_and_only_with_it() {
        for ((p, i), (q, k), left, copied) in [
            ((1, 0), (1, 1), 2, 0),
            ((1, 7), (1, 9), 2, 0),
            // Beside it: it stays, and it is not copied.
            ((1, 2), (1, 6), 2, 0),
            ((1, 6), (1, 8), 2, 0),
            ((1, 2), (1, 7), 1, 1),
            ((1, 0), (1, 11), 1, 1),
            ((2, 3), (2, 4), 2, 0),
            ((2, 0), (2, 4), 1, 1),
            // Up to the start of the next line, or from the end of the one before.
            ((1, 0), (2, 0), 1, 1),
            ((2, 0), (3, 0), 1, 1),
            ((2, 2), (3, 0), 1, 1),
            ((0, 3), (1, 0), 2, 0),
            ((0, 3), (1, 6), 2, 0),
            ((0, 3), (2, 4), 0, 2),
            ((0, 0), (3, 4), 0, 2),
        ] {
            for track in [false, true] {
                let mut e = open();
                let s = (at(&e, p, i), at(&e, q, k));
                let c = e.copy(s).unwrap();
                let mut n = 0;
                c.0.iter().for_each(|x| x.walk(&mut |y| n += y.is("instrText") as usize));
                assert_eq!(n, copied, "copied {s:?}");
                let before = e.tree.write();
                e.doc.track_changes = track;
                e.delete(s).unwrap();
                if track {
                    let mut f = Editor::new(e.held_bytes().unwrap()).unwrap();
                    let z = (f.start(), f.start());
                    f.resolve_all_changes(z, false).unwrap();
                    assert_eq!(f.index_entries().len(), 2, "rejected {s:?}");
                    let z = (e.start(), e.start());
                    e.resolve_all_changes(z, true).unwrap();
                }
                assert_eq!(e.index_entries().len(), left, "deleted {s:?} {track} {}", String::from_utf8_lossy(&e.tree.write()));
                while e.undo(false).is_some() {}
                assert!(e.tree.write() == before);
            }
        }
        // Another word in its place keeps it.
        let mut e = open();
        let s = (e.start(), e.start());
        e.replace("word", "term", None, s).unwrap();
        assert_eq!(e.index_entries().len(), 2);
    }
}

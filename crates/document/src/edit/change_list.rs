//! Every tracked change with who, when and what, to show them in a list and decide on several at once.
use super::changes::Blank;
use super::*;
use crate::compare::resolve;

/// A document with more changes only lists these.
pub const MAX_LISTED: usize = 20_000;
const MAX_TEXT: usize = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    Inserted,
    Deleted,
    Moved,
    Format,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ListedChange {
    /// What it spans; both ends are in the same paragraph.
    pub sel: Selection,
    pub kind: ChangeKind,
    pub author: String,
    /// As Word writes it: `2026-12-22T10:00:00Z`.
    pub date: String,
    /// A piece of the changed text, in one line. Empty if only a paragraph mark or a drawing changed.
    pub text: String,
    /// A whole table row.
    pub row: bool,
    blank: Blank,
}
impl ListedChange {
    pub fn paragraph(&self) -> u32 {
        self.sel.0.p
    }
    /// Tells it from the others of the document, wherever its text is now.
    pub fn key(&self) -> (u32, u32, u8) {
        let (id, k) = match self.blank {
            Blank::Wrapper(id) => (id, 0),
            Blank::Format(id) => (id, 1),
            Blank::Row(id) => (id, 2),
            Blank::Mark => (0, 3),
            Blank::Whole => (0, 4),
            Blank::Paragraph => (0, 5),
        };
        (self.sel.0.p, id, k)
    }
}

/// A paragraph with changes: its element, and the changed row it is in with whether it is its first one.
struct Changed<'a> {
    e: &'a Elem,
    row: Option<(&'a Elem, bool)>,
}
/// Goes once through some elements looking for paragraphs with changes. With `path`, also where each one is.
fn collect<'a>(e: &'a Elem, row: &mut Option<(&'a Elem, bool)>, path: &mut Vec<usize>, f: &mut dyn FnMut(Changed<'a>, &[usize])) {
    let own_row = row.is_none() && e.is("tr") && e.child("trPr").is_some_and(|t| t.elems().any(resolve::is_wrapper));
    if own_row {
        *row = Some((e, true));
    }
    if e.is("p") && (row.is_some() || resolve::has_changes(e)) {
        f(Changed { e, row: *row }, path);
        if let Some(r) = row {
            r.1 = false;
        }
    }
    for (i, h) in e.children.iter().enumerate() {
        if let Child::E(x) = h {
            path.push(i);
            collect(x, row, path, f);
            path.pop();
        }
    }
    if own_row {
        *row = None;
    }
}
fn short(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars().map(|c| if c.is_control() { ' ' } else { c }).skip_while(|c| c.is_whitespace()).take(MAX_TEXT) {
        if !(c.is_whitespace() && o.ends_with(' ')) {
            o.push(if c.is_whitespace() { ' ' } else { c });
        }
    }
    o.truncate(o.trim_end().len());
    o
}

impl Editor {
    /// All of them, in the order of the document. Goes through the document once.
    pub fn list_changes(&self) -> Vec<ListedChange> {
        if !self.doc.has_changes {
            return vec![];
        }
        let mut found: HashMap<u32, Changed> = HashMap::new();
        for r in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)) {
            collect(r, &mut None, &mut vec![], &mut |c, _| {
                found.insert(c.e.id, c);
            });
        }
        let mut v = vec![];
        if !found.is_empty() {
            all_paragraphs(&self.doc, &mut |p| {
                if let Some(c) = found.remove(&p.id).filter(|_| v.len() < MAX_LISTED) {
                    Self::listed_changes_of(p, &c, &mut v);
                }
            });
        }
        v.retain(|c| self.order.contains_key(&c.paragraph()));
        v.light_sort_by_key(|c| self.order.get(&c.paragraph()).copied());
        v
    }
    /// The paragraphs of a block of the body and their changes, after changing it.
    pub fn block_changes(&self, sec: usize, b: usize) -> Option<(Vec<u32>, Vec<ListedChange>)> {
        let x = self.doc.sections.get(sec)?.blocks.get(b)?;
        let mut ps = vec![];
        paragraphs(std::slice::from_ref(x), &mut |p| ps.push(p));
        let mut v = vec![];
        if self.doc.has_changes {
            let mut found: HashMap<u32, Changed> = HashMap::new();
            let root = &self.tree.root;
            if let Some(e) = ps.iter().find(|p| p.id != 0).and_then(|p| root.path(p.id)).and_then(|c| root.at_path(&c[..c.len().min(2)])) {
                collect(e, &mut None, &mut vec![], &mut |c, _| {
                    found.insert(c.e.id, c);
                });
            }
            for p in &ps {
                if let Some(c) = found.get(&p.id) {
                    Self::listed_changes_of(p, c, &mut v);
                }
            }
        }
        Some((ps.into_iter().map(|p| p.id).collect(), v))
    }
    fn listed_changes_of(p: &Paragraph, c: &Changed, v: &mut Vec<ListedChange>) {
        let text = p.logical();
        let mut places: HashMap<u32, &Elem> = HashMap::new();
        c.e.walk(&mut |x| if x.is("r") || resolve::is_wrapper(x) { places.insert(x.id, x); });
        let at = |id: u32| places.get(&id).copied().or_else(|| c.e.find(id));
        for (sel, blank) in Self::changes_in(p, c.e, c.row.map(|(r, first)| (r.id, first))) {
            let format = |e: &Elem, pr: &str| e.child(pr).and_then(|x| x.child(&format!("{pr}Change"))).cloned();
            let mark = match blank {
                Blank::Wrapper(id) => at(id).map(|e| e.childless()),
                Blank::Format(id) => at(id).and_then(|r| format(r, "rPr")),
                Blank::Paragraph => format(c.e, "pPr"),
                Blank::Mark | Blank::Whole => resolve::mark_change(c.e).cloned(),
                Blank::Row(_) => c.row.and_then(|(r, _)| r.child("trPr")?.elems().find(|x| resolve::is_wrapper(x)).cloned()),
            };
            let Some(mark) = mark else { continue };
            let kind = match mark.local() {
                "ins" => ChangeKind::Inserted,
                "del" => ChangeKind::Deleted,
                "moveFrom" | "moveTo" => ChangeKind::Moved,
                _ => ChangeKind::Format,
            };
            let row = matches!(blank, Blank::Row(_));
            let text = match c.row {
                Some((r, _)) if row => {
                    let mut s = String::new();
                    r.walk(&mut |x| {
                        if matches!(x.local(), "t" | "delText") && s.len() < MAX_TEXT * 4 {
                            s.push_str(&x.text());
                        } else if x.is("p") {
                            s.push(' ');
                        }
                    });
                    short(&s)
                }
                _ => match text.get(sel.0.i as usize..sel.1.i as usize).unwrap_or("") {
                    // Only spaces: they are seen as the formatting marks show them.
                    t if !t.is_empty() && t.chars().all(|c| matches!(c, ' ' | '\u{a0}')) => short(&"·".repeat(t.chars().count())),
                    t => short(t),
                },
            };
            v.push(ListedChange { sel, kind, author: mark.attr("author").unwrap_or_default(), date: mark.attr("date").unwrap_or_default(), text, row, blank });
        }
    }
    /// Accepts or rejects some of the listed changes in one step. Those that are no longer there are skipped.
    pub fn resolve_changes(&mut self, sel: Selection, which: &[ListedChange], accept: bool) -> R<Selection> {
        // Where each paragraph is, in one pass: looking for them one at a time goes through everything each time.
        let want: HashSet<u32> = which.iter().map(|c| c.paragraph()).collect();
        let mut places: HashMap<u32, (usize, Vec<usize>, Vec<Blank>)> = HashMap::new();
        let mut order: Vec<u32> = vec![];
        for (k, r) in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)).enumerate() {
            collect(r, &mut None, &mut vec![], &mut |c, path| {
                if want.contains(&c.e.id) {
                    order.push(c.e.id);
                    places.insert(c.e.id, (k, path.to_vec(), vec![]));
                }
            });
        }
        all_paragraphs(&self.doc, &mut |p| {
            let Some(x) = places.get_mut(&p.id) else { return };
            let root = if x.0 == 0 { &self.tree.root } else { &self.others[x.0 - 1].tree.root };
            let Some(e) = root.at_path(&x.1) else { return };
            let row = self.doc.has_changes.then(|| (0..x.1.len()).filter_map(|n| root.at_path(&x.1[..n])).find(|t| t.is("tr") && t.child("trPr").is_some_and(|t| t.elems().any(resolve::is_wrapper)))).flatten();
            x.2 = Self::changes_in(p, e, row.map(|r| (r.id, true))).into_iter().map(|c| c.1).collect();
        });
        let mut chosen: HashMap<u32, Vec<Blank>> = HashMap::new();
        for c in which {
            if places.get(&c.paragraph()).is_some_and(|x| x.2.contains(&c.blank)) {
                chosen.entry(c.paragraph()).or_default().push(c.blank);
            }
        }
        if chosen.is_empty() {
            return Err("ese cambio ya no está".into());
        }
        let near = which.first().map(|c| c.sel.0);
        self.step(sel, false, |e| {
            e.keeping_captions(|e| {
                // Last to first: the places of the ones before stay as they are.
                for p in order.iter().rev() {
                    let (Some((k, path, all)), Some(mine)) = (places.get(p), chosen.get(p)) else { continue };
                    for b in all.iter().rev().filter(|b| mine.contains(b)) {
                        if let Blank::Row(_) = b {
                            e.resolve(*p, *b, accept)?;
                            continue;
                        }
                        let root = if *k == 0 { &e.tree.root } else { &e.others[*k - 1].tree.root };
                        let (Some((i, rest)), Some(x)) = (path.split_last(), root.at_path(path)) else { continue };
                        let Some(parent) = root.at_path(rest).map(|x| x.id) else { continue };
                        // It went away with another change of its own.
                        if x.id != *p {
                            continue;
                        }
                        let at = (parent, *i, x.clone());
                        e.resolve_at(at, *b, accept)?;
                    }
                }
                Ok(())
            })?;
            Ok((sel.0, sel.0))
        })?;
        let r = near.map(|s| TextPos { i: s.i.min(self.len(s.p)), ..s }).into_iter().chain([sel.1]).find(|s| self.exists(*s)).unwrap_or_else(|| self.start());
        Ok((r, r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::{editor_with as open, texts};

    const P: &str = r#"<w:p><w:r><w:t>uno </w:t></w:r><w:ins w:id="1" w:author="Ana" w:date="2026-01-02T03:04:00Z"><w:r><w:t>dos </w:t></w:r></w:ins><w:del w:id="2" w:author="Luis"><w:r><w:delText>tres</w:delText></w:r></w:del></w:p>"#;
    const FORMAT: &str = r#"<w:p><w:r><w:rPr><w:b/><w:rPrChange w:id="3" w:author="Ana"><w:rPr/></w:rPrChange></w:rPr><w:t>negrita</w:t></w:r></w:p>"#;
    const WHOLE: &str = r#"<w:p><w:pPr><w:rPr><w:ins w:id="4" w:author="Luis"/></w:rPr></w:pPr><w:ins w:id="5" w:author="Luis"><w:r><w:t>entero</w:t></w:r></w:ins></w:p><w:p><w:r><w:t>fin</w:t></w:r></w:p>"#;
    const TABLE: &str = r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:trPr><w:del w:id="6" w:author="Ana"/></w:trPr><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#;

    fn seen(v: &[ListedChange]) -> Vec<(ChangeKind, &str, &str)> {
        v.iter().map(|c| (c.kind, c.author.as_str(), c.text.as_str())).collect()
    }

    #[test]
    fn lists_who_what_and_where() {
        let e = open(&format!("{P}{FORMAT}{TABLE}{WHOLE}"));
        let v = e.list_changes();
        use ChangeKind::*;
        assert_eq!(seen(&v), [(Inserted, "Ana", "dos"), (Deleted, "Luis", "tres"), (Format, "Ana", "negrita"), (Deleted, "Ana", "b c"), (Inserted, "Luis", "entero")]);
        assert_eq!(v[0].date, "2026-01-02T03:04:00Z");
        assert_eq!((v[0].sel.0.i, v[0].sel.1.i), (4, 8));
        assert!(v[3].row);
        // Block by block it is the same list.
        let blocks: Vec<ListedChange> = (0..e.doc.sections[0].blocks.len()).flat_map(|b| e.block_changes(0, b).unwrap().1).collect();
        assert_eq!(blocks, v);
        assert!(e.block_changes(0, 99).is_none());
    }

    #[test]
    fn decides_on_some_in_one_step() {
        let mut e = open(&format!("{P}{FORMAT}{TABLE}{WHOLE}"));
        let v = e.list_changes();
        let s = (e.start(), e.start());
        let ana: Vec<_> = v.iter().filter(|c| c.author == "Ana").cloned().collect();
        e.resolve_changes(s, &ana, true).unwrap();
        assert_eq!(seen(&e.list_changes()), [(ChangeKind::Deleted, "Luis", "tres"), (ChangeKind::Inserted, "Luis", "entero")]);
        assert_eq!(texts(&e), ["uno dos tres", "negrita", "a", "", "entero", "fin"]);
        let rest = e.list_changes();
        e.resolve_changes(s, &rest, false).unwrap();
        assert!(e.list_changes().is_empty());
        assert_eq!(texts(&e), ["uno dos tres", "negrita", "a", "", "fin"]);
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert_eq!(e.list_changes().len(), v.len());
        // What is not there any more is said, and does nothing.
        e.resolve_changes(s, &ana, true).unwrap();
        assert!(e.resolve_changes(s, &ana, true).is_err());
    }

    #[test]
    fn deciding_on_all_is_like_accepting_everything() {
        let x = format!("{P}{WHOLE}{FORMAT}{WHOLE}{TABLE}{P}");
        for accept in [true, false] {
            let (mut a, mut b) = (open(&x), open(&x));
            let v = a.list_changes();
            let s = (a.start(), a.start());
            a.resolve_changes(s, &v, accept).unwrap();
            let s = (b.start(), b.start());
            b.resolve_all_changes(s, accept).unwrap();
            assert_eq!(texts(&a), texts(&b), "{accept}");
        }
    }
}

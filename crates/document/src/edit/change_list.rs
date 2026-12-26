//! Every tracked change with who, when and what, to show them in a list and decide on several at once.
use super::changes::Blank;
use super::table_changes::Around;
use super::*;
use crate::compare::table_cells;
use crate::compare::resolve;

/// A document with more changes only lists these.
pub const MAX_LISTED: usize = 20_000;
const MAX_TEXT: usize = 160;

/// What a change is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChangeOf {
    Text,
    Row,
    Column,
    /// The looks and the widths of a table and of what is in it.
    Table,
}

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
    pub of: ChangeOf,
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
            Blank::Column(id) => (id, 6),
            Blank::Table(id) => (id, 7),
        };
        (self.sel.0.p, id, k)
    }
}

/// A paragraph with changes: its element, and what of a table it is in.
struct Changed<'a> {
    e: &'a Elem,
    around: Around,
    /// The row, or the cells, inserted or deleted.
    held: Vec<&'a Elem>,
    /// The changed properties of its table.
    table: Option<&'a Elem>,
}
/// What is known going through a table: the changed row or column it is in, until its first
/// paragraph; the columns of the table, and its changed properties until its first paragraph.
#[derive(Default)]
struct Inside<'a> {
    whole: Option<(Blank, bool, Vec<&'a Elem>)>,
    who: [u64; 2],
    columns: HashMap<u32, (u32, Vec<&'a Elem>)>,
    table: Option<(u32, &'a Elem)>,
}
impl Inside<'_> {
    /// Whether a changed row or cell is a change apart from that of the row or column it is in.
    fn is_new(&self, x: &Elem) -> bool {
        self.whole.is_none() || table_changes::authors(x).iter().any(|a| !self.who.contains(a))
    }
}
/// Goes once through some elements looking for paragraphs with changes. With `path`, also where each one is.
fn collect<'a>(e: &'a Elem, now: &mut Inside<'a>, path: &mut Vec<usize>, f: &mut dyn FnMut(Changed<'a>, &[usize])) {
    // What it was in before: an own table in a row that somebody else inserted is another change.
    let mut outer = None;
    let mut enter = |now: &mut Inside<'a>, whole, who| outer = Some((now.whole.replace(whole), std::mem::replace(&mut now.who, who)));
    match e.local() {
        "tbl" => {
            let columns = table_cells::columns(e);
            if !columns.is_empty() {
                let all: HashMap<u32, &Elem> = table_cells::rows(e).flat_map(table_cells::cells).map(|c| (c.id, c)).collect();
                for v in columns {
                    let its: Vec<&Elem> = v.iter().filter_map(|id| all.get(id).copied()).collect();
                    now.columns.extend(v.iter().map(|id| (*id, (v[0], if *id == v[0] { its.clone() } else { vec![] }))));
                }
            } else if let Some(c) = table_changes::changed_table(e).filter(|_| now.table.is_none()) {
                now.table = Some((e.id, c));
            }
        }
        "tr" if table_changes::is_changed_row(e) && now.is_new(e) => enter(now, (Blank::Row(e.id), true, vec![e]), table_changes::authors(e)),
        "tc" if now.columns.contains_key(&e.id) && now.is_new(e) => {
            if let Some((first, its)) = now.columns.get(&e.id).cloned() {
                enter(now, (Blank::Column(first), e.id == first, its), table_changes::authors(e));
            }
        }
        _ => {}
    }
    if e.is("p") {
        let table = now.table.take();
        if now.whole.is_some() || table.is_some() || resolve::has_changes(e) {
            let around = Around { whole: now.whole.as_ref().map(|w| (w.0, w.1)), who: now.who, table: table.map(|t| t.0) };
            let held = now.whole.as_ref().filter(|w| w.1).map_or(vec![], |w| w.2.clone());
            f(Changed { e, around, held, table: table.map(|t| t.1) }, path);
        }
        if let Some(w) = &mut now.whole {
            w.1 = false;
        }
    }
    for (i, h) in e.children.iter().enumerate() {
        if let Child::E(x) = h {
            path.push(i);
            collect(x, now, path, f);
            path.pop();
        }
    }
    if let Some((whole, who)) = outer {
        (now.whole, now.who) = (whole, who);
    }
}
/// The paragraphs of some elements with changes, and what of a table each is in, in one pass.
pub(super) fn each_changed<'a>(e: &'a Elem, f: &mut dyn FnMut(&'a Elem, Around)) {
    collect(e, &mut Inside::default(), &mut vec![], &mut |c, _| f(c.e, c.around));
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
            collect(r, &mut Inside::default(), &mut vec![], &mut |c, _| {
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
                collect(e, &mut Inside::default(), &mut vec![], &mut |c, _| {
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
        for (sel, blank) in Self::changes_in(p, c.e, c.around) {
            let format = |e: &Elem, pr: &str| e.child(pr).and_then(|x| x.child(&format!("{pr}Change"))).cloned();
            let mark = match blank {
                Blank::Wrapper(id) => at(id).map(|e| e.childless()),
                Blank::Format(id) => at(id).and_then(|r| format(r, "rPr")),
                Blank::Paragraph => format(c.e, "pPr"),
                Blank::Mark | Blank::Whole => resolve::mark_change(c.e).cloned(),
                // One that is inserted and deleted: as in the text, what is decided first is that it goes.
                Blank::Row(_) => c.held.first().and_then(|r| r.child("trPr")?.elems().filter(|x| resolve::is_wrapper(x)).max_by_key(|x| resolve::deletes(x)).cloned()),
                Blank::Column(_) => c.held.first().and_then(|x| table_cells::mark(x)).cloned(),
                Blank::Table(_) => c.table.map(|x| x.childless()),
            };
            let Some(mark) = mark else { continue };
            let kind = match mark.local() {
                "ins" | "cellIns" => ChangeKind::Inserted,
                "del" | "cellDel" => ChangeKind::Deleted,
                "moveFrom" | "moveTo" => ChangeKind::Moved,
                _ => ChangeKind::Format,
            };
            let of = match blank {
                Blank::Row(_) => ChangeOf::Row,
                Blank::Column(_) => ChangeOf::Column,
                Blank::Table(_) => ChangeOf::Table,
                _ => ChangeOf::Text,
            };
            let text = match blank {
                Blank::Table(_) => String::new(),
                Blank::Row(_) | Blank::Column(_) => {
                    let mut s = String::new();
                    c.held.iter().for_each(|r| r.walk(&mut |x| {
                        if matches!(x.local(), "t" | "delText") && s.len() < MAX_TEXT * 4 {
                            s.push_str(&x.text());
                        } else if x.is("p") {
                            s.push(' ');
                        }
                    }));
                    short(&s)
                }
                _ => match text.get(sel.0.i as usize..sel.1.i as usize).unwrap_or("") {
                    // Only spaces: they are seen as the formatting marks show them.
                    t if !t.is_empty() && t.chars().all(|c| matches!(c, ' ' | '\u{a0}')) => short(&"·".repeat(t.chars().count())),
                    t => short(t),
                },
            };
            v.push(ListedChange { sel, kind, author: mark.attr("author").unwrap_or_default(), date: mark.attr("date").unwrap_or_default(), text, of, blank });
        }
    }
    /// Accepts or rejects some of the listed changes in one step. Those that are no longer there are skipped.
    pub fn resolve_changes(&mut self, sel: Selection, which: &[ListedChange], accept: bool) -> R<Selection> {
        self.may_decide()?;
        // Where each paragraph is, in one pass: looking for them one at a time goes through everything each time.
        let want: HashSet<u32> = which.iter().map(|c| c.paragraph()).collect();
        let mut places: HashMap<u32, (usize, Vec<usize>, Vec<Blank>, Around)> = HashMap::new();
        let mut order: Vec<u32> = vec![];
        for (k, r) in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)).enumerate() {
            collect(r, &mut Inside::default(), &mut vec![], &mut |c, path| {
                if want.contains(&c.e.id) {
                    order.push(c.e.id);
                    places.insert(c.e.id, (k, path.to_vec(), vec![], c.around));
                }
            });
        }
        all_paragraphs(&self.doc, &mut |p| {
            let Some(x) = places.get_mut(&p.id) else { return };
            let root = if x.0 == 0 { &self.tree.root } else { &self.others[x.0 - 1].tree.root };
            let Some(e) = root.at_path(&x.1) else { return };
            x.2 = Self::changes_in(p, e, x.3).into_iter().map(|c| c.1).collect();
        });
        let mut chosen: HashMap<u32, HashSet<Blank>> = HashMap::new();
        for c in which {
            chosen.entry(c.paragraph()).or_default().insert(c.blank);
        }
        if !chosen.iter().any(|(p, v)| places.get(p).is_some_and(|x| x.2.iter().any(|b| v.contains(b)))) {
            return Err("ese cambio ya no está".into());
        }
        let near = which.first().map(|c| c.sel.0);
        self.step(sel, false, |e| {
            e.keeping_captions(|e| {
                // Last to first: the places of the ones before stay as they are.
                for p in order.iter().rev() {
                    let (Some((k, path, all, _)), Some(mine)) = (places.get(p), chosen.get(p)) else { continue };
                    let these: Vec<Blank> = all.iter().rev().filter(|b| mine.contains(b)).copied().collect();
                    // Those of its text and format go together: with thousands of them, the paragraph
                    // is not gone through for each one.
                    let inside = |b: &Blank| matches!(b, Blank::Wrapper(_) | Blank::Format(_) | Blank::Paragraph);
                    for v in these.chunk_by(|a, b| inside(a) && inside(b)) {
                        let b = &v[0];
                        if let Blank::Row(id) | Blank::Column(id) | Blank::Table(id) = b {
                            // It went away with its last row or its last column.
                            if e.path(*id).is_some() {
                                e.resolve(*p, *b, accept)?;
                            }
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
                        e.resolve_at(at, v, accept)?;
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
        assert_eq!(v[3].of, ChangeOf::Row);
        // Block by block it is the same list.
        let blocks: Vec<ListedChange> = (0..e.doc.sections[0].blocks.len()).flat_map(|b| e.block_changes(0, b).unwrap().1).collect();
        assert_eq!(blocks, v);
        assert!(e.block_changes(0, 99).is_none());
    }

    /// A word replaced is what was deleted and what was written: with both selected, both are decided.
    #[test]
    fn decides_on_what_is_selected() {
        for (accept, left) in [(true, "uno dos "), (false, "uno tres")] {
            let mut e = open(P);
            let p = e.start().p;
            let at = |i| TextPos { p, i };
            let s = e.decide((at(4), at(12)), accept).unwrap();
            assert_eq!((texts(&e), e.list_changes().len(), s.0.i), (vec![left.to_string()], 0, 4));
            e.undo(false).unwrap();
            assert_eq!(e.list_changes().len(), 2);
            // Just one of them, or the cursor in it.
            e.decide((at(4), at(8)), accept).unwrap();
            assert_eq!(e.list_changes().len(), 1);
        }
        // From one paragraph to another, with plain text at both ends.
        let mut e = open(&format!("{P}{FORMAT}<w:p><w:r><w:t>fin</w:t></w:r></w:p>"));
        let all = (e.start(), e.final_());
        assert!(e.in_change(all));
        e.decide(all, true).unwrap();
        assert!(e.list_changes().is_empty());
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

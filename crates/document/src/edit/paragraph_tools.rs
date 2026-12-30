//! Whole paragraphs: moving them up and down, sorting them, more or less space around them, and
//! a line across the page.
use super::*;

/// How paragraphs, or the rows of a table, are sorted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortBy {
    /// Column, or part of the paragraph, and whether from the last to the first: by the first one,
    /// and by the next ones where that is the same. None is by the whole text.
    pub keys: Vec<(Option<usize>, bool)>,
    /// What goes between the parts of a paragraph.
    pub between: char,
    /// By the number they start with; the ones without it go last.
    pub numeric: bool,
    pub match_case: bool,
    /// The first one stays where it is.
    pub header: bool,
}
impl Default for SortBy {
    fn default() -> SortBy {
        SortBy { keys: vec![(None, false)], between: '\t', numeric: false, match_case: false, header: false }
    }
}
/// The most keys to sort by.
pub const SORT_KEYS: usize = 8;

/// A text as it is compared.
pub(super) struct Key {
    number: Option<f64>,
    text: String,
    exact: String,
}
impl Key {
    fn of(t: &str, how: &SortBy) -> Key {
        let t = t.trim();
        let low = t.to_lowercase();
        let number = how.numeric.then(|| leading_number(t)).flatten();
        if how.match_case { Key { number, text: t.into(), exact: t.into() } } else { Key { number, text: plain(&low), exact: low } }
    }
    fn against(&self, b: &Key, descending: bool) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        let text = || self.text.cmp(&b.text).then_with(|| self.exact.cmp(&b.exact));
        let o = match (self.number, b.number) {
            (Some(x), Some(y)) => x.total_cmp(&y).then_with(text),
            // The ones without a number stay last either way.
            (Some(_), None) => return Less,
            (None, Some(_)) => return Greater,
            _ => text(),
        };
        if descending { o.reverse() } else { o }
    }
}
impl SortBy {
    /// Those of a text; `part` gives each of its parts.
    pub(super) fn keys_of(&self, part: impl Fn(Option<usize>) -> String) -> Vec<Key> {
        self.keys.iter().take(SORT_KEYS).map(|k| Key::of(&part(k.0), self)).collect()
    }
    pub(super) fn compare(&self, a: &[Key], b: &[Key]) -> std::cmp::Ordering {
        a.iter().zip(b).zip(&self.keys).map(|((a, b), k)| a.against(b, k.1)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal)
    }
}

/// What each press adds to or takes from the space before and after, in points.
const SPACE_STEP: f32 = 6.;

/// The number at the start of a text, as the current locale writes it.
fn leading_number(t: &str) -> Option<f64> {
    let l = ooxml::regional::current();
    let mut s = String::new();
    for c in t.trim_start().chars() {
        if c.is_ascii_digit() || c == '-' && s.is_empty() {
            s.push(c);
        } else if c == l.decimal && !s.contains('.') {
            s.push('.');
        } else if c != l.thousands {
            break;
        }
    }
    s.parse().ok()
}
/// Letters without their accents, so that those of a word go next to it.
fn plain(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for c in t.chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            // A letter of its own, after every n and before the o.
            'ñ' => {
                o.push('n');
                char::MAX
            }
            c => c,
        };
        o.push(c);
    }
    o
}
fn ends_section(h: &Child) -> bool {
    matches!(h, Child::E(e) if e.is("sectPr") || e.is("p") && e.child("pPr").is_some_and(|q| q.child("sectPr").is_some()))
}
/// Whether each of these can go anywhere: a field, a comment, a bookmark… that starts in one and
/// ends in another would be left with its end before its start.
pub(super) fn can_be_sorted<'a>(pieces: impl Iterator<Item = &'a Elem>) -> R<()> {
    for x in pieces {
        let (mut depth, mut broken) = (0i32, false);
        // By kind and number, from its start to its end.
        let mut open: Vec<(String, String)> = vec![];
        x.walk(&mut |y| {
            if y.is("fldChar") {
                match y.attr("fldCharType").as_deref() {
                    Some("begin") => depth += 1,
                    Some("end") => depth -= 1,
                    _ => broken |= depth < 1,
                }
                broken |= depth < 0;
            } else if let Some(k) = y.local().strip_suffix("Start").filter(|k| is_range(k)) {
                open.push((k.into(), y.attr("id").unwrap_or_default()));
            } else if let Some(k) = y.local().strip_suffix("End").filter(|k| is_range(k)) {
                let id = y.attr("id").unwrap_or_default();
                match open.iter().rposition(|o| o.0 == k && o.1 == id) {
                    Some(i) => drop(open.swap_remove(i)),
                    None => broken = true,
                }
            }
        });
        if broken || depth != 0 || !open.is_empty() {
            return Err("un campo, un comentario o un marcador va de uno a otro: no se pueden ordenar".into());
        }
    }
    Ok(())
}
fn is_range(k: &str) -> bool {
    matches!(k, "bookmark" | "perm") || k.ends_with("Range")
}

impl Editor {
    /// The paragraphs of a selection that are one after another: their parent and the places of
    /// the first and the last one.
    fn siblings(&self, sel: Selection) -> R<(u32, usize, usize)> {
        let (a, b) = self.normalized(sel);
        let ((pa, ia, _), (pb, ib, _)) = (self.place(a.p)?, self.place(b.p)?);
        if pa != pb {
            return Err("elige párrafos seguidos, sin salir de una celda ni de un cuadro".into());
        }
        Ok((pa, ia, ib))
    }
    /// Moves the chosen paragraphs over the one before, or under the one after.
    pub fn move_paragraphs(&mut self, sel: Selection, up: bool) -> R<Selection> {
        let (parent, mut a, mut b) = self.siblings(sel)?;
        let p = self.root(parent).find(parent).ok_or("no se encuentra el párrafo")?;
        let tracks = self.doc.track_changes;
        // Those whose end is struck out, by whoever it is, are one with the next.
        let goes_on = |k: usize| matches!(&p.children[k], Child::E(x) if x.is("p") && resolve::mark_change(x).is_some_and(resolve::deletes));
        let beside = |k: usize, up: bool| {
            let is = |j: &usize| matches!(&p.children[*j], Child::E(x) if matches!(x.local(), "p" | "tbl" | "sdt" | "sectPr"));
            let j = if up { (0..k).rev().find(is) } else { (k + 1..p.children.len()).find(is) };
            j.filter(|j| matches!(&p.children[*j], Child::E(x) if x.is("p")))
        };
        let first = |mut k: usize| {
            while let Some(j) = beside(k, true).filter(|j| tracks && goes_on(*j)) {
                k = j;
            }
            k
        };
        let last_of = |mut k: usize| {
            while let Some(j) = Some(k).filter(|k| tracks && goes_on(*k)).and_then(|k| beside(k, false)) {
                k = j;
            }
            k
        };
        (a, b) = (first(a), last_of(b));
        // It is not moved past what is only there struck out: nothing would be seen.
        let block = |h: &Child| matches!(h, Child::E(x) if matches!(x.local(), "p" | "tbl" | "sdt" | "sectPr") && !(tracks && self.is_gone(x)));
        let other = if up { (0..a).rev().find(|k| block(&p.children[*k])) } else { (b + 1..p.children.len()).find(|k| block(&p.children[*k])) };
        // Already the first or the last one.
        let other = other.map(|k| if up { first(k) } else { last_of(k) });
        let Some(k) = other.filter(|k| !matches!(&p.children[*k], Child::E(x) if x.is("sectPr"))) else { return Ok(sel) };
        let (from, mid, to) = if up { (k, a, b + 1) } else { (a, b + 1, k + 1) };
        if p.children[from..to].iter().any(ends_section) {
            return Err("ahí cambia la sección: no se puede mover al otro lado".into());
        }
        let mut v: Vec<Child> = p.children[mid..to].to_vec();
        v.extend(p.children[from..mid].iter().cloned());
        // A cell ends in a paragraph.
        let last = p.children[to..].iter().all(|h| !block(h) || matches!(h, Child::E(x) if x.is("sectPr")));
        if last && !matches!(v.iter().rev().find(|h| block(h)), Some(Child::E(x)) if x.is("p")) {
            return Err("tras una tabla tiene que quedar un párrafo".into());
        }
        let moved: Vec<Elem> = p.children[a..=b].iter().filter(|h| block(h)).filter_map(|h| if let Child::E(x) = h { Some(x.clone()) } else { None }).collect();
        if tracks && moved.is_empty() {
            return Ok(sel);
        }
        // From what is only there struck out, to the beginning of what follows it, that is what moves.
        let shown = |s: TextPos| {
            let gone = p.children[a..=b].iter().position(|h| matches!(h, Child::E(x) if x.id == s.p)).filter(|k| !block(&p.children[a + k]));
            let next = gone.and_then(|k| p.children[a + k..=b].iter().find_map(|h| if let Child::E(x) = h { (x.is("p") && block(h)).then_some(x.id) } else { None }));
            next.map_or(s, |p| TextPos { p, i: 0 })
        };
        let seen = (shown(sel.0), shown(sel.1));
        self.step(sel, false, |e| {
            e.pending.all = true;
            if tracks {
                let to = [seen.0, seen.1].map(|s| e.in_line(s, &moved));
                let (new, ids) = e.copies(&tracked_blocks::joined(moved), sel.0.p)?;
                let to = to.map(|s| TextPos { p: ids.get(&s.p).copied().unwrap_or(s.p), i: s.i });
                let to = (to[0], to[1]);
                // What comes later first, for the places of the other to be the same.
                if up {
                    e.put_struck(parent, a, b + 1 - a, vec![]);
                    e.put_struck(parent, k, 0, new);
                } else {
                    e.put_struck(parent, k + 1, 0, new);
                    // The last one may have its end struck out: what is put after it would be joined to it.
                    e.end_before(parent, k + 1, false);
                    e.put_struck(parent, a, b + 1 - a, vec![]);
                }
                return Ok(to);
            }
            e.subst(parent, from, to - from, v);
            Ok(sel)
        })
    }
    /// Puts the chosen paragraphs in order.
    pub fn sort_paragraphs(&mut self, sel: Selection, how: &SortBy) -> R<Selection> {
        let (parent, a, b) = self.siblings(sel)?;
        let p = self.root(parent).find(parent).ok_or("no se encuentra el párrafo")?;
        let range = &p.children[a..=b];
        if range.iter().any(|h| matches!(h, Child::E(x) if matches!(x.local(), "tbl" | "sdt"))) {
            return Err("elige solo párrafos, sin tablas".into());
        }
        if range.iter().any(ends_section) {
            return Err("ahí cambia la sección: no se puede mover al otro lado".into());
        }
        let tracks = self.doc.track_changes;
        let mut places: Vec<usize> = (a..=b).filter(|k| matches!(&p.children[*k], Child::E(x) if x.is("p") && !(tracks && self.is_gone(x)))).collect();
        if how.header && !places.is_empty() {
            places.remove(0);
        }
        if places.len() < 2 {
            return Err("elige los párrafos que quieres ordenar".into());
        }
        can_be_sorted(places.iter().filter_map(|k| if let Child::E(x) = &p.children[*k] { Some(x) } else { None }))?;
        let mut v: Vec<(Vec<Key>, Child)> = places
            .iter()
            .filter_map(|k| if let Child::E(x) = &p.children[*k] { Some((self.shown_text(x.id), p.children[*k].clone())) } else { None })
            .map(|(t, h)| (how.keys_of(|n| n.map_or(t.as_str(), |n| t.split(how.between).nth(n).unwrap_or("")).to_string()), h))
            .collect();
        v.light_sort_by(|a, b| how.compare(&a.0, &b.0));
        if tracks {
            let sorted: Vec<Elem> = v.into_iter().filter_map(|(_, h)| if let Child::E(x) = h { Some(x) } else { None }).collect();
            let same = sorted.iter().zip(&places).all(|(x, k)| matches!(&p.children[*k], Child::E(y) if x.id == y.id));
            let (first, i) = (p.children[a..=b].iter().find_map(|h| if let Child::E(x) = h { x.is("p").then_some(x.id) } else { None }), places[0]);
            return self.step(sel, false, |e| {
                e.pending.all = true;
                let mut ids = [sorted[0].id, sorted[sorted.len() - 1].id];
                if !same {
                    let (new, of) = e.copies(&sorted, sel.0.p)?;
                    ids = ids.map(|p| of.get(&p).copied().unwrap_or(p));
                    e.put_struck(parent, i, b + 1 - i, new);
                    e.reread()?;
                }
                let first = first.filter(|p| how.header && e.order.contains_key(p)).unwrap_or(ids[0]);
                Ok((TextPos { p: first, i: 0 }, TextPos { p: ids[1], i: e.len(ids[1]) }))
            });
        }
        let mut new = range.to_vec();
        for (k, (_, h)) in places.iter().zip(v) {
            new[k - a] = h;
        }
        let ends = |v: &[Child]| {
            let mut ids = v.iter().filter_map(|h| if let Child::E(x) = h { x.is("p").then_some(x.id) } else { None });
            let first = ids.next()?;
            Some((first, ids.last().unwrap_or(first)))
        };
        let (first, last) = ends(&new).ok_or("elige los párrafos que quieres ordenar")?;
        self.step(sel, false, |e| {
            e.pending.all = true;
            e.subst(parent, a, b + 1 - a, new);
            e.reread()?;
            Ok((TextPos { p: first, i: 0 }, TextPos { p: last, i: e.len(last) }))
        })
    }
    /// The text of the first of the chosen paragraphs, and of a few more to see what is between
    /// their parts.
    pub fn first_texts(&self, sel: Selection) -> Vec<String> {
        let Ok((parent, a, b)) = self.siblings(sel) else { return vec![] };
        let Some(p) = self.root(parent).find(parent) else { return vec![] };
        p.children[a..=b].iter().filter_map(|h| if let Child::E(x) = h { x.is("p").then(|| self.logical(x.id)) } else { None }).take(50).collect()
    }
    /// More space before and after the chosen paragraphs, or less.
    pub fn more_spacing(&mut self, sel: Selection, more: bool) -> R<Selection> {
        let v = self.spans(self.reach(sel));
        let d = if more { SPACE_STEP } else { -SPACE_STEP };
        self.step(sel, false, |e| {
            for p in v {
                let Some(now) = e.paragraph(p).map(|x| x.prop.clone()) else { continue };
                let change = ParaChange { before: Some((now.before + d).max(0.)), after: Some((now.after + d).max(0.)), ..Default::default() };
                let (pp, i, mut x) = e.place(p)?;
                // The space of a drop cap is that of the paragraph it begins.
                if super::lists::is_drop_cap(&x) {
                    continue;
                }
                let tracks = e.doc.track_changes && !e.is_new(&x);
                if x.child("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.children.insert(0, Child::E(q));
                }
                if let Some(q) = x.child_mut("pPr") {
                    let old = q.clone();
                    e.change_ppr(q, &change, &now);
                    if tracks {
                        e.note_format(q, old);
                    }
                }
                e.set_paragraph(pp, i, x);
            }
            Ok(sel)
        })
    }
    /// A line across the text, in a paragraph of its own. The cursor goes on under it.
    pub fn insert_line(&mut self, sel: Selection) -> R<Selection> {
        let at = self.normalized(sel).1;
        self.step(sel, false, |e| {
            let (pp, i, x) = e.place(at.p)?;
            let mut line = e.xml(&format!(
                "<w:p xmlns:w=\"{W}\"><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"808080\"/></w:pBdr><w:spacing w:before=\"0\" w:after=\"140\"/></w:pPr></w:p>"
            ));
            if e.doc.track_changes {
                e.mark_paragraph(&mut line, "ins");
            }
            if e.fonts(at.p).iter().all(|x| x.deleted || x.len == 0) && !x.child("pPr").is_some_and(|q| q.child("sectPr").is_some()) {
                e.subst(pp, i, 0, vec![Child::E(line)]);
                return Ok((at, at));
            }
            let next = e.root(pp).find(pp).and_then(|x| x.children[i + 1..].iter().find_map(|h| if let Child::E(y) = h { Some((y.is("p"), y.id)) } else { None }));
            let mut v = vec![Child::E(line)];
            let target = match next {
                Some((true, id)) => id,
                _ => {
                    let mut p = e.e("p", &[]);
                    if e.doc.track_changes {
                        e.mark_paragraph(&mut p, "ins");
                    }
                    let id = p.id;
                    v.push(Child::E(p));
                    id
                }
            };
            e.subst(pp, i + 1, 0, v);
            e.near(at, Some(target))
        })
    }
    /// Three dashes and Enter: the line takes their place.
    pub fn dashes_to_line(&mut self, sel: Selection) -> R<Selection> {
        let p = sel.1.p;
        self.as_one(|e| {
            let s = e.delete((TextPos { p, i: 0 }, TextPos { p, i: e.len(p) }))?;
            e.insert_line(s)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(v: &[&str]) -> Editor {
        let mut e = Editor::blank();
        let mut s = (e.start(), e.start());
        for (i, t) in v.iter().enumerate() {
            if i > 0 {
                s = e.split(s).unwrap();
            }
            s = e.write(s, t, &[]).unwrap();
        }
        e
    }
    fn texts(e: &Editor) -> Vec<String> {
        let mut v = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.logical()));
        v
    }
    fn nth(e: &Editor, n: usize) -> TextPos {
        TextPos { p: (0..n).fold(e.start().p, |p, _| e.neighbor(p, 1).unwrap()), i: 0 }
    }
    #[test]
    fn up_and_down() {
        let mut e = with(&["uno", "dos", "tres", "cuatro"]);
        let s = (nth(&e, 1), nth(&e, 2));
        let s = e.move_paragraphs(s, true).unwrap();
        assert_eq!(texts(&e), ["dos", "tres", "uno", "cuatro"]);
        // At the top it stays, and there is nothing to undo.
        let v = e.version();
        e.move_paragraphs(s, true).unwrap();
        assert_eq!(e.version(), v);
        let s = e.move_paragraphs(s, false).unwrap();
        e.move_paragraphs(s, false).unwrap();
        assert_eq!(texts(&e), ["uno", "cuatro", "dos", "tres"]);
        e.move_paragraphs(s, false).unwrap();
        assert_eq!(texts(&e), ["uno", "cuatro", "dos", "tres"]);
        for _ in 0..3 {
            e.undo(false).unwrap();
        }
        assert_eq!(texts(&e), ["uno", "dos", "tres", "cuatro"]);
    }
    #[test]
    fn a_table_is_jumped_over_but_a_cell_is_not_left() {
        let mut e = with(&["uno", "dos"]);
        let at = TextPos { i: 3, ..nth(&e, 0) };
        let (cell, _) = e.insert_table((at, at), 1, 1).unwrap();
        assert_eq!(texts(&e), ["uno", "", "dos"]);
        e.move_paragraphs((cell, cell), true).unwrap();
        assert_eq!(texts(&e), ["uno", "", "dos"]);
        let two = nth(&e, 2);
        assert!(e.move_paragraphs((two, two), true).is_err(), "a table is not left last");
        let one = nth(&e, 0);
        e.move_paragraphs((one, one), false).unwrap();
        assert_eq!(texts(&e), ["", "uno", "dos"]);
        assert!(e.move_paragraphs((one, cell), false).is_err());
    }
    #[test]
    fn by_several_parts_with_a_heading() {
        let mut e = with(&["ciudad;hab;país", "Vigo;30;ES", "Lyon;100;FR", "ávila;5;ES", "Nice;30;FR"]);
        let s = (nth(&e, 0), nth(&e, 4));
        let how = SortBy { keys: vec![(Some(2), true), (Some(1), false)], between: ';', numeric: true, header: true, ..Default::default() };
        e.sort_paragraphs(s, &how).unwrap();
        assert_eq!(texts(&e), ["ciudad;hab;país", "Nice;30;FR", "Lyon;100;FR", "ávila;5;ES", "Vigo;30;ES"]);
        // A part that is not there is empty, and more keys than there can be do no harm.
        let keys = (0..50).map(|k| (Some(k + 40), k % 2 == 0)).collect();
        e.sort_paragraphs((nth(&e, 0), nth(&e, 4)), &SortBy { keys, between: ';', ..Default::default() }).unwrap();
        assert_eq!(texts(&e)[1], "Nice;30;FR");
        e.undo(false);
        e.undo(false);
        assert_eq!(texts(&e)[1], "Vigo;30;ES");
    }
    #[test]
    fn a_field_or_a_comment_of_several_is_not_split() {
        let p = |a: &str, t: &str, b: &str| format!("<w:p>{a}<w:r><w:t>{t}</w:t></w:r>{b}</w:p>");
        let begin = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>TOC</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>";
        let end = "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
        let mark = |k: &str, id: u8| format!("<w:{k} w:id=\"{id}\"/>");
        let cases = [
            (begin.to_string(), end.to_string()),
            (mark("commentRangeStart", 1), mark("commentRangeEnd", 1)),
            ("<w:bookmarkStart w:id=\"3\" w:name=\"x\"/>".into(), mark("bookmarkEnd", 3)),
        ];
        for (a, b) in &cases {
            // In one paragraph it goes with it; from one to another it stops the sorting.
            for (body, fine) in [(p(a, "z", b) + &p("", "b", "") + &p("", "a", ""), true), (p(a, "z", "") + &p("", "b", b) + &p("", "a", ""), false)] {
                let mut e = crate::edit_tests::editor_with(&body);
                let s = (nth(&e, 0), nth(&e, 2));
                assert_eq!(e.sort_paragraphs(s, &SortBy::default()).is_ok(), fine, "{a}");
                assert_eq!(texts(&e), if fine { ["a", "b", "z"] } else { ["z", "b", "a"] });
                let rows: String = body.split_inclusive("</w:p>").map(|p| format!("<w:tr><w:tc>{p}</w:tc></w:tr>")).collect();
                let mut e = crate::edit_tests::editor_with(&format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/></w:tblGrid>{rows}</w:tbl><w:p/>"));
                assert_eq!(e.sort_table(e.start(), &SortBy::default()).is_ok(), fine, "{a}, in a table");
            }
        }
    }
    #[test]
    fn sorts() {
        let mut e = with(&["título", "10 peras", "Ñu", "nube", "9 higos", "África", "zorro", "fin"]);
        let s = (nth(&e, 1), nth(&e, 6));
        e.sort_paragraphs(s, &SortBy::default()).unwrap();
        assert_eq!(texts(&e), ["título", "10 peras", "9 higos", "África", "nube", "Ñu", "zorro", "fin"]);
        e.undo(false).unwrap();
        e.sort_paragraphs(s, &SortBy { numeric: true, keys: vec![(None, true)], ..Default::default() }).unwrap();
        assert_eq!(texts(&e), ["título", "10 peras", "9 higos", "zorro", "Ñu", "nube", "África", "fin"]);
        let one = nth(&e, 0);
        assert!(e.sort_paragraphs((one, one), &SortBy::default()).is_err());
    }
    #[test]
    fn space_and_a_line() {
        let mut e = with(&["uno", "---"]);
        let s = (nth(&e, 0), nth(&e, 1));
        let before = e.paragraph(s.0.p).unwrap().prop.after;
        e.more_spacing(s, true).unwrap();
        assert_eq!(e.paragraph(s.1.p).unwrap().prop.after, before + 6.);
        for _ in 0..9 {
            e.more_spacing(s, false).unwrap();
        }
        assert_eq!((e.paragraph(s.0.p).unwrap().prop.before, e.paragraph(s.0.p).unwrap().prop.after), (0., 0.));
        let end = e.final_();
        let s = e.dashes_to_line((end, end)).unwrap();
        assert_eq!(texts(&e), ["uno", "", ""]);
        assert!(e.paragraph(nth(&e, 1).p).unwrap().prop.borders[2].is_some() && s.1 == nth(&e, 2));
        e.undo(false).unwrap();
        assert_eq!(texts(&e), ["uno", "---"]);
        let one = nth(&e, 0);
        assert_eq!(e.insert_line((one, one)).unwrap().1, nth(&e, 2));
        assert_eq!(texts(&e), ["uno", "", "---"]);
    }
}

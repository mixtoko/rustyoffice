//! Marks of what a redacted copy will cover: put them, take them away, find them.
use super::*;
use crate::redact::{every, is_marked, MARK};

/// More places than these are not marked at once.
const MAX_PLACES: usize = 20_000;

impl Editor {
    /// What is marked, in order.
    pub fn redaction_marks(&self) -> Vec<Selection> {
        let mut o: Vec<Selection> = vec![];
        every(&self.doc, &mut |p| {
            let mut i = 0;
            let mut last: Option<Selection> = None;
            for t in p.chunks.iter().filter(|_| p.id != 0) {
                let end = i + t.content.len() as u32;
                if is_marked(&t.prop) {
                    last = Some((last.map_or(TextPos { p: p.id, i }, |s| s.0), TextPos { p: p.id, i: end }));
                } else {
                    o.extend(last.take());
                }
                i = end;
            }
            o.extend(last);
        });
        o
    }
    /// Marks the selection or, if all of it already was, takes the mark away.
    pub fn toggle_redaction(&mut self, sel: Selection) -> R<Selection> {
        let mut marks: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        self.redaction_marks().into_iter().for_each(|s| marks.entry(s.0.p).or_default().push((s.0.i, s.1.i)));
        let pieces = self.pieces(sel);
        let mut any = false;
        let marked = pieces.iter().all(|(p, v)| {
            v.iter().all(|(a, b, _)| {
                let b = (*b).min(self.len(*p));
                any |= *a < b;
                *a >= b || marks.get(p).is_some_and(|m| m.iter().any(|(c, d)| c <= a && *d >= b))
            })
        });
        if !any {
            return Err("selecciona lo que hay que censurar".into());
        }
        self.format_value(sel, &[CharFormat::Background((!marked).then_some(MARK))])
    }
    /// Marks every place that says a text, in one step. Returns how many there are.
    pub fn mark_redactions(&mut self, sel: Selection, text: &str) -> R<(Selection, usize)> {
        let want: Vec<char> = text.trim().chars().flat_map(char::to_lowercase).collect();
        if want.is_empty() {
            return Err("escribe el texto que hay que censurar".into());
        }
        let mut v: Vec<Selection> = vec![];
        every(&self.doc, &mut |p| {
            if p.id == 0 || v.len() >= MAX_PLACES {
                return;
            }
            // Each letter with where it comes from, as making it lowercase may change its length.
            let s = p.logical();
            let c: Vec<(char, usize, usize)> = s.char_indices().flat_map(|(i, c)| c.to_lowercase().map(move |l| (if l.is_whitespace() { ' ' } else { l }, i, i + c.len_utf8()))).collect();
            let mut i = 0;
            while i + want.len() <= c.len() {
                if c[i..i + want.len()].iter().zip(&want).all(|(a, b)| a.0 == if b.is_whitespace() { ' ' } else { *b }) {
                    let at = |i: usize| TextPos { p: p.id, i: i as u32 };
                    v.push((at(c[i].1), at(c[i + want.len() - 1].2)));
                    i += want.len();
                } else {
                    i += 1;
                }
            }
        });
        let n = v.len();
        if n == 0 {
            return Err("ese texto no está en el documento".into());
        }
        self.background_of(sel, v, Some(MARK)).map(|s| (s, n))
    }
    pub fn clear_redactions(&mut self, sel: Selection) -> R<Selection> {
        let v = self.redaction_marks();
        self.background_of(sel, v, None)
    }
    fn background_of(&mut self, sel: Selection, v: Vec<Selection>, c: Option<u32>) -> R<Selection> {
        let (first, rest) = v.split_first().ok_or("no hay nada marcado para censurar")?;
        self.lend_ranges(*first, rest);
        let r = self.format_value(*first, &[CharFormat::Background(c)]);
        self.drop_ranges();
        r.map(|_| sel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::editor_with;

    #[test]
    fn marked_and_unmarked() {
        let mut e = editor_with("<w:p><w:r><w:t>Ana y Eva</w:t></w:r></w:p><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>A</w:t></w:r><w:r><w:t>NA dice</w:t></w:r></w:p>");
        let s = (e.start(), e.start());
        assert!(e.toggle_redaction(s).is_err() && e.mark_redactions(s, "Luis").is_err() && e.clear_redactions(s).is_err());
        assert_eq!(e.mark_redactions(s, " ana").unwrap().1, 2);
        let at = |p: u32, a, b| (TextPos { p, i: a }, TextPos { p, i: b });
        let (p, q) = (e.ids[0], e.ids[1]);
        assert_eq!(e.redaction_marks(), [at(p, 0, 3), at(q, 0, 3)]);
        // A part of what is marked, and then more than that.
        e.toggle_redaction(at(p, 1, 2)).unwrap();
        assert_eq!(e.redaction_marks(), [at(p, 0, 1), at(p, 2, 3), at(q, 0, 3)]);
        e.toggle_redaction((TextPos { p, i: 6 }, TextPos { p: q, i: 3 })).unwrap();
        assert_eq!(e.redaction_marks(), [at(p, 0, 1), at(p, 2, 3), at(p, 6, 9), at(q, 0, 3)]);
        // Saved with the document, and all gone in one step.
        let again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(again.redaction_marks().len(), 4);
        e.clear_redactions(s).unwrap();
        assert!(e.redaction_marks().is_empty());
        e.undo(false).unwrap();
        assert_eq!(e.redaction_marks().len(), 4);
    }
}

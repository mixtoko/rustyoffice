//! The saved text of the fields that say something of the document itself: its title, its file, how many
//! pages it has. Here they are always seen up to date; Word shows what the file has saved for them.
use super::cell_formulas::set_results;
use super::*;
use crate::fields::{self, Field as Live, FieldData, LiveField};
use crate::RunContent;

/// Whether saving is enough to bring it up to date: not the names of people nor of folders, that nobody
/// asked to write again.
fn by_itself(k: &LiveField) -> bool {
    matches!(k, LiveField::Title | LiveField::Subject | LiveField::FileName { path: false })
}
fn locked(p: &Elem) -> bool {
    let mut any = false;
    p.walk(&mut |x| any |= fields::locked(x.attr("fldLock").as_deref()));
    any
}
/// What it says now. With nothing to say, it stays as it was.
fn value(kind: LiveField, instr: &str, d: &FieldData, language: &str) -> Option<String> {
    let f = Live { kind, cached: String::new(), case: fields::case_of(instr) };
    Some(f.value(d, language)).filter(|t| !t.trim().is_empty())
}

impl Editor {
    /// What one of these fields has to have saved.
    fn data_value(&self, instr: &str, language: &str) -> Option<String> {
        let kind = fields::parse(instr);
        if ooxml::word_fields::words(instr).first().is_some_and(|w| w.eq_ignore_ascii_case("NUMPAGES")) {
            let format = if let Some(LiveField::PageTotal(f)) = kind { f } else { "decimal" };
            return (!self.page_labels.is_empty()).then(|| crate::numbering::number(self.page_labels.len() as i64, format));
        }
        let kind = kind.filter(|k| by_itself(k) || matches!(k, LiveField::Author | LiveField::FileName { .. } | LiveField::Date { .. }))?;
        value(kind, instr, &self.doc.field_data, language)
    }
    /// Brings them up to date when it is asked for, with those of headers and notes.
    pub(super) fn update_data_fields(&mut self, sel: Selection) -> R<(Selection, usize)> {
        let mut v: Vec<u32> = vec![];
        let d = &self.doc;
        crate::all_paragraphs(d, &mut |p| {
            if p.id != 0 && p.chunks.iter().any(|c| matches!(c.content, RunContent::Field(_) | RunContent::PageCount)) {
                v.push(p.id);
            }
        });
        v.retain(|p| self.order.contains_key(p));
        if v.is_empty() {
            return Ok((sel, 0));
        }
        let mut n = 0;
        let s = self.step(sel, false, |e| {
            for p in v {
                let lang = e.language_at(TextPos { p, i: 0 }).unwrap_or_default();
                e.refresh_fields(p, &mut n, &mut |e, i| e.data_value(i, &lang))?;
            }
            Ok(sel)
        })?;
        Ok((self.valid(s), n))
    }
    /// The parts whose title or file name is not the one saved, as they have to be written. The document
    /// itself does not change: it already shows them.
    pub(super) fn with_data_fields(&mut self) -> Vec<(String, Tree)> {
        let mut stale: Vec<u32> = vec![];
        let d = &self.doc;
        crate::all_paragraphs(d, &mut |p| {
            let old = |c: &crate::Run| matches!(&c.content, RunContent::Field(f) if by_itself(&f.kind) && f.value(&d.field_data, "") != f.cached);
            if p.id != 0 && p.chunks.iter().any(old) {
                stale.push(p.id);
            }
        });
        if stale.is_empty() {
            return vec![];
        }
        let parts = std::iter::once((&self.part, &self.tree)).chain(self.others.iter().map(|p| (&p.name, &p.tree)));
        let mut out: Vec<(String, Tree)> = parts.filter(|t| stale.iter().any(|p| t.1.root.find(*p).is_some())).map(|(n, t)| (n.clone(), t.clone())).collect();
        let d = self.doc.field_data.clone();
        for (_, t) in &mut out {
            for p in &stale {
                let Some(x) = t.root.find_mut(*p).filter(|x| !locked(x)) else { continue };
                set_results(self, x, &mut |i| fields::parse(i).filter(by_itself).and_then(|k| value(k, i, &d, "")));
            }
        }
        out
    }
}

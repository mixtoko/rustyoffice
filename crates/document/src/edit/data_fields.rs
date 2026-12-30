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
/// The section of each paragraph with a `SECTIONPAGES`: that of a note is the one of its mark, and that
/// of a header, the first one that has it.
fn sections_of(d: &Document) -> HashMap<u32, usize> {
    let says = |p: &Paragraph| p.chunks.iter().any(|c| matches!(&c.content, RunContent::Field(f) if matches!(f.kind, LiveField::SectionPages(_))));
    let (mut v, mut any) = (HashMap::new(), false);
    crate::all_paragraphs(d, &mut |p| any |= says(p));
    if !any {
        return v;
    }
    for (i, s) in d.sections.iter().enumerate() {
        let mut notes = vec![];
        let mut put = |b: &[Block], notes: &mut Vec<usize>| {
            crate::paragraphs(b, &mut |p| {
                if says(p) {
                    v.entry(p.id).or_insert(i);
                }
                notes.extend(p.chunks.iter().filter_map(|c| if let RunContent::Note(n) = c.content { Some(n) } else { None }));
            })
        };
        put(&s.blocks, &mut notes);
        for n in std::mem::take(&mut notes) {
            put(d.notes.get(n).map_or(&[], |n| &n.blocks), &mut notes);
        }
        for z in s.headers.iter().chain(&s.footers).flatten() {
            put(z, &mut notes);
        }
    }
    v
}
fn locked(p: &Elem) -> bool {
    let mut any = false;
    p.walk(&mut |x| any |= fields::locked(x.attr("fldLock").as_deref()));
    any
}
/// A paragraph with more than this and one that is locked stays as it was.
const MOST_LOCKED: usize = 2000;
/// What it says now. With nothing to say, it stays as it was.
fn value(kind: LiveField, instr: &str, d: &FieldData, language: &str) -> Option<String> {
    let f = Live { kind, cached: String::new(), case: fields::case_of(instr) };
    Some(f.value(d, language)).filter(|t| !t.trim().is_empty())
}

impl Editor {
    /// What one of these fields has to have saved.
    fn data_value(&self, instr: &str, language: &str, section: Option<usize>) -> Option<String> {
        let kind = fields::parse(instr);
        if matches!(kind, Some(LiveField::SectionPages(_))) {
            return fields::section_pages(instr, *self.section_pages.get(section?)?);
        }
        if ooxml::word_fields::words(instr).first().is_some_and(|w| w.eq_ignore_ascii_case("NUMPAGES")) {
            let format = if let Some(LiveField::PageTotal(f)) = kind { f } else { "decimal" };
            return (!self.page_labels.is_empty()).then(|| crate::numbering::number(self.page_labels.len() as i64, format));
        }
        let kind = kind.filter(|k| by_itself(k) || matches!(k, LiveField::Author | LiveField::FileName { .. } | LiveField::Date { .. }))?;
        value(kind, instr, &self.doc.field_data, language)
    }
    /// Brings them up to date when it is asked for, with those of headers and notes.
    pub(super) fn update_data_fields(&mut self, sel: Selection) -> R<(Selection, usize)> {
        let mut v: Vec<(u32, String)> = vec![];
        let d = &self.doc;
        crate::all_paragraphs(d, &mut |p| {
            if p.id != 0 && p.chunks.iter().any(|c| matches!(c.content, RunContent::Field(_) | RunContent::PageCount)) {
                v.push((p.id, Self::language_in(p, 0).unwrap_or_default()));
            }
        });
        v.retain(|p| self.order.contains_key(&p.0));
        let sections = sections_of(&self.doc);
        if v.is_empty() {
            return Ok((sel, 0));
        }
        let mut n = 0;
        let s = self.step(sel, false, |e| {
            for (p, lang) in v {
                e.refresh_fields(p, &mut n, &mut |e, i| e.data_value(i, &lang, sections.get(&p).copied()))?;
            }
            Ok(sel)
        })?;
        Ok((self.valid(s), n))
    }
    /// How many pages each section has now (`layout::section_pages`), for what is saved of the fields
    /// that say it. Empty if it is not known.
    pub fn lend_section_pages(&mut self, v: Vec<u32>) {
        self.section_pages = v;
    }
    /// The parts whose title, file name or pages of a section are not the ones saved, as they have to be written. The document
    /// itself does not change: it already shows them.
    pub(super) fn with_data_fields(&mut self) -> Vec<(String, Tree)> {
        let mut stale: HashSet<u32> = HashSet::new();
        let d = &self.doc;
        let sections = if self.section_pages.is_empty() { HashMap::new() } else { sections_of(d) };
        let pages = |p: u32| sections.get(&p).and_then(|i| self.section_pages.get(*i)).copied();
        crate::all_paragraphs(d, &mut |p| {
            let count = pages(p.id);
            // With nothing to say it is not out of date: it stays as it was.
            let old = |c: &crate::Run| matches!(&c.content, RunContent::Field(f) if by_itself(&f.kind) && { let t = f.value(&d.field_data, ""); !t.trim().is_empty() && t != f.cached }
                || matches!(f.kind, LiveField::SectionPages(k) if count.is_some_and(|n| crate::numbering::number(n.into(), k) != f.cached)));
            if p.id != 0 && p.chunks.iter().any(old) {
                stale.insert(p.id);
            }
        });
        if stale.is_empty() {
            return vec![];
        }
        let has = |t: &Tree| {
            let mut any = false;
            t.root.walk(&mut |x| any |= stale.contains(&x.id));
            any
        };
        let parts = std::iter::once((&self.part, &self.tree)).chain(self.others.iter().map(|p| (&p.name, &p.tree)));
        let mut out: Vec<(String, Tree)> = parts.filter(|t| has(t.1)).map(|(n, t)| (n.clone(), t.clone())).collect();
        let counts: HashMap<u32, u32> = sections.keys().filter_map(|p| Some((*p, pages(*p)?))).collect();
        let d = self.doc.field_data.clone();
        // All in one look at each part, however many there are.
        for (_, t) in &mut out {
            t.root.walk_mut(&mut |x| {
                if !stale.contains(&x.id) {
                    return;
                }
                let count = counts.get(&x.id).copied();
                let mut say = |i: &str| match fields::parse(i)? {
                    LiveField::SectionPages(_) => fields::section_pages(i, count?),
                    k => Some(k).filter(by_itself).and_then(|k| value(k, i, &d, "")),
                };
                if !locked(x) {
                    set_results(self, x, &mut say);
                } else if x.children.len() < MOST_LOCKED {
                    // The others that are with it do change. Each one is looked for in the paragraph.
                    self.say_in_fields(x, &mut |_, i| say(i));
                }
            });
        }
        out
    }
}

#[cfg(test)]
#[path = "data_fields_tests.rs"]
mod tests;

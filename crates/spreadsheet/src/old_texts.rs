//! The texts that no cell has any more. A cell that is deleted or typed again leaves its text in the
//! list all the sheets share, where whoever is sent the file can read it. On saving, those are left
//! empty in their place: the numbers of the others, that every cell uses, stay the same.
use crate::edit::{err, Editor, R};
use crate::{chunks, Kind, Workbook};

impl Editor {
    /// The list of texts without the unused ones, with the name of its part. `None` if there is
    /// nothing to take out, or it cannot be told.
    pub(crate) fn without_old_texts(&mut self, l: &Workbook) -> R<Option<(String, Vec<u8>)>> {
        // Those after them are written in their cells.
        let mut old: Vec<bool> = (0..l.texts.file as usize).map(|i| !l.texts.get(i).is_empty()).collect();
        for h in &l.sheets {
            let mut last = None;
            for r in &h.rows {
                // Equal rows share their cells.
                if last.replace(r.begin) == Some(r.begin) && r.is_shared() {
                    continue;
                }
                for c in h.cells[r.range()].iter().filter(|c| c.kind == Kind::SharedStr) {
                    if let Some(x) = old.get_mut(c.datum as usize) {
                        *x = false;
                    }
                }
            }
        }
        if !old.contains(&true) {
            return Ok(None);
        }
        let rels = self.package.relationships(&self.workbook_part);
        // The sheets of macros and of dialogs may have cells that are not read.
        if rels.values().any(|r| matches!(r.kind.as_str(), "xlMacrosheet" | "xlIntlMacrosheet" | "dialogsheet")) {
            return Ok(None);
        }
        let Some(part) = rels.into_values().find(|r| r.kind == "sharedStrings" && !r.external).map(|r| r.target) else { return Ok(None) };
        let s = chunks::into_text(self.package.part(&part).map_err(err)?).map_err(err)?;
        Ok(emptied(&s, &old).map_err(err)?.map(|t| (part, t.into_bytes())))
    }
}

/// The list with those texts empty. `None` if they are not all where they are expected.
fn emptied(s: &str, old: &[bool]) -> Result<Option<String>, ooxml::Error> {
    let Some(root) = chunks::open(s, 0)?.filter(|r| !r.blank) else { return Ok(None) };
    let mut o = String::with_capacity(s.len());
    let (mut at, mut done, mut n) = (root.end, 0, 0);
    while let Some(c) = chunks::next(s, at)? {
        at = c.end;
        if c.local() != "si" {
            continue;
        }
        if old.get(n) == Some(&true) {
            let pre = &c.name[..c.name.len() - 2];
            o.push_str(&s[done..c.begin]);
            o.push_str(&format!("<{pre}si><{pre}t/></{pre}si>"));
            done = c.end;
        }
        n += 1;
    }
    o.push_str(&s[done..]);
    Ok((n == old.len()).then_some(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_those_not_used() {
        let s = "<?xml version=\"1.0\"?><!-- <si> --><x:sst xmlns:x=\"m\" count=\"3\"><x:si><x:t>one</x:t></x:si> <x:si><x:r><x:t>two</x:t></x:r><x:rPh sb=\"0\"><x:t>ni</x:t></x:rPh></x:si><x:si/><x:extLst><x:ext/></x:extLst></x:sst>";
        assert_eq!(emptied(s, &[false, true, false]).unwrap().unwrap(), s.replace("<x:r><x:t>two</x:t></x:r><x:rPh sb=\"0\"><x:t>ni</x:t></x:rPh>", "<x:t/>"));
        // Not as many as were read: it is left alone.
        assert!(emptied(s, &[true, true]).unwrap().is_none());
        assert!(emptied("<sst/>", &[]).unwrap().is_none());
        assert!(emptied("<sst><si><t>", &[true]).is_err());
    }
}

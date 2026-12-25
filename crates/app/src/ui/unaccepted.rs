//! What is being written in a dialog and has not been accepted (a comment, a note, a formula, an
//! equation) goes with the recovery copy of its document: in a part of its own, that is taken out
//! when it is recovered and shown to be copied. It is not put in the document: it was not in it.
use super::dialog::{Content, Control, Dialog};
use super::*;

/// Where it goes in a copy. No saved document has it.
const PART: &str = "rustyoffice/unaccepted.txt";
/// More than this is not kept.
const MOST: usize = 256 << 10;
/// What is typed in a field of one line counts when it is a text: a number or a name is typed again.
pub(super) const LONG: usize = 30;
const TEXT: u8 = 1;

/// Whether a text is worth keeping, by the kind of field it is in.
pub(super) fn counts(s: &str, lines: bool) -> bool {
    let s = s.trim();
    !s.is_empty() && (lines || s.chars().nth(LONG - 1).is_some())
}
/// `more` after what there was.
pub(super) fn join(a: Option<String>, more: &str) -> String {
    let mut a = a.map_or(String::new(), |a| a + "\n\n") + more;
    if a.len() > MOST {
        let end = (0..=MOST).rev().find(|i| a.is_char_boundary(*i)).unwrap_or(0);
        a.truncate(end);
    }
    a
}
/// The copy with that text. As it was if it cannot: the document goes first.
pub(super) fn put(b: Vec<u8>, text: &str) -> Vec<u8> {
    if !b.starts_with(b"PK") {
        return b;
    }
    let b = Arc::new(b);
    let made = ooxml::Package::from_shared(b.clone()).ok().and_then(|mut q| {
        // There may be some already.
        let had = if q.exists(PART) { q.part(PART).ok().and_then(|b| String::from_utf8(b).ok()) } else { None };
        q.set(PART, join(had, text).into_bytes());
        q.write().ok()
    });
    made.unwrap_or_else(|| Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}
/// The document of a copy, and that text if it has one.
pub(super) fn take(b: Vec<u8>) -> (Vec<u8>, Option<String>) {
    if !b.starts_with(b"PK") {
        return (b, None);
    }
    let b = Arc::new(b);
    let found = ooxml::Package::from_shared(b.clone()).ok().filter(|q| q.exists(PART)).and_then(|mut q| {
        let text = String::from_utf8_lossy(&q.head(PART, MOST as u64).ok()?).chars().filter(|c| *c == '\n' || !c.is_control()).collect::<String>();
        q.delete(PART);
        Some((q.write().ok()?, Some(text).filter(|t| !t.trim().is_empty())))
    });
    found.unwrap_or_else(|| (Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()), None))
}

/// The texts of the copies that were recovered.
struct Unaccepted;
impl Content for Unaccepted {
    fn title(&self) -> String {
        "Lo que estabas escribiendo".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Muted("No llegaste a aceptarlo, así que no está en el documento. Cópialo de aquí si lo quieres.".into())],
            vec![Control::Lines { id: TEXT, width: 448., rows: 10 }],
        ]
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}

impl App {
    /// What is being written in a dialog over a tab.
    pub(super) fn unaccepted(&self, tab: u64) -> Option<String> {
        let mut v = vec![];
        if let Some(d) = &self.dialog {
            d.unaccepted(tab, &mut v);
        }
        self.writer_unaccepted(tab, &mut v);
        self.layout_unaccepted(tab, &mut v);
        v.extend(self.equation.as_ref().and_then(|p| p.unaccepted(tab)));
        v.into_iter().fold(None, |a, s| Some(join(a, s)))
    }
    /// Shows what was recovered, when there is nothing else open.
    pub(super) fn show_unaccepted(&mut self) {
        if self.dialog.is_some() || self.common.dialog.is_some() || self.common.recovery.unaccepted.is_none() {
            return;
        }
        let Some(text) = self.common.recovery.unaccepted.take() else { return };
        self.open_free_dialog(Box::new(Unaccepted), vec![(TEXT, text)], TEXT);
        // If this ends badly too, it is not lost either.
        if let Some(d) = &mut self.dialog {
            d.is_typed(TEXT);
        }
    }
}

#[cfg(test)]
#[path = "unaccepted_tests.rs"]
mod tests;

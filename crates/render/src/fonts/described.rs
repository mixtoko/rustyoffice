//! The fonts of a text document: the ones it carries, and what it says to use for those that are
//! not installed (`ooxml::font_table`).
use super::*;
use ooxml::font_table::{Described, FontTable, Kind};

/// The table of the last document laid out, and what came out of it.
pub(super) struct OfDocument {
    table: Arc<FontTable>,
    found: FastMap<FaceKey, Option<Arc<Face>>>,
    /// That document is being laid out now.
    now: bool,
}

impl OfDocument {
    /// Nobody else has the table: the document is gone.
    pub(super) fn is_closed(&self) -> bool {
        !self.now && Arc::strong_count(&self.table) == 1
    }
}

/// While it lives, the names of fonts are those of a document.
pub struct WithTable<'a>(&'a mut Fonts);
impl std::ops::Deref for WithTable<'_> {
    type Target = Fonts;
    fn deref(&self) -> &Fonts {
        self.0
    }
}
impl std::ops::DerefMut for WithTable<'_> {
    fn deref_mut(&mut self) -> &mut Fonts {
        self.0
    }
}
impl Drop for WithTable<'_> {
    fn drop(&mut self) {
        self.0.now(false);
    }
}

impl Fonts {
    /// These fonts for laying out a document that says `t` of its own.
    pub fn of_document(&mut self, t: Option<&Arc<FontTable>>) -> WithTable<'_> {
        if let Some(t) = t {
            if !self.of_document.as_ref().is_some_and(|d| Arc::ptr_eq(&d.table, t)) {
                self.of_document = Some(OfDocument { table: t.clone(), found: Default::default(), now: false });
            }
            self.now(true);
        }
        WithTable(self)
    }
    /// What `find` gave last is of no use when it changes.
    fn now(&mut self, on: bool) {
        if let Some(d) = self.of_document.as_mut().filter(|d| d.now != on) {
            d.now = on;
            self.recent = Default::default();
        }
    }

    /// The font for a name of the document being laid out, if it says something better than
    /// what is found without it.
    pub(super) fn described(&mut self, name: &str, bold: bool, italic: bool) -> Option<Arc<Face>> {
        let d = self.of_document.as_ref().filter(|d| d.now)?;
        let name = font_name(name);
        let k = (name.trim().to_lowercase(), bold, italic);
        if let Some(f) = d.found.get(&k) {
            return f.clone();
        }
        let t = d.table.clone();
        let f = t.of(&k.0).and_then(|d| self.carried(&t, d, name, bold, italic).or_else(|| self.instead(d, name, bold, italic)));
        if let Some(d) = &mut self.of_document {
            d.found.insert(k, f.clone());
        }
        f
    }

    /// The font the document carries, unless it is installed: that one is whole.
    fn carried(&mut self, t: &FontTable, d: &Described, name: &str, bold: bool, italic: bool) -> Option<Arc<Face>> {
        let k = bold as usize + 2 * italic as usize;
        // Itself, or a plainer one with the rest imitated.
        let from = [k, k & 1, k & 2, 0].into_iter().find(|k| d.carried[*k].is_some())?;
        if self.exact(name).is_some() {
            return None;
        }
        let open = || {
            let mut left = t.left.lock().ok()?;
            let b = d.carried[from].as_ref()?.bytes(fontfile::MAX_FONT, &mut left.bytes)?;
            // Written again: the font engine never opens the bytes of a file.
            let work = left.work.get_or_insert(fontfile::MAX_WORK);
            let b = fontfile::rebuild(b, name, from & 1 != 0, from & 2 != 0, work)?;
            let generic = match d.kind {
                Some(Kind::Serif) => Some("serif"),
                Some(Kind::Fixed) => Some("monospace"),
                _ => None,
            };
            Some(Fonts::embedded(b, name, bold, italic, generic)? as ooxml::font_table::Made)
        };
        d.made[k].get_or_init(open).clone()?.downcast().ok()
    }

    /// The one to use for a font that is not installed: the other name it gives, or the usual one
    /// of its kind.
    fn instead(&mut self, d: &Described, name: &str, bold: bool, italic: bool) -> Option<Arc<Face>> {
        let usual = d.kind.map(|k| match k {
            Kind::Serif => "Times New Roman",
            Kind::Sans => "Arial",
            Kind::Fixed => "Courier New",
        });
        if d.others.is_empty() && usual.is_none() || self.known(name, bold, italic) {
            return None;
        }
        let other = d.others.iter().map(|o| &**o).find(|o| self.known(o, bold, italic)).or(usual)?;
        let before = self.substituted.clone();
        let f = self.find_by_name(other, bold, italic);
        self.substituted = before;
        self.substituted.insert((without_mark(name).into(), f.family.clone()));
        Some(f)
    }

    /// Whether there is something to draw a font of that name with: itself, or one chosen for it
    /// here or by the system. What the system gives for any name is not.
    fn known(&mut self, name: &str, bold: bool, italic: bool) -> bool {
        const NOBODY: &str = "RustyOffice no such font";
        let name = font_name(name);
        let n = name.trim().to_lowercase();
        if Self::bundled(&n, bold, italic).is_some() || similar(&n).is_some() {
            return true;
        }
        let before = self.substituted.clone();
        let [f, any] = [name, NOBODY].map(|n| self.find_by_name(n, bold, italic));
        self.substituted = before;
        f.family.eq_ignore_ascii_case(name) || same_widths(&n, &f.family) || f.family != any.family
    }
}

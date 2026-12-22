//! What a PDF takes from the document beyond its pages: the structure of a tagged PDF and
//! the form fields.
use super::super::paper::{Job, Origin};
use super::super::*;

/// The open text document has form fields.
pub(super) fn has_forms(p: &Tab) -> bool {
    matches!(&p.view, View::Word(v) if v.slides.is_none() && v.document().is_some_and(|d| d.forms))
}

impl App {
    /// Adds the structure and the fields to a PDF job. The text document is read for editing
    /// if it was not yet, and then its pages are the ones that go, so that both agree.
    pub(in crate::ui) fn pdf_extras(&mut self, t: &mut Job, tagged: bool, forms: bool) {
        let is_text = matches!(self.tabs.get(self.current).map(|p| &p.view), Some(View::Word(v)) if v.slides.is_none());
        let ui = crate::lang::lang().code();
        if is_text && !self.load_editing() {
            // A document that cannot be edited still has its text in reading order.
            if tagged {
                t.op.tags = Some(Arc::new(pdf::Structure::plain(ui)));
            }
            return;
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        match &p.view {
            View::Word(v) if v.slides.is_none() => {
                let Some(e) = v.editor() else { return };
                if matches!(t.origin, Origin::Pages(..)) {
                    t.origin = Origin::Pages(Arc::new(v.pages.clone()), vec![]);
                }
                let pages: &[Page] = match &t.origin {
                    Origin::Pages(p, _) => p.ready().unwrap_or(&[]),
                    Origin::Workbook { .. } => return,
                };
                if tagged {
                    let lang = document::lang::main_language(&e.doc).unwrap_or_else(|| ui.to_string());
                    t.op.tags = Some(Arc::new(pdf::tags::from_document(&e.doc, &lang)));
                }
                if forms && e.doc.forms {
                    t.op.forms = Arc::new(pdf::forms::from_fields(&e.all_forms(), pages));
                }
            }
            // Slides and sheets: their text in the order it is drawn.
            _ if tagged => t.op.tags = Some(Arc::new(pdf::Structure::plain(ui))),
            _ => {}
        }
    }
}

/// Reads in another thread whether a Word file has form fields, without reading it all.
pub(super) fn look_for_forms(path: PathBuf, em: EventSender, stamp: u64) {
    let word = path.extension().is_some_and(|e| ["docx", "docm", "dotx", "dotm"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    if !word {
        return;
    }
    std::thread::spawn(move || {
        let found = catch_unwind(AssertUnwindSafe(|| file_has_forms(&path))).unwrap_or(false);
        if found {
            em(Event::Printer(super::Warning::Forms(stamp, true)));
        }
    });
}
fn file_has_forms(path: &Path) -> bool {
    let Ok(mut q) = ooxml::Package::open(path) else { return false };
    let Ok(part) = q.primary() else { return false };
    let Ok(b) = q.part(&part) else { return false };
    form_markers(&b)
}
/// What only form fields have: old fields' data, or content controls of a kind that is filled in.
pub(super) fn form_markers(b: &[u8]) -> bool {
    const MARKS: [&[u8]; 6] = [b"ffData>", b"checkbox>", b"dropDownList>", b"comboBox>", b":date ", b":text/>"];
    MARKS.iter().any(|m| b.windows(m.len()).any(|w| w == *m))
}

impl super::Dialog {
    /// The fields were found after opening: the option appears, on.
    pub(super) fn offer_forms(&mut self) {
        if self.panes.first().is_some_and(|p| p.1.contains(&super::Row::Forms)) {
            return;
        }
        self.forms = true;
        let row = self.rows.get(self.focus).copied();
        if let Some(p) = self.panes.first_mut() {
            let at = p.1.iter().position(|r| *r == super::Row::Tagged).map_or(p.1.len(), |i| i + 1);
            p.1.insert(at, super::Row::Forms);
        }
        if self.pane == 0 {
            self.rows = self.panes[0].1.clone();
            self.focus = row.and_then(|r| self.rows.iter().position(|x| *x == r)).unwrap_or(0);
        }
    }
}

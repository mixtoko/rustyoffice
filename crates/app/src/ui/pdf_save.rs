//! Saving a PDF opened as a drawing: the original is never written over, so it asks whether what
//! was corrected goes to another PDF or to a drawing that can still be edited.
use super::file::Prompt;
use super::*;

/// The PDF that is written instead of saving a tab.
pub(super) struct Saving {
    tab: u64,
    /// How the tab was when the PDF was made of it.
    version: Option<u64>,
    following: After,
}

impl App {
    /// `true`: asked, nothing to do yet.
    pub(super) fn ask_pdf(&mut self) -> bool {
        let Some(p) = self.tabs.get(self.current).filter(|p| crate::formats::pdf(&p.path) && matches!(p.view, View::Slides(_)) && !p.is_loading) else { return false };
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text: "¿Cómo quieres guardar este PDF?".into(),
            detail: "El original no se cambia. Un PDF nuevo lleva lo que has corregido; un dibujo ODG, además, se puede seguir editando.".into(),
            buttons: vec![("Exportar a PDF…", Action::SaveSheetAs("pdf")), ("Guardar como ODG…", Action::SaveSheetAs("odg")), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    /// Asks where the new PDF goes; once written, the tab counts as saved.
    pub(super) fn pdf_again(&mut self, following: After) -> Option<WindowCommand> {
        self.signing.plain_export();
        self.forget_export();
        let mut r = self.choose_pdf();
        let p = self.tabs.get(self.current)?;
        if let Some(WindowCommand::SaveAs { name, .. }) = &mut r {
            *name = free_name(&p.path);
            self.pdf_saves = Some(Saving { tab: p.id, version: None, following });
        }
        self.following = After::Nothing;
        r
    }
    /// The PDF of the current tab is being made.
    pub(super) fn pdf_begins(&mut self) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let version = version(p).filter(|_| p.conversion.is_some());
        match &mut self.pdf_saves {
            Some(s) if s.tab == p.id && version.is_some() => s.version = version,
            _ => self.pdf_saves = None,
        }
    }
    /// It is written, or it could not be. Goes on with what was being done.
    pub(super) fn pdf_saved(&mut self, id: u64, done: bool) -> Option<WindowCommand> {
        let s = self.pdf_saves.take_if(|s| s.tab == id)?;
        let i = self.tabs.iter().position(|p| p.id == id)?;
        let p = &mut self.tabs[i];
        // Something else was changed in the meantime: that is not in the PDF.
        if !done || s.version.is_none() || version(p) != s.version {
            return None;
        }
        p.mark_saved();
        if s.following == After::Nothing {
            return None;
        }
        if i != self.current {
            self.choose(i);
        }
        self.following = s.following;
        self.after()
    }
}

fn version(p: &Tab) -> Option<u64> {
    match &p.view {
        View::Slides(v) => v.editor.as_ref().map(|e| e.current_version()).or(Some(0)),
        _ => None,
    }
}
/// A name for the new PDF, beside the original and not in use.
fn free_name(path: &Path) -> String {
    let base = trf!("{} corregido", path.file_stem().unwrap_or_default().to_string_lossy());
    let mut names = std::iter::once(format!("{base}.pdf")).chain((2..1000).map(|n| format!("{base} ({n}).pdf")));
    names.find(|n| path.with_file_name(n).symlink_metadata().is_err()).unwrap_or(format!("{base}.pdf"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn opened(d: &testdir::TempDir) -> (Bench, PathBuf) {
        std::fs::create_dir_all(d.path()).unwrap();
        let p = d.path().join("carta.pdf");
        std::fs::write(&p, include_bytes!("../../../pdf_import/tests/fixtures/libreoffice-draw.pdf")).unwrap();
        let mut b = Bench::new();
        b.app.tabs.clear();
        b.app.open(p.clone());
        b.wait();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(super::super::impress::Op::Duplicate));
        assert!(b.app.tabs[0].is_modified());
        (b, p)
    }

    #[test]
    fn saving_a_pdf_offers_another_pdf() {
        let d = testdir::TempDir::new("pdf-save");
        let (mut b, p) = opened(&d);
        let original = std::fs::read(&p).unwrap();
        assert!(b.app.make(Action::Save).is_none());
        let says: Vec<_> = b.app.prompt.as_ref().unwrap().buttons.iter().map(|b| b.1.clone()).collect();
        assert!(says == [Action::SaveSheetAs("pdf"), Action::SaveSheetAs("odg"), Action::Cancelled]);
        // As a drawing, with its name.
        let Some(WindowCommand::SaveAs { name, pdf: false, .. }) = b.app.reply(Action::SaveSheetAs("odg")) else { panic!("asks where") };
        assert_eq!(name, "carta.odg");
        b.app.handle_event(Event::Save(b.app.tabs[0].id, None));
        // As a PDF: another one, and the tab counts as saved.
        b.app.slides().unwrap().editor.as_mut().unwrap().add_comment(0, "Ana", "Falta la fecha", (50., 60.)).unwrap();
        b.app.make(Action::Save);
        let Some(WindowCommand::SaveAs { id, name, pdf: true, purpose, .. }) = b.app.reply(Action::SaveSheetAs("pdf")) else { panic!("asks where") };
        assert_ne!(name, "carta.pdf");
        let to = d.path().join(&name);
        b.app.handle_event(purpose.answer(id, Some(to.clone())));
        b.wait();
        assert!(std::fs::read(&to).unwrap().starts_with(b"%PDF-"));
        assert!(!b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() == original);
        assert!(b.app.pdf_saves.is_none());
        // What was noted on it is there, and is read again.
        let mut c = Bench::new();
        c.app.open(to);
        c.wait();
        let read = c.app.slides().unwrap().comments_of(0);
        assert!(read.len() == 1 && read[0].text.contains("Falta la fecha"), "{:?}", read.iter().map(|c| &c.text).collect::<Vec<_>>());
    }

    #[test]
    fn closing_goes_on_once_the_pdf_is_written() {
        let d = testdir::TempDir::new("pdf-save-close");
        let (mut b, p) = opened(&d);
        let tab = b.app.tabs[0].id;
        b.app.request_close(0);
        b.app.reply(Action::SaveThen(After::Close));
        let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.reply(Action::SaveSheetAs("pdf")) else { panic!("asks where") };
        // Not written: it stays open, with its changes.
        b.app.handle_event(purpose.answer(id, None));
        assert!(b.app.tabs.iter().any(|t| t.id == tab && t.is_modified()));
        b.app.request_close(0);
        b.app.reply(Action::SaveThen(After::Close));
        let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.reply(Action::SaveSheetAs("pdf")) else { panic!("asks where") };
        b.app.handle_event(purpose.answer(id, Some(p.with_file_name("otra.pdf"))));
        b.wait();
        assert!(p.with_file_name("otra.pdf").exists() && b.app.tabs.iter().all(|t| t.id != tab));
    }
}

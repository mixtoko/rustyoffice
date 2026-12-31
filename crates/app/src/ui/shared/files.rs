//! More ways of saving, closing and reading files again.
use super::*;
use crate::ui::file::Prompt;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    SaveCopy,
    /// The same of what could not be saved, though the copy does not say all the same.
    CopyAnyway,
    /// Asks how to make the pictures lighter, and then for the file.
    Lighter,
    SaveLighter,
    SaveAll,
    CloseAll,
    /// All the tabs but the one in view.
    CloseOthers,
    /// The folder of the document in the file manager, and its path to the clipboard.
    Folder,
    CopyPath,
    /// Saves over a file that another program has open, already asked.
    SaveOver,
    /// Saves a new document as a text file, already told what that does not keep.
    SavePlain,
    /// The chosen picture or chart, to a file of its own.
    SaveObject,
    /// The versions the document keeps in its own file.
    Versions,
    /// Writes the change that waits in `State::version`.
    ChangeVersions,
    /// Reads the file again; if there are changes, asks before losing them.
    Reload,
    /// Already asked.
    Revert,
    /// The panel of recent documents.
    Recent,
    /// A text document as an EPUB book.
    ExportEpub,
    /// The page in sight, or the sheet, as a picture.
    PageImage,
    /// The outline of a text document as a new presentation, and the other way round.
    OutlineToSlides,
    OutlineToText,
    /// The notes of a presentation as a new document, with a picture of each slide or without it.
    NotesToText(bool),
}
#[derive(Default)]
pub(in crate::ui) struct State {
    /// What is being written is a copy, and the tab stays with its own file.
    pub copying: bool,
    /// What the last file written could not take.
    pub lost: Vec<String>,
    /// What the copy made for the mail could not leave behind.
    pub mail_told: Vec<String>,
    /// The next file is written with lighter pictures; and whether it was, once written.
    pub lighter: Option<super::lighter::Ready>,
    pub lightened: Option<bool>,
    /// Tabs whose file another program has open, and it has been said on saving.
    pub shared_told: Vec<u64>,
    /// The same, for not being saved on their own.
    pub waiting_told: Vec<u64>,
    /// A file chosen to save to that another program has open, while it is asked; and once answered.
    pub over: Option<(u64, SavePurpose, PathBuf)>,
    pub over_told: bool,
    /// A new document that is to become a text file, while it is told what that does not keep.
    pub plain: Option<(u64, PathBuf)>,
    /// The RTF of a tab, done while looking at what it loses, for the save that follows.
    pub rtf: Option<(u64, odf::Converted)>,
    /// Tab and picture of it, while it is asked where to save it.
    pub object: Option<(u64, Vec<u8>)>,
    /// Tab, and what has to be done with its versions in the next save.
    pub version: Option<(u64, odf::versions::Change)>,
    /// Nobody is there to be asked: the command line.
    pub unasked: bool,
    /// Nobody has asked for the file being saved.
    pub alone: bool,
    /// Tab and file that could not be saved with its tracked changes, while it is asked.
    pub without_log: Option<(u64, PathBuf)>,
    /// Tab whose next copy is written even if it does not say all that it has.
    pub anyway: Option<u64>,
    /// Tabs whose RTF was written from here: there is nothing in it that is not in them.
    pub own_rtf: Vec<u64>,
    /// The tab that stays while all the others close.
    pub staying: Option<u64>,
    /// Tab in view when saving all of them began.
    back: Option<u64>,
}

impl App {
    /// Our entries in the File menu, after the ones that save.
    pub(in crate::ui) fn file_options(&self, v: &mut Vec<bar::Choice>) {
        let Some(p) = self.tabs.get(self.current).filter(|p| matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_))) else { return };
        let at = v.iter().position(|o| o.order == Some(Action::SaveAs)).map_or(v.len(), |i| i + 1);
        let own = |o| Action::Shared(Cmd::File(o));
        let mut more = vec![op("Guardar una copia…", "", own(Op::SaveCopy)), op("Guardar una copia más ligera…", "", own(Op::Lighter)), op("Versiones…", "", own(Op::Versions))];
        if self.tabs.iter().filter(|p| p.is_modified()).count() > 1 {
            more.push(op("Guardar todo", "", own(Op::SaveAll)));
        }
        if !p.path.as_os_str().is_empty() {
            more.push(if p.is_modified() { op("Volver a la versión guardada…", "", own(Op::Reload)) } else { op("Recargar", if matches!(p.view, View::Slides(_) | View::Word(_) | View::Sheet(_)) { "" } else { "F5" }, own(Op::Reload)) });
        }
        if matches!(&p.view, View::Word(v) if v.slides.is_none()) {
            more.push(op("Exportar a EPUB…", "", own(Op::ExportEpub)));
            more.push(op("Crear una presentación con el esquema", "", own(Op::OutlineToSlides)));
            more.push(self.master_choice());
        }
        if matches!(&p.view, View::Word(v) if v.slides.is_none()) || matches!(p.view, View::Sheet(_)) {
            more.push(op("Exportar página como imagen…", "", own(Op::PageImage)));
        }
        if matches!(&p.view, View::Slides(v) if !v.is_drawing()) {
            more.push(op("Enviar el esquema a RustyWriter", "", own(Op::OutlineToText)));
            more.push(op("Crear un documento con las diapositivas y sus notas", "", own(Op::NotesToText(true))));
            more.push(op("Crear un documento solo con las notas", "", own(Op::NotesToText(false))));
        }
        more.push(op("Enviar por correo…", "", Action::Shared(Cmd::Mail)));
        v.splice(at..at, more);
    }
    pub(in crate::ui) fn close_options(&self) -> Vec<bar::Choice> {
        if self.tabs.len() < 2 {
            return vec![];
        }
        vec![op("Cerrar todo", "", Action::Shared(Cmd::File(Op::CloseAll)))]
    }
    pub(super) fn files_op(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::SaveCopy => {
                self.shared.files.anyway = None;
                return self.save_as_for(SavePurpose::Copy);
            }
            Op::CopyAnyway => {
                let c = self.save_as_for(SavePurpose::Copy);
                self.shared.files.anyway = self.tabs.get(self.current).map(|p| p.id).filter(|_| c.is_some());
                return c;
            }
            Op::Lighter => self.ask_lighter(),
            Op::SaveLighter => return self.save_as_for(SavePurpose::Lighter),
            Op::SaveAll => {
                self.shared.files.back = self.tabs.get(self.current).map(|p| p.id);
                return self.save_all();
            }
            // Done with the answer (`reply`).
            Op::SaveOver => {}
            Op::SavePlain => return self.save_plain(),
            Op::SaveObject => return self.ask_object_file(),
            Op::Versions => self.open_versions(),
            Op::ChangeVersions => return self.save(After::Nothing),
            Op::CloseAll => {
                self.shared.files.staying = None;
                return self.close_all();
            }
            Op::CloseOthers => {
                self.shared.files.staying = self.tabs.get(self.current).map(|p| p.id);
                return self.close_all();
            }
            Op::Folder => return self.document_path().and_then(|p| Some(WindowCommand::OpenExternal(p.parent()?.to_string_lossy().into_owned()))),
            Op::CopyPath => return self.document_path().map(|p| WindowCommand::Copy(p.to_string_lossy().into_owned())),
            Op::Reload => self.ask_reload(),
            Op::Revert => self.revert(),
            Op::Recent => self.open_recent(),
            Op::ExportEpub => return self.request_epub(),
            Op::PageImage => return self.request_page_image(),
            Op::OutlineToSlides => self.outline_to_slides(),
            Op::OutlineToText => self.outline_to_text(),
            Op::NotesToText(pictures) => self.notes_to_text(pictures),
        }
        None
    }
    /// The save dialog for a book; the answer goes through Save As, which writes a copy.
    fn request_epub(&mut self) -> Option<WindowCommand> {
        let p = self.tabs.get(self.current).filter(|p| !p.is_loading && matches!(&p.view, View::Word(v) if v.slides.is_none()))?;
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{base}.epub"), folder, pdf: false, purpose: SavePurpose::Export("epub") })
    }
    /// The file chosen for a copy.
    pub(in crate::ui) fn save_copy_to(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        let p = self.tabs.iter_mut().find(|p| p.id == id)?;
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        if real(&p.path) == real(&path) {
            p.note = Some("Una copia va en otro archivo: para este, usa Guardar".into());
            return None;
        }
        self.shared.files.copying = true;
        let r = self.save_not_export(id, path);
        self.shared.files.copying = false;
        self.shared.files.anyway = None;
        r
    }
    /// Saves the first tab with changes; each save goes on with the next one.
    pub(in crate::ui) fn save_all(&mut self) -> Option<WindowCommand> {
        if let Some(i) = self.tabs.iter().position(|p| p.is_modified() || p.is_open()) {
            self.choose(i);
            if !self.confirm_cell(0, 0) {
                return None;
            }
            if self.tabs.get(i).is_some_and(|p| p.is_modified()) {
                return self.save(After::SaveAll);
            }
            return self.save_all();
        }
        let back = self.shared.files.back.take();
        if let Some(i) = self.tabs.iter().position(|p| Some(p.id) == back) {
            self.choose(i);
        }
        self.notify("Todo guardado");
        None
    }
    /// Where the document in view is, if it has a file.
    fn document_path(&self) -> Option<&Path> {
        self.tabs.get(self.current).map(|p| p.path.as_path()).filter(|p| !p.as_os_str().is_empty())
    }
    /// The menu of a tab, which is the one in view.
    pub(in crate::ui) fn tab_options(&self) -> Vec<bar::Choice> {
        let own = |o| Action::Shared(Cmd::File(o));
        let (file, several) = (self.document_path().is_some(), self.tabs.len() > 1);
        vec![
            op("Guardar", "Ctrl+S", Action::Save),
            op("Guardar como…", "Ctrl+Mayús+S", Action::SaveAs),
            rule(),
            op("Abrir la carpeta que lo contiene", "", own(Op::Folder)).only_if(file),
            op("Copiar la ruta", "", own(Op::CopyPath)).only_if(file),
            self.move_choice("Mover a otra ventana"),
            rule(),
            op("Cerrar", "Ctrl+W", Action::Close(self.current)),
            op("Cerrar las demás", "", own(Op::CloseOthers)).only_if(several),
            op("Cerrar todo", "", own(Op::CloseAll)).only_if(several),
        ]
    }
    /// Closes every tab, or all but one (`State::staying`), asking about those with changes.
    pub(in crate::ui) fn close_all(&mut self) -> Option<WindowCommand> {
        self.keep_recorded();
        let stays = self.shared.files.staying;
        let goes = move |p: &Tab| Some(p.id) != stays;
        while let Some(i) = self.tabs.iter().position(|p| goes(p) && p.is_open()) {
            self.choose(i);
            if !self.confirm_cell(0, 0) {
                return None;
            }
        }
        if self.ask_printing(None, After::CloseAll) {
            return None;
        }
        if let Some(i) = self.tabs.iter().position(|p| goes(p) && p.is_modified()) {
            self.choose(i);
            self.ask_save(Action::DontSave(After::CloseAll), Action::SaveThen(After::CloseAll));
            return None;
        }
        while let Some(i) = self.tabs.iter().rposition(goes) {
            self.close(i);
        }
        None
    }
    fn ask_reload(&mut self) {
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| !p.is_loading && !p.path.as_os_str().is_empty()) else { return };
        if !p.is_modified() && !p.is_open() {
            return self.reload();
        }
        if !p.path.is_file() {
            p.note = Some("El archivo ya no está en su sitio".into());
            return;
        }
        let text = trf!("¿Volver a la versión guardada de «{}»?", p.title);
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text,
            detail: "Se pierden los cambios que no has guardado.".into(),
            // The first one is what Enter does.
            buttons: vec![("Cancelar", Action::Cancelled), ("Volver a la versión guardada", Action::Shared(Cmd::File(Op::Revert)))],
        });
    }
    fn revert(&mut self) {
        let Some(p) = self.tabs.get(self.current).filter(|p| !p.is_loading) else { return };
        let id = p.id;
        self.internal = None;
        self.reread();
        // The copy kept in case of a crash stays until the document is saved or closed.
        if let Some(new) = self.tabs.get(self.current).map(|p| p.id).filter(|n| *n != id) {
            self.inherit_copy(id, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn file(o: Op) -> Action {
        Action::Shared(Cmd::File(o))
    }
    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    #[test]
    fn a_copy_leaves_the_tab_alone() {
        let d = testdir::TempDir::new("copy");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "uno");
        let id = b.app.tabs[0].id;
        b.app.save_to(id, d.join("a.docx"));
        write(&mut b, "dos");
        let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.make(file(Op::SaveCopy)) else { panic!() };
        let before = std::fs::read(d.join("a.docx")).unwrap();
        b.app.handle_event(purpose.answer(id, Some(d.join("b.docx"))));
        let p = &b.app.tabs[0];
        assert!(p.is_modified() && p.path.ends_with("a.docx") && p.title == "a.docx", "{:?}", p.note);
        assert_eq!(std::fs::read(d.join("a.docx")).unwrap(), before);
        // The copy has the changes.
        let e = document::edit::Editor::new(std::fs::read(d.join("b.docx")).unwrap()).unwrap();
        assert_eq!(e.logical(e.start().p), "unodos");
        // Over itself, no.
        b.app.handle_event(SavePurpose::Copy.answer(id, Some(d.join("a.docx"))));
        assert_eq!(std::fs::read(d.join("a.docx")).unwrap(), before);
        // And the next one that is saved is really saved.
        assert_eq!(b.key(Key::Char('s'), true), None);
        assert!(!b.app.tabs[0].is_modified());
    }
    #[test]
    fn saves_and_closes_all() {
        let d = testdir::TempDir::new("all");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        for n in ["a.docx", "b.docx"] {
            b.app.make(Action::NewDocument);
            let id = b.app.tabs.last().unwrap().id;
            b.app.save_to(id, d.join(n));
            write(&mut b, "x");
        }
        b.app.make(Action::NewDocument);
        write(&mut b, "nuevo");
        let id = b.app.tabs[2].id;
        // The new one has to be given a name, and then it goes on.
        let Some(WindowCommand::SaveAs { purpose, id: asked, .. }) = b.app.make(file(Op::SaveAll)) else { panic!() };
        assert_eq!(asked, id);
        assert!(!b.app.tabs[0].is_modified() && !b.app.tabs[1].is_modified());
        b.app.handle_event(purpose.answer(id, Some(d.join("c.docx"))));
        assert!(b.app.tabs.iter().all(|p| !p.is_modified()));
        write(&mut b, "y");
        b.app.make(file(Op::CloseAll));
        assert!(b.app.tabs.len() == 3 && b.app.prompt.is_some());
        b.key(Key::Esc, false);
        assert_eq!(b.app.tabs.len(), 3, "cancelled");
        b.app.make(file(Op::CloseAll));
        b.paint();
        b.action(Action::DontSave(After::CloseAll));
        assert!(b.app.tabs.is_empty());
    }
    #[test]
    fn back_to_what_was_saved() {
        let d = testdir::TempDir::new("revert");
        std::fs::create_dir_all(&d).unwrap();
        for (new, ext) in [(Action::New, "xlsx"), (Action::NewDocument, "docx"), (Action::Impress(crate::ui::impress::Op::NewPresentation), "pptx")] {
            let mut b = Bench::new();
            b.app.make(new);
            let id = b.app.tabs[0].id;
            b.app.save_to(id, d.join(format!("a.{ext}")));
            assert!(!b.app.tabs[0].is_modified(), "{ext}");
            if ext == "pptx" {
                b.key(Key::Char('m'), true);
            } else {
                write(&mut b, "7");
                b.key(Key::Enter, false);
            }
            assert!(b.app.tabs[0].is_modified(), "{ext}");
            b.app.make(file(Op::Reload));
            assert!(b.app.prompt.is_some());
            b.key(Key::Esc, false);
            assert!(b.app.tabs[0].is_modified() && !b.app.is_loading());
            // Enter does not discard anything.
            b.app.make(file(Op::Reload));
            b.key(Key::Enter, false);
            assert!(b.app.prompt.is_none() && b.app.tabs[0].is_modified() && !b.app.is_loading());
            // If the file cannot be read, what was written is still there.
            let path = d.join(format!("a.{ext}"));
            let good = std::fs::read(&path).unwrap();
            std::fs::write(&path, &good[..good.len() / 2]).unwrap();
            b.app.make(file(Op::Reload));
            b.paint();
            b.action(file(Op::Revert));
            b.wait();
            let p = &b.app.tabs[0];
            assert!(p.is_modified() && p.note.is_some() && !matches!(p.view, View::Error(_) | View::Foreign(_)), "{ext}");
            std::fs::write(&path, good).unwrap();
            b.app.make(file(Op::Reload));
            b.paint();
            b.action(file(Op::Revert));
            b.wait();
            assert!(!b.app.tabs[0].is_modified(), "{ext}");
        }
    }
}

//! Create, save and close without losing anything along the way.
use super::*;
use ::spreadsheet::edit::Editor;

/// What is left to do once saving finishes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum After {
    Nothing,
    Close,
    /// Quit, once every window has been asked.
    Quit,
    /// Close this window.
    Window,
    /// Go on with the other tabs that have changes: save them, or close them.
    SaveAll,
    CloseAll,
}
/// Answer to a file chosen to save to that another program has open.
pub(super) const OVER: Action = Action::Shared(super::shared::Cmd::File(super::shared::files::Op::SaveOver));

pub(super) struct Prompt {
    /// Tab the question is about.
    pub de: Option<u64>,
    pub text: String,
    pub detail: String,
    pub buttons: Vec<(&'static str, Action)>,
}

/// What keeps a document from being saved, when it is something that it has and not the disk.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Refused {
    /// The file would not say the same, in any format that is made from it.
    What,
    /// Another format takes it.
    Format,
}
/// What could not be saved may not be copied either: that does not close the program.
fn guarded<T>(make: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).unwrap_or_else(|_| Err("hay algo en el documento que no se puede guardar".into()))
}
fn refused(e: &str) -> Option<Refused> {
    let begins = |v: &[&str]| v.iter().any(|t| e.starts_with(t));
    if begins(&["La conversión a ODT perdería texto", "El ODT escrito no se puede releer"]) {
        Some(Refused::Format)
    } else if begins(&["La comprobación ha fallado en ", "al comprobar el archivo no salía lo mismo", "hay algo en el documento ", "hay algo en la presentación "]) {
        Some(Refused::What)
    } else {
        None
    }
}

/// Suggested name and folder for the save dialog.
pub(super) fn suggestion(p: &Tab) -> (String, Option<PathBuf>) {
    suggested(p, opendocument(p))
}
/// Whether one like this that is new is saved in the formats of OpenDocument.
fn opendocument(p: &Tab) -> bool {
    use crate::settings::NewOf;
    crate::settings::opendocument(match p.view {
        View::Sheet(_) => NewOf::Sheets,
        View::Slides(_) => NewOf::Slides,
        _ => NewOf::Text,
    })
}
pub(super) fn suggested(p: &Tab, opendocument: bool) -> (String, Option<PathBuf>) {
    let dir = p.path.parent().filter(|d| d.is_absolute() && !crate::embedded::is_child(&p.path)).map(Path::to_path_buf);
    let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
    let ext = p.path.extension().map(|_| crate::formats::extension(&p.path));
    // One that was not in any file.
    let opendocument = opendocument && ext.is_none();
    let ext = match (&p.view, ext.as_deref()) {
        (View::Sheet(_), Some(e @ ("xlsm" | "xltx" | "xltm" | "csv" | "tsv" | "tab"))) | (View::Word(_), Some(e @ ("docm" | "dotx" | "dotm"))) => e.to_string(),
        (View::Word(_), Some(e)) if crate::formats::plain(&p.path).is_some() => e.to_string(),
        (View::Word(_), Some(e @ ("odt" | "ott"))) => e.into(),
        (View::Word(_), _) if opendocument => "odt".into(),
        (View::Sheet(_), Some(e @ ("ods" | "ots"))) => e.into(),
        (View::Sheet(_), _) if opendocument => "ods".into(),
        (View::Word(_), _) => "docx".into(),
        (View::Slides(v), e) if v.is_drawing() => e.filter(|e| *e == "otg").unwrap_or("odg").into(),
        (View::Slides(_), Some(e @ ("pptm" | "potx" | "potm" | "ppsx" | "ppsm"))) => e.to_string(),
        (View::Slides(_), Some(e @ ("odp" | "otp"))) => e.into(),
        (View::Slides(_), _) if opendocument => "odp".into(),
        (View::Slides(_), _) => "pptx".into(),
        _ => "xlsx".into(),
    };
    (format!("{base}.{ext}"), dir)
}

/// What becomes of the file that there was, when it is written over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Keep {
    No,
    /// Beside it, called the same and `.bak`.
    Always,
    /// Only the first: what is saved on its own every few minutes would leave the copy with nothing to go back to.
    Once,
}
impl Keep {
    pub(super) fn now(can: bool, alone: bool) -> Keep {
        match (can && crate::settings::backup(), alone) {
            (false, _) => Keep::No,
            (_, true) => Keep::Once,
            _ => Keep::Always,
        }
    }
}
/// Writes the file whole, or leaves the one there was.
pub(super) fn write_over(path: &Path, b: &[u8], keep: Keep) -> Result<(), String> {
    if keep != Keep::No {
        keep_previous(path, keep == Keep::Once).map_err(|e| trf!("no se ha podido hacer la copia de seguridad: {}", e))?;
    }
    ooxml::save_atomic(path, b).map_err(|e| e.to_string())
}
fn keep_previous(path: &Path, once: bool) -> std::io::Result<()> {
    // Beside the file itself, not beside a link to it.
    let Ok(path) = path.canonicalize() else { return Ok(()) };
    let beside = |end: String| path.with_file_name(ooxml::fits(&path.file_name().unwrap_or_default().to_string_lossy(), &end));
    let copy = beside(".bak".into());
    if !path.is_file() || once && copy.symlink_metadata().is_ok() {
        return Ok(());
    }
    // The file is replaced and not changed: another name for it is a copy that takes no time.
    let new = beside(format!(".{}.bak~", ooxml::own_number()));
    let _ = std::fs::remove_file(&new);
    let r = std::fs::hard_link(&path, &new).or_else(|_| std::fs::copy(&path, &new).map(|_| ())).and_then(|_| std::fs::rename(&new, &copy));
    // It is still there if it could not be put, or if both were already the same one.
    let _ = std::fs::remove_file(&new);
    r
}

/// What is lost, each thing in its line. In the bar they go after others, without a capital.
fn sentences<T: AsRef<str>>(lost: &[T]) -> String {
    lost.iter().map(|t| crate::lang::sentence(t.as_ref())).collect::<Vec<_>>().join("\n")
}

impl App {
    pub fn new_workbook(&mut self) {
        let n = (1..).find(|n| !self.tabs.iter().any(|p| p.title == trf!("Libro {}", n))).unwrap_or(1);
        self.begin(crate::templates::Kind::Calc, trf!("Libro {}", n), App::blank_workbook);
    }
    fn blank_workbook(&mut self, title: String) {
        let mut q = crate::templates::blank_workbook(&crate::settings::current());
        let l = Workbook::from_package(&mut q, &mut |_| {});
        let (Ok(l), Ok(e)) = (l, Editor::from_package(q)) else { return };
        self.add_tab(title, View::Sheet(Box::new(SheetView::fresh(l))));
        if let Some(p) = self.tabs.last_mut() {
            p.editor = Some(e);
        }
    }
    pub(super) fn add_tab(&mut self, title: String, view: View) {
        let id = self.program.number();
        self.tabs.push(Tab {
            id,
            title,
            path: PathBuf::new(),
            view,
            warnings: vec![],
            is_loading: false,
            conversion: None,
            note: None,
            closed: Arc::new(AtomicBool::new(false)),
            stamp: None,
            reloading: false,
            previous: None,
            unreadable: None,
            trouble: None,
            editor: None,
            cell: None,
            pdf: false,
            filming: None,
            printing: false,
            filling: Default::default(),
            props: None,
            password: None,
            modify: Default::default(),
            told: Told::default(),
            csv: None,
            guess: None,
            part_of: None,
            saving: None,
        });
        self.choose(self.tabs.len() - 1);
    }
    /// Note in the bar of the current tab.
    pub(super) fn notify(&mut self, s: impl Into<String>) {
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = Some(s.into());
        }
    }

    /// The button that has the keyboard, once it has moved in this question.
    pub(super) fn prompt_button(&self) -> Option<usize> {
        let p = self.prompt.as_ref()?;
        self.prompt_at.as_ref().filter(|(t, i)| *t == p.text && *i < p.buttons.len()).map(|x| x.1)
    }

    /// Does what was answered, on the tab the question was about, even if another one is showing now.
    pub(super) fn reply(&mut self, a: Action) -> Option<WindowCommand> {
        let p = self.prompt.take()?;
        self.prompt_at = None;
        let over = self.shared.files.over.take().filter(|_| p.buttons.iter().any(|b| b.1 == OVER));
        if a == Action::Cancelled {
            self.lost_dismissed(&p);
            if let Some(id) = p.de {
                self.password_failure_dismissed(id);
            }
            // As if no file had been chosen.
            if let Some((id, purpose, _)) = over {
                return self.handle_event(purpose.answer(id, None));
            }
        } else if let Some((id, purpose, path)) = over {
            self.shared.files.over_told = true;
            let r = self.handle_event(purpose.answer(id, Some(path)));
            self.shared.files.over_told = false;
            return r;
        }
        if let Some(id) = p.de.filter(|_| a != Action::Cancelled) {
            let i = self.tabs.iter().position(|p| p.id == id)?;
            if i != self.current {
                self.choose(i);
            }
        }
        self.make(a)
    }
    pub(super) fn save(&mut self, following: After) -> Option<WindowCommand> {
        self.number_left(true);
        self.finish_saving();
        if !self.confirm_cell(0, 0) {
            return None;
        }
        self.following = following;
        let p = self.tabs.get(self.current)?;
        if p.path.as_os_str().is_empty() {
            return self.save_as();
        }
        // Part of a file that is cut: what it has stays there.
        if p.is_cut() {
            return self.save_as();
        }
        // A legacy .doc or .xls is not overwritten: offer the modern format.
        if self.ask_pdf() {
            return None;
        }
        let p = self.tabs.get(self.current)?;
        if crate::formats::read_only(&p.path) {
            return self.save_as();
        }
        if !p.is_modified() && !self.damaged() && self.shared.files.version.is_none() {
            self.notify("No hay cambios que guardar");
            return self.after();
        }
        let path = self.tabs.get(self.current)?.path.clone();
        // The object of a document that has been closed: it can only go elsewhere.
        if crate::embedded::is_child(&path) && !self.object_has_home(&path) {
            self.notify("El documento que lo contiene ya no está abierto: guárdalo como otro archivo");
            return self.save_as();
        }
        if self.changed_outside(Action::Overwrite, Action::SaveAs) || self.ask_open_elsewhere(&path) {
            return None;
        }
        if self.ask_csv() || self.asks_plain(&path) || self.save_behind(false, self.tabs[self.current].stamp) {
            return None;
        }
        self.write_to(path)
    }
    /// Whether a new document that is saved to `path`, a text, a page or a CSV, becomes that file, as in any other
    /// format. One that already has its file only leaves a copy there.
    fn becomes(&self, path: &Path) -> bool {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        self.tabs.get(self.current).filter(|p| p.path.as_os_str().is_empty() && p.password.is_none() && !self.shared.files.copying).is_some_and(|p| match &p.view {
            View::Word(v) => v.slides.is_none() && matches!(ext.as_str(), "txt" | "md" | "html" | "htm" | "rtf"),
            // Only the sheet that is seen goes in it: with more, it is not the workbook.
            View::Sheet(v) => v.workbook.sheets.len() == 1 && matches!(ext.as_str(), "csv" | "tsv" | "tab"),
            _ => false,
        })
    }
    /// Whether the current tab is, once saved to `path`, a file of the formats that do not keep everything.
    fn stays_plain(&self, path: &Path) -> bool {
        let Some(p) = self.tabs.get(self.current).filter(|_| !self.shared.files.copying) else { return false };
        let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (own, to) = (ext(&p.path), ext(path));
        self.becomes(path)
            || match &p.view {
                View::Word(_) => to == "rtf" && crate::formats::own_rtf(&p.path) || document::plain::Format::from_extension(&to).is_some_and(|f| crate::formats::plain(&p.path) == Some(f)),
                View::Sheet(_) => to == "csv" && own == "csv" || [&to, &own].iter().all(|e| matches!(e.as_str(), "tsv" | "tab")),
                _ => false,
            }
    }
    /// What the current document would lose in `path`. An RTF is left done for `write_to`.
    pub(super) fn losses(&mut self, path: &Path) -> Vec<String> {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let Some(p) = self.tabs.get_mut(self.current) else { return vec![] };
        let (own, title) = (p.path.clone(), p.title.clone());
        // What was in it and is not seen: until it is written from here.
        let unread = ext == "rtf" && crate::formats::own_rtf(&p.path) && !self.shared.files.own_rtf.contains(&p.id);
        // The RTF that is left done says its own name.
        let named = super::saved_name::lend(p, path);
        let lost = match (&mut p.view, &p.editor) {
            (View::Sheet(v), Some(e)) => e.csv_losses(&v.workbook).into_iter().map(String::from).collect(),
            (View::Word(v), _) => match document::plain::Format::from_extension(&ext) {
                // As it is going to be written: a page that is not one yet, by the export.
                Some(document::plain::Format::Html) if crate::formats::plain(&own) != Some(document::plain::Format::Html) => v.export("html", &title).and_then(Result::ok).map(|x| x.1).unwrap_or_default(),
                Some(f) => v.document().map(|d| crate::formats::plain_losses(d, f, &own)).unwrap_or_default(),
                None => {
                    // If it cannot be done, writing it says why.
                    let c = v.bytes().and_then(|b| in_rtf(b, &p.props)).ok();
                    let mut lost = if unread { crate::formats::rtf_losses(&p.path, p.stamp) } else { vec![] };
                    lost.extend(c.iter().flat_map(|c| &c.warnings).cloned());
                    self.shared.files.rtf = c.map(|c| (p.id, c));
                    lost
                }
            },
            _ => vec![],
        };
        super::saved_name::give_back(p, named);
        lost
    }
    /// Before the document is saved in a file that does not keep all of it: says what, once for each thing.
    /// `true`: asked, nothing to do yet.
    fn asks_plain(&mut self, path: &Path) -> bool {
        if self.shared.files.unasked || !self.stays_plain(path) || !self.load_editing() {
            return false;
        }
        let lost = self.losses(path);
        let Some(p) = self.tabs.get(self.current).filter(|p| lost.iter().any(|t| !p.told.has(path, t))) else { return false };
        // Somebody may go on writing before answering.
        self.shared.files.rtf = None;
        self.shared.files.plain = Some((p.id, path.to_path_buf()));
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text: trf!("«{}» no guardará todo lo que tiene el documento", path.file_name().unwrap_or_default().to_string_lossy()),
            detail: sentences(&lost),
            buttons: vec![("Guardar como…", Action::SaveAs), ("Guardar de todos modos", Action::Shared(super::shared::Cmd::File(super::shared::files::Op::SavePlain))), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    pub(super) fn save_plain(&mut self) -> Option<WindowCommand> {
        let (id, path) = self.shared.files.plain.take()?;
        self.tabs.get(self.current).filter(|p| p.id == id)?;
        let lost = self.losses(&path);
        self.tabs.get_mut(self.current)?.told.add(&path, lost);
        self.write_to(path)
    }
    /// What the CSV of the current tab would lose, if it is saved as one.
    fn csv_losses(&self) -> Vec<&'static str> {
        let Some(p) = self.tabs.get(self.current).filter(|p| class_when_opened(&p.path) == Class::Csv) else { return vec![] };
        match (&p.view, &p.editor) {
            (View::Sheet(v), Some(e)) => e.csv_losses(&v.workbook),
            _ => vec![],
        }
    }
    /// Before saving a CSV that does not keep everything the sheet has: says so, once, and offers
    /// a workbook. `true`: asked, nothing to do yet.
    fn ask_csv(&mut self) -> bool {
        let lost = self.csv_losses();
        let Some(p) = self.tabs.get(self.current).filter(|p| lost.iter().any(|x| !p.told.has(&p.path, x))) else { return false };
        let mut detail = sentences(&lost);
        // Of several sheets, which one: it may not be the one in view.
        if let (View::Sheet(v), Some(e)) = (&p.view, &p.editor) {
            if let Some(h) = v.workbook.sheets.get(e.csv_sheet()).filter(|_| v.workbook.sheets.len() > 1) {
                detail = format!("{}\n{detail}", trf!("La hoja que se guarda es «{}».", h.name));
            }
        }
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text: "Un CSV no guarda todo lo que tiene esta hoja".into(),
            detail,
            buttons: vec![("Guardar como Excel…", Action::SaveSheetAs("xlsx")), ("Guardar como ODS…", Action::SaveSheetAs("ods")), ("Guardar como CSV", Action::KeepCsv), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    pub(super) fn keep_csv(&mut self) -> Option<WindowCommand> {
        let lost = self.csv_losses();
        let p = self.tabs.get_mut(self.current)?;
        let path = p.path.clone();
        p.told.add(&path, lost.into_iter().map(String::from));
        self.write_to(path)
    }
    /// Asks where to save the sheet as a workbook, or a PDF as another PDF or a drawing, and goes on with what was being done.
    pub(super) fn save_sheet_as(&mut self, ext: &str) -> Option<WindowCommand> {
        let following = self.following;
        if ext == "pdf" {
            return self.pdf_again(following);
        }
        let mut r = self.save_as();
        self.following = following;
        if let Some(WindowCommand::SaveAs { name, .. }) = &mut r {
            *name = Path::new(&*name).with_extension(ext).to_string_lossy().into_owned();
        }
        r
    }
    /// A document that other programs may not open, written so by an earlier version: saving it mends it.
    fn damaged(&mut self) -> bool {
        let excel = |p: &Path| p.extension().is_some_and(|e| ["xlsx", "xlsm", "xltx", "xltm", "ods", "ots", "fods"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if self.tabs.get(self.current).is_some_and(|p| matches!(p.view, View::Sheet(_)) && !p.is_loading && !p.modify.locked && excel(&p.path) && p.warnings.iter().any(|a| a == ::spreadsheet::DAMAGED)) {
            return true;
        }
        let slides = |p: &Path| p.extension().is_some_and(|e| ["pptx", "pptm", "ppsx", "ppsm", "potx", "potm"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if self.tabs.get(self.current).is_some_and(|p| matches!(p.view, View::Slides(_)) && !p.is_loading && !p.modify.locked && slides(&p.path) && p.warnings.iter().any(|a| a == ::presentation::edit::mend::DAMAGED)) {
            return self.load_slides().is_ok();
        }
        let docx = |p: &Path| p.extension().is_some_and(|e| ["docx", "docm", "dotx", "dotm"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        // One that asks for a password to be changed is not written over without it.
        if !self.tabs.get(self.current).is_some_and(|p| matches!(p.view, View::Word(_)) && !p.is_loading && !p.modify.locked && docx(&p.path)) || !self.load_editing() {
            return false;
        }
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) { v.mend() } else { false }
    }
    /// Before writing over the file of the current tab: if it is not the one that was read, asks,
    /// and the answers go on with what was being done. `true`: asked, nothing to do yet.
    pub(super) fn changed_outside(&mut self, overwrite: Action, elsewhere: Action) -> bool {
        let Some(p) = self.tabs.get(self.current).filter(|p| stamp(&p.path) != p.stamp) else { return false };
        let (text, detail, again) = if p.path.exists() {
            ("Otro programa ha cambiado el archivo", "Si lo sobrescribes se pierde lo que tenga ahora.", "Sobrescribir")
        } else {
            ("El archivo ya no está en su sitio", "Guardar lo vuelve a crear donde estaba.", "Guardar")
        };
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text: text.into(),
            detail: detail.into(),
            // The first one is what Enter does: never losing what somebody else wrote.
            buttons: if p.path.exists() { vec![("Guardar como…", elsewhere), (again, overwrite), ("Cancelar", Action::Cancelled)] } else { vec![(again, overwrite), ("Guardar como…", elsewhere), ("Cancelar", Action::Cancelled)] },
        });
        true
    }
    /// The file chosen to save to is another one, that LibreOffice has open: says so. `true`: asked, nothing
    /// to do yet.
    pub(super) fn asks_over(&mut self, id: u64, purpose: SavePurpose, path: Option<&Path>) -> bool {
        let Some(path) = path.filter(|_| !self.shared.files.over_told) else { return false };
        if self.asks_replaced(id, purpose, path) {
            return true;
        }
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        // Its own file: once is enough, as on saving.
        if self.tabs.iter().any(|p| p.id == id && self.shared.files.shared_told.contains(&id) && real(&p.path) == real(path)) {
            return false;
        }
        let Some(who) = path.exists().then(|| crate::file_lock::holder(path)).flatten() else { return false };
        self.shared.files.over = Some((id, purpose, path.to_path_buf()));
        self.prompt = Some(Prompt {
            de: Some(id),
            text: who.message(),
            detail: "Si lo guardáis los dos, se pierde lo que haya hecho uno de ellos.".into(),
            buttons: vec![("Cancelar", Action::Cancelled), ("Guardar de todos modos", OVER)],
        });
        true
    }
    /// The name chosen gets an extension, and there is a file with it, which nobody has been asked about: asks. `true`: asked.
    fn asks_replaced(&mut self, id: u64, purpose: SavePurpose, asked: &Path) -> bool {
        use SavePurpose::*;
        if let Some(there) = self.asks_numbered(id, purpose, asked) {
            return there;
        }
        let Some(p) = self.tabs.iter().find(|p| p.id == id) else { return false };
        let path = match purpose {
            Plain if self.wants_pdf && !asked.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) => {
                let mut n = asked.as_os_str().to_os_string();
                n.push(".pdf");
                PathBuf::from(n)
            }
            Plain | SetPassword | RemovePassword | Unrestrict | Again | Copy | Lighter => named(p, asked),
            Film => Self::film_name(p, asked),
            Export(ext) => super::password::exported(asked, ext),
            _ => return false,
        };
        if path == asked || !path.exists() {
            return false;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.shared.files.over = Some((id, purpose, path));
        self.prompt = Some(Prompt {
            de: Some(id),
            text: trf!("Ya hay un archivo «{}»", name),
            detail: "Si lo reemplazas, se pierde lo que tiene.".into(),
            buttons: vec![("Cancelar", Action::Cancelled), ("Reemplazar", OVER)],
        });
        true
    }
    /// A file just read that cannot be written, or that somebody else has open: better known before
    /// working on it than on saving.
    pub(super) fn say_shared(&mut self, i: usize) {
        let Some(p) = self.tabs.get_mut(i).filter(|p| p.note.is_none() && !p.path.as_os_str().is_empty()) else { return };
        if let Some(who) = crate::file_lock::holder(&p.path) {
            p.note = Some(who.message());
        } else if !crate::formats::read_only(&p.path) && std::fs::metadata(&p.path).is_ok_and(|m| m.permissions().readonly()) {
            p.note = Some("Archivo de solo lectura: para guardar cambios usa Guardar como".into());
        }
    }
    /// Before writing a file that another program, or RustyOffice in another computer, has open: says so, once. `true`: asked, nothing to do yet.
    fn ask_open_elsewhere(&mut self, path: &Path) -> bool {
        let Some(id) = self.tabs.get(self.current).map(|p| p.id).filter(|id| !self.shared.files.shared_told.contains(id)) else { return false };
        let Some(who) = crate::file_lock::holder(path) else { return false };
        self.shared.files.shared_told.push(id);
        self.prompt = Some(Prompt {
            de: Some(id),
            text: who.message(),
            detail: "Si lo guardáis los dos, se pierde lo que haya hecho uno de ellos.".into(),
            buttons: vec![("Guardar como…", Action::SaveAs), ("Guardar de todos modos", Action::Overwrite), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    pub(super) fn save_as(&mut self) -> Option<WindowCommand> {
        if !self.confirm_cell(0, 0) {
            return None;
        }
        (self.wants_pdf, self.pdf_saves) = (false, None);
        let p = self.tabs.get(self.current)?;
        if !matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_)) || p.is_loading {
            return None;
        }
        let text = self.proposed_name();
        let p = &self.tabs[self.current];
        let (mut name, folder) = suggestion(p);
        if let (Some(t), Some((_, ext))) = (text, name.rsplit_once('.')) {
            name = format!("{t}.{ext}");
        }
        Some(WindowCommand::SaveAs { id: p.id, name, folder, pdf: false, purpose: SavePurpose::Plain })
    }
    /// Answer from the save dialog.
    pub(super) fn save_to(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        if let Some(o) = self.password_plain_copy(id, &path) {
            return o;
        }
        if let Some(o) = self.signing_copy(id, &path) {
            return o;
        }
        let i = self.tabs.iter().position(|p| p.id == id)?;
        if i != self.current {
            self.choose(i);
        }
        let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if std::mem::take(&mut self.wants_pdf) && !is_pdf {
            let mut n = path.into_os_string();
            n.push(".pdf");
            let path = PathBuf::from(n);
            if path.exists() {
                self.notify(trf!("No se ha exportado: ya existe {}", path.file_name().unwrap_or_default().to_string_lossy()));
                return None;
            }
            return self.export_pdf(path);
        }
        let p = &self.tabs[i];
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "pdf" {
            return self.export_pdf(path);
        }
        if as_image(p, &ext) {
            if matches!(p.view, View::Slides(_)) {
                return self.export_image(path);
            }
            self.export_page_image(path);
            return None;
        }
        let asked = path;
        let path = named(p, &asked);
        // Whoever chose the name has only been asked about the one that was typed.
        if path != asked && path.exists() && !self.shared.files.over_told {
            self.notify(trf!("No se ha guardado: ya existe {}", path.file_name().unwrap_or_default().to_string_lossy()));
            self.following = After::Nothing;
            return None;
        }
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        if self.tabs.iter().enumerate().any(|(j, p)| j != i && real(&p.path) == real(&path)) {
            self.notify("No se ha guardado: ese archivo está abierto en otra pestaña");
            self.following = After::Nothing;
            return None;
        }
        if self.in_another_window(&path) {
            self.notify("No se ha guardado: ese archivo está abierto en otra ventana");
            self.following = After::Nothing;
            return None;
        }
        if self.asks_plain(&path) {
            return None;
        }
        // A format that is not written: what it is saved in is said, or nobody would find it.
        let other = asked.extension().filter(|_| path == asked.with_extension(path.extension().unwrap_or_default()) && path != asked).map(|e| e.to_string_lossy().into_owned());
        let r = self.write_to(path.clone());
        if let (Some(e), Some(p)) = (other, self.tabs.get_mut(i).filter(|p| p.id == id && p.path == path && p.note.as_deref() == Some("Guardado"))) {
            p.note = Some(trf!("Guardado como {}: aquí no se escriben archivos .{}", p.title, e));
        }
        r
    }
    /// Save As for the command line: the open document to `path`, in the format of its extension.
    /// Returns what that format could not take.
    pub fn convert_to(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let Some(p) = self.tabs.first() else { return Err(String::new()) };
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let (custom, valid) = own_formats(p);
        let image = as_image(p, &ext);
        if !image && matches!(&p.view, View::Slides(v) if !v.is_drawing()) && ["mp4", "webm", "gif"].contains(&ext.as_str()) {
            return self.film_to(path, &ext);
        }
        if !image && !valid.contains(&ext.as_str()) && (ext != custom || crate::formats::legacy(path)) {
            let v: Vec<String> = valid.iter().map(|e| format!(".{e}")).collect();
            return Err(trf!("Este documento no se puede guardar como .{}. Formatos: {}", ext, if v.is_empty() { format!(".{custom}") } else { v.join(", ") }));
        }
        let (id, before) = (p.id, stamp(path));
        self.shared.files.unasked = true;
        self.save_to(id, path.to_path_buf());
        self.shared.files.unasked = false;
        let p = &self.tabs[0];
        match stamp(path) {
            after if after.is_some() && (after != before || p.path == path) => Ok(std::mem::take(&mut self.shared.files.lost)),
            _ => Err(p.note.clone().or_else(|| self.prompt.as_ref().map(|q| q.text.clone())).unwrap_or_default()),
        }
    }
    pub(super) fn write_to(&mut self, path: PathBuf) -> Option<WindowCommand> {
        self.finish_saving();
        if self.tabs.get(self.current).and_then(|p| p.part_of.as_ref()).is_some_and(|whole| super::paper::same_file(whole, &path)) {
            self.following = After::Nothing;
            self.notify("No se ha guardado: ese archivo tiene más filas de las que caben en una hoja, y se perderían. Elige otro nombre");
            return None;
        }
        if self.tabs.get(self.current).is_some_and(|p| p.is_cut() && super::paper::same_file(&p.path, &path)) {
            self.following = After::Nothing;
            self.notify("No se ha guardado: el original está cortado y no se cambia, por si se le puede sacar algo más. Elige otro nombre");
            return None;
        }
        match self.tabs.get(self.current) {
            // Under a name that says something else there is what it was, and it stays.
            Some(p) if crate::misnamed::really(&path).is_some() && super::paper::same_file(&p.path, &path) => {
                self.following = After::Nothing;
                self.notify("No se ha guardado: ese nombre es de otra clase de archivo. Elige otro nombre");
                return None;
            }
            _ => crate::misnamed::forget(&path),
        }
        let ready = self.shared.files.rtf.take();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if self.signing_holds(&path) {
            return None;
        }
        let following = std::mem::replace(&mut self.following, After::Nothing);
        if self.lock_refuses(&path) || !self.load_editing() {
            return None;
        }
        let output = self.data.output.clone();
        let copying = self.shared.files.copying;
        let anyway = copying && self.shared.files.anyway.is_some_and(|id| self.tabs.get(self.current).is_some_and(|p| p.id == id));
        let becomes = self.becomes(&path);
        let (key, chosen) = self.take_pending_password();
        let mut lighter = self.shared.files.lighter.take();
        let lightening = lighter.is_some();
        // A copy, the command line and what is saved on its own do not wait for an answer.
        let without = copying || self.shared.files.unasked || self.shared.files.alone;
        let mut left_out = false;
        let version = self.shared.files.version.take().filter(|v| self.tabs.get(self.current).is_some_and(|p| p.id == v.0) && !copying).map(|v| v.1);
        let p = self.tabs.get_mut(self.current)?;
        let mut wanted = p.modify.for_save(chosen);
        let key = crate::encrypted::for_save(key, p.password.as_ref(), &path).map_err(|e| p.note = Some(trf!("No se ha guardado: {}", e))).ok()?;
        // Not of what is only a part of another document, nor in the clear beside one that gets a password.
        let keep = !self.shared.files.unasked && !crate::embedded::is_child(&path) && !(key.is_some() && p.password.is_none());
        let keep = Keep::now(keep, self.shared.files.alone);
        let mut lost = vec![];
        // The links to other workbooks, which start from the folder of the file.
        let mut was_in = None;
        let named = super::saved_name::lend(p, &path);
        let r = (|| -> Result<bool, String> {
            // Already in the format of the file, if there was something to do while it was checked.
            let mut done = None;
            // Nothing else has changed: the file stays as it is, and so does what it keeps of itself.
            if let Some(c) = version.as_ref().filter(|_| p.path == path && !p.is_modified()) {
                let b;
                (b, lost) = super::tools::properties::outgoing(crate::formats::opendocument(&path)?.to_vec());
                let b = odf::versions::change(&b, c)?;
                let b = super::modify::write(b, &mut wanted, &mut lost)?;
                write_over(&path, &crate::encrypted::seal(key.as_ref(), b)?, keep)?;
                return Ok(true);
            }
            let ooxml = match &mut p.view {
                View::Sheet(v) => {
                    let e = p.editor.as_mut().ok_or("no hay nada que guardar")?;
                    let tabs = matches!(ext.as_str(), "tsv" | "tab");
                    let own_tabs = p.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("tsv") || e.eq_ignore_ascii_case("tab"));
                    let own_csv = p.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv"));
                    if tabs && own_tabs || ext == "csv" && own_csv {
                        // A recovered copy: what has not changed is still in the file.
                        if !e.was_csv() {
                            e.set_csv(std::fs::read(&p.path).unwrap_or_default(), own_tabs);
                        }
                        let b = e.csv_bytes(&v.workbook).ok_or("no hay nada que guardar")?;
                        lost = e.csv_losses(&v.workbook).iter().filter(|x| !p.told.has(&path, x)).map(|t| crate::lang::tr(t).to_string()).collect();
                        write_over(&path, &b, keep)?;
                        return Ok(true);
                    }
                    if tabs || ext == "csv" {
                        // A copy: the open workbook stays the one it was.
                        let output = if tabs { ::spreadsheet::csv::Output { sep: b'\t', ..output.clone() } } else { output.clone() };
                        let mut b = vec![];
                        // Read from a file with other options, it goes on as that one was.
                        if !(becomes && e.goes_on_as_csv(tabs) && output == Default::default()) {
                            b = super::import::export(&v.workbook, v.idx, &output);
                            if becomes {
                                e.set_csv(std::mem::take(&mut b), tabs);
                            }
                        }
                        // Who only asked for a copy has the workbook still: it is for the one who asked for a conversion.
                        lost = e.csv_losses(&v.workbook).iter().map(|t| crate::lang::tr(t).to_string()).collect();
                        if becomes {
                            // A copy has what is seen. This is all there will be: a number goes with all its decimals.
                            b = e.csv_bytes(&v.workbook).ok_or("no hay nada que guardar")?;
                            lost = e.csv_losses(&v.workbook).iter().filter(|x| !p.told.has(&path, x)).map(|t| crate::lang::tr(t).to_string()).collect();
                        }
                        write_over(&path, &b, keep)?;
                        return Ok(becomes);
                    }
                    let (own, props) = (&p.path, p.props.as_ref().map(|x| &x.0));
                    let other = lighter.is_none() && crate::formats::target_kind(&path, own).is_some();
                    let books = v.workbook.books.clone();
                    if let Some(d) = std::path::absolute(&path).ok().as_deref().and_then(Path::parent) {
                        e.place_books(&mut v.workbook, d);
                    }
                    was_in = Some(books);
                    v.tell_place();
                    let b;
                    if let Some(e) = anyway.then(|| e.fork()).flatten() {
                        (b, left_out) = guarded(|| e.into_copy(&mut v.workbook.clone()))?;
                    } else {
                        let make = |b: &[u8]| other.then(|| super::tools::properties::for_saving(&path, own, props, b.to_vec()));
                        let r;
                        (b, r, left_out) = if without { e.bytes_or_without(&v.workbook, make)? } else { e.bytes_and(&v.workbook, make).map(|x| (x.0, x.1, false))? };
                        done = r;
                    }
                    b
                }
                View::Word(v) => {
                    // Text or web page: a copy, and the document stays the one it was.
                    if ext == "rtf" {
                        let r = match ready.filter(|r| r.0 == p.id) {
                            Some(r) => r.1,
                            None => in_rtf(v.bytes()?, &p.props)?,
                        };
                        write_over(&path, &r.bytes, keep)?;
                        lost = r.warnings;
                        if crate::formats::with_macros(&p.path).is_some() && !lost.iter().any(|w| w == odf::macros::NOTICE) {
                            lost.push(odf::macros::NOTICE.into());
                        }
                        return Ok(becomes || crate::formats::own_rtf(&p.path));
                    }
                    let own = crate::formats::plain(&p.path);
                    let same = own.is_some() && own == document::plain::Format::from_extension(&ext);
                    if let Some(b) = (!same).then(|| v.export(&ext, &p.title)).flatten() {
                        let (b, left) = b?;
                        write_over(&path, &b, keep)?;
                        lost = left;
                        return Ok(becomes);
                    }
                    // What comes from other formats, or goes to them, is looked at in `for_saving`.
                    if crate::formats::translated(&p.path) || crate::formats::target_kind(&path, &p.path).is_some() {
                        if anyway { guarded(|| v.copy_bytes(false))? } else { v.held_bytes()? }
                    } else if anyway {
                        guarded(|| v.copy_bytes(true))?
                    } else {
                        v.bytes()?
                    }
                }
                View::Slides(v) if anyway => guarded(|| v.copy_bytes())?,
                View::Slides(v) => v.bytes_to_save()?,
                _ => return Err("no hay nada que guardar".into()),
            };
            let styled = match &mut p.view {
                View::Slides(v) => v.editor.as_mut().is_some_and(|e| if e.changed_object_styles() { e.has_object_styles() } else { path != p.path && e.uses_object_styles() }),
                _ => false,
            };
            let ooxml = match lighter.take() {
                Some(l) => l.of(ooxml)?,
                None => ooxml,
            };
            let b;
            (b, lost) = match done {
                Some(r) => r?,
                None => super::tools::properties::for_saving(&path, &p.path, p.props.as_ref().map(|x| &x.0), ooxml)?,
            };
            if left_out {
                lost.push(::spreadsheet::changes::LEFT_OUT.into());
            }
            if matches!(&p.editor, Some(e) if e.cameras_behind()()) {
                lost.push(::spreadsheet::cameras::BEHIND.into());
            }
            if styled && odf::kind(&b).is_none() {
                lost.push(::presentation::edit::STYLES_UNSEEN.into());
            }
            let b = match &version {
                Some(c) if odf::kind(&b).is_some() => odf::versions::change(&b, c)?,
                _ => b,
            };
            let b = super::modify::write(b, &mut wanted, &mut lost)?;
            let b = super::signing::strip(b)?;
            let b = crate::encrypted::seal(key.as_ref(), b)?;
            write_over(&path, &b, keep)?;
            Ok(true)
        })();
        super::saved_name::give_back(p, named);
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // What was asked about has been answered.
        lost.retain(|t| [crate::formats::STILL_THERE, crate::formats::UNSEEN].contains(&t.as_str()) || !p.told.has(&path, t));
        self.shared.files.lost.clone_from(&lost);
        if let (Some(old), View::Sheet(v), Some(e)) = (was_in.filter(|_| copying || r.is_err()), &mut p.view, &mut p.editor) {
            e.restore_books(&mut v.workbook, old);
        }
        self.shared.files.lightened = r.as_ref().ok().filter(|_| lightening).map(|_| lighter.is_none());
        match r {
            Ok(true) if copying => {
                let mut note = trf!("Copia guardada en {}", name);
                if left_out {
                    note = format!("{note}. {}", trf!("Puede faltar algo: {}", crate::lang::message(::spreadsheet::changes::LEFT_OUT)));
                }
                let people = crate::formats::of_people(&lost);
                if !people.is_empty() {
                    note = format!("{note}. {}", trf!("Puede faltar algo: {}", crate::formats::joined(&people)));
                }
                if anyway {
                    note = format!("{note}. {}", crate::lang::tr("Puede no decir lo mismo donde falló la comprobación"));
                }
                p.note = Some(super::impress::redact::warned(p, note));
                p.leave_editing();
                None
            }
            Ok(true) => {
                let said = match &version {
                    Some(odf::versions::Change::Add(_)) => "Versión guardada",
                    Some(odf::versions::Change::Remove(_)) => "Versión borrada",
                    None => "Guardado",
                };
                self.is_written(self.current, &path, said, &lost, key, wanted, None);
                if crate::embedded::is_child(&path) {
                    let r = self.object_saved(&path);
                    self.notify(r.map_or_else(|e| trf!("No se ha guardado: {}", e), |()| crate::lang::tr("Guardado en el documento que lo contiene").into()));
                }
                self.following = following;
                self.after()
            }
            Ok(false) => {
                let what = if matches!(p.view, View::Word(_)) { "del documento" } else { "de esta hoja" };
                let mut note = trf!("Copia {} guardada en {}", crate::lang::tr(what), name);
                if matches!(&p.view, View::Word(v) if ext != "rtf" && v.document().is_some_and(|d| d.has_hidden_sections())) {
                    note = format!("{note}. {}", crate::lang::tr("Lo que hay en las secciones ocultas no va en ella"));
                }
                if let Some(a) = crate::formats::warn_once(&path, &lost) {
                    note = format!("{note}. {}", trf!("Puede faltar algo: {}", a));
                }
                p.note = Some(note);
                p.leave_editing();
                None
            }
            Err(e) => {
                p.leave_editing();
                self.is_not_written(self.current, &path, &e, copying);
                None
            }
        }
    }
    /// The document of a tab is in that file, as it was `at` if something may have changed since.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn is_written(&mut self, i: usize, path: &Path, said: &str, lost: &[String], key: Option<crate::encrypted::Protection>, wanted: Option<(encryption::modify::Modify, Option<encryption::Password>)>, at: Option<super::save_behind::Moment>) {
        // What it was when it was written: whatever somebody else has done since is theirs.
        let now = at.as_ref().map_or_else(|| stamp(path), |m| m.written);
        let p = &mut self.tabs[i];
        crate::recent::record(path);
        p.stamp = now;
        crate::kept::written(path, now);
        crate::encrypted::saved(&p.path, path, key.as_ref());
        p.password = key;
        p.modify.saved(wanted);
        let note = match crate::formats::warn_once(path, lost) {
            Some(a) => trf!("Guardado, aunque puede faltar algo: {}", a),
            None => said.into(),
        };
        p.note = Some(super::impress::redact::warned(p, note));
        if p.path == path {
            crate::file_lock::saved(path);
        } else {
            crate::file_lock::let_go(&p.path);
        }
        p.told.saved(path);
        p.path = path.to_path_buf();
        p.title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let View::Sheet(v) = &mut p.view {
            v.saved_as(crate::formats::measures_columns(path));
        }
        super::impress::names::tell(p);
        App::tell_word(p, &mut self.fonts);
        p.warnings.retain(|a| a != crate::formats::CUT && a != crate::formats::DAMAGED && a != document::edit::DAMAGED && a != ::presentation::edit::mend::DAMAGED);
        match at {
            Some(m) => m.mark_saved(p),
            None => p.mark_saved(),
        }
        let id = p.id;
        self.shared.files.own_rtf.retain(|i| *i != id);
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("rtf")) {
            self.shared.files.own_rtf.push(id);
        }
        self.forget_copy(id);
        self.summary = None;
    }
    /// It could not be written.
    pub(super) fn is_not_written(&mut self, i: usize, path: &Path, e: &str, copying: bool) {
        let refused = refused(e).filter(|_| !copying);
        // Only the program has what was written.
        let copied = refused.is_some() && !self.shared.files.alone && self.copy_at_once(i);
        let p = &mut self.tabs[i];
        p.note = Some(trf!("No se ha guardado: {}", crate::lang::message(e)));
        // Nobody has to find out in the bar that what was written is not in the disk.
        let mut buttons = vec![("Guardar como…", Action::SaveAs), ("Cancelar", Action::Cancelled)];
        if copying {
            buttons = vec![("Cerrar", Action::Cancelled)];
        } else if refused == Some(Refused::What) {
            buttons.insert(0, ("Guardar una copia igualmente…", Action::Shared(super::shared::Cmd::File(super::shared::files::Op::CopyAnyway))));
        } else if refused.is_none() && p.path == path {
            // Looking at it again: somebody may have saved it meanwhile.
            buttons.insert(1, ("Reintentar", Action::Save));
        }
        if e == ::spreadsheet::changes::UNREADABLE && !copying {
            buttons.insert(0, ("Guardar sin el registro", Action::WithoutLog));
            self.shared.files.without_log = Some((p.id, path.to_path_buf()));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut detail = crate::lang::sentence(e);
        if let Some(r) = refused {
            let what = match r {
                Refused::What => "Lo que has escrito sigue abierto. Puedes cambiar o borrar lo de ese sitio y volver a guardar, o guardar una copia, que ahí puede no decir lo mismo.",
                Refused::Format => "Lo que has escrito sigue abierto. En otro formato, como DOCX, se guarda todo.",
            };
            // Each thing in its line.
            detail = format!("{}.\n{}", detail.trim_end_matches('.'), crate::lang::tr(what).replacen(". ", ".\n", 1));
        }
        if copied {
            detail = format!("{detail}\n{}", crate::lang::tr("Queda una copia de recuperación, por si se cierra el programa."));
        }
        self.prompt = Some(Prompt { de: Some(p.id), text: trf!("No se ha guardado «{}»", name), detail, buttons });
        self.password.write_failed = Some(p.id);
    }
    /// Carries on with what was being done before saving.
    pub(super) fn after(&mut self) -> Option<WindowCommand> {
        match std::mem::replace(&mut self.following, After::Nothing) {
            After::Nothing => None,
            After::Close => {
                if !self.ask_printing(Some(self.current), After::Close) {
                    self.close(self.current);
                }
                None
            }
            t @ (After::Quit | After::Window) => self.leave(t),
            After::SaveAll => self.save_all(),
            After::CloseAll => self.close_all(),
        }
    }
    /// Closes the tab, asking first if it has changes.
    pub(super) fn request_close(&mut self, i: usize) {
        if self.show.as_ref().is_some_and(|s| self.tabs.get(i).is_some_and(|p| p.id == s.tab_id())) {
            self.keep_recorded();
        }
        self.leave_in_place();
        self.finish_saving();
        self.dropped = None;
        if !self.ask_typed(Some(i), After::Close) {
            self.close_unprinted(i);
        }
    }
    /// Closes a tab once what was being written in a dialog over it does not matter.
    pub(super) fn close_unprinted(&mut self, i: usize) {
        // A half-typed cell that is not valid stays in view so it can be fixed.
        if self.tabs.get(i).is_some_and(|p| p.is_open()) {
            self.choose(i);
            if !self.confirm_cell(0, 0) {
                return;
            }
        }
        if self.ask_printing(Some(i), After::Close) {
            return;
        }
        if self.tabs.get(i).is_some_and(|p| p.is_modified()) {
            self.choose(i);
            self.ask_save(Action::DontSave(After::Close), Action::SaveThen(After::Close));
        } else {
            self.close(i);
        }
    }
    pub(super) fn ask_save(&mut self, no: Action, on: Action) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let t = p.title.clone();
        self.prompt = Some(Prompt { de: Some(p.id), text: trf!("¿Guardar los cambios de «{}»?", t), detail: "Si no los guardas, se pierden.".into(), buttons: vec![("Guardar", on), ("No guardar", no), ("Cancelar", Action::Cancelled)] });
    }
    /// Anything to ask about before quitting.
    pub fn unsaved(&self) -> bool {
        // The workbook that knows whether it is saved may be in another thread.
        self.has_recorded() || self.any_printing() || self.tabs.iter().any(|p| self.is_apart(p.id)) || self.tabs.iter().any(|p| p.is_open() || p.is_modified() || self.unaccepted(p.id).is_some() || self.written_in_place(p.id).is_some())
    }
    /// Quits if nothing is left unsaved or half printed here; if something is, shows it and asks.
    pub fn quit(&mut self) -> Option<WindowCommand> {
        // The show may have ended with a question about what was drawn on it.
        if self.keep_recorded() && self.prompt.is_some() {
            return None;
        }
        self.leave_in_place();
        self.leave(After::Quit)
    }
    pub(super) fn dont_save(&mut self, t: After) -> Option<WindowCommand> {
        if matches!(t, After::Quit | After::Window) {
            return self.give_up(t);
        }
        self.close(self.current);
        match t {
            After::CloseAll => self.close_all(),
            _ => None,
        }
    }
    pub(super) fn overwrite(&mut self) -> Option<WindowCommand> {
        self.finish_saving();
        let r = self.tabs.get(self.current)?.path.clone();
        if self.ask_csv() || self.asks_plain(&r) || self.save_behind(false, stamp(&r)) {
            return None;
        }
        self.write_to(r)
    }
    /// Its tracked changes could not be read again, and it is to be saved without them, whatever
    /// protects them. Undoing brings them back.
    pub(super) fn save_without_log(&mut self) -> Option<WindowCommand> {
        let (id, path) = self.shared.files.without_log.take()?;
        self.choose(self.tabs.iter().position(|p| p.id == id)?);
        let p = &mut self.tabs[self.current];
        let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return None };
        if let Err(e) = e.drop_changes(&mut v.workbook) {
            self.notify(trf!("No se ha guardado: {}", e));
            return None;
        }
        let own = p.path == path;
        if self.has_failed_password(id) {
            // What was chosen for the file goes on being for it.
            return if own { self.make(Action::Password(super::password::Op::Again)) } else { self.save_again(id, path) };
        }
        if own { self.save(After::Nothing) } else { self.write_to(path) }
    }
    /// Prepares the current tab for editing. If that is not possible, explains why.
    pub(super) fn can_edit(&mut self) -> bool {
        if let Err(e) = self.check_lock() {
            self.notify(e);
            return false;
        }
        self.load_editing()
    }
    /// The same for what only reads it (saving a copy): also if it was opened read-only.
    pub(super) fn load_editing(&mut self) -> bool {
        let apart = self.tabs.get(self.current).is_some_and(|p| self.is_apart(p.id));
        let Some(p) = self.tabs.get_mut(self.current) else { return false };
        if p.is_loading {
            p.note = Some(if apart { "Espera a que termine lo que se está haciendo con esta hoja" } else { "Espera a que termine de leerse para editar" }.into());
            return false;
        }
        match &p.view {
            View::Sheet(v) => {
                if p.editor.is_some() {
                    return true;
                }
                if p.warnings.iter().any(|a| odf::sheets::is_short(a)) || v.workbook.sheets.iter().any(|h| h.truncated) || v.workbook.warnings.iter().any(|a| a.contains("cortado") || a.contains("no se pudieron leer")) {
                    p.note = Some("El archivo no se ha podido leer entero: no se edita para no estropearlo".into());
                    return false;
                }
                // What was read and what is going to be edited must be the same thing.
                let Some(b) = crate::formats::read_unchanged(&p.path, p.stamp) else {
                    self.notify("El archivo ha cambiado: se vuelve a leer");
                    self.reload();
                    return false;
                };
                let csv = class_when_opened(&p.path) == Class::Csv;
                match b.map_err(|e| e.to_string()).and_then(|b| if csv { Ok(Editor::from_csv(b, ::spreadsheet::csv::prefers_tabs(&p.path))) } else { Editor::new(b, false) }.map_err(|e| e.to_string())) {
                    Ok(mut e) => {
                        if let View::Sheet(v) = &mut p.view {
                            // It is edited as any other workbook; saving writes the CSV again.
                            let before = v.names();
                            if let Err(e) = e.to_excel(&mut v.workbook) {
                                p.note = Some(trf!("No se puede editar: {}", e));
                                return false;
                            }
                            if csv {
                                v.after_edit(&before);
                            }
                            e.receive_graph(v.graph.take());
                            e.watch_those_of(&v.workbook, super::calc_audit::MAX_WATCHED);
                        }
                        p.editor = Some(e)
                    }
                    Err(e) => {
                        p.note = Some(trf!("No se puede editar: {}", e));
                        return false;
                    }
                }
                true
            }
            View::Word(_) => match self.load_word() {
                Ok(()) => true,
                Err(e) => {
                    self.notify(e);
                    false
                }
            },
            View::Slides(_) => match self.load_slides() {
                Ok(()) => true,
                Err(e) => {
                    self.notify(e);
                    false
                }
            },
            _ => false,
        }
    }
}
impl Tab {
    /// The current content, ready to be written to a file of the same type.
    pub(super) fn bytes(&mut self) -> Result<Vec<u8>, String> {
        match (&mut self.view, &mut self.editor) {
            // What is made of it is another file: the changes that it cannot have go on here.
            (View::Sheet(_), Some(_)) => self.bytes_or_without(true).map(|x| x.0),
            (View::Word(v), _) => v.bytes(),
            (View::Slides(v), _) => v.bytes(),
            _ => Err("no hay cambios".into()),
        }
    }
    /// A workbook; `true` if its tracked changes could not be read again and it goes `without` them.
    pub(super) fn bytes_or_without(&mut self, without: bool) -> Result<(Vec<u8>, bool), String> {
        let (View::Sheet(v), Some(e)) = (&mut self.view, &mut self.editor) else { return Err("no hay cambios".into()) };
        v.tell_place();
        if without { e.bytes_or_without(&v.workbook, |_| ()).map(|x| (x.0, x.2)) } else { e.bytes(&v.workbook).map(|b| (b, false)) }
    }
    /// What is on screen, with the unsaved changes, for another program.
    pub(super) fn bytes_for_others(&mut self) -> Result<Vec<u8>, String> {
        self.bytes().map(crate::formats::for_others)
    }
    /// A copy of it.
    pub(super) fn temp_copy(&mut self) -> Result<PathBuf, String> {
        let b = self.bytes_for_others()?;
        let d = libreoffice::new_dir().map_err(|e| e.to_string())?;
        // What we have is OOXML: LibreOffice reads it just as well without translating it.
        let r = d.join(crate::formats::to_ooxml(&suggestion(self).0.replace('/', "-")));
        std::fs::write(&r, b).map_err(|e| e.to_string())?;
        Ok(r)
    }
    /// Its file is not whole, and what is seen is what could be read.
    pub(super) fn is_cut(&self) -> bool {
        self.warnings.iter().any(|a| a == crate::formats::CUT || a == crate::formats::DAMAGED)
    }
    /// A cell or the text of a shape is being written: it goes to the workbook when it is left.
    pub(super) fn is_open(&self) -> bool {
        self.cell.is_some() || matches!(&self.view, View::Sheet(v) if v.is_writing())
    }
    pub(super) fn is_modified(&self) -> bool {
        self.props.as_ref().is_some_and(|x| x.1)
            || match &self.view {
            View::Word(v) => v.is_modified(),
            View::Slides(v) => v.is_modified(),
            _ => self.editor.as_ref().is_some_and(|e| e.is_modified()),
        }
    }
    pub(super) fn mark_saved(&mut self) {
        if let Some(x) = &mut self.props {
            x.1 = false;
        }
        match &mut self.view {
            View::Word(v) => v.mark_saved(),
            View::Slides(v) => v.mark_saved(),
            _ => {
                if let Some(e) = &mut self.editor {
                    e.mark_saved()
                }
            }
        }
    }
}
/// A text as RTF, with the properties it was given here.
fn in_rtf(docx: Vec<u8>, props: &Option<Box<(ooxml::properties::Properties, bool)>>) -> odf::ConvResult {
    let docx = match props.as_ref().filter(|p| p.1) {
        Some(p) => ooxml::properties::set_in_ooxml(docx, &p.0)?,
        None => docx,
    };
    let mut warnings = vec![];
    let docx = super::tools::properties::without_people(docx, crate::settings::private(), &mut None, &mut warnings);
    let mut r = crate::rtf::from_docx(&docx)?;
    r.warnings.extend(warnings);
    Ok(r)
}
/// A page of it is exported as a picture with that extension.
fn as_image(p: &Tab, ext: &str) -> bool {
    let has_pages = match &p.view {
        View::Slides(_) | View::Sheet(_) => true,
        View::Word(v) => v.slides.is_none(),
        _ => false,
    };
    has_pages && matches!(ext, "png" | "svg" | "jpg" | "jpeg")
}
/// The name that a document is saved with if that one is asked for: with an extension that says a format it can have.
fn named(p: &Tab, asked: &Path) -> PathBuf {
    let ext = asked.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (custom, valid) = own_formats(p);
    if ext == "pdf" || as_image(p, &ext) {
        return asked.to_path_buf();
    }
    if !ext.is_empty() && !crate::formats::legacy(asked) && (ext == custom || valid.contains(&ext.as_str())) {
        return asked.to_path_buf();
    }
    let legacy = custom == "rtf" || crate::formats::read_only(Path::new(&format!("x.{custom}")));
    let first = || match opendocument(p).then(|| crate::formats::odf_of(valid[0])) {
        Some(Some(e)) if custom.is_empty() => e,
        _ => valid[0],
    };
    let e = if custom.is_empty() || legacy { first().to_string() } else { custom.clone() };
    // The extension of another kind of document, or of one that is not written, goes; anything else is part of the name.
    if crate::component::all_extensions().contains(&ext.as_str()) {
        return asked.with_extension(e);
    }
    let mut n = asked.as_os_str().to_os_string();
    n.push(format!(".{e}"));
    n.into()
}
/// The extension a document has, and those it can be saved with besides.
fn own_formats(p: &Tab) -> (String, &'static [&'static str]) {
    let custom = crate::formats::extension(&p.path);
    let valid = match &p.view {
        View::Slides(v) if v.is_drawing() => crate::formats::DRAWING_EXTS,
        View::Slides(_) => crate::formats::SLIDES_EXTS,
        View::Sheet(_) => crate::formats::SHEET_EXTS,
        _ => crate::formats::TEXT_EXTS,
    };
    (custom, valid)
}

//! Passwords in the interface: asking for one to open a protected file, «Guardar con
//! contraseña…» (Save As, then the password, as LibreOffice does) and «Quitar la contraseña».
//! What is typed goes from the masked field to the tab (`Tab::password`) and the key ring
//! of `crate::encrypted`, and the field is wiped.
use super::file::Prompt as Question;
use super::dialog::{Act, Content, Control, Dialog};
use super::*;
use crate::encrypted::{Protection, NEEDS_TEXT, WRONG_TEXT};
use encryption::modify::{Modify, Verifier};
use encryption::Password;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// Type the password of the file in the current tab.
    Prompt,
    /// Save As, and then ask for the password for the new file.
    SaveAs,
    /// Save the file again without a password.
    Remove,
    /// Save it again without its password to modify or its read-only recommendation.
    Unrestrict,
    /// The same two once told that the file has changed: over it, or in another one.
    RemoveOver,
    RemoveAs,
    UnrestrictOver,
    UnrestrictAs,
    /// Edit a document opened read-only, once its author's recommendation has been read.
    Unlock,
    /// The entry of the menu for that: asks first.
    AskUnlock,
    /// A save that failed, with what was chosen for it: again, over a file that has changed, or in another one.
    Again,
    AgainOver,
    AgainAs,
    /// The answer to «this format has no password»: save the copy in the clear anyway.
    SavePlain,
    /// The same for the PDFs of a mail merge.
    MergePlain,
}

/// What a request to choose a file to save to is for. It travels with the request and comes
/// back with its answer: the dialog does not block the window, so others can be open at the
/// same time, for the same tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SavePurpose {
    /// Save or export, as the name says.
    Plain,
    /// Export with that extension, which a name typed without one gets.
    Export(&'static str),
    /// Save, and ask for the password of the new file.
    SetPassword,
    /// Save without its password: a legacy file, or one that has changed.
    RemovePassword,
    /// Save without its password to modify or its read-only recommendation.
    Unrestrict,
    /// Save what could not be written, with what was chosen for it.
    Again,
    /// Save a copy: the tab goes on with its own file.
    Copy,
    /// The same, with lighter pictures.
    Lighter,
    /// Export to a PDF that is then signed.
    SignedPdf,
    /// Write a picture of the document to its own file.
    Picture,
    /// Write a copy of a PDF with its form filled in.
    FormCopy,
    /// Write what an object has inside.
    Object,
    /// Write the show as a GIF or as pictures.
    Film,
    /// Write a master document and its chapters.
    Master,
}

impl SavePurpose {
    pub fn answer(self, id: u64, file: Option<PathBuf>) -> Event {
        match self {
            SavePurpose::Plain => Event::Save(id, file),
            SavePurpose::Export(_) if file.is_none() => Event::Save(id, None),
            SavePurpose::SignedPdf => Event::Signatures(id, super::signing::Message::Target(file)),
            SavePurpose::FormCopy => Event::PdfForm(id, super::impress::pdf_form::Message::Target(file)),
            p => Event::SaveFor(id, p, file),
        }
    }
}

/// The file of an export: «photos» is not the document with another name, but `photos.png`.
pub(super) fn exported(asked: &Path, ext: &str) -> PathBuf {
    let typed = asked.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if typed == "epub" || crate::component::open_extensions().contains(&typed.as_str()) {
        return asked.to_path_buf();
    }
    let mut n = asked.as_os_str().to_os_string();
    n.push(format!(".{ext}"));
    n.into()
}

#[derive(Default, Clone)]
pub(super) struct Pending {
    open: Option<Password>,
    modify: Option<super::modify::Chosen>,
}
/// What a save that failed was going to do besides writing.
enum Failed {
    With(Pending),
    WithoutPassword,
}

/// What is kept here of a tab that goes to another window.
pub(super) struct Carried {
    pending: Vec<(u64, Pending)>,
    failed: Option<(u64, Failed)>,
    printed: Vec<(PathBuf, PathBuf)>,
}
impl State {
    /// What was confirmed does not go: it is asked again.
    pub(super) fn take(&mut self, id: u64, path: &Path) -> Carried {
        self.confirmed.take_if(|t| *t == id);
        self.merge_confirmed.take_if(|t| *t == id);
        let (pending, rest) = std::mem::take(&mut self.pending).into_iter().partition(|x| x.0 == id);
        self.pending = rest;
        let (printed, rest) = std::mem::take(&mut self.printed).into_iter().partition(|x| x.0 == path);
        self.printed = rest;
        Carried { pending, failed: self.failed.take_if(|f| f.0 == id), printed }
    }
    pub(super) fn put(&mut self, c: Carried) {
        self.pending.extend(c.pending);
        self.failed = c.failed.or(self.failed.take());
        self.printed.extend(c.printed);
    }
}
/// Passwords waiting for a save, and what protected documents leave behind.
#[derive(Default)]
pub(super) struct State {
    /// What was chosen for the next save of a tab: the password to open it, and the one to
    /// modify it.
    pending: Vec<(u64, Pending)>,
    /// What was chosen for a save that failed, while it is asked what to do. Apart from the one above:
    /// no other save of the tab may take it.
    failed: Option<(u64, Failed)>,
    /// The tab whose file has just failed to be written.
    pub write_failed: Option<u64>,
    /// A copy of a protected tab in a format without encryption, waiting for the answer:
    /// tab, path, and whether it was «Exportar a PDF».
    plain: Option<(u64, PathBuf, bool)>,
    /// That copy was confirmed: the next answer for the tab goes on.
    confirmed: Option<u64>,
    /// Mail merge to PDF of a protected document, waiting for the answer, and once confirmed.
    merge: Option<(u64, super::mail_merge::What)>,
    merge_confirmed: Option<u64>,
    /// PDFs of protected documents made for the viewer, in the cache: removed with their tab
    /// (by its file) or when the application ends (`password_exit`, or the next start).
    printed: Vec<(PathBuf, PathBuf)>,
}

impl Drop for State {
    fn drop(&mut self) {
        for (_, f) in self.printed.drain(..) {
            crate::encrypted::remove_protected_copy(&f);
        }
    }
}

pub(super) const FIELD: u8 = 1;
const REPEAT: u8 = 2;
const MODIFY: u8 = 3;
const REPEAT_MODIFY: u8 = 4;
const RECOMMEND: u8 = 5;
/// Room for the typed text, so it is not moved (and left behind) while typing.
const ROOM: usize = 256;

/// Takes what was typed in a password field, leaving zeros behind.
pub(super) fn take(d: &mut Dialog, id: u8) -> Password {
    let mut s = d.fields.get_mut(&id).map(|c| std::mem::take(&mut c.text)).unwrap_or_default();
    let p = Password::take(&mut s);
    if let Some(c) = d.fields.get_mut(&id) {
        c.text.reserve(ROOM);
        c.cur = 0;
        c.anchor = 0;
    }
    p
}

/// Room in the password fields of a dialog just opened.
pub(super) fn reserve(d: &mut Dialog) {
    d.fields.values_mut().for_each(|c| c.text.reserve(ROOM));
}

pub(super) fn wipe(d: &mut Dialog) {
    for c in d.fields.values_mut() {
        encryption::wipe(&mut c.text);
        (c.cur, c.anchor) = (0, 0);
    }
}

/// Asks for the password of a file that has one.
struct AskPassword {
    name: String,
    path: PathBuf,
}
impl Content for AskPassword {
    fn title(&self) -> String {
        trf!("Contraseña de «{}»", self.name)
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Muted(NEEDS_TEXT.into())],
            vec![Control::Label("Contraseña".into()), Control::Key { id: FIELD, width: 300. }],
        ]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Abrir")
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let pw = take(d, FIELD);
        if pw.as_str().is_empty() {
            return Err("Escribe la contraseña".into());
        }
        // For the reader; the tab takes it once the file is read with it.
        crate::encrypted::remember(&self.path, Protection::new(pw, false));
        // Read again with it: a wrong one brings this dialog back with a note.
        let Some(i) = app.tabs.iter().position(|p| p.path == self.path) else { return Ok(()) };
        app.choose(i);
        app.tabs[i].view = View::Loading;
        app.reload();
        Ok(())
    }
    fn cancel(&mut self, _: &mut App, d: &mut Dialog) {
        wipe(d);
    }
}

/// The passwords for the file being saved: to open it and to modify it.
struct SetPassword {
    tab: u64,
    path: PathBuf,
    /// The document has a password already, or one to modify that the user knows: blank
    /// fields leave them as they are.
    has: (bool, bool),
    recommend: bool,
}
impl Content for SetPassword {
    fn title(&self) -> String {
        "Guardar con contraseña".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| vec![Control::Label(s.into())];
        let key = |id| vec![Control::Key { id, width: 260. }];
        let pair = |a, b, i, j| vec![Control::Column(200., vec![rot(a), rot(b)]), Control::Column(260., vec![key(i), key(j)])];
        let mut v = vec![
            pair("Contraseña", "Repetir contraseña", FIELD, REPEAT),
            vec![Control::Muted("Si la olvidas, no hay forma de recuperar el archivo.".into())],
            pair("Contraseña para modificar", "Repetir contraseña", MODIFY, REPEAT_MODIFY),
            vec![Control::Muted("Sin ella se abre en solo lectura. No cifra el archivo.".into())],
            vec![Control::Checkbox { id: RECOMMEND, text: "Recomendar abrirlo en solo lectura".into(), on: self.recommend }],
        ];
        if self.has.0 || self.has.1 {
            v.push(vec![Control::Muted("Lo que dejes en blanco se queda como estaba.".into())]);
        }
        v
    }
    fn button(&self) -> Option<&'static str> {
        Some("Guardar")
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if a == Act::Toggle(RECOMMEND) {
            self.recommend = !self.recommend;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (open, again) = (take(d, FIELD), take(d, REPEAT));
        let (modify, again_modify) = (take(d, MODIFY), take(d, REPEAT_MODIFY));
        for (x, y, at) in [(&open, &again, FIELD), (&modify, &again_modify, MODIFY)] {
            if x.as_str() != y.as_str() {
                d.focus = at;
                return Err("Las contraseñas no coinciden".into());
            }
        }
        let typed = |p: Password| (!p.as_str().is_empty()).then_some(p);
        let (open, modify) = (typed(open), typed(modify));
        if open.is_none() && modify.is_none() && !self.recommend && !self.has.0 && !self.has.1 {
            d.focus = FIELD;
            return Err("Escribe la contraseña".into());
        }
        let Some(p) = app.tabs.iter().find(|p| p.id == self.tab) else { return Ok(()) };
        // A copy of a document opened read-only starts without its restrictions.
        let kept = p.modify.info.verifier.clone().filter(|_| !p.modify.locked);
        let verifier = modify.clone().map(Verifier::Plain).or(kept);
        let chosen = super::modify::Chosen { info: Modify { recommended: self.recommend, verifier }, password: modify };
        app.save_pending(self.tab, self.path.clone(), Pending { open, modify: Some(chosen) });
        Ok(())
    }
    fn cancel(&mut self, _: &mut App, d: &mut Dialog) {
        wipe(d);
    }
}

impl App {
    pub(super) fn password_action(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Prompt => {
                self.password_prompt(false);
                None
            }
            Op::SaveAs => self.save_as_for(SavePurpose::SetPassword),
            Op::Remove => self.remove_password(),
            Op::RemoveOver => self.in_place(Self::save_unprotected),
            Op::RemoveAs => self.save_as_for(SavePurpose::RemovePassword),
            Op::Unrestrict => self.remove_restrictions(),
            Op::UnrestrictOver => self.in_place(Self::save_unrestricted),
            Op::UnrestrictAs => self.save_as_for(SavePurpose::Unrestrict),
            Op::Again => {
                if self.changed_outside(Action::Password(Op::AgainOver), Action::Password(Op::AgainAs)) {
                    return None;
                }
                self.in_place(Self::save_again)
            }
            Op::AgainOver => self.in_place(Self::save_again),
            Op::AgainAs => self.save_as_for(SavePurpose::Again),
            Op::Unlock | Op::AskUnlock => {
                self.unlock(o == Op::Unlock);
                None
            }
            Op::MergePlain => {
                let (id, q) = self.password.merge.take()?;
                self.password.merge_confirmed = Some(id);
                let r = self.make(Action::MailMerge(super::mail_merge::Oc::Generate(q)));
                self.password.merge_confirmed = None;
                r
            }
            Op::SavePlain => {
                let (id, path, pdf) = self.password.plain.take()?;
                self.password.confirmed = Some(id);
                self.wants_pdf = pdf;
                let r = self.save_to(id, path);
                self.password.confirmed = None;
                r
            }
        }
    }
    /// File menu entries.
    pub(super) fn password_menu(&self) -> Vec<bar::Choice> {
        let Some(p) = self.tabs.get(self.current).filter(|p| matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_))) else { return vec![] };
        let mut v = vec![bar::op("Guardar con contraseña…", "", Action::Password(Op::SaveAs))];
        if p.password.is_some() {
            v.push(bar::op("Quitar la contraseña", "", Action::Password(Op::Remove)));
        }
        if p.modify.locked {
            v.push(bar::op("Permitir editar…", "", Action::Password(Op::AskUnlock)));
        } else if p.modify.info.any() && !p.path.as_os_str().is_empty() && !crate::formats::read_only(&p.path) {
            v.push(bar::op("Quitar la protección contra cambios", "", Action::Password(Op::Unrestrict)));
        }
        v
    }
    /// The button of the «protected» view.
    pub(super) fn password_button(&self) -> Option<(&'static str, Action)> {
        match self.view() {
            Some(View::Error(e)) if e == NEEDS_TEXT || e == WRONG_TEXT => Some(("Escribir la contraseña…", Action::Password(Op::Prompt))),
            _ => None,
        }
    }
    /// A tab was read: if a password opened it, the tab is protected from now on, and the
    /// properties of its ODF package wait in it (saving would otherwise decrypt it again).
    pub(super) fn password_read(&mut self, i: usize) {
        let Some(p) = self.tabs.get_mut(i) else { return };
        let Some((k, props)) = crate::encrypted::opened(&p.path) else { return };
        p.password = Some(k);
        // Unless edited and not yet saved, they are those of the file just read.
        if let Some(x) = props.filter(|_| p.props.as_ref().is_none_or(|x| !x.1)) {
            p.props = Some(Box::new((x, false)));
        }
    }
    /// A tab is closed: its password leaves the key ring, and its PDFs for the viewer go.
    pub(super) fn password_closed(&mut self, p: &Tab) {
        self.password.failed.take_if(|f| f.0 == p.id);
        crate::encrypted::forget(&p.path);
        if p.password.is_some() {
            self.password.printed.retain(|(of, f)| {
                if of != &p.path {
                    return true;
                }
                crate::encrypted::remove_protected_copy(f);
                f.exists()
            });
        }
    }
    /// The application ends (it exits without dropping its state): the PDFs made for the
    /// viewer from protected documents go now.
    pub(crate) fn password_exit(&mut self) {
        for (_, f) in self.password.printed.drain(..) {
            crate::encrypted::remove_protected_copy(&f);
        }
    }
    /// A PDF for the viewer was made in the cache: if the document is protected, it is
    /// removed with the tab instead of staying there until the cache is cleaned. `false` if
    /// there is no tab any more: then the PDF goes now, and is not to be opened.
    pub(super) fn password_printed(&mut self, id: u64, f: &Path) -> bool {
        let Some(p) = self.tabs.iter().find(|p| p.id == id) else {
            let _ = std::fs::remove_file(f);
            let _ = f.parent().map(std::fs::remove_dir);
            crate::encrypted::remove_protected_copy(f);
            return false;
        };
        if f.parent().is_some_and(crate::encrypted::is_protected_copy) {
            self.password.printed.push((p.path.clone(), f.to_path_buf()));
        }
        true
    }
    /// A tab could not be read for lack of the right password: it says so and asks for it.
    /// `false` if the failure was something else.
    pub(super) fn password_failed(&mut self, i: usize, e: &str) -> bool {
        let Some((text, wrong)) = crate::encrypted::prompt(e) else { return false };
        let p = &mut self.tabs[i];
        p.view = View::Error(text.into());
        p.note = None;
        if i == self.current && self.dialog.is_none() {
            self.password_prompt(wrong);
        }
        true
    }
    pub(super) fn password_prompt(&mut self, wrong: bool) {
        let Some(p) = self.tabs.get(self.current).filter(|p| !p.is_loading) else { return };
        let d = AskPassword { name: p.title.clone(), path: p.path.clone() };
        self.open_dialog(Box::new(d), vec![(FIELD, String::new())], FIELD);
        if let Some(d) = self.dialog.as_mut() {
            reserve(d);
            if wrong {
                d.note = Some(WRONG_TEXT.into());
            }
        }
    }
    pub(super) fn save_as_for(&mut self, wanted: SavePurpose) -> Option<WindowCommand> {
        let mut r = self.save_as();
        if let Some(WindowCommand::SaveAs { purpose, .. }) = &mut r {
            *purpose = wanted;
        }
        r
    }
    /// The answer to one of the requests of this module.
    pub(super) fn password_answer(&mut self, id: u64, purpose: SavePurpose, file: Option<PathBuf>) -> Option<WindowCommand> {
        if self.asks_over(id, purpose, file.as_deref()) {
            return None;
        }
        let Some(path) = file else {
            self.following = After::Nothing;
            self.password_failure_dismissed(id);
            self.forget_lighter();
            self.let_object_go();
            self.shared.files.object = None;
            return None;
        };
        match purpose {
            SavePurpose::Plain => self.save_to(id, path),
            SavePurpose::Export(ext) => self.save_to(id, exported(&path, ext)),
            SavePurpose::SetPassword => self.ask_new_password(id, &path),
            SavePurpose::RemovePassword => self.save_unprotected(id, path),
            SavePurpose::Unrestrict => self.save_unrestricted(id, path),
            SavePurpose::Again => self.save_again(id, path),
            SavePurpose::Copy => self.save_copy_to(id, path),
            SavePurpose::Lighter => self.save_lighter_to(id, path),
            SavePurpose::SignedPdf => self.signing_event(id, super::signing::Message::Target(Some(path))),
            SavePurpose::FormCopy => self.pdf_form_event(id, super::impress::pdf_form::Message::Target(Some(path))),
            SavePurpose::Object => {
                self.save_object_copy(id, path);
                None
            }
            SavePurpose::Master => {
                self.make_master(id, path);
                None
            }
            SavePurpose::Film => {
                self.export_film(id, &path);
                None
            }
            SavePurpose::Picture => {
                if !self.save_object_file(id, &path) {
                    self.save_picture(id, &path);
                }
                None
            }
        }
    }
    /// `save_to` for a file that is not the answer to an export to PDF still waiting for its own.
    pub(super) fn save_not_export(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        let pdf = std::mem::take(&mut self.wants_pdf);
        let r = self.save_to(id, path);
        self.wants_pdf = pdf;
        r
    }
    /// After «Guardar con contraseña…» and choosing the file, the password.
    pub(super) fn ask_new_password(&mut self, id: u64, path: &Path) -> Option<WindowCommand> {
        let i = self.tabs.iter().position(|p| p.id == id)?;
        self.choose(i);
        if crate::encrypted::is_plain_format(path) {
            self.notify(crate::encrypted::NO_ENCRYPTION);
            return None;
        }
        let p = &self.tabs[i];
        let own = !p.modify.locked;
        let d = SetPassword { tab: id, path: path.to_path_buf(), has: (p.password.is_some(), own && p.modify.info.verifier.is_some()), recommend: own && p.modify.info.recommended };
        self.open_dialog(Box::new(d), [FIELD, REPEAT, MODIFY, REPEAT_MODIFY].map(|i| (i, String::new())).into(), FIELD);
        if let Some(d) = self.dialog.as_mut() {
            reserve(d);
        }
        None
    }
    /// Answer of the Save As dialog for a protected tab: a copy in a format without
    /// encryption (text, web page, CSV, PDF, image) is only made once confirmed.
    pub(super) fn password_plain_copy(&mut self, id: u64, path: &Path) -> Option<Option<WindowCommand>> {
        if self.password.confirmed == Some(id) {
            return None;
        }
        let p = self.tabs.iter().find(|p| p.id == id && p.password.is_some())?;
        if !(self.wants_pdf || crate::encrypted::is_plain_format(path)) {
            return None;
        }
        // A PDF that was given its own password in the export options is not a plain one.
        if self.imp.pending.as_ref().is_some_and(|(tab, t)| *tab == id && t.op.lock.as_ref().is_some_and(|k| k.asks())) {
            return None;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let pdf = std::mem::take(&mut self.wants_pdf);
        self.password.plain = Some((id, path.to_path_buf(), pdf));
        self.prompt = Some(Question {
            de: Some(p.id),
            text: trf!("«{}» se guardará sin contraseña", name),
            detail: if pdf || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) { "Cualquiera podrá leer la copia. Un PDF se protege con su propia contraseña en la pestaña Seguridad, al exportarlo." } else { "Ese formato no se puede cifrar: cualquiera podrá leer la copia." }.into(),
            buttons: vec![("Guardar sin contraseña", Action::Password(Op::SavePlain)), ("Cancelar", Action::Cancelled)],
        });
        Some(None)
    }
    /// «Guardar como plantilla» writes to the template folder in the clear: refused for a
    /// protected document (templates carry no password, and the gallery shows them).
    pub(super) fn password_refuses_template(&mut self) -> bool {
        if self.tabs.get(self.current).is_none_or(|p| p.password.is_none()) {
            return false;
        }
        self.notify(crate::encrypted::NO_TEMPLATE);
        true
    }
    /// Mail merge of a protected document to PDF (one file, or one per record): the PDFs
    /// carry no password, so it is asked first. `true`: asked, nothing to do yet.
    pub(super) fn password_asks_merge(&mut self, id: u64, q: super::mail_merge::What) -> bool {
        if self.password.merge_confirmed == Some(id) || self.tabs.iter().find(|p| p.id == id).is_none_or(|p| p.password.is_none()) {
            return false;
        }
        self.password.merge = Some((id, q));
        let mail = q == super::mail_merge::What::Mail;
        self.prompt = Some(Question {
            de: Some(id),
            text: if mail { "Los borradores de correo quedarán sin contraseña" } else { "Los PDF combinados quedarán sin contraseña" }.into(),
            detail: "Cualquiera podrá leerlos.".into(),
            buttons: vec![(if mail { "Hacer los borradores sin contraseña" } else { "Hacer los PDF sin contraseña" }, Action::Password(Op::MergePlain)), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    /// The document made by a mail merge of a protected one keeps its password: it is saved
    /// encrypted and gets no recovery copy in the clear. It is the last tab.
    pub(super) fn password_inherit(&mut self, from: u64) {
        let Some(k) = self.tabs.iter().find(|p| p.id == from).and_then(|p| p.password.clone()) else { return };
        if let Some(t) = self.tabs.last_mut() {
            t.password = Some(k);
        }
    }
    pub(super) fn has_pending_password(&self, id: u64) -> bool {
        self.password.pending.iter().any(|p| p.0 == id)
    }
    /// What was chosen for this save of the current tab, if anything.
    pub(super) fn take_pending_password(&mut self) -> (Option<Password>, Option<super::modify::Chosen>) {
        let id = self.tabs.get(self.current).map(|p| p.id);
        let k = self.password.pending.iter().position(|p| Some(p.0) == id);
        k.map(|k| self.password.pending.remove(k).1).map_or((None, None), |p| (p.open, p.modify))
    }
    /// Saves a tab with what was chosen for it.
    fn save_pending(&mut self, id: u64, path: PathBuf, what: Pending) {
        self.password.pending.retain(|p| p.0 != id);
        self.password.pending.push((id, what.clone()));
        self.password.write_failed = None;
        let o = self.save_not_export(id, path);
        // If that save did not happen, the password does not wait for another one...
        self.password.pending.retain(|p| p.0 != id);
        // ...but for the answer to why.
        self.keep_if_failed(id, Failed::With(what));
        debug_assert!(matches!(o, None | Some(WindowCommand::Quit | WindowCommand::CloseWindow)));
    }
    /// If the save just made failed and it is being asked what to do, the answers go on with what it was for.
    fn keep_if_failed(&mut self, id: u64, what: Failed) {
        let failed = self.password.write_failed.take() == Some(id);
        let Some(p) = self.prompt.as_mut().filter(|p| failed && p.de == Some(id)) else { return };
        for b in &mut p.buttons {
            match b.1 {
                Action::SaveAs => b.1 = Action::Password(Op::AgainAs),
                Action::Save => b.1 = Action::Password(Op::Again),
                _ => {}
            }
        }
        self.password.failed = Some((id, what));
    }
    /// It was answered that it is not to be saved.
    pub(super) fn password_failure_dismissed(&mut self, id: u64) {
        self.password.failed.take_if(|f| f.0 == id);
    }
    pub(super) fn has_failed_password(&self, id: u64) -> bool {
        self.password.failed.as_ref().is_some_and(|f| f.0 == id)
    }
    pub(super) fn save_again(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        match self.password.failed.take_if(|f| f.0 == id).map(|f| f.1) {
            Some(Failed::With(what)) => {
                self.save_pending(id, path, what);
                None
            }
            Some(Failed::WithoutPassword) => self.save_unprotected(id, path),
            // Nothing is written without what was chosen for it.
            None => {
                self.notify("No se ha guardado: elige otra vez la contraseña");
                None
            }
        }
    }
    /// Saves the file again in place, without its password to modify or its recommendation.
    fn remove_restrictions(&mut self) -> Option<WindowCommand> {
        if !self.can_edit() || self.changed_outside(Action::Password(Op::UnrestrictOver), Action::Password(Op::UnrestrictAs)) {
            return None;
        }
        self.in_place(Self::save_unrestricted)
    }
    fn save_unrestricted(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        self.save_pending(id, path, Pending { open: None, modify: Some(Default::default()) });
        if self.tabs.iter().any(|p| p.id == id && !p.modify.info.any()) {
            self.notify("Guardado sin protección contra cambios");
        }
        None
    }
    /// «Ver con LibreOffice» converts in the background through a file in the cache: a
    /// protected document would leave a copy in the clear there, so it is not done.
    pub(super) fn password_blocks_conversion(&mut self) -> bool {
        let Some(p) = self.tabs.get(self.current) else { return false };
        let locked = matches!(&p.view, View::Error(e) if e == NEEDS_TEXT || e == WRONG_TEXT);
        // The key ring too: the password may be right and the document unreadable.
        if !locked && p.password.is_none() && !crate::encrypted::is_known(&p.path) {
            return false;
        }
        self.notify("Los archivos con contraseña no se pasan a LibreOffice: ábrelo allí directamente");
        true
    }
    /// Saves without the password: in place, or in the file chosen for it.
    fn save_unprotected(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        self.finish_saving();
        if crate::encrypted::is_plain_format(&path) {
            // A copy, asked about like any other: the tab stays protected.
            return self.save_not_export(id, path);
        }
        let p = self.tabs.iter_mut().find(|p| p.id == id)?;
        let own = p.path.clone();
        let Some(was) = p.password.take() else { return self.save_not_export(id, path) };
        // A save without a password takes the file out of the key ring: that tells if there was one.
        crate::encrypted::remember(&own, was.clone());
        self.password.write_failed = None;
        let r = self.save_not_export(id, path);
        if crate::encrypted::is_known(&own) {
            if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) {
                p.password = Some(was);
            }
            self.keep_if_failed(id, Failed::WithoutPassword);
        } else {
            self.notify("Guardado sin contraseña");
        }
        r
    }
    /// Saves the file again in place, without its password.
    fn remove_password(&mut self) -> Option<WindowCommand> {
        // Prepared for editing while the password is still known: it reads the file again.
        if !self.can_edit() {
            return None;
        }
        let p = self.tabs.get(self.current).filter(|p| p.password.is_some())?;
        // A legacy file is not written: a new one without the password, as when saving.
        if crate::formats::read_only(&p.path) {
            return self.save_as_for(SavePurpose::RemovePassword);
        }
        if self.changed_outside(Action::Password(Op::RemoveOver), Action::Password(Op::RemoveAs)) {
            return None;
        }
        self.in_place(Self::save_unprotected)
    }
    fn in_place(&mut self, save: fn(&mut App, u64, PathBuf) -> Option<WindowCommand>) -> Option<WindowCommand> {
        let p = self.tabs.get(self.current)?;
        let (id, path) = (p.id, p.path.clone());
        save(self, id, path)
    }
}

#[cfg(test)]
pub(in crate::ui) mod tests {
    use super::super::tests::Bench;
    use super::*;
    use encryption::{odf as eodf, office};

    const STANDARD_DOCX: &[u8] = include_bytes!("../../../encryption/tests/fixtures/standard_libreoffice.docx");
    const WHOLE_ODT: &[u8] = include_bytes!("../../../encryption/tests/fixtures/whole_package_libreoffice.odt");

    /// A folder reached through a link, as /home on Silverblue or /var on macOS: the key
    /// ring must find files by either name. Removed with `done`.
    fn folder(n: &str) -> PathBuf {
        let base = testdir::shared_file(&format!("password-{n}"));
        let real = base.with_extension("real");
        std::fs::create_dir_all(&real).unwrap();
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(&base);
            std::os::unix::fs::symlink(&real, &base).unwrap();
            base
        }
        #[cfg(not(unix))]
        real
    }
    fn done(d: &Path) {
        let _ = std::fs::remove_dir_all(d.with_extension("real"));
        let _ = std::fs::remove_file(d);
        let _ = std::fs::remove_dir_all(d);
    }
    fn odt(text: &str) -> Vec<u8> {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), text, &[]).unwrap();
        odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes
    }
    fn odt_text(b: &[u8]) -> String {
        let docx = odf::text::to_docx(b).unwrap().bytes;
        let f = document::edit::Editor::new(docx).unwrap();
        f.logical(f.start().p)
    }
    fn type_in(b: &mut Bench, s: &str) {
        // A frame first, as the window always draws one: it lays out the dialog's fields.
        b.paint();
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
    }
    fn enter(b: &mut Bench) {
        b.app.key(Key::Enter, Mods::default(), None);
    }
    fn append(b: &mut Bench, s: &str) {
        let c = b.app.content;
        b.click(c[0] + c[2] / 2., c[1] + 200.);
        b.app.key(Key::End, Mods::default(), None);
        b.app.key(Key::Char('x'), Mods::default(), Some(s));
        b.paint();
    }
    fn open(b: &mut Bench, p: &Path) {
        b.app.open(p.to_path_buf());
        b.wait();
    }

    #[test]
    fn asks_retries_and_saves_encrypted() {
        let d = folder("odt");
        let p = d.join("secreto.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert!(matches!(b.app.view(), Some(View::Error(e)) if e == crate::encrypted::NEEDS_TEXT));
        assert!(b.app.dialog.is_some());
        // A wrong one: read again, and the dialog comes back saying so.
        type_in(&mut b, "mala");
        enter(&mut b);
        b.wait();
        assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.clone()).as_deref(), Some(crate::encrypted::WRONG_TEXT));
        assert!(b.app.tabs[0].password.is_none());
        // The wrong one is not kept anywhere.
        assert!(crate::encrypted::opened(&p).is_none());
        type_in(&mut b, "buena");
        enter(&mut b);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Word(_))), "{:?}", b.app.tabs[0].note);
        assert!(b.app.dialog.is_none());
        assert!(b.app.tabs[0].password.is_some());
        // Its properties were read when it was decrypted: saving does not decrypt it again.
        assert!(b.app.tabs[0].props.as_ref().is_some_and(|x| !x.1));
        // Edited and saved: still encrypted, with the same password and the edit inside.
        append(&mut b, " y adiós");
        b.app.make(Action::Save);
        assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
        let f = std::fs::read(&p).unwrap();
        assert!(eodf::is_encrypted(&f));
        assert_eq!(odt_text(&eodf::decrypt(&f, "buena").unwrap().bytes), "Hola y adiós");
        // The File menu offers to remove it; closing the tab forgets it.
        assert!(b.app.password_menu().iter().any(|o| o.order == Some(Action::Password(Op::Remove))));
        b.app.close(0);
        assert!(crate::encrypted::opened(&p).is_none());
        done(&d);
    }

    #[test]
    fn cancel_leaves_the_tab_protected() {
        let d = folder("cancel");
        let p = d.join("x.docx");
        std::fs::write(&p, STANDARD_DOCX).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(b.app.dialog.is_none());
        b.paint();
        // The view keeps a button to type it later.
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Password(Op::Prompt)));
        b.app.make(Action::Password(Op::Prompt));
        type_in(&mut b, "secret");
        enter(&mut b);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Word(_))), "{:?}", b.app.view().map(|_| ()));
        done(&d);
    }

    #[test]
    fn remove_the_password() {
        let d = folder("remove");
        let p = d.join("informe.docx");
        std::fs::write(&p, STANDARD_DOCX).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "secret");
        enter(&mut b);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Word(_))));
        b.app.make(Action::Libreoffice);
        assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("LibreOffice")), "{:?}", b.app.tabs[0].note);
        b.app.make(Action::Password(Op::Remove));
        let f = std::fs::read(&p).unwrap();
        assert!(f.starts_with(b"PK"), "{:?}", b.app.tabs[0].note);
        assert!(b.app.tabs[0].password.is_none() && crate::encrypted::opened(&p).is_none());
        assert!(b.app.password_menu().iter().all(|o| o.order != Some(Action::Password(Op::Remove))));
        assert!(document::Document::open(&p).is_ok());
        done(&d);
    }

    #[test]
    fn save_as_with_a_password() {
        let d = folder("saveas");
        let p = d.join("carta.odt");
        std::fs::write(&p, odt("Hola")).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        let id = b.app.tabs[0].id;
        // A cancelled Save As does not leave the next one asking.
        assert!(matches!(b.app.make(Action::Password(Op::SaveAs)), Some(WindowCommand::SaveAs { .. })));
        b.app.handle_event(Event::SaveFor(id, SavePurpose::SetPassword, None));
        assert!(matches!(b.app.make(Action::Password(Op::SaveAs)), Some(WindowCommand::SaveAs { .. })));
        let docx = d.join("carta.docx");
        b.app.handle_event(Event::SaveFor(id, SavePurpose::SetPassword, Some(docx.clone())));
        assert!(b.app.dialog.is_some() && !docx.exists());
        type_in(&mut b, "uno");
        b.app.key(Key::Tab, Mods::default(), None);
        type_in(&mut b, "dos");
        enter(&mut b);
        assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.clone()).as_deref(), Some("Las contraseñas no coinciden"));
        assert!(!docx.exists());
        type_in(&mut b, "uno");
        b.app.key(Key::Tab, Mods::default(), None);
        type_in(&mut b, "uno");
        enter(&mut b);
        assert!(b.app.dialog.is_none());
        let f = std::fs::read(&docx).unwrap();
        assert!(office::is_encrypted_package(&f), "{:?}", b.app.tabs[0].note);
        assert!(office::decrypt(&f, "uno").is_ok());
        assert_eq!(b.app.tabs[0].path, docx);
        assert!(b.app.tabs[0].password.is_some());
        // Saved again in place: it stays encrypted.
        append(&mut b, "!");
        b.app.make(Action::Save);
        assert!(office::decrypt(&std::fs::read(&docx).unwrap(), "uno").is_ok(), "{:?}", b.app.tabs[0].note);
        // Saved as yet another file: still encrypted, and the old name is not kept.
        let again = d.join("copia.docx");
        b.app.save_to(id, again.clone());
        assert!(office::decrypt(&std::fs::read(&again).unwrap(), "uno").is_ok(), "{:?}", b.app.tabs[0].note);
        assert!(crate::encrypted::opened(&docx).is_none());
        append(&mut b, "?");
        b.app.make(Action::Save);
        assert!(office::decrypt(&std::fs::read(&again).unwrap(), "uno").is_ok(), "{:?}", b.app.tabs[0].note);
        b.app.close(0);
        done(&d);
    }

    /// The password typed twice, and Save.
    pub(in crate::ui) fn choose_password(b: &mut Bench, s: &str) {
        assert!(b.app.dialog.is_some());
        type_in(b, s);
        b.app.key(Key::Tab, Mods::default(), None);
        type_in(b, s);
        enter(b);
        assert!(b.app.dialog.is_none());
    }
    fn answers(b: &Bench) -> Vec<Action> {
        b.app.prompt.as_ref().map(|p| p.buttons.iter().map(|x| x.1).collect()).unwrap_or_default()
    }
    fn writable(p: &Path, yes: bool) {
        let mut m = std::fs::metadata(p).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        m.set_readonly(!yes);
        std::fs::set_permissions(p, m).unwrap();
    }
    const AGAIN: Action = Action::Password(Op::Again);
    const AGAIN_AS: Action = Action::Password(Op::AgainAs);

    #[test]
    fn a_failed_save_keeps_the_password_that_was_chosen() {
        let d = folder("failed");
        let p = d.join("carta.docx");
        let new = |b: &mut Bench| {
            std::fs::write(&p, document::edit::Editor::blank().bytes().unwrap()).unwrap();
            open(b, &p);
            append(b, "Hola");
            b.app.tabs[0].id
        };
        // To another file, that cannot be made: «Guardar como…» still has it.
        let mut b = Bench::new();
        let id = new(&mut b);
        b.app.handle_event(SavePurpose::SetPassword.answer(id, Some(d.join("no").join("a.docx"))));
        choose_password(&mut b, "uno");
        assert_eq!(answers(&b), [AGAIN_AS, Action::Cancelled], "{:?}", b.app.tabs[0].note);
        let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.reply(AGAIN_AS) else { panic!() };
        // What saves itself meanwhile is not that.
        b.app.write_to(p.clone());
        assert!(std::fs::read(&p).unwrap().starts_with(b"PK"));
        let other = d.join("otra.docx");
        b.app.handle_event(purpose.answer(id, Some(other.clone())));
        assert!(office::decrypt(&std::fs::read(&other).unwrap(), "uno").is_ok(), "{:?}", b.app.tabs[0].note);
        assert!(b.app.tabs[0].password.is_some());
        b.app.close(0);
        // In place, twice: «Reintentar» too. And once cancelled, nobody has it.
        for cancel in [false, true] {
            let mut b = Bench::new();
            let id = new(&mut b);
            writable(&p, false);
            b.app.handle_event(SavePurpose::SetPassword.answer(id, Some(p.clone())));
            choose_password(&mut b, "dos");
            assert_eq!(answers(&b), [AGAIN_AS, AGAIN, Action::Cancelled], "{:?}", b.app.tabs[0].note);
            b.app.reply(AGAIN);
            assert_eq!(answers(&b), [AGAIN_AS, AGAIN, Action::Cancelled]);
            writable(&p, true);
            if cancel {
                b.app.reply(Action::Cancelled);
                assert!(b.app.password.failed.is_none());
                b.app.make(Action::Save);
                assert!(std::fs::read(&p).unwrap().starts_with(b"PK") && !b.app.tabs[0].is_modified());
            } else {
                b.app.reply(AGAIN);
                assert!(office::decrypt(&std::fs::read(&p).unwrap(), "dos").is_ok(), "{:?}", b.app.tabs[0].note);
                assert!(b.app.password.failed.is_none());
                // Taking it away fails as well: trying again takes it away.
                writable(&p, false);
                b.app.make(Action::Password(Op::Remove));
                assert!(b.app.tabs[0].password.is_some());
                writable(&p, true);
                b.app.reply(AGAIN);
                assert!(std::fs::read(&p).unwrap().starts_with(b"PK") && b.app.tabs[0].password.is_none());
            }
            b.app.close(0);
        }
        done(&d);
    }

    #[test]
    fn a_failed_save_keeps_the_password_to_modify() {
        let d = folder("failed-modify");
        let p = d.join("carta.docx");
        std::fs::write(&p, document::edit::Editor::blank().bytes().unwrap()).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        append(&mut b, "Hola");
        let id = b.app.tabs[0].id;
        writable(&p, false);
        let secret = Password::take(&mut "tres".to_string());
        let chosen = super::super::modify::Chosen { info: Modify { recommended: false, verifier: Some(Verifier::Plain(secret.clone())) }, password: Some(secret) };
        b.app.save_pending(id, p.clone(), Pending { open: None, modify: Some(chosen) });
        writable(&p, true);
        b.app.reply(AGAIN);
        assert!(b.app.tabs[0].modify.info.verifier.is_some() && !b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
        let mut q = ooxml::Package::open(&p).unwrap();
        assert!(encryption::modify::read(&mut q).verifier.is_some());
        b.app.close(0);
        done(&d);
    }

    /// The file of a tab goes away (a mail attachment) before its first change.
    #[test]
    #[cfg(unix)]
    fn a_protected_file_that_goes_away_can_be_edited() {
        let d = folder("gone");
        let docx = office::encrypt(&document::edit::Editor::blank().bytes().unwrap(), "buena").unwrap();
        for (name, data) in [("a.odt", eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()), ("a.docx", docx)] {
            let p = d.join(name);
            std::fs::write(&p, data).unwrap();
            let mut b = Bench::new();
            open(&mut b, &p);
            type_in(&mut b, "buena");
            enter(&mut b);
            b.wait();
            std::fs::remove_file(&p).unwrap();
            append(&mut b, " más");
            assert!(b.app.tabs[0].is_modified(), "{name}: {:?}", b.app.tabs[0].note);
            let to = d.join(format!("saved-{name}"));
            b.app.save_to(b.app.tabs[0].id, to.clone());
            let f = std::fs::read(&to).unwrap();
            assert!(!f.starts_with(b"PK") && office::decrypt(&f, "buena").is_ok() || eodf::is_encrypted(&f), "{name}");
            b.app.close(0);
        }
        // With no password known, what it says has no marks.
        let p = d.join("b.docx");
        std::fs::write(&p, STANDARD_DOCX).unwrap();
        crate::kept::hold(&p, &Default::default());
        let was = crate::kept::stamp(&p);
        std::fs::remove_file(&p).unwrap();
        assert_eq!(crate::formats::read_unchanged(&p, was).unwrap().err().as_deref(), Some(crate::encrypted::NEEDS_TEXT));
        crate::kept::forget(&p);
        done(&d);
    }

    #[test]
    fn whole_package_odt_keeps_its_scheme() {
        let d = folder("whole");
        let p = d.join("w.odt");
        std::fs::write(&p, WHOLE_ODT).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "secret");
        enter(&mut b);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Word(_))));
        append(&mut b, " más");
        b.app.make(Action::Save);
        let f = std::fs::read(&p).unwrap();
        let dec = eodf::decrypt(&f, "secret").unwrap();
        assert_eq!(dec.scheme, eodf::Scheme::WholePackage, "{:?}", b.app.tabs[0].note);
        let mut q = ooxml::Package::from_bytes(dec.bytes).unwrap();
        assert!(String::from_utf8(q.part("content.xml").unwrap()).unwrap().contains("más"));
        b.app.close(0);
        done(&d);
    }

    #[test]
    fn another_password_on_disk_keeps_the_tab_protected() {
        let d = folder("other");
        let p = d.join("doc.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Word(_))));
        // Another program saves it with another password; the tab reads it again and fails,
        // and keeps showing the version it had, still protected.
        let other = |text: &str| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            std::fs::write(&p, eodf::encrypt(&odt(text), "otra", eodf::Scheme::PerEntry).unwrap()).unwrap();
        };
        other("Otro");
        b.app.check();
        b.wait();
        assert!(b.app.tabs[0].password.is_some());
        // Its properties too: saving does not take them from the encrypted file (empty).
        assert!(b.app.tabs[0].props.is_some());
        assert!(matches!(b.app.view(), Some(View::Word(_))));
        assert!(b.app.password_menu().iter().any(|o| o.order == Some(Action::Password(Op::Remove))));
        b.app.make(Action::Save);
        assert_eq!(odt_text(&eodf::decrypt(&std::fs::read(&p).unwrap(), "otra").unwrap().bytes), "Otro");
        b.app.close(0);
        // With changes of its own when that happens, overwriting keeps its password.
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.wait();
        append(&mut b, " más");
        other("Otro");
        b.app.check();
        b.app.make(Action::Save);
        assert!(b.app.prompt.as_ref().is_some_and(|q| q.buttons.iter().any(|x| x.1 == Action::Overwrite)));
        b.app.reply(Action::Overwrite);
        let f = std::fs::read(&p).unwrap();
        assert!(eodf::is_encrypted(&f), "{:?}", b.app.tabs[0].note);
        assert_eq!(odt_text(&eodf::decrypt(&f, "buena").unwrap().bytes), "Hola más");
        b.app.close(0);
        done(&d);
    }

    /// «Quitar la contraseña» over a file another program has changed: asked first.
    #[test]
    fn removing_the_password_asks_if_the_file_changed() {
        let d = folder("removing");
        let p = d.join("doc.odt");
        let theirs = odt("Otro");
        let mut b = Bench::new();
        for elsewhere in [false, true] {
            std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
            open(&mut b, &p);
            type_in(&mut b, "buena");
            enter(&mut b);
            b.wait();
            append(&mut b, " más");
            std::thread::sleep(std::time::Duration::from_millis(20));
            std::fs::write(&p, &theirs).unwrap();
            b.app.make(Action::Password(Op::Remove));
            assert!(b.app.prompt.is_some() && std::fs::read(&p).unwrap() == theirs);
            b.app.reply(Action::Cancelled);
            assert!(b.app.tabs[0].password.is_some() && b.app.tabs[0].is_modified());
            b.app.make(Action::Password(Op::Remove));
            let a = b.app.prompt.as_ref().unwrap().buttons[usize::from(!elsewhere)].1;
            let r = b.app.reply(a);
            let q = if elsewhere { d.join("nuevo.odt") } else { p.clone() };
            if elsewhere {
                let Some(WindowCommand::SaveAs { id, purpose, .. }) = r else { panic!() };
                b.app.handle_event(purpose.answer(id, Some(q.clone())));
                assert!(std::fs::read(&p).unwrap() == theirs);
            }
            assert_eq!(odt_text(&std::fs::read(&q).unwrap()), "Hola más", "{:?}", b.app.tabs[0].note);
            assert!(b.app.tabs[0].password.is_none() && !b.app.tabs[0].is_modified());
            b.app.close(0);
        }
        done(&d);
    }

    #[test]
    fn formats_without_encryption() {
        let d = folder("plain");
        let p = d.join("carta.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.wait();
        let id = b.app.tabs[0].id;
        // «Guardar con contraseña…» as text is refused before asking for one.
        b.app.make(Action::Password(Op::SaveAs));
        let txt = d.join("carta.txt");
        b.app.handle_event(Event::SaveFor(id, SavePurpose::SetPassword, Some(txt.clone())));
        assert!(b.app.dialog.is_none() && !txt.exists());
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(crate::encrypted::NO_ENCRYPTION));
        // A plain copy of the protected document is asked about first, and can be cancelled.
        b.app.handle_event(Event::Save(id, Some(txt.clone())));
        assert!(b.app.prompt.is_some() && !txt.exists());
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(b.app.prompt.is_none() && !txt.exists());
        b.app.handle_event(Event::Save(id, Some(txt.clone())));
        b.app.reply(Action::Password(Op::SavePlain));
        assert_eq!(std::fs::read_to_string(&txt).unwrap().trim(), "Hola");
        // A PDF with a password of its own is not a plain copy; one that only limits what may be done, is.
        for (open, owner, asks) in [("clave", "", false), ("", "clave", true)] {
            let key = |s: &str| (!s.is_empty()).then(|| encryption::Password::take(&mut s.to_string()));
            let keys = pdf::lock::Keys::new(key(open).as_ref(), key(owner).as_ref(), pdf::lock::Permissions::ALL).unwrap();
            let mut t = b.app.basic_job(super::super::paper::Target::File(d.join("carta.pdf"))).unwrap();
            t.op.lock = Some(std::sync::Arc::new(keys));
            b.app.imp.pending = Some((id, t));
            assert_eq!(b.app.password_plain_copy(id, &d.join("carta.pdf")).is_some(), asks);
        }
        (b.app.imp.pending, b.app.prompt) = (None, None);
        // The document itself is still the protected one.
        assert_eq!(b.app.tabs[0].path, p);
        assert!(b.app.tabs[0].password.is_some());
        // Nor as a template, which would go to the gallery in the clear.
        b.app.make(Action::Common(super::common::Op::SaveTemplate));
        assert!(b.app.common.dialog.is_none());
        assert_eq!(b.app.tabs[0].note.as_deref(), Some(crate::encrypted::NO_TEMPLATE));
        // The PDF for the viewer goes with the tab, folder and all.
        let copy = d.join("copy-1");
        std::fs::create_dir_all(&copy).unwrap();
        let pdf = copy.join("vista.pdf");
        std::fs::write(&pdf, b"%PDF").unwrap();
        crate::encrypted::mark_protected_copy(&pdf).unwrap();
        assert!(b.app.password_printed(b.app.tabs[0].id, &pdf));
        b.app.close(0);
        assert!(!pdf.exists() && !copy.exists());
        // On quitting, the window only flushes (no drop): the PDFs go there too.
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.wait();
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(&pdf, b"%PDF").unwrap();
        crate::encrypted::mark_protected_copy(&pdf).unwrap();
        assert!(b.app.password_printed(b.app.tabs[0].id, &pdf));
        b.app.password_exit();
        assert!(!copy.exists());
        // If the tab went while it was being made, it goes at once and is not opened.
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(&pdf, b"%PDF").unwrap();
        crate::encrypted::mark_protected_copy(&pdf).unwrap();
        assert!(b.app.handle_event(Event::Pdf(u64::MAX, Ok((pdf.clone(), false)), true)).is_none());
        assert!(!copy.exists());
        // And if a run ended without that, the next start removes them at once.
        let cache = d.join("cache");
        let (marked, fresh) = (cache.join("pdf/copy-7-0"), cache.join("pdf/copy-7-1"));
        for f in [&marked, &fresh] {
            std::fs::create_dir_all(f).unwrap();
            std::fs::write(f.join("x.pdf"), b"%PDF").unwrap();
        }
        crate::encrypted::mark_protected_copy(&marked.join("x.pdf")).unwrap();
        crate::libreoffice::clear(&cache);
        assert!(!marked.exists() && fresh.exists());
        done(&d);
    }

    #[test]
    fn mail_merge_of_a_protected_document() {
        use super::super::mail_merge::{Message, Oc, What};
        let d = folder("merge");
        let p = d.join("carta.odt");
        std::fs::write(&p, eodf::encrypt(&odt("Hola"), "buena", eodf::Scheme::PerEntry).unwrap()).unwrap();
        let data = d.join("gente.csv");
        std::fs::write(&data, "Nombre\nAna\nEva\n").unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "buena");
        enter(&mut b);
        b.wait();
        b.action(Action::Spell(super::super::spelling::Oo::Tools));
        b.action(Action::MailMerge(Oc::Open));
        let id = b.app.tabs[0].id;
        b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data.clone())));
        b.wait();
        // PDFs carry no password: asked first, and nothing is chosen until confirmed.
        assert_eq!(b.action(Action::MailMerge(Oc::Generate(What::Pdf))), None);
        assert!(b.app.prompt.is_some());
        assert!(matches!(b.app.reply(Action::Password(Op::MergePlain)), Some(WindowCommand::Merge(_))));
        assert!(b.app.prompt.is_none());
        // The merged document keeps the password: no plain recovery copy, saved encrypted.
        b.action(Action::MailMerge(Oc::Generate(What::Document)));
        b.wait();
        assert_eq!(b.app.tabs.len(), 2);
        assert!(b.app.tabs[1].password.is_some());
        b.app.close(1);
        b.app.close(0);
        done(&d);
    }
}

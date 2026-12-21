//! Documents with a password to modify or recommended read-only: they open locked, which
//! means that nothing that prepares an edit goes ahead (`check_lock`). Reading, searching,
//! copying, printing, exporting and presenting do not need it, and Save As makes a copy
//! without the restriction.
use super::dialog::{Content, Control, Dialog};
use super::file::Prompt as Question;
use super::password::{reserve, take, wipe, Op, FIELD};
use super::*;
use crate::encrypted::WRONG_TEXT;
use encryption::modify::{Modify, Verifier};
use encryption::Password;
use std::sync::OnceLock;

const LOCKED: &str = "Abierto en solo lectura: «Permitir editar…», en el menú Archivo, lo desbloquea";
const LOCKED_UNKNOWN: &str = "Protegido contra cambios con un método que RustyOffice no conoce: guarda una copia para editarlo";
const SAME_FILE: &str = "No se ha guardado: está abierto en solo lectura, elige otro nombre para la copia";
const NOT_KEPT: &str = "la contraseña para modificar";

/// What a tab knows about changing its file.
#[derive(Default)]
pub(super) struct State {
    /// What the file says, or will say once saved.
    pub info: Modify,
    /// The package being edited may carry it from its file.
    in_package: bool,
    pub locked: bool,
    /// It has been asked about since it was read.
    asked: bool,
    /// The password to modify, once typed.
    password: Option<Password>,
    /// The same for recovery copies, which are always OOXML: worked out once.
    copy: Arc<OnceLock<Modify>>,
}

impl State {
    /// From a recovery copy: it had been unlocked to be changed.
    pub fn recovered(b: &[u8]) -> State {
        let info = ooxml::Package::from_bytes(b.to_vec()).map(|mut q| encryption::modify::read(&mut q)).unwrap_or_default();
        State { in_package: info.any(), info, ..Default::default() }
    }
    /// What a save has to write, with the password if it is known: `None` if there is nothing to
    /// change in the package.
    pub fn for_save(&self, chosen: Option<Chosen>) -> Option<(Modify, Option<Password>)> {
        let (m, password) = match chosen {
            Some(c) => (c.info, c.password.or_else(|| self.password.clone())),
            // A copy of a locked document does not inherit the lock.
            None if self.locked => Default::default(),
            None => (self.info.clone(), self.password.clone()),
        };
        (m.any() || self.in_package).then_some((m, password))
    }
    /// After saving the tab's document.
    pub fn saved(&mut self, now: Option<(Modify, Option<Password>)>) {
        let (info, password) = now.unwrap_or_default();
        *self = State { password: password.filter(|_| info.verifier.is_some()), info, in_package: self.in_package, ..Default::default() };
    }
    /// The step a recovery copy goes through on its way to disk, in another thread.
    pub fn for_copy(&self) -> impl FnOnce(Vec<u8>) -> Vec<u8> + Send + 'static {
        let (m, password, copy) = (self.info.clone(), self.password.clone(), self.copy.clone());
        move |b| {
            if !m.any() || !b.starts_with(b"PK") {
                return b;
            }
            let password = password.as_ref().map(|p| p.as_str());
            match encryption::modify::apply(b.clone(), copy.get().unwrap_or(&m), password) {
                Ok((b, m)) => {
                    let _ = copy.set(m);
                    b
                }
                Err(_) => b,
            }
        }
    }
}

/// What was chosen in the dialog for the next save.
#[derive(Default)]
pub(super) struct Chosen {
    pub info: Modify,
    pub password: Option<Password>,
}

/// Writes `wanted` in a finished package. What could not be kept is added to `lost`.
pub(super) fn write(b: Vec<u8>, wanted: &mut Option<(Modify, Option<Password>)>, lost: &mut Vec<String>) -> Result<Vec<u8>, String> {
    let Some((m, password)) = wanted.as_mut().filter(|_| b.starts_with(b"PK")) else { return Ok(b) };
    let (b, said) = encryption::modify::apply(b, m, password.as_ref().map(|p| p.as_str())).map_err(|e| e.to_string())?;
    if m.verifier.is_some() && said.verifier.is_none() {
        lost.push(crate::lang::tr(NOT_KEPT).to_string());
    }
    *m = said;
    Ok(b)
}

/// Asks for the password to modify.
struct AskModify {
    tab: u64,
    name: String,
}
impl Content for AskModify {
    fn title(&self) -> String {
        trf!("Contraseña para modificar «{}»", self.name)
    }
    fn width(&self) -> f32 {
        470.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Muted("Sin ella se abre en solo lectura, y puedes guardar una copia.".into())],
            vec![Control::Label("Contraseña".into()), Control::Key { id: FIELD, width: 330. }],
        ]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Modificar")
    }
    fn cancel_button(&self) -> &'static str {
        "Solo lectura"
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let pw = take(d, FIELD);
        if pw.as_str().is_empty() {
            return Err("Escribe la contraseña".into());
        }
        let Some(p) = app.tabs.iter_mut().find(|p| p.id == self.tab) else { return Ok(()) };
        if !p.modify.info.verifier.as_ref().is_none_or(|v| v.check(pw.as_str())) {
            return Err(WRONG_TEXT.into());
        }
        p.modify.password = Some(pw);
        p.unlock();
        Ok(())
    }
    fn cancel(&mut self, _: &mut App, d: &mut Dialog) {
        wipe(d);
    }
}

impl Tab {
    fn unlock(&mut self) {
        self.modify.locked = false;
        self.note = Some("Ya se puede editar".into());
    }
    /// A locked tab keeps no editor beyond what needed it (saving a copy, presenting).
    pub(super) fn leave_editing(&mut self) {
        if !self.modify.locked {
            return;
        }
        self.editor = None;
        match &mut self.view {
            View::Word(v) => v.leave_editing(),
            View::Slides(v) => v.leave_editing(),
            View::Sheet(v) => v.build_graph = true,
            _ => {}
        }
    }
}

impl App {
    /// The reader says what the file asks for. A tab already unlocked stays so while its file
    /// has the same password.
    pub(super) fn modify_read(&mut self, id: u64, info: Modify) {
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return };
        let before = std::mem::take(&mut p.modify);
        let open = before.info.any() && !before.locked;
        let same = open && (before.info.verifier == info.verifier || matches!((&before.password, &info.verifier), (Some(k), Some(v)) if v.check(k.as_str())));
        let password = before.password.filter(|_| same && info.verifier.is_some());
        // Asked once: a file that changes on disk does not bring the question back.
        p.modify = State { in_package: info.any(), locked: info.any() && !same, asked: before.asked, info, password, copy: Default::default() };
    }
    /// The file has been read: if it is locked, it says so and asks.
    pub(super) fn modify_ready(&mut self, i: usize) {
        let Some(p) = self.tabs.get_mut(i).filter(|p| p.modify.locked) else { return };
        p.note = Some(p.lock_text().into());
        if i == self.current && !self.tabs[i].modify.asked && self.nothing_over() {
            self.ask_unlock();
        }
    }
    /// The question, for the current tab.
    pub(super) fn ask_unlock(&mut self) {
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| p.modify.locked && !p.is_loading) else { return };
        p.modify.asked = true;
        let (id, name) = (p.id, p.title.clone());
        match &p.modify.info.verifier {
            Some(Verifier::Unknown) => p.note = Some(LOCKED_UNKNOWN.into()),
            Some(_) => {
                self.open_dialog(Box::new(AskModify { tab: id, name }), vec![(FIELD, String::new())], FIELD);
                if let Some(d) = self.dialog.as_mut() {
                    reserve(d);
                }
            }
            None => {
                self.prompt = Some(Question {
                    de: Some(id),
                    text: trf!("Se recomienda abrir «{}» en solo lectura", name),
                    detail: "Lo pide quien lo guardó. Edítalo solo si tienes que cambiarlo.".into(),
                    buttons: vec![("Solo lectura", Action::Cancelled), ("Editar", Action::Password(Op::Unlock))],
                });
            }
        }
    }
    /// «Editar» in that question, or the entry of the File menu.
    pub(super) fn unlock(&mut self, asked: bool) {
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| p.modify.locked) else { return };
        if asked && p.modify.info.verifier.is_none() {
            p.unlock();
        } else {
            self.ask_unlock();
        }
    }
    /// Every edit starts here: refused in a tab opened read-only.
    pub(super) fn check_lock(&mut self) -> Result<(), String> {
        let Some(p) = self.tabs.get(self.current).filter(|p| p.modify.locked) else { return Ok(()) };
        let (text, asked) = (p.lock_text(), p.modify.asked);
        // One that was read in another tab has not been asked about yet.
        if !asked && self.nothing_over() {
            self.ask_unlock();
        }
        Err(text.into())
    }
    /// A tab opened read-only is not saved over its own file.
    pub(super) fn lock_refuses(&mut self, path: &Path) -> bool {
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| p.modify.locked) else { return false };
        if real(&p.path) != real(path) {
            return false;
        }
        p.note = Some(SAME_FILE.into());
        true
    }
    /// The document of a mail merge comes from another one's package, without its lock.
    pub(super) fn modify_inherit(&mut self, from: u64) {
        let any = self.tabs.iter().any(|p| p.id == from && p.modify.in_package);
        if let Some(t) = self.tabs.last_mut() {
            t.modify.in_package |= any;
        }
    }
}

impl Tab {
    fn lock_text(&self) -> &'static str {
        if self.modify.info.verifier == Some(Verifier::Unknown) { LOCKED_UNKNOWN } else { LOCKED }
    }
}

#[cfg(test)]
mod tests;

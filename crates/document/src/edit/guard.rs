//! The protection of the document (`w:documentProtection`): what it lets through, setting one and
//! lifting it, with its password if it has one.
use super::*;
use ooxml::protection::{Allows, Protection};

const READ_ONLY: &str = "el documento está protegido: es de solo lectura";
const COMMENTS_ONLY: &str = "el documento está protegido: solo se pueden poner comentarios";
const TRACKED_ONLY: &str = "el documento está protegido: solo admite cambios que queden registrados, y este no se registra";
const UNDECIDED: &str = "el documento está protegido: los cambios no se pueden aceptar ni rechazar hasta quitar la protección";

/// The one a file has, from its settings.
pub(crate) fn of_settings(n: &ooxml::xml::Node) -> Option<Protection> {
    let p = n.child("documentProtection")?;
    Protection::read(&|k| p.attr(k))
}

impl Editor {
    pub fn protection(&self) -> Option<&Protection> {
        self.guard.as_ref()
    }
    pub(super) fn guarded(&self, by: Allows) -> bool {
        self.guard.as_ref().is_some_and(|p| p.allows == by)
    }
    pub(super) fn set_guard(&mut self, p: Option<Protection>) {
        self.forms_only = p.as_ref().is_some_and(|p| p.allows == Allows::Forms);
        self.guard = p;
        self.zones = None;
        self.doc.track_changes |= self.guarded(Allows::Tracked);
    }
    /// Why nothing can be changed now, if so.
    pub(super) fn shut(&self) -> Option<&'static str> {
        match self.guard.as_ref().filter(|_| !self.let_through)?.allows {
            Allows::Forms => (!self.filling).then_some(forms::PROTECTED),
            Allows::Nothing => Some(READ_ONLY),
            Allows::Comments => Some(COMMENTS_ONLY),
            Allows::Tracked => None,
        }
    }
    /// A step that what protects the document lets through.
    fn through(&mut self, sel: Selection, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        let was = std::mem::replace(&mut self.let_through, true);
        let r = self.step(sel, false, f);
        self.let_through = was;
        self.zones = None;
        r
    }
    /// A step on the comments.
    pub(super) fn on_comments(&mut self, sel: Selection, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        if self.guarded(Allows::Comments) { self.through(sel, f) } else { self.step(sel, false, f) }
    }
    /// With the changes to be tracked, one that is not does not go in.
    pub(super) fn all_recorded(&self) -> R<()> {
        if self.unrecorded && !self.let_through && self.guarded(Allows::Tracked) { Err(TRACKED_ONLY.into()) } else { Ok(()) }
    }
    /// What only whoever lifts the protection can do.
    pub(super) fn may_decide(&self) -> R<()> {
        if self.guarded(Allows::Tracked) { Err(UNDECIDED.into()) } else { Ok(()) }
    }
    /// Whether the changes are tracked is not for whoever edits to say.
    pub fn tracking_is_fixed(&self) -> bool {
        self.guarded(Allows::Tracked)
    }
    /// Protects the document from now on. Without a password anybody can lift it.
    pub fn protect(&mut self, sel: Selection, allows: Allows, password: &str) -> R<Selection> {
        if self.guard.is_some() {
            return Err("el documento ya está protegido".into());
        }
        self.guard_with(sel, Some(Protection::new(allows, password)))
    }
    /// Lifts it, if this is its password.
    pub fn unprotect(&mut self, sel: Selection, password: &str) -> R<Selection> {
        match self.guard.as_ref().map(|p| p.opens(password)) {
            None => Err("el documento no está protegido".into()),
            Some(Some(false)) => Err("La contraseña no es correcta".into()),
            Some(None) => Err("Esta contraseña es de un tipo que no se conoce: quítala con el programa que la puso".into()),
            Some(Some(true)) => self.guard_with(sel, None),
        }
    }
    fn guard_with(&mut self, sel: Selection, p: Option<Protection>) -> R<Selection> {
        let i = self.settings_part()?;
        let sel = self.through(sel, |e| {
            let r = &e.others[i].tree.root;
            let id = r.id;
            if let Some(k) = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is("documentProtection"))) {
                e.subst(id, k, 1, vec![]);
            }
            if let Some(p) = &p {
                let before = typography_edit::BEFORE_HYPHENATION.split(|n| *n == "documentProtection").next().unwrap_or_default();
                let r = &e.others[i].tree.root;
                let k = r.children.iter().rposition(|h| matches!(h, Child::E(x) if before.contains(&x.local()))).map_or(0, |k| k + 1);
                let v = p.attributes();
                let v: Vec<(&str, &str)> = v.iter().map(|x| (x.0, x.1.as_str())).collect();
                let x = e.e("documentProtection", &v);
                e.subst(id, k, 0, vec![Child::E(x)]);
            }
            Ok(sel)
        })?;
        self.set_guard(p);
        // It is not a step to undo: undoing would lift it without its password, and with it what was done before.
        self.done.clear();
        self.undone.clear();
        self.base = self.next;
        self.next += 1;
        Ok(sel)
    }
}

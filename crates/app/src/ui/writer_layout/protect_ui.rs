//! Tools > Protect Document: what may still be done to it, with or without a password, and lifting it.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::password::take;
use ooxml::protection::Allows;

const KEY: u8 = 1;
const REPEAT: u8 = 2;
const ALLOWS: u8 = 3;
/// What can be chosen, and how it is said once it is in place.
const KINDS: [(Allows, &str, &str); 4] = [
    (Allows::Nothing, "Solo lectura", "Es de solo lectura."),
    (Allows::Comments, "Solo comentarios", "Solo se pueden poner comentarios."),
    (Allows::Tracked, "Solo cambios registrados", "Todos los cambios quedan registrados, y no se pueden aceptar ni rechazar."),
    (Allows::Forms, "Solo rellenar formularios", "Solo se pueden rellenar los campos de formulario."),
];

struct Protect(usize);
impl Content for Protect {
    fn title(&self) -> String {
        "Proteger el documento".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let label = |s: &str| vec![Control::Label(s.into())];
        let key = |id| vec![Control::Key { id, width: 260. }];
        let kinds = KINDS.iter().map(|k| crate::lang::tr(k.1).into()).collect();
        vec![
            vec![
                Control::Column(180., vec![label("Se permite"), label("Contraseña"), label("Repetir contraseña")]),
                Control::Column(260., vec![vec![Control::Dropdown { id: ALLOWS, width: 260., options: kinds, selected: self.0 }], key(KEY), key(REPEAT)]),
            ],
            vec![Control::Muted("Sin contraseña, cualquiera puede quitar la protección. No cifra el texto.".into())],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(ALLOWS, k) = a {
            self.0 = (k as usize).min(KINDS.len() - 1);
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let [typed, again] = [KEY, REPEAT].map(|k| take(d, k));
        if typed.as_str() != again.as_str() {
            d.focus = KEY;
            return Err("Las contraseñas no coinciden".into());
        }
        let allows = KINDS[self.0].0;
        app.change_protection(|e, s| e.protect(s, allows, typed.as_str()))?;
        app.notify("Documento protegido. Falta guardarlo");
        Ok(())
    }
}

struct Unprotect(Allows, bool);
impl Content for Unprotect {
    fn title(&self) -> String {
        "Quitar la protección del documento".into()
    }
    fn width(&self) -> f32 {
        460.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Quitar la protección")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let what = KINDS.iter().find(|k| k.0 == self.0).map_or("", |k| k.2);
        let mut v = vec![vec![Control::Text(crate::lang::tr(what).into())]];
        v.push(match self.1 {
            true => vec![Control::Label("Contraseña".into()), Control::Key { id: KEY, width: 280. }],
            false => vec![Control::Muted("No tiene contraseña.".into())],
        });
        v
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let typed = take(d, KEY);
        app.change_protection(|e, s| e.unprotect(s, typed.as_str()))?;
        app.notify("Protección quitada. Falta guardar el documento");
        Ok(())
    }
}

impl App {
    fn change_protection(&mut self, f: impl FnOnce(&mut document::edit::Editor, document::edit::Selection) -> Result<document::edit::Selection, String>) -> Result<(), String> {
        match self.in_word(|v, fonts| v.edit(fonts, f)) {
            Some(_) => Ok(()),
            None => Err(self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default()),
        }
    }
    pub(super) fn next_zone(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let from = v.current_selection();
        let to = v.editor_mut().and_then(|e| {
            let start = e.start();
            e.next_open_zone(from.unwrap_or((start, start)))
        });
        match to {
            Some(s) => v.go_to_pos(s),
            None => self.notify("No hay ninguna zona editable: las hay en documentos protegidos que las marcan"),
        }
    }
    pub(super) fn protect_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        match v.editor().and_then(|e| e.protection()).map(|p| (p.allows, p.has_password())) {
            Some((a, locked)) => self.open_dialog(Box::new(Unprotect(a, locked)), if locked { vec![(KEY, String::new())] } else { vec![] }, KEY),
            None => {
                // One with fields to fill in is protected for that.
                let forms = v.document().is_some_and(|d| d.forms);
                let kind = KINDS.iter().position(|k| forms && k.0 == Allows::Forms).unwrap_or(0);
                self.open_dialog(Box::new(Protect(kind)), vec![(KEY, String::new()), (REPEAT, String::new())], ALLOWS)
            }
        }
    }
}

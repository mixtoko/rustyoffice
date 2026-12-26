//! The password of a protected section: asked for before the section is changed, and typed twice for a new one.
use super::*;
use crate::ui::dialog::{Content, Control, Dialog};
use crate::ui::password::take;
use document::{NamedSection, SectionKey};

const KEY: u8 = 1;
const REPEAT: u8 = 2;

struct Ask(NamedSection);
impl Content for Ask {
    fn title(&self) -> String {
        trf!("La sección «{}» tiene contraseña", self.0.name)
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Contraseña".into()), Control::Key { id: KEY, width: 260. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let typed = take(d, KEY);
        match self.0.key.as_ref().map(|k| k.opens(typed.as_str())) {
            Some(Some(false)) => Err("La contraseña no es correcta".into()),
            Some(None) => Err("Esta contraseña es de un tipo que no se conoce: quítala con el programa que la puso".into()),
            _ => {
                app.section_form(Some(self.0.clone()));
                Ok(())
            }
        }
    }
}

/// The section as it will be, and the name it has now if it is there.
struct New(Option<String>, NamedSection);
impl Content for New {
    fn title(&self) -> String {
        trf!("Contraseña de la sección «{}»", self.1.name)
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let label = |s: &str| vec![Control::Label(s.into())];
        let key = |id| vec![Control::Key { id, width: 260. }];
        vec![
            vec![Control::Column(180., vec![label("Contraseña"), label("Repetir contraseña")]), Control::Column(260., vec![key(KEY), key(REPEAT)])],
            vec![Control::Muted("Se pide para cambiar la sección o quitarle la protección. No cifra el texto.".into())],
            vec![Control::Muted("En un DOCX solo la pide este programa.".into())],
        ]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let [typed, again] = [KEY, REPEAT].map(|k| take(d, k));
        d.focus = KEY;
        if typed.as_str().is_empty() {
            return Err("Escribe la contraseña".into());
        }
        if typed.as_str() != again.as_str() {
            return Err("Las contraseñas no coinciden".into());
        }
        self.1.key = Some(SectionKey::new(typed.as_str()));
        app.put_section(self.0.take(), &self.1);
        Ok(())
    }
}

impl App {
    pub(super) fn ask_section_key(&mut self, s: NamedSection) {
        self.open_dialog(Box::new(Ask(s)), vec![(KEY, String::new())], KEY);
    }
    pub(super) fn ask_new_section_key(&mut self, before: Option<String>, s: NamedSection) {
        self.open_dialog(Box::new(New(before, s)), vec![(KEY, String::new()), (REPEAT, String::new())], KEY);
    }
    /// A new section around the chosen paragraphs, or another way for the one with that name.
    pub(super) fn put_section(&mut self, before: Option<String>, s: &NamedSection) {
        match before {
            Some(n) => self.edit_word(|e, sel| e.as_one(|e| e.change_named_section(sel, &n, s).and_then(|x| e.work_out_sections(x)))),
            None => self.edit_word(|e, sel| e.as_one(|e| e.insert_named_section(sel, s).and_then(|x| e.work_out_sections(x)))),
        };
        if std::mem::take(&mut self.comparing.bring) {
            self.ask_section_file(&s.name);
        }
    }
}

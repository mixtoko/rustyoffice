//! Tools > Language > Added words: those the user added to the personal dictionary, to see
//! them and to take out one added by mistake.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;

const LIST: u8 = 1;
const REMOVE: u8 = 2;
/// More than these are not listed: the list is chosen from by a number of 16 bits.
const MOST: usize = 20_000;

struct OwnWords {
    words: Vec<String>,
    selected: usize,
}
impl Content for OwnWords {
    fn title(&self) -> String {
        "Palabras añadidas".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        if self.words.is_empty() {
            return vec![
                vec![Control::Label("No has añadido ninguna palabra.".into())],
                vec![Control::Muted("Se añaden con el botón derecho sobre una palabra subrayada.".into())],
            ];
        }
        vec![
            vec![Control::Label("Se dan por buenas en todos los idiomas".into())],
            vec![Control::List { id: LIST, width: 380., rows: 12, options: self.words.clone(), selected: self.selected }],
            vec![Control::Button { id: REMOVE, text: "Quitar la palabra".into() }],
        ]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, i) => self.selected = i as usize,
            Act::Button(REMOVE) => {
                let Some(w) = self.words.get(self.selected).cloned() else { return };
                let r = app.rev().remove_word(&w);
                app.spell.fields.forget();
                d.note = Some(match r {
                    Ok(()) => trf!("Quitada: {}", w),
                    Err(e) => e,
                });
                self.words = own_words(app);
                self.selected = self.selected.min(self.words.len().saturating_sub(1));
            }
            _ => {}
        }
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}
fn own_words(app: &App) -> Vec<String> {
    let mut v = app.rev().own_words();
    v.truncate(MOST);
    v
}

impl App {
    pub(in crate::ui) fn open_own_words(&mut self) {
        let words = own_words(self);
        self.open_dialog(Box::new(OwnWords { words, selected: 0 }), vec![], LIST);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn a_word_added_by_mistake_is_taken_out() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        // Other tests share the file: a word that is only of this one, first in the list.
        let w = "!palabramala";
        b.app.rev().add(w).unwrap();
        b.app.spell_cmd(Oo::OwnWords);
        b.paint();
        assert_eq!(own_words(&b.app)[0], w);
        b.app.dialog_action(Act::Button(REMOVE));
        assert!(!own_words(&b.app).iter().any(|x| x == w));
        assert!(b.app.dialog.as_ref().unwrap().note.as_deref().is_some_and(|n| n.contains(w)));
        b.paint();
    }
}

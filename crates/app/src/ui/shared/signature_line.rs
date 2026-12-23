//! Insert > Signature Line, in texts and sheets: who is asked to sign, and changing it later.
use super::*;
use crate::ui::dialog::form::{Form, Item, Values};
use ::spreadsheet::objects_many::Item as Over;
use ooxml::signature_line::{SignatureLine, SIZE};

const NAME: u8 = 1;
const TITLE: u8 = 2;
const EMAIL: u8 = 3;
const INSTRUCTIONS: u8 = 4;
const COMMENTS: u8 = 5;
const DATE: u8 = 6;

/// The one that is chosen: a drawing of a text, or its place over the cells of a sheet.
#[derive(Clone, Copy)]
enum Place {
    Word(u32),
    Sheet(usize, usize),
}

impl App {
    fn chosen_signature(&mut self) -> Option<(Place, SignatureLine)> {
        let id = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Word(v) => {
                let id = id?;
                Some((Place::Word(id), v.with_editor(|e| e.signature_line(id))??))
            }
            View::Sheet(v) => {
                let [Over::Control(k)] = v.picks()[..] else { return None };
                let l = v.workbook.sheets.get(v.idx)?.controls.get(k)?.signature.as_deref()?.clone();
                Some((Place::Sheet(v.idx, k), l))
            }
            _ => None,
        }
    }
    /// What the menu of a chosen one starts with.
    pub(in crate::ui) fn signature_choices(&mut self) -> Vec<bar::Choice> {
        if self.chosen_signature().is_none() {
            return vec![];
        }
        vec![op("Editar el espacio de firma…", "", Action::Shared(Cmd::Signature(false))), rule()]
    }
    /// A double click on one: `true` if there was one.
    pub(in crate::ui) fn double_click_signature(&mut self) -> bool {
        let any = self.chosen_signature().is_some();
        if any {
            self.ask_signature(false);
        }
        any
    }
    pub(super) fn ask_signature(&mut self, new: bool) {
        if !self.can_edit() {
            return;
        }
        if matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
        }
        let (place, l) = match self.chosen_signature().filter(|_| !new) {
            Some((p, l)) => (Some(p), l),
            None if new => (None, SignatureLine::default()),
            None => return,
        };
        let items = vec![
            Item::Text(NAME, "Nombre", 260., ""),
            Item::Text(TITLE, "Cargo", 260., ""),
            Item::Text(EMAIL, "Correo", 260., ""),
            Item::Lines(INSTRUCTIONS, "Instrucciones para quien firma", 3),
            Item::Check(COMMENTS, "Quien firma puede escribir un comentario", l.comments),
            Item::Check(DATE, "Mostrar la fecha de la firma", l.show_date),
        ];
        let texts = vec![(NAME, l.name.clone()), (TITLE, l.title.clone()), (EMAIL, l.email.clone()), (INSTRUCTIONS, l.instructions.clone())];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let text = |id| -> String { v.text(id).chars().take(ooxml::signature_line::MAX_TEXT).collect() };
            let l = SignatureLine { id: l.id.clone(), name: text(NAME), title: text(TITLE), email: text(EMAIL), instructions: text(INSTRUCTIONS), comments: v.on(COMMENTS), show_date: v.on(DATE) };
            match place {
                Some(Place::Word(id)) => app.edit_word(|e, s| e.set_signature_line(s, id, &l)),
                Some(Place::Sheet(i, k)) => app.dialog_edit(|e, w| e.set_signature_line(&mut w.workbook, i, k, &l))?,
                None => app.put_signature(&l)?,
            }
            Ok(())
        };
        self.open_form(Form::new("Espacio de firma", items, Box::new(apply)), texts);
    }
    fn put_signature(&mut self, l: &SignatureLine) -> Result<(), String> {
        if matches!(self.view(), Some(View::Word(_))) {
            self.edit_word(|e, s| e.insert_signature_line(s, l));
            return Ok(());
        }
        let (i, _, (r, c)) = self.active().ok_or("no se puede editar")?;
        let k = self.dialog_edit(|e, w| {
            let s = w.sheet().ok_or("no se puede editar")?;
            let at = [s.width.pos(c), s.height.pos(r), SIZE.0 as f64 / 0.75, SIZE.1 as f64 / 0.75];
            e.insert_signature_line(&mut w.workbook, i, at, l)
        })?;
        if let Some(v) = self.sheet_view() {
            v.pick(vec![Over::Control(k)]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn fill(b: &mut Bench, name: &str) {
        b.paint();
        assert!(b.app.dialog.is_some());
        b.type_chars(name);
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        b.paint();
    }
    #[test]
    fn in_a_text_and_changed() {
        let mut b = Bench::new();
        drop(b.app.make(Action::NewDocument));
        b.paint();
        b.app.make(Action::Shared(Cmd::Signature(true)));
        fill(&mut b, "Ann");
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let id = v.with_editor(|e| e.object_at(document::edit::TextPos { i: 0, ..e.start() })).flatten().unwrap();
        b.app.choose_object(id);
        assert_eq!(b.app.chosen_signature().map(|s| s.1.name), Some("Ann".into()));
        assert!(b.app.double_click_signature());
        fill(&mut b, "Bob");
        b.app.choose_object(id);
        assert_eq!(b.app.chosen_signature().map(|s| s.1.name), Some("Bob".into()));
    }
    #[test]
    fn in_a_sheet_and_changed() {
        let mut b = Bench::new();
        drop(b.app.make(Action::New));
        b.paint();
        b.app.make(Action::Shared(Cmd::Signature(true)));
        fill(&mut b, "Ann");
        assert_eq!(b.app.chosen_signature().map(|s| s.1.name), Some("Ann".into()));
        assert_eq!(b.app.signature_choices().len(), 2);
        b.app.make(Action::Shared(Cmd::Signature(false)));
        fill(&mut b, "Bob");
        assert_eq!(b.app.chosen_signature().map(|s| s.1.name), Some("Bob".into()));
    }
}

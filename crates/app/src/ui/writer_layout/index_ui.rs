//! Insert > Index Entry and Insert > Alphabetical Index in RustyWriter.
use super::dialog::{Dialog, Target, Value};
use super::*;

impl App {
    /// The index entry dialog, with the selected text as the entry; or the index one.
    pub(super) fn index_dialog(&mut self, index: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let tab = self.layout_tab();
        if index {
            let fields = vec![("Título", Value::Text(TextField::new(crate::lang::tr("Índice alfabético")))), ("Separadores alfabéticos", Value::Check(true))];
            return self.open_layout_dialog(Dialog::new("Índice alfabético", Target::AlphabeticalIndex, fields, tab));
        }
        let chosen = match self.view() {
            Some(View::Word(v)) => v.copy(),
            _ => String::new(),
        };
        let chosen: String = chosen.lines().next().unwrap_or("").trim().chars().take(200).collect();
        let fields = vec![("Entrada", Value::Text(TextField::new(&chosen))), ("Subentrada (opcional)", Value::Text(TextField::new("")))];
        self.open_layout_dialog(Dialog::new("Entrada de índice", Target::IndexEntry, fields, tab));
    }

    pub(super) fn accept_index(&mut self, d: &Dialog, index: bool) -> Result<(), String> {
        if !index {
            let (main, sub) = (d.text(0), d.text(1));
            if main.trim().is_empty() {
                return Err(crate::lang::tr("Escribe el texto de la entrada").into());
            }
            self.edit_word(|e, s| e.insert_index_entry(s, &main, &sub));
            return Ok(());
        }
        let (title, letters) = (d.text(0), d.is_checked(1));
        self.in_word(|v, f| {
            let mapping = v.paragraph_pages();
            v.edit(f, |e, s| e.insert_alphabetical_index(s, &title, letters, &|p| mapping.get(&p).copied()))?;
            // With the index in, pages move: update it with the pages as they are now.
            let mapping = v.paragraph_pages();
            let before = v.editor().map(|e| e.undo_step_count());
            v.edit(f, |e, s| e.insert_alphabetical_index(s, &title, letters, &|p| mapping.get(&p).copied()))?;
            if let Some(e) = v.editor_mut().filter(|e| Some(e.undo_step_count()) != before) {
                e.merge_undo_steps();
            }
            Ok(())
        });
        Ok(())
    }
}

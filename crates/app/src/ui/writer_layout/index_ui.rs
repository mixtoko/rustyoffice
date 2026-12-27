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
            let now = match self.view() {
                Some(View::Word(v)) => v.editor().and_then(|e| Some((e.alphabetical_index_title(), e.alphabetical_index_letters()?))),
                _ => None,
            };
            // What the index there is has now, not to undo it on accepting.
            let (title, letters) = now.map_or_else(|| (crate::lang::tr("Índice alfabético").to_string(), true), |(t, l)| (t.unwrap_or_default(), l));
            let fields = vec![("Título", Value::Text(TextField::new(&title))), ("Separadores alfabéticos", Value::Check(letters))];
            return self.open_layout_dialog(Dialog::new("Índice alfabético", Target::AlphabeticalIndex, fields, tab));
        }
        let chosen = match self.view() {
            Some(View::Word(v)) => v.copy(),
            _ => String::new(),
        };
        let chosen: String = chosen.lines().next().unwrap_or("").trim().chars().take(200).collect();
        let mut fields = vec![(crate::lang::trc("índice", "Entrada"), Value::Text(TextField::new(&chosen))), ("Subentrada (opcional)", Value::Text(TextField::new("")))];
        if !chosen.is_empty() {
            fields.push(("En todos los párrafos que dicen lo seleccionado", Value::Check(false)));
        }
        self.open_layout_dialog(Dialog::new("Entrada de índice", Target::IndexEntry(chosen), fields, tab));
    }

    pub(super) fn accept_index(&mut self, d: &Dialog, index: bool) -> Result<(), String> {
        if !index {
            let (main, sub) = (d.text(0), d.text(1));
            if main.trim().is_empty() {
                return Err(crate::lang::tr("Escribe el texto de la entrada").into());
            }
            let Target::IndexEntry(chosen) = &d.para else { return Ok(()) };
            if !d.is_checked(2) {
                self.edit_word(|e, s| e.insert_index_entry(s, &main, &sub));
                return Ok(());
            }
            let mut n = 0;
            let mut mark = |e: &mut Editor, s| e.insert_index_entries(s, chosen, &main, &sub).map(|(s, k)| {
                n = k;
                s
            });
            self.edit_word(&mut mark);
            self.notify(if n == 0 { crate::lang::tr("Ya estaba marcado en todos").to_string() } else if n == 1 { crate::lang::tr("Marcado en 1 párrafo").to_string() } else { trf!("Marcado en {} párrafos", n) });
            return Ok(());
        }
        let (title, letters) = (d.text(0), d.is_checked(1));
        self.edit_with_pages(|e, s, page| Ok((e.insert_alphabetical_index(s, &title, letters, page)?, ())));
        Ok(())
    }
}

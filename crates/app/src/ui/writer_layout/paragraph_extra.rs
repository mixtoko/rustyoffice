//! Paragraph options beyond the paragraph dialog: numbering of lists and captions.
use super::dialog::{Dialog, Target, Value};
use super::*;

/// List options for the context menu, when the paragraph at the cursor is in a numbered list.
pub(in crate::ui) fn list_options(e: &document::edit::Editor, s: document::edit::Selection) -> Vec<crate::ui::bar::Choice> {
    let numbered = e.paragraph(s.1.p).is_some_and(|p| p.prop.num.is_some_and(|n| n.0 > 0) && p.mark.as_ref().is_some_and(|m| m.text.chars().any(|c| c.is_alphanumeric())));
    if !numbered {
        return vec![];
    }
    let op = crate::ui::bar::op;
    vec![
        op("Reiniciar la numeración", "", Action::WriterLayout(Am::RestartList)),
        op("Seguir la numeración anterior", "", Action::WriterLayout(Am::ContinueList)),
        op("Empezar la numeración en…", "", Action::WriterLayout(Am::StartList)),
    ]
}

impl App {
    pub(super) fn list_cmd(&mut self, a: Am) {
        match a {
            Am::RestartList => self.edit_word(|e, s| e.restart_list(s, Some(1))),
            Am::ContinueList => self.edit_word(|e, s| e.restart_list(s, None)),
            _ => {
                let tab = self.layout_tab();
                let d = Dialog::new("Empezar la numeración en", Target::StartList, vec![("Número", Value::Text(TextField::new("1")))], tab);
                self.open_layout_dialog(d);
            }
        }
    }
    pub(super) fn accept_start_list(&mut self, d: &Dialog) -> Result<(), String> {
        let n = d.text(0).trim().parse::<u32>().ok().filter(|n| *n <= 99_999).ok_or("El número va de 0 a 99999")?;
        self.edit_word(|e, s| e.restart_list(s, Some(n)));
        Ok(())
    }
}

/// Caption labels, as LibreOffice and Word offer them.
const CAPTION_LABELS: [&str; 4] = ["Ilustración", "Tabla", "Ecuación", "Dibujo"];

impl App {
    /// The caption dialog, or the table of figures one.
    pub(super) fn caption_dialog(&mut self, index: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        // The caption of a table goes above it: a long one ends some pages further on.
        // That of a picture or a chart goes with it, also inside a cell.
        let object = !index && self.refreshed_selection().is_some();
        let in_table = !index && !object && self.vw_layout().is_some_and(|v| v.current_selection().zip(v.editor()).is_some_and(|(s, e)| e.in_table(s.1.p)));
        let mut fields = vec![("Etiqueta", Value::Choose(in_table as usize, CAPTION_LABELS.iter().map(|s| s.to_string()).collect()))];
        if !index {
            fields.push(("Texto", Value::Text(TextField::new(""))));
            fields.push(("Posición", Value::Choose(in_table as usize, vec!["Debajo".into(), "Encima".into()])));
        }
        let tab = self.layout_tab();
        let mut d = Dialog::new(if index { "Índice de ilustraciones" } else { "Leyenda" }, Target::Legend(index), fields, tab);
        d.focus = if index { 0 } else { 1 };
        self.open_layout_dialog(d);
    }

    pub(super) fn accept_caption(&mut self, d: &Dialog, index: bool) -> Result<(), String> {
        let tag = crate::lang::tr(CAPTION_LABELS[d.selected(0).min(CAPTION_LABELS.len() - 1)]).to_string();
        if !index {
            let text = d.text(1);
            let above = d.selected(2) == 1;
            match self.refreshed_selection() {
                Some(o) => self.edit_word(|e, s| e.insert_object_caption(s, o.position.p, &tag, &text, above)),
                None => self.edit_word(|e, s| if above { e.insert_caption_above(s, &tag, &text) } else { e.insert_caption(s, &tag, &text) }),
            }
            return Ok(());
        }
        let title = crate::lang::tr("Índice de ilustraciones").to_string();
        self.edit_with_pages(|e, s, page| Ok((e.insert_table_of_figures(s, &tag, &title, page)?, ())));
        Ok(())
    }
}

//! Paragraph options beyond the paragraph dialog: numbering of lists and captions.
use super::dialog::{Dialog, Target, Value};
use super::*;
use document::edit::CaptionLook;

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
const CAPTION_NUMBERS: [(&str, &str); 5] = [("1 2 3", "decimal"), ("a b c", "lowerLetter"), ("A B C", "upperLetter"), ("i ii iii", "lowerRoman"), ("I II III", "upperRoman")];

impl App {
    /// The labels to choose from: the usual ones and those of the document, with the look of theirs.
    fn caption_labels(&mut self) -> Vec<(String, Option<CaptionLook>)> {
        let mut v: Vec<(String, Option<CaptionLook>)> = CAPTION_LABELS.iter().map(|s| (crate::lang::tr(s).to_string(), None)).collect();
        for (label, look) in self.vw_layout().and_then(|v| v.with_editor(|e| e.caption_labels())).unwrap_or_default() {
            match v.iter_mut().find(|x| x.0 == label) {
                Some(x) => x.1 = Some(look),
                None => v.push((label, Some(look))),
            }
        }
        v
    }
    /// The caption dialog, or the table of figures one.
    pub(super) fn caption_dialog(&mut self, index: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        // The caption of a table goes above it: a long one ends some pages further on.
        // That of a picture or a chart goes with it, also inside a cell.
        let object = !index && self.refreshed_selection().is_some();
        let in_table = !index && !object && self.vw_layout().is_some_and(|v| v.current_selection().zip(v.editor()).is_some_and(|(s, e)| e.in_table(s.1.p)));
        let labels = self.caption_labels();
        // Written as those there are of the same label, or else as any other.
        let look = labels[in_table as usize].1.clone().or_else(|| labels.iter().find_map(|l| l.1.clone())).unwrap_or_default();
        // The table is of something there is.
        let label = if index { labels.iter().position(|l| l.1.is_some()).unwrap_or(0) } else { in_table as usize };
        let mut fields = vec![("Etiqueta", Value::Choose(label, labels.into_iter().map(|l| l.0).collect()))];
        if !index {
            let number = CAPTION_NUMBERS.iter().position(|n| n.1 == look.format).unwrap_or(0);
            fields.push(("Texto", Value::Text(TextField::new(""))));
            fields.push(("Posición", Value::Choose(in_table as usize, vec!["Debajo".into(), "Encima".into()])));
            fields.push(("Otra etiqueta", Value::Text(TextField::new(""))));
            fields.push(("Numeración", Value::Choose(number, CAPTION_NUMBERS.iter().map(|n| n.0.to_string()).collect())));
            fields.push(("Entre el número y el texto", Value::Text(TextField::new(&look.separator))));
            fields.push(("Número del capítulo delante, con", Value::Choose(CHAPTER_SIGNS.iter().position(|c| *c == look.chapter).unwrap_or(0), CHAPTER_SIGNS.iter().map(|c| c.map_or("(sin él)".into(), |c| format!("1{c}1"))).collect())));
        }
        let tab = self.layout_tab();
        let mut d = Dialog::new(if index { "Índice de ilustraciones" } else { "Leyenda" }, Target::Legend(index), fields, tab);
        d.focus = if index { 0 } else { 1 };
        self.open_layout_dialog(d);
    }

    pub(super) fn accept_caption(&mut self, d: &Dialog, index: bool) -> Result<(), String> {
        let mut labels = self.caption_labels();
        let mut tag = labels.swap_remove(d.selected(0).min(labels.len() - 1)).0;
        if !index {
            let own = d.text(3).trim().to_string();
            if !own.is_empty() {
                if own.chars().count() > 40 || !own.chars().any(char::is_alphanumeric) || own.ends_with(|c: char| c.is_ascii_digit()) {
                    return Err(crate::lang::tr("La etiqueta es una palabra o dos, sin número").into());
                }
                tag = own;
            }
            let text = d.text(1);
            let look = CaptionLook {
                format: CAPTION_NUMBERS[d.selected(4).min(CAPTION_NUMBERS.len() - 1)].1,
                chapter: CHAPTER_SIGNS[d.selected(6).min(CHAPTER_SIGNS.len() - 1)],
                separator: d.text(5),
                above: d.selected(2) == 1,
            };
            if look.chapter.is_some() && !self.vw_layout().and_then(|v| v.with_editor(|e| e.has_numbered_chapters())).unwrap_or(false) {
                return Err(crate::lang::tr("Los títulos de nivel 1 no están numerados: se numeran con «Numerar los títulos…»").into());
            }
            let object = self.refreshed_selection().map(|o| o.position.p);
            let before = self.vw_layout().and_then(|v| v.version());
            self.edit_word(|e, s| e.insert_caption_with(s, object, &tag, &text, &look));
            // The cursor is in the caption now: what is typed goes on there.
            if self.vw_layout().and_then(|v| v.version()) != before {
                self.writer_layout.deselect();
            }
            return Ok(());
        }
        let title = if tag == crate::lang::tr("Tabla") { crate::lang::tr("Índice de tablas") } else { crate::lang::tr("Índice de ilustraciones") }.to_string();
        self.edit_with_pages(|e, s, page| Ok((e.insert_table_of_figures(s, &tag, &title, page)?, ())));
        Ok(())
    }
}
/// Between the number of the chapter and that of the caption.
const CHAPTER_SIGNS: [Option<char>; 5] = [None, Some('-'), Some('.'), Some(':'), Some('–')];

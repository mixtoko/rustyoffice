//! Paragraph options beyond the paragraph dialog: line spacing as text, and tab stops.
use document::LineRule;

/// Line spacing as the paragraph dialog shows it: «1,5», «14 pt» (exact) or «mín 14 pt».
pub(in crate::ui) fn line_spacing_text(i: LineRule) -> String {
    let n = |v: f32| format!("{}", (v * 100.).round() / 100.).replace('.', ",");
    match i {
        LineRule::Multiple(m) => n(m),
        LineRule::Exact(p) => format!("{} pt", n(p)),
        LineRule::AtLeast(p) => format!("{} {} pt", crate::lang::tr("mín"), n(p)),
    }
}

/// Reads what [`line_spacing_text`] writes; also «≥ 14 pt» and «al menos 14 pt».
pub(in crate::ui) fn read_line_spacing(s: &str) -> Option<LineRule> {
    let s = s.trim().to_lowercase();
    let min_words = ["mín", "min", "≥", ">=", "al menos", "at least", crate::lang::tr("mín")];
    let (minimum, rest) = match min_words.iter().find(|p| s.starts_with(*p)) {
        Some(p) => (true, s[p.len()..].trim()),
        None => (false, s.as_str()),
    };
    let (pt, num) = match rest.strip_suffix("pt") {
        Some(r) => (true, r.trim()),
        None => (minimum, rest),
    };
    let v = num.replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.)?;
    Some(match (pt, minimum) {
        (false, _) => LineRule::Multiple(v.clamp(0.5, 10.)),
        (true, false) => LineRule::Exact(v.clamp(1., 1500.)),
        (true, true) => LineRule::AtLeast(v.clamp(1., 1500.)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_spacing_as_text() {
        for i in [LineRule::Multiple(1.15), LineRule::Exact(14.), LineRule::AtLeast(12.5)] {
            assert_eq!(read_line_spacing(&line_spacing_text(i)), Some(i));
        }
        assert_eq!(read_line_spacing("2"), Some(LineRule::Multiple(2.)));
        assert_eq!(read_line_spacing("≥ 18pt"), Some(LineRule::AtLeast(18.)));
        assert_eq!(read_line_spacing("al menos 18"), Some(LineRule::AtLeast(18.)));
        assert_eq!(read_line_spacing("abc"), None);
        assert_eq!(read_line_spacing("-3"), None);
    }
}

use super::dialog::{Dialog, Target, Value};
use super::*;
use document::{Align, TabStop};

const ALIGNMENTS: [&str; 4] = ["Izquierda", "Centro", "Derecha", "Decimal"];
const FILLS: [(&str, Option<char>); 4] = [("Ninguno", None), ("Puntos ......", Some('.')), ("Guiones ------", Some('-')), ("Raya ______", Some('_'))];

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

    /// The tab stops dialog of the paragraph at the cursor: adds or changes one stop.
    pub(super) fn tabs_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let tabs = match self.view() {
            Some(View::Word(v)) => v.current_selection().and_then(|s| v.editor().and_then(|e| e.paragraph(s.1.p)).map(|p| p.prop.tabs.clone())),
            _ => None,
        };
        let Some(tabs) = tabs else { return self.notify("Pon el cursor en el texto del documento") };
        let any = if tabs.is_empty() { crate::lang::tr("ninguna").to_string() } else { tabs.iter().map(|t| format!("{} cm", cm(t.pos))).collect::<Vec<_>>().join(" · ") };
        let fields = vec![
            ("Posición (cm)", Value::Text(TextField::new(""))),
            ("Alineación", Value::Choose(0, ALIGNMENTS.iter().map(|s| s.to_string()).collect())),
            ("Relleno", Value::Choose(0, FILLS.iter().map(|s| s.0.to_string()).collect())),
            ("Quitar las que hay", Value::Check(false)),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Tabulaciones", Target::TabStops(tabs), fields, tab);
        d.title = format!("{} ({}: {any})", crate::lang::tr("Tabulaciones"), crate::lang::tr("hay"));
        self.open_layout_dialog(d);
    }

    pub(super) fn accept_tab_stops(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::TabStops(before) = &d.para else { return Ok(()) };
        let mut v = if d.is_checked(3) { vec![] } else { before.clone() };
        let pos = d.text(0);
        if !pos.trim().is_empty() {
            let p = number(&pos).filter(|p| (0. ..=50.).contains(p)).ok_or("La posición va de 0 a 50 cm")? * CM;
            let k = d.selected(1).min(3);
            let t = TabStop { pos: p, kind: [Align::Left, Align::Center, Align::Right, Align::Right][k], decimal: k == 3, leader: FILLS[d.selected(2).min(3)].1 };
            v.retain(|x| (x.pos - p).abs() >= 0.5);
            v.push(t);
        } else if !d.is_checked(3) {
            return Err("Escribe la posición de la tabulación".into());
        }
        self.edit_word(|e, s| e.tab_stops(s, &v));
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
        let mut fields = vec![("Etiqueta", Value::Choose(0, CAPTION_LABELS.iter().map(|s| s.to_string()).collect()))];
        if !index {
            fields.push(("Texto", Value::Text(TextField::new(""))));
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
            self.edit_word(|e, s| e.insert_caption(s, &tag, &text));
            return Ok(());
        }
        let title = crate::lang::tr("Índice de ilustraciones").to_string();
        self.in_word(|v, f| {
            let mapping = v.paragraph_pages();
            v.edit(f, |e, s| e.insert_table_of_figures(s, &tag, &title, &|p| mapping.get(&p).copied()))?;
            // With the table in, pages move: update it with the pages as they are now.
            let mapping = v.paragraph_pages();
            let before = v.editor().map(|e| e.undo_step_count());
            v.edit(f, |e, s| e.insert_table_of_figures(s, &tag, &title, &|p| mapping.get(&p).copied()))?;
            if let Some(e) = v.editor_mut().filter(|e| Some(e.undo_step_count()) != before) {
                e.merge_undo_steps();
            }
            Ok(())
        });
        Ok(())
    }
}

//! Table > Formula, Table > Update Formulas, Table Properties, AutoFormat and splitting and
//! joining tables, in RustyWriter.
use super::dialog::{Dialog, Target, Value};
use super::*;

/// Number pictures offered for a formula: what the list shows and Word's picture.
const PICTURES: [(&str, &str); 6] = [("General", ""), ("0", "0"), ("0,00", "0.00"), ("#.##0", "#,##0"), ("#.##0,00", "#,##0.00"), ("#.##0,00 €", "#,##0.00 €")];

impl App {
    pub(in crate::ui) fn table_tool_options() -> Vec<bar::Choice> {
        vec![
            rule(),
            op("Fórmula…", "", Action::WriterLayout(Am::TableFormula)),
            op("Actualizar fórmulas", "", Action::WriterLayout(Am::UpdateFormulas)),
        ]
    }

    pub(super) fn table_tool_cmd(&mut self, a: Am) {
        match a {
            Am::TableFormula => self.formula_dialog(),
            Am::UpdateFormulas => {
                let mut n = 0;
                self.edit_word(|e, s| {
                    let (s, k) = e.update_table_formulas(s)?;
                    n = k;
                    Ok(s)
                });
                if n == 0 {
                    self.notify(crate::lang::tr("No hay fórmulas en las tablas"));
                }
            }
            _ => {}
        }
    }

    fn formula_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let Some(s) = v.current_selection() else { return };
        if !v.with_editor(|e| e.in_table(s.1.p)).unwrap_or(false) {
            return self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla"));
        }
        let fields = vec![
            ("Fórmula", Value::Text(TextField::new("=SUM(ABOVE)"))),
            ("Formato del número", Value::Choose(0, PICTURES.iter().map(|p| p.0.to_string()).collect())),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Fórmula", Target::TableFormula, fields, tab));
    }

    pub(super) fn accept_formula(&mut self, d: &Dialog) -> Result<(), String> {
        let f = d.text(0);
        if f.trim().trim_start_matches('=').trim().is_empty() {
            return Err(crate::lang::tr("Escribe la fórmula").into());
        }
        let pic = PICTURES[d.selected(1).min(PICTURES.len() - 1)].1;
        let pic = (!pic.is_empty()).then_some(pic);
        // A wrong formula leaves the dialog open with the reason.
        let check = match self.view() {
            Some(View::Word(v)) => v.current_selection().and_then(|s| v.with_editor(|e| e.formula_value(s.1, f.trim().trim_start_matches('='), pic)).map(|r| r.map(|_| ()))),
            _ => None,
        };
        if let Some(Err(e)) = check {
            return Err(e);
        }
        self.edit_word(|e, s| e.insert_table_formula(s, &f, pic));
        Ok(())
    }
}

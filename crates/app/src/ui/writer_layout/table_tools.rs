//! Table > Formula, Table > Update Formulas, Table Properties, AutoFormat and splitting and
//! joining tables, in RustyWriter.
use super::dialog::{Dialog, Target, Value};
use super::*;
use document::edit::{TableProps, TABLE_STYLES};
use document::Align;

/// Number pictures offered for a formula: what the list shows and Word's picture.
const PICTURES: [(&str, &str); 6] = [("General", ""), ("0", "0"), ("0,00", "0.00"), ("#.##0", "#,##0"), ("#.##0,00", "#,##0.00"), ("#.##0,00 €", "#,##0.00 €")];

impl App {
    pub(in crate::ui) fn table_tool_options() -> Vec<bar::Choice> {
        vec![
            rule(),
            op("Fórmula…", "", Action::WriterLayout(Am::TableFormula)),
            op("Actualizar fórmulas", "", Action::WriterLayout(Am::UpdateFormulas)),
            rule(),
            op("Bordes…", "", Action::WriterLayout(Am::TableBorders)),
            op("Ancho de columna y alto de fila…", "", Action::WriterLayout(Am::TableSize)),
            op("Distribuir columnas", "", Action::WriterLayout(Am::Distribute(true))),
            op("Distribuir filas", "", Action::WriterLayout(Am::Distribute(false))),
            op("Propiedades de la tabla…", "", Action::WriterLayout(Am::TableProps)),
            op("Autoformato de tabla…", "", Action::WriterLayout(Am::TableAutoFormat)),
            op("Dividir tabla", "", Action::WriterLayout(Am::SplitTable)),
            op("Unir con la tabla siguiente", "", Action::WriterLayout(Am::JoinTables)),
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
            Am::TableProps => self.table_props_dialog(),
            Am::TableAutoFormat => self.autoformat_dialog(),
            Am::SplitTable => self.edit_word(|e, s| e.split_table(s)),
            Am::JoinTables => self.edit_word(|e, s| e.join_tables(s)),
            _ => {}
        }
    }

    /// The table properties of the cursor's table, or a notice that there is none.
    fn cursor_table(&mut self) -> Option<TableProps> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        let Some(View::Word(v)) = self.view() else { return None };
        let s = v.current_selection()?;
        let p = v.with_editor(|e| e.table_props(s.1.p)).flatten();
        if p.is_none() {
            self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla"));
        }
        p
    }

    fn table_props_dialog(&mut self) {
        let Some(p) = self.cursor_table() else { return };
        let align = match p.align {
            Align::Center => 1,
            Align::Right => 2,
            _ => 0,
        };
        let fields = vec![
            ("Ancho (cm; vacío: automático)", Value::Text(TextField::new(&p.width.map(cm).unwrap_or_default()))),
            ("Alineación", Value::Choose(align, vec!["Izquierda".into(), "Centrada".into(), "Derecha".into()])),
            ("Sangría desde la izquierda (cm)", Value::Text(TextField::new(&cm(p.indent)))),
            ("Repetir la primera fila en cada página", Value::Check(p.header)),
            ("Permitir que las filas se partan entre páginas", Value::Check(p.rows_split)),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Propiedades de la tabla", Target::TableProps, fields, tab));
    }

    pub(super) fn accept_table_props(&mut self, d: &Dialog) -> Result<(), String> {
        let w = d.text(0);
        let width = match w.trim() {
            "" => None,
            t => Some(number(t).filter(|w| (0.5..=100.).contains(w)).ok_or(crate::lang::tr("El ancho va de 0,5 a 100 cm"))? * CM),
        };
        let indent = number(&d.text(2)).filter(|w| (-20. ..=50.).contains(w)).ok_or(crate::lang::tr("La sangría va de -20 a 50 cm"))? * CM;
        let align = [Align::Left, Align::Center, Align::Right][d.selected(1).min(2)];
        let p = TableProps { width, align, indent, header: d.is_checked(3), rows_split: d.is_checked(4) };
        self.edit_word(|e, s| e.set_table_props(s, &p));
        Ok(())
    }

    fn autoformat_dialog(&mut self) {
        if self.cursor_table().is_none() {
            return;
        }
        let fields = vec![("Estilo", Value::Choose(0, TABLE_STYLES.iter().map(|s| crate::lang::tr(s.name).to_string()).collect()))];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Autoformato de tabla", Target::TableAutoFormat, fields, tab));
    }

    pub(super) fn accept_autoformat(&mut self, d: &Dialog) -> Result<(), String> {
        let k = d.selected(0);
        self.edit_word(|e, s| e.autoformat_table(s, k));
        Ok(())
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

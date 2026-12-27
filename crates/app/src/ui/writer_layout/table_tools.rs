//! Table > Formula, Table > Update Formulas, Table Properties and splitting and
//! joining tables, in RustyWriter.
use super::dialog::{length, Dialog, Target, Value};
use super::*;
use document::edit::TableProps;
use document::Align;

/// Number pictures offered for a formula: what the list shows and Word's picture.
const PICTURES: [(&str, &str); 6] = [("General", ""), ("0", "0"), ("0,00", "0.00"), ("#.##0", "#,##0"), ("#.##0,00", "#,##0.00"), ("#.##0,00", "#,##0.00")];
/// They as the locale writes them, the last one with its currency.
fn pictures() -> Vec<(String, String)> {
    let c = ooxml::regional::current();
    let money = |s: &str, i: usize| match i {
        5 if c.currency_first => format!("{}{s}", c.currency),
        5 => format!("{s} {}", c.currency),
        _ => s.to_string(),
    };
    PICTURES.iter().enumerate().map(|(i, p)| (money(&crate::regional::sample(p.0), i), money(p.1, i))).collect()
}

/// The width of a table as a share of the text, with a decimal if it has one.
fn share_text(k: f32) -> String {
    crate::regional::decimal(crate::regional::percent((k * 1000.).round() / 10.))
}

impl App {
    pub(in crate::ui) fn table_tool_options() -> Vec<bar::Choice> {
        vec![
            rule(),
            op("Fórmula…", "", Action::WriterLayout(Am::TableFormula)),
            op("Actualizar fórmulas", "", Action::WriterLayout(Am::UpdateFormulas)),
            rule(),
            op("Bordes…", "", Action::WriterLayout(Am::TableBorders)),
            op("Márgenes de las celdas…", "", Action::WriterLayout(Am::CellMargins)),
            op("Ancho de columna y alto de fila…", "", Action::WriterLayout(Am::TableSize)),
            op("Distribuir columnas", "", Action::WriterLayout(Am::Distribute(true))),
            op("Distribuir filas", "", Action::WriterLayout(Am::Distribute(false))),
            op("Propiedades de la tabla…", "", Action::WriterLayout(Am::TableProps)),
            op("Estilo de tabla…", "", Action::WriterLayout(Am::TableAutoFormat)),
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
            Am::TableNumbers => {
                let on = self.recognizes_numbers() != Some(true);
                self.edit_word(|e, s| e.recognize_numbers(s, on));
            }
            Am::TableProps => self.table_props_dialog(),
            Am::TableAutoFormat => self.open_table_look(),
            Am::SplitTable => self.edit_word(|e, s| e.split_table(s)),
            Am::JoinTables => self.edit_word(|e, s| e.join_tables(s)),
            _ => {}
        }
    }

    /// Whether the table of the cursor recognizes numbers, if it is in one.
    pub(in crate::ui) fn recognizes_numbers(&mut self) -> Option<bool> {
        let Some(View::Word(v)) = self.view() else { return None };
        let p = v.current_selection()?.1.p;
        v.with_editor(|e| e.recognizes_numbers(p)).flatten()
    }
    /// The number typed in a cell that was left; with `all`, also in the one the cursor is in.
    pub(in crate::ui) fn number_left(&mut self, all: bool) {
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let Some(now) = v.cursor_pos() else { return };
        let left = v.editor_mut().and_then(|e| e.left_after_typing(if all { 0 } else { now.p }));
        if let Some(p) = left {
            self.edit_word(|e, s| {
                let s = e.recognize_number(s, p)?;
                let end = |t: document::edit::TextPos| document::edit::TextPos { i: t.i.min(e.len(t.p)), ..t };
                Ok((end(s.0), end(s.1)))
            });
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
        let mut fields = vec![
            ("Ancho (cm o %; vacío: automático)", p.share.map_or_else(|| length(p.width), |k| Value::Text(TextField::new(&share_text(k))))),
            ("Alineación", Value::Choose(align, vec!["Izquierda".into(), "Centrada".into(), "Derecha".into()])),
            ("Sangría desde la izquierda (cm)", length(p.indent)),
            ("Filas de título, que se repiten en cada página", Value::Text(TextField::new(&p.header.to_string()))),
            ("Permitir que las filas se partan entre páginas", Value::Check(p.rows_split)),
            ("Toda la tabla en una página, si cabe", Value::Check(p.whole)),
            ("Junto al párrafo siguiente", Value::Check(p.with_next)),
        ];
        fields.extend(super::float_table::fields(&p));
        let tab = self.layout_tab();
        let mut d = Dialog::new("Propiedades de la tabla", Target::TableProps, fields, tab);
        d.lines = super::float_table::lines();
        self.open_layout_dialog(d);
    }

    pub(super) fn accept_table_props(&mut self, d: &Dialog) -> Result<(), String> {
        let was = self.cursor_table();
        let typed = d.text(0);
        // What is not touched stays exactly as it was, also out of what can be typed.
        let share = match typed.trim().strip_suffix('%') {
            _ if was.as_ref().and_then(|w| w.share).is_some_and(|k| share_text(k) == typed.trim()) => was.as_ref().and_then(|w| w.share),
            Some(n) => Some(n.trim().replace(',', ".").parse::<f32>().ok().filter(|n| (1. ..=100.).contains(n)).ok_or_else(|| crate::lang::tr("El ancho va del 1 al 100 %"))? / 100.),
            None => None,
        };
        let width = if typed.trim().is_empty() || share.is_some() { None } else { Some(d.length(0, 0.5 * CM..=100. * CM)?) };
        let header = d.text(3).trim().parse::<u32>().ok().filter(|n| *n <= 100 || was.as_ref().is_some_and(|w| w.header == *n)).ok_or_else(|| crate::lang::tr("Las filas de título van de 0 a 100"))?;
        let indent = d.length(2, -20. * CM..=50. * CM)?;
        let align = [Align::Left, Align::Center, Align::Right][d.selected(1).min(2)];
        let p = TableProps { width, share, align, indent, header, rows_split: d.is_checked(4), whole: d.is_checked(5), with_next: d.is_checked(6), float: super::float_table::chosen(d)? };
        self.edit_word(|e, s| e.set_table_props(s, &p));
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
        let total = v.with_editor(|e| e.usual_total(s.1)).unwrap_or("=SUM(ABOVE)");
        let fields = vec![
            ("Fórmula", Value::Text(TextField::new(total))),
            ("Formato del número", Value::Choose(0, pictures().into_iter().map(|p| p.0).collect())),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Fórmula", Target::TableFormula, fields, tab));
    }

    pub(super) fn accept_formula(&mut self, d: &Dialog) -> Result<(), String> {
        let f = d.text(0);
        if f.trim().trim_start_matches('=').trim().is_empty() {
            return Err(crate::lang::tr("Escribe la fórmula").into());
        }
        let pic = pictures().swap_remove(d.selected(1).min(PICTURES.len() - 1)).1;
        let pic = (!pic.is_empty()).then_some(pic.as_str());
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

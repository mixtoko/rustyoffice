//! Exact column widths and row heights, sharing them out, and borders side by side.
use super::dialog::{chosen_color, pick_color, Dialog, Target, Value};
use super::*;
use document::edit::{CellLine, LineKind, Sides};

const NONE: Sides = Sides { top: false, bottom: false, left: false, right: false, rows: false, columns: false };
const SIDES: [(&str, Sides); 9] = [
    ("Todos", Sides { top: true, bottom: true, left: true, right: true, rows: true, columns: true }),
    ("Contorno", Sides { top: true, bottom: true, left: true, right: true, ..NONE }),
    ("Interiores", Sides { rows: true, columns: true, ..NONE }),
    ("Arriba", Sides { top: true, ..NONE }),
    ("Abajo", Sides { bottom: true, ..NONE }),
    ("Izquierda", Sides { left: true, ..NONE }),
    ("Derecha", Sides { right: true, ..NONE }),
    ("Entre las filas", Sides { rows: true, ..NONE }),
    ("Entre las columnas", Sides { columns: true, ..NONE }),
];
const LINES: [(&str, Option<LineKind>); 5] = [("Sencilla", Some(LineKind::Single)), ("Doble", Some(LineKind::Double)), ("Discontinua", Some(LineKind::Dashed)), ("De puntos", Some(LineKind::Dotted)), ("Sin línea", None)];
const THICKNESS: [&str; 7] = ["0,25", "0,5", "0,75", "1", "1,5", "2,25", "3"];

impl App {
    /// The selection in a table, with the widths of its columns and the mean height of its rows
    /// as they are shown.
    fn table_measures(&mut self) -> Option<(Selection, Vec<f32>, f32)> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        let r = self.vw_layout().and_then(|v| {
            let s = v.current_selection()?;
            let (w, h) = v.table_measures(s.1.p)?;
            Some((s, w, h))
        });
        if r.is_none() {
            self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla"));
        }
        r
    }
    pub(super) fn table_size_cmd(&mut self, a: Am) {
        let Some((s, widths, height)) = self.table_measures() else { return };
        let tab = self.layout_tab();
        match a {
            Am::Distribute(true) => self.edit_word(|e, s| e.distribute_columns(s, &widths)),
            Am::Distribute(false) => {
                let all = s.0 == s.1;
                self.edit_word(|e, s| e.set_rows_height(s, all, Some((height, false))));
            }
            Am::TableBorders => {
                let fields = vec![
                    ("Lados", Value::Choose(0, SIDES.iter().map(|x| x.0.to_string()).collect())),
                    ("Línea", Value::Choose(0, LINES.iter().map(|x| x.0.to_string()).collect())),
                    ("Grosor (puntos)", Value::Choose(1, THICKNESS.iter().map(|x| x.to_string()).collect())),
                    ("Color", pick_color(Some(0))),
                ];
                self.open_layout_dialog(Dialog::new("Bordes", Target::TableBorders, fields, tab));
            }
            _ => {
                let (of, row) = self.vw_layout().and_then(|v| v.editor()).map(|e| (e.grid_columns_of(s.1.p), e.row_height(s.1.p))).unwrap_or_default();
                let (g, n) = of.unwrap_or((0, 1));
                let width = cm(widths.iter().skip(g).take(n).sum());
                let own = row.map(|r| cm(r.0)).unwrap_or_default();
                let fields = vec![
                    ("Ancho de la columna (cm)", Value::Text(TextField::new(&width))),
                    ("Alto de la fila (cm; vacío: el del texto)", Value::Text(TextField::new(&own))),
                    ("Alto exacto", Value::Check(row.is_some_and(|r| r.1))),
                    ("El alto, en todas las filas", Value::Check(false)),
                ];
                self.open_layout_dialog(Dialog::new("Ancho de columna y alto de fila", Target::TableSize(width, own), fields, tab));
            }
        }
    }
    pub(super) fn accept_table_size(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::TableSize(width, height) = &d.para else { return Ok(()) };
        let measure = |i: usize| number(&d.text(i)).filter(|w| (0.1..=50.).contains(w)).map(|w| w * CM).ok_or_else(|| crate::lang::tr("Las medidas van de 0,1 a 50 cm").to_string());
        let w = if d.text(0) == *width { None } else { Some(measure(0)?) };
        let empty = d.text(1).trim().is_empty();
        let h = if empty { None } else { Some((measure(1)?, d.is_checked(2))) };
        let all = d.is_checked(3);
        let same = empty && height.is_empty() && !all;
        let Some((_, widths, _)) = self.table_measures() else { return Ok(()) };
        self.edit_word(|e, s| {
            e.as_one(|e| {
                if let Some(w) = w {
                    e.set_columns_width(s, &widths, w)?;
                }
                if !same {
                    e.set_rows_height(s, all, h)?;
                }
                Ok(s)
            })
        });
        Ok(())
    }
    pub(super) fn accept_table_borders(&mut self, d: &Dialog) -> Result<(), String> {
        let sides = SIDES[d.selected(0).min(SIDES.len() - 1)].1;
        let kind = LINES[d.selected(1).min(LINES.len() - 1)].1;
        let width = number(THICKNESS[d.selected(2).min(THICKNESS.len() - 1)]).unwrap_or(0.5);
        let color = chosen_color(&d.fields[3].1, Some(0)).unwrap_or(0);
        self.edit_word(|e, s| e.cell_borders(s, sides, kind.map(|kind| CellLine { kind, width, color })));
        Ok(())
    }
}

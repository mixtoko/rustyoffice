//! Exact column widths and row heights, sharing them out, and borders side by side.
use super::dialog::{length, chosen_color, pick_color, Dialog, Target, Value};
use super::*;
use document::BorderStyle;
use document::edit::{CellLine, LineKind, Sides, TablePart};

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
                // As the cell of the cursor is, so that the rest of the table can be made the same.
                let cell = self.vw_layout().and_then(|v| v.editor()).and_then(|e| e.cell_text(s.1.p));
                // One figure for the four sides; each its own, in the dialog of the margins.
                let room = cell.as_ref().map(|c| c.margin).filter(|m| m.iter().all(|v| (v - m[0]).abs() < 0.05)).map(|m| m[0]);
                let now = cell.and_then(|c| c.borders.into_iter().flatten().next());
                let kind = now.map_or(LineKind::Single, |l| match l.style {
                    BorderStyle::Simple => LineKind::Single,
                    BorderStyle::Double => LineKind::Double,
                    BorderStyle::Dashed => LineKind::Dashed,
                    BorderStyle::Points => LineKind::Dotted,
                });
                let line = LINES.iter().position(|x| x.1 == Some(kind)).unwrap_or(0);
                let far = |t: &str| (number(t).unwrap_or(0.) - now.map_or(0.5, |l| l.thickness)).abs();
                let width = (0..THICKNESS.len()).min_by(|a, b| far(THICKNESS[*a]).total_cmp(&far(THICKNESS[*b]))).unwrap_or(1);
                let fields = vec![
                    ("Lados", Value::Choose(0, SIDES.iter().map(|x| x.0.to_string()).collect())),
                    ("Línea", Value::Choose(line, LINES.iter().map(|x| x.0.to_string()).collect())),
                    ("Grosor (puntos)", Value::Choose(width, THICKNESS.iter().map(|x| crate::regional::sample(x)).collect())),
                    ("Color", pick_color(Some(now.map_or(0, |l| l.color)))),
                    ("En toda la tabla", Value::Check(s.0 == s.1)),
                    ("Del borde al texto (cm; vacío: como está)", length(room)),
                ];
                self.open_layout_dialog(Dialog::new("Bordes", Target::TableBorders, fields, tab));
            }
            _ => {
                let (of, row) = self.vw_layout().and_then(|v| v.editor()).map(|e| (e.grid_columns_of(s.1.p), e.row_height(s.1.p))).unwrap_or_default();
                let (g, n) = of.unwrap_or((0, 1));
                let width = widths.iter().skip(g).take(n).sum::<f32>();
                let own = row.map(|r| r.0);
                let fields = vec![
                    ("Ancho de la columna (cm)", length(width)),
                    ("Alto de la fila (cm; vacío: el del texto)", length(own)),
                    ("Alto exacto", Value::Check(row.is_some_and(|r| r.1))),
                    ("El alto, en todas las filas", Value::Check(false)),
                ];
                self.open_layout_dialog(Dialog::new("Ancho de columna y alto de fila", Target::TableSize(cm(width), own.map(cm).unwrap_or_default()), fields, tab));
            }
        }
    }
    pub(super) fn accept_table_size(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::TableSize(width, height) = &d.para else { return Ok(()) };
        let measure = |i: usize| d.length(i, 0.1 * CM..=50. * CM);
        let w = if d.text(0) == *width { None } else { Some(measure(0)?) };
        let empty = d.text(1).trim().is_empty();
        let h = if empty { None } else { Some((measure(1)?, d.is_checked(2))) };
        let all = d.is_checked(3);
        // The rows chosen may have others: that of the one shown does not go to them unless it is touched.
        let same = empty && height.is_empty() && !all || (1..4).all(|i| d.is_same(i));
        if empty && d.is_checked(2) && !d.is_same(2) {
            return Err(crate::lang::tr("Escribe el alto de la fila").into());
        }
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
        // It is kept, but a table goes no further than the text of the page.
        if let Some(w) = w {
            let shown = self.vw_layout().and_then(|v| {
                let p = v.current_selection()?.1.p;
                let (g, n) = v.editor()?.grid_columns_of(p)?;
                Some(v.table_measures(p)?.0.iter().skip(g).take(n).sum::<f32>())
            });
            if let Some(shown) = shown.filter(|x| *x < w - 1.) {
                self.notify(trf!("La columna no cabe entera en la página: se ve de {} cm", cm(shown)));
            }
        }
        Ok(())
    }
    pub(super) fn accept_table_borders(&mut self, d: &Dialog) -> Result<(), String> {
        let sides = SIDES[d.selected(0).min(SIDES.len() - 1)].1;
        let kind = LINES[d.selected(1).min(LINES.len() - 1)].1;
        let width = number(THICKNESS[d.selected(2).min(THICKNESS.len() - 1)]).unwrap_or(0.5);
        let color = chosen_color(&d.fields[3].1, Some(0)).unwrap_or(0);
        let all = d.is_checked(4);
        let touched = matches!(&d.fields[5].1, Value::Length(c, shown, _) if c.text.trim() != shown.as_str() && !c.text.trim().is_empty());
        let room = if touched { Some(d.length(5, 0. ..=document::edit::MAX_CELL_MARGIN)?) } else { None };
        self.edit_word(|e, s| {
            e.as_one(|e| {
                let cells = if all { e.select_cells(s.1.p, TablePart::Table)? } else { s };
                e.cell_borders(cells, sides, kind.map(|kind| CellLine { kind, width, color }))?;
                if let Some(m) = room {
                    e.set_cell_margins(cells, [m; 4], all)?;
                }
                Ok(s)
            })
        });
        Ok(())
    }
}

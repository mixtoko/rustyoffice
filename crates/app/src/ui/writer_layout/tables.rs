//! Tables: more options in their menu, cell properties, sorting, converting, and column widths
//! by dragging their edges.
use super::dialog::{Dialog, Target, Value, COLORS};
use super::*;
use crate::word_view::ColumnBorder;
use document::edit::{CellBorders, CellProps};
use document::Vertical;

/// A column edge being dragged.
pub(super) struct Column {
    tab: u64,
    b: ColumnBorder,
    x: f32,
}
/// Narrowest column a drag leaves, in points.
const MINIMA: f32 = 14.;

/// New widths after moving edge `k` by `dx` points: the columns on both sides share the change,
/// the last edge makes the table wider or narrower.
pub(super) fn new_widths(borders: &[f32], k: usize, dx: f32) -> Vec<f32> {
    let mut w: Vec<f32> = borders.windows(2).map(|p| p[1] - p[0]).collect();
    if k == 0 || k > w.len() {
        return w;
    }
    if k == w.len() {
        w[k - 1] = (w[k - 1] + dx).max(MINIMA);
    } else {
        // One that is narrower already does not have to grow, but it does not lose any more.
        let d = dx.clamp((MINIMA - w[k - 1]).min(0.), (w[k] - MINIMA).max(0.));
        w[k - 1] += d;
        w[k] -= d;
    }
    w
}

/// What goes between the cells of a table made text, in the order it is looked for.
const SEPARATORS: [(&str, &str); 3] = [("Tabulador", "\t"), ("Punto y coma", ";"), ("Coma", ",")];

impl App {
    pub(in crate::ui) fn layout_table_options() -> Vec<bar::Choice> {
        vec![
            rule(),
            op("Insertar fila encima", "", Action::WriterLayout(Am::TableBefore(false))),
            op("Insertar columna a la izquierda", "", Action::WriterLayout(Am::TableBefore(true))),
        ]
        .into_iter()
        .chain(Self::select_options())
        .chain([
            op("Combinar celdas", "", Action::WriterLayout(Am::Merge)),
            op("Dividir celda…", "", Action::WriterLayout(Am::Divide)),
            op("Propiedades de celda ▸", "", Action::WriterLayout(Am::CellsMenu)),
            op("Color de fondo de la celda…", "", Action::WriterLayout(Am::ShadeMenu)),
            op("Ordenar filas…", "", Action::WriterLayout(Am::Sort)),
            op("Convertir tabla en texto…", "", Action::WriterLayout(Am::TableToText)),
        ])
        .chain(Self::table_tool_options())
        .chain([op("Insertar leyenda…", "", Action::WriterLayout(Am::Legend))])
        .collect()
    }
    /// Asks what separates the cells: at first, what the chosen text has.
    fn convert_dialog(&mut self, to_table: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let Some(s) = v.current_selection() else { return };
        if !to_table && !v.with_editor(|e| e.in_table(s.1.p)).unwrap_or(false) {
            return self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla"));
        }
        let mut k = 0;
        if to_table {
            let line = v.with_editor(|e| [s.0.p, s.1.p].map(|p| e.logical(p)).concat()).unwrap_or_default();
            k = SEPARATORS.iter().position(|x| line.contains(x.1)).unwrap_or(0);
        }
        let mut names: Vec<String> = SEPARATORS.iter().map(|x| x.0.to_string()).collect();
        names.push(if to_table { "Otro" } else { "Un párrafo por celda" }.into());
        if !to_table {
            names.push("Otro".into());
        }
        let mut fields = vec![("Separación entre celdas", Value::Choose(k, names)), ("Otra separación", Value::Text(TextField::new("")))];
        if to_table {
            fields.push(("La primera fila son los títulos", Value::Check(false)));
        }
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new(if to_table { "Convertir texto en tabla" } else { "Convertir tabla en texto" }, Target::Convert(to_table), fields, tab));
    }
    pub(super) fn accept_convert(&mut self, d: &Dialog, to_table: bool) -> Result<(), String> {
        let own = d.text(1);
        let sign = match SEPARATORS.get(d.selected(0)) {
            // What is written wins: there is no need to choose «Other» too.
            _ if !own.is_empty() => own,
            Some(x) => x.1.into(),
            None if !to_table && d.selected(0) == SEPARATORS.len() => "\n".into(),
            None => return Err(crate::lang::tr("Escribe la separación").into()),
        };
        if to_table {
            let header = d.is_checked(2);
            self.edit_word(|e, s| e.text_to_table(s, &sign, header));
        } else {
            self.edit_word(|e, s| e.table_to_text(s.1, &sign));
        }
        Ok(())
    }
    pub(super) fn layout_table_cmd(&mut self, a: Am) {
        match a {
            Am::TableBefore(column) => self.edit_word(|e, s| e.table_before(s.1, column)),
            Am::Merge => self.edit_word(|e, s| e.merge_cells(s)),
            Am::Divide => self.split_dialog(),
            Am::TableToText | Am::TextToTable => self.convert_dialog(a == Am::TextToTable),
            Am::CellsMenu => {
                let row = self.vw_layout().and_then(|v| v.with_editor(|e| v.cursor_pos().and_then(|s| e.table_row(s.p))).flatten());
                let (header, whole) = row.unwrap_or_default();
                let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
                let mut v = vec![
                    op("Bordes: todos", "", Action::WriterLayout(Am::Cells(0, 0))),
                    op("Bordes: solo el contorno", "", Action::WriterLayout(Am::Cells(0, 1))),
                    op("Bordes: ninguno", "", Action::WriterLayout(Am::Cells(0, 2))),
                    rule(),
                    op("Alinear arriba", "", Action::WriterLayout(Am::Cells(1, 0))),
                    op("Alinear al centro", "", Action::WriterLayout(Am::Cells(1, 1))),
                    op("Alinear abajo", "", Action::WriterLayout(Am::Cells(1, 2))),
                    rule(),
                ];
                let turn = self.vw_layout().and_then(|v| v.with_editor(|e| v.cursor_pos().and_then(|s| e.cell_text(s.p))).flatten()).map_or(0, |c| c.turn);
                v.extend([(0, "Texto en horizontal"), (-1i8, "Texto girado hacia arriba"), (1, "Texto girado hacia abajo")].map(|(k, s)| op(mark(turn == k, s), "", Action::WriterLayout(Am::Cells(5, (k + 1) as u8)))));
                v.extend([rule(), op("Márgenes de las celdas…", "", Action::WriterLayout(Am::CellMargins)), rule()]);
                v.extend(COLORS.iter().enumerate().map(|(i, c)| op(trf!("Sombreado: {}", crate::lang::inside(c.0)), "", Action::WriterLayout(Am::Cells(2, i as u8)))));
                v.push(op("Sombreado: otro color…", "", Action::WriterLayout(Am::ShadeMenu)));
                v.extend([rule(), op(mark(header, "Repetir como cabecera en cada página"), "", Action::WriterLayout(Am::Cells(3, !header as u8))), op(mark(whole, "No partir la fila entre páginas"), "", Action::WriterLayout(Am::Cells(4, !whole as u8)))]);
                self.open_menu(self.mouse.0, self.mouse.1, v);
            }
            Am::ShadeMenu => {
                if let Err(e) = self.prepare_word() {
                    return self.notify(e);
                }
                let cell = self.vw_layout().and_then(|v| v.with_editor(|e| v.cursor_pos().and_then(|s| e.cell_text(s.p))).flatten());
                let Some(c) = cell else { return self.notify("Pon el cursor en una celda de una tabla") };
                let at = [self.menu_pos.0, self.menu_pos.1, 120., 0.];
                self.open_picker(picker::Kind::Color(true), picker::Target::Cells, at, &c.fill.map(picker::color_text).unwrap_or_default());
            }
            Am::Shade(c) => self.edit_word(|e, s| e.cell_props(s, &CellProps { shading: Some(c), ..Default::default() })),
            Am::Cells(5, v) => self.edit_word(|e, s| e.turn_cell_text(s, v.min(2) as i8 - 1)),
            Am::Cells(what, v) => {
                let mut p = CellProps::default();
                match what {
                    0 => p.borders = Some([CellBorders::All, CellBorders::Exterior, CellBorders::Nothing][v.min(2) as usize]),
                    1 => p.vertical = Some([Vertical::Top, Vertical::Center, Vertical::Bottom][v.min(2) as usize]),
                    2 => p.shading = COLORS.get(v as usize).map(|c| c.1),
                    3 => p.header = Some(v != 0),
                    _ => p.cant_split = Some(v != 0),
                }
                self.edit_word(|e, s| e.cell_props(s, &p));
            }
            Am::Sort => self.open_sort_text(true),
            _ => {}
        }
    }
    /// Two clicks on a column edge: the column before it is as wide as its text needs.
    pub(super) fn fit_column_at(&mut self, x: f32, y: f32) -> bool {
        let Some(b) = self.vw_layout().and_then(|v| v.column_border(x, y)) else { return false };
        if self.prepare_word().is_err() {
            return false;
        }
        self.writer_layout.column = None;
        let Some((widths, needed)) = self.vw_layout().and_then(|v| Some((v.table_measures(b.p)?.0, v.needed_widths(b.p)?))) else { return true };
        let at = document::edit::TextPos { p: b.p, i: 0 };
        self.edit_word(|e, s| {
            e.fit_some((at, at), (b.k - 1, b.k), &widths, &needed)?;
            Ok(s)
        });
        true
    }
    /// A click over a column or beside a row chooses it, as in the other suites.
    pub(super) fn table_side_click(&mut self, x: f32, y: f32, m: Mods) -> bool {
        if m != Mods::default() || self.vw_layout().is_none_or(|v| v.table_side(x, y).is_none()) {
            return false;
        }
        self.in_word(|v, _| {
            let (p, part) = v.table_side(x, y).ok_or("celda no válida")?;
            let s = v.editor().ok_or("sin editor")?.select_cells(p, part)?;
            v.go_to_pos(s);
            Ok(())
        });
        true
    }
    /// The button to put a row or a column where the mouse is comes or goes.
    pub(in crate::ui) fn table_gap_move(&mut self, x: f32, y: f32) -> bool {
        let free = self.is_word_layout() && self.dnd == Drag::No && !self.modal() && self.area(x, y).is_none() && inside(self.content, x, y) && !self.draws_shape() && !self.is_reading();
        let now = if free { self.vw_layout().and_then(|v| v.table_gap(x, y)) } else { None };
        std::mem::replace(&mut self.writer_layout.gap, now) != now
    }
    pub(in crate::ui) fn over_table_gap(&self) -> bool {
        self.writer_layout.gap.is_some()
    }
    pub(super) fn table_gap_click(&mut self, x: f32, y: f32, m: Mods) -> bool {
        if m != Mods::default() {
            return false;
        }
        let Some(g) = self.vw_layout().and_then(|v| v.table_gap(x, y)) else { return false };
        self.writer_layout.gap = None;
        self.edit_word(|e, _| e.table(document::edit::TextPos { p: g.p, i: 0 }, g.column, false));
        true
    }
    pub(super) fn paint_table_gap(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(g) = self.writer_layout.gap else { return };
        let [x, y, w, h] = g.line;
        o.push(Command::Line { x0: x, y0: y, x1: x + w, y1: y + h, thickness: 2., color: t.accent, dash: render::Dash::Solid });
        let (cx, cy) = (g.at.0.round(), g.at.1.round());
        o.push(Command::Rect { x: cx - 8., y: cy - 8., w: 16., h: 16., color: t.accent });
        o.push(Command::Rect { x: cx - 5., y: cy - 1., w: 10., h: 2., color: 0xFFFFFF });
        o.push(Command::Rect { x: cx - 1., y: cy - 5., w: 2., h: 10., color: 0xFFFFFF });
        self.help = Some((if g.column { "Insertar columna a la derecha" } else { "Insertar fila debajo" }, cx + 8., cy + 8.));
        self.help_keys = "";
    }
    /// A press on a column edge starts dragging it. `true` if it was one.
    pub(super) fn column_click(&mut self, x: f32, y: f32) -> bool {
        let tab = self.layout_tab();
        let Some(b) = self.vw_layout().and_then(|v| v.column_border(x, y)) else { return false };
        if self.prepare_word().is_err() {
            return false;
        }
        self.writer_layout.column = Some(Column { tab, b, x });
        self.dnd = Drag::WriterLayout;
        true
    }
    pub(in crate::ui) fn cursor_layout(&self) -> Cursor {
        if let Some(c) = self.writer_layout.ruler.cursor() {
            return c;
        }
        if self.draws_shape() {
            return Cursor::Crosshair;
        }
        if self.writer_layout.column.is_some() { Cursor::ColResize } else { Cursor::Hand }
    }
    pub(super) fn column_drag(&mut self, x: f32) -> bool {
        let Some(c) = &mut self.writer_layout.column else { return false };
        c.x = x;
        true
    }
    pub(super) fn column_release(&mut self, x: f32) -> bool {
        let Some(c) = self.writer_layout.column.take() else { return false };
        if c.tab != self.layout_tab() {
            return true;
        }
        let dx = c.b.moved(x);
        if dx.abs() * c.b.scale < 2. {
            return true;
        }
        let w = new_widths(&c.b.borders, c.b.k, dx);
        let p = c.b.p;
        self.edit_word(|e, s| {
            e.column_widths(document::edit::TextPos { p, i: 0 }, &w)?;
            Ok(s)
        });
        true
    }
    /// Escape in the middle of a drag. One that crops or draws is for the keys of those.
    pub(in crate::ui) fn drop_layout_drag(&mut self) -> bool {
        let l = &mut self.writer_layout;
        let column = l.column.take().is_some();
        if column || l.ruler.dragging() || l.drag_obj.take().is_some() {
            self.ruler_cancel();
            return true;
        }
        self.leave_table()
    }
    pub(super) fn paint_column(&self, o: &mut Vec<Command>, t: &Theme) {
        let Some(c) = &self.writer_layout.column else { return };
        let b = &c.b;
        let w = new_widths(&b.borders, b.k, b.moved(c.x));
        let x = b.place(w[..b.k].iter().sum());
        let (y0, y1) = (b.bbox[1].max(self.content[1]), (b.bbox[1] + b.bbox[3]).min(self.content[1] + self.content[3]));
        if y1 > y0 {
            o.push(Command::Line { x0: x, y0, x1: x, y1, thickness: 1., color: t.accent, dash: render::Dash::Dashed });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widths_when_moving_a_border() {
        let b = [0., 100., 200., 300.];
        assert_eq!(new_widths(&b, 1, 30.), [130., 70., 100.]);
        assert_eq!(new_widths(&b, 1, 500.), [186., 14., 100.]);
        assert_eq!(new_widths(&b, 3, -50.), [100., 100., 50.]);
        assert_eq!(new_widths(&b, 3, -500.), [100., 100., 14.]);
        // Columns that the file has narrower than that, one or both.
        let b = [0., 5., 16., 116.];
        assert_eq!(new_widths(&b, 1, 3.), [5., 11., 100.]);
        assert_eq!(new_widths(&b, 1, -3.), [5., 11., 100.]);
        assert_eq!(new_widths(&b, 2, 30.), [5., 41., 70.]);
        assert_eq!(new_widths(&b, 2, -30.), [5., 11., 100.]);
    }
}

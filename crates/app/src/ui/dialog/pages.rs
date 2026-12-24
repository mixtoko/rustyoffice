//! How a sheet is printed: scale or fit to pages, rows and columns repeated on every page,
//! and manual page breaks.
use super::*;
use ::spreadsheet::pages::{PageLook, PageSize};

const MODE: u8 = 1;
const SCALE: u8 = 2;
const WIDTH: u8 = 3;
const HEIGHT: u8 = 4;
const ROWS: u8 = 5;
const COLUMNS: u8 = 6;
const GRID: u8 = 7;
const HEADINGS: u8 = 8;
const ACROSS_CENTER: u8 = 9;
const DOWN_CENTER: u8 = 10;
const ORDER: u8 = 11;
const FIRST: u8 = 12;
const COMMENTS: u8 = 13;

/// `1:2`, `$3` or empty: rows, from 0.
fn read_rows(s: &str) -> Result<Option<(u32, u32)>, String> {
    let t = s.trim().replace('$', "");
    if t.is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once(':').unwrap_or((&t, &t));
    let n = |x: &str| x.trim().parse::<u32>().ok().filter(|n| *n >= 1 && *n <= ::spreadsheet::MAX_ROWS);
    match (n(a), n(b)) {
        (Some(a), Some(b)) => Ok(Some((a.min(b) - 1, a.max(b) - 1))),
        _ => Err("Escribe las filas así: 1:2".into()),
    }
}
/// `A:B`, `$C` or empty: columns, from 0.
fn read_columns(s: &str) -> Result<Option<(u32, u32)>, String> {
    let t = s.trim().replace('$', "");
    if t.is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once(':').unwrap_or((&t, &t));
    let n = |x: &str| Some(x.trim()).filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphabetic())).and_then(|x| ::spreadsheet::cell_ref(&format!("{x}1"))).map(|r| r.1);
    match (n(a), n(b)) {
        (Some(a), Some(b)) => Ok(Some((a.min(b), a.max(b)))),
        _ => Err("Escribe las columnas así: A:B".into()),
    }
}

struct Print {
    sheet: usize,
    name: String,
    /// Actual size, a scale, or fit to pages.
    mode: usize,
    look: PageLook,
    /// How everything was when it was opened.
    was: (usize, PageLook, Vec<(u8, String)>),
}
impl Content for Print {
    fn title(&self) -> String {
        trf!("Impresión de «{}»", self.name)
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let rot = |s: &str| vec![Control::Label(s.into())];
        let mut left = vec![rot("Tamaño")];
        let mut right = vec![vec![Control::Dropdown { id: MODE, width: 220., options: vec![tr("Tamaño real"), tr("Escala"), tr("Ajustar a páginas")], selected: self.mode }]];
        match self.mode {
            1 => {
                left.push(rot("Escala (%)"));
                right.push(vec![Control::TextField { id: SCALE, width: 80. }]);
            }
            2 => {
                left.extend([rot("Páginas de ancho"), rot("Páginas de alto")]);
                right.extend([vec![Control::TextField { id: WIDTH, width: 80. }, Control::Muted("vacío: las que hagan falta".into())], vec![Control::TextField { id: HEIGHT, width: 80. }, Control::Muted("vacío: las que hagan falta".into())]]);
            }
            _ => {}
        }
        left.extend([rot("Filas que se repiten"), rot("Columnas que se repiten")]);
        right.extend([
            vec![Control::TextField { id: ROWS, width: 120. }, Control::Muted("por ejemplo, 1:2".into())],
            vec![Control::TextField { id: COLUMNS, width: 120. }, Control::Muted("por ejemplo, A:B".into())],
        ]);
        left.extend([rot("Orden de las páginas"), rot("Número de la primera página")]);
        right.extend([
            vec![Control::Dropdown { id: ORDER, width: 220., options: vec![tr("Hacia abajo y luego a la derecha"), tr("Hacia la derecha y luego abajo")], selected: self.look.across as usize }],
            vec![Control::TextField { id: FIRST, width: 80. }, Control::Muted("vacío: la que siga".into())],
        ]);
        let k = &self.look;
        let check = |id: u8, s: &str, on: bool| vec![Control::Checkbox { id, text: s.into(), on }];
        vec![
            vec![Control::Column(180., left), Control::Column(290., right)],
            check(GRID, "Imprimir las líneas de la cuadrícula", k.gridlines),
            check(HEADINGS, "Imprimir los encabezados de filas y columnas", k.headings),
            check(ACROSS_CENTER, "Centrar en la página a lo ancho", k.centered.0),
            check(DOWN_CENTER, "Centrar en la página a lo alto", k.centered.1),
            check(COMMENTS, "Imprimir los comentarios al final", k.comments),
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(MODE, i) = a {
            self.mode = (i as usize).min(2);
        }
        let k = &mut self.look;
        match a {
            Act::Toggle(GRID) => k.gridlines = !k.gridlines,
            Act::Toggle(HEADINGS) => k.headings = !k.headings,
            Act::Toggle(ACROSS_CENTER) => k.centered.0 = !k.centered.0,
            Act::Toggle(DOWN_CENTER) => k.centered.1 = !k.centered.1,
            Act::Toggle(COMMENTS) => k.comments = !k.comments,
            Act::Choose(ORDER, i) => k.across = i == 1,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if (self.mode, self.look) == (self.was.0, self.was.1) && self.was.2.iter().all(|f| f.1 == d.text(f.0)) {
            return Ok(());
        }
        let num = |id: u8| -> Result<Option<f32>, String> {
            let t = d.text(id).trim().trim_end_matches('%').trim().to_string();
            if t.is_empty() {
                return Ok(None);
            }
            ::spreadsheet::input::number(&t, 0., false).map(|n| Some(n.0 as f32)).ok_or_else(|| "Escribe un número".to_string())
        };
        let (fit, scale) = match self.mode {
            1 => (None, num(SCALE)?.ok_or("Escribe la escala")? / 100.),
            2 => {
                let p = |id| num(id).map(|n| n.map_or(0, |n| n.round().max(0.) as u32));
                (Some((p(WIDTH)?, p(HEIGHT)?)), 1.)
            }
            _ => (None, 1.),
        };
        let (rows, cols) = (read_rows(d.text(ROWS))?, read_columns(d.text(COLUMNS))?);
        let i = self.sheet;
        let look = PageLook { first_page: num(FIRST)?.map(|n| n.round().max(0.) as u32), ..self.look };
        app.edit(|e, v| e.set_pages(&mut v.workbook, i, PageSize { fit, scale, rows, cols }, look))
        .ok_or_else(|| conditional::note(app))?;
        Ok(())
    }
}

impl App {
    pub(in super::super) fn open_sheet_print(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let (i, Some(h)) = (v.idx, v.sheet()) else { return };
        let im = &h.print;
        let mode = if im.fit.is_some() { 2 } else if im.scale != 1. { 1 } else { 0 };
        let (an, al) = im.fit.map_or(("1".into(), String::new()), |(a, b)| ([a, b].map(|n| if n == 0 { String::new() } else { n.to_string() })).into());
        let rows = v.workbook.print_area(i).1.map_or(String::new(), |(a, b)| format!("{}:{}", a + 1, b + 1));
        let cols = v.workbook.repeated_columns(i).map_or(String::new(), |(a, b)| format!("{}:{}", ::spreadsheet::letters(a), ::spreadsheet::letters(b)));
        let scale = format!("{}", (im.scale * 100.).round());
        let look = PageLook { gridlines: im.gridlines, headings: im.headings, centered: im.centered, across: im.across, first_page: im.first_page, comments: im.comments };
        let first = im.first_page.map_or(String::new(), |n| n.to_string());
        let fields = vec![(SCALE, scale), (WIDTH, an), (HEIGHT, al), (ROWS, rows), (COLUMNS, cols), (FIRST, first)];
        let d = Print { sheet: i, name: h.name.clone(), mode, look, was: (mode, look, fields.clone()) };
        self.open_dialog(Box::new(d), fields, ROWS);
    }
    /// Data menu entries for the page breaks at the cursor.
    pub(in super::super) fn break_options(&mut self) -> Vec<bar::Choice> {
        let Some((_, _, (f, c))) = self.active() else { return vec![] };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return vec![] };
        let (sf, sc) = (h.print.breaks.0.contains(&f), h.print.breaks.1.contains(&c));
        let cmd = |a: data::SheetOp| Action::Dialog(Act::DoSheet(a));
        let mut v = vec![];
        if f > 0 {
            v.push(op(if sf { "Quitar el salto de página de esta fila" } else { "Salto de página antes de esta fila" }, "", cmd(data::SheetOp::Break(true, !sf))));
        }
        if c > 0 {
            v.push(op(if sc { "Quitar el salto de página de esta columna" } else { "Salto de página antes de esta columna" }, "", cmd(data::SheetOp::Break(false, !sc))));
        }
        v
    }
    pub(in super::super) fn set_break(&mut self, rows: bool, set: bool) {
        let Some((i, _, (f, c))) = self.active() else { return };
        let n = if rows { f } else { c };
        self.edit(|e, v| e.page_break(&mut v.workbook, i, rows, n, set));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_rows_and_columns() {
        assert_eq!(read_rows(" $1:$3 "), Ok(Some((0, 2))));
        assert_eq!(read_rows("4"), Ok(Some((3, 3))));
        assert_eq!(read_rows(""), Ok(None));
        assert!(read_rows("a:b").is_err() && read_rows("0").is_err());
        assert_eq!(read_columns("b:a"), Ok(Some((0, 1))));
        assert_eq!(read_columns("$C"), Ok(Some((2, 2))));
        assert!(read_columns("1:2").is_err());
    }
}

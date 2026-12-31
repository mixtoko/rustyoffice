//! How a sheet is printed: scale or fit to pages, rows and columns repeated on every page, its
//! paper and its margins, and manual page breaks.
use super::*;
use super::super::measures;
use ::spreadsheet::r1c1;
use ::spreadsheet::pages::{PageLook, PageSize, PaperSetup, MAX_MARGIN, PAPER_SIDES};
use ooxml::paper::{paper, PAPERS};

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
const TABS: u8 = 0;
/// What it is printed with, from here on: zeros, charts, pictures and drawings.
const WITH: u8 = 30;
const PAPER: u8 = 14;
const TURN: u8 = 15;
const PAPER_WIDTH: u8 = 16;
const PAPER_HEIGHT: u8 = 17;
/// The margins, from here on: left, right, top, bottom, header and footer.
const MARGIN: u8 = 18;
const IN_PLACE: u8 = 24;
const PAGES: [&str; 2] = ["Hoja", "Papel y márgenes"];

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
    /// The tab shown.
    page: usize,
    /// The paper and the margins there were.
    on: PaperSetup,
}
impl Print {
    /// The paper typed; what is not a size is as it was.
    fn typed(&self, d: &Dialog) -> (f32, f32) {
        let side = |id, was| measures::kept(d.text(id), was).filter(|v| *v > 0.).unwrap_or(was);
        (side(PAPER_WIDTH, self.on.paper.0), side(PAPER_HEIGHT, self.on.paper.1))
    }
    fn paper_rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::lang::tr(s).to_string();
        let (w, h) = self.typed(d);
        let mut papers: Vec<String> = PAPERS.iter().map(|p| tr(p.0)).collect();
        papers.push(tr("Personalizado"));
        let now = paper(w, h).map_or(PAPERS.len(), |i| i as usize);
        let turns = vec![crate::lang::trc("papel", "Vertical").to_string(), crate::lang::trc("papel", "Horizontal").to_string()];
        let rot = |s: &str| vec![Control::Label(s.into())];
        let field = |id: u8| vec![Control::TextField { id, width: 110. }];
        // One row for each pair, so that Tab goes across.
        let pair = |a: &str, b: Vec<Control>, c: &str, e: Vec<Control>| vec![Control::Column(190., vec![rot(a)]), Control::Column(126., vec![b]), Control::Column(150., vec![rot(c)]), Control::Column(116., vec![e])];
        let side = |k: u8| field(MARGIN + k);
        vec![
            vec![Control::Heading("Papel")],
            pair("Papel", vec![Control::Dropdown { id: PAPER, width: 110., options: papers, selected: now }], "Orientación", vec![Control::Dropdown { id: TURN, width: 110., options: turns, selected: (w > h) as usize }]),
            pair("Ancho (cm)", field(PAPER_WIDTH), "Alto (cm)", field(PAPER_HEIGHT)),
            vec![Control::Heading("Márgenes")],
            pair("Margen superior (cm)", side(2), "Margen inferior (cm)", side(3)),
            pair("Margen izquierdo (cm)", side(0), "Margen derecho (cm)", side(1)),
            vec![Control::Heading("Encabezado y pie")],
            pair("Encabezado desde el borde (cm)", side(4), "Pie desde el borde (cm)", side(5)),
            vec![Control::Checkbox { id: ACROSS_CENTER, text: "Centrar en la página a lo ancho".into(), on: self.look.centered.0 }],
            vec![Control::Checkbox { id: DOWN_CENTER, text: "Centrar en la página a lo alto".into(), on: self.look.centered.1 }],
        ]
    }
}
impl Content for Print {
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            SCALE => (10., 400.),
            WIDTH | HEIGHT | FIRST => (1., 32_767.),
            _ => return None,
        })
    }
    fn title(&self) -> String {
        trf!("Impresión de «{}»", self.name)
    }
    fn width(&self) -> f32 {
        620.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            ROWS => Points::Rows,
            COLUMNS => Points::Columns,
            _ => Points::No,
        }
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let tabs = vec![Control::Tabs { id: TABS, options: PAGES.to_vec(), selected: self.page }];
        if self.page == 1 {
            return std::iter::once(tabs).chain(self.paper_rows(d)).collect();
        }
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
            tabs,
            vec![Control::Column(200., left), Control::Column(390., right)],
            check(GRID, "Imprimir las líneas de la cuadrícula", k.gridlines),
            check(HEADINGS, "Imprimir los encabezados de filas y columnas", k.headings),
            check(COMMENTS, "Imprimir los comentarios al final", k.comments),
            check(IN_PLACE, "Imprimir en su sitio los comentarios que se muestran siempre", k.notes_in_place),
            std::iter::once(Control::Label("Imprimir también".into())).chain(["Ceros", "Gráficos", "Imágenes", "Dibujos"].iter().zip(k.without).enumerate().map(|(i, (s, off))| Control::Checkbox { id: WITH + i as u8, text: tr(s), on: !off })).collect(),
        ]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let (w, h) = self.typed(d);
        let to = match a {
            // The paper chosen lies as the one there was.
            Act::Choose(PAPER, i) => PAPERS.get(i as usize).map(|p| (p.1 as f32 / 20., p.2 as f32 / 20.)).map(|(a, b)| if w > h { (b, a) } else { (a, b) }),
            Act::Choose(TURN, i) => ((i == 1) != (w > h)).then_some((h, w)),
            _ => None,
        };
        if let Some((w, h)) = to {
            d.set(PAPER_WIDTH, &measures::show(w));
            d.set(PAPER_HEIGHT, &measures::show(h));
        }
        match a {
            Act::Choose(MODE, i) => self.mode = (i as usize).min(2),
            Act::Choose(TABS, i) => {
                self.page = (i as usize).min(1);
                d.focus = [ROWS, PAPER_WIDTH][self.page];
            }
            _ => {}
        }
        let k = &mut self.look;
        match a {
            Act::Toggle(GRID) => k.gridlines = !k.gridlines,
            Act::Toggle(HEADINGS) => k.headings = !k.headings,
            Act::Toggle(ACROSS_CENTER) => k.centered.0 = !k.centered.0,
            Act::Toggle(DOWN_CENTER) => k.centered.1 = !k.centered.1,
            // Excel has one or the other.
            Act::Toggle(COMMENTS) => (k.comments, k.notes_in_place) = (!k.comments, false),
            Act::Toggle(IN_PLACE) => (k.comments, k.notes_in_place) = (false, !k.notes_in_place),
            Act::Toggle(i @ WITH..) if i < WITH + 4 => k.without[(i - WITH) as usize] ^= true,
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
        let count = |id: u8| -> Result<Option<u32>, String> {
            let same = self.was.2.iter().any(|f| f.0 == id && f.1 == d.text(id));
            match num(id)?.map(f64::from).map(whole).transpose()? {
                Some(n) if !same && !(0. ..=32_767.).contains(&n) => Err(trf!("Escribe un número entre {} y {}", 0, 32_767)),
                n => Ok(n.map(|n| n as u32)),
            }
        };
        let (fit, scale) = match self.mode {
            1 => (None, num(SCALE)?.ok_or("Escribe la escala")? / 100.),
            2 => {
                (Some((count(WIDTH)?.unwrap_or(0), count(HEIGHT)?.unwrap_or(0))), 1.)
            }
            _ => (None, 1.),
        };
        let (rows, cols) = (read_rows(&form::typed(app, d.text(ROWS)))?, read_columns(&form::typed(app, d.text(COLUMNS)))?);
        let i = self.sheet;
        let look = PageLook { first_page: count(FIRST)?, ..self.look };
        let side = |id: u8, was: f32, range| if measures::kept(d.text(id), was) == Some(was) { Ok(was) } else { measures::between(d.text(id), range) };
        let mut on = PaperSetup { paper: (side(PAPER_WIDTH, self.on.paper.0, PAPER_SIDES)?, side(PAPER_HEIGHT, self.on.paper.1, PAPER_SIDES)?), ..self.on };
        // One of the list is exactly of its size, if it was chosen now.
        if let Some(p) = paper(on.paper.0, on.paper.1).filter(|p| Some(*p) != paper(self.on.paper.0, self.on.paper.1)).and_then(|p| PAPERS.get(p as usize)) {
            let (a, b) = (p.1 as f32 / 20., p.2 as f32 / 20.);
            on.paper = if on.paper.0 > on.paper.1 { (b, a) } else { (a, b) };
        }
        for (k, m) in on.margin.iter_mut().enumerate() {
            *m = side(MARGIN + k as u8, *m, 0. ..=MAX_MARGIN)?;
        }
        let on = Some(on).filter(|p| *p != self.on);
        app.edit(|e, v| e.set_pages_on(&mut v.workbook, i, PageSize { fit, scale, rows, cols }, look, on))
        .ok_or_else(|| conditional::note(app))?;
        Ok(())
    }
}

impl App {
    /// How the sheet is printed, on its paper and margins with `paper`.
    pub(in super::super) fn open_sheet_print(&mut self, paper: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let (i, Some(h)) = (v.idx, v.sheet()) else { return };
        let im = &h.print;
        let mode = if im.fit.is_some() { 2 } else if im.scale != 1. { 1 } else { 0 };
        let (an, al) = im.fit.map_or(("1".into(), String::new()), |(a, b)| ([a, b].map(|n| if n == 0 { String::new() } else { n.to_string() })).into());
        let rows = v.workbook.print_area(i).1.map_or(String::new(), |(a, b)| r1c1::rows(a, b));
        let cols = v.workbook.repeated_columns(i).map_or(String::new(), |(a, b)| r1c1::columns(a, b));
        let scale = format!("{}", (im.scale * 100.).round());
        let look = PageLook { gridlines: im.gridlines, headings: im.headings, centered: im.centered, across: im.across, first_page: im.first_page, comments: im.comments, notes_in_place: im.notes_in_place, without: im.without };
        let first = im.first_page.map_or(String::new(), |n| n.to_string());
        let on = PaperSetup { paper: im.paper, margin: im.margin };
        let sides = [(PAPER_WIDTH, on.paper.0), (PAPER_HEIGHT, on.paper.1)].into_iter().chain(on.margin.iter().enumerate().map(|(k, m)| (MARGIN + k as u8, *m)));
        let sides: Vec<(u8, String)> = sides.map(|(id, v)| (id, measures::show(v))).collect();
        let fields = vec![(SCALE, scale), (WIDTH, an), (HEIGHT, al), (ROWS, rows), (COLUMNS, cols), (FIRST, first)];
        let fields = [fields, sides].concat();
        let d = Print { sheet: i, name: h.name.clone(), mode, look, was: (mode, look, fields.clone()), page: paper as usize, on };
        self.open_dialog(Box::new(d), fields, if paper { PAPER_WIDTH } else { ROWS });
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

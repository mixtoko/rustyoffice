//! The layout and the style of a pivot table: that under the cursor, or the one in the panel.
use super::data::Panel;
use super::*;
use crate::lang::tr;
use crate::ui::dialog::{Act, CellLook, Content, Control, Dialog};
use ::spreadsheet::pivot::{self as din, Definition, Form, Shape};
use ::spreadsheet::pivot_look::{PivotStyle, FAMILIES};
use ::spreadsheet::styles::Stroke;

const FIELD: u8 = 1;
const SHAPE: u8 = 2;
const SUBTOTALS: u8 = 3;
const REPEAT: u8 = 4;
const BLANK: u8 = 5;
const HEADERS: [(u8, &str); 4] = [(6, "Encabezados de fila"), (7, "Encabezados de columna"), (8, "Filas con bandas"), (9, "Columnas con bandas")];
const STYLE: u8 = 10;
const COLOR: u8 = 11;

const SHAPES: [&str; 3] = ["Compacta", "De esquema", "Tabular"];
const KINDS: [&str; 3] = ["Claro", "Medio", "Oscuro"];

struct PivotDesign {
    /// Sheet and place of the table; none for the one in the panel.
    table: Option<(usize, usize)>,
    /// If it cannot be computed here there is none, and only its style is changed.
    def: Option<Definition>,
    style: PivotStyle,
    /// The fields with a form of their own, with their names, and the one chosen; none is all.
    fields: Vec<(usize, String)>,
    field: Option<usize>,
    /// The styles, as they are shown and as they are in the file.
    styles: Vec<(String, Option<String>)>,
    sample: Vec<Vec<CellLook>>,
}
impl PivotDesign {
    fn form(&self) -> Form {
        let Some(d) = &self.def else { return Form::default() };
        self.field.map_or(d.form, |i| d.form_of(self.fields[i].0))
    }
    fn change(&mut self, f: impl Fn(&mut Form)) {
        let now = self.form();
        let Some(d) = &mut self.def else { return };
        match self.field {
            None => d.each_form(f),
            Some(i) => {
                let mut one = now;
                f(&mut one);
                d.set_form(self.fields[i].0, one);
            }
        }
    }
    fn draw(&mut self, app: &mut App) {
        let form = self.form();
        let Some(v) = app.sheet_view() else { return };
        let line = |s: ::spreadsheet::styles::Side| {
            s.map(|(k, c)| {
                let wide = match k {
                    Stroke::Medium | Stroke::Double => 1.5,
                    Stroke::Thick => 2.25,
                    _ => 0.75,
                };
                (wide, c)
            })
        };
        let look = |x: &::spreadsheet::table_styles::Look| CellLook { fill: x.fill, borders: [x.borders[2], x.borders[1], x.borders[3], x.borders[0]].map(line), color: x.color, bold: x.bold };
        self.sample = v.workbook.pivot_sample(&self.style, form).iter().map(|r| r.iter().map(look).collect()).collect();
    }
}
impl Content for PivotDesign {
    fn follows_theme(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        "Diseño de la tabla dinámica".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let names = |v: &[&str]| v.iter().map(|s| tr(s).to_string()).collect::<Vec<_>>();
        let check = |id, text: &str, on| vec![Control::Checkbox { id, text: text.into(), on }];
        let mut left = vec![];
        if self.def.is_some() {
            let f = self.form();
            let line = |text: &str, id, options, selected| vec![Control::Column(90., vec![vec![Control::Label(text.into())]]), Control::Dropdown { id, width: 180., options, selected }];
            let fields = std::iter::once(tr("Todos los campos").to_string()).chain(self.fields.iter().map(|x| crate::lang::own(&x.1))).collect();
            let places: &[&str] = if f.shape == Shape::Tabular { &["Sin subtotales", "Debajo del detalle"] } else { &["Sin subtotales", "Debajo del detalle", "Encima del detalle"] };
            let place = if !f.subtotal { 0 } else { 1 + (f.top && f.shape != Shape::Tabular) as usize };
            left.push(line("Campo", FIELD, fields, self.field.map_or(0, |i| i + 1)));
            left.push(line("Forma", SHAPE, names(&SHAPES), Shape::ALL.iter().position(|s| *s == f.shape).unwrap_or(0)));
            left.push(line("Subtotales", SUBTOTALS, names(places), place));
            left.push(check(REPEAT, "Repetir las etiquetas en cada fila", f.repeat));
            left.push(check(BLANK, "Línea en blanco después de cada elemento", f.blank));
        }
        let s = &self.style;
        let right = HEADERS.iter().zip([s.row_headers, s.col_headers, s.row_stripes, s.col_stripes]).map(|((id, text), on)| check(*id, text, on)).collect();
        let at = self.styles.iter().position(|x| x.1 == s.name).unwrap_or(0);
        let mut v = vec![if left.is_empty() { vec![Control::Column(200., right)] } else { vec![Control::Column(294., left), Control::Column(200., right)] }];
        v.push(vec![Control::Label("Estilo".into())]);
        v.push(vec![Control::List { id: STYLE, width: 200., rows: 9, options: self.styles.iter().map(|x| x.0.clone()).collect(), selected: at }, Control::TableSample(self.sample.clone())]);
        v.push(vec![Control::Label("Estilo nuevo con el color".into()), Control::Color { id: COLOR, color: s.paint.as_ref().map(|p| p.1) }]);
        if self.def.is_none() {
            v.push(vec![Control::Muted("Esta tabla dinámica no se puede rehacer aquí: solo se cambia su estilo.".into())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        let s = &mut self.style;
        match a {
            Act::Choose(FIELD, i) => self.field = (i as usize).checked_sub(1).filter(|i| *i < self.fields.len()),
            Act::Choose(SHAPE, i) => self.change(|f| f.shape = Shape::ALL[(i as usize).min(2)]),
            Act::Choose(SUBTOTALS, i) => {
                let tabular = self.form().shape == Shape::Tabular;
                self.change(|f| {
                    f.subtotal = i > 0;
                    // The tabular form keeps what the others would do.
                    if i > 0 && !tabular {
                        f.top = i == 2;
                    }
                })
            }
            Act::Toggle(REPEAT) => {
                let on = !self.form().repeat;
                self.change(|f| f.repeat = on);
            }
            Act::Toggle(BLANK) => {
                let on = !self.form().blank;
                self.change(|f| f.blank = on);
            }
            Act::Toggle(6) => s.row_headers = !s.row_headers,
            Act::Toggle(7) => s.col_headers = !s.col_headers,
            Act::Toggle(8) => s.row_stripes = !s.row_stripes,
            Act::Toggle(9) => s.col_stripes = !s.col_stripes,
            Act::Choose(STYLE, i) => {
                if let Some(x) = self.styles.get(i as usize) {
                    (s.name, s.paint) = (x.1.clone(), None);
                }
            }
            Act::Color(COLOR, c) => s.paint = c.map(|c| (tr("Estilo propio").to_string(), c)),
            _ => return,
        }
        self.draw(app);
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let style = self.style.clone();
        let Some((h, k)) = self.table else {
            if let (Some(Panel::Pivot(p)), Some(d)) = (&mut app.data.panel, &self.def) {
                p.def = Definition { style, ..d.clone() };
            }
            return Ok(());
        };
        let lost = app.dialog_edit(|e, v| {
            // With the same form only the style is written: the data is not looked at again.
            if let Some(d) = &self.def {
                if e.read_pivot(&v.workbook, h, k)? != *d {
                    return e.change_pivot(&mut v.workbook, h, k, &Definition { style, ..d.clone() });
                }
            }
            if e.pivot_style(&v.workbook, h, k)? == style {
                return Ok(vec![]);
            }
            e.style_pivot(&mut v.workbook, h, k, &style).map(|_| vec![])
        })?;
        app.say_unkept(&lost);
        Ok(())
    }
}

impl App {
    /// The design of the table in the panel, or of that under the cursor.
    pub(super) fn open_pivot_design(&mut self) {
        let (table, def) = match &self.data.panel {
            Some(Panel::Pivot(p)) => (None, Some(p.def.clone())),
            _ => {
                if !self.can_edit() || !self.confirm_cell(0, 0) {
                    return;
                }
                let Some((h, k)) = self.pivot_here() else { return self.notify("Pon el cursor en una tabla dinámica") };
                let p = self.tabs.get_mut(self.current).and_then(|p| if let (View::Sheet(v), Some(e)) = (&p.view, &mut p.editor) { e.read_pivot(&v.workbook, h, k).ok() } else { None });
                (Some((h, k)), p)
            }
        };
        let style = match (&def, table) {
            (Some(d), _) => d.style.clone(),
            (None, Some((h, k))) => match self.edit(|e, v| e.pivot_style(&v.workbook, h, k)) {
                Some(s) => s,
                None => return,
            },
            _ => return,
        };
        let Some(v) = self.sheet_view() else { return };
        let names = def.as_ref().map(|d| din::shown_fields(&v.workbook, d)).unwrap_or_default();
        let fields = def.iter().flat_map(|d| d.rows.iter().chain(&d.columns)).filter_map(|f| Some((*f, names.get(*f)?.clone()))).collect();
        let mut styles: Vec<(String, Option<String>)> = vec![(tr("Ninguno").into(), None)];
        styles.extend(v.workbook.own_pivot_styles().into_iter().map(|n| (crate::lang::own(&n), Some(n))));
        for ((family, n), kind) in FAMILIES.iter().zip(KINDS) {
            styles.extend((1..=*n).map(|i| (format!("{} {i}", tr(kind)), Some(format!("PivotStyle{family}{i}")))));
        }
        // One that is not known can be kept.
        if let Some(n) = style.name.as_ref().filter(|n| !styles.iter().any(|x| x.1.as_ref() == Some(n))) {
            styles.insert(1, (crate::lang::own(n), Some(n.clone())));
        }
        let mut d = PivotDesign { table, def, style, fields, field: None, styles, sample: vec![] };
        d.draw(self);
        self.open_dialog(Box::new(d), vec![], if table.is_some() { SHAPE } else { STYLE });
    }
}

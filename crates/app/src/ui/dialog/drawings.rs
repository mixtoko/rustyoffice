//! Shapes and sparklines of a sheet.
use super::form::{range_text, Form, Item, Values};
use super::*;
use presentation::edit::DASHES;
use ::spreadsheet::shapes::{Outline, Place, Shape};
use ::spreadsheet::sparklines::{Class, Group};
use ::spreadsheet::{Content as Object, Range};

/// Shapes offered, with their name in Excel.
pub(in super::super) const SHAPES: [(&str, &str); 18] = [
    ("Cuadro de texto", "text"),
    ("Rectángulo", "rect"),
    ("Rectángulo redondeado", "roundRect"),
    ("Elipse", "ellipse"),
    ("Triángulo", "triangle"),
    ("Rombo", "diamond"),
    ("Hexágono", "hexagon"),
    ("Flecha a la derecha", "rightArrow"),
    ("Flecha a la izquierda", "leftArrow"),
    ("Flecha hacia arriba", "upArrow"),
    ("Flecha hacia abajo", "downArrow"),
    ("Estrella", "star5"),
    ("Bocadillo", "wedgeRoundRectCallout"),
    ("Llave", "rightBrace"),
    ("Línea", "line"),
    ("Flecha recta", "straightConnector1"),
    ("Conector estándar", "bentConnector3"),
    ("Conector curvo", "curvedConnector3"),
];
fn shape_at(app: &mut App, k: usize) -> Option<Shape> {
    let h = app.sheet_view()?.sheet()?;
    match &h.objects.get(k)?.content {
        Object::Shape(s) => Some((**s).clone()),
        _ => None,
    }
}
/// One of them as it is put.
pub(in super::super) fn new_shape(k: usize) -> Shape {
    let preset = SHAPES[k % SHAPES.len()].1;
    let mut s = Shape::new(if preset == "text" { "rect" } else { preset });
    if preset == "text" {
        s.text_box = true;
        (s.fill, s.border, s.across, s.down) = (Some(0xFFFFFF), Some(0xA0A0A0), Place::Start, Place::Start);
    }
    s.heads.1 = s.line && preset != "line";
    if preset == "rightBrace" {
        s.fill = None;
    }
    s
}
/// Its size when it is not drawn, in pixels of the sheet.
pub(in super::super) fn usual_size(k: usize) -> (f64, f64) {
    if new_shape(k).line { (140., 60.) } else { (150., 80.) }
}
fn places(v: [&str; 3]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}
const PLACES: [Place; 3] = [Place::Start, Place::Middle, Place::End];

impl App {
    /// Is the selected object a shape?
    pub(in super::super) fn on_shape(&mut self) -> bool {
        self.sheet_view().and_then(|v| v.selected).is_some_and(|k| shape_at(self, k).is_some())
    }
    pub(in super::super) fn edit_shape(&mut self) {
        let Some(k) = self.sheet_view().and_then(|v| v.selected) else { return self.warn("Elige antes una forma pulsando en ella") };
        let Some(s) = shape_at(self, k) else { return self.warn("Elige antes una forma pulsando en ella") };
        let Some((i, ..)) = self.active() else { return };
        let mut kinds: Vec<String> = SHAPES[1..14].iter().map(|x| x.0.to_string()).collect();
        let now = match &s.outline {
            Outline::Preset(p, _) => SHAPES[1..14].iter().position(|x| x.1 == p),
            Outline::Custom(_) => None,
        };
        if now.is_none() {
            kinds.push("La del archivo".into());
        }
        // Those of the other programs, and that of the file if it is another one.
        let mut dashes: Vec<(Option<&'static str>, &'static str)> = DASHES.iter().map(|d| (Some(d.1).filter(|x| *x != "solid"), d.0)).collect();
        let dash_now = dashes.iter().position(|d| d.0 == s.dash).unwrap_or_else(|| {
            dashes.push((s.dash, "La del archivo"));
            dashes.len() - 1
        });
        let clear = |s: &Shape| ((1. - s.opacity.0) * 100.).round().to_string();
        let mut items = vec![];
        if !s.line {
            items.extend([
                Item::Lines(1, "Texto", 3),
                Item::Choice(2, "Forma", kinds, now.unwrap_or(13)),
                Item::Color(3, "Relleno", s.fill),
                Item::Text(14, "Transparencia (%)", 80., ""),
            ]);
        }
        items.extend([Item::Color(4, "Línea", s.border), Item::Text(5, "Grosor de la línea", 80., "puntos"), Item::Choice(15, "Trazo", dashes.iter().map(|d| d.1.to_string()).collect(), dash_now)]);
        if s.line {
            items.extend([Item::Check(12, "Punta al principio", s.heads.0), Item::Check(13, "Punta al final", s.heads.1)]);
        } else {
            items.extend([
                Item::Color(6, "Color de la letra", Some(s.color)),
                Item::Text(7, "Tamaño de la letra", 80., "puntos"),
                Item::Check(8, "Negrita", s.bold),
                Item::Check(9, "Cursiva", s.italic),
                Item::Choice(10, "Alineación horizontal", places(["Izquierda", "Centro", "Derecha"]), s.across as usize),
                Item::Choice(11, "Alineación vertical", places(["Arriba", "En medio", "Abajo"]), s.down as usize),
            ]);
        }
        let short = |x: f32| ((x * 100.).round() / 100.).to_string().replace('.', ooxml::regional::current().decimal.to_string().as_str());
        let mut texts = vec![(5, short(s.width * 0.75)), (7, short(s.size))];
        if !s.line {
            texts.insert(0, (1, s.text.clone()));
            texts.push((14, clear(&s)));
        }
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut n = s.clone();
            n.border = v.color(4);
            // Shown with two decimals: what is not touched stays as it was.
            if v.text(5) != short(s.width * 0.75) {
                n.width = (v.number(5)? as f32 / 0.75).clamp(0.25, 100.);
            }
            if v.choice(15) != dash_now {
                n.dash = dashes.get(v.choice(15)).and_then(|d| d.0);
            }
            if s.line {
                n.heads = (v.on(12), v.on(13));
            } else {
                n.text = v.raw(1).to_string();
                if let Some(x) = SHAPES[1..14].get(v.choice(2)).filter(|_| Some(v.choice(2)) != now) {
                    n.outline = Outline::Preset(x.1.into(), vec![]);
                }
                n.fill = v.color(3);
                if v.text(14) != clear(&s) {
                    n.opacity.0 = if v.text(14).is_empty() { 1. } else { 1. - (v.number(14)? as f32).clamp(0., 100.) / 100. };
                }
                n.color = v.color(6).unwrap_or(0);
                if let Some(w) = n.warp.as_mut().filter(|_| n.color != s.color) {
                    w.fill = Some((n.color, n.color));
                }
                if v.text(7) != short(s.size) {
                    n.size = (v.number(7)? as f32).clamp(1., 400.);
                }
                (n.bold, n.italic) = (v.on(8), v.on(9));
                (n.across, n.down) = (PLACES[v.choice(10).min(2)], PLACES[v.choice(11).min(2)]);
            }
            app.dialog_edit(|e, w| e.change_shape(&mut w.workbook, i, k, &n))?;
            if let Some(v) = app.sheet_view() {
                v.selected = Some(k);
            }
            Ok(())
        };
        self.open_form(Form::new("Forma", items, Box::new(apply)), texts);
    }

    /// New sparklines, or the look of the group that is in the selected cell.
    pub(in super::super) fn open_sparklines(&mut self, change: bool) {
        let Some((i, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let here = h.sparklines.iter().find(|m| r.contains(m.cell.0, m.cell.1)).map(|m| (*m.group).clone());
        if change && here.is_none() {
            return self.warn("No hay minigráficos en esas celdas");
        }
        let g = here.filter(|_| change).unwrap_or_default();
        let mut items = vec![];
        let mut texts = vec![];
        if !change {
            // The selection is the data; the cells after it, the place.
            let r = if (r.f0, r.c0) == (r.f1, r.c1) { super::data::region(&h, f, c) } else { r };
            let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
            let at = Range { f0: r.f0, f1: r.f1, c0: (r.c1 + 1).min(::spreadsheet::MAX_COLS - 1), c1: (r.c1 + 1).min(::spreadsheet::MAX_COLS - 1) };
            items.extend([Item::Text(1, "Datos", 200., ""), Item::Text(2, "Celdas donde van", 200., "")]);
            texts.extend([(1, range_text(&v.workbook, i, (i, r))), (2, ::spreadsheet::r1c1::cells(at))]);
        }
        items.extend([
            Item::Choice(3, "Tipo", ["Línea", "Columnas", "Ganancia o pérdida"].iter().map(|s| s.to_string()).collect(), g.class as usize),
            Item::Color(4, "Color", Some(g.series)),
            Item::Text(5, "Grosor de la línea", 80., "puntos"),
            Item::Note("Puntos que se resaltan, con su color:"),
            Item::Color(6, "El más alto", g.height),
            Item::Color(7, "El más bajo", g.low),
            Item::Color(8, "El primero", g.first),
            Item::Color(9, "El último", g.last),
            Item::Color(10, "Los negativos", g.negative),
            Item::Color(11, "Todos", g.bookmarks),
            Item::Color(12, "Eje horizontal", g.axis),
            Item::Text(13, "Mínimo del eje", 80., "vacío: automático"),
            Item::Text(14, "Máximo del eje", 80., "vacío: automático"),
        ]);
        let show = |x: f64| x.to_string().replace('.', ooxml::regional::current().decimal.to_string().as_str());
        texts.extend([(5, show(g.thickness as f64)), (13, g.min.map(show).unwrap_or_default()), (14, g.max.map(show).unwrap_or_default())]);
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let limit = |id: u8| if v.text(id).is_empty() { Ok(None) } else { v.number(id).map(Some) };
            let n = Group {
                class: [Class::Line, Class::Column, Class::WinLoss][v.choice(3).min(2)],
                series: v.color(4).unwrap_or(0),
                thickness: if v.text(5) == show(g.thickness as f64) { g.thickness } else { (v.number(5)? as f32).clamp(0.25, 6.) },
                height: v.color(6),
                low: v.color(7),
                first: v.color(8),
                last: v.color(9),
                negative: v.color(10),
                bookmarks: v.color(11),
                axis: v.color(12),
                min: limit(13)?,
                max: limit(14)?,
            };
            if change {
                return app.dialog_edit(|e, w| e.change_sparklines(&mut w.workbook, i, r, &n));
            }
            let data = v.range(app, 1)?;
            let at = v.range(app, 2)?;
            app.dialog_edit(|e, w| e.insert_sparklines(&mut w.workbook, at.0, at.1, data, &n))
        };
        let mut f = Form::new(if change { "Cambiar los minigráficos" } else { "Insertar minigráficos" }, items, Box::new(apply));
        if !change {
            f.cells = &[(1, Points::Range), (2, Points::Range)];
        }
        self.open_form(f, texts);
    }
}

//! Edit a chart: type, data, titles, legend and series colours.
use super::*;
use ::spreadsheet::edit_chart::{data_of, kind_of, ChartChange};
use ::spreadsheet::objects::CHARTS;
use ::spreadsheet::{Content as Object, Range};
use ooxml::chart::Pos;

const LEGENDS: [(&str, Option<Pos>); 5] = [("Sin leyenda", None), ("Abajo", Some(Pos::Bottom)), ("Arriba", Some(Pos::Top)), ("Izquierda", Some(Pos::Left)), ("Derecha", Some(Pos::Right))];
const MAX_SERIES: usize = 12;

const DATA: u8 = 1;
const TITLE: u8 = 2;
const X_AXIS: u8 = 3;
const Y_AXIS: u8 = 4;

struct EditChart {
    sheet: usize,
    object: usize,
    kind: usize,
    kind0: usize,
    legend: usize,
    legend0: usize,
    series: Vec<(String, u32)>,
    colors0: Vec<u32>,
    fields0: Vec<(u8, String)>,
}

/// `Sheet!A1:B2`, or `A1:B2` if it is the same sheet.
fn data_text(d: &Option<(Option<String>, Range)>) -> String {
    match d {
        Some((Some(h), r)) => format!("{}!{}", ::spreadsheet::functions::quote_sheet(h), r.a1()),
        Some((None, r)) => r.a1(),
        None => String::new(),
    }
}
fn read_data(s: &str) -> Result<(Option<String>, Range), String> {
    let t = s.trim().trim_start_matches('=').replace('$', "");
    let (h, r) = match t.rsplit_once('!') {
        Some((h, r)) => (Some(h.trim().trim_matches('\'').replace("''", "'")), r.to_string()),
        None => (None, t.clone()),
    };
    let r = Range::read(&r.to_uppercase()).ok_or("Escribe los datos como A1:C10 o Hoja2!A1:C10")?;
    Ok((h, r))
}

impl App {
    /// Entries of the menu of a sheet object.
    pub(in super::super) fn object_options(&mut self, i: usize) -> Vec<bar::Choice> {
        let chart = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.objects.get(i).is_some_and(|o| matches!(o.content, Object::Chart(_))));
        if chart {
            vec![op("Editar gráfico…", "", Action::Dialog(Act::Open(Open::Chart)))]
        } else {
            vec![]
        }
    }
    pub(in super::super) fn open_chart(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let Some(k) = v.selected else { return self.warn("Elige antes un gráfico pulsando en él") };
        let Some(Object::Chart(g)) = h.objects.get(k).map(|o| &o.content) else { return self.warn("Elige antes un gráfico pulsando en él") };
        if h.protected {
            return self.warn("La hoja está protegida");
        }
        let kind = kind_of(g);
        let legend = LEGENDS.iter().position(|x| x.1 == g.legend).unwrap_or(0);
        let series: Vec<(String, u32)> = g
            .groups
            .iter()
            .flat_map(|x| &x.series)
            .enumerate()
            .take(MAX_SERIES)
            .map(|(i, s)| (if s.name.is_empty() { trf!("Serie {}", i + 1) } else { s.name.clone() }, s.color.unwrap_or(g.colors.get(i % g.colors.len().max(1)).copied().unwrap_or(0x4472C4))))
            .collect();
        let fields = vec![
            // From the same sheet, without its name.
            (DATA, data_text(&data_of(g).map(|(n, r)| (n.filter(|n| !n.eq_ignore_ascii_case(&h.name)), r)))),
            (TITLE, g.title.clone().unwrap_or_default()),
            (X_AXIS, g.cat_title.clone().unwrap_or_default()),
            (Y_AXIS, g.val_title.clone().unwrap_or_default()),
        ];
        let d = EditChart { sheet: v.idx, object: k, kind, kind0: kind, legend, legend0: legend, colors0: series.iter().map(|x| x.1).collect(), series, fields0: fields.clone() };
        self.open_dialog(Box::new(d), fields, TITLE);
    }
}

impl Content for EditChart {
    fn title(&self) -> String {
        "Editar gráfico".into()
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Label(s.into());
        let field = |id: u8| Control::TextField { id, width: 330. };
        let mut f = vec![
            vec![rot("Tipo      "), Control::Dropdown { id: 10, width: 180., options: CHARTS.iter().map(|s| s.to_string()).collect(), selected: self.kind }],
            vec![rot("Datos     "), field(DATA)],
            vec![rot("Título    "), field(TITLE)],
        ];
        if self.kind != 4 {
            f.push(vec![rot("Eje X     "), field(X_AXIS)]);
            f.push(vec![rot("Eje Y     "), field(Y_AXIS)]);
        }
        f.push(vec![rot("Leyenda "), Control::Dropdown { id: 11, width: 180., options: LEGENDS.iter().map(|x| x.0.to_string()).collect(), selected: self.legend }]);
        if self.kind != 4 && !self.series.is_empty() {
            f.push(vec![Control::Muted("Colores de las series".into())]);
            for para in self.series.chunks(2).enumerate() {
                let mut v = vec![];
                for (j, (n, c)) in para.1.iter().enumerate() {
                    let i = para.0 * 2 + j;
                    let n: String = n.chars().take(22).collect();
                    v.push(Control::Color { id: 20 + i as u8, color: Some(*c) });
                    v.push(Control::Label(format!("{n:<24}")));
                }
                f.push(v);
            }
        }
        f
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(10, i) => self.kind = i as usize % CHARTS.len(),
            Act::Choose(11, i) => self.legend = i as usize % LEGENDS.len(),
            Act::Color(k @ 20..=40, Some(c)) => {
                if let Some(s) = self.series.get_mut((k - 20) as usize) {
                    s.1 = c;
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let changes = |id: u8| self.fields0.iter().find(|x| x.0 == id).is_none_or(|x| x.1.trim() != d.text(id).trim());
        let mut c = ChartChange::default();
        if self.kind != self.kind0 {
            c.kind = Some(self.kind);
        }
        if changes(DATA) {
            c.data = Some(read_data(d.text(DATA))?);
        }
        for (id, x) in [(TITLE, &mut c.title), (X_AXIS, &mut c.x_axis), (Y_AXIS, &mut c.y_axis)] {
            if changes(id) || c.data.is_some() || c.kind.is_some() {
                *x = Some(d.text(id).trim().to_string());
            }
        }
        if self.legend != self.legend0 || c.data.is_some() || c.kind.is_some() {
            c.legend = Some(LEGENDS[self.legend].1);
        }
        // Once rebuilt, each series goes back to its usual colour except the ones that were changed.
        c.colors = self.series.iter().enumerate().filter(|(i, s)| self.colors0.get(*i) != Some(&s.1)).map(|(i, s)| (i, s.1)).collect();
        let (sheet, k) = (self.sheet, self.object);
        app.edit(|e, w| e.edit_chart(&mut w.workbook, sheet, k, c)).ok_or_else(|| conditional::note(app))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn written_data() {
        assert_eq!(read_data("a1:c5").unwrap(), (None, Range::read("A1:C5").unwrap()));
        assert_eq!(read_data("'Mis datos'!$A$1:$B$9").unwrap(), (Some("Mis datos".into()), Range::read("A1:B9").unwrap()));
        assert!(read_data("hola").is_err());
        assert_eq!(data_text(&Some((Some("Mis datos".into()), Range::read("A1:B9").unwrap()))), "'Mis datos'!A1:B9");
    }
}

//! The dialog of a dimension line: how it says its length, and how far it is from what it measures.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::draw_style::{changed, tag};
use super::objects::trim;
use super::*;
use presentation::edit::MEASURE_AWAY;
use ooxml::drawing_scale::{MeasureLook, MeasurePlace, Unit};

const DECIMALS: u8 = 10;
const SHOW: u8 = 11;
const UNIT: u8 = 12;
const PLACE: u8 = 13;
const DISTANCE: u8 = 14;
const CM: f32 = 72. / 2.54;

impl SlidesView {
    /// How far from `a` and `b` a new dimension line goes: on its usual side, unless there it would
    /// be over the shape it touches, and on the other one not.
    pub(super) fn measure_side(&mut self, a: (f32, f32), b: (f32, f32)) -> f32 {
        let (w, h) = self.sizes();
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy).max(0.01);
        // How many points between what it measures and the line are over a shape, or out of the page.
        let shapes = self.shapes();
        let taken = |d: f32| {
            let points = [0.25, 0.5, 0.75].into_iter().flat_map(|k| [0.2, 0.5, 1.].map(|n| (a.0 + dx * k + dy / len * d * n, a.1 + dy * k - dx / len * d * n)));
            points.filter(|p| p.0 < 0. || p.1 < 0. || p.0 > w || p.1 > h || shapes.iter().any(|f| !f.line && super::mouse::over(f, p.0, p.1, 0.))).count()
        };
        if taken(-MEASURE_AWAY) < taken(MEASURE_AWAY) { -MEASURE_AWAY } else { MEASURE_AWAY }
    }
}

struct MeasureDialog {
    ids: Vec<u32>,
    was: Vec<(u8, String)>,
    /// That of the drawing.
    unit: Unit,
    now: MeasureLook,
}

impl App {
    pub(super) fn open_measure_dialog(&mut self) {
        let Some(s) = self.shapes_to_style() else { return };
        let lines: Vec<(u32, MeasureLook)> = s.iter().filter_map(|f| Some((f.id, f.measure?))).collect();
        let Some(now) = lines.first().map(|l| l.1) else { return self.notify("Elige antes una línea de cota") };
        let Some(unit) = self.slides().and_then(|v| v.editor.as_ref()).map(|e| e.scale().unit) else { return };
        let was = vec![(DISTANCE, trim(now.distance / CM))];
        self.open_dialog(Box::new(MeasureDialog { ids: lines.iter().map(|l| l.0).collect(), was: was.clone(), unit, now }), was, DISTANCE);
    }
}

impl Content for MeasureDialog {
    fn title(&self) -> String {
        "Línea de cota".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let units = std::iter::once(trf!("La del dibujo ({})", self.unit.name())).chain(Unit::ALL.iter().map(|u| u.name().to_string())).collect();
        let place = ["Encima de la línea", "En la línea", "Debajo de la línea"].map(|s| crate::lang::tr(s).to_string());
        vec![
            vec![tag("Distancia a lo que mide (cm)"), Control::TextField { id: DISTANCE, width: 80. }],
            vec![tag("Texto"), Control::Dropdown { id: PLACE, width: 190., options: place.into(), selected: self.now.place as usize }],
            vec![tag("Decimales"), Control::Dropdown { id: DECIMALS, width: 80., options: (0..=MeasureLook::MOST_DECIMALS).map(|k| k.to_string()).collect(), selected: self.now.decimals as usize }],
            vec![tag("Unidad"), Control::Dropdown { id: UNIT, width: 190., options: units, selected: self.now.unit.map_or(0, |u| 1 + u as usize) }],
            vec![Control::Checkbox { id: SHOW, text: "Escribir la unidad".into(), on: self.now.show_unit }],
        ]
    }
    fn touch(&mut self, _app: &mut App, _d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(PLACE, k) => self.now.place = MeasurePlace::ALL[k as usize % 3],
            Act::Choose(DECIMALS, k) => self.now.decimals = (k as u8).min(MeasureLook::MOST_DECIMALS),
            Act::Choose(UNIT, k) => self.now.unit = (k as usize).checked_sub(1).and_then(|k| Unit::ALL.get(k).copied()),
            Act::Toggle(SHOW) => self.now.show_unit = !self.now.show_unit,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let mut look = self.now;
        if let Some(v) = changed(d, &self.was, DISTANCE, -50., 50.)? {
            look.distance = v * CM;
        }
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_measure(v.current, &self.ids, &look));
        Ok(())
    }
}

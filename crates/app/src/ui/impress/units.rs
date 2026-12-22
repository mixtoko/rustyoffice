//! Measures as they are shown (centimetres or inches, as in Preferences), the distance between
//! the dots of the grid, and what the status bar says of the chosen shapes.
use super::super::dialog::{number, Content, Control, Dialog};
use super::objects::{cm, trim};
use super::*;
use crate::settings::{self, Units};
use std::cell::Cell;

/// Setting with the distance between the dots of the grid, in points.
const GRID_KEY: &str = "rejilla";
const STEP: u8 = 10;

thread_local! {
    static NOW: Cell<Option<(Units, f32)>> = const { Cell::new(None) };
}
fn now() -> (Units, f32) {
    NOW.get().unwrap_or_else(|| {
        // Tests do not depend on the language of the system.
        let v = if cfg!(test) { (Units::Cm, stroke::GRID) } else { (settings::units(), settings::current().value(GRID_KEY).and_then(|v| v.parse().ok()).filter(|v| (1. ..=720.).contains(v)).unwrap_or(stroke::GRID)) };
        NOW.set(Some(v));
        v
    })
}
/// The settings changed: they are read again.
pub(in crate::ui) fn forget() {
    NOW.set(None);
}
pub(super) fn unit() -> Units {
    now().0
}
/// Distance between the dots of the grid, in points.
pub(in crate::ui) fn grid_step() -> f32 {
    now().1
}
/// The name of a field in the interface language, with the unit in use.
pub(super) fn label(s: &str) -> String {
    match unit() {
        Units::Inches if s.contains("(cm)") => crate::lang::tr(s).replace("(cm)", "(in)"),
        _ => s.to_string(),
    }
}

impl SlidesView {
    /// Where the chosen shapes are and what they measure, also while they are being changed.
    pub(in crate::ui) fn place_status(&self) -> String {
        let b = match self.gesture {
            Gesture::Create { from, until } => [from.0.min(until.0), from.1.min(until.1), (from.0 - until.0).abs(), (from.1 - until.1).abs()],
            Gesture::Size { bbox, .. } | Gesture::SizeAll { bbox, .. } => bbox,
            _ => {
                if self.sel.is_empty() {
                    return String::new();
                }
                let sel: std::collections::HashSet<u32> = self.sel.iter().copied().collect();
                let all = self.shapes().iter().filter(|f| sel.contains(&f.id)).map(|f| {
                    // A line says no turn: it is where it is seen.
                    let (sin, cos) = if f.line { f.rotation.to_radians().sin_cos() } else { (0., 1.) };
                    let [x, y, w, h] = f.bbox;
                    let (w2, h2) = ((w * cos).abs() + (h * sin).abs(), (w * sin).abs() + (h * cos).abs());
                    [x + (w - w2) / 2., y + (h - h2) / 2., w2, h2]
                });
                let Some(b) = all.map(|c| [c[0], c[1], c[0] + c[2], c[1] + c[3]]).reduce(|a, c| [a[0].min(c[0]), a[1].min(c[1]), a[2].max(c[2]), a[3].max(c[3])]) else { return String::new() };
                let d = match self.gesture {
                    Gesture::Move { d, .. } => d,
                    _ => (0., 0.),
                };
                [b[0] + d.0, b[1] + d.1, b[2] - b[0], b[3] - b[1]]
            }
        };
        let u = if unit() == Units::Inches { "in" } else { "cm" };
        let turn = match self.gesture {
            Gesture::Rotate { g, .. } => g,
            _ => match self.sel[..] {
                [id] => self.shape(id).filter(|f| !f.line).map_or(0., |f| f.rotation),
                _ => 0.,
            },
        };
        let turn = if turn.abs() < 0.05 { String::new() } else { format!("     {}°", trim(turn)) };
        // Drawn to scale: what it stands for, as the dimension lines say it.
        if let Some(s) = self.editor.as_ref().map(|e| e.scale()).filter(|s| s.paper != s.real) {
            let v = b.map(|p| trim(s.value(p) as f32));
            let u = s.unit.name();
            return format!("     X {}  Y {} {u}     {} × {} {u}{turn}     {}:{}", v[0], v[1], v[2], v[3], s.paper, s.real);
        }
        format!("     X {}  Y {} {u}     {} × {} {u}{turn}", cm(b[0]), cm(b[1]), cm(b[2]), cm(b[3]))
    }
}

struct Step;
impl App {
    pub(super) fn open_grid_step(&mut self) {
        self.open_dialog(Box::new(Step), vec![(STEP, cm(grid_step()))], STEP);
    }
}
impl Content for Step {
    fn title(&self) -> String {
        "Rejilla".into()
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Column(240., vec![vec![Control::Label(label("Distancia entre puntos (cm)"))]]), Control::TextField { id: STEP, width: 80. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let k = unit().points() as f64;
        let (a, b) = (1. / k, 720. / k);
        // What its two decimals round away is still the least one.
        let v = number(d.text(STEP)).filter(|v| (a - 0.005..=b + 0.005).contains(v)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(STEP).trim(), trim(a as f32), trim(b as f32)))?;
        let step = ((v * k) as f32).clamp(1., 720.);
        let r = settings::change(|s| s.set(GRID_KEY, step.to_string()));
        NOW.set(Some((unit(), step)));
        if let Some(v) = app.slides() {
            v.extra.snaps.grid = true;
        }
        r
    }
}

/// Until dropped, this thread measures so.
#[cfg(test)]
pub(in crate::ui) fn pretend(u: Units) -> impl Drop {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            forget();
        }
    }
    NOW.set(Some((u, stroke::GRID)));
    Back
}

//! Shapes between two others, and shapes that lean: with numbers, or with the mouse from the
//! middle of a side with Ctrl.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::objects::trim;
use super::transform::{around, extent};
use super::*;
use presentation::edit::{Slant, StepLook, Steps, MAX_SLANT};

const STEPS: u8 = 10;
const COLORS: u8 = 11;
const GROUPED: u8 = 12;
pub(super) const ACROSS: u8 = 13;
const DOWN: u8 = 14;

/// What was chosen the last time is what is offered.
#[derive(Clone, Copy)]
struct Blend {
    colors: bool,
    grouped: bool,
}
struct Lean {
    ids: Vec<u32>,
}

impl App {
    pub(super) fn open_blend(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        if self.affected().len() != 2 {
            return self.notify("Elige dos formas");
        }
        self.open_dialog(Box::new(Blend { colors: true, grouped: true }), vec![(STEPS, "8".into())], STEPS);
    }
    pub(super) fn open_slant(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        if ids.is_empty() {
            return self.notify("Elige antes una forma");
        }
        self.open_dialog(Box::new(Lean { ids }), vec![(ACROSS, "0".into()), (DOWN, "0".into())], ACROSS);
    }
    /// Around the middle of all of them. Says whether it could be done.
    pub(super) fn slant(&mut self, ids: &[u32], s: Slant) -> bool {
        let done = self.with_slides(|v, f| {
            v.ensure(f);
            v.leave_text();
            let Some(b) = v.box_around(ids) else { return Ok(None) };
            let c = (b[0] + b[2] / 2., b[1] + b[3] / 2.);
            v.editor.as_mut().ok_or("no se puede editar")?.slant_shapes(v.current, ids, s, c)
        });
        if let Some(Some(e)) = &done {
            self.notify(trf!("Se han inclinado las demás: {}", crate::lang::tr(e)));
        }
        done.is_some()
    }
}
impl SlidesView {
    /// The box around some shapes, turned as they are.
    pub(super) fn box_around(&self, ids: &[u32]) -> Option<[f32; 4]> {
        around(ids.iter().filter_map(|id| self.shape(*id)).map(|f| extent(f.bbox, f.rotation)))
    }
    /// The middle of a side of the box taken with Ctrl.
    pub(super) fn slant_grip(&self, handle: u8, x: f32, y: f32) -> Option<Gesture> {
        let from = self.to_slide(x, y);
        (handle < 8 && handle % 2 == 1).then(|| Gesture::Slant { handle, box0: self.box_around(&self.sel).unwrap_or_default(), from, s: Slant::default() })
    }
    pub(super) fn slant_drag(&mut self, sx: f32, sy: f32) {
        let shift = self.extra.mods.shift;
        let Gesture::Slant { handle, box0, from, ref mut s } = self.gesture else { return };
        let (dx, dy) = (sx - from.0, sy - from.1);
        // The side taken goes with the mouse, and the one across from it the other way.
        let degrees = |d: f32, side: f32| {
            let g = (2. * d).atan2(side.max(1.)).to_degrees();
            let step = if shift { 15. } else { 1. };
            ((g / step).round() * step).clamp(-MAX_SLANT, MAX_SLANT)
        };
        *s = match handle {
            1 => Slant { across: degrees(dx, box0[3]), down: 0. },
            5 => Slant { across: degrees(-dx, box0[3]), down: 0. },
            3 => Slant { across: 0., down: degrees(dy, box0[2]) },
            _ => Slant { across: 0., down: degrees(-dy, box0[2]) },
        };
    }
    /// How the boxes of the shapes would be.
    pub(super) fn slant_marks(&self, o: &mut Vec<Command>, t: &Theme) {
        let Gesture::Slant { box0: b, s, .. } = self.gesture else { return };
        let c = (b[0] + b[2] / 2., b[1] + b[3] / 2.);
        for f in self.sel.iter().filter_map(|id| self.shape(*id)) {
            let [x, y, w, h] = f.bbox;
            let p = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|p| self.to_screen(None, s.point(if f.rotation == 0. { p } else { paint::rotate(p, f, f.rotation) }, c)));
            for k in 0..4 {
                let (a, b) = (p[k], p[(k + 1) % 4]);
                o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.2, color: t.accent, dash: render::Dash::Dashed });
            }
        }
    }
}

impl Content for Blend {
    fn limits(&self, _: u8) -> Option<(f64, f64)> {
        Some((1., presentation::blend::MAX_STEPS as f64))
    }
    fn title(&self) -> String {
        "Disolvencia".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Column(260., vec![vec![Control::Label("Número de formas intermedias".into())]]), Control::TextField { id: STEPS, width: 80. }],
            vec![Control::Checkbox { id: COLORS, text: "Pasar también del color y la línea de una a los de la otra".into(), on: self.colors }],
            vec![Control::Checkbox { id: GROUPED, text: "Agrupar el resultado".into(), on: self.grouped }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(COLORS) => self.colors = !self.colors,
            Act::Toggle(GROUPED) => self.grouped = !self.grouped,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let most = presentation::blend::MAX_STEPS;
        let steps = number(d.text(STEPS)).filter(|v| (1. ..=most as f64).contains(v) && v.fract() == 0.).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(STEPS).trim(), 1, most))? as usize;
        let how = *self;
        app.with_slides(|v, f| {
            v.ensure(f);
            v.leave_text();
            let s: Vec<&ShapeView> = v.sel.iter().filter_map(|id| v.shape(*id)).collect();
            let [a, b] = s[..] else { return Err("Elige dos formas".into()) };
            let look = |f: &ShapeView| StepLook { fill: f.look.fill, transparency: f.look.transparency.unwrap_or(0.), line: f.look.line };
            let s = Steps { steps, looks: how.colors.then(|| [look(a), look(b)]), grouped: how.grouped };
            let ids = [(a.id, a.bbox), (b.id, b.bbox)];
            v.sel = v.editor.as_mut().ok_or("no se puede editar")?.blend_shapes(v.current, ids, &s)?;
            Ok(())
        });
        Ok(())
    }
}
impl Content for Lean {
    fn title(&self) -> String {
        "Inclinar".into()
    }
    fn width(&self) -> f32 {
        460.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let row = |s: &str, id: u8| vec![Control::Column(300., vec![vec![Control::Label(s.into())]]), Control::TextField { id, width: 80. }];
        vec![
            row("La parte de arriba hacia la derecha (°)", ACROSS),
            row("El lado derecho hacia abajo (°)", DOWN),
            vec![Control::Text(crate::lang::tr("También con el ratón: arrastra con Ctrl el tirador del centro de un lado").into())],
        ]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let n = |id: u8| number(d.text(id)).map(|v| v as f32).filter(|v| v.abs() <= MAX_SLANT).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), trim(-MAX_SLANT), trim(MAX_SLANT)));
        let s = Slant { across: n(ACROSS)?, down: n(DOWN)? };
        app.slant(&self.ids, s);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::curve_edit::{curve, CurveCmd};
    use super::*;
    use crate::ui::tests::Bench;

    fn bench(shapes: &[(&'static str, [f32; 4])]) -> (Bench, Vec<u32>) {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let ids: Vec<u32> = shapes.iter().map(|(p, c)| v.editor.as_mut().unwrap().insert_geometry(0, "x", p, *c).unwrap()).collect();
        v.sel = ids.clone();
        b.paint();
        (b, ids)
    }
    fn how_many(b: &mut Bench) -> usize {
        b.paint();
        b.app.slides().unwrap().shapes().len()
    }

    #[test]
    fn the_dialog_puts_shapes_between_two() {
        let (mut b, ids) = bench(&[("rect", [100., 100., 80., 60.]), ("ellipse", [400., 300., 80., 60.])]);
        assert!(b.app.menu_with(curve(CurveCmd::Blend)).is_some());
        b.app.make(curve(CurveCmd::Blend));
        for s in ["0", "1,5", "2.4", "abc", ""] {
            b.app.dialog.as_mut().unwrap().set(STEPS, s);
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_some(), "«{s}» is not a number of steps");
        }
        b.app.dialog.as_mut().unwrap().set(STEPS, "3");
        b.app.dialog_action(Act::Toggle(GROUPED));
        b.app.dialog_action(Act::Accept);
        assert_eq!((how_many(&mut b), b.app.slides().unwrap().sel.len()), (5, 5));
        b.app.make(Action::Undo);
        assert_eq!(how_many(&mut b), 2);
        // With one there is nothing to go to.
        b.app.slides().unwrap().sel = ids[..1].to_vec();
        assert_eq!(b.app.menu_with(curve(CurveCmd::Blend)), None);
        b.app.make(curve(CurveCmd::Blend));
        assert!(b.app.dialog.is_none());
    }
    #[test]
    fn the_dialog_and_the_mouse_make_it_lean() {
        let (mut b, ids) = bench(&[("rect", [100., 100., 100., 100.])]);
        let wide = |b: &mut Bench| {
            b.paint();
            b.app.slides().unwrap().shape(ids[0]).unwrap().bbox[2]
        };
        assert!(b.app.menu_with(curve(CurveCmd::Slant)).is_some());
        b.app.make(curve(CurveCmd::Slant));
        b.app.dialog.as_mut().unwrap().set(ACROSS, "45");
        b.app.dialog_action(Act::Accept);
        assert!((wide(&mut b) - 200.).abs() < 0.1);
        b.app.make(Action::Undo);
        assert!((wide(&mut b) - 100.).abs() < 0.1);
        // The middle of the top, to the right.
        b.app.slides().unwrap().sel = ids.clone();
        b.paint();
        let at = |b: &mut Bench, p: (f32, f32)| b.app.slides().unwrap().to_screen(None, p);
        let (p, q) = (at(&mut b, (150., 100.)), at(&mut b, (200., 100.)));
        let ctrl = Mods { ctrl: true, ..Default::default() };
        b.app.press(p.0, p.1, ctrl, 1);
        b.app.modifiers(ctrl);
        b.app.move_to(q.0, q.1);
        b.paint();
        // How it would be is seen before letting go: its corner, out of the box it had.
        let (c, d) = (at(&mut b, (205., 95.)), at(&mut b, (255., 130.)));
        let marks = (c.1 as usize..d.1 as usize).flat_map(|y| (c.0 as usize..d.0 as usize).map(move |x| (x, y))).filter(|p| b.pixel(p.0, p.1) != 0xFFFFFF).count();
        assert!(marks > 20, "{marks}");
        b.app.release(q.0, q.1);
        assert!((wide(&mut b) - 200.).abs() < 4., "{}", wide(&mut b));
        // Without Ctrl it is made larger, as always; taken and let go, nothing.
        b.app.make(Action::Undo);
        b.paint();
        b.app.press(p.0, p.1, ctrl, 1);
        b.app.release(p.0, p.1);
        assert!((wide(&mut b) - 100.).abs() < 0.1);
    }
}

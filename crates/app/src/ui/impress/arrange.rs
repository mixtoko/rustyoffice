//! Copies set apart, and the format painter.
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::super::measures::{self, CM};
use super::objects::{cm, trim};
use super::*;
use presentation::edit::Series;
use presentation::{GlyphInfo, TextView};

const COPIES: u8 = 10;
const RIGHT: u8 = 11;
const DOWN: u8 = 12;
const TURN: u8 = 13;
const WIDER: u8 = 14;
const TALLER: u8 = 15;
const COLORED: u8 = 16;
const FIRST: u8 = 17;
const LAST: u8 = 18;
/// How far Ctrl+D leaves the first copy, in points.
const APART: f32 = 18.;

/// The last copy made with Ctrl+D: another one goes as far as this one was taken.
#[derive(Clone, Debug, Default)]
pub(in crate::ui) struct LastCopy {
    ids: Vec<u32>,
    from: [f32; 4],
}
struct Duplicate {
    /// With the first and the last colour.
    colored: bool,
    colors: (u32, u32),
}

/// How the first letter of a text is, or would be.
pub(super) fn first_letter(tv: &TextView) -> Option<GlyphInfo> {
    tv.checkpoints.first().map(|h| h.letter.clone()).or_else(|| tv.paragraphs.first().map(|p| p.letter.clone()))
}

impl SlidesView {
    /// Format of the letter at the cursor, or of the first one of what is chosen.
    pub(super) fn current_letter(&self) -> Option<GlyphInfo> {
        match &self.text {
            Some(t) => {
                text_moves::letter_at(self.current_text_view()?, t.cur, t.anchor)
            }
            None => {
                let f = self.shape(*self.sel.first()?)?;
                let tv = f.text.as_ref().or(f.cells.first().map(|c| &c.text))?;
                first_letter(tv)
            }
        }
    }
    /// Shapes chosen with their box and turn.
    fn placed(&self) -> Vec<(u32, [f32; 4], f32)> {
        self.sel.iter().filter_map(|id| self.shape(*id)).map(|f| (f.id, f.bbox, f.rotation)).collect()
    }
}

impl App {
    /// Ctrl+D with shapes chosen.
    pub(super) fn duplicate_apart(&mut self) {
        self.with_slides(|v, f| {
            v.ensure(f);
            let s = v.placed();
            let Some(first) = s.first() else { return Ok(()) };
            let d = match v.extra.last_copy.as_ref().filter(|c| c.ids == v.sel) {
                Some(c) => (first.1[0] - c.from[0], first.1[1] - c.from[1]),
                None => (APART, APART),
            };
            let from = first.1;
            let ids = v.editor.as_mut().ok_or("no se puede editar")?.duplicate_shapes(v.current, &s, 1, d, 0.)?;
            v.extra.last_copy = Some(LastCopy { ids: ids.clone(), from });
            v.sel = ids;
            Ok(())
        });
    }
    pub(super) fn open_duplicate(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        v.leave_text();
        if v.sel.is_empty() {
            return self.notify("Elige antes un objeto");
        }
        let first = match v.shape(v.sel[0]).map(|s| (&s.look.fill, s.look.line)) {
            Some((presentation::FillLook::Solid(c), _)) => *c,
            Some((_, Some(l))) => l.color,
            _ => 0x4472C4,
        };
        let what = Duplicate { colored: false, colors: (first, 0xFFFFFF) };
        self.open_dialog(Box::new(what), vec![(COPIES, "1".into()), (RIGHT, cm(APART)), (DOWN, cm(APART)), (TURN, "0".into()), (WIDER, "0".into()), (TALLER, "0".into())], COPIES);
    }
    /// Takes the look of the shape, or only that of the letters if a text is being written.
    pub(super) fn copy_look(&mut self) -> Option<presentation::edit::Look> {
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        v.ensure(fonts);
        let id = v.text.as_ref().map(|t| t.shape).or(v.sel.first().copied())?;
        let (letter, para, i) = (v.current_letter(), v.current_paragraph(), v.current);
        let at = v.text.as_ref().filter(|t| t.body != 0).map(|t| (t.body, BodyPos { p: t.range().0.p, i: t.range().0.i + (t.cur != t.anchor) as usize }));
        v.editor.as_mut()?.pick_look(i, id, at, letter, para).ok()
    }
    /// After a click on the slide with the brush. Where there is nothing, it is kept.
    pub(in crate::ui) fn brush_slides(&mut self) {
        if self.brush.is_some() && !self.affected().is_empty() {
            self.use_brush();
        }
    }
    pub(super) fn paste_look(&mut self, l: &presentation::edit::Look) {
        let ids = self.affected();
        let text = self.slides().and_then(|v| v.text.clone());
        let Some(t) = text else {
            self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.put_look(v.current, &ids, l));
            return;
        };
        self.with_slides(|v, f| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let (mut a, mut b) = t.range();
            // With nothing chosen, the word at the cursor.
            if a == b {
                let s = e.logical(i, t.body, a.p);
                let (x, y) = text_moves::word_at(&s, a.i);
                (a.i, b.i) = (x, y);
            }
            let body = e.put_look_on_text(i, t.shape, t.body, a, b, l)?;
            if let Some(x) = &mut v.text {
                x.body = body;
            }
            v.relayout(t.shape, f);
            Ok(())
        });
    }
}

impl Content for Duplicate {
    fn follows_theme(&self) -> bool {
        false
    }
    fn limits(&self, id: u8) -> Option<(f64, f64)> {
        Some(match id {
            COPIES => (1., 100.),
            _ if id != FIRST && id != LAST => (f64::MIN, f64::MAX),
            _ => return None,
        })
    }
    fn title(&self) -> String {
        crate::lang::trc("forma", "Duplicar").into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let row = |s: &str, id: u8| vec![Control::Column(260., vec![vec![Control::Label(units::label(s))]]), Control::TextField { id, width: 80. }];
        let mut v = vec![
            row("Número de copias", COPIES),
            row("Desplazamiento a la derecha (cm)", RIGHT),
            row("Desplazamiento hacia abajo (cm)", DOWN),
            row("Giro de cada copia (°)", TURN),
            row("Aumento del ancho (cm)", WIDER),
            row("Aumento del alto (cm)", TALLER),
            vec![Control::Checkbox { id: COLORED, text: "Cambiar el color de una copia a otra".into(), on: self.colored }],
        ];
        if self.colored {
            v.push(vec![Control::Label("Del color".into()), Control::Color { id: FIRST, color: Some(self.colors.0) }, Control::Label("al color".into()), Control::Color { id: LAST, color: Some(self.colors.1) }]);
        }
        v
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let n = |id: u8, a: f64, b: f64| number(d.text(id)).filter(|v| (a..=b).contains(v)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), trim(a as f32), trim(b as f32)));
        let away = |id: u8| measures::between(d.text(id), -140. * CM..=140. * CM);
        let (copies, x, y, turn) = (whole(n(COPIES, 1., 100.)?)? as usize, away(RIGHT)?, away(DOWN)?, n(TURN, -360., 360.)? as f32);
        let series = Series { copies, step: (x, y), turn, grow: (away(WIDER)?, away(TALLER)?), colors: self.colored.then_some(self.colors) };
        app.with_slides(|v, f| {
            v.ensure(f);
            let s = v.placed();
            let ids = v.editor.as_mut().ok_or("no se puede editar")?.duplicate_series(v.current, &s, series)?;
            v.sel = ids;
            Ok(())
        });
        Ok(())
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(COLORED) => self.colored = !self.colored,
            Act::Color(FIRST, Some(c)) => self.colors.0 = c,
            Act::Color(LAST, Some(c)) => self.colors.1 = c,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::objects::{obj, OpO};
    use super::*;
    use crate::ui::tests::Bench;

    fn bench() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_shape(0, 0, [100., 100., 80., 60.]).unwrap();
        v.sel = vec![id];
        b.paint();
        (b, id)
    }
    fn chosen(b: &mut Bench) -> [f32; 4] {
        b.paint();
        let v = b.app.slides().unwrap();
        v.shape(v.sel[0]).unwrap().bbox
    }

    #[test]
    fn copies_go_on_where_the_last_one_was_left() {
        let (mut b, _) = bench();
        let ctrl = Mods { ctrl: true, ..Default::default() };
        b.app.key(Key::Char('d'), ctrl, None);
        let c = chosen(&mut b);
        assert!((c[0] - 118.).abs() < 0.1 && (c[1] - 118.).abs() < 0.1);
        // Taken somewhere else, the next one goes as far again.
        let v = b.app.slides().unwrap();
        let id = v.sel[0];
        v.editor.as_mut().unwrap().set_boxes(0, &[(id, [200., 100., 80., 60.])]).unwrap();
        b.paint();
        b.app.key(Key::Char('d'), ctrl, None);
        let c = chosen(&mut b);
        assert!((c[0] - 300.).abs() < 0.1 && (c[1] - 100.).abs() < 0.1, "{c:?}");
    }
    #[test]
    fn dialog_and_steps() {
        let (mut b, id) = bench();
        b.app.key(Key::F3, Mods { shift: true, ..Default::default() }, None);
        b.app.dialog.as_mut().unwrap().set(COPIES, "3");
        b.app.dialog_action(Act::Accept);
        let c = chosen(&mut b);
        assert!((c[0] - 154.).abs() < 0.6, "{c:?}");
        b.app.make(Action::Undo);
        b.paint();
        let v = b.app.slides().unwrap();
        v.sel = vec![id];
        let n = v.shapes().len();
        v.editor.as_mut().unwrap().insert_shape(0, 2, [0., 0., 10., 10.]).unwrap();
        b.paint();
        b.app.make(obj(OpO::Step(true)));
        b.paint();
        assert_eq!(b.app.slides().unwrap().shapes()[n].id, id);
    }
    #[test]
    fn copies_grow_and_go_from_one_colour_to_another() {
        let (mut b, _) = bench();
        b.app.key(Key::F3, Mods { shift: true, ..Default::default() }, None);
        for (id, s) in [(COPIES, "2"), (WIDER, "1"), (TALLER, "-0,5")] {
            b.app.dialog.as_mut().unwrap().set(id, s);
        }
        b.app.dialog_action(Act::Toggle(COLORED));
        b.app.dialog_action(Act::Color(FIRST, Some(0xFF0000)));
        b.app.dialog_action(Act::Color(LAST, Some(0x00FF00)));
        b.paint();
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        let c = chosen(&mut b);
        assert!((c[2] - 80. - 2. * CM).abs() < 0.1 && (c[3] - 60. + CM).abs() < 0.1, "{c:?}");
        let v = b.app.slides().unwrap();
        assert_eq!(v.shape(v.sel[0]).unwrap().look.fill, presentation::FillLook::Solid(0x00FF00));
    }
    #[test]
    fn format_painter() {
        let (mut b, id) = bench();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        let other = e.insert_shape(0, 2, [300., 100., 80., 60.]).unwrap();
        e.set_color(0, &[id], false, Some(0x00AA00)).unwrap();
        b.paint();
        b.app.make(Action::Letters(letters::Op::Brush));
        // Nowhere, it stays; on the shape, it paints.
        let v = b.app.slides().unwrap();
        v.sel.clear();
        b.app.brush_slides();
        assert!(b.app.brush.is_some());
        let v = b.app.slides().unwrap();
        v.sel = vec![other];
        b.app.brush_slides();
        assert!(b.app.brush.is_none());
        b.paint();
        let v = b.app.slides().unwrap();
        let f = v.shape(other).unwrap().clone();
        let green = v.sheet.as_ref().unwrap().page.commands[f.commands.0..f.commands.1].iter().any(|c| matches!(c, Command::Figure(g) if matches!(g.fill, Some(render::Paint::Solid(0x00AA00, _)))));
        assert!(green);
    }
}

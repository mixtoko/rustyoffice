//! The small bar that comes up by a text chosen with the mouse, with what is most used for it. It is
//! faint until the mouse goes to it, and goes away with the keyboard, with a click or by leaving it.
use super::*;

pub(in crate::ui) const KEY: &str = "barra_al_elegir";
const ROW: f32 = 30.;
const PAD: f32 = 5.;
/// Between it and the text.
const GAP: f32 = 10.;
/// How far the mouse goes before it leaves, and how near it has to be to see it whole.
const FAR: f32 = 240.;
const NEAR: f32 = 6.;

/// 0: not asked yet, 1: it comes up, 2: it does not.
static WANTED: AtomicU8 = AtomicU8::new(0);
pub(in crate::ui) fn wanted() -> bool {
    if WANTED.load(Relaxed) == 0 {
        set(cfg!(test) || crate::settings::reread().value(KEY) != Some("no"));
    }
    WANTED.load(Relaxed) == 1
}
pub(in crate::ui) fn set(on: bool) {
    WANTED.store(if on { 1 } else { 2 }, Relaxed);
}

#[derive(Default)]
pub(in crate::ui) struct Mini {
    /// The button was pressed over a text, and not over a bar.
    on_text: bool,
    /// Its tab, and the middle and the two edges of what it goes by: over it or under it.
    by: Option<(u64, By)>,
    /// Where it was painted, and which ones are its buttons.
    at: Option<Rect>,
    areas: (usize, usize),
    near: bool,
}
#[derive(Clone, Copy)]
struct By {
    x: f32,
    top: f32,
    bottom: f32,
    under: bool,
}

fn distance(c: Rect, (x, y): (f32, f32)) -> f32 {
    let (dx, dy) = ((c[0] - x).max(x - c[0] - c[2]).max(0.), (c[1] - y).max(y - c[1] - c[3]).max(0.));
    dx.hypot(dy)
}
/// A colour that lets most of the paper through.
fn faint(c: u32, paper: u32) -> u32 {
    bar::half(bar::half(c, paper), paper)
}

impl App {
    /// Which of the areas are its buttons. A screen reader does not hear of them.
    pub(in crate::ui) fn mini_bar_areas(&self) -> std::ops::Range<usize> {
        self.ribbon.mini.areas.0..self.ribbon.mini.areas.1
    }
    /// The areas are being made again.
    pub(in crate::ui) fn mini_bar_new_frame(&mut self) {
        self.ribbon.mini.areas = (0, 0);
    }
    /// Outside of painting: what was under it can be pressed at once.
    pub(in crate::ui) fn hide_mini_bar(&mut self) {
        self.ribbon.mini.by = None;
        if self.ribbon.mini.at.take().is_some() {
            let (a, b) = self.ribbon.mini.areas;
            self.areas.iter_mut().take(b).skip(a).for_each(|z| z.0 = [0.; 4]);
        }
    }
    pub(super) fn is_mini_bar_at(&self, x: f32, y: f32) -> bool {
        self.ribbon.mini.at.is_some_and(|c| inside(c, x, y))
    }
    /// Something it opened is still over it.
    fn mini_bar_waits(&self) -> bool {
        self.menu.is_some() || self.picker_is_open()
    }
    pub(in crate::ui) fn mini_bar_key(&mut self) {
        if !self.mini_bar_waits() {
            self.hide_mini_bar();
        }
    }
    pub(in crate::ui) fn mini_bar_press(&mut self, (x, y): (f32, f32), m: Mods) {
        // With Ctrl or Shift, more text is being chosen.
        if self.mini_bar_waits() || m == Mods::default() && self.ribbon.mini.at.is_some_and(|c| inside(c, x, y)) {
            self.ribbon.mini.on_text = false;
            return;
        }
        self.hide_mini_bar();
        let plain = m == Mods::default();
        let cell = matches!(self.area(x, y), Some(Action::TextField(FieldId::Cell | FieldId::Formula)));
        self.ribbon.mini.on_text = plain && (cell || self.area(x, y).is_none() && inside(self.content, x, y));
    }
    /// The button of the mouse was let go: the bar comes up if there is a text chosen with it.
    pub(in crate::ui) fn mini_bar_release(&mut self, (x, y): (f32, f32), selecting: bool) {
        if !std::mem::take(&mut self.ribbon.mini.on_text) || !selecting || !wanted() || self.modal() || self.is_reading() || !self.has_text_selection() {
            return;
        }
        let up = y < self.pressed.1;
        let cell = self.is_editing();
        let size = self.appearance().map_or(12., |e| e.size).clamp(6., 200.);
        let caret = self.caret_area();
        let Some(p) = self.tabs.get(self.current) else { return };
        let by = match &p.view {
            View::Word(v) => {
                let Some((top, bottom)) = v.selected_span() else { return };
                By { x, top, bottom, under: !up && bottom - top > 2. * size * v.k() * 1.6 }
            }
            View::Slides(v) => {
                let line = size * v.zoom() * v.extra.fitting;
                By { x, top: y.min(self.pressed.1) - line, bottom: y.max(self.pressed.1) + line, under: !up && y - self.pressed.1 > line }
            }
            View::Sheet(_) if cell => {
                // In the cell or in the formula bar, whichever it was chosen in.
                let field = self.areas.iter().rev().find(|z| matches!(z.1, Action::TextField(FieldId::Cell | FieldId::Formula)) && inside(z.0, self.pressed.0, self.pressed.1));
                let c = field.map_or(caret, |z| z.0);
                By { x, top: c[1], bottom: c[1] + c[3], under: false }
            }
            _ => return,
        };
        self.ribbon.mini = Mini { by: Some((p.id, by)), ..Default::default() };
    }
    /// Whether it looks another way with the mouse there.
    pub(in crate::ui) fn mini_bar_move(&mut self, x: f32, y: f32) -> bool {
        if self.mini_bar_waits() {
            return false;
        }
        let Some(c) = self.ribbon.mini.at else { return false };
        let d = distance(c, (x, y));
        if d > FAR {
            self.hide_mini_bar();
            return true;
        }
        std::mem::replace(&mut self.ribbon.mini.near, d < NEAR) != (d < NEAR)
    }
    pub(in crate::ui) fn paint_mini_bar(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let Some((tab, by)) = self.ribbon.mini.by else { return };
        if self.tabs.get(self.current).map(|p| p.id) != Some(tab) || self.covered() || !self.mini_bar_waits() && !self.has_text_selection() {
            // The areas are already those of this frame: there is none of its own among them.
            (self.ribbon.mini.by, self.ribbon.mini.at) = (None, None);
            return;
        }
        let k = self.menus_kind();
        let mut v = vec![];
        let mut wide = 0f32;
        for (i, row) in places::mini_bar(k).iter().enumerate() {
            let mut x = PAD;
            for m in *row {
                x = self.lay_mini(&mut v, k, m, Action::MenuOff, x, PAD + i as f32 * ROW, 0);
            }
            wide = wide.max(x);
        }
        let (w, h) = (wide + PAD, 2. * ROW + 2. * PAD - 2.);
        let area = self.content;
        let (over, under) = (by.top - GAP - h, by.bottom + GAP);
        let (fits_over, fits_under) = (over >= area[1], under + h <= area[1] + area[3]);
        let y = match (by.under, fits_over, fits_under) {
            (true, _, true) | (false, false, true) => under,
            (_, true, _) => over,
            // The text fills all that is seen.
            _ => (self.pressed.1 - h - 3. * GAP).clamp(area[1], (area[1] + area[3] - h).max(area[1])),
        };
        let x = (by.x - w / 4.).min(aw - w - 4.).max(4.);
        let c = [x.round(), y.round(), w, h];
        if self.ribbon.mini.at.replace(c).is_none() {
            self.ribbon.mini.near = distance(c, self.mouse) < NEAR;
        }
        let near = self.ribbon.mini.near || self.mini_bar_waits();
        let pale;
        let t = if near {
            o.push(Command::Overlay { x: c[0] + 1., y: c[1] + 2., w, h, color: 0, alpha: 0.12 });
            o.push(Command::Rect { x: c[0], y: c[1], w, h, color: t.bar });
            o.extend(render::frame(c[0], c[1], w, h, 1. / self.e, t.line));
            t
        } else {
            o.push(Command::Overlay { x: c[0], y: c[1], w, h, color: t.bar, alpha: 0.55 });
            let f = |x| faint(x, t.field);
            pale = Theme { line: f(t.line), text: f(t.text), muted: f(t.muted), accent: f(t.accent), active_header: f(t.active_header), over: f(t.over), ..*t };
            &pale
        };
        self.ribbon.mini.areas.0 = self.areas.len();
        self.areas.push((c, Action::MenuOff));
        let mut now = self.appearance();
        let help = self.help.take();
        access::unsaid(|| {
            for b in &v {
                self.paint_button(o, b, (c[0], c[1]), &mut now, &[], t);
            }
        });
        self.ribbon.mini.areas.1 = self.areas.len();
        // Under it, and not where that of the ribbon goes.
        self.help = self.help.take().map(|h| (h.0, h.1, c[1] + c[3] + 4.)).or(help);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn written(make: Action, s: &str) -> Bench {
        let mut b = Bench::new();
        b.action(make);
        b.paint();
        b.type_text(s);
        b.paint();
        b
    }
    /// From one point to another with the button pressed.
    fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
        b.app.move_to(from.0, from.1);
        b.app.press(from.0, from.1, Mods::default(), 1);
        b.app.move_to(to.0, to.1);
        b.app.release(to.0, to.1);
        b.paint();
    }
    fn first_line(b: &Bench) -> Rect {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let t = &v.pages[0].texts[0];
        v.to_screen(0, [t.x, t.y, t.w, t.h])
    }
    fn button(b: &Bench, a: Action) -> (f32, f32) {
        let c = b.app.ribbon.mini.at.unwrap();
        let z = b.app.areas.iter().rev().find(|z| z.1 == a && inside(c, z.0[0], z.0[1])).unwrap().0;
        (z[0] + z[2] / 2., z[1] + z[3] / 2.)
    }
    #[test]
    fn it_comes_with_the_mouse_and_leaves_with_the_keyboard() {
        let mut b = written(Action::NewDocument, "uno dos tres");
        // Not with the keyboard.
        b.app.key(Key::Left, Mods { shift: true, ctrl: true, ..Default::default() }, None);
        b.paint();
        assert!(b.app.ribbon.mini.at.is_none());
        let l = first_line(&b);
        let y = l[1] + l[3] / 2.;
        drag(&mut b, (l[0] + 1., y), (l[0] + l[2] - 1., y));
        let c = b.app.ribbon.mini.at.expect("it is there");
        assert!(c[1] + c[3] < l[1] || c[1] > l[1] + l[3], "it does not cover the text: {c:?} {l:?}");
        // It is seen whole from near, and does its work without leaving.
        let at = button(&b, Action::Bold);
        assert!(!b.app.ribbon.mini.near);
        assert!(b.app.move_to(at.0, at.1).0 && b.app.ribbon.mini.near);
        b.click(at.0, at.1);
        assert!(b.app.appearance().unwrap().bold && b.app.ribbon.mini.at.is_some() && b.app.has_text_selection());
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.paint();
        assert!(b.app.ribbon.mini.at.is_none());
        // Far from it, it leaves too.
        drag(&mut b, (l[0] + 1., y), (l[0] + 5., y));
        if b.app.ribbon.mini.at.is_some() {
            b.app.move_to(l[0], y + 400.);
            assert!(b.app.ribbon.mini.at.is_none());
        }
    }
    #[test]
    fn its_lists_open_by_it() {
        let mut b = written(Action::NewDocument, "uno dos tres");
        let l = first_line(&b);
        let y = l[1] + l[3] / 2.;
        drag(&mut b, (l[0] + 1., y), (l[0] + l[2] - 1., y));
        let at = button(&b, Action::MenuSize);
        b.app.move_to(at.0, at.1);
        b.click(at.0, at.1);
        assert!(b.app.picker_is_open() && b.app.ribbon.mini.at.is_some());
        let p = b.app.picker_place().unwrap();
        assert!((p[0] - at.0).abs() < 60. && (p[1] - at.1).abs() < 30., "{p:?} {at:?}");
    }
    /// Every one of its buttons that opens something, in every application, does it under itself, or beside it
    /// at the bottom of the window.
    #[test]
    fn all_its_lists_open_by_it() {
        let marks = |b: &mut Bench, ribbon: bool| {
            super::in_test(ribbon);
            b.paint();
            let v = b.app.view().map(|v| matches!(v, View::Sheet(_)));
            let c = if let Some(View::Word(_)) = b.app.view() { first_line(b) } else { b.app.caret_area() };
            let y = c[1] + c[3] / 2.;
            if v == Some(false) && !matches!(b.app.view(), Some(View::Word(_))) {
                // A word with two clicks, wherever the line is in its box.
                for down in [0., 20., 40., 60., -20.] {
                    b.app.press(c[0] - 30., y + down, Mods::default(), 1);
                    b.app.release(c[0] - 30., y + down);
                    b.app.press(c[0] - 30., y + down, Mods::default(), 2);
                    b.app.release(c[0] - 30., y + down);
                    b.paint();
                    if b.app.has_text_selection() {
                        break;
                    }
                }
            } else if v == Some(true) {
                drag(b, (c[0], y), (c[0] - 25., y));
            } else {
                drag(b, (c[0] + 1., y), (c[0] + c[2] - 1., y));
            }
            b.app.ribbon.mini.at.expect("it is there")
        };
        for what in 0..4 {
            for ribbon in [false, true] {
                let mut b = match what {
                    0 => written(Action::NewDocument, "uno dos tres"),
                    1 => written(Action::New, "palabra"),
                    2 => Bench::presentation(),
                    _ => {
                        let mut b = Bench::new();
                        b.app.new_drawing();
                        b.paint();
                        b
                    }
                };
                if what == 2 {
                    b.type_text("Un titulo");
                } else if what == 3 {
                    let id = b.app.with_slides(|v, _| v.editor.as_mut().ok_or("")?.insert_text_box(0, [200., 200., 300., 40.])).unwrap();
                    b.app.type_in(id);
                    b.type_text("Un titulo");
                }
                b.paint();
                let bar = marks(&mut b, ribbon);
                let mut n = 0;
                for a in [Action::FontsMenu, Action::MenuSize, Action::MenuColor(false), Action::MenuColor(true), super::MARKS] {
                    let here = b.app.areas.iter().rev().find(|z| z.1 == a && inside(bar, z.0[0] + 1., z.0[1] + 1.)).map(|z| z.0);
                    let Some(z) = here else { continue };
                    n += 1;
                    b.app.move_to(z[0] + z[2] / 2., z[1] + z[3] / 2.);
                    b.click(z[0] + z[2] / 2., z[1] + z[3] / 2.);
                    let (x, y) = match (b.app.picker_place(), &b.app.menu) {
                        (Some(p), _) => (p[0], p[1] + p[3]),
                        (_, Some(m)) => (m.x, m.y),
                        _ => panic!("{what}: {a:?} opens nothing"),
                    };
                    assert!((x - z[0]).abs() < 45. && (y - z[1] - z[3]).abs() < 4., "{what} {ribbon} {a:?}: {x} {y} for {z:?}");
                    b.app.key(Key::Esc, Mods::default(), None);
                    b.paint();
                    assert_eq!(b.app.ribbon.mini.at, Some(bar), "{what}: it is still there");
                }
                assert!(n >= if what == 1 { 3 } else { 4 }, "{what}: {n}");
                super::in_test(false);
            }
        }
    }
    #[test]
    fn a_screen_reader_does_not_hear_of_it() {
        crate::a11y::set_on(true);
        let mut b = written(Action::NewDocument, "uno dos tres");
        let l = first_line(&b);
        let y = l[1] + l[3] / 2.;
        let said = |b: &mut Bench| {
            let t = b.app.access_tree();
            let v: Vec<_> = t.nodes.iter().filter_map(|n| Some((n.1.role(), n.1.label()?.to_string(), n.1.bounds()?))).collect();
            (v, t.focus)
        };
        drag(&mut b, (l[0] + 1., y), (l[0] + l[2] - 1., y));
        assert!(b.app.ribbon.mini.at.is_some());
        let with = said(&mut b);
        // The same selection without it.
        b.app.hide_mini_bar();
        b.paint();
        assert!(b.app.ribbon.mini.at.is_none() && b.app.has_text_selection());
        let without = said(&mut b);
        crate::a11y::set_on(false);
        assert_eq!(with, without);
    }
    #[test]
    fn leaving_while_painting_kills_no_button() {
        let mut b = written(Action::NewDocument, "uno dos tres");
        let l = first_line(&b);
        let y = l[1] + l[3] / 2.;
        drag(&mut b, (l[0] + 1., y), (l[0] + l[2] - 1., y));
        assert!(b.app.ribbon.mini.at.is_some());
        // Another document, with other buttons: it goes when painting.
        b.app.make(Action::New);
        b.app.ribbon.mini.by = b.app.ribbon.mini.by.or(Some((u64::MAX, By { x: 0., top: 0., bottom: 0., under: false })));
        b.app.ribbon.mini.at = Some([0., 0., 10., 10.]);
        b.paint();
        assert!(b.app.ribbon.mini.at.is_none() && b.app.ribbon.mini.by.is_none());
        assert!(b.app.areas.len() > 20 && b.app.areas.iter().all(|z| z.0 != [0.; 4]));
    }
    #[test]
    fn in_a_cell_and_in_a_slide() {
        let mut b = written(Action::New, "palabra");
        let c = b.app.caret_area();
        drag(&mut b, (c[0], c[1] + c[3] / 2.), (c[0] - 25., c[1] + c[3] / 2.));
        assert!(b.app.is_editing() && b.app.has_text_selection());
        let m = b.app.ribbon.mini.at.unwrap();
        assert!(m[1] > c[1] + c[3] || m[1] + m[3] < c[1], "it covers the cell: {m:?} {c:?}");
        let at = button(&b, Action::Italic);
        b.click(at.0, at.1);
        assert!(b.app.is_editing(), "the cell goes on being written");
        let mut b = Bench::presentation();
        b.type_text("Un título");
        b.paint();
        let c = b.app.caret_area();
        drag(&mut b, (c[0] - 200., c[1] + 8.), (c[0] - 90., c[1] + 8.));
        if b.app.has_text_selection() {
            assert!(b.app.ribbon.mini.at.is_some());
        }
    }
}

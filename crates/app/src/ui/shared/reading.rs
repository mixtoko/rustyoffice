//! The reading view of a document: its pages without bars, turned with the arrows, the wheel or
//! the buttons of a small bar below. Nothing can be changed until it is left.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum ReadOp {
    /// Starts or ends it.
    Toggle,
    /// The next pages, or (`true`) those before.
    Turn(bool),
    /// Whole pages, or as wide as the window.
    Wide,
}
const fn order(o: ReadOp) -> Action {
    Action::Shared(Cmd::Reading(o))
}

impl App {
    pub(in crate::ui) fn is_reading(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.is_reading())
    }
    pub(super) fn reading_op(&mut self, o: ReadOp) {
        let wide = self.shared.reads_wide;
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        match o {
            ReadOp::Toggle if v.is_reading() => v.leave_reading(),
            ReadOp::Toggle => {
                // It is read by pages, from the one that is seen.
                v.as_printed(&mut self.fonts);
                v.start_reading(wide);
                self.writer_layout.deselect();
                self.access.pane = None;
                self.brush = None;
            }
            ReadOp::Turn(back) => v.turn_over(back),
            ReadOp::Wide => {
                self.shared.reads_wide = !v.reads_wide();
                v.read_wide(!wide);
            }
        }
    }
    /// The keys while reading. `None`: it is one that does the same as always.
    pub(in crate::ui) fn reading_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if !self.is_reading() || self.focus.is_some() {
            return None;
        }
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        match k {
            Key::Esc if self.query.is_some() => return None,
            Key::Esc => v.leave_reading(),
            Key::Home => v.go_to_page(0),
            Key::End => v.scroll_to(true, f64::MAX),
            Key::Down if v.reads_wide() => v.shift(0., 50.),
            Key::Up if v.reads_wide() => v.shift(0., -50.),
            Key::Right | Key::Down | Key::PageDown => v.turn_over(false),
            Key::Left | Key::Up | Key::PageUp => v.turn_over(true),
            Key::Char(' ') | Key::Enter if !m.ctrl => v.turn_over(m.shift),
            Key::Backspace => v.turn_over(true),
            Key::F3 => return None,
            Key::Tab if m.ctrl => return None,
            Key::Char('f' | 'c' | 'a' | 'e' | 'p' | 'q' | 'w' | 'o' | '+' | '-' | '=' | '0') if m.ctrl && !m.alt && !m.shift => return None,
            Key::Char('j') if m.ctrl && m.shift => return None,
            _ => {}
        }
        Some(None)
    }
    /// A press on the pages: text is chosen to copy it, and links are followed.
    pub(in crate::ui) fn reading_press(&mut self, x: f32, y: f32, m: Mods, times: u32) -> bool {
        if !self.is_reading() {
            return false;
        }
        self.focus = None;
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.press(x, y, m.shift, times);
        }
        self.writer.ctrl = true;
        self.dnd = Drag::Selection;
        true
    }
    pub(in crate::ui) fn reading_menu(&mut self, x: f32, y: f32) -> bool {
        if !self.is_reading() {
            return false;
        }
        self.open_menu(x, y, vec![op("Copiar", "Ctrl+C", Action::Copy), op("Buscar", "Ctrl+F", Action::Find), rule(), op("Salir de la lectura", "Esc", order(ReadOp::Toggle))]);
        true
    }
    /// The wheel turns whole pages, and moves those that are not.
    pub(in crate::ui) fn reading_wheel(&mut self, dy: f64) -> bool {
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        if !v.is_reading() || v.reads_wide() || v.fitted().is_none() || dy == 0. {
            return false;
        }
        // Those of a touchpad come in many small steps.
        let sum = &mut self.shared.read_wheel;
        if sum.signum() != dy.signum() {
            *sum = 0.;
        }
        *sum += dy;
        if sum.abs() >= 40. {
            *sum = 0.;
            v.turn_over(dy < 0.);
        }
        true
    }
    pub(in crate::ui) fn paint_reading_bar(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(View::Word(v)) = self.view() else { return };
        let ((a, b), n, wide) = (v.pages_read(), v.pages.len(), v.reads_wide());
        let (y, h) = (ah - FOOTER_HEIGHT, FOOTER_HEIGHT - 2.);
        o.push(Command::Rect { x: 0., y, w: aw, h: FOOTER_HEIGHT, color: t.bar });
        o.push(Command::Rect { x: 0., y, w: aw, h: 1. / self.e, color: t.line });
        self.areas.push(([0., y, aw, FOOTER_HEIGHT], Action::WriterLayout(super::super::writer_layout::Am::Nothing)));
        let text = if a == b { trf!("Página {} de {}", a, n) } else { trf!("Páginas {} y {} de {}", a, b, n) };
        let middle = self.raw_width(&text, SIZE, false);
        let end = "Salir de la lectura";
        let w = self.width(end, SIZE, false) + 20.;
        // In the middle, or beside the way out in a narrow window.
        let mut x = ((aw - middle) / 2. - 34.).min(aw - w - middle - 80.).max(2.);
        x += self.button(o, "‹", x, y + 1., h, order(ReadOp::Turn(true)), t);
        self.raw_label(o, &text, x + 6., y + FOOTER_HEIGHT / 2., SIZE, t.text, false);
        self.button(o, "›", x + middle + 12., y + 1., h, order(ReadOp::Turn(false)), t);
        self.button(o, end, aw - w - 6., y + 1., h, order(ReadOp::Toggle), t);
        let fit = if wide { "Página entera" } else { "Ancho de página" };
        let left = aw - w - self.width(fit, SIZE, false) - 28.;
        // The way out goes first in a narrow window.
        if left > x + middle + 40. {
            self.button(o, fit, left, y + 1., h, order(ReadOp::Wide), t);
        }
    }
}

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;

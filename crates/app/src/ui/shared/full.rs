//! Editing on the whole screen, without bars (Ctrl+Shift+J, as in LibreOffice).
use super::*;

impl App {
    pub(super) fn toggle_full(&mut self) -> Option<WindowCommand> {
        if !self.shared.full && !matches!(self.view(), Some(View::Sheet(_) | View::Word(_) | View::Slides(_))) {
            return None;
        }
        self.shared.full = !self.shared.full;
        self.access.pane = None;
        Some(WindowCommand::WholeScreen(self.shared.full))
    }
    /// Without bars: only while there is a document to see.
    pub(in crate::ui) fn is_full(&self) -> bool {
        self.is_reading() || self.shared.full && matches!(self.view(), Some(View::Sheet(_) | View::Word(_) | View::Slides(_)))
    }
    /// The way out for the mouse, in the corner.
    pub(in crate::ui) fn paint_full(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        if !self.shared.full || self.is_reading() {
            return;
        }
        // Under the ruler, if there is one.
        let c = [aw - SCROLLBAR_WIDTH - 40., self.whole()[1] + 8., 30., 30.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over { t.over } else { t.bar } });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        let (x, y) = (c[0] + 15., c[1] + 15.);
        for (sx, sy) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            for (a, b) in [((8., 3.), (3., 3.)), ((3., 8.), (3., 3.))] {
                o.push(Command::Line { x0: x + sx * a.0, y0: y + sy * a.1, x1: x + sx * b.0, y1: y + sy * b.1, thickness: 1.4, color: t.text, dash: render::Dash::Solid });
            }
        }
        if over {
            self.help = Some(("Salir de pantalla completa", c[0], c[1] + c[3]));
            self.help_keys = self.keys_of(Action::Shared(Cmd::FullScreen));
        }
        self.areas.push((c, Action::Shared(Cmd::FullScreen)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;
    const KEYS: Mods = Mods { ctrl: true, shift: true, alt: false };

    #[test]
    fn hides_the_bars_and_comes_back() {
        let mut b = Bench::new();
        assert_eq!(b.app.key(Key::Char('j'), KEYS, None), None, "nothing to see yet");
        b.app.make(Action::New);
        b.paint();
        let y = b.app.content[1];
        assert_eq!(b.app.key(Key::Char('j'), KEYS, None), Some(WindowCommand::WholeScreen(true)));
        b.paint();
        assert!(y > 0. && b.app.content[1] == 0.);
        assert!(!b.app.areas.iter().any(|z| z.1 == Action::FileMenu));
        // It is still edited.
        b.app.key(Key::Char('7'), Mods::default(), Some("7"));
        b.key(Key::Enter, false);
        assert!(b.app.tabs[0].is_modified());
        assert_eq!(b.action(Action::Shared(Cmd::FullScreen)), Some(WindowCommand::WholeScreen(false)));
        assert_eq!(b.app.content[1], y);
    }
}

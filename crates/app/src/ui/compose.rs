//! Text being composed with an input method (Chinese, Japanese, Korean, the accents of a Mac):
//! it is shown at the text cursor, over the document, and only what is accepted goes in, as if
//! it had been typed.
use super::*;

#[derive(Default)]
pub(super) struct State {
    text: String,
    /// The part the input method marks, in bytes.
    mark: Option<(usize, usize)>,
    /// Text cursor of the field painted last, if one has the keyboard.
    pub field: Option<Rect>,
    /// The keyboard is in a password.
    pub secret: bool,
}

/// A mark that can be used to cut the text.
fn valid(s: &str, m: Option<(usize, usize)>) -> Option<(usize, usize)> {
    m.filter(|&(a, b)| a <= b && s.is_char_boundary(a) && s.is_char_boundary(b))
}

impl App {
    pub(crate) fn compose(&mut self, text: String, mark: Option<(usize, usize)>) {
        self.compose.mark = valid(&text, mark);
        self.compose.text = text;
    }
    /// The text cursor, in logical pixels: the system puts the list of candidates by it.
    pub(crate) fn caret_area(&mut self) -> Rect {
        if let Some(c) = self.compose.field {
            return c;
        }
        let (x, y) = self.keyboard_point();
        [x, y - 9., 1., 18.]
    }
    /// The fields painted before belong to another frame.
    pub(super) fn forget_caret(&mut self) {
        (self.compose.field, self.compose.secret) = (None, false);
    }
    /// The last frame had the keyboard in a password: no input method there, as it would show
    /// what is typed, and learn it.
    pub(crate) fn in_password(&self) -> bool {
        self.compose.secret
    }
    pub(super) fn paint_composition(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        if self.compose.text.is_empty() {
            return;
        }
        let (mut s, mut mark) = (self.compose.text.clone(), self.compose.mark);
        if self.compose.secret {
            // It should not get here, but it is never seen.
            (s, mark) = ("•".repeat(s.chars().count()), None);
        }
        let [cx, cy, _, ch] = self.caret_area();
        let w = self.raw_width(&s, SIZE, false);
        let h = ch.max(18.);
        // Whole in the window, even if the cursor is by the edge.
        let x = cx.min(aw - w - 8.).max(0.);
        o.push(Command::Rect { x, y: cy, w: w + 6., h, color: t.background });
        if let Some((a, b)) = mark.filter(|m| m.0 < m.1) {
            let (p, q) = (self.raw_width(&s[..a], SIZE, false), self.raw_width(&s[..b], SIZE, false));
            o.push(Command::Overlay { x: x + 3. + p, y: cy, w: q - p, h, color: t.accent, alpha: 0.3 });
        }
        self.raw_label(o, &s, x + 3., cy + h / 2., SIZE, t.text, false);
        o.push(Command::Rect { x: x + 3., y: cy + h - 2., w, h: 1., color: t.text });
        if let Some((_, b)) = mark {
            let q = self.raw_width(&s[..b], SIZE, false);
            o.push(Command::Rect { x: x + 3. + q, y: cy + 1., w: 1.3, h: h - 4., color: t.text });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::window::Screen;

    #[test]
    fn it_is_seen_and_does_not_go_in() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        b.paint();
        let caret = b.app.caret_area();
        assert!(caret[0] > 0. && caret[1] > TAB_HEIGHT + BAR_HEIGHT);
        b.app.compose("e\u{301}\u{65e5}".into(), Some((0, 3)));
        let mut o = vec![];
        let t = b.app.theme();
        b.app.paint_composition(&mut o, 1000., t);
        assert!(o.iter().any(|c| matches!(c, Command::Overlay { .. })) && o.iter().any(|c| matches!(c, Command::Text { .. })));
        // A mark that cuts a letter in half is ignored instead of failing.
        b.app.compose("\u{65e5}".into(), Some((1, 2)));
        assert_eq!(b.app.compose.mark, None);
        b.paint();
        assert!(!b.app.tabs[0].is_modified());
        b.app.compose(String::new(), None);
        for c in "\u{65e5}\u{672c}".chars() {
            Screen::key(&mut b.app, Key::Char(c), Mods::default(), Some(c.encode_utf8(&mut [0; 4])));
        }
        b.app.make(Action::All);
        assert_eq!(b.app.make(Action::Copy), Some(WindowCommand::Copy("\u{65e5}\u{672c}".into())));
    }
    #[test]
    fn a_password_is_never_seen() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        b.app.make(Action::ExportPdf);
        b.paint();
        assert!(!b.app.in_password());
        b.app.print_focus_password();
        b.paint();
        assert!(Screen::in_password(&b.app));
        b.app.compose("claveñ".into(), Some((0, 5)));
        let mut o = vec![];
        let t = b.app.theme();
        b.app.paint_composition(&mut o, 1000., t);
        let texts: Vec<String> = o.iter().filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).collect();
        assert_eq!(texts.concat(), "••••••");
        b.key(Key::Esc, false);
        b.paint();
        assert!(!b.app.in_password());
        // And in the dialogs with a password.
        b.app.password_prompt(false);
        b.paint();
        assert!(b.app.in_password());
    }
    #[test]
    fn in_a_field_it_goes_with_its_cursor() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        b.app.make(Action::Find);
        b.paint();
        let a = b.app.compose.field.expect("the search box has the keyboard");
        b.app.key(Key::Char('m'), Mods::default(), Some("m"));
        b.paint();
        assert!(b.app.caret_area()[0] > a[0]);
        b.app.make(Action::CloseSearch);
        b.paint();
        assert_eq!(b.app.compose.field, None);
    }
}

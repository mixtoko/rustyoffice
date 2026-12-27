//! Repeats the last order (Ctrl+Shift+Y, as in LibreOffice): a format, an insertion, or what was
//! typed, where the cursor or the selection is now.
use super::*;

/// The most typed text that is remembered.
const MAX_TEXT: usize = 2000;

enum Last {
    /// For what goes on and off, how it was left.
    Order(Action, Option<bool>),
    Text(String),
    /// What was deleted from the keyboard: backwards or onwards, and whether a word.
    Erase(i32, bool),
    /// What was typed in a cell.
    Cell(String),
}
#[derive(Default)]
pub(in crate::ui) struct State {
    last: Option<Last>,
    /// Where the text being typed goes on: tab, paragraph and offset.
    end: Option<(u64, u32, u32)>,
}

/// What makes sense to do again somewhere else.
fn repeatable(a: Action) -> bool {
    match a {
        Action::Letters(o) => !matches!(o, letters::Op::Menu | letters::Op::Dialog | letters::Op::Brush | letters::Op::Case(None)),
        Action::Lists(o) => matches!(o, lists::Op::Pick(..) | lists::Op::Remove),
        Action::Keys(o) => matches!(o, keys::Do::Heading(_) | keys::Do::RemoveList),
        Action::Bold | Action::Italic | Action::Underline | Action::Strike | Action::Size(_) | Action::SetSize(_) | Action::Font(_) | Action::Color(..) | Action::HAlign(_) | Action::VAlign(_) => true,
        Action::ClearFormat | Action::WrapText | Action::Format(_) | Action::Decimals(_) | Action::Borders(_) | Action::Merge | Action::Rows(_) | Action::Columns(_) | Action::Hide(..) | Action::Sum => true,
        Action::Cut | Action::Paste | Action::PasteValues => true,
        Action::Style(_) | Action::ListText(_) | Action::Indent(_) | Action::LineRule(_) | Action::Table(..) | Action::TableCells(..) | Action::PageBreak => true,
        _ => false,
    }
}

impl App {
    /// If what the action switches is on where the cursor is.
    fn is_on(&mut self, a: Action) -> Option<bool> {
        let which: fn(&bar::Appearance) -> bool = match a {
            Action::Bold => |e| e.bold,
            Action::Italic => |e| e.italic,
            Action::Underline => |e| e.underline,
            Action::Strike => |e| e.strike,
            Action::WrapText => |e| e.wrap_text,
            Action::Merge => |e| e.merged_at,
            Action::ListText(false) => |e| e.list == 1,
            Action::ListText(true) => |e| e.list == 2,
            Action::Letters(letters::Op::Position(1)) => |e| e.position == 1,
            Action::Letters(letters::Op::Position(_)) => |e| e.position == -1,
            _ => return None,
        };
        self.appearance().map(|e| which(&e))
    }
    /// Every order goes through here before it is done.
    pub(in crate::ui) fn note_order(&mut self, a: Action) {
        if repeatable(a) {
            let on = self.is_on(a).map(|on| !on);
            self.shared.repeat = State { last: Some(Last::Order(a, on)), end: None };
        }
    }
    fn typing_at(&self) -> Option<(u64, u32, u32)> {
        let p = self.tabs.get(self.current)?;
        let View::Word(v) = &p.view else { return None };
        let c = v.editor().and(v.cursor_pos())?;
        Some((p.id, c.p, c.i))
    }
    /// Text is about to be typed in a document.
    pub(in crate::ui) fn note_typing(&mut self, s: &str) {
        let on = self.shared.repeat.end.is_some() && self.shared.repeat.end == self.typing_at();
        match &mut self.shared.repeat.last {
            Some(Last::Text(t)) if on && t.len() < MAX_TEXT => t.push_str(s),
            l => *l = Some(Last::Text(s.into())),
        }
    }
    /// It has been typed.
    pub(in crate::ui) fn note_typed(&mut self) {
        self.shared.repeat.end = self.typing_at();
    }
    /// Something is about to be deleted from the keyboard in a document. A letter of what has just been typed is only
    /// a correction of it.
    pub(in crate::ui) fn note_erasing(&mut self, d: i32, word: bool) {
        let one = matches!(self.view(), Some(View::Word(v)) if !v.has_selection());
        let on = one && d < 0 && !word && self.shared.repeat.end.is_some() && self.shared.repeat.end == self.typing_at();
        match &mut self.shared.repeat.last {
            Some(Last::Text(t)) if on && t.chars().count() > 1 => {
                t.pop();
            }
            _ => self.shared.repeat = State { last: Some(Last::Erase(d, word)), end: None },
        }
    }
    /// It has been deleted: what is typed next goes on with what was before, if it was a correction.
    pub(in crate::ui) fn note_erased(&mut self) {
        if self.shared.repeat.end.is_some() {
            self.note_typed();
        }
    }
    pub(in crate::ui) fn note_cell(&mut self, s: &str) {
        // The references of a formula mean something else in another cell.
        if !s.is_empty() && !s.starts_with('=') && s.len() <= MAX_TEXT {
            self.shared.repeat = State { last: Some(Last::Cell(s.into())), end: None };
        }
    }
    pub(super) fn repeat_last(&mut self) -> Option<WindowCommand> {
        if !self.confirm_cell(0, 0) {
            return None;
        }
        match self.shared.repeat.last.take() {
            None => {
                self.notify("Todavía no hay nada que repetir");
                None
            }
            Some(Last::Order(a, on)) => {
                let same = on.is_some() && self.is_on(a) == on;
                let r = if same { None } else { self.make(a) };
                self.shared.repeat.last = Some(Last::Order(a, on));
                r
            }
            Some(Last::Text(s)) => {
                if matches!(self.view(), Some(View::Word(v)) if v.with_cursor()) {
                    // A step of its own, apart from what was typed.
                    self.in_word(|v, f| {
                        if let Some(e) = v.editor_mut() {
                            e.close_step();
                        }
                        let r = v.write(f, &s);
                        if let Some(e) = v.editor_mut() {
                            e.close_step();
                        }
                        r
                    });
                }
                self.shared.repeat = State { last: Some(Last::Text(s)), end: None };
                None
            }
            Some(Last::Erase(d, word)) => {
                if matches!(self.view(), Some(View::Word(v)) if v.with_cursor()) {
                    self.erase(d, word);
                }
                self.shared.repeat = State { last: Some(Last::Erase(d, word)), end: None };
                None
            }
            Some(Last::Cell(s)) => {
                if let Some((f, c, i)) = self.sheet_view().and_then(|v| Some((v.selection()?.1, v.idx))).map(|((f, c), i)| (f, c, i)) {
                    if self.edit(|e, v| e.write(&mut v.workbook, i, vec![(f, c, s.clone())])).is_some() {
                        self.validate_typed(i, f, c);
                    }
                }
                self.shared.repeat.last = Some(Last::Cell(s));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;
    fn again(b: &mut Bench) {
        b.app.key(Key::Char('y'), Mods { ctrl: true, shift: true, alt: false }, None);
        b.paint();
    }
    impl Bench {
        fn copied(&mut self, r: &str) -> String {
            let v = self.app.sheet_view().unwrap();
            v.choose(::spreadsheet::Range::read(r).unwrap());
            match self.app.make(Action::Copy) {
                Some(WindowCommand::Copy(s)) => s.trim_end().to_string(),
                _ => String::new(),
            }
        }
    }
    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    #[test]
    fn repeats_format_and_text() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        again(&mut b);
        write(&mut b, "uno");
        b.key(Key::Enter, false);
        write(&mut b, "dos ");
        again(&mut b);
        let text = |b: &mut Bench| match b.app.view() {
            Some(View::Word(v)) => v.editor().unwrap().logical(v.cursor_pos().unwrap().p),
            _ => panic!(),
        };
        assert_eq!(text(&mut b), "dos dos ");
        write(&mut b, "y");
        for left in ["dos dos ", "dos "] {
            b.key(Key::Char('z'), true);
            assert_eq!(text(&mut b), left);
        }
        // What was made bold, and what already is stays so.
        b.app.make(Action::All);
        b.app.make(Action::Bold);
        again(&mut b);
        assert!(b.app.appearance().unwrap().bold);
        b.app.make(Action::HAlign(1));
        b.key(Key::Char('z'), true);
        assert_eq!(b.app.appearance().unwrap().align, 0);
        again(&mut b);
        assert_eq!(b.app.appearance().unwrap().align, 1);
    }
    /// After deleting, it deletes; and a letter that was wrong is not in what is typed again.
    #[test]
    fn repeats_what_was_deleted() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        let text = |b: &mut Bench| match b.app.view() {
            Some(View::Word(v)) => v.editor().unwrap().logical(v.cursor_pos().unwrap().p),
            _ => panic!(),
        };
        write(&mut b, "uno dos tres cuatro ");
        b.key(Key::Home, false);
        b.key(Key::Delete, true);
        assert_eq!(text(&mut b), "dos tres cuatro ");
        again(&mut b);
        assert_eq!(text(&mut b), "tres cuatro ");
        b.key(Key::End, false);
        write(&mut b, "ab");
        b.key(Key::Backspace, false);
        write(&mut b, "c");
        again(&mut b);
        assert_eq!(text(&mut b), "tres cuatro acac");
        // Two words that were chosen go, and then one letter.
        b.key(Key::Home, false);
        b.app.key(Key::Right, Mods { ctrl: true, shift: true, alt: false }, None);
        b.key(Key::Delete, false);
        assert_eq!(text(&mut b), "cuatro acac");
        again(&mut b);
        assert_eq!(text(&mut b), "uatro acac");
    }
    #[test]
    fn repeats_in_a_sheet() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.paint();
        write(&mut b, "hola");
        b.key(Key::Enter, false);
        again(&mut b);
        assert_eq!(b.copied("A1:A2"), "hola\nhola");
        b.app.make(Action::Bold);
        b.key(Key::Down, false);
        again(&mut b);
        assert!(b.app.appearance().unwrap().bold);
    }
}

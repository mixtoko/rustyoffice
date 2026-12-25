//! Undoing what is typed in a cell while it is still being typed.
use super::rich_text::Editing;
use super::*;
use crate::text_field::TextField;
use crate::typed_past;
use ::spreadsheet::rich::Rich;

#[derive(Clone, Default)]
struct State {
    field: TextField,
    /// Its letters, when they have several formats, and whether these have been changed.
    rich: Option<(Rich, bool)>,
}
#[derive(Default)]
pub(super) struct Past {
    steps: typed_past::Past<State>,
    /// With the rest of a word of the column after the cursor, which nobody has typed yet.
    offered: Option<TextField>,
    /// Typed over what the cell had.
    over: bool,
}
impl State {
    fn of(c: &sheet::CellEdit) -> State {
        State { field: c.field.clone(), rich: c.rich.as_ref().map(|e| e.kept()) }
    }
}
impl typed_past::State for State {
    fn field(&self) -> &TextField {
        &self.field
    }
    fn field_mut(&mut self) -> &mut TextField {
        &mut self.field
    }
    fn looks_like(&self, o: &State) -> bool {
        let rich = match (&self.rich, &o.rich) {
            (Some(a), Some(b)) => a.0.looks_like(&b.0),
            (None, None) => true,
            _ => false,
        };
        rich && self.field.text == o.field.text
    }
}
impl Past {
    fn new(c: &sheet::CellEdit, over: bool) -> Past {
        Past { steps: typed_past::Past::new(if over { State::default() } else { State::of(c) }), over, ..Default::default() }
    }
    fn note(&mut self, now: State) {
        if self.offered.as_ref() == Some(&now.field) {
            return;
        }
        self.offered = None;
        self.steps.note(now);
    }
    fn go(&mut self, redo: bool) -> Option<State> {
        let to = self.steps.go(redo)?;
        self.offered = None;
        Some(to)
    }
    pub(super) fn can(&self) -> (bool, bool) {
        self.steps.can()
    }
    /// All that was typed over a cell has been taken back: what it had stays.
    pub(super) fn taken_back(&self) -> bool {
        self.over && self.can() == (false, true)
    }
}
impl App {
    /// The edit of a cell starts, `over` what it had or with it.
    pub(super) fn start_past(&mut self, over: bool) {
        if let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) {
            c.past = Past::new(c, over);
        }
        self.note_cell_text();
    }
    /// After each change of the cell being typed.
    pub(super) fn note_cell_text(&mut self) {
        if let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) {
            c.past.note(State::of(c));
        }
    }
    /// The cell shows a word of its column that has not been typed.
    pub(super) fn offered_in_cell(&mut self) {
        if let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) {
            c.past.offered = Some(c.field.clone());
        }
    }
    pub(super) fn typed_can(&self) -> (bool, bool) {
        self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).map_or((false, false), |c| c.past.can())
    }
    /// Undoes or redoes in the cell being typed. Returns if there was something.
    pub(super) fn undo_typed(&mut self, redo: bool) -> bool {
        self.follow_letters();
        let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) else { return false };
        let Some(s) = c.past.go(redo) else { return false };
        c.field = s.field;
        c.rich = s.rich.map(|(text, changed)| Box::new(Editing::again(text, changed)));
        c.arrowhead = None;
        self.mark();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn bench() -> Bench {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.paint();
        b
    }
    fn typed(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
    }
    fn ctrl(b: &mut Bench, c: char) {
        b.app.key(Key::Char(c), Mods { ctrl: true, ..Default::default() }, None);
    }
    fn text(b: &Bench) -> Option<String> {
        b.app.tabs[b.app.current].cell.as_ref().map(|c| c.field.text.clone())
    }
    #[test]
    fn what_is_typed_in_a_cell_is_undone_there() {
        let mut b = bench();
        typed(&mut b, "one two");
        b.app.key(Key::Backspace, Mods::default(), None);
        b.app.key(Key::Backspace, Mods::default(), None);
        typed(&mut b, "x");
        let mut seen = vec![];
        for _ in 0..4 {
            seen.push(text(&b).unwrap());
            ctrl(&mut b, 'z');
        }
        assert_eq!(seen, ["one tx", "one t", "one two", ""]);
        for _ in 0..3 {
            ctrl(&mut b, 'y');
        }
        assert_eq!(text(&b).unwrap(), "one tx");
        // In the middle, and writing goes on where it was.
        b.app.key(Key::Home, Mods::default(), None);
        typed(&mut b, "a");
        ctrl(&mut b, 'z');
        typed(&mut b, "b");
        assert_eq!(text(&b).unwrap(), "bone tx");
        // The button does the same.
        b.app.make(Action::Undo);
        assert_eq!(text(&b).unwrap(), "one tx");
    }
    #[test]
    fn typing_over_a_part_is_a_single_step() {
        let mut b = bench();
        typed(&mut b, "one two");
        // Now the arrows move in the text.
        b.app.key(Key::F2, Mods::default(), None);
        for _ in 0..3 {
            b.app.key(Key::Left, Mods { shift: true, ..Default::default() }, None);
        }
        typed(&mut b, "three");
        assert_eq!(text(&b).unwrap(), "one three");
        ctrl(&mut b, 'z');
        assert_eq!(text(&b).unwrap(), "one two");
        // Selected and undone, it comes back with only the cursor.
        ctrl(&mut b, 'y');
        ctrl(&mut b, 'a');
        ctrl(&mut b, 'z');
        ctrl(&mut b, 'y');
        typed(&mut b, "s");
        assert_eq!(text(&b).unwrap(), "one threes");
    }
    /// What the cell had is still there when all that was typed over it is taken back.
    #[test]
    fn typing_over_a_cell_and_taking_it_back() {
        let mut b = bench();
        typed(&mut b, "old");
        b.app.key(Key::Enter, Mods::default(), None);
        b.app.key(Key::Up, Mods::default(), None);
        typed(&mut b, "new");
        ctrl(&mut b, 'z');
        assert_eq!(text(&b).unwrap(), "");
        b.app.key(Key::Enter, Mods::default(), None);
        assert_eq!(text(&b), None);
        b.app.key(Key::Up, Mods::default(), None);
        b.app.key(Key::F2, Mods::default(), None);
        assert_eq!(text(&b).unwrap(), "old");
        // Nothing to undo: it is still being edited with the keys, and the button leaves it.
        ctrl(&mut b, 'z');
        assert_eq!(text(&b).unwrap(), "old");
        b.app.make(Action::Undo);
        assert_eq!(text(&b), None);
    }
    /// A correction is a step of its own, and so is a word of the column that was offered.
    #[test]
    fn corrections_and_offered_words() {
        let mut b = bench();
        b.app.spell.autocorrect = true;
        typed(&mut b, "half (c) ");
        assert_eq!(text(&b).unwrap(), "half © ");
        ctrl(&mut b, 'z');
        assert_eq!(text(&b).unwrap(), "half (c) ");
        ctrl(&mut b, 'z');
        assert_eq!(text(&b).unwrap(), "");
        ctrl(&mut b, 'y');
        ctrl(&mut b, 'y');
        assert_eq!(text(&b).unwrap(), "half © ");
        typed(&mut b, "a");
        b.app.key(Key::Enter, Mods::default(), None);
        typed(&mut b, "ha");
        assert_eq!(text(&b).unwrap(), "half © a");
        ctrl(&mut b, 'z');
        assert_eq!(text(&b).unwrap(), "");
        ctrl(&mut b, 'y');
        assert_eq!(text(&b).unwrap(), "ha");
    }
}

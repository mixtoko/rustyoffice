//! Undoing what is typed in a field while it is still being typed: its steps.
use crate::text_field::TextField;

/// What a step was: letters typed one after another are a single one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Made {
    Typed,
    /// A letter in place of what was selected: those after it are of the same step.
    TypedOver,
    Erased,
    Other,
}
impl Made {
    /// What went from one text to the other.
    pub fn between(a: &TextField, b: &TextField) -> Made {
        let around = |x: &TextField, i: usize, j: usize| (x.text.get(..i).map(str::to_string), x.text.get(j..).map(str::to_string));
        let few = |s: &str| (1..=2).contains(&s.chars().count());
        if b.cur != b.anchor {
            Made::Other
        } else if a.cur != a.anchor {
            let (x, y) = a.range();
            let over = b.text.get(x..b.cur).is_some_and(few) && around(a, x, y) == around(b, x, b.cur);
            if over { Made::TypedOver } else { Made::Other }
        } else if a.cur < b.cur && b.text.get(a.cur..b.cur).is_some_and(few) && around(a, a.cur, a.cur) == around(b, a.cur, b.cur) {
            Made::Typed
        } else if let Some(n) = a.text.len().checked_sub(b.text.len()).filter(|n| *n > 0) {
            // The letter before the cursor, or the one after it.
            let one = a.text.get(b.cur..b.cur + n).is_some_and(|s| s.chars().count() == 1);
            if one && around(a, b.cur, b.cur + n) == around(b, b.cur, b.cur) { Made::Erased } else { Made::Other }
        } else {
            Made::Other
        }
    }
    /// Whether it is another step after `last`.
    pub fn apart(self, last: Option<Made>) -> bool {
        matches!(self, Made::Other | Made::TypedOver) || last != Some(self)
    }
    /// What the letters typed next go with.
    pub fn followed(self) -> Made {
        if self == Made::TypedOver { Made::Typed } else { self }
    }
}
/// How a field is, with whatever goes with its text.
pub trait State: Clone + Default {
    fn field(&self) -> &TextField;
    fn field_mut(&mut self) -> &mut TextField;
    /// Only the cursor is somewhere else.
    fn looks_like(&self, o: &Self) -> bool;
}
/// The oldest ones go.
const MOST: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct Past<S> {
    /// As it was after the last key.
    seen: S,
    done: Vec<S>,
    undone: Vec<S>,
    last: Option<Made>,
}
impl<S: State> Past<S> {
    pub fn new(seen: S) -> Past<S> {
        Past { seen, ..Default::default() }
    }
    /// After each change.
    pub fn note(&mut self, now: S) {
        if now.looks_like(&self.seen) {
            if now.field() != self.seen.field() {
                self.last = None;
            }
            self.seen = now;
            return;
        }
        self.undone.clear();
        let made = Made::between(self.seen.field(), now.field());
        let before = std::mem::replace(&mut self.seen, now);
        if made.apart(self.last) {
            if self.done.len() == MOST {
                self.done.remove(0);
            }
            self.done.push(before);
        }
        self.last = Some(made.followed());
    }
    pub fn go(&mut self, redo: bool) -> Option<S> {
        let to = if redo { self.undone.pop() } else { self.done.pop() }?;
        let mut now = std::mem::replace(&mut self.seen, to.clone());
        // What was selected later is not of the step: writing on would take its place.
        let f = now.field_mut();
        f.anchor = f.cur;
        if redo { self.done.push(now) } else { self.undone.push(now) }
        self.last = None;
        Some(to)
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }
}

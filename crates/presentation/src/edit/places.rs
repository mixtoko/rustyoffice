//! Where the user was when each change was made: undoing it goes back there.
use super::*;

/// The slide in view and what is chosen in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub slide: usize,
    /// The slides chosen with it.
    pub picked: Vec<usize>,
    pub shapes: Vec<u32>,
    /// Shape and body being typed in, the cursor and where the selection began.
    pub text: Option<(u32, u32, BodyPos, BodyPos)>,
    /// The cells chosen in that table, from one to another.
    pub cells: Option<[(usize, usize); 2]>,
    /// The same in the notes, in bytes.
    pub notes: Option<(usize, usize)>,
}
#[derive(Default)]
pub(super) struct Places {
    now: Option<Place>,
    /// The last step there was then.
    last: Option<u64>,
    back: Option<Place>,
}
impl Places {
    pub(super) fn here(&self) -> Option<Box<Place>> {
        self.now.clone().map(Box::new)
    }
    pub(super) fn went(&mut self, to: &Option<Box<Place>>) {
        self.back = to.as_deref().cloned();
        self.now = None;
    }
}
impl Editor {
    /// The user is here, and may change something now. Until `now_at`.
    pub fn begin_at(&mut self, p: Place) {
        self.places = Places { now: Some(p), last: self.last_step(), back: None };
    }
    /// What there was to change is changed.
    pub fn now_at(&mut self, p: Place) {
        // With something undone in between, the last step is an old one.
        if self.places.now.take().is_some() {
            let last = self.places.last;
            if let Some(u) = self.done.last_mut().filter(|u| Some(u.id) != last) {
                u.to = Some(Box::new(p));
            }
        }
    }
    /// The change done after `since`, if there is one, was made with the cursor there: what was
    /// chosen for it was not of the user.
    pub fn cursor_was(&mut self, since: Option<u64>, at: BodyPos) {
        if let Some(u) = self.done.last_mut().filter(|u| Some(u.id) != since) {
            for t in [&mut u.from, &mut u.to].into_iter().flatten().filter_map(|p| p.text.as_mut()) {
                (t.2, t.3) = (at, at);
            }
        }
    }
    /// Where the user was in what has just been undone or done again, if it is known.
    pub fn went_back_to(&mut self) -> Option<Place> {
        self.places.back.take()
    }
}

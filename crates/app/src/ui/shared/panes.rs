//! The window of a document split in two panes, one above the other (`word_view::panes`): which
//! one the mouse and the keyboard are in, the bar between them and what is painted over the pages
//! of the one without the keyboard.
use super::*;
use crate::word_view::Panes;
use std::ops::Range;

/// The panes as painted last.
#[derive(Default)]
pub(in crate::ui) struct State {
    /// Where the document goes, with both panes.
    whole: Rect,
    now: Option<Panes>,
    /// The areas of the pane without the keyboard: what is over the document is not of it.
    areas: Range<usize>,
}
const BAR: Action = Action::Shared(Cmd::Divider);

impl App {
    fn split_entry(&self) -> bar::Choice {
        let split = matches!(self.view(), Some(View::Word(v)) if v.is_split());
        op(if split { "Quitar la división" } else { "Dividir ventana" }, "", Action::Shared(Cmd::Split))
    }
    pub(in crate::ui) fn pane_entries(&self) -> [bar::Choice; 2] {
        [self.split_entry(), op("Vista de lectura", "", Action::Shared(Cmd::Reading(super::reading::ReadOp::Toggle)))]
    }
    pub(super) fn split_document(&mut self) {
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.toggle_split();
        }
    }
    /// Where the document goes, whatever the pane with the keyboard is (`content`).
    pub(in crate::ui) fn whole(&self) -> Rect {
        if self.shared.panes.now.is_some() { self.shared.panes.whole } else { self.content }
    }
    /// Before painting: `content` is that of the pane with the keyboard.
    pub(in crate::ui) fn share_out(&mut self) {
        self.shared.panes = State::default();
        let whole = self.content;
        let Some(View::Word(v)) = self.view() else { return };
        let Some(p) = v.panes(whole, SCROLLBAR_WIDTH) else { return };
        self.content = p.active;
        self.shared.panes = State { whole, now: Some(p), areas: 0..0 };
    }
    /// Where the pages of the other pane go.
    pub(in crate::ui) fn other_pane(&self) -> Option<Rect> {
        self.shared.panes.now.map(|p| p.other)
    }
    fn swap_pane(&mut self, back: bool) {
        let Some(p) = &mut self.shared.panes.now else { return };
        std::mem::swap(&mut p.active, &mut p.other);
        self.content = p.active;
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.change_pane(back);
        }
    }
    /// The bars and comments of the other pane, and the bar between the two.
    pub(in crate::ui) fn paint_other_pane(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(p) = self.shared.panes.now else { return };
        let from = self.areas.len();
        self.look_in_other_pane(|a| {
            a.paint_balloons(o, t);
            a.clip_areas(from);
            a.bars(o, t);
        });
        self.shared.panes.areas = from..self.areas.len();
        let [x, y, w, h] = p.divider;
        let on = inside(p.divider, self.mouse.0, self.mouse.1) && self.dnd == Drag::No || self.dnd == Drag::Split { rows: true };
        o.push(Command::Rect { x, y, w, h, color: if on { t.accent } else { t.handle } });
        // Easier to take than it is seen.
        self.areas.push(([x, y - 1., w, h + 2.], BAR));
    }
    /// Only looks: the cursor stays in its pane.
    fn look_in_other_pane(&mut self, f: impl FnOnce(&mut App)) {
        self.turn_pane();
        f(self);
        self.turn_pane();
    }
    fn turn_pane(&mut self) {
        let Some(p) = &mut self.shared.panes.now else { return };
        std::mem::swap(&mut p.active, &mut p.other);
        self.content = p.active;
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            v.turn_pane();
        }
    }
    /// What is painted of the comments past the edges of a pane is not touched.
    pub(in crate::ui) fn clip_areas(&mut self, from: usize) {
        if self.shared.panes.now.is_none() {
            return;
        }
        let [_, y, _, h] = self.content;
        for (r, _) in &mut self.areas[from..] {
            let (a, b) = (r[1].max(y), (r[1] + r[3]).min(y + h));
            (r[1], r[3]) = (a, (b - a).max(0.));
        }
    }
    /// Whether the mouse is in the other pane, and not in something that is over it.
    fn over_other_pane(&self, x: f32, y: f32) -> bool {
        let Some([px, py, w, h]) = self.other_pane() else { return false };
        if self.modal() || !inside([px, py, w + SCROLLBAR_WIDTH, h + SCROLLBAR_WIDTH], x, y) {
            return false;
        }
        self.areas.iter().rposition(|z| inside(z.0, x, y)).is_none_or(|i| self.shared.panes.areas.contains(&i))
    }
    /// The pane under the mouse is the one with the keyboard from now on.
    pub(in crate::ui) fn enter_pane(&mut self, x: f32, y: f32) {
        if self.over_other_pane(x, y) {
            self.shared.panes.areas = 0..0;
            self.swap_pane(false);
        }
    }
    /// Something done with the mouse over the other pane, which stays without the keyboard.
    pub(in crate::ui) fn over_pane<T>(&mut self, (x, y): (f32, f32), f: impl FnOnce(&mut App) -> T) -> Option<T> {
        if self.dnd != Drag::No || !self.over_other_pane(x, y) {
            return None;
        }
        let mut r = None;
        self.look_in_other_pane(|a| r = Some(f(a)));
        r
    }
    /// F6 goes from one pane to the other, before or after going round the bars.
    pub(in crate::ui) fn key_to_pane(&mut self, back: bool) -> bool {
        if self.access.pane.is_none() && !self.is_editing() && self.sheet_view().is_some_and(|v| v.next_pane(back)) {
            return true;
        }
        let below = matches!(self.view(), Some(View::Word(v)) if v.is_below());
        if self.shared.panes.now.is_none() || self.access.pane.is_some() || below != back {
            return false;
        }
        self.swap_pane(true);
        true
    }
    /// Once round the bars, the document begins again by its first pane, or by its last.
    pub(in crate::ui) fn first_pane(&mut self, back: bool) {
        if let Some(v) = self.sheet_view() {
            return v.end_pane(back);
        }
        if matches!(self.view(), Some(View::Word(v)) if v.is_split() && v.is_below() != back) {
            self.swap_pane(true);
        }
    }
    /// The bar between the panes is pressed.
    pub(in crate::ui) fn press_divider(&mut self, a: Option<Action>, times: u32) -> bool {
        if a != Some(BAR) || self.modal() {
            return false;
        }
        if times >= 2 {
            self.split_document();
        } else {
            self.dnd = Drag::Split { rows: true };
        }
        true
    }
    /// It is dragged, or let go. Whether it was this one, and not one of a sheet.
    pub(in crate::ui) fn drag_divider(&mut self, y: f32, over: bool) -> bool {
        let whole = self.whole();
        let still = (y - self.pressed.1).abs() < 1.;
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        if !still && v.move_divider(whole, SCROLLBAR_WIDTH, y) && over {
            v.close_pane();
        }
        true
    }
    pub(in crate::ui) fn is_divider(a: Option<Action>) -> bool {
        a == Some(BAR)
    }
}

#[cfg(test)]
#[path = "panes_tests.rs"]
pub(in crate::ui) mod tests;

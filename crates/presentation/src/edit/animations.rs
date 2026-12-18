//! The animation pane's changes to a slide, each one a step that can be undone.
use super::{Editor, R};
use crate::animation::{Effect, Start};
use crate::animation_pane::{self as pane, PaneEffect};

impl Editor {
    /// Effects of slide `i` in the order they play.
    pub fn animation_list(&mut self, i: usize) -> Vec<PaneEffect> {
        self.xml(i).map(|x| pane::list(&x.0.root)).unwrap_or_default()
    }
    /// Whether the pane can change the effects of slide `i`.
    pub fn animations_editable(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| pane::editable(&x.0.root))
    }
    pub fn move_animation(&mut self, i: usize, de: usize, a: usize) -> R<()> {
        self.make(None, |ed| pane::move_effect(&mut ed.touch(i)?.0, de, a))
    }
    pub fn delete_animation(&mut self, i: usize, k: usize) -> R<()> {
        self.make(None, |ed| pane::delete(&mut ed.touch(i)?.0, k))
    }
    pub fn set_animation_start(&mut self, i: usize, k: usize, start: Start) -> R<()> {
        self.make(None, |ed| pane::set_start(&mut ed.touch(i)?.0, k, start))
    }
    pub fn set_animation_timing(&mut self, i: usize, k: usize, delay_ms: u32, dur_ms: Option<u32>) -> R<()> {
        self.make(None, |ed| pane::set_timing(&mut ed.touch(i)?.0, k, delay_ms, dur_ms))
    }
    pub fn set_animation_effect(&mut self, i: usize, k: usize, effect: Effect, output: bool) -> R<()> {
        self.make(None, |ed| pane::set_effect(&mut ed.touch(i)?.0, k, effect, output))
    }
    /// Builds the text of effect `k`'s shape as one object (`None`) or paragraph by paragraph
    /// down to that level.
    pub fn set_text_build(&mut self, i: usize, k: usize, level: Option<u8>) -> R<()> {
        self.make(None, |ed| pane::set_text_build(&mut ed.touch(i)?.0, k, level))
    }
    /// Starts effect `k` with a click on shape `trigger` (`None`: with the slide's clicks).
    pub fn set_animation_trigger(&mut self, i: usize, k: usize, trigger: Option<u32>) -> R<()> {
        self.make(None, |ed| pane::set_trigger(&mut ed.touch(i)?.0, k, trigger))
    }
    /// Top-level shapes of slide `i` with their names.
    pub fn shape_names(&mut self, i: usize) -> Vec<(u32, String)> {
        self.xml(i).map(|x| pane::shape_names(&x.0.root)).unwrap_or_default()
    }
    /// Effects started by a click on a shape: (shape, its clicks), for the show.
    pub fn triggers(&mut self, i: usize) -> Vec<(u32, crate::animation::Steps)> {
        self.xml(i).map(|x| crate::animation::triggers(&x.0.root)).unwrap_or_default()
    }
}

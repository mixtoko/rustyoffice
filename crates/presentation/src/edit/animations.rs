//! The animation pane's changes to a slide, each one a step that can be undone.
use super::{Editor, R};
use crate::anim::play::Timeline;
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
    pub fn set_animation_options(&mut self, i: usize, k: usize, o: &crate::anim::options::Options) -> R<()> {
        self.make(None, |ed| pane::set_options(&mut ed.touch(i)?.0, k, o))
    }
    /// Moves shape `id` along a path drawn through these points of the slide (fractions of it),
    /// on its own click.
    pub fn add_drawn_path(&mut self, i: usize, id: u32, points: &[(f32, f32)]) -> R<()> {
        let d = crate::anim::path::drawn(points).ok_or("dibuja una línea más larga")?;
        self.make(None, |ed| {
            let t = &mut ed.touch(i)?.0;
            crate::animation::add(t, &[id], Effect::Path(0), false)?;
            // The new one is the last of the slide's own clicks.
            let k = pane::list(&t.root).iter().rposition(|e| e.trigger.is_none()).ok_or("no se puede")?;
            pane::set_path(t, k, &d)
        })
    }
    /// Makes effect `k` a motion along a path drawn through these points (fractions of the slide).
    pub fn set_drawn_path(&mut self, i: usize, k: usize, points: &[(f32, f32)]) -> R<()> {
        let d = crate::anim::path::drawn(points).ok_or("dibuja una línea más larga")?;
        self.make(None, |ed| {
            let t = &mut ed.touch(i)?.0;
            pane::set_effect(t, k, Effect::Path(0), false)?;
            pane::set_path(t, k, &d)
        })
    }
    /// Where the motion paths of slide `i` go, by the tree id of what moves.
    pub fn motions(&mut self, i: usize) -> Vec<(u32, crate::anim::path::Path)> {
        self.xml(i).map(|x| pane::motions(&x.0.root)).unwrap_or_default()
    }
    /// Whether the text of a shape can come paragraph by paragraph, and whether it does already.
    pub fn by_paragraphs(&mut self, i: usize, id: u32) -> Option<bool> {
        let n = self.xml(i).map(|x| pane::written_paragraphs(&x.0.root, id)).unwrap_or(0);
        (n > 1).then(|| self.animation_list(i).iter().any(|e| e.shape == Some(id) && e.build_level.is_some()))
    }
    /// The text of these shapes comes paragraph by paragraph, one at each click, or all at once.
    /// It is with the entrance they have or, without one, just appearing.
    pub fn set_by_paragraphs(&mut self, i: usize, ids: &[u32], on: bool) -> R<()> {
        self.group(|ed| {
            for id in ids {
                let of = |ed: &mut Editor| ed.animation_list(i).iter().position(|e| e.shape == Some(*id) && !e.output && e.trigger.is_none() && e.effect.is_some_and(|e| !e.emphasis() && !e.moves()));
                if of(ed).is_none() && on {
                    ed.make(None, |ed| crate::animation::add(&mut ed.touch(i)?.0, &[*id], Effect::Appear, false))?;
                }
                if let Some(k) = of(ed) {
                    ed.set_text_build(i, k, on.then_some(1))?;
                }
            }
            Ok(())
        })
    }
    /// What the effects of slide `i` do over time, by the tree id of each one.
    pub fn timelines(&mut self, i: usize, f: &mut render::Fonts) -> std::collections::HashMap<u32, Timeline> {
        let Ok(rels) = self.rels(i) else { return Default::default() };
        let Ok(x) = self.xml(i) else { return Default::default() };
        if x.0.root.child("timing").is_none() {
            return Default::default();
        }
        let n = x.0.root.to_node();
        let theme = self.reader.theme(&mut self.q, f, &n, rels);
        self.xml(i).map(|x| crate::animation::timelines(&x.0.root, &|e| theme.color_dml(&e.to_node()))).unwrap_or_default()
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
    /// Shapes of slide `i` with their names, those of a group after it.
    pub fn shape_names(&mut self, i: usize) -> Vec<(u32, String)> {
        self.xml(i).map(|x| pane::shape_names(&x.0.root)).unwrap_or_default()
    }
    /// Effects started by a click on a shape: (shape, its clicks), for the show.
    pub fn triggers(&mut self, i: usize) -> Vec<(u32, crate::animation::Steps)> {
        self.xml(i).map(|x| crate::animation::triggers(&x.0.root)).unwrap_or_default()
    }
}

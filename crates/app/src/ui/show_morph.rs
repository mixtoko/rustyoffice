//! The Morph transition in the show: both slides taken apart, each as the clicks have left it.
use super::*;
use presentation::morph::{Morph, Object, Side};
use presentation::transition::By;

impl Anim {
    /// Leaves in a slide taken apart what is seen after `click` clicks, where and how it is.
    pub(super) fn leave(&self, side: &mut Side, click: usize) {
        side.objects.retain(|o| {
            let hidden = |id: &u32| self.hidden.contains(id) || !animation::visible(&self.steps, *id, click);
            !std::iter::once(&o.id).chain(&o.within).any(hidden)
        });
        for o in &mut side.objects {
            let id = o.id;
            o.keep_paragraphs(&|p| animation::visible_part(&self.steps, id, Some(p), click));
            // Its own effects, or those of the nearest group that has some.
            let acts = std::iter::once(o.id).chain(o.within.iter().copied()).find(|id| self.ranges.contains_key(&(*id, None)));
            if let Some(id) = acts {
                self.moved(o, id, click);
            }
        }
    }
}

/// A slide of the show as it goes to another one, or comes: `None` if it cannot be taken apart.
pub(super) fn side(e: &mut Editor, k: usize, a: Option<&Anim>, click: usize, f: &mut Fonts) -> Option<Side> {
    let mut s = e.morph_side(k, f).ok()?;
    if let Some(a) = a {
        a.leave(&mut s, click);
    }
    Some(s)
}

impl App {
    /// Slide `k` taken apart, with what was drawn on it in the show.
    fn show_side(&mut self, k: usize, click: usize) -> Option<Side> {
        self.show_steps(k);
        let p = self.show.as_ref()?;
        let (id, a) = (p.tab, p.anim.as_ref().filter(|a| a.k == k));
        let View::Slides(v) = &mut self.tabs.iter_mut().find(|x| x.id == id)?.view else { return None };
        let mut s = side(v.editor.as_mut()?, k, a, click, &mut self.fonts)?;
        let ink = p.extra.ink.on(k);
        if !ink.is_empty() {
            let bbox = [0., 0., s.width, s.height];
            s.objects.push(Object { bbox, cmds: ink.iter().map(|t| ink::figure(t, 1., 0., 0.)).collect(), ..Default::default() });
        }
        Some(s)
    }
    /// From a slide after some clicks to another one. `None`: they fade.
    pub(super) fn morph(&mut self, from: (usize, usize), to: (usize, usize), by: By, w: usize, h: usize) -> Option<Box<Morph>> {
        let a = self.show_side(from.0, from.1)?;
        let b = self.show_side(to.0, to.1)?;
        Morph::new(&a, &b, by, (w, h), &mut self.painter).map(Box::new)
    }
}

#[cfg(test)]
#[path = "show_morph_tests.rs"]
mod tests;

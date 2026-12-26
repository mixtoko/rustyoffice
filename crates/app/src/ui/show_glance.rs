//! An effect played in its place, over the slide being edited: without the show and without its
//! sound. The dialog open, if there is one, waits aside; any key or click puts an end to it.
use super::play::{Fit, Playing, Scene};
use super::*;
use crate::ui::impress::{Mode, TextPos};

/// How long it is seen as it was before, and as it is left after, in milliseconds.
const BEFORE: f32 = 300.;
const AFTER: f32 = 500.;

pub(in crate::ui) struct Glance {
    tab: u64,
    k: usize,
    version: Option<u64>,
    anim: Anim,
    /// The effects still to play, by their place in the slide, from the last one to the next.
    left: Vec<u32>,
    now: Option<Playful>,
    /// The slide is not in sight any more: nobody sees it, and it would never end.
    lost: bool,
    px: Vec<u32>,
}
/// The one that plays, for where the slide was on the screen when it was made.
struct Playful {
    node: u32,
    scene: Scene,
    at: (TextPos, u32),
    /// In the tests it only goes on when they say so, however long a frame takes.
    #[cfg(test)]
    clock: f32,
}
/// The part of the slide in sight, in pixels: its corner, its size and how the slide goes in it.
fn seen(p: &TextPos, (sw, sh): (f32, f32), e: f32) -> Option<((usize, usize), Fit)> {
    let c = p.canvas;
    let (x, y) = (p.ox * e, p.oy * e);
    let (x0, y0) = (x.max(c[0] * e).round().max(0.), y.max(c[1] * e).round().max(0.));
    let (x1, y1) = ((x + sw * p.k * e).min((c[0] + c[2]) * e).round(), (y + sh * p.k * e).min((c[1] + c[3]) * e).round());
    let (w, h) = (x1 - x0, y1 - y0);
    (w >= 1. && h >= 1.).then(|| ((x0 as usize, y0 as usize), Fit { s: p.k * e, at: (x - x0, y - y0), page: (sw, sh), screen: ((w as usize).min(8000), (h as usize).min(8000)) }))
}
impl Anim {
    /// The slide as it is when an effect is about to come: with the clicks before it and what goes
    /// before it in its own. Gives how many clicks those are, and what plays.
    fn just(&self, node: u32) -> Option<(Anim, usize, Vec<Playing>)> {
        let j = self.steps.iter().position(|s| s.iter().any(|a| a.node == node))?;
        let first = self.steps[j].iter().position(|a| a.node == node)?;
        let (mine, other): (Vec<_>, Vec<_>) = self.steps[j].iter().copied().enumerate().partition(|(_, a)| a.node == node);
        let mut steps = self.steps[..j].to_vec();
        let before: Vec<Animation> = other.into_iter().filter(|(i, _)| *i < first).map(|x| x.1).collect();
        let click = j + !before.is_empty() as usize;
        steps.extend((!before.is_empty()).then_some(before));
        let mine: Vec<Animation> = mine.into_iter().map(|x| x.1).collect();
        // It waits a moment, so that what just appears is seen to come.
        let plays = mine.iter().filter_map(|a| Some(Playing { a: *a, tl: self.timelines.get(&a.node)?.clone(), begun: None, since: 1. })).collect();
        steps.push(mine);
        steps.extend(self.steps[j + 1..].iter().cloned());
        let a = Anim { k: self.k, page: self.page.clone(), ranges: self.ranges.clone(), within: self.within.clone(), steps, trig: vec![], triggers: HashSet::new(), fired: 0, timelines: self.timelines.clone(), hidden: self.hidden.clone(), hideable: self.hideable.clone() };
        Some((a, click, plays))
    }
}
impl Playful {
    #[cfg(not(test))]
    fn elapsed(&self) -> f32 {
        self.scene.elapsed()
    }
    #[cfg(test)]
    fn elapsed(&self) -> f32 {
        self.clock
    }
    fn over(&self) -> bool {
        self.elapsed() >= BEFORE + self.scene.length + AFTER
    }
}
impl Glance {
    /// The next one, if the one that plays is over.
    fn go_on(&mut self) {
        if self.now.as_ref().is_none_or(Playful::over) {
            self.now = None;
        }
    }
    fn is_over(&self) -> bool {
        self.lost || self.now.as_ref().is_none_or(Playful::over) && self.left.is_empty()
    }
    /// Paints it over the slide in view, that is at `p`.
    pub(in crate::ui) fn paint(&mut self, v: &SlidesView, l: &mut Canvas, painter: &mut Painter, e: f32) {
        let at = (v.position, e.to_bits());
        let Some((corner, fit)) = seen(&v.position, (self.anim.page.width, self.anim.page.height), e) else {
            self.lost = true;
            return;
        };
        let old = self.now.take_if(|n| n.at != at);
        if self.now.is_none() {
            // When the slide is seen in another size, the same one goes on from where it was.
            let Some(node) = old.as_ref().map(|o| o.node).or_else(|| self.left.pop()) else { return };
            let Some((a, click, plays)) = self.anim.just(node) else { return };
            let mut scene = Scene::build_in(&a, click, plays, vec![], fit, 0xFFFFFF, painter);
            if let Some(o) = &old {
                scene.go_on_from(&o.scene);
            }
            self.now = Some(Playful {
                node,
                scene,
                at,
                #[cfg(test)]
                clock: old.map_or(0., |o| o.clock),
            });
        }
        let Some(n) = &self.now else { return };
        let (w, h) = (n.scene.base.w, n.scene.base.h);
        self.px.resize(w * h, 0);
        n.scene.draw(&mut Canvas::new(&mut self.px, w, h), (n.elapsed() - BEFORE).clamp(0., n.scene.length));
        l.dump(corner.0 as i32, corner.1 as i32, w, h, &self.px);
    }
    #[cfg(test)]
    pub(in crate::ui) fn advance(&mut self, ms: u64) {
        if let Some(n) = &mut self.now {
            n.clock += ms as f32;
        }
    }
    #[cfg(test)]
    pub(in crate::ui) fn playing(&self) -> Option<u32> {
        self.now.as_ref().map(|n| n.node)
    }
}

impl App {
    /// Plays the effects of the shapes picked, or all those of the slide, one after another.
    pub(in crate::ui) fn glance_at_picked(&mut self) {
        if let Err(e) = self.load_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        let Some(v) = self.slides().filter(|v| !v.in_master()) else { return };
        let i = v.current;
        let list = v.editor.as_mut().map(|e| e.animation_list(i)).unwrap_or_default();
        let nodes: Vec<u32> = list.iter().filter(|x| ids.is_empty() || x.shape.is_some_and(|s| ids.contains(&s))).map(|x| x.node).collect();
        if nodes.is_empty() {
            return self.notify(if ids.is_empty() { "Esta diapositiva no tiene animaciones. Elige una forma y usa el menú Animación." } else { "La forma elegida no tiene efectos" });
        }
        self.glance_at(nodes);
    }
    /// Plays those effects of the slide in view, by their place in it.
    pub(in crate::ui) fn glance_at(&mut self, mut nodes: Vec<u32>) {
        self.glance = None;
        let Some(tab) = self.tabs.get_mut(self.current) else { return };
        let View::Slides(v) = &mut tab.view else { return };
        if v.text.is_some() {
            v.leave_text();
        }
        if matches!(v.extra.mode, Mode::Sorter | Mode::Outline) {
            v.extra.mode = Mode::Normal;
        }
        let k = v.current;
        let version = v.editor.as_ref().map(|e| e.version(k));
        let Some(anim) = v.editor.as_mut().and_then(|e| Anim::of(e, k, &[], &[], None, &mut self.fonts)) else { return };
        // The audio and the videos are played by their button.
        nodes.retain(|n| anim.steps.iter().flatten().any(|a| a.node == *n && !matches!(a.effect, animation::Effect::Media(_))));
        if nodes.is_empty() {
            return self.notify("Esos efectos no se pueden ver aquí: preséntala para verlos");
        }
        nodes.reverse();
        self.glance = Some(Glance { tab: tab.id, k, version, anim, left: nodes, now: None, lost: false, px: vec![] });
    }
    /// Before each frame: the next one, or the end if they are over or the slide is another.
    pub(in crate::ui) fn glance_goes_on(&mut self) {
        let Some(g) = &mut self.glance else { return };
        let same = self.tabs.get(self.current).is_some_and(|p| p.id == g.tab && matches!(&p.view, View::Slides(v) if v.current == g.k && v.editor.as_ref().map(|e| e.version(g.k)) == g.version));
        if !same || g.is_over() {
            self.glance = None;
        } else {
            g.go_on();
        }
    }
    /// A key or a click puts an end to it, and does nothing else.
    pub(in crate::ui) fn glance_ends(&mut self) -> bool {
        self.glance.take().is_some()
    }
}

#[cfg(test)]
#[path = "show_glance_tests.rs"]
mod tests;

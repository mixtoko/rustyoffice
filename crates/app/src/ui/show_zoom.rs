//! Zooms in the show: a click on the picture of a slide comes near it until it is the slide, and after the
//! last one it goes through, the show goes back to where it was, if the zoom says so.
use super::*;

/// Most of them one inside another, also of a slide that leads to itself: the first ones are forgotten.
const DEEPEST: usize = 64;

/// The picture of a zoom and the slide it is in, in parts of the screen: there may be black at the sides.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub at: [f32; 4],
    pub slide: [f32; 4],
}
/// Where a zoom came from.
pub(in crate::ui) struct Return {
    from: usize,
    click: usize,
    /// The triggers of that slide that had been played.
    fired: Vec<(usize, u32, usize)>,
    /// The slides it goes through.
    slides: std::ops::Range<usize>,
    /// Where its picture was.
    spot: Spot,
    ms: u32,
}

impl App {
    /// A click at a point of the show that leads to slide `to`: whether it was on a zoom, and is done.
    pub(super) fn zoom_into(&mut self, x: f32, y: f32, to: usize) -> bool {
        let Some((k, click, (tw, th))) = self.show.as_ref().and_then(|p| Some((*p.order.get(p.i)?, p.click, p.size))) else { return false };
        let Some(e) = self.show_view().and_then(|v| v.editor.as_mut()) else { return false };
        let zooms: Vec<_> = e.zooms(k).into_iter().filter(|z| z.slides.start == to).collect();
        if zooms.is_empty() {
            return false;
        }
        let Ok((page, shapes)) = e.draw(k, &mut Fonts::default()) else { return false };
        let (pw, ph) = (page.width.max(1.), page.height.max(1.));
        let s = (tw / pw).min(th / ph);
        if s <= 0. {
            return false;
        }
        let (ox, oy) = ((tw - pw * s) / 2., (th - ph * s) / 2.);
        let (x, y) = ((x - ox) / s, (y - oy) / s);
        let within = |b: &[f32; 4]| x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3];
        let Some(z) = zooms.into_iter().rev().find(|z| shapes.iter().any(|f| f.id == z.shape && within(&f.bbox))) else { return false };
        // In a summary, that of its own picture.
        let b = page.links.iter().rev().find(|l| l.holds(x, y)).map_or([pw / 3., ph / 3., pw / 3., ph / 3.], |l| l.bbox);
        let seen = |b: [f32; 4]| [(ox + b[0] * s) / tw, (oy + b[1] * s) / th, b[2] * s / tw, b[3] * s / th];
        let spot = Spot { at: seen(b), slide: seen([0., 0., pw, ph]) };
        let fired = self.show.as_ref().map(|p| p.fired.iter().filter(|f| f.0 == k).copied().collect()).unwrap_or_default();
        self.go_to_slide_shown(to);
        let Some(p) = self.show.as_mut() else { return true };
        if z.back {
            if p.extra.returns.len() >= DEEPEST {
                p.extra.returns.remove(0);
            }
            p.extra.returns.push(Return { from: k, click, fired, slides: z.slides, spot, ms: z.ms });
        }
        p.zoom_step((k, click), (to, 0), z.ms, spot, false);
        true
    }
    /// The show goes on after the last slide of a zoom: back to where it was. False if it is not in one.
    pub(super) fn zoom_back(&mut self) -> bool {
        let Some(p) = self.show.as_mut() else { return false };
        let Some(k) = p.order.get(p.i).copied() else { return false };
        // Those it left some other way are over.
        while p.extra.returns.last().is_some_and(|r| !r.slides.contains(&k)) {
            p.extra.returns.pop();
        }
        let next = p.order.get(p.i + 1).copied();
        if p.extra.returns.last().is_none_or(|r| next.is_some_and(|n| r.slides.contains(&n))) {
            return false;
        }
        let Some(r) = p.extra.returns.pop() else { return false };
        let click = p.click;
        self.go_to_slide_shown(r.from);
        if let Some(p) = self.show.as_mut() {
            p.fired = r.fired;
        }
        // As it was left, with nothing of it done again.
        let clicks = r.click.min(self.show_steps(r.from));
        if let Some(p) = self.show.as_mut() {
            (p.click, p.auto_hecho) = (clicks, true);
            p.zoom_step((k, click), (r.from, clicks), r.ms, r.spot, true);
        }
        true
    }
}
impl SlideShow {
    fn zoom_step(&mut self, from: (usize, usize), a: (usize, usize), ms: u32, spot: Spot, back: bool) {
        if ms > 0 {
            let t = Transition { kind: Kind::Zoom, dir: if back { Direction::Right } else { Direction::Left }, ms };
            self.step = Some(Step { a, run: Run::Transition { de: Some(from), t, maps: None, morph: None, spot: Some(spot) } });
        }
    }
}

#[cfg(test)]
#[path = "show_zoom_tests.rs"]
mod tests;

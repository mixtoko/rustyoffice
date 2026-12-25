//! Effects started by a click on a shape (triggers) in the slideshow. Their clicks wait at the end
//! of the slide's steps, hidden shapes included; a click on the trigger moves its next click to
//! where the show is and plays it like any other, so drawing and going back work the same way.
use super::*;

impl SlideShow {
    /// Plays the click at the current position of slide `k`, as a step with its effects.
    pub(super) fn play_click(&mut self, k: usize) {
        let click = self.click;
        let effects = self.anim.as_ref().filter(|a| a.k == k).and_then(|a| a.steps.get(click).cloned()).unwrap_or_default();
        self.click += 1;
        let (orders, effects): (Vec<_>, Vec<_>) = effects.into_iter().partition(|x| matches!(x.effect, animation::Effect::Media(_)));
        self.media.ask(self.i, &orders);
        // Those that go on until the slide ends keep playing where they were.
        let mut plays = match self.step.take().map(|s| s.run) {
            Some(Run::Effects { scene: Some(s), .. }) => s.carried(),
            _ => vec![],
        };
        let carried = plays.len();
        if let Some(a) = self.anim.as_ref() {
            plays.extend(effects.iter().filter_map(|x| Some(play::Playing { a: *x, tl: a.timelines.get(&x.node)?.clone(), begun: None, since: x.ini_ms as f32 })));
        }
        // Appearing is not a movement: the slide is just drawn with it.
        let at_once = |p: &play::Playing| p.a.dur_ms <= 1 && p.a.ini_ms == 0 && p.tl.sound.is_none() && p.tl.text.is_none();
        let still = carried == 0 && plays.iter().all(at_once);
        self.step = (!still).then_some(Step { a: (k, click + 1), run: Run::Effects { plays, scene: None } });
    }
}

/// Moves the trigger clicks already played (trigger shape, position) to where they were played. After the
/// last one of a shape comes the first again.
pub(super) fn replay(a: &mut Anim, fired: &[(u32, usize)]) {
    let mut all: HashMap<u32, Vec<Vec<Animation>>> = HashMap::new();
    for (t, click) in a.trig.iter().zip(&a.steps[a.main()..]) {
        all.entry(*t).or_default().push(click.clone());
    }
    let mut played: HashMap<u32, usize> = HashMap::new();
    for &(t, at) in fired {
        let Some(clicks) = all.get(&t) else { continue };
        let n = played.entry(t).or_default();
        let click = clicks[*n % clicks.len()].clone();
        *n += 1;
        if let Some(j) = a.trig.iter().position(|x| *x == t) {
            let from = a.main() + j;
            a.trig.remove(j);
            a.steps.remove(from);
        }
        let at = at.min(a.main());
        a.steps.insert(at, click);
    }
    a.triggers = all.into_keys().collect();
}

/// The trigger shape under a point of the slide (page units) that is seen after `click` clicks.
pub(super) fn trigger_at(a: &Anim, click: usize, x: f32, y: f32) -> Option<u32> {
    // The topmost one: the last drawn.
    let mut best: Option<((usize, std::cmp::Reverse<usize>), u32)> = None;
    for t in a.triggers.iter().filter(|t| animation::visible(&a.steps, **t, click)) {
        let Some(((i0, i1), [bx, by, bw, bh])) = a.ranges.get(&(*t, None)).copied() else { continue };
        if x >= bx && x <= bx + bw && y >= by && y <= by + bh && best.is_none_or(|b| (i0, std::cmp::Reverse(i1)) > b.0) {
            best = Some(((i0, std::cmp::Reverse(i1)), *t));
        }
    }
    best.map(|b| b.1)
}

impl App {
    /// A click on the show over a trigger shape plays its next click. Whether it did.
    pub(super) fn trigger_click(&mut self, x: f32, y: f32) -> bool {
        let Some(p) = self.show.as_ref() else { return false };
        let (Some(k), (tw, th)) = (p.order.get(p.i).copied(), p.size) else { return false };
        // While something comes in it can be clicked too: that ends at once.
        if p.screen.is_some() {
            return false;
        }
        self.show_steps(k);
        let Some(p) = self.show.as_mut() else { return false };
        let Some(a) = p.anim.as_ref().filter(|a| a.k == k && !a.triggers.is_empty()) else { return false };
        let (pw, ph) = (a.page.width.max(1.), a.page.height.max(1.));
        let s = (tw / pw).min(th / ph);
        let (ox, oy) = ((tw - pw * s) / 2., (th - ph * s) / 2.);
        let Some(t) = trigger_at(a, p.click, (x - ox) / s, (y - oy) / s) else { return false };
        // A button that only plays a clip can be used again and again.
        let mut left = a.trig.iter().enumerate().filter(|x| *x.1 == t);
        if let (Some((j, _)), None) = (left.next(), left.next()) {
            let orders = &a.steps[a.main() + j];
            if orders.iter().all(|x| matches!(x.effect, animation::Effect::Media(_))) {
                p.media.ask(p.i, orders);
                return true;
            }
        }
        p.fired.push((k, t, p.click));
        // What was seen after as many clicks was another thing.
        p.frame = None;
        // Built again with that click where the show is.
        self.show_steps(k);
        if let Some(p) = self.show.as_mut() {
            p.play_click(k);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presentation::animation::Start;

    fn anim(steps: Steps, trig: Vec<u32>) -> Anim {
        let mut ranges = HashMap::new();
        ranges.insert((7, None), ((10, 20), [100., 100., 50., 50.]));
        ranges.insert((8, None), ((30, 40), [120., 120., 50., 50.]));
        Anim { k: 0, page: Page { width: 800., height: 600., ..Default::default() }, ranges, within: HashMap::new(), steps, triggers: trig.iter().copied().collect(), trig, fired: 0, timelines: HashMap::new(), hidden: Default::default(), hideable: Default::default() }
    }
    fn one(id: u32) -> Vec<Animation> {
        vec![Animation { id, effect: animation::Effect::Appear, output: false, start: Start::Click, phase: 0, ini_ms: 0, dur_ms: 1, para: None, after: None, node: 0 }]
    }

    #[test]
    fn trigger_clicks_wait_and_move_where_played() {
        let mut a = anim(vec![one(1), one(2), one(3), one(4)], vec![7, 7]);
        assert_eq!(a.main(), 2);
        // Shapes of trigger clicks stay hidden until played.
        assert!(!animation::visible(&a.steps, 3, 2));
        replay(&mut a, &[(7, 1)]);
        assert_eq!(a.main(), 3);
        assert_eq!(a.steps.iter().map(|s| s[0].id).collect::<Vec<_>>(), [1, 3, 2, 4]);
        assert!(animation::visible(&a.steps, 3, 2) && !animation::visible(&a.steps, 4, 3));
        // After the last one, the first again.
        let mut a = anim(vec![one(1), one(3), one(4)], vec![7, 7]);
        replay(&mut a, &[(7, 0), (7, 1), (7, 2)]);
        assert_eq!((a.steps.iter().map(|s| s[0].id).collect::<Vec<_>>(), a.main()), (vec![3, 4, 3, 1], 4));
        // The topmost trigger under the point.
        let a = anim(vec![one(1), one(2)], vec![7, 8]);
        assert_eq!(trigger_at(&a, 0, 130., 130.), Some(8));
        assert_eq!(trigger_at(&a, 0, 105., 105.), Some(7));
        assert_eq!(trigger_at(&a, 0, 10., 10.), None);
    }
}

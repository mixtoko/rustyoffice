//! Timelines over the sheet: what is chosen, the kind of step, and a bar with a block for each one.
use super::slicers::{frame_of, look, Look};
use super::*;
use spreadsheet::slicers::Slicer;
use spreadsheet::timelines::{Level, Period};

/// What is known of the timelines in view.
#[derive(Default)]
pub struct Timelines {
    /// By sheet and object: their steps, until something changes.
    periods: HashMap<(usize, usize), Arc<Vec<Period>>>,
    /// First step in view, by name and kind of step.
    first: HashMap<(String, usize), usize>,
    /// Steps being swept with the mouse: the object, and the first and the last one.
    pub ghost: Option<(usize, usize, usize)>,
}

impl Timelines {
    pub fn changed(&mut self) {
        self.periods.clear();
    }
}
/// Names of the kinds of step.
pub const NAMES: [&str; 4] = ["Años", "Trimestres", "Meses", "Días"];
const HEAD: f32 = 28.;
/// Where its lines are when it has a title: what is chosen, the years, the names and the blocks.
const LINES: [f32; 4] = [32., 56., 72., 90.];
const BLOCK: f32 = 20.;

struct Placed {
    periods: Arc<Vec<Period>>,
    first: usize,
    /// How many fit, and how wide each one is.
    fit: usize,
    wide: f32,
    /// What the lines move up without a title.
    up: f32,
}
impl Placed {
    fn last(&self) -> usize {
        self.periods.len().saturating_sub(self.fit)
    }
    /// The steps in view and the left side of each one.
    fn seen(&self, x: f32, z: f32) -> impl Iterator<Item = (usize, &Period, f32)> + '_ {
        let (first, wide) = (self.first, self.wide);
        self.periods.iter().enumerate().skip(first).take(self.fit).map(move |(n, p)| (n, p, x + 10. * z + (n - first) as f32 * wide))
    }
}
/// Where the parts of a timeline that can be clicked are on screen.
pub struct TimeSpots {
    pub periods: Vec<(Rect, usize)>,
    pub clear: Option<Rect>,
    pub level: Option<Rect>,
    /// Sides of the scroll bar, before and after its handle.
    pub back: Option<Rect>,
    pub forth: Option<Rect>,
}

/// How a style looks, without texts.
pub fn sample(style: Option<&str>, styles: &spreadsheet::styles::Styles, [x, y, w, h]: Rect) -> Vec<Command> {
    let k = look(Some(style.unwrap_or(spreadsheet::timelines::DEFAULT_STYLE)), styles);
    let mut o = vec![Command::Rect { x, y, w, h, color: k.back }];
    o.extend(frame_of(&k, [x, y, w, h]));
    let mut bar = |x, y, w, h, color| o.push(Command::Rect { x, y, w, h, color });
    bar(x + 8., y + 13., w * 0.5, 3., k.title);
    bar(x + 6., y + 28., w - 12., 1., k.line);
    bar(x + 8., y + 42., w * 0.35, 2., k.title);
    let n = 5;
    let wide = (w - 20.) / n as f32;
    for i in 0..n {
        bar(x + 12. + i as f32 * wide, y + 76., wide * 0.5, 2., k.title);
        bar(x + 10. + i as f32 * wide, y + LINES[3], wide - 2., BLOCK, if (1..4).contains(&i) { k.accent } else { 0xD9D9D9 });
    }
    o
}

impl SheetView {
    fn timeline(&mut self, i: usize, s: &Slicer, [_, _, w, _]: Rect, z: f32) -> Placed {
        let periods = match self.timelines.periods.get(&(self.idx, i)) {
            Some(e) => e.clone(),
            None => {
                let e = Arc::new(s.periods().0);
                self.timelines.periods.insert((self.idx, i), e.clone());
                e
            }
        };
        let level = s.time.as_ref().map(|t| t.level).unwrap_or_default();
        let wide = z * match level {
            Level::Years => 54.,
            Level::Quarters | Level::Months => 44.,
            Level::Days => 30.,
        };
        let fit = (((w - 20. * z) / wide).floor() as usize).max(1);
        let mut p = Placed { periods, first: 0, fit, wide, up: if s.show_caption { 0. } else { HEAD } };
        let begins = |p: &Placed| {
            let t = s.time.as_ref()?;
            if let Some(d) = t.first.or(t.span.map(|s| s.0)) {
                return Some(p.periods.partition_point(|x| x.span.1 < d));
            }
            p.periods.iter().position(|x| x.data)
        };
        p.first = self.timelines.first.get(&(s.name.clone(), level as usize)).copied().or_else(|| begins(&p)).unwrap_or(0).min(p.last());
        p
    }
    /// Its scroll bar and the handle, if there is more than fits.
    fn time_bar(p: &Placed, [x, y, w, h]: Rect, z: f32) -> Option<(Rect, Rect)> {
        if p.periods.len() <= p.fit {
            return None;
        }
        let track = [x + 10. * z, y + h - 16. * z, w - 20. * z, 9. * z];
        let size = (track[2] * p.fit as f32 / p.periods.len() as f32).max(16. * z).min(track[2]);
        let at = (track[2] - size) * p.first as f32 / p.last().max(1) as f32;
        Some((track, [track[0] + at, track[1], size, track[3]]))
    }
    fn time_level([x, y, w, _]: Rect, p: &Placed, z: f32) -> Rect {
        [x + w - 112. * z, y + (LINES[0] - p.up) * z, 102. * z, 20. * z]
    }
    pub(super) fn draw_timeline(&mut self, i: usize, s: &Slicer, b: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        let p = self.timeline(i, s, b, z);
        let k: Look = look(Some(s.style.as_deref().unwrap_or(spreadsheet::timelines::DEFAULT_STYLE)), &self.workbook.styles);
        let [x, y, w, h] = b;
        o.push(Command::Rect { x, y, w, h, color: k.back });
        o.extend(frame_of(&k, b));
        o.push(Command::Clip { x, y, w, h });
        if s.show_caption {
            slicers::write(f, o, &s.caption, [x + 8. * z, y, w - 38. * z, HEAD * z], true, k.title, 14.67 * z, false);
            o.push(Command::Rect { x: x + 6. * z, y: y + HEAD * z, w: w - 12. * z, h: 1f32.max(z), color: k.line });
            slicers::funnel(o, Self::slicer_clear(b, z), p.periods.iter().any(|e| !e.selected), z);
        }
        let line = |n: usize| y + (LINES[n] - p.up) * z;
        let level = Self::time_level(b, &p, z);
        slicers::write(f, o, &s.span_text(), [x + 10. * z, line(0), (level[0] - x - 14. * z).max(1.), 20. * z], false, k.title, 13. * z, false);
        let name = crate::lang::tr(NAMES[s.time.as_ref().map_or(2, |t| t.level as usize)]).to_uppercase();
        slicers::write(f, o, &name, [level[0], level[1], level[2] - 14. * z, level[3]], false, 0x595959, 11.5 * z, true);
        let (ax, ay) = (level[0] + level[2] - 10. * z, level[1] + 8. * z);
        o.push(Command::Polygon { points: vec![(ax, ay), (ax + 8. * z, ay), (ax + 4. * z, ay + 5. * z)], color: 0x595959 });
        let ghost = self.timelines.ghost.filter(|g| g.0 == i).map(|g| (g.1.min(g.2), g.1.max(g.2)));
        for (n, e, left) in p.seen(x, z) {
            if let Some(t) = &e.above {
                slicers::write(f, o, t, [left, line(1), (x + w - left).max(1.), 16. * z], true, 0x404040, 11.5 * z, false);
            }
            slicers::write(f, o, &e.label, [left, line(2), p.wide - 3. * z, 16. * z], false, if e.data { 0x404040 } else { 0x959595 }, 11.5 * z, false);
            let on = ghost.map_or(e.selected, |g| n >= g.0 && n <= g.1);
            // The blocks that are chosen touch each other.
            let gap = if on && ghost.map_or(p.periods.get(n + 1).is_some_and(|e| e.selected), |g| n < g.1) { 0. } else { 2. * z };
            let color = match (on, e.data) {
                (true, true) => k.accent,
                (true, false) => spreadsheet::slicer_styles::lighten(k.accent, 0.35),
                (false, true) => 0xD0D0D0,
                (false, false) => 0xE6E6E6,
            };
            o.push(Command::Rect { x: left, y: line(3), w: p.wide - gap, h: BLOCK * z, color });
        }
        // The year that began before what is in view.
        if p.seen(x, z).next().is_some_and(|e| e.1.above.is_none()) {
            let next = p.seen(x, z).find(|e| e.1.above.is_some()).map_or(x + w, |e| e.2);
            if let Some(t) = p.periods[..p.first].iter().rev().find_map(|e| e.above.as_ref()).filter(|_| next > x + 60. * z) {
                slicers::write(f, o, t, [x + 10. * z, line(1), next - x - 12. * z, 16. * z], true, 0x404040, 11.5 * z, false);
            }
        }
        if let Some((track, handle)) = Self::time_bar(&p, b, z) {
            for (c, color) in [(track, 0xEFEFEF), (handle, 0xA6A6A6)] {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
            }
        }
        o.push(Command::EndClip);
    }
    /// The timelines in view and what can be clicked of each one, where it is seen.
    pub fn time_spots(&mut self) -> Vec<(usize, TimeSpots)> {
        let list = self.slicers_seen(true);
        let Some(z) = self.sheet().filter(|_| !list.is_empty()).map(|h| self.geo(&h).z) else { return vec![] };
        list.into_iter()
            .map(|(i, s, b, seen)| {
                let p = self.timeline(i, &s, b, z);
                let at = |c: Rect| slicers::cut(c, seen).map(|c| self.seen(c));
                // From the names to the end of the blocks.
                let (y, h) = (b[1] + (LINES[2] - p.up) * z, (LINES[3] - LINES[2] + BLOCK) * z);
                let periods = p.seen(b[0], z).filter_map(|(n, _, left)| Some((at([left, y, p.wide, h])?, n))).collect();
                let clear = (s.show_caption && p.periods.iter().any(|e| !e.selected)).then(|| Self::slicer_clear(b, z)).and_then(at);
                let bar = Self::time_bar(&p, b, z);
                let back = bar.and_then(|(t, h)| at([t[0], t[1], h[0] - t[0], t[3]]));
                let forth = bar.and_then(|(t, h)| at([h[0] + h[2], t[1], t[0] + t[2] - h[0] - h[2], t[3]]));
                (i, TimeSpots { periods, clear, level: at(Self::time_level(b, &p, z)), back, forth })
            })
            .collect()
    }
    /// Moves a timeline some steps, or a whole view.
    pub fn scroll_timeline(&mut self, i: usize, steps: isize, page: bool) {
        let Some((s, b, h)) = self.workbook.slicer(self.idx, i).cloned().zip(self.object_box(i)).zip(self.sheet()).map(|((s, b), h)| (s, b, h)) else { return };
        let z = self.geo(&h).z;
        let p = self.timeline(i, &s, b, z);
        let first = p.first.saturating_add_signed(if page { steps * p.fit as isize } else { steps }).min(p.last());
        let level = s.time.as_ref().map(|t| t.level).unwrap_or_default();
        self.timelines.first.insert((s.name.clone(), level as usize), first);
    }
    /// The days of some steps of a timeline.
    pub fn days_of(&self, i: usize, a: usize, b: usize) -> Option<spreadsheet::timelines::Span> {
        let v = self.workbook.slicer(self.idx, i)?.periods().0;
        Some((v.get(a.min(b))?.span.0, v.get(a.max(b))?.span.1))
    }
}

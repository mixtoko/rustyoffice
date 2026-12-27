//! Slides of another file in small, to choose among them. They are drawn in another thread as they are seen: the
//! window goes on meanwhile, and only some of them are kept.
use super::super::dialog::{Act, Dialog};
use super::super::*;
use presentation::edit::Editor;
use render::canvas::{rgb8, Canvas};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Pictures kept at once, and what they may take together.
const MOST: usize = 240;
const MOST_BYTES: usize = 32 << 20;
/// Between two slides, and below each one, for its name.
const GAP: f32 = 12.;
const NAME: f32 = 22.;
/// How many side by side.
pub(in crate::ui) const COLUMNS: usize = 3;

#[derive(Default)]
struct State {
    /// The slides in view that are not drawn yet, and the size of their pictures.
    wanted: Vec<usize>,
    px: (u32, u32),
    /// Those drawn, as PNG; nothing if one cannot be.
    done: HashMap<usize, Option<Arc<Vec<u8>>>>,
    stop: bool,
}
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    from: Mutex<Editor>,
    /// The slide of each picture, if they are not all of them.
    slides: Option<Vec<usize>>,
}
fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
pub(in crate::ui) struct Previews {
    shared: Arc<Shared>,
    /// Width over height.
    shape: f32,
}
impl Drop for Previews {
    fn drop(&mut self) {
        held(&self.shared.state).stop = true;
        self.shared.wake.notify_all();
    }
}
/// The slide in the middle of a picture of that size.
pub(super) fn picture(e: &mut Editor, i: usize, (w, h): (u32, u32), f: &mut Fonts, painter: &mut Painter) -> Option<Vec<u8>> {
    let page = e.draw(i, f).ok()?.0;
    let mut px = vec![0xFFFFFF; w as usize * h as usize];
    let k = (w as f32 / page.width.max(1.)).min(h as f32 / page.height.max(1.));
    let mut l = Canvas::new(&mut px, w as usize, h as usize);
    // What it shows may be read in other threads: the picture is made again when it is there.
    for _ in 0..100 {
        painter.unfinished = false;
        painter.paint(&mut l, &page.commands, k, (w as f32 - page.width * k) / 2., (h as f32 - page.height * k) / 2.);
        if !painter.unfinished {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    render::image_write::png_with(&rgb8(&px), w, h, image::ExtendedColorType::Rgb8, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Sub)
}
fn work(s: &Shared, em: &EventSender) {
    let (mut fonts, mut painter) = (Fonts::default(), Painter::default());
    loop {
        let (i, px) = {
            let mut st = held(&s.state);
            loop {
                if st.stop {
                    return;
                }
                if let Some(i) = st.wanted.first() {
                    break (*i, st.px);
                }
                st = s.wake.wait(st).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let made = catch_unwind(AssertUnwindSafe(|| picture(&mut held(&s.from), s.slides.as_ref().map_or(i, |v| v.get(i).copied().unwrap_or(usize::MAX)), px, &mut fonts, &mut painter))).ok().flatten();
        let mut st = held(&s.state);
        // Another size is asked for since.
        if st.px == px {
            st.done.insert(i, made.map(Arc::new));
            st.wanted.retain(|k| *k != i);
        }
        drop(st);
        em(Event::Painted);
    }
}

impl Previews {
    pub fn new(from: Editor, em: EventSender) -> Previews {
        Self::of(from, None, em)
    }
    /// Those of some slides.
    pub fn of(from: Editor, slides: Option<Vec<usize>>, em: EventSender) -> Previews {
        let (w, h) = from.sizes();
        let shared = Arc::new(Shared { state: Mutex::default(), wake: Condvar::new(), from: Mutex::new(from), slides });
        let s = shared.clone();
        // Without it there are only the names.
        let _ = std::thread::Builder::new().name("miniaturas".into()).stack_size(16 << 20).spawn(move || {
            work(&s, &em);
            drop(s);
            crate::platform::release_memory();
        });
        Previews { shared, shape: (w / h.max(1.)).clamp(0.2, 5.) }
    }
    /// The file, when the slide that is being drawn is over.
    pub fn with<T>(&self, f: impl FnOnce(&mut Editor) -> T) -> T {
        // Nothing else is drawn before.
        held(&self.shared.state).wanted.clear();
        f(&mut held(&self.shared.from))
    }
    /// Those in view, and the picture of each one if it is there.
    fn seen(&self, range: std::ops::Range<usize>, px: (u32, u32)) -> Vec<Option<Option<Arc<Vec<u8>>>>> {
        let mut st = held(&self.shared.state);
        if st.px != px {
            st.px = px;
            st.done.clear();
        }
        let bytes: usize = st.done.values().flatten().map(|b| b.len()).sum();
        if st.done.len() > MOST || bytes > MOST_BYTES {
            // Only what is near: a screen before and another after.
            let n = range.len();
            st.done.retain(|k, _| (range.start.saturating_sub(n)..range.end + n).contains(k));
        }
        let v: Vec<_> = range.clone().map(|k| st.done.get(&k).cloned()).collect();
        st.wanted = range.zip(&v).filter(|x| x.1.is_none()).map(|x| x.0).collect();
        if !st.wanted.is_empty() {
            self.shared.wake.notify_one();
        }
        v
    }
    /// The size of each slide in a grid that wide.
    fn cell(&self, width: f32) -> (f32, f32) {
        let w = ((width - 8. - GAP * (COLUMNS + 1) as f32) / COLUMNS as f32).floor();
        // One that stands would take the whole window.
        let h = (w / self.shape).min(w * 0.8).floor();
        ((h * self.shape).min(w).floor(), h)
    }
}

/// The slides of a grid: those marked have a tick.
pub(in crate::ui) struct Grid {
    pub id: u8,
    pub size: (f32, f32),
    pub names: Vec<String>,
    pub selected: usize,
    pub marked: Vec<bool>,
    pub previews: Rc<Previews>,
}
impl App {
    /// The grid at `x`, `y`.
    pub(in crate::ui) fn paint_slides(&mut self, o: &mut Vec<Command>, d: &mut Dialog, g: &Grid, (x, y): (f32, f32), t: &Theme) {
        let (width, height) = g.size;
        let c = [x, y, width, height];
        o.push(Command::Rect { x, y, w: width, h: height, color: t.field });
        let (cw, ch) = g.previews.cell(width);
        let (step_x, step_y) = ((width - 8. - GAP) / COLUMNS as f32, ch + NAME + GAP);
        let n = g.names.len();
        let rows = n.div_ceil(COLUMNS);
        let whole = (((height - GAP) / step_y) as usize).max(1);
        let from = d.follow(g.id, g.selected / COLUMNS, whole, rows);
        o.push(Command::Clip { x, y, w: width, h: height });
        let range = from * COLUMNS..((from + whole + 1) * COLUMNS).min(n);
        let px = ((cw * self.e).round().max(1.) as u32, (ch * self.e).round().max(1.) as u32);
        let pictures = g.previews.seen(range.clone(), px);
        for (k, picture) in range.zip(pictures) {
            let (row, col) = ((k / COLUMNS - from) as f32, (k % COLUMNS) as f32);
            let q = [x + GAP / 2. + col * step_x, y + GAP / 2. + row * step_y, step_x, step_y];
            let (px, py) = ((q[0] + (step_x - cw) / 2.).round(), q[1] + 5.);
            let on = g.marked.get(k) == Some(&true);
            let over = inside(q, self.mouse.0, self.mouse.1) && inside(c, self.mouse.0, self.mouse.1);
            if k == g.selected || over {
                o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: if k == g.selected { t.active_header } else { t.over } });
            }
            match &picture {
                Some(Some(b)) => o.push(Command::Image { x: px, y: py, w: cw, h: ch, data: b.clone(), clip: [0.; 4] }),
                p => {
                    o.push(Command::Rect { x: px, y: py, w: cw, h: ch, color: 0xFFFFFF });
                    self.label(o, if p.is_none() { "…" } else { "?" }, px + cw / 2., py + ch / 2., 14., 0x909090, true);
                }
            }
            let line = if on { 2. } else { 1. };
            o.extend(render::frame(px - line, py - line, cw + 2. * line, ch + 2. * line, line, if on { t.accent } else { t.line }));
            if on {
                let s = 18.;
                o.push(Command::Rect { x: px + cw - s, y: py, w: s, h: s, color: t.accent });
                let at = |a: f32, b: f32| (px + cw - s + a * s, py + b * s);
                for (a, b) in [(at(0.24, 0.52), at(0.43, 0.72)), (at(0.43, 0.72), at(0.78, 0.3))] {
                    o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 2., color: 0xFFFFFF, dash: render::Dash::Solid });
                }
            }
            // Not one that would be out of the grid: whatever reads the screen would find it on what is below.
            if py + ch + NAME / 2. < y + height {
                self.clipped(o, &g.names[k], px, py + ch + 14., cw, 12.5, t.text);
            }
            if let Some(q) = cut(q, c) {
                self.areas.push((q, Action::Dialog(Act::Choose(g.id, k as u16))));
            }
        }
        d.slides_at(g, c);
        o.push(Command::EndClip);
        o.extend(render::frame(x, y, width, height, 1., if d.focus == g.id { t.accent } else { t.line }));
        if rows > whole {
            let bar = (height * whole as f32 / rows as f32).max(12.);
            let at = (height - bar) * from as f32 / (rows - whole) as f32;
            o.push(Command::Rect { x: x + width - 5., y: y + at, w: 3., h: bar, color: t.muted });
        }
    }
}
/// The part of a box that is inside of another.
fn cut(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    let (r, s) = ((a[0] + a[2]).min(b[0] + b[2]), (a[1] + a[3]).min(b[1] + b[3]));
    (r > x && s > y).then_some([x, y, r - x, s - y])
}

//! Text turned a quarter: table cells and shapes with vertical text. It is laid out as any other
//! and what comes out is turned, so that nothing else needs to know how it reads.
use crate::{DrawList, PageText};
use render::{Command, Figure, Paint};

/// Turns a rectangle of a sheet of `length` by `across`.
fn turn_box([x, y, w, h]: [f32; 4], turn: i8, length: f32, across: f32) -> [f32; 4] {
    if turn < 0 { [y, length - x - w, h, w] } else { [across - y - h, x, h, w] }
}
impl DrawList {
    /// A picture of `w` × `h` with its frame, mirrored and turned over its centre.
    pub(crate) fn placed(mut self, turn: f32, flip: (bool, bool), w: f32, h: f32) -> DrawList {
        let place = crate::art::placed(turn, flip, w, h);
        for c in &mut self.cmds {
            let (b, fill) = match c {
                Command::Figure(f) => {
                    f.transform(&place);
                    continue;
                }
                Command::Image { x, y, w, h, data, clip } => ([*x, *y, *w, *h], Paint::Image { data: data.clone(), clip: *clip, m: [*w, 0., 0., *h, *x, *y], alpha: 1., look: Default::default() }),
                Command::Overlay { x, y, w, h, color, alpha } => ([*x, *y, *w, *h], Paint::Solid(*color, *alpha)),
                _ => continue,
            };
            let [x, y, w, h] = b;
            let mut f = Figure { contours: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)], fill: Some(fill), stroke: None };
            f.transform(&place);
            *c = Command::Figure(f.into());
        }
        self
    }
    /// What was laid out in lines of `length`, one below another up to `across`, turned a quarter:
    /// clockwise (1) or anticlockwise (-1). It takes `across` by `length`.
    pub(crate) fn turned(mut self, turn: i8, length: f32, across: f32) -> DrawList {
        let point = |p: (f32, f32)| if turn < 0 { (p.1, length - p.0) } else { (across - p.1, p.0) };
        let of = |b: [f32; 4]| turn_box(b, turn, length, across);
        for c in &mut self.cmds {
            match c {
                Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Clip { x, y, w, h } => [*x, *y, *w, *h] = of([*x, *y, *w, *h]),
                Command::Line { x0, y0, x1, y1, .. } => ((*x0, *y0), (*x1, *y1)) = (point((*x0, *y0)), point((*x1, *y1))),
                Command::Polygon { points, .. } => points.iter_mut().for_each(|p| *p = point(*p)),
                Command::Figure(f) => f.transform(&point),
                Command::Text { x, y, rotation, .. } => {
                    (*x, *y) = point((*x, *y));
                    *rotation -= 90. * turn as f32;
                }
                Command::Image { x, y, w, h, data, clip } => {
                    let corners = vec![(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)];
                    let fill = Paint::Image { data: data.clone(), clip: *clip, m: [*w, 0., 0., *h, *x, *y], alpha: 1., look: Default::default() };
                    let mut f = Figure { contours: vec![(corners, true)], fill: Some(fill), stroke: None };
                    f.transform(&point);
                    *c = Command::Figure(f.into());
                }
                Command::EndClip | Command::ScreenOnly(_) => {}
            }
        }
        for t in &mut self.texts {
            [t.x, t.y, t.w, t.h] = of([t.x, t.y, t.w, t.h]);
            t.turn = turn;
        }
        self.links.iter_mut().chain(&mut self.comments).for_each(|l| l.bbox = of(l.bbox));
        self.objects.iter_mut().for_each(|o| o.bbox = of(o.bbox));
        self.balloons.iter_mut().for_each(|b| (b.x, b.y) = point((b.x, b.y)));
        // Their columns are not dragged.
        self.tables.clear();
        self
    }
}
impl PageText {
    /// What it takes along its line.
    pub fn length(&self) -> f32 {
        if self.turn == 0 { self.w } else { self.h }
    }
    /// How far along its line a point of the page is.
    pub fn along(&self, x: f32, y: f32) -> f32 {
        match self.turn {
            0 => x - self.x,
            t if t < 0 => self.y + self.h - y,
            _ => y - self.y,
        }
    }
    /// The box of the part between two distances along its line.
    pub fn part(&self, a: f32, b: f32) -> [f32; 4] {
        // Right to left, the start of the part is on the right.
        let (a, d) = (a.min(b), (b - a).abs());
        match self.turn {
            0 => [self.x + a, self.y, d, self.h],
            t if t < 0 => [self.x, self.y + self.h - a - d, self.w, d],
            _ => [self.x, self.y + a, self.w, d],
        }
    }
}

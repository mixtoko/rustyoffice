//! Text turned a quarter: table cells and shapes with vertical text. It is laid out as any other
//! and what comes out is turned, so that nothing else needs to know how it reads.
use crate::{Angle, DrawList, PageLink, PageText};
use render::{Command, Figure, Paint};

/// Turns a rectangle of a sheet of `length` by `across`.
fn turn_box([x, y, w, h]: [f32; 4], turn: i8, length: f32, across: f32) -> [f32; 4] {
    if turn < 0 { [y, length - x - w, h, w] } else { [across - y - h, x, h, w] }
}
/// Moves what a command draws to where `place` takes its points, which is `turn` degrees turned, clockwise.
fn turn_command(c: &mut Command, place: &dyn Fn((f32, f32)) -> (f32, f32), turn: f32) {
    let ([x, y, w, h], fill) = match c {
        Command::Figure(f) => return f.transform(place),
        Command::Line { x0, y0, x1, y1, .. } => {
            ((*x0, *y0), (*x1, *y1)) = (place((*x0, *y0)), place((*x1, *y1)));
            return;
        }
        Command::Polygon { points, .. } => return points.iter_mut().for_each(|p| *p = place(*p)),
        Command::Text { x, y, rotation, .. } => {
            (*x, *y) = place((*x, *y));
            *rotation -= turn;
            return;
        }
        // It has no turn of its own: all that has to be seen is inside.
        Command::Clip { x, y, w, h } => {
            [*x, *y, *w, *h] = around(corners([*x, *y, *w, *h]).map(place));
            return;
        }
        Command::EndClip | Command::ScreenOnly(_) => return,
        Command::Image { x, y, w, h, data, clip } => ([*x, *y, *w, *h], Paint::Image { data: data.clone(), clip: *clip, m: [*w, 0., 0., *h, *x, *y], alpha: 1., look: Default::default() }),
        Command::Overlay { x, y, w, h, color, alpha } => ([*x, *y, *w, *h], Paint::Solid(*color, *alpha)),
        Command::Rect { x, y, w, h, color } => ([*x, *y, *w, *h], Paint::Solid(*color, 1.)),
    };
    let mut f = Figure { contours: vec![(corners([x, y, w, h]).to_vec(), true)], fill: Some(fill), stroke: None };
    f.transform(place);
    *c = Command::Figure(f.into());
}
fn corners([x, y, w, h]: [f32; 4]) -> [(f32, f32); 4] {
    [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}
/// The box that has some points inside.
fn around(v: [(f32, f32); 4]) -> [f32; 4] {
    let ends = |k: fn(&(f32, f32)) -> f32| v.iter().map(k).fold((f32::MAX, f32::MIN), |e, p| (e.0.min(p), e.1.max(p)));
    let ((x0, x1), (y0, y1)) = (ends(|p| p.0), ends(|p| p.1));
    [x0, y0, x1 - x0, y1 - y0]
}
/// Turns a point these degrees, clockwise, over the centre of a box.
pub(crate) fn over([x, y, w, h]: [f32; 4], turn: f32, p: (f32, f32)) -> (f32, f32) {
    let (q, r) = crate::art::placed(turn, (false, false), w, h)((p.0 - x, p.1 - y));
    (q + x, r + y)
}
impl DrawList {
    /// What was laid out in a box of `w` × `h`, mirrored and turned over its centre. Letters are not
    /// mirrored: only pictures are, with their frame.
    pub(crate) fn placed(mut self, turn: f32, flip: (bool, bool), w: f32, h: f32) -> DrawList {
        let place = crate::art::placed(turn, flip, w, h);
        self.cmds.iter_mut().for_each(|c| turn_command(c, &place, turn));
        // The boxes stay as they are, turned over their own centre.
        let moved = |b: &mut [f32; 4]| {
            let (x, y) = place((b[0] + b[2] / 2., b[1] + b[3] / 2.));
            (b[0], b[1]) = (x - b[2] / 2., y - b[3] / 2.);
        };
        for t in &mut self.texts {
            let mut b = [t.x, t.y, t.w, t.h];
            moved(&mut b);
            (t.x, t.y) = (b[0], b[1]);
            t.angle = Angle::new(t.angle.degrees() + turn);
        }
        for l in self.links.iter_mut().chain(&mut self.comments) {
            moved(&mut l.bbox);
            l.turn += turn;
        }
        for o in &mut self.objects {
            moved(&mut o.bbox);
            o.turn += turn;
        }
        self.balloons.iter_mut().for_each(|b| (b.x, b.y) = place((b.x, b.y)));
        // Their columns are not dragged.
        self.tables.clear();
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
    /// Read as any other: neither up, down nor turned.
    pub fn is_level(&self) -> bool {
        self.turn == 0 && self.angle == Angle::NONE
    }
    /// What it takes along its line.
    pub fn length(&self) -> f32 {
        if self.turn == 0 { self.w } else { self.h }
    }
    /// A point of the page as the box of the text would have it if it were not turned.
    pub fn flat(&self, x: f32, y: f32) -> (f32, f32) {
        if self.angle == Angle::NONE { (x, y) } else { over([self.x, self.y, self.w, self.h], -self.angle.degrees(), (x, y)) }
    }
    /// The corner of another text, seen from this one: with both turned the same, side by side they
    /// are at the same height.
    pub fn corner_of(&self, o: &PageText) -> (f32, f32) {
        if self.angle == Angle::NONE {
            return (o.x, o.y);
        }
        let (x, y) = self.flat(o.x + o.w / 2., o.y + o.h / 2.);
        (x - o.w / 2., y - o.h / 2.)
    }
    /// Whether a point of the page is on it.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let (x, y) = self.flat(x, y);
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
    /// The box on the page with all of it inside.
    pub fn around(&self) -> [f32; 4] {
        around_turned([self.x, self.y, self.w, self.h], self.angle.degrees())
    }
    /// How far along its line a point of the page is.
    pub fn along(&self, x: f32, y: f32) -> f32 {
        let (x, y) = self.flat(x, y);
        match self.turn {
            0 => x - self.x,
            t if t < 0 => self.y + self.h - y,
            _ => y - self.y,
        }
    }
    /// The point of the page in the middle of the line at a distance along it.
    pub fn at(&self, d: f32) -> (f32, f32) {
        let [x, y, w, h] = self.part(d, d);
        (x + w / 2., y + h / 2.)
    }
    /// The box of the part between two distances along its line, turned `angle` degrees over its own centre.
    pub fn part(&self, a: f32, b: f32) -> [f32; 4] {
        // Right to left, the start of the part is on the right.
        let (a, d) = (a.min(b), (b - a).abs());
        let [x, y, w, h] = match self.turn {
            0 => [self.x + a, self.y, d, self.h],
            t if t < 0 => [self.x, self.y + self.h - a - d, self.w, d],
            _ => [self.x, self.y + a, self.w, d],
        };
        if self.angle == Angle::NONE {
            return [x, y, w, h];
        }
        let (cx, cy) = over([self.x, self.y, self.w, self.h], self.angle.degrees(), (x + w / 2., y + h / 2.));
        [cx - w / 2., cy - h / 2., w, h]
    }
    /// Something drawn over the text as if it were not turned, where it is.
    pub fn over(&self, mut c: Command) -> Command {
        if self.angle != Angle::NONE {
            turn_command(&mut c, &|p| over([self.x, self.y, self.w, self.h], self.angle.degrees(), p), self.angle.degrees());
        }
        c
    }
}
impl PageLink {
    /// Whether a point of the page is on it.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        let [a, b, w, h] = self.bbox;
        let (x, y) = if self.turn == 0. { (x, y) } else { over(self.bbox, -self.turn, (x, y)) };
        x >= a && x <= a + w && y >= b && y <= b + h
    }
    /// The box on the page with all of it inside.
    pub fn around(&self) -> [f32; 4] {
        around_turned(self.bbox, self.turn)
    }
    /// Its corners, from the one where its text begins, clockwise.
    pub fn corners(&self) -> [(f32, f32); 4] {
        corners(self.bbox).map(|p| if self.turn == 0. { p } else { over(self.bbox, self.turn, p) })
    }
}
fn around_turned(b: [f32; 4], turn: f32) -> [f32; 4] {
    if turn == 0. { b } else { around(corners(b).map(|p| over(b, turn, p))) }
}
/// A box of the page turned over its own centre, of a colour.
pub fn turned_box(b: [f32; 4], turn: f32, color: u32, alpha: f32) -> Command {
    let [x, y, w, h] = b;
    let mut c = Command::Overlay { x, y, w, h, color, alpha };
    if turn != 0. {
        turn_command(&mut c, &|p| over(b, turn, p), turn);
    }
    c
}

//! What the wheel of a mouse and two fingers on a touchpad move. A mouse sends whole notches; a
//! touchpad, and a wheel of high resolution, many small steps, which only together are a notch.
//! Everything that moves by rows or turns a page counts them here.
use super::*;
use std::time::{Duration, Instant};

/// What a notch of a mouse moves, in pixels.
pub(super) const NOTCH: f64 = 60.;
/// After this without moving, what was left over is forgotten and another gesture begins.
const PAUSE: Duration = Duration::from_millis(200);
/// How far the fingers go to turn a page.
const TURN: f64 = 40.;
/// The slowest that counts as pushing again, in pixels of a step.
const PUSH: f64 = 8.;
/// No step is longer, so that what is counted cannot overflow.
const LONGEST: f64 = 1e6;

/// What is being moved. When it changes, what was left over from the last one is forgotten.
pub(super) type Place = (&'static str, usize);

#[derive(Default)]
pub(super) struct Wheel {
    place: Place,
    /// Moved and not yet given.
    left: f64,
    down: bool,
    last: Option<Instant>,
    push: Push,
    /// Where the mouse was when a dialog was moved: while it stays there, what comes under it does not take the wheel.
    pub moved_at: Option<(f32, f32)>,
    /// Each step is a notch, whatever its size: the system speeds up those of a mouse.
    pub notches: bool,
}
/// The gesture that turns pages: it turns one, however far it and its inertia go. Pushing again
/// while that lasts is another gesture.
#[derive(Default)]
struct Push {
    turned: bool,
    speed: f64,
    fastest: f64,
    /// The slowest since it began to stop.
    slowest: Option<f64>,
}

/// What the zoom does.
#[derive(Debug, PartialEq)]
pub(super) enum Zoom {
    /// To the next step, in or out.
    Step(i32),
    By(f32),
}

fn sane(d: f64) -> f64 {
    if d.is_finite() { d.clamp(-LONGEST, LONGEST) } else { 0. }
}
/// Whole notches of a mouse. Those of a touchpad are hardly ever exactly that.
fn is_notch(d: f64) -> bool {
    d.abs() >= NOTCH && (d / NOTCH).fract() == 0.
}

impl Wheel {
    /// Whole rows moved, when a notch moves `per` of them.
    pub fn rows(&mut self, place: Place, d: f64, per: u32) -> i64 {
        self.rows_at(place, d, per, Instant::now())
    }
    fn rows_at(&mut self, place: Place, d: f64, per: u32, now: Instant) -> i64 {
        let d = sane(d);
        if d == 0. {
            return 0;
        }
        self.goes_on(place, d, now);
        if self.notches {
            return if d < 0. { -(per as i64) } else { per as i64 };
        }
        let unit = NOTCH / per.max(1) as f64;
        self.left += d;
        // A third of a notch, three times, is a notch.
        let n = (self.left / unit + 1e-3 * d.signum()).trunc();
        self.left -= n * unit;
        n as i64
    }
    /// The same for what moves by pixels.
    pub fn pixels(&self, d: f64) -> f32 {
        (if self.notches && d != 0. { NOTCH.copysign(d) } else { sane(d) }) as f32
    }
    /// Pages to turn: one for each notch or gesture.
    pub fn turn(&mut self, place: Place, d: f64) -> i32 {
        self.turn_at(place, d, Instant::now())
    }
    fn turn_at(&mut self, place: Place, d: f64, now: Instant) -> i32 {
        let d = sane(d);
        if d == 0. {
            return 0;
        }
        let way = if d < 0. { -1 } else { 1 };
        let fresh = !self.goes_on(place, d, now);
        if self.notches || is_notch(d) {
            (self.left, self.push) = (0., Push::default());
            return way;
        }
        let p = &mut self.push;
        if fresh {
            *p = Push::default();
        }
        // The steps are uneven: their average says if it slows down.
        p.speed = if fresh { d.abs() } else { (2. * p.speed + d.abs()) / 3. };
        if p.turned {
            p.fastest = p.fastest.max(p.speed);
            if p.slowest.is_some() || p.speed < p.fastest / 3. {
                p.slowest = Some(p.slowest.unwrap_or(p.speed).min(p.speed));
            }
            if p.slowest.is_none_or(|s| p.speed < PUSH.max(3. * s)) {
                return 0;
            }
            (self.left, *p) = (0., Push { speed: p.speed, ..Default::default() });
        }
        self.left += d;
        if self.left.abs() < TURN {
            return 0;
        }
        self.left = 0.;
        (p.turned, p.fastest) = (true, p.speed);
        way
    }
    pub fn zoom(&mut self, d: f64) -> Option<Zoom> {
        let d = sane(d);
        if self.notches || is_notch(d) {
            return (d != 0.).then_some(Zoom::Step(if d < 0. { 1 } else { -1 }));
        }
        // By whole pixels: less than that no zoom would notice.
        let n = self.rows(("zoom", 0), d, NOTCH as u32).clamp(-240, 240);
        (n != 0).then(|| Zoom::By((n as f32 * -0.003).exp()))
    }
    /// Whether it goes on with the last one. If not, nothing is left over.
    fn goes_on(&mut self, place: Place, d: f64, now: Instant) -> bool {
        let on = self.place == place && self.down == (d > 0.) && self.last.is_some_and(|l| now.saturating_duration_since(l) < PAUSE);
        if !on {
            self.left = 0.;
        }
        (self.place, self.down, self.last) = (place, d > 0., Some(now));
        on
    }
}

impl App {
    /// The mouse of a system that speeds up the wheel: each step is a notch.
    pub fn wheel_by_notches(&mut self, on: bool) {
        self.wheel.notches = on;
    }
    /// The wheel with Ctrl.
    pub(super) fn wheel_zooms(&mut self, dy: f64) {
        // In the sorter it is the size of the slides, by columns.
        if self.in_sorter() {
            let n = self.wheel.rows(("sorter", 0), dy, 1);
            for _ in 0..n.unsigned_abs().min(20) {
                self.zoom(if n < 0 { 1 } else { -1 });
            }
            return;
        }
        match self.wheel.zoom(dy) {
            Some(Zoom::Step(n)) => self.zoom(n),
            Some(Zoom::By(k)) => self.zoom_with(|z| (z * k).clamp(0.25, z.max(4.))),
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "wheel_tests.rs"]
mod tests;

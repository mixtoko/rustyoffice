//! Videos that play inside their slide. Each one is decoded by a process of its own (`player`),
//! that sends its frames through a pipe; here a thread keeps the last one and wakes the window.
//! Where a frame goes, `play::Scene` knows: the shape of the clip is drawn once with a hole.
use super::*;
use crate::player::{self, Order, Said};
use presentation::animation::Call;
use presentation::edit::{MediaClip, MediaPlay};
use render::film::Hole;
use render::figure::Paint;
use render::sprite::Sprite;
use std::io::{Read, Write};
use std::process::{Child, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;

/// Videos that may play at the same time.
const MAX_FILMS: usize = 4;
/// How long a process may take to begin: longer than its library to open a file, for the first time
/// it also looks at all its plugins.
const OPENING: Duration = Duration::from_secs(45);
/// From here on it is said that a film is being opened.
const SLOW: Duration = Duration::from_secs(2);
/// How long it is said that a film has stopped.
const NOTICE: Duration = Duration::from_secs(8);
/// While it plays, it says something several times a second.
const SILENCE: Duration = Duration::from_secs(20);
/// How far beyond its end a film may go.
const BEYOND: u64 = 10_000;

/// What the thread that listens to a process leaves for the window.
#[derive(Default)]
struct Heard {
    /// The last frame, until it is taken, and room for the next one.
    frame: Option<(usize, usize, Vec<u32>)>,
    spare: Vec<u32>,
    ready: bool,
    picture: bool,
    length: u64,
    at: u64,
    ended: bool,
    gone: Option<Gone>,
    /// Messages, to know that it is alive.
    count: u64,
    /// The window has been woken and has not looked yet.
    told: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Gone {
    /// It cannot be played here.
    Unknown,
    /// Its process has died.
    Fallen,
}
type Shared = Arc<Mutex<Heard>>;
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// Reads what a process says until it ends.
fn listen(mut r: impl Read, heard: &Shared, wake: &dyn Fn()) {
    let mut px = vec![];
    let mut over = false;
    while !over {
        let s = Said::read(&mut r, &mut px);
        let mut h = lock(heard);
        h.count += 1;
        match s {
            Ok(Said::Ready { length, picture }) => (h.ready, h.length, h.picture) = (true, length, picture),
            Ok(Said::Frame { w, h: high, at }) => {
                let old = h.frame.take().map(|f| f.2);
                h.frame = Some((w, high, std::mem::take(&mut px)));
                px = old.unwrap_or_else(|| std::mem::take(&mut h.spare));
                (h.at, h.ended) = (at, false);
            }
            Ok(Said::At(t)) => h.at = t,
            Ok(Said::Ended) => h.ended = true,
            Ok(Said::Unknown) => h.gone = Some(Gone::Unknown),
            Err(_) => {
                h.gone.get_or_insert(Gone::Fallen);
                over = true;
            }
        }
        if !std::mem::replace(&mut h.told, true) {
            drop(h);
            wake();
        }
    }
}
/// Ends a process and waits for it. Without the lock: it may take long to die, and the window asks
/// for it when a film goes.
fn finish(child: &Mutex<Option<Child>>) {
    let c = lock(child).take();
    if let Some(mut c) = c {
        let _ = c.kill();
        let _ = c.wait();
    }
}
/// A process that plays, which ends when this goes.
struct Link {
    heard: Shared,
    orders: Sender<Order>,
    child: Arc<Mutex<Option<Child>>>,
}
impl Link {
    fn start(o: &player::Options, wake: EventSender) -> std::io::Result<Link> {
        let mut c = player::command(o).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (input, output) = (c.stdin.take(), c.stdout.take());
        let (orders, waiting) = channel::<Order>();
        let l = Link { heard: Shared::default(), orders, child: Arc::new(Mutex::new(Some(c))) };
        l.attend(input, output, waiting, wake).inspect_err(|_| finish(&l.child))?;
        Ok(l)
    }
    /// The threads that talk to it. If one cannot start, nobody will wait for the process.
    fn attend(&self, input: Option<std::process::ChildStdin>, output: Option<std::process::ChildStdout>, waiting: std::sync::mpsc::Receiver<Order>, wake: EventSender) -> std::io::Result<()> {
        let (Some(mut input), Some(output)) = (input, output) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        // In a thread: one that does not listen would stop the show. It ends with the orders.
        std::thread::Builder::new().name("film-out".into()).spawn(move || {
            for x in waiting {
                if input.write_all(x.line().as_bytes()).is_err() {
                    break;
                }
            }
        })?;
        let (heard, child) = (self.heard.clone(), self.child.clone());
        std::thread::Builder::new().name("film".into()).spawn(move || {
            listen(output, &heard, &|| wake(Event::Film));
            finish(&child);
        })?;
        Ok(())
    }
    fn say(&self, o: Order) {
        let _ = self.orders.send(o);
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        // The thread that listens to it takes note of its end.
        if let Some(c) = lock(&self.child).as_mut() {
            let _ = c.kill();
        }
    }
}

/// A frame, and a number that no other one has.
pub(super) struct Frame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
    pub number: u64,
}
/// A video that has been started in the show.
struct Film {
    /// Its slide and its shape.
    k: usize,
    shape: u32,
    part: String,
    file: String,
    /// `None`: its slide has gone, and only its last frame is left for the transition.
    link: Option<Link>,
    frame: Option<Frame>,
    /// Slides it still has, with the one in view.
    slides: u32,
    looping: bool,
    rewind: bool,
    hide: bool,
    /// Somebody clicked on it.
    clicked: bool,
    from: u64,
    to: Option<u64>,
    cut: u64,
    /// 0 to 1, as the control shows it.
    volume: f32,
    mute: bool,
    playing: bool,
    ended: bool,
    ready: bool,
    at: u64,
    length: u64,
    /// The size asked for.
    size: (u32, u32),
    count: u64,
    heard: Instant,
    begun: Instant,
}
impl Film {
    /// Only something to look at.
    fn shown(k: usize, shape: u32) -> Film {
        let now = Instant::now();
        Film { k, shape, part: String::new(), file: String::new(), link: None, frame: None, slides: 1, looping: false, rewind: false, hide: false, clicked: false, from: 0, to: None, cut: 0, volume: 0., mute: true, playing: false, ended: false, ready: true, at: 0, length: 0, size: (0, 0), count: 0, heard: now, begun: now }
    }
    fn say(&self, o: Order) {
        if let Some(l) = &self.link {
            l.say(o);
        }
    }
    fn play(&mut self, on: bool) {
        if on && self.ended {
            self.jump(self.from);
        }
        (self.playing, self.heard) = (on, Instant::now());
        self.say(if on { Order::Play } else { Order::Pause });
    }
    fn jump(&mut self, t: u64) {
        (self.at, self.ended) = (t, false);
        self.say(Order::Seek(t));
    }
    fn loud(&mut self, volume: f32, mute: bool) {
        (self.volume, self.mute) = (volume.clamp(0., 1.), mute);
        self.say(Order::Volume(power(self.volume)));
        self.say(Order::Mute(mute));
    }
    fn end(&self) -> u64 {
        player::end_of(self.from, self.to, self.cut, self.length).unwrap_or(self.length)
    }
}
/// What the ear takes for half as loud is much less than half.
pub(super) fn power(v: f32) -> f32 {
    v * v * v
}

/// The control of a film that is being dragged.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Play,
    Seek(f32),
    Mute,
    Volume(f32),
    /// On the bar, but on nothing of it.
    Nothing,
}
/// Where the pointer is: over the show or over the slide of the console, always as a point of the show.
#[derive(Clone, Copy)]
struct Pointer {
    console: bool,
    x: f32,
    y: f32,
    at: Instant,
}
#[derive(Default)]
pub(super) struct Films {
    all: Vec<Film>,
    /// Clips that are played outside: nothing here knows them, or their process died.
    outside: HashSet<String>,
    number: u64,
    pointer: Option<Pointer>,
    /// The film and the control held, and whether it was playing.
    held: Option<((usize, u32), Act, bool)>,
    /// How loud each clip was left.
    loud: HashMap<String, (f32, bool)>,
    /// The current slide in the console, while videos play in it.
    console: Option<((usize, usize, u64, usize, usize), Seen)>,
    /// Pixels of the show on its screen for each of its points.
    pub scale: f32,
    /// When one stopped that was not at its end.
    fallen: Option<Instant>,
    #[cfg(test)]
    pub fake: Option<Fakes>,
}
/// In the tests there are no processes: what they would say is given, and what they are told is seen.
#[cfg(test)]
pub(super) type Fakes = Arc<Mutex<Vec<(Fake, std::sync::mpsc::Receiver<Order>)>>>;
#[cfg(test)]
#[derive(Clone)]
pub(super) struct Fake(Shared, pub player::Options);
#[cfg(test)]
impl Fake {
    pub fn says(&self, b: &[u8]) {
        listen(b, &self.0, &|| {});
        // Unless the test wants it to have died.
        if !b.is_empty() {
            lock(&self.0).gone.take_if(|g| *g == Gone::Fallen);
        }
    }
}
/// What the show has to do about a film that is over for it.
pub(super) enum Outcome {
    /// To be opened by the player of the system: its file, its part and whether it was clicked.
    Outside(String, String, bool),
}

/// Whether the videos of this process are seen by somebody, and whether they have to be quiet.
#[cfg(not(test))]
pub(in crate::ui) fn here() -> Option<bool> {
    player::wanted(sound::audible())
}
impl Films {
    /// Whether videos play here: in a window, or where a capture asks for it. And whether they have to be quiet.
    fn here(&self) -> Option<bool> {
        #[cfg(test)]
        return self.fake.is_some().then_some(true);
        #[cfg(not(test))]
        here()
    }
    /// Whether that clip would play here.
    pub fn plays_here(&self, part: &str) -> bool {
        self.here().is_some() && !self.outside.contains(part)
    }
    fn find(&mut self, k: usize, shape: u32) -> Option<&mut Film> {
        self.all.iter_mut().find(|f| (f.k, f.shape) == (k, shape) && f.link.is_some())
    }
    /// Shapes of slide `k` with a frame to show.
    pub fn on(&self, k: usize) -> Vec<u32> {
        let mut v: Vec<u32> = self.all.iter().filter(|f| f.k == k && f.frame.is_some()).map(|f| f.shape).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    pub fn frame(&self, k: usize, shape: u32) -> Option<&Frame> {
        self.all.iter().rev().find(|f| (f.k, f.shape) == (k, shape) && f.frame.is_some())?.frame.as_ref()
    }
    /// A frame that did not come from a process of the show, or none any more. The one it takes the place of.
    pub fn put(&mut self, k: usize, shape: u32, hide: bool, frame: Option<(usize, usize, Vec<u32>)>) -> Option<Vec<u32>> {
        let i = self.all.iter().position(|f| (f.k, f.shape) == (k, shape));
        let Some((w, h, px)) = frame else { return i.and_then(|i| self.all.swap_remove(i).frame).map(|f| f.px) };
        self.number += 1;
        let frame = Some(Frame { w, h, px, number: self.number });
        let Some(i) = i else {
            self.all.push(Film { frame, hide, ..Film::shown(k, shape) });
            return None;
        };
        std::mem::replace(&mut self.all[i].frame, frame).map(|f| f.px)
    }
    /// The size a film has on the screen, for its next frames.
    pub fn want(&mut self, k: usize, shape: u32, size: (u32, u32)) {
        if let Some(f) = self.find(k, shape).filter(|f| f.size != size) {
            f.size = size;
            f.say(Order::Size(size.0, size.1));
        }
    }
    /// Another slide is in view: what was only for the ones before stops, and leaves its last
    /// frame until the transition ends.
    pub fn next_slide(&mut self, now: Option<usize>) {
        self.held = None;
        self.all.retain_mut(|f| {
            if f.link.is_none() {
                return false;
            }
            if f.slides != presentation::edit::ALL_SLIDES {
                f.slides = f.slides.saturating_sub(1);
            }
            if f.slides == 0 {
                (f.link, f.playing) = (None, false);
                return f.frame.is_some();
            }
            f.say(Order::Show(now == Some(f.k)));
            true
        });
    }
    /// The transition has ended.
    pub fn forget_last(&mut self) {
        self.all.retain(|f| f.link.is_some());
    }
    /// Whether slide `k` waits for a film that began by itself and has an end.
    pub fn waits(&self, k: usize) -> bool {
        self.all.iter().any(|f| f.k == k && f.link.is_some() && !f.clicked && !f.looping && !f.ended && f.slides == 1)
    }
    /// Takes what the processes have said. What there is to do about the films that are over.
    pub fn tick(&mut self) -> Vec<Outcome> {
        let mut out = vec![];
        let now = Instant::now();
        for f in &mut self.all {
            let Some(l) = &f.link else { continue };
            let mut h = lock(&l.heard);
            h.told = false;
            if let Some((w, high, px)) = h.frame.take() {
                self.number += 1;
                let old = f.frame.replace(Frame { w, h: high, px, number: self.number });
                h.spare = old.map(|o| o.px).unwrap_or_default();
            }
            (f.ready, f.length) = (h.ready, h.length);
            if h.count != f.count {
                (f.count, f.heard) = (h.count, now);
            }
            // While the bar is held it says where it is.
            if !self.held.is_some_and(|x| x.0 == (f.k, f.shape) && matches!(x.1, Act::Seek(_))) {
                f.at = h.at;
            }
            if std::mem::take(&mut h.ended) {
                (f.ended, f.playing, f.at) = (true, false, if f.cut > 0 || f.to.is_some() { f.end() } else { h.length.max(h.at) });
                h.at = f.at;
            }
            let lost = if f.ready { f.playing && (now - f.heard > SILENCE || !f.looping && f.length > 0 && f.at > f.length + BEYOND) } else { now - f.begun > OPENING };
            let gone = h.gone.or(lost.then_some(Gone::Fallen));
            drop(h);
            match gone {
                None if f.ended && f.rewind => {}
                None => continue,
                Some(g) => {
                    self.outside.insert(f.part.clone());
                    if g == Gone::Unknown {
                        out.push(Outcome::Outside(f.file.clone(), f.part.clone(), f.clicked));
                    } else {
                        self.fallen = Some(now);
                    }
                }
            }
            (f.link, f.frame) = (None, None);
        }
        self.all.retain(|f| f.link.is_some() || f.frame.is_some());
        out
    }
    /// When to look again with nobody calling: the bar goes away, or a process does not answer.
    pub fn next(&self) -> Option<Instant> {
        let bar = self.pointer.filter(|p| self.held.is_none() && p.at.elapsed() < CURSOR_IDLE && self.all.iter().any(|f| f.link.is_some())).map(|p| p.at + CURSOR_IDLE);
        let lost = self.all.iter().filter(|f| f.link.is_some() && (f.playing || !f.ready)).map(|f| if f.ready { f.heard + SILENCE } else { f.begun + if f.begun.elapsed() < SLOW { SLOW } else { OPENING } } + Duration::from_millis(50));
        lost.chain(bar).chain(self.fallen.filter(|t| t.elapsed() < NOTICE).map(|t| t + NOTICE)).min()
    }
    /// Whether that film is only seen while it plays.
    pub fn unhides(&self, k: usize, shape: u32) -> bool {
        self.all.iter().any(|f| (f.k, f.shape) == (k, shape) && f.hide && f.frame.is_some())
    }
}

/// Where the whole picture goes, from where the part that is seen does: x = m0·u + m2·v + m4…
fn whole(m: [f32; 6], [l, t, r, b]: [f32; 4]) -> [f32; 6] {
    let (w, h) = ((1. - l - r).max(0.01), (1. - t - b).max(0.01));
    let (a, c) = ([m[0] / w, m[1] / w], [m[2] / h, m[3] / h]);
    [a[0], a[1], c[0], c[1], m[4] - a[0] * l - c[0] * t, m[5] - a[1] * l - c[1] * t]
}
/// The orders of the shape of a clip with one colour, black or white, for its picture, and where the whole picture goes.
fn with_flat(cmds: &[Command], bbox: [f32; 4], white: bool) -> (Vec<Command>, [f32; 6]) {
    let mut o = cmds.to_vec();
    let [x, y, w, h] = bbox;
    // The picture is the last one as big as the shape: a shadow may be a picture too.
    let size = |c: &Command| match c {
        Command::Image { w, h, .. } => Some((*w, *h)),
        Command::Figure(g) => match &g.fill {
            Some(Paint::Image { m, .. }) => Some((m[0].hypot(m[1]), m[2].hypot(m[3]))),
            _ => None,
        },
        _ => None,
    };
    let near = |s: (f32, f32)| (s.0 - w).abs() <= w * 0.02 && (s.1 - h).abs() <= h * 0.02;
    let at = o.iter().rposition(|c| size(c).is_some_and(near)).or_else(|| o.iter().rposition(|c| size(c).is_some()));
    let color = if white { 0xFFFFFF } else { 0 };
    // One upright in its box is drawn as a picture alone, with its line after it.
    if let Some((i, Command::Figure(g))) = at.map(|i| (i, o[i].clone())) {
        if let (true, Some(Paint::Image { clip, m, alpha, .. })) = (g.is_upright_picture(), &g.fill) {
            if *alpha >= 1. {
                let ([w, _, _, h, x, y], m) = (*m, whole(*m, *clip));
                o[i] = Command::Rect { x, y, w, h, color };
                if g.stroke.is_some() {
                    o.insert(i + 1, Command::Figure(render::Figure { fill: None, ..*g }.into()));
                }
                return (o, m);
            }
        }
    }
    let m = match at.map(|i| &mut o[i]) {
        Some(c @ Command::Image { .. }) => {
            let Command::Image { x, y, w, h, clip, .. } = *c else { return (o, [w, 0., 0., h, x, y]) };
            // It goes to the same pixels, and is much faster than a picture.
            *c = Command::Rect { x, y, w, h, color };
            whole([w, 0., 0., h, x, y], clip)
        }
        Some(Command::Figure(g)) => match &mut g.fill {
            Some(Paint::Image { clip, m, alpha, .. }) => {
                let (m, alpha) = (whole(*m, *clip), *alpha);
                g.fill = Some(Paint::Solid(color, alpha));
                m
            }
            _ => [w, 0., 0., h, x, y],
        },
        // The poster cannot be drawn: the frame takes its place.
        _ => {
            o.push(Command::Rect { x, y, w, h, color });
            [w, 0., 0., h, x, y]
        }
    };
    (o, m)
}
/// A clip drawn once with the hole its frames go in, and their size on the screen. `s`, `dx` and `dy`
/// take the page to the screen, and `draw` makes a sprite of orders there.
pub(super) fn hole(cmds: &[Command], bbox: [f32; 4], (s, dx, dy): (f32, f32, f32), draw: &mut dyn FnMut(&[Command]) -> Option<Sprite>) -> Option<(Hole, (u32, u32))> {
    let ((dark, m), (light, _)) = (with_flat(cmds, bbox, false), with_flat(cmds, bbox, true));
    let mut m = [m[0] * s, m[1] * s, m[2] * s, m[3] * s, m[4] * s + dx, m[5] * s + dy];
    if m[1] == 0. && m[2] == 0. {
        // Pictures that are upright begin and end in whole pixels.
        let ends = [m[4].round(), m[5].round(), (m[4] + m[0]).round(), (m[5] + m[3]).round()];
        m = [ends[2] - ends[0], 0., 0., ends[3] - ends[1], ends[0], ends[1]];
    }
    let size = |a: f32, b: f32| a.hypot(b).round().clamp(2., 1e5) as u32;
    let wish = (size(m[0], m[1]), size(m[2], m[3]));
    Some((Hole::new(draw(&dark)?, &draw(&light)?, m)?, wish))
}


/// The controls over a film. `u` is the size of a point of them.
struct Bar {
    area: Rect,
    play: Rect,
    track: Option<Rect>,
    time: Option<Rect>,
    sound: Option<Rect>,
    volume: Option<Rect>,
}
impl Bar {
    /// At the bottom of the part of a film that is seen.
    fn over([x, y, w, h]: Rect, u: f32) -> Bar {
        let high = 40. * u;
        let wide = (w - 16. * u).clamp(44. * u, 720. * u);
        let area = [x + (w - wide) / 2., (y + h - high - 8. * u).max(y), wide, high];
        let [bx, by, ..] = area;
        let (n, end) = (wide / u, bx + wide);
        let mut left = bx + 40. * u;
        let mut right = end - 8. * u;
        let mut take = |least: f32, w: f32| (n >= least).then(|| {
            right -= w * u;
            [right, by, w * u, high]
        });
        let volume = take(420., 78.);
        let sound = take(170., 34.);
        let time = take(300., 104.);
        left += 4. * u;
        let track = (right - left > 50. * u).then_some([left, by, right - left - 8. * u, high]);
        Bar { area, play: [bx, by, 40. * u, high], track, time, sound, volume }
    }
    fn at(&self, x: f32, y: f32) -> Option<Act> {
        let on = |r: &Option<Rect>| r.filter(|r| inside(*r, x, y)).map(|r| ((x - r[0]) / r[2]).clamp(0., 1.));
        if !inside(self.area, x, y) {
            return None;
        }
        if inside(self.play, x, y) {
            return Some(Act::Play);
        }
        Some(on(&self.track).map(Act::Seek).or(on(&self.sound).map(|_| Act::Mute)).or(on(&self.volume).map(|v| Act::Volume(self.level(v)))).unwrap_or(Act::Nothing))
    }
    /// The volume slider has a margin at both sides, or its ends would be hard to reach.
    fn level(&self, v: f32) -> f32 {
        ((v - 0.1) / 0.8).clamp(0., 1.)
    }
}
fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
fn line(o: &mut Vec<Command>, r: Rect, k: f32, u: f32) {
    let y = r[1] + r[3] / 2.;
    o.push(Command::Overlay { x: r[0], y: y - 2. * u, w: r[2], h: 4. * u, color: 0xFFFFFF, alpha: 0.35 });
    o.push(Command::Rect { x: r[0], y: y - 2. * u, w: r[2] * k, h: 4. * u, color: 0xFFFFFF });
    let c = (r[0] + r[2] * k, y);
    let points = (0..16).map(|i| (i as f32 * std::f32::consts::TAU / 16.).sin_cos()).map(|(a, b)| (c.0 + 6. * u * a, c.1 + 6. * u * b)).collect();
    o.push(Command::Polygon { points, color: 0xFFFFFF });
}
fn play_icon(o: &mut Vec<Command>, r: Rect, playing: bool, u: f32) {
    let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    if playing {
        o.extend([-6., 2.].map(|d| Command::Rect { x: x + d * u, y: y - 7. * u, w: 4. * u, h: 14. * u, color: 0xFFFFFF }));
    } else {
        o.push(Command::Polygon { points: vec![(x - 5. * u, y - 8. * u), (x + 8. * u, y), (x - 5. * u, y + 8. * u)], color: 0xFFFFFF });
    }
}
fn sound_icon(o: &mut Vec<Command>, r: Rect, on: bool, u: f32) {
    let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let at = |v: &[(f32, f32)]| v.iter().map(|p| (x + p.0 * u, y + p.1 * u)).collect::<Vec<_>>();
    o.push(Command::Polygon { points: at(&[(-9., -3.), (-5., -3.), (0., -8.), (0., 8.), (-5., 3.), (-9., 3.)]), color: 0xFFFFFF });
    let mut stroke = |v: &[(f32, f32)]| {
        for w in at(v).windows(2) {
            o.push(Command::Line { x0: w[0].0, y0: w[0].1, x1: w[1].0, y1: w[1].1, thickness: 1.6 * u, color: 0xFFFFFF, dash: render::Dash::Solid });
        }
    };
    if on {
        stroke(&[(3., -4.), (5., 0.), (3., 4.)]);
        stroke(&[(6., -7.), (9., 0.), (6., 7.)]);
    } else {
        stroke(&[(3., -4.), (10., 4.)]);
        stroke(&[(3., 4.), (10., -4.)]);
    }
}

impl App {
    /// Starts a clip of slide `k` inside it, or goes on with it. False if it has to be played outside.
    pub(super) fn film_order(&mut self, k: usize, c: &MediaClip, how: &MediaPlay, call: Call, clicked: bool) -> Result<bool, String> {
        let Some(p) = self.show.as_mut() else { return Ok(true) };
        if let Some(f) = p.films.find(k, c.shape) {
            match call {
                Call::Stop => self.film_over(k, c.shape),
                Call::Toggle => {
                    let on = !f.playing;
                    f.play(on);
                }
                Call::Play => {
                    f.jump(f.from);
                    f.play(true);
                }
            }
            return Ok(true);
        }
        if call == Call::Stop {
            return Ok(true);
        }
        let Some(silent) = p.films.here().filter(|_| !p.films.outside.contains(&c.part)) else { return Ok(false) };
        if p.films.all.iter().filter(|f| f.link.is_some()).count() >= MAX_FILMS {
            if !clicked {
                p.media.excess = true;
                return Ok(true);
            }
            if let Some(i) = p.films.all.iter().position(|f| f.link.is_some()) {
                p.films.all.remove(i);
            }
        }
        let points = if p.size.0 > 0. { p.size } else { (1280., 720.) };
        let scale = if p.films.scale > 0. { p.films.scale } else { 1. };
        let e = self.show_view().and_then(|v| v.editor.as_mut()).ok_or("no se puede leer el vídeo o sonido")?;
        let b = e.media_bytes(&c.part).ok_or("no se puede leer el vídeo o sonido")?;
        let s = e.media_sound(k, c.shape);
        let (sw, sh) = self.show_view().map_or((1., 1.), |v| v.size_of(k));
        let z = (points.0 / sw.max(1.)).min(points.1 / sh.max(1.)) * scale;
        let px = |v: f32| (v * z).round().clamp(2., 1e5) as u32;
        let wake = self.sender.clone();
        let Some(p) = self.show.as_mut() else { return Ok(true) };
        let file = p.clips.write(&c.part, &b)?;
        let (volume, mute) = p.films.loud.get(&c.part).copied().unwrap_or((s.volume, s.mute));
        let o = player::Options { file: (&file).into(), size: (px(c.bbox[2]), px(c.bbox[3])), from: s.from.into(), to: s.to.map(u64::from), cut: s.cut.into(), fade: (s.fade.0.into(), s.fade.1.into()), volume: power(volume), mute, looping: how.looping, silent, still: false };
        #[cfg(not(test))]
        let link = Link::start(&o, wake);
        #[cfg(test)]
        let link: std::io::Result<Link> = {
            let _ = (wake, Link::start as fn(_, _) -> _);
            let (orders, r) = channel();
            let heard = Shared::default();
            lock(p.films.fake.as_ref().ok_or("no films here")?).push((Fake(heard.clone(), o.clone()), r));
            Ok(Link { heard, orders, child: Default::default() })
        };
        let Ok(link) = link else {
            p.films.outside.insert(c.part.clone());
            return Ok(false);
        };
        p.films.all.push(Film {
            k,
            shape: c.shape,
            part: c.part.clone(),
            file,
            link: Some(link),
            frame: None,
            slides: how.slides.max(1),
            looping: how.looping,
            rewind: s.rewind,
            hide: how.hide,
            clicked,
            from: o.from,
            to: o.to,
            cut: o.cut,
            volume,
            mute,
            playing: true,
            ended: false,
            ready: false,
            at: o.from,
            length: 0,
            size: o.size,
            count: 0,
            heard: Instant::now(),
            begun: Instant::now(),
        });
        Ok(true)
    }
    /// Stops a film: its poster is seen again.
    fn film_over(&mut self, k: usize, shape: u32) {
        if let Some(p) = self.show.as_mut() {
            p.films.all.retain(|f| (f.k, f.shape) != (k, shape));
        }
    }
    /// Takes the news of the films, before anything is painted.
    pub(super) fn film_tick(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        if p.films.all.is_empty() {
            return;
        }
        if !matches!(p.step, Some(Step { run: Run::Transition { .. }, .. })) {
            p.films.forget_last();
        }
        for x in p.films.tick() {
            let Outcome::Outside(file, part, clicked) = x;
            if clicked {
                p.media.open.push(file);
            } else if !(p.extra.looping && p.media.opened.contains(&part)) {
                p.media.opened.insert(part);
                p.media.open_by_itself(file);
            }
        }
        // One that is only seen while it plays comes and goes.
        let films = &p.films;
        let stale = p.anim.as_ref().is_some_and(|a| a.hideable.iter().any(|id| a.hidden.contains(id) == films.unhides(a.k, *id)));
        if stale {
            (p.anim, p.frame) = (None, None);
        }
    }
    /// The film of slide `k` in view that is under a point of the show, and its box there.
    fn film_at(&mut self, x: f32, y: f32) -> Option<((usize, u32), Rect)> {
        let p = self.show.as_ref()?;
        if p.films.all.is_empty() || p.screen.is_some() || p.asks() || p.extra.ink.tool.is_some() {
            return None;
        }
        let (k, (tw, th)) = (*p.order.get(p.i)?, p.size);
        let (c, cx, cy, w, h) = self.clips_shown().into_iter().rfind(|c| media::on_clip(c, x, y))?;
        self.show.as_mut()?.films.find(k, c.shape)?;
        // The bar goes where the film is seen, however it is turned.
        let (sin, cos) = c.turn.to_radians().sin_cos();
        let (w, h) = ((w * cos).abs() + (h * sin).abs(), (w * sin).abs() + (h * cos).abs());
        let (x0, y0, x1, y1) = ((cx - w / 2.).max(0.), (cy - h / 2.).max(0.), (cx + w / 2.).min(tw), (cy + h / 2.).min(th));
        (x1 > x0 && y1 > y0).then_some(((k, c.shape), [x0, y0, x1 - x0, y1 - y0]))
    }
    /// How big the controls are: in the console they are seen through a smaller slide.
    fn film_unit(&self, console: bool) -> f32 {
        let Some(p) = self.show.as_ref().filter(|_| console) else { return 1. };
        // The slide there is as wide as this part of the show.
        let k = (p.size.0 / p.console.slide[2].max(1.)).min(p.size.1 / p.console.slide[3].max(1.));
        k.clamp(1., 8.)
    }
    /// The film with its bar in view, there or in the show.
    fn film_bar(&mut self, console: bool) -> Option<((usize, u32), Bar, f32)> {
        let p = self.show.as_ref()?;
        let at = p.films.pointer.filter(|q| q.console == console && (p.films.held.is_some() || q.at.elapsed() < CURSOR_IDLE))?;
        let u = self.film_unit(console);
        if let Some((id, ..)) = p.films.held {
            // Held, it stays wherever the pointer goes.
            let c = self.clips_shown().into_iter().find(|c| c.0.shape == id.1)?;
            let (_, r) = self.film_at(c.1, c.2)?;
            return Some((id, Bar::over(r, u), u));
        }
        let (id, r) = self.film_at(at.x, at.y)?;
        Some((id, Bar::over(r, u), u))
    }
    /// The pointer moves over the show, or over its slide in the console. Whether to paint, and
    /// whether it is on a control.
    pub(super) fn film_move(&mut self, at: Option<(f32, f32)>, console: bool) -> (bool, bool) {
        let Some(p) = self.show.as_mut().filter(|p| !p.films.all.is_empty()) else { return (false, false) };
        let was = p.films.pointer;
        // Out of the slide, what is held stays as it was.
        let Some((x, y)) = at else {
            if p.films.held.is_none() {
                p.films.pointer = None;
            }
            return (was.is_some(), false);
        };
        p.films.pointer = Some(Pointer { console, x, y, at: Instant::now() });
        if p.films.held.is_some() {
            self.film_drag(x);
            return (true, true);
        }
        let before = was.is_some_and(|q| q.at.elapsed() < CURSOR_IDLE && self.film_at(q.x, q.y).is_some());
        let bar = self.film_bar(console);
        (before || bar.is_some(), bar.is_some_and(|b| b.1.at(x, y).is_some()))
    }
    /// The pointer is on a control of the show.
    pub(super) fn film_hand(&mut self) -> bool {
        let Some(q) = self.show.as_ref().and_then(|p| p.films.pointer).filter(|q| !q.console) else { return false };
        self.film_bar(false).is_some_and(|b| b.1.at(q.x, q.y).is_some())
    }
    fn film_drag(&mut self, x: f32) {
        let Some(q) = self.show.as_ref().and_then(|p| p.films.pointer) else { return };
        let Some((id, bar, _)) = self.film_bar(q.console) else { return };
        let along = |r: Option<Rect>| r.map(|r| ((x - r[0]) / r[2]).clamp(0., 1.));
        let Some(p) = self.show.as_mut() else { return };
        let Some((_, act, _)) = &mut p.films.held else { return };
        let new = match act {
            Act::Seek(_) => along(bar.track).map(Act::Seek),
            Act::Volume(_) => along(bar.volume).map(|v| Act::Volume(bar.level(v))),
            _ => None,
        };
        if let Some(n) = new.filter(|n| n != act) {
            *act = n;
            p.films.act(id, n);
        }
    }
    /// A click of the show on the controls of a film. Whether it was there.
    pub(super) fn film_press(&mut self, x: f32, y: f32) -> bool {
        // Where it was last seen moving, or in the show: a click may come without moving first.
        let console = self.show.as_ref().and_then(|p| p.films.pointer).is_some_and(|p| p.console);
        if let Some(p) = self.show.as_mut() {
            p.films.pointer = Some(Pointer { console, x, y, at: Instant::now() });
        }
        let Some((id, bar, _)) = self.film_bar(console) else { return false };
        let Some(act) = bar.at(x, y) else { return false };
        let Some(p) = self.show.as_mut() else { return false };
        let playing = p.films.find(id.0, id.1).is_some_and(|f| f.playing);
        if matches!(act, Act::Seek(_) | Act::Volume(_)) {
            p.films.held = Some((id, act, playing));
            if playing && matches!(act, Act::Seek(_)) {
                p.films.find(id.0, id.1).into_iter().for_each(|f| f.play(false));
            }
        }
        p.films.act(id, act);
        true
    }
    /// The button is released: what was held goes on from there. Whether something was.
    pub(in crate::ui) fn film_release(&mut self) -> bool {
        let Some(p) = self.show.as_mut() else { return false };
        let Some((id, act, playing)) = p.films.held.take() else { return false };
        if let (Act::Seek(_), true, Some(f)) = (act, playing, p.films.find(id.0, id.1)) {
            f.play(true);
        }
        true
    }
    /// Alt+P, Alt+U, Alt+Up and Alt+Down, as in PowerPoint, on the last film started in the slide in view.
    pub(super) fn film_key(&mut self, k: Key) -> bool {
        let Some(p) = self.show.as_mut() else { return false };
        let Some(i) = p.order.get(p.i).copied() else { return false };
        let Some(f) = p.films.all.iter_mut().rev().find(|f| f.k == i && f.link.is_some()) else { return false };
        match k {
            Key::Char('p') => f.play(!f.playing),
            Key::Char('u') => f.loud(f.volume, !f.mute),
            Key::Up => f.loud(f.volume + 0.1, false),
            Key::Down => f.loud(f.volume - 0.1, f.mute),
            _ => return false,
        }
        true
    }
    /// What is happening to a film that is not seen: it takes long to open, or it has stopped.
    pub(super) fn film_notice(&mut self, o: &mut Vec<Command>) {
        let Some(p) = self.show.as_ref().filter(|p| p.screen.is_none()) else { return };
        let k = p.order.get(p.i).copied();
        let opening = p.films.all.iter().any(|f| Some(f.k) == k && f.link.is_some() && !f.ready && f.begun.elapsed() >= SLOW);
        let s = if p.films.fallen.is_some_and(|t| t.elapsed() < NOTICE) {
            crate::lang::tr("El vídeo no se puede ver aquí: pulsa sobre él para abrirlo en el reproductor del sistema")
        } else if opening {
            crate::lang::tr("Abriendo el vídeo…")
        } else {
            return;
        };
        let (tw, th) = p.size;
        let w = (self.width(s, 16., false) + 32.).min(tw);
        o.push(Command::Overlay { x: (tw - w) / 2., y: th - 60., w, h: 40., color: 0, alpha: 0.7 });
        self.label(o, s, tw / 2., th - 40., 16., 0xFFFFFF, true);
    }
    /// The controls of the film under the pointer, in points of the show.
    pub(super) fn film_overlay(&mut self, o: &mut Vec<Command>, console: bool) {
        let Some(((k, shape), bar, u)) = self.film_bar(console) else { return };
        let Some(f) = self.show.as_mut().and_then(|p| p.films.find(k, shape)) else { return };
        let (mut playing, mute, volume, end) = (f.playing, f.mute, f.volume, f.end());
        let (from, at) = (f.from, f.at.min(end.max(f.at.min(f.from))));
        // While its bar is dragged it waits, but it is going to go on.
        playing |= self.show.as_ref().and_then(|p| p.films.held).is_some_and(|h| h.2);
        let [x, y, w, h] = bar.area;
        o.push(Command::Overlay { x, y, w, h, color: 0, alpha: 0.7 });
        play_icon(o, bar.play, playing, u);
        if let Some(r) = bar.track.filter(|_| end > from) {
            line(o, r, (at.saturating_sub(from) as f32 / (end - from) as f32).clamp(0., 1.), u);
        }
        if let Some(r) = bar.time {
            let s = if end > from { format!("{} / {}", clock(at.saturating_sub(from)), clock(end - from)) } else { clock(at) };
            self.label(o, &s, r[0] + r[2] / 2., r[1] + r[3] / 2., 14. * u, 0xFFFFFF, true);
        }
        if let Some(r) = bar.sound {
            sound_icon(o, r, !mute && volume > 0., u);
        }
        if let Some(r) = bar.volume {
            line(o, [r[0] + r[2] * 0.1, r[1], r[2] * 0.8, r[3]], if mute { 0. } else { volume }, u);
        }
    }
    /// The slide of the console with its videos, left as its image. Whether it has any.
    pub(in crate::ui) fn console_film(&mut self, k: usize, key: (usize, usize, u64, usize, usize)) -> bool {
        let on = self.films_on(k);
        if on.is_empty() {
            if let Some(p) = self.show.as_mut().filter(|p| p.films.console.is_some()) {
                (p.films.console, p.console.current) = (None, None);
            }
            return false;
        }
        if self.show.as_ref().and_then(|p| p.films.console.as_ref()).is_none_or(|f| f.0 != key || f.1.films() != on) {
            let Some(s) = self.slide_seen(k, key.1, key.3, key.4) else { return false };
            if let Some(p) = self.show.as_mut() {
                p.films.console = Some((key, s));
            }
        }
        let Some(p) = self.show.as_mut() else { return false };
        let Some((_, Seen::Films(mut s))) = p.films.console.take() else { return false };
        s.feed(k, &p.films);
        let mut m = p.console.current.take().map(|c| c.1).filter(|m| (m.w, m.h) == (key.3, key.4)).unwrap_or_else(|| Map { w: key.3, h: key.4, px: vec![0; key.3 * key.4] });
        s.draw(&mut Canvas::new(&mut m.px, m.w, m.h), 0.);
        p.console.current = Some((key, m));
        p.films.console = Some((key, Seen::Films(s)));
        true
    }
    /// The controls of a film over the slide of the console, that is in `slide`.
    pub(in crate::ui) fn console_film_bar(&mut self, l: &mut Canvas, slide: Rect, (sw, sh): (f32, f32), e: f32) {
        let mut o = vec![];
        self.film_overlay(&mut o, true);
        let Some((w, h)) = self.show.as_ref().map(|p| p.size).filter(|_| !o.is_empty()) else { return };
        // From the points of the show, where the slide may have black at its sides.
        let s = (w / sw.max(1.)).min(h / sh.max(1.));
        let z = slide[2] / (sw * s).max(1.);
        self.painter.paint(l, &o, e * z, (slide[0] - (w - sw * s) / 2. * z) * e, (slide[1] - (h - sh * s) / 2. * z) * e);
    }
    /// Whether that clip has been started here: it needs no mark over it.
    pub(super) fn has_film(&mut self, shape: u32) -> bool {
        let Some(p) = self.show.as_mut() else { return false };
        let Some(k) = p.order.get(p.i).copied() else { return false };
        p.films.find(k, shape).is_some()
    }
}
impl Films {
    fn act(&mut self, (k, shape): (usize, u32), a: Act) {
        let Some(f) = self.find(k, shape) else { return };
        match a {
            Act::Play => f.play(!f.playing),
            Act::Seek(v) => {
                let (from, end) = (f.from, f.end());
                if end > from {
                    // The very last moment is its end, with nothing to see.
                    f.jump((from + ((end - from) as f64 * v as f64) as u64).min(end.saturating_sub(50)).max(from));
                }
            }
            Act::Mute => f.loud(if f.mute && f.volume <= 0. { 0.5 } else { f.volume }, !f.mute),
            Act::Volume(v) => f.loud(v, false),
            Act::Nothing => {}
        }
        let left = (f.part.clone(), (f.volume, f.mute));
        self.loud.extend([left]);
    }
}

#[cfg(test)]
#[path = "show_film_tests.rs"]
mod tests;

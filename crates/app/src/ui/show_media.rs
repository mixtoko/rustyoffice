//! Videos and sounds in the show: the ones that start by themselves or among the effects of a
//! slide, and the ones clicked. A sound is played without a window (`sound::Player`), so that it
//! can stop with its slide, go on over the next ones or start again; a video plays inside its
//! slide (`film`) or, where that cannot be, is opened by the system's player.
use ooxml::light_sort::LightSort;
use super::*;
use crate::ui::impress::media_view;
use presentation::animation::{Call, Effect};
use presentation::edit::{MediaClip, MediaStart};

/// Files that a slide, and a whole show, may open outside with nobody clicking on the clip. The
/// presentation may be of anybody, and each one is a window over the show.
const MAX_HERE: usize = 4;
const MAX_SHOW: usize = 16;
/// Orders of a slide that may be waiting for their time.
const MAX_DUE: usize = 32;
/// Clips started with nobody clicking on them: so many at once, and so many a second from then on.
const BURST: f32 = 16.;
const PER_SECOND: f32 = 4.;
const TOO_MANY: &str = "La presentación pone en marcha demasiados vídeos o sonidos por su cuenta: pulsa sobre los que falten";

/// An order to a clip whose time has not come yet.
struct Order {
    at: Instant,
    /// Position in the show of its slide.
    i: usize,
    shape: u32,
    call: Call,
}
#[derive(Default)]
pub(super) struct Media {
    /// Starts used up, and when that was counted.
    used: Option<(f32, Instant)>,
    /// Something was left out, and it has been told.
    pub excess: bool,
    told: bool,
    due: Vec<Order>,
    /// Position in the show of the slide in view, as last seen.
    seen: Option<usize>,
    /// Files opened with nobody clicking on this slide, and in the whole show.
    here: usize,
    total: usize,
    /// Videos already opened by themselves.
    pub opened: HashSet<String>,
    /// Files the window has to open with the system's player.
    pub open: Vec<String>,
}
impl Media {
    /// The media orders of a click, each at its time.
    pub fn ask(&mut self, i: usize, orders: &[Animation]) {
        let now = Instant::now();
        for a in orders {
            let Effect::Media(call) = a.effect else { continue };
            let o = Order { at: now + Duration::from_millis(a.ini_ms.into()), i, shape: a.id, call };
            if self.due.iter().any(|d| (d.at, d.i, d.shape, d.call) == (o.at, i, o.shape, call)) {
                continue;
            }
            if self.due.len() >= MAX_DUE {
                self.excess = true;
                return;
            }
            self.due.push(o);
        }
    }
    /// Whether one more clip may start by itself now.
    fn may_start(&mut self) -> bool {
        let now = Instant::now();
        let used = self.used.map_or(0., |(n, t)| (n - (now - t).as_secs_f32() * PER_SECOND).max(0.));
        let may = used + 1. <= BURST;
        self.used = Some((used + may as u8 as f32, now));
        self.excess |= !may;
        may
    }
    /// Whether one more file may be opened outside by itself.
    fn may_open(&mut self) -> bool {
        let may = self.here < MAX_HERE && self.total < MAX_SHOW;
        self.excess |= !may;
        may
    }
    pub fn open_by_itself(&mut self, f: String) {
        if self.may_open() {
            self.here += 1;
            self.total += 1;
            self.open.push(f);
        }
    }
    /// Another slide, or the same one again: what was still to start of it does not.
    pub fn leave(&mut self) {
        self.due.clear();
        self.seen = self.seen.map(|_| usize::MAX);
    }
    pub fn next(&self) -> Option<Instant> {
        self.due.iter().map(|o| o.at).min()
    }
}

/// Clips of slide `k` that the show leaves out. One that nothing would start stays, to be clicked.
pub(super) fn hidden(v: &mut SlidesView, k: usize, triggers: &[(u32, Steps)]) -> HashSet<u32> {
    let clips: Vec<u32> = v.clips(k).iter().map(|c| c.shape).collect();
    let Some(e) = v.editor.as_mut().filter(|_| !clips.is_empty()) else { return HashSet::new() };
    let started = |id: u32| triggers.iter().any(|(t, v)| *t != id && v.iter().flatten().any(|a| a.id == id && matches!(a.effect, Effect::Media(_))));
    clips.into_iter().filter(|c| {
        let p = e.media_play(k, *c);
        p.hide && (p.start != MediaStart::OnIt || started(*c))
    }).collect()
}

/// Whether a point of the show is on a clip, given with its centre and its size, as it is turned.
pub(super) fn on_clip((c, cx, cy, w, h): &(MediaClip, f32, f32, f32, f32), x: f32, y: f32) -> bool {
    let (sin, cos) = c.turn.to_radians().sin_cos();
    let (x, y) = (x - cx, y - cy);
    (x * cos + y * sin).abs() <= w / 2. && (y * cos - x * sin).abs() <= h / 2.
}

impl App {
    /// Clips of the slide shown and their place on screen (centre and size).
    pub(super) fn clips_shown(&mut self) -> Vec<(MediaClip, f32, f32, f32, f32)> {
        let Some(p) = self.show.as_ref() else { return vec![] };
        let (Some(k), (tw, th)) = (p.order.get(p.i).copied(), p.size) else { return vec![] };
        let Some(v) = self.show_view() else { return vec![] };
        let (sw, sh) = v.size_of(k);
        let s = (tw / sw.max(1.)).min(th / sh.max(1.));
        let (ox, oy) = ((tw - sw * s) / 2., (th - sh * s) / 2.);
        let clips = v.clips(k).to_vec();
        if clips.is_empty() {
            return vec![];
        }
        // Not the ones that have not come in, or that are not to be seen.
        self.show_steps(k);
        let p = self.show.as_ref();
        let anim = p.and_then(|p| p.anim.as_ref()).filter(|a| a.k == k);
        let click = p.map_or(0, |p| p.click);
        clips.iter().filter(|c| anim.is_none_or(|a| !a.hidden.contains(&c.shape) && animation::visible(&a.steps, c.shape, click))).map(|c| (c.clone(), ox + (c.bbox[0] + c.bbox[2] / 2.) * s, oy + (c.bbox[1] + c.bbox[3] / 2.) * s, c.bbox[2] * s, c.bbox[3] * s)).collect()
    }
    /// The play marks over the clips in the show.
    pub(super) fn media_overlay(&mut self, o: &mut Vec<Command>) {
        if self.show.as_ref().is_some_and(|p| p.screen.is_some()) {
            return;
        }
        for (c, x, y, w, h) in self.clips_shown() {
            // One that plays inside has its own controls.
            if self.has_film(c.shape) {
                continue;
            }
            media_view::play_mark(o, x, y, media_view::mark_radius(w, h), c.video);
        }
    }
    /// A click on a clip in the show plays it, or stops it, instead of going on.
    pub(super) fn media_click(&mut self, x: f32, y: f32) -> Option<Option<WindowCommand>> {
        if self.show.as_ref()?.screen.is_some() {
            return None;
        }
        // The one on top is the last one.
        let (c, ..) = self.clips_shown().into_iter().rfind(|c| on_clip(c, x, y))?;
        let k = *self.show.as_ref()?.order.get(self.show.as_ref()?.i)?;
        let f = self.clip_order(k, &c, Call::Toggle, true);
        let handed = f.and_then(|f| f.zip(self.show.as_ref()).map(|(f, p)| p.clips.hand_over(&f)).transpose());
        Some(match handed {
            Ok(f) => f.map(WindowCommand::OpenExternal),
            Err(e) => {
                self.notify(e);
                None
            }
        })
    }
    /// Does what is asked of a clip of slide `k`. A video gives the file to open.
    fn clip_order(&mut self, k: usize, c: &MediaClip, call: Call, clicked: bool) -> Result<Option<String>, String> {
        if c.video {
            let how = self.show_view().and_then(|v| v.editor.as_mut()).ok_or("no se puede leer el vídeo o sonido")?.media_play(k, c.shape);
            if self.film_order(k, c, &how, call, clicked)? {
                return Ok(None);
            }
        }
        let plays = self.show.as_mut().is_some_and(|p| p.sound.plays(&c.part));
        if call == Call::Stop || plays && call == Call::Toggle {
            if let Some(p) = self.show.as_mut() {
                p.sound.hush(&c.part);
            }
            return Ok(None);
        }
        let e = self.show_view().and_then(|v| v.editor.as_mut()).ok_or("no se puede leer el vídeo o sonido")?;
        let how = e.media_play(k, c.shape);
        let b = e.media_bytes(&c.part).ok_or("no se puede leer el vídeo o sonido")?;
        match self.show.as_mut() {
            Some(p) if c.video => p.clips.write(&c.part, &b).map(Some),
            Some(p) => p.sound.clip(&mut p.clips, &c.part, &b, how.looping, how.slides, clicked).map(|_| None),
            None => Ok(None),
        }
    }
    /// Stops what was only for the slides before, and starts the clips whose time has come.
    pub(super) fn media_tick(&mut self) {
        self.start_due();
        self.film_tick();
        let Some(p) = self.show.as_mut() else { return };
        // Sounds that only the desktop's program knows.
        for (f, clicked) in p.sound.refused() {
            if clicked { p.media.open.push(f) } else { p.media.open_by_itself(f) }
        }
        if p.media.excess && !std::mem::replace(&mut p.media.told, true) {
            self.notify(TOO_MANY);
        }
    }
    fn start_due(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let i = p.i;
        if p.media.seen != Some(i) {
            if p.media.seen.replace(i).is_some() {
                p.sound.next_slide();
                let k = p.order.get(i).copied();
                p.films.next_slide(k);
            }
            p.media.here = 0;
        }
        // Those of a slide that is no longer there are forgotten.
        p.media.due.retain(|o| o.i == i);
        if p.media.due.is_empty() {
            return;
        }
        let now = Instant::now();
        let (mut due, later): (Vec<Order>, Vec<Order>) = std::mem::take(&mut p.media.due).into_iter().partition(|o| o.at <= now);
        p.media.due = later;
        // A look at the effects from the editor is no show.
        let (Some(k), false) = (p.order.get(i).copied(), p.extra.preview) else { return };
        due.light_sort_by_key(|o| o.at);
        let mut done: Vec<(Instant, String, Call)> = vec![];
        for o in due {
            let Some(c) = self.show_view().and_then(|v| v.clips(k).iter().find(|c| c.shape == o.shape).cloned()) else { continue };
            // The same clip twice at the same moment is once.
            let this = (o.at, c.part.clone(), o.call);
            if done.contains(&this) {
                continue;
            }
            done.push(this);
            if o.call != Call::Stop {
                let Some(p) = self.show.as_mut() else { return };
                // A show that starts again does not open one more player each time.
                let outside = c.video && !p.films.plays_here(&c.part);
                let again = outside && p.extra.looping && p.media.opened.contains(&c.part);
                if again || outside && !p.media.may_open() || !p.media.may_start() {
                    continue;
                }
                if outside {
                    p.media.opened.insert(c.part.clone());
                }
            }
            match self.clip_order(k, &c, o.call, false) {
                Ok(f) => {
                    if let (Some(p), Some(f)) = (self.show.as_mut(), f) {
                        p.media.open_by_itself(f);
                    }
                }
                Err(e) => self.notify(e),
            }
        }
    }
}

#[cfg(test)]
#[path = "show_media_tests.rs"]
mod tests;

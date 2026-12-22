//! Videos and sounds in the show: the ones that start by themselves or among the effects of a
//! slide, and the ones clicked. A sound is played without a window (`sound::Player`), so that it
//! can stop with its slide, go on over the next ones or start again; a video is opened by the
//! system's player.
use super::*;
use crate::ui::impress::{media_file, media_view};
use presentation::animation::{Call, Effect};
use presentation::edit::{MediaClip, MediaStart};

/// Videos a slide may open by itself.
const MAX_OPENED: usize = 4;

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
    due: Vec<Order>,
    /// Position in the show of the slide in view, as last seen.
    seen: Option<usize>,
    /// Videos opened by themselves on this slide, and those of the whole show.
    here: usize,
    opened: HashSet<String>,
    /// Files the window has to open with the system's player.
    pub open: Vec<String>,
}
impl Media {
    /// The media orders of a click, each at its time.
    pub fn ask(&mut self, i: usize, orders: &[Animation]) {
        let now = Instant::now();
        self.due.extend(orders.iter().filter_map(|a| match a.effect {
            Effect::Media(call) => Some(Order { at: now + Duration::from_millis(a.ini_ms.into()), i, shape: a.id, call }),
            _ => None,
        }));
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

impl App {
    /// Clips of the slide shown and their place on screen (centre and size).
    fn clips_shown(&mut self) -> Vec<(MediaClip, f32, f32, f32, f32)> {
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
            media_view::play_mark(o, x, y, media_view::mark_radius(w, h), c.video);
        }
    }
    /// A click on a clip in the show plays it, or stops it, instead of going on.
    pub(super) fn media_click(&mut self, x: f32, y: f32) -> Option<Option<WindowCommand>> {
        if self.show.as_ref()?.screen.is_some() {
            return None;
        }
        // The one on top is the last one.
        let (c, ..) = self.clips_shown().into_iter().rfind(|(_, cx, cy, w, h)| (x - cx).abs() <= w / 2. && (y - cy).abs() <= h / 2.)?;
        let k = *self.show.as_ref()?.order.get(self.show.as_ref()?.i)?;
        Some(match self.clip_order(k, &c, Call::Toggle) {
            Ok(f) => f.map(WindowCommand::OpenExternal),
            Err(e) => {
                self.notify(e);
                None
            }
        })
    }
    /// Does what is asked of a clip of slide `k`. A video gives the file to open.
    fn clip_order(&mut self, k: usize, c: &MediaClip, call: Call) -> Result<Option<String>, String> {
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
        if c.video {
            return media_file::write_clip(&c.part, &b).map(Some);
        }
        match self.show.as_mut() {
            Some(p) => p.sound.clip(&c.part, &b, how.looping, how.slides).map(|_| None),
            None => Ok(None),
        }
    }
    /// Stops what was only for the slides before, and starts the clips whose time has come.
    pub(super) fn media_tick(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let i = p.i;
        if p.media.seen != Some(i) {
            if p.media.seen.replace(i).is_some() {
                p.sound.next_slide();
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
        due.sort_by_key(|o| o.at);
        for o in due {
            let Some(c) = self.show_view().and_then(|v| v.clips(k).iter().find(|c| c.shape == o.shape).cloned()) else { continue };
            if c.video && o.call != Call::Stop {
                let Some(p) = self.show.as_mut() else { return };
                // A show that starts again does not open one more player each time.
                let again = !p.media.opened.insert(c.part.clone()) && p.extra.looping;
                if again || p.media.here >= MAX_OPENED {
                    continue;
                }
                p.media.here += 1;
            }
            match self.clip_order(k, &c, o.call) {
                Ok(f) => {
                    if let Some(p) = self.show.as_mut() {
                        p.media.open.extend(f);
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

//! The videos and sounds of the slides in a show that is being written: which one plays at each moment, and
//! from where. There is no clock: everything is counted in milliseconds of what is written, so the same
//! presentation gives the same file on any machine. The frames come from `movie::reel`, by their time.
use super::export::{cut_and_faded, STOPPED};
use super::film::Films;
use super::*;
use crate::movie::reel::{Reel, Seen, Why};
use crate::movie::{Mute, Sound, Writer, LONGEST};
use crate::player;
use crate::ui::impress::clip_files::Clips;
use ooxml::light_sort::LightSort as _;
use presentation::animation::{Call, Effect};
use presentation::edit::{MediaClip, MediaPlay, MediaSound, ALL_SLIDES};

/// Clips of a slide that are opened, and videos that may be open at the same time.
const MAX_CLIPS: usize = 16;
const MAX_OPEN: usize = 4;
/// Orders to a clip.
const MAX_TURNS: usize = 64;
/// Looping something shorter would show nothing.
const MIN_LOOP: f64 = 200.;
/// Whose the sounds of effects and transitions are: only the last one is heard. Those of the clips go after.
const EFFECTS: u64 = 0;
/// Clips of other slides that go on being heard.
const MAX_CARRIED: usize = 16;

/// A clip that is not in the video as it should.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lost {
    /// Its slide, from 0, and its name.
    pub slide: usize,
    pub name: String,
    pub why: Why,
    /// It is not heard; if not, it does not move.
    pub sound: bool,
}

/// What a clip is doing. Milliseconds since its beginning.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Now {
    Off,
    Runs(f64),
    Held(f64),
    Ended,
}
/// A time that a clip plays: from when, until when and what had been seen of it.
type Run = (f64, Option<f64>, f64);

struct Clip {
    number: u64,
    k: usize,
    shape: u32,
    name: String,
    video: bool,
    how: MediaPlay,
    heard: MediaSound,
    /// What is heard of it: already cut and with its fades.
    sound: Option<Arc<Sound>>,
    file: PathBuf,
    /// Its size on the video, until it is known better.
    size: (u32, u32),
    reel: Option<Reel>,
    /// Nothing more comes from it.
    dead: bool,
    /// How long the part that plays is: what the file says, and what was seen.
    span: Option<f64>,
    seen: Option<f64>,
    /// The file says where it ends: the span is believed.
    cut: bool,
    turns: Vec<(f64, Call)>,
    /// The last frame, as it came.
    px: Vec<u32>,
    of: (usize, usize),
}
impl Clip {
    /// When it ends, if it does.
    fn long(&self) -> Option<f64> {
        let sound = self.sound.as_ref().map(|s| s.ms() as f64);
        if self.how.looping {
            return None;
        }
        if !self.video {
            return Some(sound.unwrap_or(0.));
        }
        self.span.filter(|_| self.cut).or(self.seen.map(|s| s.max(sound.unwrap_or(0.))))
    }
    /// How long each time of one that loops is.
    fn turn(&self) -> Option<f64> {
        match (self.span, self.seen) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    /// What its orders until `t` have made of it, and the times that it has played.
    fn follow(&self, t: f64) -> (Now, Vec<Run>) {
        let over = |pos: f64| self.long().is_some_and(|l| pos >= l);
        let mut runs: Vec<Run> = vec![];
        let mut now = Now::Off;
        let pos = |runs: &[Run], t: f64| runs.last().map_or(0., |r| r.2 + t - r.0);
        for &(at, call) in self.turns.iter().take_while(|x| x.0 <= t) {
            let running = now == Now::Runs(0.);
            let p = pos(&runs, at);
            let goes = running && !over(p);
            if let (true, Some(r)) = (running, runs.last_mut()) {
                r.1 = Some(at);
            }
            now = match (call, now) {
                (Call::Stop, _) => Now::Off,
                (Call::Toggle, _) if goes => Now::Held(p),
                (Call::Toggle, Now::Held(p)) => {
                    runs.push((at, None, p));
                    Now::Runs(0.)
                }
                _ => {
                    runs.push((at, None, 0.));
                    Now::Runs(0.)
                }
            };
        }
        if now == Now::Runs(0.) {
            let p = pos(&runs, t);
            now = if over(p) { Now::Ended } else { Now::Runs(p) };
        }
        (now, runs)
    }
    fn now(&self, t: f64) -> Now {
        self.follow(t).0
    }
    fn next_turn(&self, t: f64) -> Option<f64> {
        self.turns.iter().map(|x| x.0).find(|at| *at > t)
    }
}

pub(super) struct Reels {
    clips: Vec<Clip>,
    /// The frames that are seen now.
    pub films: Films,
    files: Clips,
    stop: Arc<AtomicBool>,
    number: u64,
    /// The sounds of effects and transitions: when each one begins, and whether it goes on and on.
    line: Vec<(f64, Option<(Arc<Sound>, bool)>)>,
    /// Whether there is anybody to hear them: not in a GIF.
    sounds: bool,
    /// Clips that only a click on them would start.
    waiting: Vec<u32>,
    pub lost: Vec<Lost>,
    told: HashSet<(usize, u32)>,
    /// The sounds of effects of this slide, that may be there many times.
    known: HashMap<String, Option<Arc<Sound>>>,
}
/// A name that came in a file, for a message: in one line, and no longer than what is read at a glance.
fn short(name: &str) -> String {
    const LONG: usize = 60;
    // Nor marks that would turn the rest of the message round.
    let odd = |c: char| c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}');
    let mut s = String::new();
    let mut n = 0;
    for c in name.chars().map(|c| if odd(c) || c.is_whitespace() { ' ' } else { c }) {
        if c == ' ' && (s.is_empty() || s.ends_with(' ')) {
            continue;
        }
        if n == LONG {
            s.push('…');
            break;
        }
        s.push(c);
        n += 1;
    }
    s.trim_end().into()
}
impl Reels {
    pub fn new(sounds: bool, stop: &Arc<AtomicBool>) -> Reels {
        // What exports that fell left behind.
        #[cfg(not(test))]
        crate::ui::impress::clip_files::clean_old();
        Reels { clips: vec![], films: Films::default(), files: Clips::default(), stop: stop.clone(), number: EFFECTS, line: vec![], sounds, waiting: vec![], lost: vec![], told: HashSet::new(), known: HashMap::new() }
    }
    pub fn stopped(&self) -> Result<(), String> {
        if self.stop.load(Relaxed) { Err(STOPPED.into()) } else { Ok(()) }
    }
    /// Opens what is going to play on slide `k`, `scale` pixels a point. A narration that is a video is here too,
    /// quiet if there is no `voice`; one that is a sound is not. In one as it was `recorded`, nobody clicked on a clip.
    pub fn enter(&mut self, e: &mut Editor, k: usize, scale: f32, (voice, recorded): (bool, bool)) -> Result<(), String> {
        self.waiting.clear();
        self.known.clear();
        let clips = e.media(k);
        if clips.is_empty() {
            return Ok(());
        }
        let told = e.narration(k);
        let started: HashSet<u32> = e.effects(k).iter().flatten().filter(|a| matches!(a.effect, Effect::Media(Call::Play | Call::Toggle))).map(|a| a.id).collect();
        let names: HashMap<u32, String> = e.shape_names(k).into_iter().collect();
        let mut n = 0;
        for c in clips {
            self.stopped()?;
            let speaks = told.contains(&c.shape);
            let on_it = !started.contains(&c.shape) && !speaks;
            if speaks && !c.video || on_it && recorded || !c.video && !self.sounds {
                continue;
            }
            let name = names.get(&c.shape).cloned().unwrap_or_default();
            n += 1;
            if n > MAX_CLIPS {
                self.lose((k, c.shape), &name, Why::TooMany, !c.video);
                continue;
            }
            let mut heard = e.media_sound(k, c.shape);
            heard.mute |= speaks && !voice;
            let how = e.media_play(k, c.shape);
            let Some(clip) = self.open(e, k, &c, name, (how, heard), scale)? else { continue };
            self.clips.push(clip);
            if on_it {
                self.waiting.push(c.shape);
            }
        }
        Ok(())
    }
    fn lose(&mut self, (slide, shape): (usize, u32), name: &str, why: Why, sound: bool) {
        if self.told.insert((slide, shape)) {
            self.lost.push(Lost { slide, name: short(name), why, sound });
        }
    }
    fn open(&mut self, e: &mut Editor, k: usize, c: &MediaClip, name: String, (how, heard): (MediaPlay, MediaSound), scale: f32) -> Result<Option<Clip>, String> {
        let written = e.media_bytes(&c.part).and_then(|b| Some((self.files.write(&c.part, &b).ok()?, if c.video { None } else { Sound::of_wav(&b) })));
        let Some((file, plain)) = written else {
            self.lose((k, c.shape), &name, Why::Broken, !c.video);
            return Ok(None);
        };
        let file = PathBuf::from(file);
        let px = |v: f32| (v * scale).round().clamp(2., 1e5) as u32;
        let size = (px(c.bbox[2]), px(c.bbox[3]));
        let mut reel = None;
        let mut video = c.video;
        if video {
            match Reel::open(&file, size, &self.stop) {
                Ok(r) => reel = Some(r),
                Err(y) => {
                    self.stopped()?;
                    self.lose((k, c.shape), &name, y, false);
                    // Still, but heard if it can be.
                    video = false;
                }
            }
        }
        let length = reel.as_ref().map_or(0, |r| r.length);
        let span = player::end_of(heard.from.into(), heard.to.map(u64::from), heard.cut.into(), length).map(|t| (t - heard.from as u64) as f64);
        let mut sound = None;
        if self.sounds && !(heard.mute && video) {
            match plain.map_or_else(|| Sound::of_file(&file, &self.stop), Ok) {
                Ok(s) => {
                    let (s, whole) = self.fits(cut_and_faded(s, &heard), span.filter(|_| video && how.looping));
                    sound = Some(s);
                    if !whole {
                        self.lose((k, c.shape), &name, Why::TooMany, true);
                    }
                }
                Err(y) => {
                    self.stopped()?;
                    // Many videos have none.
                    if y == Mute::Unknown || !c.video {
                        self.lose((k, c.shape), &name, if y == Mute::Unknown { Why::NoDecoder } else { Why::Broken }, true);
                    }
                }
            }
        }
        if !video && sound.is_none() {
            return Ok(None);
        }
        // Its process is there again when it is its turn.
        reel.take_if(|_| self.clips.iter().filter(|c| c.reel.is_some()).count() >= MAX_OPEN);
        self.number += 1;
        let cut = heard.to.is_some() || heard.cut > 0;
        Ok(Some(Clip { number: self.number, k, shape: c.shape, name, video, how, heard, sound, file, size, reel, dead: false, span, seen: None, cut, turns: vec![], px: vec![], of: (0, 0) }))
    }
    /// A sound that begins again with its video, and never more of them than there is room for. Whether it is
    /// whole.
    fn fits(&self, mut s: Sound, turn: Option<f64>) -> (Arc<Sound>, bool) {
        let used: usize = self.clips.iter().filter_map(|c| c.sound.as_ref()).chain(self.known.values().flatten()).map(|s| s.samples.len()).sum();
        let room = LONGEST.saturating_sub(used);
        if let Some(ms) = turn.filter(|ms| *ms >= MIN_LOOP) {
            let n = (ms * s.hz as f64 / 1000.).round() as usize;
            if n <= room {
                s.samples.resize(n, 0);
            }
        }
        let whole = s.samples.len() <= room;
        s.samples.truncate(room);
        (Arc::new(s), whole)
    }
    /// Videos of slide `k` that can be seen.
    pub fn on(&self, k: usize) -> Vec<u32> {
        self.clips.iter().filter(|c| c.k == k && c.video).map(|c| c.shape).collect()
    }
    /// The clips of this slide that wait for a click on them.
    pub fn waiting(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.waiting)
    }
    /// What is asked of a clip, at a moment.
    pub fn order(&mut self, k: usize, shape: u32, call: Call, t: f64, w: Option<&mut Writer>) {
        // The last one: its slide may be there twice.
        let Some(c) = self.clips.iter_mut().rfind(|c| (c.k, c.shape) == (k, shape) && c.turns.len() < MAX_TURNS) else { return };
        c.turns.push((t, call));
        c.turns.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        speak(c, w);
    }
    /// The sound of an effect or of a transition, that takes the place of the one before.
    pub fn effect(&mut self, e: &mut Editor, k: usize, rel: &str, again: bool, t: f64, w: Option<&mut Writer>) {
        let Some(w) = w else { return };
        let s = match self.known.get(rel) {
            Some(s) => s.clone(),
            None => {
                let Some(b) = e.sound(k, rel) else { return };
                let s = Sound::of_wav(&b).or_else(|| Sound::of_file(self.files.write("sound.wav", &b).ok()?.as_ref(), &self.stop).ok());
                let s = s.map(|s| self.fits(s, None).0);
                self.known.insert(rel.into(), s.clone());
                s
            }
        };
        // One that cannot be read is not heard, but it ends the one before.
        self.sound(t, s.map(|s| (s, again)), w);
    }
    /// No sound of an effect or of a transition from here on.
    pub fn silence(&mut self, t: f64, w: Option<&mut Writer>) {
        if let Some(w) = w.filter(|_| !self.line.is_empty()) {
            self.sound(t, None, w);
        }
    }
    fn sound(&mut self, t: f64, s: Option<(Arc<Sound>, bool)>, w: &mut Writer) {
        self.line.push((t, s));
        self.line.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        // What has already given way to another one is gone.
        let now = w.now();
        let gone = self.line.iter().skip(1).take_while(|x| x.0 <= now).count();
        self.line.drain(..gone);
        let next = self.line.iter().skip(1).map(|x| Some(x.0)).chain([None]);
        w.voices(EFFECTS, self.line.iter().zip(next).filter_map(|((from, s), until)| s.as_ref().map(|s| (s.0.clone(), *from, until, 0., s.1))));
    }
    /// How long, at least, there is something to wait for on slide `k`: what began by itself or with a click and
    /// has an end. `None`: nothing.
    pub fn left(&self, k: usize, t: f64) -> Option<f64> {
        let ends = self.clips.iter().filter(|c| c.k == k && c.how.slides <= 1 && !c.how.looping);
        ends.filter_map(|c| match c.now(t) {
            Now::Runs(p) => Some(c.long().map_or(1., |l| l - p)),
            _ => c.next_turn(t).map(|n| n - t),
        }).max_by(f64::total_cmp).map(|ms| ms.max(1.))
    }
    /// Until when what is seen of slide `k` does not change.
    pub fn steady(&self, k: usize, t: f64) -> f64 {
        self.clips.iter().filter(|c| c.k == k && c.video).map(|c| if matches!(c.now(t), Now::Runs(_)) { t } else { c.next_turn(t).unwrap_or(f64::MAX) }).fold(f64::MAX, f64::min)
    }
    /// The sizes that the videos have where they are drawn. Whether some was not known.
    pub fn want(&mut self, k: usize, wishes: &[(u32, (u32, u32))]) -> bool {
        let mut new = false;
        for (id, size) in wishes {
            for c in self.clips.iter_mut().filter(|c| (c.k, c.shape) == (k, *id) && c.size != *size) {
                c.size = *size;
                new = true;
            }
        }
        new
    }
    /// Leaves in `films` what is seen on slide `k` at a moment.
    pub fn look(&mut self, k: usize, t: f64) -> Result<(), String> {
        for i in 0..self.clips.len() {
            // Again if it was then that its end was found.
            if self.look_at(i, k, t)? {
                self.look_at(i, k, t)?;
            }
        }
        Ok(())
    }
    fn look_at(&mut self, i: usize, k: usize, t: f64) -> Result<bool, String> {
        let c = &self.clips[i];
        if c.k != k || !c.video {
            return Ok(false);
        }
        let shown = self.films.frame(k, c.shape).is_some();
        let p = match c.now(t) {
            Now::Runs(p) => p,
            Now::Held(p) if !shown => p,
            Now::Held(_) => return Ok(false),
            now => {
                // At its end it stays, unless it goes back to its beginning or is only there while it plays.
                if now == Now::Off || c.heard.rewind || c.how.hide {
                    let old = self.films.put(k, c.shape, false, None);
                    // It may be seen again before another one comes.
                    if let Some(px) = old.filter(|_| c.heard.fade == (0, 0)) {
                        self.clips[i].px = px;
                    }
                }
                if self.clips[i].next_turn(t).is_none() {
                    self.clips[i].reel = None;
                }
                return Ok(false);
            }
        };
        self.stopped()?;
        let known = c.seen.is_some();
        self.frame(i, p)?;
        Ok(!known && self.clips[i].seen.is_some())
    }
    /// The frame of clip `i` at that moment of it.
    fn frame(&mut self, i: usize, p: f64) -> Result<(), String> {
        let c = &self.clips[i];
        let (k, shape) = (c.k, c.shape);
        if c.dead {
            return Ok(());
        }
        let p = match c.turn() {
            Some(s) if c.how.looping && s >= MIN_LOOP => p % s,
            _ => p,
        };
        if c.reel.is_none() {
            let open = self.clips.iter().filter(|c| c.reel.is_some()).count();
            let c = &mut self.clips[i];
            match if open >= MAX_OPEN { Err(Why::TooMany) } else { Reel::open(&c.file, c.size, &self.stop) } {
                Ok(r) => c.reel = Some(r),
                Err(y) => return self.fail(i, p, y),
            }
        }
        let c = &mut self.clips[i];
        let Some(r) = c.reel.as_mut() else { return Ok(()) };
        let us = ((c.heard.from as f64 + p) * 1000.).round() as u64;
        let mut new = false;
        match r.at(us, c.size, &mut c.px) {
            Ok(Seen::New(w, h)) => (c.of, new) = ((w, h), true),
            Ok(Seen::Same) => {}
            Ok(Seen::Over(at)) => {
                // What the file said may not be true.
                c.seen.get_or_insert((at as f64 / 1000. - c.heard.from as f64).max(0.));
            }
            Err(y) => return self.fail(i, p, y),
        }
        let fade = (c.heard.fade.0 as u64, c.heard.fade.1 as u64);
        let light = if fade == (0, 0) { 1. } else { player::faded(p as u64, 0, c.span.map(|s| s as u64), fade) };
        if (new || fade != (0, 0) || self.films.frame(k, shape).is_none()) && c.of.0 > 0 {
            let mut px = if fade == (0, 0) { std::mem::take(&mut c.px) } else { c.px.clone() };
            if light < 1. {
                let n = (light * 256.) as u32;
                px.iter_mut().for_each(|p| *p = ((*p & 0xFF00FF) * n >> 8 & 0xFF00FF) | ((*p & 0x00FF00) * n >> 8 & 0x00FF00));
            }
            if px.is_empty() {
                return Ok(());
            }
            let (of, hide) = (c.of, c.how.hide);
            // The one before is filled again.
            if let Some(old) = self.films.put(k, shape, hide, Some((of.0, of.1, px))).filter(|_| fade == (0, 0)) {
                self.clips[i].px = old;
            }
        }
        Ok(())
    }
    /// Nothing more comes from a video: it stays as it was.
    fn fail(&mut self, i: usize, p: f64, why: Why) -> Result<(), String> {
        self.stopped()?;
        let c = &mut self.clips[i];
        (c.reel, c.dead) = (None, true);
        c.seen.get_or_insert(p);
        let (whose, name) = ((c.k, c.shape), std::mem::take(&mut c.name));
        self.lose(whose, &name, why, false);
        self.clips[i].name = name;
        Ok(())
    }
    /// The slide goes: what was only for it stops.
    pub fn leave(&mut self, t: f64, mut w: Option<&mut Writer>) {
        self.films = Films::default();
        let mut carried = 0;
        let mut many = vec![];
        self.clips.retain_mut(|c| {
            if c.how.slides != ALL_SLIDES {
                c.how.slides = c.how.slides.saturating_sub(1);
            }
            c.reel = None;
            let goes = c.how.slides > 0 && c.sound.is_some() && c.now(t) != Now::Ended && !c.turns.is_empty();
            // Those of many slides, one on top of another, are noise, and each one takes its time.
            carried += goes as usize;
            let goes = goes && (carried <= MAX_CARRIED || {
                many.push(((c.k, c.shape), std::mem::take(&mut c.name)));
                false
            });
            if !goes {
                c.turns.retain(|x| x.0 < t);
                c.turns.push((t, Call::Stop));
                speak(c, w.as_deref_mut());
            }
            goes
        });
        for (whose, name) in many {
            self.lose(whose, &name, Why::TooMany, true);
        }
    }
}
/// What is heard of a clip, all of it again.
fn speak(c: &Clip, w: Option<&mut Writer>) {
    let Some((w, s)) = w.zip(c.sound.as_ref()) else { return };
    w.voices(c.number, c.follow(f64::MAX).1.into_iter().map(|(from, until, skip)| (s.clone(), from, until, skip, c.how.looping)));
}

#[cfg(test)]
#[path = "show_reels_tests.rs"]
mod tests;

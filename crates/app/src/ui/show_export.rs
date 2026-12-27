//! The show without a clock: as a video, as an animated GIF, or as a picture of each slide after each click.
//! It is made in another thread, from a copy of the presentation, and written as it goes: what it
//! keeps does not depend on how many slides there are.
use super::play::{self, Playing, Scene};
pub(crate) use super::reels::Lost;
use super::reels::Reels;
use super::*;
use crate::ui::{impress::draw_image, numbered};
use presentation::edit::Editor;
use presentation::morph::Morph;
use render::gif::Gif;
use crate::movie::{self, Kind as Holder, Shape, Sound, Writer};
use presentation::animation::{Call, Effect};
use std::io::BufWriter;

pub(in crate::ui) const RATES: [u32; 4] = [5, 10, 15, 25];
/// Pixels across: of a GIF, and of a picture (and down, as in the other exports).
pub(in crate::ui) const WIDTHS: (u32, u32) = (64, 1920);
pub(in crate::ui) const VIDEO_WIDTHS: (u32, u32) = (128, 3840);
pub(in crate::ui) const VIDEO_RATES: [u32; 5] = [15, 24, 25, 30, 60];
/// A slide recorded lasts as long as it does, up to an hour.
const MAX_RECORDED: u32 = 3_600_000;
pub(in crate::ui) const MAX_SIDE: u32 = 8000;
/// Seconds that a slide may wait.
pub(in crate::ui) const MAX_HOLD: f64 = 600.;
/// Nothing that moves is followed for longer, whatever its presentation says.
const MAX_MOVE: f32 = 60_000.;
/// How long a slide of a GIF may wait for its videos: one with all of a long one would be enormous.
const MAX_GIF_FILM: u32 = 30_000;
/// The most frames of a GIF, and its most bytes.
const MAX_FRAMES: usize = 30_000;
const MAX_BYTES: u64 = 1 << 30;
/// Slides made before what was read to draw them is let go.
const TOGETHER: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) enum As {
    /// Frames a second, and whether it starts again when it ends.
    Gif { rate: u32, again: bool },
    /// With the narration, or without it.
    Video { rate: u32, voice: bool, webm: bool },
    /// PNG or, with a quality, JPG.
    Pictures { jpg: Option<u8> },
}
/// What is exported, as it was chosen.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) struct Film {
    pub to: As,
    pub slides: Vec<usize>,
    pub width: u32,
    /// Milliseconds that each slide waits, and each click.
    pub hold: u32,
    /// Slides that go on by themselves wait what they say.
    pub timings: bool,
    pub transitions: bool,
}
impl Film {
    pub fn extension(&self) -> &'static str {
        match self.to {
            As::Gif { .. } => "gif",
            As::Video { webm: false, .. } => "mp4",
            As::Video { .. } => "webm",
            As::Pictures { jpg: None } => "png",
            As::Pictures { .. } => "jpg",
        }
    }
    /// The size of what comes out for a page of that many points.
    pub fn size(&self, (w, h): (f32, f32)) -> (usize, usize) {
        let width = self.width.clamp(1, MAX_SIDE) as f32;
        let video = matches!(self.to, As::Video { .. });
        let k = (width / w.max(1.)).min(if video { VIDEO_WIDTHS.1 } else { MAX_SIDE } as f32 / h.max(1.));
        if video {
            // Its colours go by pairs of pixels.
            let even = |v: f32| (((v / 2.).round() as usize) * 2).max(2);
            return (even(w * k), even(h * k));
        }
        (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1))
    }
}

/// What was made.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Made {
    pub files: usize,
    /// Slides whose narration could not be read.
    pub mute: usize,
    /// Clips that are not in it as they should.
    pub lost: Vec<Lost>,
}

/// What it says while it goes: the slide it is at, and how many there are.
type Tell<'a> = &'a dyn Fn(usize, usize);
pub(super) const STOPPED: &str = movie::STOPPED;

/// Draws the slides of a copy of the presentation.
struct Player {
    /// It is not drawn with: the ones that are come from it.
    source: Editor,
    editor: Editor,
    fonts: Fonts,
    painter: Painter,
    made: usize,
    size: (usize, usize),
}
impl Player {
    fn new(source: Editor, size: (usize, usize)) -> Result<Player, String> {
        let editor = copy(&source)?;
        Ok(Player { source, editor, fonts: Fonts::default(), painter: Painter::default(), made: 0, size })
    }
    /// Pixels a point of slide `k`.
    fn scale(&self, k: usize) -> f32 {
        let (w, h) = self.editor.size_of(k);
        (self.size.0 as f32 / w.max(1.)).min(self.size.1 as f32 / h.max(1.))
    }
    /// Slide `k` with what moves in it, also the videos in `films`.
    fn slide(&mut self, k: usize, films: &[u32]) -> Result<(Option<Anim>, Option<Page>), String> {
        if self.made == TOGETHER {
            (self.editor, self.painter, self.made) = (copy(&self.source)?, Painter::default(), 0);
        }
        self.made += 1;
        // A video that is only seen while it plays leaves its poster if it is not going to.
        let clips: Vec<u32> = self.editor.media(k).iter().filter(|c| !c.video || films.contains(&c.shape)).map(|c| c.shape).collect();
        if let Some(a) = Anim::made(&mut self.editor, k, &clips, &[], None, !films.is_empty(), &mut self.fonts) {
            return Ok((Some(a), None));
        }
        let p = self.editor.draw(k, &mut self.fonts)?.0;
        Ok((None, Some(p)))
    }
    fn still(&mut self, s: &(Option<Anim>, Option<Page>), click: usize) -> Map {
        let (w, h) = self.size;
        match s {
            (Some(a), _) => play::still(a, click, &Default::default(), w, h, &mut self.painter),
            (None, Some(p)) => Map::from_page(p, w, h, 0, &mut self.painter),
            _ => Map { w, h, px: vec![0; w * h] },
        }
    }
}
fn copy(e: &Editor) -> Result<Editor, String> {
    e.fork().ok_or_else(|| "no se ha podido leer la presentación".into())
}

enum To {
    Gif(Gif<BufWriter<std::fs::File>>),
    Video(Box<Writer>),
}
/// The frames being written.
struct Frames<'a> {
    to: To,
    rate: u32,
    /// Milliseconds of a GIF, and when the slide came in.
    total: f64,
    came: f64,
    n: usize,
    /// A frame to draw on.
    px: Vec<u32>,
    size: (usize, usize),
    stop: &'a AtomicBool,
}
impl Frames<'_> {
    fn new(to: To, rate: u32, size: (usize, usize), stop: &AtomicBool) -> Frames<'_> {
        Frames { to, rate, total: 0., came: 0., n: 0, px: vec![0; size.0 * size.1], size, stop }
    }
    fn writer(&mut self) -> Option<&mut Writer> {
        if let To::Video(w) = &mut self.to { Some(w) } else { None }
    }
    /// Milliseconds written.
    fn now(&self) -> f64 {
        if let To::Video(w) = &self.to { w.now() } else { self.total }
    }
    /// Those since the slide came in.
    fn spent(&self) -> u32 {
        (self.now() - self.came).round() as u32
    }
    /// The moment of the next frame, if there is one before `end`.
    fn next(&self, end: f64) -> Option<f64> {
        match &self.to {
            To::Video(w) => w.next(end),
            To::Gif(_) => (self.total + 0.5 < end).then_some(self.total),
        }
    }
    /// What is drawn, for a frame or until a moment.
    fn show(&mut self, until: Option<f64>, end: f64) -> Result<(), String> {
        if let To::Video(w) = &mut self.to {
            return match until {
                Some(t) => w.until(&self.px, t),
                None => w.one(&self.px),
            };
        }
        let t = until.unwrap_or(self.total + (1000. / self.rate as f64).round()).min(end);
        self.put(None, (t - self.total).round().max(1.) as u32)
    }
    fn close(&mut self, end: f64) {
        if let To::Video(w) = &mut self.to {
            w.close(end);
        }
    }
    fn put(&mut self, px: Option<&[u32]>, ms: u32) -> Result<(), String> {
        if self.stop.load(Relaxed) {
            return Err(STOPPED.into());
        }
        self.total += ms as f64;
        let gif = match &mut self.to {
            To::Video(w) => return w.put(px.unwrap_or(&self.px), ms),
            To::Gif(g) => g,
        };
        self.n += 1;
        if self.n > MAX_FRAMES || gif.written() > MAX_BYTES {
            return Err("la presentación es demasiado larga para un GIF: elige menos diapositivas o un tamaño menor".into());
        }
        gif.frame(px.unwrap_or(&self.px), ms).map_err(|e| e.to_string())
    }
    /// Something that moves, from a moment to another one.
    fn moving(&mut self, from: f32, to: f32, draw: &mut dyn FnMut(&mut Canvas, f32)) -> Result<(), String> {
        let long = (to - from).clamp(0., MAX_MOVE);
        let n = ((long * self.rate as f32 / 1000.).ceil() as u32).max(1);
        // Whole milliseconds that add up to all of it.
        let at = |k: u32| (long as f64 * k as f64 / n as f64).round() as u32;
        for k in 0..n {
            let (w, h) = self.size;
            draw(&mut Canvas::new(&mut self.px, w, h), from + at(k) as f32);
            self.put(None, at(k + 1) - at(k))?;
        }
        Ok(())
    }
}

/// Writes the GIF beside its place, and only then in it.
fn gif(e: Editor, f: &Film, rate: u32, again: bool, path: &Path, stop: &Arc<AtomicBool>, tell: Tell) -> Result<Made, String> {
    let size = f.size(e.sizes());
    let mut reels = Reels::new(false, stop);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let made = Gif::new(BufWriter::new(file), size.0, size.1, again).map_err(|e| e.to_string()).and_then(|gif| {
        let mut o = Frames::new(To::Gif(gif), rate, size, stop);
        film(Player::new(e, size)?, f, &mut o, tell, &mut reels, false)?;
        let To::Gif(gif) = o.to else { return Err("no GIF".into()) };
        gif.finish().map_err(|e| e.to_string())
    });
    made.and_then(|file| {
        drop(file);
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(Made { files: 1, lost: reels.lost, ..Default::default() })
}
/// Where a file goes until it is whole: beside its place, with its extension and a name that nobody has.
fn beside(path: &Path, ext: &str) -> PathBuf {
    let mut t = path.as_os_str().to_owned();
    t.push(format!(".{}.tmp.{ext}", ooxml::own_number()));
    t.into()
}
/// Sounds that together have no more than `room` samples: they are in memory while the slide lasts, and a small
/// file may have many hours of them. What does not fit is cut.
fn within(v: impl Iterator<Item = Sound>, mut room: usize) -> Vec<Sound> {
    let mut o = vec![];
    for mut s in v {
        s.samples.truncate(room);
        room -= s.samples.len();
        o.push(s);
        if room == 0 {
            break;
        }
    }
    o
}
/// Whether something is heard on a slide, besides a narration that is not wanted.
fn heard(e: &mut Editor, k: usize, voice: bool) -> bool {
    let mut parts = e.sound_parts(k);
    if !voice && !parts.is_empty() {
        let told = e.narration(k);
        let quiet: Vec<String> = e.media(k).into_iter().filter(|c| told.contains(&c.shape)).map(|c| c.part).collect();
        parts.retain(|p| !quiet.contains(p));
    }
    !parts.is_empty()
}
/// Writes the video.
fn video(e: Editor, f: &Film, (rate, voice, webm): (u32, bool, bool), path: &Path, stop: &Arc<AtomicBool>, tell: Tell) -> Result<Made, String> {
    let size = f.size(e.sizes());
    let mut p = Player::new(e, size)?;
    // What it lasts at least, before beginning.
    let long: u64 = f.slides.iter().map(|k| p.editor.advance(*k).filter(|_| f.timings).unwrap_or(f.hold).min(MAX_RECORDED) as u64).sum();
    if long > movie::MAX_LONG {
        return Err(movie::TOO_LONG.into());
    }
    let sound = f.slides.iter().any(|k| heard(&mut p.editor, *k, voice));
    let shape = Shape { w: size.0 as u32, h: size.1 as u32, rate, sound, kind: if webm { Holder::Webm } else { Holder::Mp4 } };
    let w = Writer::new(&beside(path, f.extension()), shape, stop)?;
    let mut o = Frames::new(To::Video(Box::new(w)), rate, size, stop);
    let mut reels = Reels::new(sound, stop);
    let mute = film(p, f, &mut o, tell, &mut reels, voice)?;
    let To::Video(w) = o.to else { return Err("no video".into()) };
    w.finish(path)?;
    Ok(Made { files: 0, mute, lost: reels.lost })
}
/// The part of a sound that is heard, as loud as it says, coming and going.
pub(super) fn cut_and_faded(mut s: Sound, m: &presentation::edit::MediaSound) -> Sound {
    let at = |ms: u32| (ms as u64 * s.hz as u64 / 1000) as usize;
    let end = m.to.map_or(s.samples.len().saturating_sub(at(m.cut)), at);
    let (from, come, go) = (at(m.from), at(m.fade.0), at(m.fade.1));
    s.samples.truncate(end);
    s.samples.drain(..from.min(s.samples.len()));
    let n = s.samples.len();
    let turn = |x: &mut i16, i: usize, of: usize| *x = (*x as f32 * i as f32 / of as f32) as i16;
    s.samples.iter_mut().take(come).enumerate().for_each(|(i, x)| turn(x, i, come));
    s.samples.iter_mut().rev().take(go.min(n)).enumerate().for_each(|(i, x)| turn(x, i, go));
    let loud = if m.mute { 0. } else { film::power(m.volume) };
    if loud < 1. {
        s.samples.iter_mut().for_each(|x| *x = (*x as f32 * loud) as i16);
    }
    s
}
/// What is told on a slide, and whether something of it could not be read.
fn narration(e: &mut Editor, k: usize, stop: &AtomicBool) -> (Vec<Sound>, bool) {
    let told = e.narration(k);
    // One that is a video is with the videos.
    let parts: Vec<(String, u32)> = e.media(k).into_iter().filter(|c| !c.video && told.contains(&c.shape)).map(|c| (c.part, c.shape)).collect();
    let n = parts.len();
    let mut files = crate::ui::impress::clip_files::Clips::default();
    let sounds = parts.into_iter().filter_map(|(part, shape)| {
        let b = e.media_bytes(&part)?;
        // The libraries read files.
        let s = Sound::of_wav(&b).or_else(|| Sound::of_file(files.write(&part, &b).ok()?.as_ref(), stop).ok())?;
        Some(cut_and_faded(s, &e.media_sound(k, shape)))
    });
    let v = within(sounds, movie::LONGEST);
    let lost = v.len() < n;
    (v, lost)
}
/// What is seen on a slide with videos: after so many clicks, or while the effects of the next one play.
struct View {
    click: usize,
    plays: Vec<Playing>,
    /// Made for the videos that were seen then and the clips that were hidden.
    scene: Option<(Scene, Vec<u32>, HashSet<u32>)>,
    /// Milliseconds of it already seen.
    at: f64,
}
impl View {
    fn new(click: usize, plays: Vec<Playing>) -> View {
        View { click, plays, scene: None, at: 0. }
    }
}
/// A slide being shown.
struct Stage<'a, 'b> {
    p: &'a mut Player,
    o: &'a mut Frames<'b>,
    reels: &'a mut Reels,
    k: usize,
    slide: (Option<Anim>, Option<Page>),
    /// Without videos: as it is, and what goes on until it ends and since when.
    now: Map,
    scene: Option<(Scene, f32)>,
    /// With them.
    view: Option<View>,
}
impl Stage<'_, '_> {
    /// The effects of a click, and what it asks of the clips.
    fn play(&mut self, click: usize) -> Result<(), String> {
        let Some(a) = &self.slide.0 else { return Ok(()) };
        let begins = self.o.now();
        for x in a.steps.get(click).into_iter().flatten() {
            if let Effect::Media(call) = x.effect {
                self.reels.order(self.k, x.id, call, begins + x.ini_ms as f64, self.o.writer());
            }
        }
        let new = a.plays(click);
        for x in &new {
            if let Some(rel) = &x.tl.sound {
                self.reels.effect(&mut self.p.editor, self.k, rel, false, begins + x.since as f64, self.o.writer());
            }
        }
        let going = match &self.view {
            Some(v) => v.scene.as_ref().filter(|s| s.0.endless).map(|s| s.0.carried_at(v.at as f32)),
            None => self.scene.take().map(|(s, at)| s.carried_at(at)),
        };
        let mut plays = going.unwrap_or_default();
        plays.extend(new);
        // What just appears takes no frame of its own.
        let seen = |ms: f32, rate: u32| ms * rate as f32 >= 500.;
        if self.view.is_some() {
            let mut after = View::new(click + 1, vec![]);
            if !plays.is_empty() {
                self.view = Some(View::new(click, plays));
                self.build(begins)?;
                let (ends, endless) = self.view.as_ref().and_then(|v| v.scene.as_ref()).map_or((0., false), |s| (s.0.length.min(MAX_MOVE), s.0.endless));
                if seen(ends, self.o.rate) {
                    self.roll(ends as f64)?;
                } else if let Some(v) = &mut self.view {
                    v.at = ends as f64;
                }
                if let Some(v) = self.view.take_if(|_| endless) {
                    after = v;
                }
            }
            self.view = Some(after);
            return Ok(());
        }
        if !plays.is_empty() {
            let s = Scene::build(a, click, plays, vec![], self.o.size.0, self.o.size.1, &mut self.p.painter);
            let ends = s.length.min(MAX_MOVE);
            if seen(ends, self.o.rate) {
                self.o.moving(0., ends, &mut |l, at| s.draw(l, at))?;
            }
            self.scene = s.endless.then_some((s, ends));
        }
        self.now = self.p.still(&self.slide, click + 1);
        Ok(())
    }
    /// The slide as it is for a while, with what does not stop moving in it.
    fn stay(&mut self, ms: u32) -> Result<(), String> {
        if self.view.is_some() { self.roll(ms as f64) } else { wait(self.o, &self.now, self.scene.as_mut(), ms) }
    }
    /// The clips that began and have an end are let finish.
    fn see_out(&mut self) -> Result<(), String> {
        let most = if self.o.writer().is_some() { MAX_RECORDED } else { MAX_GIF_FILM };
        loop {
            self.reels.stopped()?;
            // Where a video ends is known when it does.
            if self.view.is_some() {
                self.build(self.o.now())?;
            }
            let Some(ms) = self.reels.left(self.k, self.o.now()).filter(|_| self.o.spent() < most) else { return Ok(()) };
            let ms = if self.view.is_some() { 1000. / self.o.rate as f64 } else { ms };
            self.stay((ms.ceil() as u32).min(most - self.o.spent()).max(1))?;
        }
    }
    /// The scene for what is seen at a moment, with its frames in it.
    fn build(&mut self, t: f64) -> Result<(), String> {
        let (Some(v), Some(a), k) = (&mut self.view, &mut self.slide.0, self.k) else { return Ok(()) };
        self.reels.look(k, t)?;
        let films = &self.reels.films;
        a.hidden = a.hideable.iter().copied().filter(|c| !films.unhides(k, *c)).collect();
        let on = films.on(k);
        if v.scene.as_ref().is_none_or(|s| s.1 != on || s.2 != a.hidden) {
            let mut s = Scene::build(a, v.click, v.plays.clone(), on.clone(), self.o.size.0, self.o.size.1, &mut self.p.painter);
            if let Some(old) = &v.scene {
                s.go_on_from(&old.0);
            }
            // As large as they are seen: with a part cut out they are larger than their shape.
            if self.reels.want(k, &s.wishes) {
                self.reels.look(k, t)?;
            }
            v.scene = Some((s, on, a.hidden.clone()));
        }
        if let Some(s) = &mut v.scene {
            s.0.feed(k, &self.reels.films);
        }
        Ok(())
    }
    /// What there is to see for a while, each frame with the one of its videos at that moment.
    fn roll(&mut self, ms: f64) -> Result<(), String> {
        let from = self.o.now();
        let end = from + ms;
        while let Some(t) = self.o.next(end) {
            // Something still may take none of what looks at it.
            self.reels.stopped()?;
            let t = t.clamp(from, end);
            self.build(t)?;
            let Some((v, s)) = self.view.as_ref().and_then(|v| Some((v, &v.scene.as_ref()?.0))) else { break };
            let at = (v.at + t - from) as f32;
            let (w, h) = self.o.size;
            s.draw(&mut Canvas::new(&mut self.o.px, w, h), at);
            let steady = if s.endless || at < s.length { t } else { self.reels.steady(self.k, t).min(end) };
            // What changes before the next frame has none of its own: this one is written, or it would never end.
            self.o.show(Some(steady).filter(|s| *s > t && self.o.next(*s).is_some()), end)?;
        }
        self.o.close(end);
        if let Some(v) = &mut self.view {
            v.at += ms;
        }
        Ok(())
    }
}

/// Every slide, one after the other. How many have lost their narration.
fn film(mut p: Player, f: &Film, o: &mut Frames, tell: Tell, reels: &mut Reels, voice: bool) -> Result<usize, String> {
    let mut mute = 0;
    let mut before: Option<Map> = None;
    // The last slide taken apart, if the next one comes from it.
    let mut from: Option<presentation::morph::Side> = None;
    for (n, &k) in f.slides.iter().enumerate() {
        tell(n + 1, f.slides.len());
        let recorded = if f.timings { p.editor.recorded_clicks(k) } else { vec![] };
        let own = p.editor.advance(k).filter(|_| f.timings);
        let narrated = p.editor.narration(k);
        // It lasts what it lasted then, whatever there is in it.
        let exact = own.is_some() && !(recorded.is_empty() && narrated.is_empty());
        let scale = p.scale(k);
        reels.enter(&mut p.editor, k, scale, (voice, exact))?;
        let films = reels.on(k);
        let slide = p.slide(k, &films)?;
        let first = p.still(&slide, 0);
        let t = p.editor.transition(k);
        if let Some((rel, _)) = p.editor.transition_sound(k) {
            let again = p.editor.transition_sound_loops(k);
            if f.transitions {
                reels.effect(&mut p.editor, k, &rel, again, o.now(), o.writer());
            }
        } else if p.editor.stops_sound(k) {
            reels.silence(o.now(), o.writer());
        }
        if let Some(m0) = before.take().filter(|_| f.transitions && t.kind != Kind::Nothing && t.ms > 0) {
            let t = transitions::chosen(t, n);
            let ms = (t.ms as f32).min(MAX_MOVE);
            let morph = match (t.kind, from.take()) {
                (Kind::Morph(by), Some(a)) => morph::side(&mut p.editor, k, slide.0.as_ref(), 0, &mut p.fonts).and_then(|b| Morph::new(&a, &b, by, o.size, &mut p.painter)),
                _ => None,
            };
            match morph {
                Some(mut m) => o.moving(0., ms, &mut |l, at| m.draw(l, at / ms, &mut p.painter))?,
                None => o.moving(0., ms, &mut |l, at| transitions::frame(l, &m0, &first, &t, at / ms))?,
            }
        }
        let clicks = slide.0.as_ref().map_or(0, Anim::main);
        // From here on it is as when it was recorded.
        o.came = o.now();
        let mut told = 0;
        if let (true, To::Video(w)) = (voice, &mut o.to) {
            let (sounds, lost) = narration(&mut p.editor, k, o.stop);
            mute += lost as usize;
            for s in sounds {
                told = told.max(s.ms().min(MAX_RECORDED as u64) as u32);
                w.sound(s);
            }
        }
        // Whoever speaks in a video begins with the slide, if nothing else starts it.
        let asked = |id: u32| slide.0.as_ref().is_some_and(|a| a.steps.iter().flatten().any(|x| x.id == id && matches!(x.effect, Effect::Media(Call::Play | Call::Toggle))));
        for id in narrated.into_iter().filter(|id| !asked(*id)) {
            reels.order(k, id, Call::Play, o.now(), o.writer());
        }
        let mut pressed = recorded.iter();
        let view = (!films.is_empty() && slide.0.is_some()).then(|| View::new(0, vec![]));
        let mut s = Stage { p: &mut p, o, reels, k, slide, now: first, scene: None, view };
        for click in 0..clicks {
            let by_itself = click == 0 && s.slide.0.as_ref().is_some_and(|a| a.steps[0].first().is_some_and(|x| x.start != animation::Start::Click));
            if !by_itself {
                let ms = pressed.next().map_or(f.hold, |t| (*t).min(MAX_RECORDED).saturating_sub(s.o.spent()));
                s.stay(ms)?;
                if !exact {
                    s.see_out()?;
                }
            }
            s.play(click)?;
        }
        // The clips that wait for a click on them have it now: here nobody else is going to do it.
        for (i, id) in s.reels.waiting().into_iter().enumerate() {
            if i == 0 && clicks > 0 {
                s.stay(f.hold)?;
            }
            s.see_out()?;
            s.reels.order(k, id, Call::Play, s.o.now(), s.o.writer());
        }
        let ms = match own {
            // Of the whole slide.
            Some(t) if !recorded.is_empty() || told > 0 => t.min(MAX_RECORDED).saturating_sub(s.o.spent()),
            _ => own.unwrap_or(f.hold).min((MAX_HOLD * 1000.) as u32),
        };
        // Whoever speaks is let finish.
        let ms = ms.max(told.saturating_sub(s.o.spent()));
        s.stay(ms)?;
        if !exact {
            s.see_out()?;
        }
        let Stage { slide, now, view, .. } = s;
        // With videos, as they were left.
        before = Some(if view.is_some_and(|v| v.scene.is_some()) { Map { w: o.size.0, h: o.size.1, px: o.px.clone() } } else { now });
        let next = f.slides.get(n + 1).filter(|_| f.transitions).map(|k| p.editor.transition(*k).kind);
        from = if matches!(next, Some(Kind::Morph(_))) { morph::side(&mut p.editor, k, slide.0.as_ref(), clicks, &mut p.fonts) } else { None };
        reels.leave(o.now(), o.writer());
    }
    Ok(mute)
}
/// The slide as it is for a while, or what does not stop moving in it.
fn wait(o: &mut Frames, now: &Map, scene: Option<&mut (Scene, f32)>, ms: u32) -> Result<(), String> {
    if ms == 0 {
        return Ok(());
    }
    let Some((s, at)) = scene else { return o.put(Some(&now.px), ms) };
    let to = *at + ms as f32;
    o.moving(*at, to, &mut |l, t| s.draw(l, t))?;
    *at = to;
    Ok(())
}

fn pictures(e: Editor, f: &Film, jpg: Option<u8>, path: &Path, stop: &AtomicBool, tell: Tell) -> Result<Made, String> {
    let mut p = Player::new(e, (1, 1))?;
    let mut made = 0;
    for (n, &k) in f.slides.iter().enumerate() {
        tell(n + 1, f.slides.len());
        p.size = f.size(p.editor.size_of(k));
        let slide = p.slide(k, &[])?;
        let a = slide.0.as_ref();
        // One whose first effects start by themselves is never seen without them.
        let first = a.and_then(|a| a.steps.first()?.first()).is_some_and(|x| x.start != animation::Start::Click) as usize;
        let mut last: Option<Map> = None;
        for (step, click) in (first..=a.map_or(0, Anim::main).max(first)).enumerate() {
            if stop.load(Relaxed) {
                return Err(STOPPED.into());
            }
            let m = p.still(&slide, click);
            // A click that only moves something and leaves it where it was, or a sound.
            if last.as_ref().is_some_and(|l| l.px == m.px) {
                continue;
            }
            draw_image::save(&m, &numbered::name(path, k, step, f.extension()), jpg.unwrap_or(90))?;
            made += 1;
            last = Some(m);
        }
    }
    Ok(Made { files: made, ..Default::default() })
}
/// Writes it.
pub(in crate::ui) fn run(e: Editor, f: &Film, path: &Path, stop: &Arc<AtomicBool>, tell: Tell) -> Result<Made, String> {
    match f.to {
        As::Gif { rate, again } => gif(e, f, rate.clamp(1, 50), again, path, stop, tell),
        As::Video { rate, voice, webm } => video(e, f, (rate.clamp(1, 60), voice, webm), path, stop, tell),
        As::Pictures { jpg } => pictures(e, f, jpg, path, stop, tell),
    }
}

impl Anim {
    /// The effects of a click.
    fn plays(&self, click: usize) -> Vec<Playing> {
        let effects = self.steps.get(click).into_iter().flatten().filter(|x| !matches!(x.effect, animation::Effect::Media(_)));
        effects.filter_map(|x| Some(Playing { a: *x, tl: self.timelines.get(&x.node)?.clone(), begun: None, since: x.ini_ms as f32 })).collect()
    }
}

#[cfg(test)]
#[path = "show_export_tests.rs"]
mod tests;

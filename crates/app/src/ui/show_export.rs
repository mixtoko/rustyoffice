//! The show without a clock: as an animated GIF, or as a picture of each slide after each click.
//! It is made in another thread, from a copy of the presentation, and written as it goes: what it
//! keeps does not depend on how many slides there are.
use super::play::{self, Playing, Scene};
use super::*;
use crate::ui::{impress::draw_image, numbered};
use presentation::edit::Editor;
use presentation::morph::Morph;
use render::gif::Gif;
use std::io::BufWriter;

pub(in crate::ui) const RATES: [u32; 4] = [5, 10, 15, 25];
/// Pixels across: of a GIF, and of a picture (and down, as in the other exports).
pub(in crate::ui) const WIDTHS: (u32, u32) = (64, 1920);
pub(in crate::ui) const MAX_SIDE: u32 = 8000;
/// Seconds that a slide may wait.
pub(in crate::ui) const MAX_HOLD: f64 = 600.;
/// Nothing that moves is followed for longer, whatever its presentation says.
const MAX_MOVE: f32 = 60_000.;
/// The most frames of a GIF, and its most bytes.
const MAX_FRAMES: usize = 30_000;
const MAX_BYTES: u64 = 1 << 30;
/// Slides made before what was read to draw them is let go.
const TOGETHER: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) enum As {
    /// Frames a second, and whether it starts again when it ends.
    Gif { rate: u32, again: bool },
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
            As::Pictures { jpg: None } => "png",
            As::Pictures { .. } => "jpg",
        }
    }
    /// The size of what comes out for a page of that many points.
    pub fn size(&self, (w, h): (f32, f32)) -> (usize, usize) {
        let width = self.width.clamp(1, MAX_SIDE) as f32;
        let k = (width / w.max(1.)).min(MAX_SIDE as f32 / h.max(1.));
        (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1))
    }
}

/// What it says while it goes: the slide it is at, and how many there are.
type Tell<'a> = &'a dyn Fn(usize, usize);
const STOPPED: &str = "Exportación cancelada";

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
    /// Slide `k` with what moves in it.
    fn slide(&mut self, k: usize) -> Result<(Option<Anim>, Option<Page>), String> {
        if self.made == TOGETHER {
            (self.editor, self.painter, self.made) = (copy(&self.source)?, Painter::default(), 0);
        }
        self.made += 1;
        // A video that is only seen while it plays leaves its poster: here it does not play.
        let clips: Vec<u32> = self.editor.media(k).iter().filter(|c| !c.video).map(|c| c.shape).collect();
        if let Some(a) = Anim::of(&mut self.editor, k, &clips, &[], None, &mut self.fonts) {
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

/// The frames of a GIF being written.
struct Frames<'a> {
    gif: Gif<BufWriter<std::fs::File>>,
    rate: u32,
    n: usize,
    /// A frame to draw on.
    px: Vec<u32>,
    size: (usize, usize),
    stop: &'a AtomicBool,
}
impl Frames<'_> {
    fn put(&mut self, px: Option<&[u32]>, ms: u32) -> Result<(), String> {
        if self.stop.load(Relaxed) {
            return Err(STOPPED.into());
        }
        self.n += 1;
        if self.n > MAX_FRAMES || self.gif.written() > MAX_BYTES {
            return Err("la presentación es demasiado larga para un GIF: elige menos diapositivas o un tamaño menor".into());
        }
        self.gif.frame(px.unwrap_or(&self.px), ms).map_err(|e| e.to_string())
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
fn gif(e: Editor, f: &Film, rate: u32, again: bool, path: &Path, stop: &AtomicBool, tell: Tell) -> Result<usize, String> {
    let size = f.size(e.sizes());
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let made = Gif::new(BufWriter::new(file), size.0, size.1, again).map_err(|e| e.to_string()).and_then(|gif| {
        let mut o = Frames { gif, rate, n: 0, px: vec![0; size.0 * size.1], size, stop };
        film(Player::new(e, size)?, f, &mut o, tell)?;
        o.gif.finish().map_err(|e| e.to_string())
    });
    made.and_then(|file| {
        drop(file);
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(1)
}
fn film(mut p: Player, f: &Film, o: &mut Frames, tell: Tell) -> Result<(), String> {
    let mut before: Option<Map> = None;
    // The last slide taken apart, if the next one comes from it.
    let mut from: Option<presentation::morph::Side> = None;
    for (n, &k) in f.slides.iter().enumerate() {
        tell(n + 1, f.slides.len());
        let slide = p.slide(k)?;
        let first = p.still(&slide, 0);
        let t = p.editor.transition(k);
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
        let mut now = first;
        // What goes on until the slide ends, and since when.
        let mut scene: Option<(Scene, f32)> = None;
        for click in 0..clicks {
            let Some(a) = &slide.0 else { break };
            let by_itself = click == 0 && a.steps[0].first().is_some_and(|x| x.start != animation::Start::Click);
            if !by_itself {
                wait(o, &now, scene.as_mut(), f.hold)?;
            }
            let mut plays: Vec<Playing> = scene.take().map_or(vec![], |(s, at)| s.carried_at(at));
            plays.extend(a.plays(click));
            if !plays.is_empty() {
                let s = Scene::build(a, click, plays, vec![], o.size.0, o.size.1, &mut p.painter);
                let ends = s.length.min(MAX_MOVE);
                // What just appears takes no frame of its own.
                if ends * o.rate as f32 >= 500. {
                    o.moving(0., ends, &mut |l, at| s.draw(l, at))?;
                }
                scene = s.endless.then_some((s, ends));
            }
            now = p.still(&slide, click + 1);
        }
        let own = p.editor.advance(k).filter(|_| f.timings);
        wait(o, &now, scene.as_mut(), own.unwrap_or(f.hold).min((MAX_HOLD * 1000.) as u32))?;
        before = Some(now);
        let next = f.slides.get(n + 1).filter(|_| f.transitions).map(|k| p.editor.transition(*k).kind);
        from = if matches!(next, Some(Kind::Morph(_))) { morph::side(&mut p.editor, k, slide.0.as_ref(), clicks, &mut p.fonts) } else { None };
    }
    Ok(())
}
/// The slide as it is for a while, or what does not stop moving in it.
fn wait(o: &mut Frames, now: &Map, scene: Option<&mut (Scene, f32)>, ms: u32) -> Result<(), String> {
    let Some((s, at)) = scene else { return o.put(Some(&now.px), ms) };
    let to = *at + ms as f32;
    o.moving(*at, to, &mut |l, t| s.draw(l, t))?;
    *at = to;
    Ok(())
}

fn pictures(e: Editor, f: &Film, jpg: Option<u8>, path: &Path, stop: &AtomicBool, tell: Tell) -> Result<usize, String> {
    let mut p = Player::new(e, (1, 1))?;
    let mut made = 0;
    for (n, &k) in f.slides.iter().enumerate() {
        tell(n + 1, f.slides.len());
        p.size = f.size(p.editor.size_of(k));
        let slide = p.slide(k)?;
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
    Ok(made)
}
/// Writes it. Returns how many files it made.
pub(in crate::ui) fn run(e: Editor, f: &Film, path: &Path, stop: &AtomicBool, tell: Tell) -> Result<usize, String> {
    match f.to {
        As::Gif { rate, again } => gif(e, f, rate.clamp(1, 50), again, path, stop, tell),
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

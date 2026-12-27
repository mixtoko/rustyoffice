//! Recording a show: how long each slide is in view, when each click comes and what the microphone
//! hears. A bar over the slide starts it, pauses it and begins a slide again; nothing is recorded, and the
//! microphone is not open, until somebody presses Record. What was recorded goes to the slides when the show ends,
//! as one step to undo.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::recorder::{self, Microphone, State};
use presentation::edit::{Recorded, Voice};

/// How often the clock and the level are seen to change.
const TICK: Duration = Duration::from_millis(200);
/// How long something is told over the bar.
const NOTICE: Duration = Duration::from_secs(8);
/// A narration may take a little to begin to sound: its slide waits for its end.
pub(super) const GRACE: Duration = Duration::from_millis(300);
const RED: u32 = 0xE53935;
/// Most voice of a recording, in samples: two hours. All of it is in memory until the document is saved.
const MOST: usize = recorder::RATE as usize * 7200;
/// What is left is told from here on, in samples: five minutes.
const NEAR: usize = recorder::RATE as usize * 300;
const FULL: &str = "no cabe más en la presentación";
/// The bar: its height, and the space at its sides and between its parts.
const HEIGHT: f32 = 44.;
const GAP: f32 = 10.;
const LETTER: f32 = 15.;

/// What has been recorded of a slide.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::ui) struct Take {
    /// In milliseconds.
    pub ms: u64,
    pub clicks: Vec<u32>,
    pub sound: Vec<i16>,
}
/// While it records.
struct Running {
    microphone: Option<Microphone>,
    /// Since when it counts; `None` while the microphone is on its way.
    since: Option<Instant>,
}
pub(in crate::ui) struct Recording {
    /// The microphone is wanted.
    pub voice: bool,
    running: Option<Running>,
    /// The slide being recorded, or where it was paused, by its index in the presentation.
    current: Option<(usize, Take)>,
    pub takes: HashMap<usize, Take>,
    notice: Option<(String, Instant)>,
    /// How much voice fits, in samples.
    pub room: usize,
    /// Instead of the microphone.
    #[cfg(test)]
    pub source: Option<fn() -> recorder::Open>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    /// Records, or pauses.
    Record,
    Again,
    Voice,
    Finish,
}
impl Recording {
    fn new(room: usize) -> Recording {
        Recording { room, voice: true, running: None, current: None, takes: HashMap::new(), notice: None, #[cfg(test)] source: None }
    }
    pub fn runs(&self) -> bool {
        self.running.is_some()
    }
    fn open(&self) -> recorder::Open {
        #[cfg(test)]
        if let Some(s) = self.source {
            return s();
        }
        // Only a window opens it: a capture gets a tone, if it asks for sounds that are not heard.
        if sound::audible() && !cfg!(test) {
            recorder::system()
        } else if std::env::var_os(crate::player::SILENT).is_some() {
            recorder::tone()
        } else {
            Box::new(|_| Err("no hay ningún micrófono"))
        }
    }
    /// How much more voice fits, in samples. What there was of the slide in hand goes when it is done.
    fn left(&self) -> usize {
        let now = self.current.as_ref();
        let used = now.map_or(0, |c| c.1.sound.len()) + self.takes.iter().filter(|t| Some(*t.0) != now.map(|c| c.0)).map(|t| t.1.sound.len()).sum::<usize>();
        self.room.saturating_sub(used)
    }
    fn has_something(&self) -> bool {
        !self.takes.is_empty() || self.here() > 0
    }
    /// What has gone by since the last time, added to the slide it is of.
    fn gather(&mut self) {
        let left = self.left();
        let (Some(r), Some((_, t))) = (&mut self.running, &mut self.current) else { return };
        if let Some(s) = &mut r.since {
            let now = Instant::now();
            t.ms += (now - *s).as_millis() as u64;
            *s = now;
        }
        if let Some(m) = &r.microphone {
            let mut new = m.take();
            new.truncate(left);
            t.sound.append(&mut new);
        }
    }
    /// The slide in hand is done.
    fn keep(&mut self) {
        if let Some((k, t)) = self.current.take().filter(|c| c.1.ms > 0) {
            self.takes.insert(k, t);
        }
    }
    fn stop(&mut self) {
        self.gather();
        self.running = None;
    }
    /// There is no room for more voice.
    fn full(&mut self) {
        self.stop();
        self.without_voice(FULL);
    }
    fn without_voice(&mut self, why: &'static str) {
        self.voice = false;
        self.tell(trf!("Sin voz: {}. Se pueden grabar solo los tiempos.", crate::lang::tr(why)));
    }
    fn tell(&mut self, s: String) {
        self.notice = Some((s, Instant::now()));
    }
    fn here(&self) -> u64 {
        let on = self.running.as_ref().and_then(|r| r.since).map_or(0, |s| s.elapsed().as_millis() as u64);
        self.current.as_ref().map_or(0, |c| c.1.ms) + on
    }
    fn total(&self) -> u64 {
        let now = self.current.as_ref().map(|c| c.0);
        self.here() + self.takes.iter().filter(|t| Some(*t.0) != now).map(|t| t.1.ms).sum::<u64>()
    }
    pub fn next_tick(&self) -> Option<Instant> {
        let end = self.notice.as_ref().map(|n| n.1 + NOTICE);
        self.running.as_ref().map(|_| Instant::now() + TICK).into_iter().chain(end).min()
    }
}
fn clock(ms: u64) -> String {
    format!("{}:{:02}", ms / 60_000, ms / 1000 % 60)
}

impl App {
    /// Starts a show to be recorded, from the first slide or from the one in view.
    pub(in crate::ui) fn start_recording(&mut self, from_here: bool) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        let room = self.slides().and_then(|v| v.editor.as_mut()).map_or(0, |e| e.room());
        let room = MOST.min(room as usize / 2);
        let o = self.present(from_here)?;
        if let Some(p) = self.show.as_mut() {
            (p.extra.looping, p.extra.kiosk, p.extra.no_click) = (false, None, false);
            if !from_here {
                p.i = 0;
            }
            p.extra.recording = Some(Recording::new(room));
        }
        Some(o)
    }
    /// A recording is in view, whatever it has.
    pub(in crate::ui) fn records(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.extra.recording.is_some())
    }
    /// Something recorded has not got to its document yet.
    pub(in crate::ui) fn has_recorded(&self) -> bool {
        self.show.as_ref().and_then(|p| p.extra.recording.as_ref()).is_some_and(Recording::has_something)
    }
    /// Whatever ends the show has to call this before deciding whether the document has changes: what was
    /// recorded goes to it, and the show ends. Whether it did.
    pub(in crate::ui) fn keep_recorded(&mut self) -> bool {
        let on = self.records();
        if on {
            let _ = self.end_show();
        }
        on
    }
    fn recording(&mut self) -> Option<&mut Recording> {
        self.show.as_mut()?.extra.recording.as_mut()
    }
    /// Records from here on, or pauses.
    pub(in crate::ui) fn record_or_pause(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let k = p.order.get(p.i).copied();
        let (i, moved) = (p.i, p.click > 0);
        let Some(r) = p.extra.recording.as_mut() else { return };
        if r.runs() {
            r.stop();
            return;
        }
        let Some(k) = k else { return };
        let goes_on = r.current.as_ref().is_some_and(|c| c.0 == k);
        if !goes_on {
            r.keep();
            r.current = Some((k, Take::default()));
        }
        r.notice = None;
        if r.voice && r.left() == 0 {
            r.full();
            return;
        }
        let microphone = r.voice.then(|| Microphone::open(r.open()));
        r.running = Some(Running { since: microphone.is_none().then(Instant::now), microphone });
        if !goes_on && moved {
            self.go_to_show_slide(i);
        }
    }
    /// The slide in view from its beginning, and what was recorded of it goes.
    pub(in crate::ui) fn record_again(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let (Some(k), i) = (p.order.get(p.i).copied(), p.i) else { return };
        let Some(r) = p.extra.recording.as_mut() else { return };
        r.gather();
        if r.current.as_ref().is_some_and(|c| c.0 != k) {
            r.keep();
        }
        r.takes.remove(&k);
        r.current = Some((k, Take::default()));
        self.go_to_show_slide(i);
    }
    /// Looks at the microphone, and at whether another slide has come.
    pub(super) fn recording_tick(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let k = p.order.get(p.i).copied();
        let Some(r) = p.extra.recording.as_mut() else { return };
        r.notice.take_if(|n| n.1.elapsed() >= NOTICE);
        let Some(run) = &mut r.running else { return };
        match run.microphone.as_ref().map(Microphone::state) {
            Some(State::On) if run.since.is_none() => {
                run.since = Some(Instant::now());
                // What went by without it is silence, so that what comes now sounds in its time.
                let left = r.left();
                if let Some((_, t)) = &mut r.current {
                    let silent = (t.ms * recorder::RATE as u64 / 1000) as usize;
                    t.sound.resize(silent.min(t.sound.len() + left).max(t.sound.len()), 0);
                }
            }
            Some(State::Failed(why)) => {
                r.stop();
                r.without_voice(why);
                return;
            }
            _ => {}
        }
        // It does not wait in the microphone, that would lose it.
        r.gather();
        if r.left() == 0 && r.running.as_ref().is_some_and(|r| r.microphone.is_some()) {
            r.full();
            return;
        }
        if r.current.as_ref().map(|c| c.0) == k {
            return;
        }
        r.keep();
        match k {
            Some(k) => r.current = Some((k, Take::default())),
            // After the last one there is nothing to record.
            None => r.running = None,
        }
    }
    /// A click of the slide `k` is about to play, after `click` of them.
    pub(super) fn record_click(&mut self, k: usize, click: usize) {
        if self.starts_by_itself(k) && click == 0 {
            return;
        }
        let Some(r) = self.recording().filter(|r| r.runs()) else { return };
        let at = r.here().min(u32::MAX as u64) as u32;
        if let Some((_, t)) = r.current.as_mut().filter(|c| c.0 == k) {
            t.clicks.push(at);
        }
    }
    /// The first effects of slide `k` start when it comes in.
    fn starts_by_itself(&mut self, k: usize) -> bool {
        self.show_steps(k);
        let a = self.show.as_ref().and_then(|p| p.anim.as_ref()).filter(|a| a.k == k);
        a.and_then(|a| a.steps.first()?.first()).is_some_and(|x| x.start != animation::Start::Click)
    }
    /// How long slide `k` waits with `click` steps shown, as it was recorded or as its time says.
    pub(super) fn recorded_wait(&mut self, k: usize, click: usize) -> Option<Duration> {
        let e = self.show_view()?.editor.as_mut()?;
        let (total, clicks) = (Duration::from_millis(e.advance(k)?.into()), e.recorded_clicks(k));
        let voice = !e.narration(k).is_empty();
        let grace = if voice && self.show.as_ref().is_some_and(|p| !p.extra.silent) { GRACE } else { Duration::ZERO };
        if clicks.is_empty() {
            return Some(total + grace);
        }
        let own = self.starts_by_itself(k) as usize;
        let n = self.show_steps(k);
        let p = self.show.as_ref()?;
        let fired = p.fired.iter().filter(|f| f.0 == k).count();
        let at = clicks.get(click.saturating_sub(own + fired)).filter(|_| click < n).map_or(total + grace, |t| Duration::from_millis((*t).into()));
        Some(at.saturating_sub(p.extra.began.map_or(Duration::ZERO, |t| t.elapsed())))
    }
    /// Whether a clip of slide `k` is a narration that is not to be heard now.
    pub(super) fn hushed(&mut self, k: usize, shape: u32) -> bool {
        if !self.show.as_ref().is_some_and(|p| p.extra.silent || p.extra.recording.is_some()) {
            return false;
        }
        self.show_view().and_then(|v| v.editor.as_mut()).is_some_and(|e| e.narration(k).contains(&shape))
    }
    /// The show ends: what was recorded goes to its slides.
    pub(super) fn finish_recording(&mut self, p: &mut SlideShow) {
        let Some(mut r) = p.extra.recording.take() else { return };
        r.stop();
        r.keep();
        let mut takes: Vec<(usize, Take)> = r.takes.into_iter().collect();
        if takes.is_empty() {
            return;
        }
        takes.light_sort_by_key(|t| t.0);
        let icon = self.voice_icon();
        let Some(x) = self.tabs.iter_mut().find(|x| x.id == p.tab) else { return };
        let View::Slides(v) = &mut x.view else { return };
        let Some(e) = v.editor.as_mut() else {
            x.note = Some("no se ha podido guardar la grabación".into());
            return;
        };
        let n = takes.len();
        // One that fails does not take away the rest.
        let mut failed: Vec<(usize, String)> = vec![];
        let _ = e.group(|e| {
            for (k, t) in takes {
                let ms = t.ms.max(t.sound.len() as u64 * 1000 / recorder::RATE as u64).min(u32::MAX as u64) as u32;
                let voice = (!t.sound.is_empty()).then(|| Voice { wav: recorder::wav(&t.sound), icon: icon.clone() });
                e.set_recorded(k, &Recorded { ms, clicks: t.clicks, voice }).unwrap_or_else(|e| failed.push((k, e)));
            }
            Ok(())
        });
        x.note = Some(match failed.first() {
            None if n == 1 => crate::lang::tr("Grabación guardada en 1 diapositiva").to_string(),
            None => trf!("Grabación guardada en {} diapositivas", n),
            Some((_, why)) => {
                let which: Vec<String> = failed.iter().map(|f| (f.0 + 1).to_string()).collect();
                let (which, why) = (which.join(", "), crate::lang::message(why));
                match n - failed.len() {
                    1 => trf!("Grabación guardada en 1 diapositiva, pero no en estas: {} ({})", which, why),
                    n => trf!("Grabación guardada en {} diapositivas, pero no en estas: {} ({})", n, which, why),
                }
            }
        });
    }
    /// The loudspeaker of a narration on its slide.
    fn voice_icon(&mut self) -> Vec<u8> {
        const SIDE: usize = 96;
        let mut px = vec![0x2B2B2Bu32; SIDE * SIDE];
        let mut o = vec![];
        crate::ui::impress::media_view::play_mark(&mut o, SIDE as f32 / 2., SIDE as f32 / 2., SIDE as f32 * 0.4, false);
        self.painter.paint(&mut Canvas::new(&mut px, SIDE, SIDE), &o, 1., 0., 0.);
        render::image_write::png(&render::canvas::rgb8(&px), SIDE as u32, SIDE as u32, image::ExtendedColorType::Rgb8).unwrap_or_default()
    }
    /// Takes away what was recorded, of the slides chosen or of all of them.
    pub(in crate::ui) fn clear_recording(&mut self, all: bool) {
        let slides = match self.slides() {
            Some(v) if all => (0..v.num()).collect(),
            Some(v) => v.picked(),
            None => return,
        };
        let n = self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.clear_recorded(&slides));
        match n {
            Some(0) => self.notify("No hay nada grabado"),
            Some(1) => self.notify("Grabación borrada de 1 diapositiva"),
            Some(n) => self.notify(trf!("Grabación borrada de {} diapositivas", n)),
            None => {}
        }
    }

    // ---------- The bar ----------

    /// What the bar has, from left to right, and where it is.
    fn record_bar(&mut self) -> Option<([f32; 4], Vec<(Option<Press>, String, [f32; 4])>)> {
        let p = self.show.as_ref()?;
        let (tw, th) = p.size;
        let r = p.extra.recording.as_ref()?;
        let tr = |s: &'static str| crate::lang::tr(s).to_string();
        let opening = r.running.as_ref().is_some_and(|r| r.since.is_none());
        let state = if opening { tr("Abriendo el micrófono…") } else { format!("{}  ·  {} {}", clock(r.here()), tr("Total"), clock(r.total())) };
        let parts = [
            (Some(Press::Record), tr(if r.runs() { "Pausa (R)" } else if r.current.as_ref().is_some_and(|c| c.1.ms > 0) { "Seguir grabando (R)" } else { "Grabar (R)" })),
            (Some(Press::Again), tr("Repetir la diapositiva (T)")),
            (Some(Press::Voice), tr(if r.voice { "Con micrófono (M)" } else { "Sin micrófono (M)" })),
            (None, state),
            (Some(Press::Finish), tr("Terminar")),
        ];
        // The first one has a mark before its text.
        let mut wide: Vec<f32> = parts.iter().map(|x| self.raw_width(&x.1, LETTER, false) + 20.).collect();
        wide[0] += 20.;
        wide[3] = wide[3].max(170.);
        let w = wide.iter().sum::<f32>() + GAP * (parts.len() + 1) as f32;
        // In a narrow window it is all smaller, but it is all there.
        let z = ((tw - 8.) / w).min(1.);
        let area = [(tw - w * z) / 2., th - (HEIGHT + 12.) * z, w * z, HEIGHT * z];
        let mut x = area[0] + GAP * z;
        let v = parts.into_iter().zip(wide).map(|((c, s), w)| {
            let a = [x, area[1] + 7. * z, w * z, area[3] - 14. * z];
            x += (w + GAP) * z;
            (c, s, a)
        }).collect();
        Some((area, v))
    }
    pub(super) fn record_overlay(&mut self, o: &mut Vec<Command>) {
        let Some((area, parts)) = self.record_bar() else { return };
        let z = area[3] / HEIGHT;
        let Some(p) = self.show.as_ref() else { return };
        let Some(r) = p.extra.recording.as_ref() else { return };
        let (on, mouse) = (r.running.as_ref().is_some_and(|r| r.since.is_some()), p.mouse);
        let level = r.running.as_ref().and_then(|r| r.microphone.as_ref()).map(Microphone::level);
        let left = level.map(|_| r.left()).filter(|n| *n < NEAR).map(|n| trf!("Queda sitio para {} de voz", clock(n as u64 * 1000 / recorder::RATE as u64)));
        let notice = r.notice.as_ref().map(|n| n.0.clone()).or(left);
        let runs = r.runs();
        o.push(Command::Rect { x: area[0], y: area[1], w: area[2], h: area[3], color: 0x2B2F35 });
        // Red all around while it records: it is seen from the other side of the room.
        o.extend(render::frame(area[0], area[1], area[2], area[3], if on { 3. } else { 1. }, if on { RED } else { 0x4A515A }));
        for (c, s, a) in parts {
            let [x, y, w, h] = a;
            let middle = y + h / 2.;
            if c.is_some() {
                o.push(Command::Rect { x, y, w, h, color: if inside(a, mouse.0, mouse.1) { 0x4A525C } else { 0x3A4048 } });
            }
            let mut left = x + 10. * z;
            if c == Some(Press::Record) {
                let (cx, r) = (left + 6. * z, 6. * z);
                if runs {
                    o.extend([-1., 1.].map(|k| Command::Rect { x: cx + k * 3.5 * z - 1.5 * z, y: middle - r, w: 3. * z, h: 2. * r, color: 0xFFFFFF }));
                } else {
                    let points = (0..20).map(|k| (k as f32 * std::f32::consts::TAU / 20.).sin_cos()).map(|(s, c)| (cx + r * c, middle + r * s));
                    o.push(Command::Polygon { points: points.collect(), color: RED });
                }
                left += 20. * z;
            }
            self.raw_label(o, &s, left, middle, LETTER * z, 0xF0F2F5, false);
            if let (None, Some(v)) = (c, level) {
                o.push(Command::Rect { x: left, y: y + h - 1., w: (w - 20. * z).max(0.), h: 3. * z, color: 0x4A515A });
                o.push(Command::Rect { x: left, y: y + h - 1., w: (w - 20. * z).max(0.) * v, h: 3. * z, color: 0x43A047 });
            }
        }
        if let Some(s) = notice {
            let w = self.raw_width(&s, LETTER * z, false) + 32. * z;
            let (x, y, h) = (area[0] + (area[2] - w) / 2., area[1] - 44. * z, 36. * z);
            o.push(Command::Rect { x, y, w, h, color: 0x2B2F35 });
            self.raw_label(o, &s, x + 16. * z, y + h / 2., LETTER * z, 0xFFD54F, false);
        }
    }
    /// Whether a point is on the bar.
    pub(super) fn on_record_bar(&mut self, x: f32, y: f32) -> bool {
        self.record_bar().is_some_and(|b| inside(b.0, x, y))
    }
    /// A click on the bar does what it says, and does not go on. The answer of the outside is whether it was there.
    pub(super) fn record_press(&mut self, x: f32, y: f32) -> Option<Option<WindowCommand>> {
        let (_, parts) = self.record_bar().filter(|b| inside(b.0, x, y))?;
        let c = parts.into_iter().find(|p| inside(p.2, x, y)).and_then(|p| p.0);
        Some(c.and_then(|c| self.record_do(c)))
    }
    fn record_do(&mut self, c: Press) -> Option<WindowCommand> {
        match c {
            Press::Record => self.record_or_pause(),
            Press::Again => self.record_again(),
            Press::Finish => return self.end_show(),
            Press::Voice => {
                let r = self.recording()?;
                // The microphone comes or goes at once, and the clock stops meanwhile.
                let runs = r.runs();
                r.stop();
                r.voice = !r.voice;
                if runs {
                    self.record_or_pause();
                }
            }
        }
        None
    }
    /// A key while a show is recorded. `None`: it does what it always does.
    pub(super) fn record_key(&mut self, k: Key) -> Option<Option<WindowCommand>> {
        let runs = self.recording()?.runs();
        Some(match k {
            Key::Char('r') => self.record_do(Press::Record),
            Key::Char('t') => self.record_do(Press::Again),
            Key::Char('m') => self.record_do(Press::Voice),
            // They would not be seen again when it is played.
            Key::Char('b' | '.' | 'w' | ',' | 'c') => None,
            Key::Home | Key::End if runs => None,
            _ => return None,
        })
    }
}

#[cfg(test)]
#[path = "show_record_tests.rs"]
mod tests;

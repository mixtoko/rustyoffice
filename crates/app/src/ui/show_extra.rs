//! What the show does beyond going through the slides: the presentation's show settings (loop,
//! first slide, custom shows, timings), previewing a slide's effects from the animation pane,
//! rehearsing timings, and window orders decided away from an input (entering or leaving full
//! screen when a preview or a show started from a dialog begins or ends).
use ooxml::light_sort::LightSort as _;
use super::*;
use presentation::edit::{Pointer, ShowRange};

/// Pause between the effects of a preview.
const PREVIEW_PAUSE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub(in crate::ui) struct ShowExtra {
    /// Shapes of a slide that make a sound with a click: the slide, its size, and where each is.
    pub spots: Option<(usize, (f32, f32), Vec<(u32, [f32; 4], String)>)>,
    /// Plays the effects of one slide by themselves, then leaves the show.
    pub preview: bool,
    /// For the window, at the next chance: full screen on or off (off also ends the show).
    pub pending: Option<bool>,
    /// After the last slide, the first one again (until Esc).
    pub looping: bool,
    /// It is seen in the window, and not on the whole screen.
    pub window: bool,
    /// Black screen before that.
    pub pause: Duration,
    /// Slides do not go on by their timings.
    pub manual: bool,
    pub rehearsal: Option<Rehearsal>,
    pub recording: Option<record::Recording>,
    /// The narration of the slides is not heard.
    pub silent: bool,
    /// When the slide in view began, for what was recorded of it.
    pub began: Option<Instant>,
    /// Nobody changes the slide but with its links; without use for this long, back to the first.
    pub kiosk: Option<Duration>,
    /// A click on the slide does not go on.
    pub no_click: bool,
    pub pointer: Pointer,
    /// Last click or movement.
    pub used: Option<Instant>,
    /// The slide a jump left.
    pub last: Option<usize>,
    /// The zooms it is in, to go back from them.
    pub returns: Vec<super::zoom::Return>,
    /// What is drawn over the slides.
    pub ink: ink::Ink,
    /// A file that a link leads to: whether to open it.
    pub question: Option<ask::Question>,
}
/// Time spent on each slide while rehearsing.
pub(in crate::ui) struct Rehearsal {
    /// Milliseconds per slide (by its index in the presentation).
    pub times: HashMap<usize, u64>,
    /// Slide in view and since when.
    pub current: Option<(usize, Instant)>,
}
impl ShowExtra {
    /// How long a step waits before the next one goes on by itself, if this show decides it.
    pub fn wait(&self) -> Option<Option<Duration>> {
        if self.preview {
            return Some(Some(PREVIEW_PAUSE));
        }
        // While rehearsing, the one presenting decides.
        (self.manual || self.rehearsal.is_some() || self.recording.is_some()).then_some(None)
    }
    /// Whether the pointer is hidden, `still` for a while or not.
    pub fn hides_pointer(&self, still: bool) -> bool {
        match self.pointer {
            Pointer::Moving => still,
            Pointer::Always => false,
            Pointer::Never => true,
        }
    }
    /// The rehearsal clock changes every second.
    pub fn next_tick(&self) -> Option<Instant> {
        if let Some(r) = &self.recording {
            return r.next_tick();
        }
        let (_, t) = self.rehearsal.as_ref()?.current?;
        let elapsed = t.elapsed().as_millis() as u64;
        Some(Instant::now() + Duration::from_millis(1000 - elapsed % 1000))
    }
}

impl SlideShow {
    /// When a kiosk left on a slide that does not go on by itself starts again.
    pub(in crate::ui) fn abandoned_at(&self) -> Option<Instant> {
        let wait = self.extra.kiosk?;
        let (_, since, only) = self.arrival?;
        if only.is_some() || (self.i, self.click) == (0, 0) || self.extra.question.is_some() {
            return None;
        }
        Some(self.extra.used.map_or(since, |u| u.max(since)) + wait)
    }
}

impl App {
    /// Applies the presentation's show settings to the show just started.
    pub(super) fn setup_show(&mut self, from_here: bool) {
        // What earlier shows could not remove goes.
        #[cfg(not(test))]
        crate::ui::impress::clip_files::clean_old();
        let Some(v) = self.show_view() else { return };
        let n = v.num();
        let Some(s) = v.editor.as_mut().map(|e| e.show_settings()) else { return };
        let hidden_items: Vec<bool> = (0..n).map(|i| v.hidden(i)).collect();
        let Some(p) = self.show.as_mut() else { return };
        p.extra.kiosk = s.kiosk.map(|ms| Duration::from_millis(ms.max(1000).into()));
        p.extra.window = s.window;
        p.extra.silent = !s.narration;
        (p.extra.no_click, p.extra.pointer) = (!s.by_click, s.pointer);
        (p.extra.looping, p.extra.manual, p.extra.pause) = (s.looping, !s.use_timings, Duration::from_secs(s.pause.into()));
        if from_here {
            return;
        }
        match s.range {
            ShowRange::All => {}
            ShowRange::From(k) => p.i = p.order.iter().position(|i| *i >= k).unwrap_or(0),
            ShowRange::Custom(c) => {
                let order: Vec<usize> = s.custom.get(c).map(|c| c.slides.iter().copied().filter(|k| *k < n && !hidden_items[*k]).collect()).unwrap_or_default();
                if !order.is_empty() {
                    (p.order, p.i) = (order, 0);
                }
            }
        }
    }
    /// Starts a preview of the slide in view; the window goes full screen at its next chance.
    pub(in crate::ui) fn start_preview(&mut self) {
        if self.present(true).is_some() {
            if let Some(p) = self.show.as_mut() {
                p.extra.preview = true;
                p.extra.kiosk = None;
                p.extra.pending = Some(true);
            }
            // Without effects, what there is to see is how it comes in.
            let k = self.show.as_ref().and_then(|p| p.order.get(p.i).copied());
            if k.is_some_and(|k| self.show_steps(k) == 0) {
                self.come_from_the_one_before();
            }
        }
    }
    /// The slide in view comes in with its transition, from the one before it as its clicks leave it.
    fn come_from_the_one_before(&mut self) {
        let Some(k) = self.show.as_ref().and_then(|p| p.order.get(p.i).copied()).filter(|k| *k > 0) else { return };
        let t = self.show_view().map(|v| v.transition(k)).unwrap_or_default();
        if t.kind == Kind::Nothing || t.ms == 0 {
            return;
        }
        let clicks = self.show_steps(k - 1);
        if let Some(p) = self.show.as_mut() {
            p.step = Some(Step { a: (k, 0), run: Run::Transition { de: Some((k - 1, clicks)), t: transitions::chosen(t, k), maps: None, morph: None, spot: None } });
        }
    }
    /// Presents a custom show (or all slides with `None`), from a dialog.
    pub(in crate::ui) fn start_custom_show(&mut self, slides: Option<Vec<usize>>) {
        if self.present(false).is_none() {
            return;
        }
        let n = self.show_view().map_or(0, |v| v.num());
        let Some(p) = self.show.as_mut() else { return };
        p.extra.pending = Some(true);
        if let Some(v) = slides {
            let v: Vec<usize> = v.into_iter().filter(|k| *k < n).collect();
            if !v.is_empty() {
                (p.order, p.i) = (v, 0);
            }
        }
    }
    /// Starts a show from the first slide that records how long each slide stays in view.
    pub(in crate::ui) fn start_rehearsal(&mut self) -> Option<WindowCommand> {
        let o = self.present(false)?;
        if let Some(p) = self.show.as_mut() {
            (p.extra.looping, p.i, p.extra.kiosk) = (false, 0, None);
            p.extra.rehearsal = Some(Rehearsal { times: HashMap::new(), current: None });
        }
        Some(o)
    }
    /// From a dialog: the window goes full screen at its next chance.
    pub(in crate::ui) fn start_rehearsal_later(&mut self) {
        if self.start_rehearsal().is_some() {
            if let Some(p) = self.show.as_mut() {
                p.extra.pending = Some(true);
            }
        }
    }
    /// Adds the time of the slide that was in view when another one comes.
    pub(super) fn rehearsal_tick(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let k = p.order.get(p.i).copied();
        let Some(r) = p.extra.rehearsal.as_mut() else { return };
        if r.current.map(|c| c.0) == k {
            return;
        }
        if let Some((s, t)) = r.current.take() {
            *r.times.entry(s).or_default() += t.elapsed().as_millis() as u64;
        }
        r.current = k.map(|k| (k, Instant::now()));
    }
    /// When a rehearsal ends, each slide goes on by itself after the time it was in view.
    pub(super) fn finish_rehearsal(&mut self, p: &SlideShow) {
        let Some(r) = p.extra.rehearsal.as_ref() else { return };
        let mut times = r.times.clone();
        if let Some((s, t)) = r.current {
            *times.entry(s).or_default() += t.elapsed().as_millis() as u64;
        }
        let Some(x) = self.tabs.iter_mut().find(|x| x.id == p.tab) else { return };
        let View::Slides(v) = &mut x.view else { return };
        let Some(e) = v.editor.as_mut() else { return };
        let mut list: Vec<(usize, u64)> = times.into_iter().collect();
        list.light_sort();
        // Whole seconds, at least one.
        let r = e.group(|e| {
            for (k, ms) in &list {
                let s = ((*ms + 500) / 1000).max(1) as u32;
                e.set_advance(&[*k], Some(s * 1000))?;
            }
            Ok(())
        });
        x.note = Some(match r {
            Ok(()) if list.len() == 1 => crate::lang::tr("Tiempos guardados en 1 diapositiva").to_string(),
            Ok(()) => trf!("Tiempos guardados en {} diapositivas", list.len()),
            Err(e) => e,
        });
    }
    /// The rehearsal clock over the slide: time on this slide and in total.
    pub(super) fn rehearsal_overlay(&mut self, o: &mut Vec<Command>, th: f32) {
        let Some(r) = self.show.as_ref().and_then(|p| p.extra.rehearsal.as_ref()) else { return };
        let here = r.current.map_or(0, |c| c.1.elapsed().as_millis() as u64);
        let total = r.times.values().sum::<u64>() + here;
        let clock = |ms: u64| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
        let s = format!("{}  ·  {} {}", clock(here), crate::lang::tr("Total"), clock(total));
        let w = self.width(&s, 18., false) + 32.;
        o.push(Command::Overlay { x: 20., y: th - 64., w, h: 40., color: 0, alpha: 0.7 });
        self.label(o, &s, 36., th - 44., 18., 0xFFFFFF, false);
    }
    /// In a preview, whether its slide has played all its effects (and so the show ends).
    pub(super) fn preview_over(&mut self) -> bool {
        let Some(p) = self.show.as_ref().filter(|p| p.extra.preview) else { return false };
        let (click, k) = (p.click, p.order.get(p.i).copied());
        let n = k.map_or(0, |k| self.show_steps(k));
        if click < n {
            return false;
        }
        if let Some(p) = self.show.as_mut() {
            p.extra.pending = Some(false);
        }
        true
    }
    /// A window order the show decided while painting or from a dialog.
    pub fn show_command(&mut self) -> Option<WindowCommand> {
        if let Some(o) = self.ask_sound().or_else(|| self.ask_image()).or_else(|| self.ask_film()).or_else(|| self.ask_form_copy()) {
            return Some(o);
        }
        if let Some(o) = self.agents_command() {
            return Some(o);
        }
        let p = self.show.as_mut()?;
        if !p.media.open.is_empty() {
            let f = p.media.open.remove(0);
            return match p.clips.hand_over(&f) {
                Ok(f) => Some(WindowCommand::OpenExternal(f)),
                Err(e) => {
                    self.notify(e);
                    None
                }
            };
        }
        match p.extra.pending.take()? {
            true => Some(self.show_place()),
            false => self.end_show(),
        }
    }
}

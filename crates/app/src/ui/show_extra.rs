//! What the show does beyond going through the slides: the presentation's show settings (loop,
//! first slide, custom shows, timings), previewing a slide's effects from the animation pane,
//! rehearsing timings, and window orders decided away from an input (entering or leaving full
//! screen when a preview or a show started from a dialog begins or ends).
use ooxml::light_sort::LightSort as _;
use super::*;
use presentation::edit::ShowRange;

/// Pause between the effects of a preview.
const PREVIEW_PAUSE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub(in crate::ui) struct ShowExtra {
    /// Plays the effects of one slide by themselves, then leaves the show.
    pub preview: bool,
    /// For the window, at the next chance: full screen on or off (off also ends the show).
    pub pending: Option<bool>,
    /// After the last slide, the first one again (until Esc).
    pub looping: bool,
    /// Black screen before that.
    pub pause: Duration,
    /// Slides do not go on by their timings.
    pub manual: bool,
    pub rehearsal: Option<Rehearsal>,
    /// The slide a jump left.
    pub last: Option<usize>,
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
        (self.manual || self.rehearsal.is_some()).then_some(None)
    }
    /// The rehearsal clock changes every second.
    pub fn next_tick(&self) -> Option<Instant> {
        let (_, t) = self.rehearsal.as_ref()?.current?;
        let elapsed = t.elapsed().as_millis() as u64;
        Some(Instant::now() + Duration::from_millis(1000 - elapsed % 1000))
    }
}

impl App {
    /// Applies the presentation's show settings to the show just started.
    pub(super) fn setup_show(&mut self, from_here: bool) {
        // Clips handed to the player by earlier shows go.
        #[cfg(not(test))]
        crate::ui::impress::media_file::clear_clips();
        let Some(v) = self.show_view() else { return };
        let n = v.num();
        let Some(s) = v.editor.as_mut().map(|e| e.show_settings()) else { return };
        let hidden_items: Vec<bool> = (0..n).map(|i| v.hidden(i)).collect();
        let Some(p) = self.show.as_mut() else { return };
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
                p.extra.pending = Some(true);
            }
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
            (p.extra.looping, p.i) = (false, 0);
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
    /// Clips of the slide shown and their place on screen (centre and size).
    fn clips_shown(&mut self) -> Vec<(presentation::edit::MediaClip, f32, f32, f32, f32)> {
        let Some(p) = self.show.as_ref() else { return vec![] };
        let (Some(k), (tw, th)) = (p.order.get(p.i).copied(), p.size) else { return vec![] };
        let Some(v) = self.show_view() else { return vec![] };
        let (sw, sh) = v.size_of(k);
        let s = (tw / sw.max(1.)).min(th / sh.max(1.));
        let (ox, oy) = ((tw - sw * s) / 2., (th - sh * s) / 2.);
        v.clips(k).iter().map(|c| (c.clone(), ox + (c.bbox[0] + c.bbox[2] / 2.) * s, oy + (c.bbox[1] + c.bbox[3] / 2.) * s, c.bbox[2] * s, c.bbox[3] * s)).collect()
    }
    /// The play marks over the clips in the show.
    pub(super) fn media_overlay(&mut self, o: &mut Vec<Command>) {
        for (c, x, y, w, h) in self.clips_shown() {
            crate::ui::impress::media_view::play_mark(o, x, y, crate::ui::impress::media_view::mark_radius(w, h), c.video);
        }
    }
    /// A click on a clip in the show plays it with the system's player instead of going on.
    pub(super) fn media_click(&mut self, x: f32, y: f32) -> Option<Option<WindowCommand>> {
        let (c, ..) = self.clips_shown().into_iter().find(|(_, cx, cy, w, h)| (x - cx).abs() <= w / 2. && (y - cy).abs() <= h / 2.)?;
        let v = self.show_view()?;
        let r = v.editor.as_mut().and_then(|e| e.media_bytes(&c.part)).ok_or_else(|| "no se puede leer el vídeo o sonido".to_string()).and_then(|b| crate::ui::impress::media_file::write_clip(&c.part, &b));
        Some(match r {
            Ok(f) => Some(WindowCommand::OpenExternal(f)),
            Err(e) => {
                self.notify(e);
                None
            }
        })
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
        if let Some(o) = self.ask_sound().or_else(|| self.ask_image()).or_else(|| self.ask_form_copy()) {
            return Some(o);
        }
        match self.show.as_mut()?.extra.pending.take()? {
            true => Some(WindowCommand::Fullscreen(true)),
            false => self.end_show(),
        }
    }
}

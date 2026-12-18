//! What the show does beyond going through the slides: the presentation's show settings (loop,
//! first slide, custom shows, timings), previewing a slide's effects from the animation pane,
//! rehearsing timings, and window orders decided away from an input (entering or leaving full
//! screen when a preview or a show started from a dialog begins or ends).
use super::*;
use presentacion::edicion::ShowRange;

/// Pause between the effects of a preview.
const PREVIEW_PAUSE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub(in crate::interfaz) struct ShowExtra {
    /// Plays the effects of one slide by themselves, then leaves the show.
    pub preview: bool,
    /// For the window, at the next chance: full screen on or off (off also ends the show).
    pub pending: Option<bool>,
    /// After the last slide, the first one again (until Esc).
    pub looping: bool,
    /// Slides do not go on by their timings.
    pub manual: bool,
    pub rehearsal: Option<Rehearsal>,
}
/// Time spent on each slide while rehearsing.
pub(in crate::interfaz) struct Rehearsal {
    /// Milliseconds per slide (by its index in the presentation).
    pub times: HashMap<usize, u64>,
    /// Slide in view and since when.
    pub current: Option<(usize, Instant)>,
}
impl ShowExtra {
    /// How long a step waits before the next one goes on by itself, if this show decides it.
    pub fn espera(&self) -> Option<Option<Duration>> {
        if self.preview {
            return Some(Some(PREVIEW_PAUSE));
        }
        // While rehearsing, the one presenting decides.
        (self.manual || self.rehearsal.is_some()).then_some(None)
    }
    /// The rehearsal clock changes every second.
    pub fn next_tick(&self) -> Option<Instant> {
        let (_, t) = self.rehearsal.as_ref()?.current?;
        let pasado = t.elapsed().as_millis() as u64;
        Some(Instant::now() + Duration::from_millis(1000 - pasado % 1000))
    }
}

impl App {
    /// Applies the presentation's show settings to the show just started.
    pub(super) fn setup_show(&mut self, desde_aqui: bool) {
        let Some(v) = self.vista_pase() else { return };
        let n = v.num();
        let Some(s) = v.editor.as_mut().map(|e| e.show_settings()) else { return };
        let ocultas: Vec<bool> = (0..n).map(|i| v.oculta(i)).collect();
        let Some(p) = self.pase.as_mut() else { return };
        (p.extra.looping, p.extra.manual) = (s.looping, !s.use_timings);
        if desde_aqui {
            return;
        }
        match s.range {
            ShowRange::All => {}
            ShowRange::From(k) => p.i = p.orden.iter().position(|i| *i >= k).unwrap_or(0),
            ShowRange::Custom(c) => {
                let orden: Vec<usize> = s.custom.get(c).map(|c| c.slides.iter().copied().filter(|k| *k < n && !ocultas[*k]).collect()).unwrap_or_default();
                if !orden.is_empty() {
                    (p.orden, p.i) = (orden, 0);
                }
            }
        }
    }
    /// Starts a preview of the slide in view; the window goes full screen at its next chance.
    pub(in crate::interfaz) fn start_preview(&mut self) {
        if self.presentar(true).is_some() {
            if let Some(p) = self.pase.as_mut() {
                p.extra.preview = true;
                p.extra.pending = Some(true);
            }
        }
    }
    /// Presents a custom show (or all slides with `None`), from a dialog.
    pub(in crate::interfaz) fn start_custom_show(&mut self, slides: Option<Vec<usize>>) {
        if self.presentar(false).is_none() {
            return;
        }
        let n = self.vista_pase().map_or(0, |v| v.num());
        let Some(p) = self.pase.as_mut() else { return };
        p.extra.pending = Some(true);
        if let Some(v) = slides {
            let v: Vec<usize> = v.into_iter().filter(|k| *k < n).collect();
            if !v.is_empty() {
                (p.orden, p.i) = (v, 0);
            }
        }
    }
    /// Starts a show from the first slide that records how long each slide stays in view.
    pub(in crate::interfaz) fn start_rehearsal(&mut self) -> Option<Orden2> {
        let o = self.presentar(false)?;
        if let Some(p) = self.pase.as_mut() {
            (p.extra.looping, p.i) = (false, 0);
            p.extra.rehearsal = Some(Rehearsal { times: HashMap::new(), current: None });
        }
        Some(o)
    }
    /// From a dialog: the window goes full screen at its next chance.
    pub(in crate::interfaz) fn start_rehearsal_later(&mut self) {
        if self.start_rehearsal().is_some() {
            if let Some(p) = self.pase.as_mut() {
                p.extra.pending = Some(true);
            }
        }
    }
    /// Adds the time of the slide that was in view when another one comes.
    pub(super) fn rehearsal_tick(&mut self) {
        let Some(p) = self.pase.as_mut() else { return };
        let k = p.orden.get(p.i).copied();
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
    pub(super) fn finish_rehearsal(&mut self, p: &Pase) {
        let Some(r) = p.extra.rehearsal.as_ref() else { return };
        let mut times = r.times.clone();
        if let Some((s, t)) = r.current {
            *times.entry(s).or_default() += t.elapsed().as_millis() as u64;
        }
        let Some(x) = self.pestanas.iter_mut().find(|x| x.id == p.pestana) else { return };
        let Vista::Laminas(v) = &mut x.vista else { return };
        let Some(e) = v.editor.as_mut() else { return };
        let mut lista: Vec<(usize, u64)> = times.into_iter().collect();
        lista.sort();
        // Whole seconds, at least one.
        let r = e.agrupar(|e| {
            for (k, ms) in &lista {
                let s = ((*ms + 500) / 1000).max(1) as u32;
                e.poner_avance(&[*k], Some(s * 1000))?;
            }
            Ok(())
        });
        x.nota = Some(match r {
            Ok(()) => trf!("Tiempos guardados en {} diapositivas", lista.len()),
            Err(e) => e,
        });
    }
    /// The rehearsal clock over the slide: time on this slide and in total.
    pub(super) fn rehearsal_overlay(&mut self, o: &mut Vec<Orden>, th: f32) {
        let Some(r) = self.pase.as_ref().and_then(|p| p.extra.rehearsal.as_ref()) else { return };
        let aqui = r.current.map_or(0, |c| c.1.elapsed().as_millis() as u64);
        let total = r.times.values().sum::<u64>() + aqui;
        let reloj = |ms: u64| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
        let s = format!("{}  ·  {} {}", reloj(aqui), crate::idioma::tr("Total"), reloj(total));
        let w = self.ancho(&s, 18., false) + 32.;
        o.push(Orden::Velo { x: 20., y: th - 64., w, h: 40., color: 0, alfa: 0.7 });
        self.rotulo(o, &s, 36., th - 44., 18., 0xFFFFFF, false);
    }
    /// Clips of the slide shown and their place on screen (centre and size).
    fn clips_shown(&mut self) -> Vec<(presentacion::edicion::MediaClip, f32, f32, f32, f32)> {
        let Some(p) = self.pase.as_ref() else { return vec![] };
        let (Some(k), (tw, th)) = (p.orden.get(p.i).copied(), p.tam) else { return vec![] };
        let Some(v) = self.vista_pase() else { return vec![] };
        let (sw, sh) = v.medidas();
        let s = (tw / sw.max(1.)).min(th / sh.max(1.));
        let (ox, oy) = ((tw - sw * s) / 2., (th - sh * s) / 2.);
        v.clips(k).iter().map(|c| (c.clone(), ox + (c.caja[0] + c.caja[2] / 2.) * s, oy + (c.caja[1] + c.caja[3] / 2.) * s, c.caja[2] * s, c.caja[3] * s)).collect()
    }
    /// The play marks over the clips in the show.
    pub(super) fn media_overlay(&mut self, o: &mut Vec<Orden>) {
        for (c, x, y, w, h) in self.clips_shown() {
            crate::interfaz::proyector::media_view::play_mark(o, x, y, crate::interfaz::proyector::media_view::mark_radius(w, h), c.video);
        }
    }
    /// A click on a clip in the show plays it with the system's player instead of going on.
    pub(super) fn media_click(&mut self, x: f32, y: f32) -> Option<Option<Orden2>> {
        let (c, ..) = self.clips_shown().into_iter().find(|(_, cx, cy, w, h)| (x - cx).abs() <= w / 2. && (y - cy).abs() <= h / 2.)?;
        let v = self.vista_pase()?;
        let r = v.editor.as_mut().and_then(|e| e.media_bytes(&c.part)).ok_or_else(|| "no se puede leer el vídeo o sonido".to_string()).and_then(|b| crate::interfaz::proyector::media_view::media_file(&c.part, &b));
        Some(match r {
            Ok(f) => Some(Orden2::Fuera(f)),
            Err(e) => {
                self.anotar(e);
                None
            }
        })
    }
    /// In a preview, whether its slide has played all its effects (and so the show ends).
    pub(super) fn preview_over(&mut self) -> bool {
        let Some(p) = self.pase.as_ref().filter(|p| p.extra.preview) else { return false };
        let (clic, k) = (p.clic, p.orden.get(p.i).copied());
        let n = k.map_or(0, |k| self.pasos_pase(k));
        if clic < n {
            return false;
        }
        if let Some(p) = self.pase.as_mut() {
            p.extra.pending = Some(false);
        }
        true
    }
    /// A window order the show decided while painting or from a dialog.
    pub fn orden_pase(&mut self) -> Option<Orden2> {
        match self.pase.as_mut()?.extra.pending.take()? {
            true => Some(Orden2::Completa(true)),
            false => self.acabar_pase(),
        }
    }
}

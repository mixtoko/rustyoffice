//! What the show does beyond going through the slides: previewing a slide's effects from the
//! animation pane, and window orders decided away from an input (entering or leaving full screen
//! when a preview starts or ends).
use super::*;

/// Pause between the effects of a preview.
const PREVIEW_PAUSE: Duration = Duration::from_millis(350);

#[derive(Default)]
pub(in crate::interfaz) struct ShowExtra {
    /// Plays the effects of one slide by themselves, then leaves the show.
    pub preview: bool,
    /// For the window, at the next chance: full screen on or off (off also ends the show).
    pub pending: Option<bool>,
}
impl ShowExtra {
    /// How long a step waits before the next one goes on by itself, if this show decides it.
    pub fn espera(&self) -> Option<Duration> {
        self.preview.then_some(PREVIEW_PAUSE)
    }
}

impl App {
    /// Starts a preview of the slide in view; the window goes full screen at its next chance.
    pub(in crate::interfaz) fn start_preview(&mut self) {
        if self.presentar(true).is_some() {
            if let Some(p) = self.pase.as_mut() {
                p.extra.preview = true;
                p.extra.pending = Some(true);
            }
        }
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

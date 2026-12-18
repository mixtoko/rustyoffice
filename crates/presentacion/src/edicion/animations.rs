//! The animation pane's changes to a slide, each one a step that can be undone.
use super::{Editor, R};
use crate::animacion::{Efecto, Inicio};
use crate::animation_pane::{self as pane, PaneEffect};

impl Editor {
    /// Effects of slide `i` in the order they play.
    pub fn animation_list(&mut self, i: usize) -> Vec<PaneEffect> {
        self.xml(i).map(|x| pane::list(&x.0.raiz)).unwrap_or_default()
    }
    /// Whether the pane can change the effects of slide `i`.
    pub fn animations_editable(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| pane::editable(&x.0.raiz))
    }
    pub fn move_animation(&mut self, i: usize, de: usize, a: usize) -> R<()> {
        self.hacer(None, |ed| pane::move_effect(&mut ed.tocar(i)?.0, de, a))
    }
    pub fn delete_animation(&mut self, i: usize, k: usize) -> R<()> {
        self.hacer(None, |ed| pane::delete(&mut ed.tocar(i)?.0, k))
    }
    pub fn set_animation_start(&mut self, i: usize, k: usize, inicio: Inicio) -> R<()> {
        self.hacer(None, |ed| pane::set_start(&mut ed.tocar(i)?.0, k, inicio))
    }
    pub fn set_animation_timing(&mut self, i: usize, k: usize, delay_ms: u32, dur_ms: Option<u32>) -> R<()> {
        self.hacer(None, |ed| pane::set_timing(&mut ed.tocar(i)?.0, k, delay_ms, dur_ms))
    }
    pub fn set_animation_effect(&mut self, i: usize, k: usize, efecto: Efecto, salida: bool) -> R<()> {
        self.hacer(None, |ed| pane::set_effect(&mut ed.tocar(i)?.0, k, efecto, salida))
    }
}

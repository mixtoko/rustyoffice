//! RustyImpress commands added after the masters: the animation pane, slide show settings,
//! outline and notes page views, and media.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::interfaz) enum OpX {
    AnimationPane,
}
pub(super) fn help(o: OpX) -> &'static str {
    match o {
        OpX::AnimationPane => "Efectos de la diapositiva en orden",
    }
}

impl App {
    pub(super) fn op_extra(&mut self, o: OpX) -> Option<Orden2> {
        match o {
            OpX::AnimationPane => self.open_animation_pane(),
        }
        None
    }
}

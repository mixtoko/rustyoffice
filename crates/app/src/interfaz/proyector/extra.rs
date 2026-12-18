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
    /// Text orders of these commands (for `--guion 'o:…'`).
    pub(super) fn orden_extra(&mut self, k: &str, _a: &str) -> Option<Option<Orden2>> {
        let o = match k {
            "panel-animacion" => OpX::AnimationPane,
            _ => return None,
        };
        self.laminas()?;
        Some(self.op_proyector(Op::Extra(o)))
    }
    pub(super) fn op_extra(&mut self, o: OpX) -> Option<Orden2> {
        match o {
            OpX::AnimationPane => self.open_animation_pane(),
        }
        None
    }
}

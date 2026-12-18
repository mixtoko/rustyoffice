//! RustyImpress commands added after the masters: the animation pane, slide show settings,
//! outline and notes page views, and media.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::interfaz) enum OpX {
    AnimationPane,
    /// The Slide Show menu of the toolbar.
    MenuShow,
    ShowSettings,
    CustomShows,
    /// Presents the custom show at that position.
    PresentCustom(u8),
    Rehearse,
}
pub(super) fn help(o: OpX) -> &'static str {
    match o {
        OpX::AnimationPane => "Efectos de la diapositiva en orden",
        OpX::MenuShow => "Presentar, ensayar los tiempos y configurar la presentación",
        _ => "",
    }
}

impl App {
    /// Text orders of these commands (for `--guion 'o:…'`).
    pub(super) fn orden_extra(&mut self, k: &str, a: &str) -> Option<Option<Orden2>> {
        let vista = match k {
            "esquema" => Some(3),
            "pagina-notas" => Some(4),
            _ => None,
        };
        if let Some(m) = vista {
            self.laminas()?;
            return Some(self.op_proyector(Op::Modo(m)));
        }
        let o = match k {
            "panel-animacion" => OpX::AnimationPane,
            "menu-presentacion" => OpX::MenuShow,
            "configurar-presentacion" => OpX::ShowSettings,
            "personalizadas" => OpX::CustomShows,
            "presentar-personalizada" => OpX::PresentCustom(a.parse().unwrap_or(0)),
            "ensayar" => OpX::Rehearse,
            _ => return None,
        };
        self.laminas()?;
        Some(self.op_proyector(Op::Extra(o)))
    }
    pub(super) fn op_extra(&mut self, o: OpX) -> Option<Orden2> {
        match o {
            OpX::AnimationPane => self.open_animation_pane(),
            OpX::MenuShow => self.menu_show(),
            OpX::ShowSettings => self.open_show_settings(),
            OpX::CustomShows => self.open_custom_shows(),
            OpX::PresentCustom(k) => return self.present_custom(k as usize),
            OpX::Rehearse => return self.start_rehearsal(),
        }
        None
    }
}

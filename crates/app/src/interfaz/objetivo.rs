//! Tools > Goal seek, and descriptive statistics.
use super::*;

pub(super) struct PanelObjetivo {
    pub pestana: u64,
    pub foco: u8,
    pub campos: Vec<Campo>,
}

impl App {
    pub(super) fn abrir_objetivo(&mut self) {}
    pub(super) fn aceptar_objetivo(&mut self) {}
    pub(super) fn tecla_objetivo(&mut self, _k: Tecla, _m: Mods, _t: Option<&str>) {}
    pub(super) fn pintar_objetivo(&mut self, _o: &mut Vec<Orden>, _aw: f32, _ah: f32, _t: &Tema) {}
    pub(super) fn estadisticas(&mut self) {}
}

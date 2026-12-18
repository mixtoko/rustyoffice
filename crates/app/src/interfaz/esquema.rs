//! Grouping rows and columns, their margin buttons, and Data > Subtotals.
use super::datos::Acc;
use super::*;

pub(super) struct PanelSubtotales {
    pub pestana: u64,
}
impl PanelSubtotales {
    pub fn rodar(&mut self, _d: f64) {}
}

impl App {
    pub(super) fn agrupar(&mut self, _filas: bool, _si: bool) {}
    pub(super) fn detalle(&mut self, _ver: bool) {}
    pub(super) fn quitar_esquema(&mut self) {}
    pub(super) fn nivel_esquema(&mut self, _filas: bool, _n: u8) {}
    pub(super) fn boton_grupo(&mut self, _filas: bool, _i: u32) {}
    pub(super) fn abrir_subtotales(&mut self) {}
    pub(super) fn accion_subtotales(&mut self, _a: Acc) {}
    pub(super) fn aceptar_subtotales(&mut self) {}
    pub(super) fn tecla_subtotales(&mut self, _k: Tecla) {}
    pub(super) fn pintar_subtotales(&mut self, _o: &mut Vec<Orden>, _aw: f32, _ah: f32, _t: &Tema) {}
    pub(super) fn botones_esquema(&mut self) {}
}

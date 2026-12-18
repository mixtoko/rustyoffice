//! CSV import choosing separator, quotes, encoding and the type of each column.
use super::datos::Acc;
use super::*;

pub(super) struct PanelCsv {
    pub pestana: u64,
    pub foco: Option<u8>,
    pub otro: Campo,
    pub fila: Campo,
}
impl PanelCsv {
    pub fn rodar(&mut self, _d: f64) {}
}

impl App {
    pub(super) fn pedir_csv(&mut self) -> Option<Orden2> {
        None
    }
    pub(super) fn accion_csv(&mut self, _a: Acc) {}
    pub(super) fn aceptar_csv(&mut self) {}
    pub(super) fn tecla_csv(&mut self, _k: Tecla, _m: Mods, _t: Option<&str>) {}
    pub(super) fn pintar_csv(&mut self, _o: &mut Vec<Orden>, _aw: f32, _ah: f32, _t: &Tema) {}
}

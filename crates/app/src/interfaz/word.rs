//! Edición de documentos de Word.
use super::*;

impl App {
    pub fn nuevo_documento(&mut self) {}
    pub(super) fn orden_word(&mut self, a: Accion) -> Option<Orden2> {
        if let (Accion::Copiar, Some(Vista::Word(v))) = (a, self.vista()) {
            let s = v.copiar();
            return (!s.is_empty()).then_some(Orden2::Copiar(s));
        }
        None
    }
    pub(super) fn tecla_word(&mut self, _k: Tecla, _m: Mods, _texto: Option<&str>) -> bool {
        false
    }
    pub(super) fn pegar_word(&mut self, _s: &str) {}
    pub(super) fn reemplazar_word(&mut self, _a: &str, _todo: bool) {}
    pub(super) fn pedir_pdf(&mut self) -> Option<Orden2> {
        None
    }
    pub(super) fn exportar_pdf(&mut self, _ruta: PathBuf) -> Option<Orden2> {
        None
    }
    pub(super) fn imprimir(&mut self) {}
}

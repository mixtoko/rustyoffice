//! Paragraph options beyond the paragraph dialog: line spacing as text, and tab stops.
use documento::Interlinea;

/// Line spacing as the paragraph dialog shows it: «1,5», «14 pt» (exact) or «mín 14 pt».
pub(in crate::interfaz) fn texto_interlinea(i: Interlinea) -> String {
    let n = |v: f32| format!("{}", (v * 100.).round() / 100.).replace('.', ",");
    match i {
        Interlinea::Multiple(m) => n(m),
        Interlinea::Exacto(p) => format!("{} pt", n(p)),
        Interlinea::Minimo(p) => format!("{} {} pt", crate::idioma::tr("mín"), n(p)),
    }
}

/// Reads what [`texto_interlinea`] writes; also «≥ 14 pt» and «al menos 14 pt».
pub(in crate::interfaz) fn leer_interlinea(s: &str) -> Option<Interlinea> {
    let s = s.trim().to_lowercase();
    let minimo_es = ["mín", "min", "≥", ">=", "al menos", "at least", crate::idioma::tr("mín")];
    let (minimo, resto) = match minimo_es.iter().find(|p| s.starts_with(*p)) {
        Some(p) => (true, s[p.len()..].trim()),
        None => (false, s.as_str()),
    };
    let (pt, num) = match resto.strip_suffix("pt") {
        Some(r) => (true, r.trim()),
        None => (minimo, resto),
    };
    let v = num.replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.)?;
    Some(match (pt, minimo) {
        (false, _) => Interlinea::Multiple(v.clamp(0.5, 10.)),
        (true, false) => Interlinea::Exacto(v.clamp(1., 1500.)),
        (true, true) => Interlinea::Minimo(v.clamp(1., 1500.)),
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn interlineado_como_texto() {
        for i in [Interlinea::Multiple(1.15), Interlinea::Exacto(14.), Interlinea::Minimo(12.5)] {
            assert_eq!(leer_interlinea(&texto_interlinea(i)), Some(i));
        }
        assert_eq!(leer_interlinea("2"), Some(Interlinea::Multiple(2.)));
        assert_eq!(leer_interlinea("≥ 18pt"), Some(Interlinea::Minimo(18.)));
        assert_eq!(leer_interlinea("al menos 18"), Some(Interlinea::Minimo(18.)));
        assert_eq!(leer_interlinea("abc"), None);
        assert_eq!(leer_interlinea("-3"), None);
    }
}

use super::dialogo::{Dialogo, Para, Valor};
use super::*;
use documento::{Alin, Tabulador};

const ALINEAR: [&str; 4] = ["Izquierda", "Centro", "Derecha", "Decimal"];
const RELLENOS: [(&str, Option<char>); 4] = [("Ninguno", None), ("Puntos ......", Some('.')), ("Guiones ------", Some('-')), ("Raya ______", Some('_'))];

impl App {
    /// The tab stops dialog of the paragraph at the cursor: adds or changes one stop.
    pub(super) fn dialogo_tabuladores(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let tabs = match self.vista() {
            Some(Vista::Word(v)) => v.seleccion_actual().and_then(|s| v.editor().and_then(|e| e.parrafo(s.1.p)).map(|p| p.prop.tabs.clone())),
            _ => None,
        };
        let Some(tabs) = tabs else { return self.anotar("Pon el cursor en el texto del documento") };
        let hay = if tabs.is_empty() { crate::idioma::tr("ninguna").to_string() } else { tabs.iter().map(|t| format!("{} cm", cm(t.pos))).collect::<Vec<_>>().join(" · ") };
        let campos = vec![
            ("Posición (cm)", Valor::Texto(Campo::nuevo(""))),
            ("Alineación", Valor::Elige(0, ALINEAR.iter().map(|s| s.to_string()).collect())),
            ("Relleno", Valor::Elige(0, RELLENOS.iter().map(|s| s.0.to_string()).collect())),
            ("Quitar las que hay", Valor::Si(false)),
        ];
        let pestana = self.pestana_maq();
        let mut d = Dialogo::nuevo("Tabulaciones", Para::Tabulaciones(tabs), campos, pestana);
        d.titulo = format!("{} ({}: {hay})", crate::idioma::tr("Tabulaciones"), crate::idioma::tr("hay"));
        self.abrir_dlg_maq(d);
    }

    pub(super) fn aceptar_tabuladores(&mut self, d: &Dialogo) -> Result<(), String> {
        let Para::Tabulaciones(antes) = &d.para else { return Ok(()) };
        let mut v = if d.si(3) { vec![] } else { antes.clone() };
        let pos = d.texto(0);
        if !pos.trim().is_empty() {
            let p = numero(&pos).filter(|p| (0. ..=50.).contains(p)).ok_or("La posición va de 0 a 50 cm")? * CM;
            let k = d.elegido(1).min(3);
            let t = Tabulador { pos: p, tipo: [Alin::Izquierda, Alin::Centro, Alin::Derecha, Alin::Derecha][k], decimal: k == 3, lider: RELLENOS[d.elegido(2).min(3)].1 };
            v.retain(|x| (x.pos - p).abs() >= 0.5);
            v.push(t);
        } else if !d.si(3) {
            return Err("Escribe la posición de la tabulación".into());
        }
        self.editar_word(|e, s| e.tabuladores(s, &v));
        Ok(())
    }
}

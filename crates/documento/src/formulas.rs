//! Word equations (OMML) in the document model.
use crate::{Alin, Cont, PropP, Trozo};
use ecuaciones::Ecuacion;
use ooxml::xml::Nodo;

/// The equations of an `m:oMath` or an `m:oMathPara`, with the element each one comes from.
pub(crate) fn leer(n: &Nodo) -> Vec<(Ecuacion, u32)> {
    if n.es("oMath") {
        return vec![(ecuaciones::omml::leer(n), n.id)];
    }
    n.todos("oMath")
        .map(|m| {
            let mut e = ecuaciones::omml::leer(m);
            e.bloque = true;
            (e, m.id)
        })
        .collect()
}

/// An equation paragraph (`m:oMathPara`) carries its own alignment, centred unless it says otherwise.
pub(crate) fn ajustar(n: &Nodo, p: &mut PropP, trozos: &[Trozo]) {
    let Some(m) = n.hijos.iter().find(|h| h.es("oMathPara")) else { return };
    let solo = |t: &Trozo| matches!(t.cont, Cont::Ecuacion(_) | Cont::SaltoLinea) || matches!(&t.cont, Cont::Texto(s) if s.trim().is_empty());
    if !trozos.iter().all(solo) {
        return;
    }
    p.alin = match m.ruta(&["oMathParaPr", "jc"]).and_then(|j| j.atr("val")) {
        Some("left") => Alin::Izquierda,
        Some("right") => Alin::Derecha,
        _ => Alin::Centro,
    };
}

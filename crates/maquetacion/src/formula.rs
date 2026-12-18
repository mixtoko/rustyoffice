//! Equations inside a line of text: measured by the `ecuaciones` crate, which caches them.
use crate::paginas::Motor;
use crate::parrafo::{Atomo, Tipo};
use crate::{Dibujado, Sale};
use dibujo::{Cara, Orden};
use documento::ecuaciones::{self, Dibujada, Ecuacion};
use documento::PropC;
use std::sync::Arc;

pub(crate) fn atomo(m: &mut Motor, e: &Ecuacion, prop: &Arc<PropC>, cara: Arc<Cara>) -> Atomo {
    let color = prop.color.unwrap_or(0);
    let d = ecuaciones::maquetar(e, prop.tam, color, m.f);
    Atomo { ancho: d.ancho, tipo: Tipo::Ecuacion(d), corte: true, prop: prop.clone(), cara, tam: prop.tam, sube: 0., nota: None, desv: 0., sale: Sale::default() }
}

/// Copies the equation's drawing orders with its baseline at `base`.
pub(crate) fn dibujar(d: &mut Dibujado, e: &Dibujada, x: f32, base: f32) {
    d.ord.reserve(e.ordenes.len());
    for o in &e.ordenes {
        let mut o: Orden = o.clone();
        crate::mover(&mut o, x, base);
        d.ord.push(o);
    }
}

//! Draw commands, fonts, CPU painting and charts. It knows nothing about the window.
// Windows and macOS have no fontconfig. On Linux it is only compiled for its tests.
#[cfg(any(test, not(all(unix, not(target_os = "macos")))))]
mod catalogo;
pub mod figura;
pub mod fuentes;
pub mod geometria;
pub mod graficos;
pub mod lienzo;

pub use figura::{Figura, Pintura, Trazo};
pub use fuentes::{Cara, Forma, Fuentes};
pub use lienzo::{medir_imagen, Lienzo, Pintor};
pub use ooxml::tema::Color;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Patron {
    Continuo,
    Puntos,
    Rayas,
}

#[derive(Clone, Debug)]
pub enum Orden {
    Rect { x: f32, y: f32, w: f32, h: f32, color: Color },
    /// Like `Rect`, blended with what is underneath (0 to 1).
    Velo { x: f32, y: f32, w: f32, h: f32, color: Color, alfa: f32 },
    Linea { x0: f32, y0: f32, x1: f32, y1: f32, grosor: f32, color: Color, patron: Patron },
    Poligono { puntos: Vec<(f32, f32)>, color: Color },
    Figura(Box<Figura>),
    /// `y` is the baseline. `giro` in degrees, counter-clockwise.
    Texto { x: f32, y: f32, tam: f32, color: Color, forma: Arc<Forma>, giro: f32 },
    /// `recorte`: left, top, right and bottom fractions.
    Imagen { x: f32, y: f32, w: f32, h: f32, datos: Arc<Vec<u8>>, recorte: [f32; 4] },
    Recorte { x: f32, y: f32, w: f32, h: f32 },
    FinRecorte,
}

pub fn marco(x: f32, y: f32, w: f32, h: f32, grosor: f32, color: Color) -> [Orden; 4] {
    let l = |x0, y0, x1, y1| Orden::Linea { x0, y0, x1, y1, grosor, color, patron: Patron::Continuo };
    [l(x, y, x + w, y), l(x, y + h, x + w, y + h), l(x, y, x, y + h), l(x + w, y, x + w, y + h)]
}

/// Box for what cannot be drawn.
pub fn hueco(o: &mut Vec<Orden>, f: &mut Fuentes, x: f32, y: f32, w: f32, h: f32, texto: &str) {
    o.push(Orden::Rect { x, y, w, h, color: 0xF2F2F2 });
    o.extend(marco(x, y, w, h, 1., 0xB0B0B0));
    let tam = 12f32.min(h * 0.6).max(1.);
    let cara = f.buscar("Carlito", false, false);
    let forma = f.formar(&cara, texto);
    let an = forma.ancho * tam;
    o.push(Orden::Recorte { x, y, w, h });
    o.push(Orden::Texto { x: x + ((w - an) / 2.).max(2.), y: y + h / 2. + tam * 0.35, tam, color: 0x606060, forma, giro: 0. });
    o.push(Orden::FinRecorte);
}

//! High contrast themes, light and dark (Tools > Preferences > High contrast): black on white
//! or white on black, strong lines and an accent that keeps at least 4.5:1 with the text on it
//! and 3:1 with the background it marks.
use crate::Tema;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

pub(crate) const CLARO_ALTO: Tema = Tema {
    fondo: 0xFFFFFF,
    barra: 0xFFFFFF,
    campo: 0xFFFFFF,
    encima: 0xFFF0A0,
    linea: 0x000000,
    texto: 0x000000,
    tenue: 0x262626,
    acento: 0x0037B3,
    mesa: 0xD9D9D9,
    borde_hoja: 0x000000,
    cabecera_activa: 0xB9CCFF,
    tirador: 0x3A3A3A,
    aviso: 0xFFE066,
};
pub(crate) const OSCURO_ALTO: Tema = Tema {
    fondo: 0x000000,
    barra: 0x000000,
    campo: 0x000000,
    encima: 0x3D3300,
    linea: 0xFFFFFF,
    texto: 0xFFFFFF,
    tenue: 0xE6E6E6,
    acento: 0x1F6FF0,
    mesa: 0x262626,
    borde_hoja: 0xFFFFFF,
    cabecera_activa: 0x003C8F,
    tirador: 0xC8C8C8,
    aviso: 0x5C4800,
};

pub(crate) const CLAVE: &str = "contraste";
/// 0 not read yet, 1 normal, 2 high: read once from the settings, already in memory at startup.
static ALTO: AtomicU8 = AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    /// Tests run in parallel threads: each keeps its own.
    static EN_PRUEBA: std::cell::Cell<u8> = const { std::cell::Cell::new(1) };
}
fn estado() -> u8 {
    #[cfg(test)]
    return EN_PRUEBA.get();
    #[cfg(not(test))]
    ALTO.load(Relaxed)
}
pub(crate) fn poner(si: bool) {
    #[cfg(test)]
    EN_PRUEBA.set(1 + si as u8);
    ALTO.store(1 + si as u8, Relaxed);
}
pub(crate) fn alto() -> bool {
    match estado() {
        0 => {
            let si = crate::ajustes::actuales().valor(CLAVE) == Some("alto");
            ALTO.store(1 + si as u8, Relaxed);
            si
        }
        v => v == 2,
    }
}
/// The theme to paint with.
pub(crate) fn tema(oscuro: bool) -> &'static Tema {
    match (alto(), oscuro) {
        (true, false) => &CLARO_ALTO,
        (true, true) => &OSCURO_ALTO,
        (false, false) => &crate::CLARO,
        (false, true) => &crate::OSCURO,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// WCAG relative luminance.
    fn luz(c: u32) -> f64 {
        let f = |v: u32| {
            let v = v as f64 / 255.;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c >> 16 & 255) + 0.7152 * f(c >> 8 & 255) + 0.0722 * f(c & 255)
    }
    fn contraste(a: u32, b: u32) -> f64 {
        let (x, y) = (luz(a), luz(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn se_leen_bien() {
        for t in [&CLARO_ALTO, &OSCURO_ALTO] {
            for fondo in [t.fondo, t.barra, t.campo, t.encima, t.cabecera_activa, t.aviso] {
                assert!(contraste(t.texto, fondo) >= 7., "{:06X} on {fondo:06X}", t.texto);
                assert!(contraste(t.tenue, fondo) >= 4.5);
            }
            assert!(contraste(t.linea, t.barra) >= 3.);
            assert!(contraste(t.acento, t.campo) >= 3., "focus rings show");
            assert!(contraste(0xFFFFFF, t.acento) >= 4.5, "white text on the main buttons");
        }
    }
}

//! Idioma del texto (`w:lang`), guardado como un número pequeño para no engordar `PropC`.
use std::sync::{Arc, Mutex};

/// Sin idioma en el archivo: vale el del documento.
pub const SIN_INDICAR: u16 = 0;
/// `w:noProof`: no se revisa.
pub const SIN_REVISION: u16 = 1;
/// Un archivo con miles de idiomas inventados no llena la memoria.
const MAX: usize = 512;

static TABLA: Mutex<Vec<Arc<str>>> = Mutex::new(Vec::new());

/// Número de un código como `es-ES`.
pub fn numero(s: &str) -> u16 {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("x-none") || s.len() > 20 {
        return SIN_INDICAR;
    }
    if s.eq_ignore_ascii_case("zxx") {
        return SIN_REVISION;
    }
    let Ok(mut t) = TABLA.lock() else { return SIN_INDICAR };
    if let Some(i) = t.iter().position(|x| x.eq_ignore_ascii_case(s)) {
        return i as u16 + 2;
    }
    if t.len() >= MAX {
        return SIN_INDICAR;
    }
    t.push(s.into());
    t.len() as u16 + 1
}

/// Código de un número; nada para los dos especiales.
pub fn nombre(n: u16) -> Option<Arc<str>> {
    let i = n.checked_sub(2)? as usize;
    TABLA.lock().ok()?.get(i).cloned()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn numeros_estables() {
        let a = numero("es-ES");
        assert!(a >= 2);
        assert_eq!(numero("ES-es"), a);
        assert_eq!(nombre(a).as_deref(), Some("es-ES"));
        assert_ne!(numero("en-US"), a);
        assert_eq!(numero("zxx"), SIN_REVISION);
        assert_eq!(numero(" "), SIN_INDICAR);
        assert_eq!(nombre(SIN_INDICAR), None);
        assert_eq!(nombre(SIN_REVISION), None);
    }
}

//! Language of the text (`w:lang`), stored as a small number so `PropC` does not grow.
use std::sync::{Arc, Mutex};

/// No language in the file: the document's applies.
pub const SIN_INDICAR: u16 = 0;
/// `w:noProof`: not checked.
pub const SIN_REVISION: u16 = 1;
/// A file with thousands of made-up languages does not fill memory.
const MAX: usize = 512;

static TABLA: Mutex<Vec<Arc<str>>> = Mutex::new(Vec::new());

/// Number of a code such as `es-ES`.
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

/// Code of a number; nothing for the two special ones.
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
    #[test]
    fn lang_y_noproof_en_el_formato() {
        let e = crate::estilos::Estilos::leer(None, Default::default());
        let rpr = |x: &str| ooxml::xml::Nodo::leer(format!("<w:rPr xmlns:w=\"w\">{x}</w:rPr>").as_bytes()).unwrap();
        let mut c = crate::PropC::default();
        e.aplicar_c(&mut c, &rpr(r#"<w:lang w:val="en-US" w:eastAsia="zh-CN"/>"#));
        assert_eq!(nombre(c.idioma).as_deref(), Some("en-US"));
        // noProof before lang in the same rPr: noProof wins.
        e.aplicar_c(&mut c, &rpr(r#"<w:noProof/><w:lang w:val="es-ES"/>"#));
        assert_eq!(c.idioma, SIN_REVISION);
        // Removing it lets the language count again.
        e.aplicar_c(&mut c, &rpr(r#"<w:noProof w:val="0"/><w:lang w:val="ca-ES"/>"#));
        assert_eq!(nombre(c.idioma).as_deref(), Some("ca-ES"));
        // x-none does not erase what was there.
        e.aplicar_c(&mut c, &rpr(r#"<w:lang w:val="x-none"/>"#));
        assert_eq!(nombre(c.idioma).as_deref(), Some("ca-ES"));
    }
}

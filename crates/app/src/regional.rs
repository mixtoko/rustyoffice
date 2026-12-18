//! Which locale RustyCalc's engine uses: separators, date order, function names.
//!
//! Choice, first match wins: `RUSTYOFFICE_LOCALE=es-ES|en-US|en-GB`, the
//! `configuracion_regional` key of the preferences file, then the default: es-ES when
//! the interface is Spanish; otherwise the system's English locale (LC_ALL, LC_NUMERIC,
//! LANG) if it has one, and en-US if not. Decided once at start and on Preferences.
use ooxml::regional::{self, Regional};

/// Key of the preferences file; `sistema` (or nothing) is the default.
pub const CLAVE: &str = "configuracion_regional";

/// Decides and puts in force the engine's locale.
pub fn aplicar() {
    regional::fijar(decidir(&crate::ajustes::actuales()));
}

pub fn decidir(a: &crate::ajustes::Ajustes) -> Regional {
    if let Some(r) = std::env::var("RUSTYOFFICE_LOCALE").ok().as_deref().and_then(Regional::de_codigo) {
        return r;
    }
    guardada(a).unwrap_or_else(por_defecto)
}
/// The one chosen in Preferences, if any.
pub fn guardada(a: &crate::ajustes::Ajustes) -> Option<Regional> {
    Regional::de_codigo(a.valor(CLAVE)?)
}
/// What the interface language and the system give.
pub fn por_defecto() -> Regional {
    if !crate::idioma::ingles() {
        return Regional::EsEs;
    }
    match del_sistema().as_deref().and_then(Regional::de_codigo) {
        Some(r @ (Regional::EnUs | Regional::EnGb)) => r,
        _ => Regional::EnUs,
    }
}

/// The system's numeric locale.
#[cfg(not(any(windows, target_os = "macos")))]
fn del_sistema() -> Option<String> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty() && v != "C" && v != "POSIX");
    var("LC_ALL").or_else(|| var("LC_NUMERIC")).or_else(|| var("LANG"))
}
#[cfg(any(windows, target_os = "macos"))]
fn del_sistema() -> Option<String> {
    sys_locale::get_locale()
}

/// A number written by Rust (`1.5`) with the locale's decimal separator, to be shown or typed.
pub fn decimal(s: String) -> String {
    match ooxml::regional::actual().decimal {
        '.' => s,
        d => s.replace('.', d.encode_utf8(&mut [0; 4])),
    }
}

/// Name for the Preferences list (interface text, translated where it is drawn).
pub fn nombre(r: Regional) -> &'static str {
    match r {
        Regional::EsEs => "Español (España)",
        Regional::EnUs => "Inglés (Estados Unidos)",
        Regional::EnGb => "Inglés (Reino Unido)",
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::ajustes::Ajustes;
    #[test]
    fn eleccion() {
        let mut a = Ajustes::default();
        a.poner(CLAVE, "en-GB");
        assert_eq!(guardada(&a), Some(Regional::EnGb));
        a.poner(CLAVE, "sistema");
        assert_eq!(guardada(&a), None);
        // Tests run with the Spanish interface unless they ask for English.
        assert_eq!(por_defecto(), Regional::EsEs);
        crate::idioma::fijar(crate::idioma::Idioma::En);
        assert!(matches!(por_defecto(), Regional::EnUs | Regional::EnGb));
        crate::idioma::fijar(crate::idioma::Idioma::Es);
    }
}

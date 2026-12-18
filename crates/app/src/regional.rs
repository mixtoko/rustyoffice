//! Which locale RustyCalc's engine uses: separators, date order, function names.
//!
//! Choice, first match wins: `RUSTYOFFICE_LOCALE=es-ES|en-US|en-GB`, the
//! `configuracion_regional` key of the preferences file, then the default: es-ES when
//! the interface is Spanish; otherwise the system's English locale (LC_ALL, LC_NUMERIC,
//! LANG) if it has one, and en-US if not. Decided once at start and on Preferences.
use ooxml::regional::{self, Regional};

/// Key of the preferences file; `system` (or nothing) is the default.
pub const KEY: &str = "configuracion_regional";

/// Decides and puts in force the engine's locale.
pub fn apply() {
    regional::set_global(decide(&crate::settings::current()));
}

pub fn decide(a: &crate::settings::Settings) -> Regional {
    if let Some(r) = std::env::var("RUSTYOFFICE_LOCALE").ok().as_deref().and_then(Regional::from_code) {
        return r;
    }
    saved(a).unwrap_or_else(default_value)
}
/// The one chosen in Preferences, if any.
pub fn saved(a: &crate::settings::Settings) -> Option<Regional> {
    Regional::from_code(a.value(KEY)?)
}
/// What the interface language and the system give.
pub fn default_value() -> Regional {
    if !crate::lang::english() {
        return Regional::EsEs;
    }
    match from_system().as_deref().and_then(Regional::from_code) {
        Some(r @ (Regional::EnUs | Regional::EnGb)) => r,
        _ => Regional::EnUs,
    }
}

/// The system's numeric locale.
#[cfg(not(any(windows, target_os = "macos")))]
fn from_system() -> Option<String> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty() && v != "C" && v != "POSIX");
    var("LC_ALL").or_else(|| var("LC_NUMERIC")).or_else(|| var("LANG"))
}
#[cfg(any(windows, target_os = "macos"))]
fn from_system() -> Option<String> {
    sys_locale::get_locale()
}

/// A number written by Rust (`1.5`) with the locale's decimal separator, to be shown or typed.
pub fn decimal(s: String) -> String {
    match ooxml::regional::current().decimal {
        '.' => s,
        d => s.replace('.', d.encode_utf8(&mut [0; 4])),
    }
}

/// Name for the Preferences list (interface text, translated where it is drawn).
pub fn name(r: Regional) -> &'static str {
    match r {
        Regional::EsEs => "Español (España)",
        Regional::EnUs => "Inglés (Estados Unidos)",
        Regional::EnGb => "Inglés (Reino Unido)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    #[test]
    fn choice() {
        let mut a = Settings::default();
        a.set(KEY, "en-GB");
        assert_eq!(saved(&a), Some(Regional::EnGb));
        a.set(KEY, "sistema");
        assert_eq!(saved(&a), None);
        // Tests run with the Spanish interface unless they ask for English.
        assert_eq!(default_value(), Regional::EsEs);
        crate::lang::set_global(crate::lang::Lang::En);
        assert!(matches!(default_value(), Regional::EnUs | Regional::EnGb));
        crate::lang::set_global(crate::lang::Lang::Es);
    }
}

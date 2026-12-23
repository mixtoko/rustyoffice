//! Which locale RustyCalc's engine uses: separators, date order, function names.
//!
//! Choice, first match wins: `RUSTYOFFICE_LOCALE=es-ES|en-US|fr-FR|…`, the
//! `configuracion_regional` key of the preferences file, then the default: the system's
//! locale (LC_ALL, LC_NUMERIC, LANG) when it is one of the interface language's, and that
//! language's main locale if not (es-ES, en-US, fr-FR, de-DE, it-IT, pt-PT, pt-BR, ca-ES…).
//! Decided once at start and on Preferences.
use crate::lang::Lang;
use ooxml::regional::{self, Language, Regional};

/// Key of the preferences file; `system` (or nothing) is the default.
pub const KEY: &str = "configuracion_regional";
/// That of the lists of the user for the fill handle of the spreadsheets.
pub const LISTS: &str = "listas";

/// Decides and puts in force the engine's locale, and the language new text is marked with.
pub fn apply() {
    let a = crate::settings::current();
    regional::set_global(decide(&a));
    let chosen = std::env::var("RUSTYOFFICE_LOCALE").is_ok_and(|v| Regional::from_code(&v).is_some()) || saved(&a).is_some();
    ooxml::paper::set_machine(if chosen || cfg!(test) { None } else { paper_locale() }.as_deref());
    if let Some(v) = a.lines(LISTS) {
        ::spreadsheet::fill::set_own(&v);
    }
    ooxml::set_text_language(&a.lang());
    ooxml::set_words(crate::lang::tr);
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
    let l = crate::lang::lang();
    let (main, language) = match l {
        Lang::Es => (Regional::EsEs, Language::Es),
        Lang::En => (Regional::EnUs, Language::En),
        Lang::Fr => (Regional::FrFr, Language::Fr),
        Lang::De => (Regional::DeDe, Language::De),
        Lang::It => (Regional::ItIt, Language::It),
        Lang::Pt => (Regional::PtPt, Language::Pt),
        Lang::PtBr => (Regional::PtBr, Language::PtBr),
        Lang::Ca => (Regional::CaEs, Language::Ca),
        Lang::Gl => return Regional::GlEs,
        Lang::Eu => return Regional::EuEs,
        Lang::Nl => return Regional::NlNl,
        Lang::Pl => return Regional::PlPl,
    };
    // The system's country counts when it speaks the interface's language (es-MX, en-GB…);
    // tests never read the machine's.
    let system = if cfg!(test) { None } else { from_system().as_deref().and_then(Regional::from_code) };
    match system {
        Some(r) if r.conventions().language == language => r,
        _ => main,
    }
}

/// The system's numeric locale.
#[cfg(not(any(windows, target_os = "macos")))]
fn from_system() -> Option<String> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty() && v != "C" && v != "POSIX");
    var("LC_ALL").or_else(|| var("LC_NUMERIC")).or_else(|| var("LANG"))
}
/// The locale of the system that says its paper.
#[cfg(not(any(windows, target_os = "macos")))]
fn paper_locale() -> Option<String> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty() && v != "C" && v != "POSIX");
    var("LC_ALL").or_else(|| var("LC_PAPER")).or_else(|| var("LANG"))
}
#[cfg(any(windows, target_os = "macos"))]
fn paper_locale() -> Option<String> {
    sys_locale::get_locale()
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
        Regional::FrFr => "Francés (Francia)",
        Regional::DeDe => "Alemán (Alemania)",
        Regional::ItIt => "Italiano (Italia)",
        Regional::PtPt => "Portugués (Portugal)",
        Regional::PtBr => "Portugués (Brasil)",
        Regional::CaEs => "Catalán (España)",
        Regional::EsMx => "Español (México)",
        Regional::EnAu => "Inglés (Australia)",
        Regional::EnCa => "Inglés (Canadá)",
        Regional::EnIn => "Inglés (India)",
        Regional::GlEs => "Gallego (España)",
        Regional::EuEs => "Euskera (España)",
        Regional::NlNl => "Neerlandés (Países Bajos)",
        Regional::PlPl => "Polaco (Polonia)",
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
        assert_eq!(default_value(), Regional::EnUs);
        crate::lang::set_global(crate::lang::Lang::Fr);
        assert_eq!(default_value(), Regional::FrFr);
        crate::lang::set_global(crate::lang::Lang::PtBr);
        assert_eq!(default_value(), Regional::PtBr);
        crate::lang::set_global(crate::lang::Lang::Ca);
        assert_eq!(default_value(), Regional::CaEs);
        crate::lang::set_global(crate::lang::Lang::Pl);
        assert_eq!(default_value(), Regional::PlPl);
        crate::lang::set_global(crate::lang::Lang::Es);
    }
}

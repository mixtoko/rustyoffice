//! Words the engine writes into the document (pivot and subtotal labels, new sheet
//! names), in the locale's language: they stay in the file, as in Excel and LibreOffice.
use ooxml::regional::Language;

/// In each line a label in Spanish, English, French, German, Italian, Portuguese, Brazilian, Catalan,
/// Galician, Basque, Dutch and Polish: those of pivot tables and subtotals first, then the words of
/// the reports of the analyses and scenarios.
const LABELS: &[u8] = crate::catalog::packed!("labels");

/// The text in the locale's language; the Spanish one in Spanish (and for unknown labels).
pub fn label(es: &'static str) -> &'static str {
    let k = match ooxml::regional::current().language {
        Language::Es => return es,
        Language::En => 0,
        Language::Fr => 1,
        Language::De => 2,
        Language::It => 3,
        Language::Pt => 4,
        Language::PtBr => 5,
        Language::Ca => 6,
        Language::Gl => 7,
        Language::Eu => 8,
        Language::Nl => 9,
        Language::Pl => 10,
    };
    static ALL: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    let all = ALL.get_or_init(|| crate::catalog::unpacked(LABELS)).lines().find_map(|l| l.strip_prefix(es)?.strip_prefix('|'));
    all.and_then(|l| l.split('|').nth(k)).unwrap_or(es)
}
/// `Suma de Ventas`, `Sum of Ventas`, `Somme de Ventas`...
pub fn label_for(function: &'static str, field: &str) -> String {
    let f = label(function);
    let f = if f.ends_with("x.") || f.ends_with("n.") { f.trim_end_matches('.') } else { f };
    match ooxml::regional::current().language {
        Language::En => format!("{f} of {field}"),
        Language::De => format!("{f} von {field}"),
        Language::It => format!("{f} di {field}"),
        Language::Nl => format!("{f} van {field}"),
        Language::Pl => format!("{f} z {field}"),
        // The case endings of the field would depend on its name.
        Language::Eu => format!("{f} - {field}"),
        _ => format!("{f} de {field}"),
    }
}
/// How the total of something is called.
pub fn total() -> &'static str {
    match ooxml::regional::current().language {
        Language::De => "Ergebnis",
        Language::It => "Totale",
        Language::Nl => "Totaal",
        Language::Pl => "Suma",
        Language::Eu => "guztira",
        _ => "Total",
    }
}
/// Title of the total of a group: `Total Norte`, `Norte Total`, `Promedio Norte`...
pub fn subtotal(function: u8, group: &str) -> String {
    let l = ooxml::regional::current().language;
    let name = crate::subtotals::FUNCTIONS.iter().find(|x| x.0 == function && function != 9).map(|x| label(x.1));
    let word = name.unwrap_or(total());
    match l {
        Language::En | Language::De | Language::Pl | Language::Eu => format!("{group} {word}"),
        _ => format!("{word} {group}"),
    }
}
/// Title of the last row of all.
pub fn grand_total(function: u8) -> String {
    let t = label("Total general");
    match crate::subtotals::FUNCTIONS.iter().find(|x| x.0 == function && function != 9) {
        Some(f) => format!("{t} ({})", label(f.1)),
        None => t.into(),
    }
}

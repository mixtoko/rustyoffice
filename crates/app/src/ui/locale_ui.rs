//! What the interface draws differently in each language or locale: the letters on the
//! bold, italic and underline buttons, and the quick number formats of RustyCalc.
use super::*;
use crate::lang::Lang;
use ::ooxml::regional::{current, local_builtin, Regional};

/// N, K, S on the bold, italic and underline buttons: their initials in each language
/// (B I U in English, G I S in French, F K U in German…).
pub(super) fn format_letter(s: &'static str, a: Action) -> &'static str {
    let [b, i, u] = match crate::lang::lang() {
        Lang::Es => return s,
        Lang::En => ["B", "I", "U"],
        Lang::Fr => ["G", "I", "S"],
        Lang::De => ["F", "K", "U"],
        Lang::It => ["G", "C", "S"],
        Lang::Pt | Lang::PtBr => ["N", "I", "S"],
        Lang::Ca => ["N", "C", "S"],
        Lang::Gl => ["G", "C", "S"],
        Lang::Eu => ["L", "E", "A"],
        // As the other suites have them there.
        Lang::Nl | Lang::Pl => ["B", "I", "U"],
    };
    match a {
        Action::Bold => b,
        Action::Italic => i,
        Action::Underline => u,
        _ => s,
    }
}

/// Code of the quick format `i` (see `sheet::FORMATS`): currency and dates as the locale writes them.
pub(super) fn quick_format(i: usize) -> &'static str {
    use Regional::*;
    let i = i % sheet::FORMATS.len();
    let cv = current();
    match (i, cv.regional) {
        (3, EnUs | EnCa) => "\"$\"#,##0.00",
        (3, EnGb) => "\"£\"#,##0.00",
        (4, EnUs | EnCa) => "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)",
        // Currency and accounting as the locale's built-ins (symbol first or after).
        (3, r) => local_builtin(7, r).unwrap_or(sheet::FORMATS[3].1),
        (4, r) => local_builtin(44, r).unwrap_or(sheet::FORMATS[4].1),
        (6, _) => cv.short_date,
        (7, _) => cv.long_date,
        (8, _) if cv.twelve_hours() => "h:mm AM/PM",
        _ => sheet::FORMATS[i].1,
    }
}

/// Its name in the menu, with a sample drawn in the locale (the es-ES one is the table's).
pub(super) fn format_label(i: usize) -> String {
    let i = i % sheet::FORMATS.len();
    if current().regional == Regional::EsEs {
        return sheet::FORMATS[i].0.to_string();
    }
    let name = if i == 3 { "Moneda" } else { sheet::FORMATS[i].0.split("  ").next().unwrap_or("") };
    let sample = match i {
        1..=4 => 1234.5,
        5 => 0.125,
        6 | 7 => 46373.,
        8 => 14.5 / 24.,
        10 => 1234.5,
        11 => 0.5,
        _ => return crate::lang::tr(name).to_string(),
    };
    let m = ::ooxml::format::format_value(sample, quick_format(i), false).text;
    format!("{}  {}", crate::lang::tr(name), m.trim())
}

const DATES_DE: [&str; 10] = ["dd.mm.yyyy", "d.m.yy", "dd.mm.yy", "d. mmm yy", "d. mmm", "mmm yy", "d. mmmm yyyy", "dddd, d. mmmm yyyy", "yyyy-mm-dd", "dd.mm.yyyy hh:mm"];
/// French and Italian: day first, no "de" between the parts.
const DATES_FR: [&str; 10] = ["dd/mm/yyyy", "d/m/yy", "dd/mm/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "d mmmm yyyy", "dddd d mmmm yyyy", "yyyy-mm-dd", "dd/mm/yyyy hh:mm"];
const DATES_PL: [&str; 10] = ["dd.mm.yyyy", "d.m.yy", "dd.mm.yy", "d mmm yy", "d mmm", "mmm yy", "d mmmm yyyy", "dddd, d mmmm yyyy", "yyyy-mm-dd", "dd.mm.yyyy hh:mm"];
const DATES_NL: [&str; 10] = ["dd-mm-yyyy", "d-m-yy", "dd-mm-yy", "d-mmm-yy", "d-mmm", "mmm-yy", "d mmmm yyyy", "dddd d mmmm yyyy", "yyyy-mm-dd", "dd-mm-yyyy hh:mm"];
const DATES_EU: [&str; 10] = ["yyyy/mm/dd", "yy/m/d", "yy/mm/dd", "d-mmm-yy", "d-mmm", "mmm-yy", "yyyy\"(e)ko \"mmmm\"ren \"d\"(a)\"", "dddd, yyyy\"(e)ko \"mmmm\"ren \"d\"(a)\"", "yyyy-mm-dd", "yyyy/mm/dd hh:mm"];
const DATES_CA: [&str; 10] = ["yyyy-mm-dd", "m/d/yy", "mm/dd/yy", "d-mmm-yy", "d-mmm", "mmm-yy", "mmmm d, yyyy", "dddd, mmmm d, yyyy", "m/d/yyyy", "yyyy-mm-dd h:mm"];
const DATES_ISO: [&str; 10] = ["yyyy-mm-dd", "yy-mm-dd", "d/m/yyyy", "d-mmm-yy", "d-mmm", "mmm-yy", "d mmmm yyyy", "dddd, d mmmm yyyy", "dd/mm/yyyy", "yyyy-mm-dd hh:mm"];
/// The Format Cells date list for the locale: Spanish (also pt, ca, es-MX: "d de mmmm de yyyy"),
/// US or UK given by the dialog, the rest here.
pub(super) fn cell_dates(es: &'static [&'static str; 10], us: &'static [&'static str; 10], gb: &'static [&'static str; 10]) -> &'static [&'static str; 10] {
    use Regional::*;
    match current().regional {
        EnUs => us,
        EnGb | EnAu | EnIn => gb,
        EnCa => &DATES_CA,
        DeDe => &DATES_DE,
        FrFr | ItIt => &DATES_FR,
        EsEs | EsMx | PtPt | PtBr | CaEs | GlEs => es,
        EuEs => &DATES_EU,
        NlNl => &DATES_NL,
        PlPl => &DATES_PL,
        EnEu => match current().short_date {
            "dd.mm.yyyy" => &DATES_PL,
            "dd-mm-yyyy" => &DATES_NL,
            "yyyy-mm-dd" => &DATES_ISO,
            _ => gb,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::ooxml::regional::with_regional;

    #[test]
    fn letters_per_language() {
        for (l, want) in [(Lang::Es, "NKS"), (Lang::En, "BIU"), (Lang::Fr, "GIS"), (Lang::De, "FKU"), (Lang::It, "GCS"), (Lang::PtBr, "NIS"), (Lang::Ca, "NCS")] {
            crate::lang::set_global(l);
            let got: String = [(Action::Bold, "N"), (Action::Italic, "K"), (Action::Underline, "S")].iter().map(|(a, s)| format_letter(s, *a)).collect();
            assert_eq!(got, want, "{l:?}");
        }
        crate::lang::set_global(Lang::Es);
    }

    #[test]
    fn quick_formats_per_locale() {
        assert_eq!(quick_format(6), "dd/mm/yyyy");
        assert_eq!(with_regional(Regional::DeDe, || (quick_format(6), quick_format(7))), ("dd.mm.yyyy", "d. mmmm yyyy"));
        assert_eq!(with_regional(Regional::EnUs, || quick_format(6)), "m/d/yyyy");
        assert_eq!(with_regional(Regional::FrFr, || quick_format(3)), sheet::FORMATS[3].1);
        let br = with_regional(Regional::PtBr, || format_label(3));
        assert!(br.contains("R$") && br.contains("1.234,50"), "{br}");
        let fr = with_regional(Regional::FrFr, || format_label(1));
        assert!(fr.ends_with("1\u{a0}234,50"), "{fr}");
        let de = with_regional(Regional::DeDe, || format_label(7));
        assert!(de.ends_with("17. Dezember 2026"), "{de}");
    }
}

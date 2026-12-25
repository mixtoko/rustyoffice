//! Locale of the spreadsheet engine: how numbers, dates, booleans and formulas
//! are shown and typed. Files never change: they keep the canonical form
//! (English names, `.` decimal); only what is drawn and what is typed follows this.
//!
//! One process-wide choice, read with [`current`] (an atomic load), so nothing in a
//! hot loop looks anything up by name. Tests pick theirs per thread with [`set_for_thread`].
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Regional {
    EsEs,
    EnUs,
    EnGb,
    FrFr,
    DeDe,
    ItIt,
    PtPt,
    PtBr,
    CaEs,
    EsMx,
    EnAu,
    EnCa,
    EnIn,
    GlEs,
    EuEs,
    NlNl,
    PlPl,
    /// English names with the separators, dates and currency of the rest of Europe.
    EnEu,
}

/// Language of function names, booleans and error names (as LibreOffice shows them).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Language {
    Es,
    En,
    Fr,
    De,
    It,
    Pt,
    PtBr,
    Ca,
    Gl,
    Eu,
    Nl,
    Pl,
}

/// Everything that depends on the locale, decided once.
#[derive(Debug)]
pub struct Conventions {
    pub regional: Regional,
    /// BCP 47 tag, as the preferences file stores it.
    pub code: &'static str,
    pub decimal: char,
    pub thousands: char,
    /// Thousands grouped as in India: the last three digits, then by pairs (`12,34,567`).
    pub indian: bool,
    /// Between function arguments.
    pub separator: char,
    /// Between the columns of an inline array; rows always use `;`.
    pub column: char,
    /// Day before month in dates typed or shown with numbers.
    pub day_first: bool,
    /// What separates day, month and year in the short date (`/`, `.` in German).
    pub date_separator: char,
    pub months: [&'static str; 12],
    /// The months after a day, where they change (Polish "22 grudnia", but "grudzień").
    pub months_after_day: Option<[&'static str; 12]>,
    pub days: [&'static str; 7],
    /// `mmm` and `ddd`.
    pub months_short: [&'static str; 12],
    pub days_short: [&'static str; 7],
    pub true_word: &'static str,
    pub fake: &'static str,
    /// Error names, in the order of the engine's error codes
    /// (`#NULL!`, `#DIV/0!`, `#VALUE!`, `#REF!`, `#NAME?`, `#NUM!`, `#N/A`, `#SPILL!`, `#CALC!`).
    pub errors: [&'static str; 9],
    /// Currency symbol and whether it goes before the number.
    pub currency: &'static str,
    pub currency_first: bool,
    /// Function names, errors and messages in English.
    pub english: bool,
    /// Language of function names, booleans and errors.
    pub language: Language,
    /// Code of a date typed back into a cell (`dd/mm/yyyy` or `m/d/yyyy`).
    pub short_date: &'static str,
    /// The long date of the quick formats (`d" de "mmmm" de "yyyy`, `mmmm d, yyyy`).
    pub long_date: &'static str,
}

const MONTHS_ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DAYS_ES: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const ERRORS_EN: [&str; 9] = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!"];

pub static ES_ES: Conventions = Conventions {
    regional: Regional::EsEs,
    code: "es-ES",
    decimal: ',',
    thousands: '.',
    indian: false,
    separator: ';',
    column: '\\',
    day_first: true,
    date_separator: '/',
    months: MONTHS_ES,
    months_after_day: None,
    days: DAYS_ES,
    months_short: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    days_short: ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"],
    true_word: "VERDADERO",
    fake: "FALSO",
    errors: ["#¡NULO!", "#¡DIV/0!", "#¡VALOR!", "#¡REF!", "#¿NOMBRE?", "#¡NUM!", "#N/D", "#¡DESBORDAMIENTO!", "#¡CALC!"],
    currency: "€",
    currency_first: false,
    english: false,
    language: Language::Es,
    short_date: "dd/mm/yyyy",
    long_date: "d\" de \"mmmm\" de \"yyyy",
};
pub static EN_US: Conventions = Conventions {
    regional: Regional::EnUs,
    code: "en-US",
    decimal: '.',
    thousands: ',',
    indian: false,
    separator: ',',
    column: ',',
    day_first: false,
    date_separator: '/',
    months: MONTHS,
    months_after_day: None,
    days: DAYS,
    months_short: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    days_short: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
    true_word: "TRUE",
    fake: "FALSE",
    errors: ERRORS_EN,
    currency: "$",
    currency_first: true,
    english: true,
    language: Language::En,
    short_date: "m/d/yyyy",
    long_date: "mmmm d, yyyy",
};
pub static EN_GB: Conventions = Conventions {
    regional: Regional::EnGb,
    code: "en-GB",
    day_first: true,
    currency: "£",
    short_date: "dd/mm/yyyy",
    long_date: "d mmmm yyyy",
    ..EN_US
};
pub static EN_AU: Conventions = Conventions { regional: Regional::EnAu, code: "en-AU", currency: "$", ..EN_GB };
/// Canada writes ISO dates; typed numeric dates are read month first, as in the US.
pub static EN_CA: Conventions = Conventions { regional: Regional::EnCa, code: "en-CA", short_date: "yyyy-mm-dd", long_date: "mmmm d, yyyy", ..EN_US };
/// India: the rupee before the number, and lakhs and crores.
pub static EN_IN: Conventions = Conventions { regional: Regional::EnIn, code: "en-IN", indian: true, currency: "₹", ..EN_GB };
/// Mexico: Spanish names with a decimal point, so arguments are separated by commas.
pub static ES_MX: Conventions = Conventions {
    regional: Regional::EsMx,
    code: "es-MX",
    decimal: '.',
    thousands: ',',
    separator: ',',
    column: ',',
    currency: "$",
    currency_first: true,
    ..ES_ES
};
pub static FR_FR: Conventions = Conventions {
    regional: Regional::FrFr,
    code: "fr-FR",
    // A no-break space, as LibreOffice groups French thousands; a plain space is read too.
    thousands: '\u{a0}',
    months: ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    days: ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
    months_short: ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
    days_short: ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."],
    true_word: "VRAI",
    fake: "FAUX",
    errors: ["#NULL !", "#DIV/0 !", "#VALEUR !", "#REF !", "#NOM ?", "#NUM !", "#N/D", "#SPILL!", "#CALC!"],
    language: Language::Fr,
    long_date: "d mmmm yyyy",
    ..ES_ES
};
pub static DE_DE: Conventions = Conventions {
    regional: Regional::DeDe,
    code: "de-DE",
    date_separator: '.',
    months: ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    days: ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
    months_short: ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"],
    days_short: ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"],
    true_word: "WAHR",
    fake: "FALSCH",
    errors: ["#NULL!", "#DIV/0!", "#WERT!", "#BEZUG!", "#NAME?", "#ZAHL!", "#NV", "#ÜBERLAUF!", "#CALC!"],
    language: Language::De,
    short_date: "dd.mm.yyyy",
    long_date: "d. mmmm yyyy",
    ..ES_ES
};
pub static IT_IT: Conventions = Conventions {
    regional: Regional::ItIt,
    code: "it-IT",
    months: ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
    days: ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"],
    months_short: ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
    days_short: ["dom", "lun", "mar", "mer", "gio", "ven", "sab"],
    true_word: "VERO",
    fake: "FALSO",
    errors: ["#NULL!", "#DIV/0!", "#VALORE!", "#RIF!", "#NOME?", "#NUM!", "#N/D", "#ESPANSIONE!", "#CALC!"],
    language: Language::It,
    long_date: "d mmmm yyyy",
    ..ES_ES
};
const MONTHS_PT: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
const DAYS_PT: [&str; 7] = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];
pub static PT_PT: Conventions = Conventions {
    regional: Regional::PtPt,
    code: "pt-PT",
    thousands: '\u{a0}',
    months: MONTHS_PT,
    days: DAYS_PT,
    months_short: ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
    days_short: ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"],
    true_word: "VERDADEIRO",
    fake: "FALSO",
    errors: ["#NULO!", "#DIV/0!", "#VALOR!", "#REF!", "#NOME?", "#NUM!", "#N/D", "#SPILL!", "#CALC!"],
    language: Language::Pt,
    ..ES_ES
};
pub static PT_BR: Conventions = Conventions {
    regional: Regional::PtBr,
    code: "pt-BR",
    thousands: '.',
    errors: ["#NULO!", "#DIV/0!", "#VALOR!", "#REF!", "#NOME?", "#NÚM!", "#N/DISP", "#DERRAME!", "#CALC!"],
    currency: "R$",
    currency_first: true,
    language: Language::PtBr,
    ..PT_PT
};
pub static CA_ES: Conventions = Conventions {
    regional: Regional::CaEs,
    code: "ca-ES",
    months: ["gener", "febrer", "març", "abril", "maig", "juny", "juliol", "agost", "setembre", "octubre", "novembre", "desembre"],
    days: ["diumenge", "dilluns", "dimarts", "dimecres", "dijous", "divendres", "dissabte"],
    months_short: ["gen", "feb", "mar", "abr", "mai", "jun", "jul", "ago", "set", "oct", "nov", "des"],
    days_short: ["dg", "dl", "dt", "dc", "dj", "dv", "ds"],
    true_word: "CERT",
    fake: "FALS",
    errors: ["#NUL!", "#DIV/0!", "#VALOR!", "#REF!", "#NOM?", "#NUM!", "#N/D", "#DESBORDAMENT!", "#CALC!"],
    language: Language::Ca,
    ..ES_ES
};

pub static GL_ES: Conventions = Conventions {
    regional: Regional::GlEs,
    code: "gl-ES",
    months: ["xaneiro", "febreiro", "marzo", "abril", "maio", "xuño", "xullo", "agosto", "setembro", "outubro", "novembro", "decembro"],
    days: ["domingo", "luns", "martes", "mércores", "xoves", "venres", "sábado"],
    months_short: ["xan", "feb", "mar", "abr", "mai", "xuñ", "xul", "ago", "set", "out", "nov", "dec"],
    days_short: ["dom", "lun", "mar", "mér", "xov", "ven", "sáb"],
    true_word: "VERDADEIRO",
    fake: "FALSO",
    errors: ["#NULL!", "#DIV/0!", "#VALOR!", "#REF!", "#NOME?", "#NUM!", "#N/D", "#DERRAMAR!", "#CALC!"],
    language: Language::Gl,
    ..ES_ES
};
/// The names of functions are the English ones but for one, as in LibreOffice; the Spanish ones
/// are understood too. Year first when shown (`2026/12/22`); typed dates without the year are still day first.
pub static EU_ES: Conventions = Conventions {
    regional: Regional::EuEs,
    code: "eu-ES",
    months: ["urtarrila", "otsaila", "martxoa", "apirila", "maiatza", "ekaina", "uztaila", "abuztua", "iraila", "urria", "azaroa", "abendua"],
    days: ["igandea", "astelehena", "asteartea", "asteazkena", "osteguna", "ostirala", "larunbata"],
    months_short: ["urt.", "ots.", "mar.", "api.", "mai.", "eka.", "uzt.", "abu.", "ira.", "urr.", "aza.", "abe."],
    days_short: ["ig.", "al.", "ar.", "az.", "og.", "or.", "lr."],
    short_date: "yyyy/mm/dd",
    true_word: "TRUE",
    fake: "FALSE",
    errors: ["#NULUA!", "#DIV/0!", "#BALIOA!", "#ERREF!", "#IZENA?", "#ZBKIA!", "#E/E", "#SPILL!", "#CALC!"],
    language: Language::Eu,
    long_date: "yyyy\"(e)ko \"mmmm\"ren \"d\"(a)\"",
    ..ES_ES
};
pub static NL_NL: Conventions = Conventions {
    regional: Regional::NlNl,
    code: "nl-NL",
    decimal: ',',
    thousands: '.',
    separator: ';',
    column: '\\',
    day_first: true,
    date_separator: '-',
    months: ["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    days: ["zondag", "maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag"],
    months_short: ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"],
    days_short: ["zo", "ma", "di", "wo", "do", "vr", "za"],
    true_word: "WAAR",
    fake: "ONWAAR",
    errors: ["#LEEG!", "#DELING.DOOR.0!", "#WAARDE!", "#VERW!", "#NAAM?", "#GETAL!", "#N/B", "#OVERLOPEN!", "#CALC!"],
    english: false,
    language: Language::Nl,
    currency: "€",
    short_date: "dd-mm-yyyy",
    long_date: "d mmmm yyyy",
    ..EN_US
};
pub static PL_PL: Conventions = Conventions {
    regional: Regional::PlPl,
    code: "pl-PL",
    thousands: '\u{a0}',
    date_separator: '.',
    months: ["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"],
    months_after_day: Some(["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"]),
    days: ["niedziela", "poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota"],
    months_short: ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"],
    days_short: ["niedz.", "pon.", "wt.", "śr.", "czw.", "pt.", "sob."],
    true_word: "PRAWDA",
    fake: "FAŁSZ",
    errors: ["#ZERO!", "#DZIEL/0!", "#ARG!", "#ADR!", "#NAZWA?", "#LICZBA!", "#N/D", "#ROZLANIE!", "#CALC!"],
    language: Language::Pl,
    currency: "zł",
    currency_first: false,
    short_date: "dd.mm.yyyy",
    ..NL_NL
};

impl Conventions {
    /// The name of a month (0 to 11), alone or after the number of its day.
    pub fn month_name(&self, i: usize, after_day: bool) -> &'static str {
        match &self.months_after_day {
            Some(m) if after_day => m[i % 12],
            _ => self.months[i % 12],
        }
    }
    /// Whether people write the time with AM and PM there.
    pub fn twelve_hours(&self) -> bool {
        matches!(self.regional, Regional::EnUs | Regional::EnCa | Regional::EnAu | Regional::EnIn)
    }
    /// Whether a thousands separator goes after the digit with `right` digits to its right.
    pub fn separates(&self, right: usize) -> bool {
        separates(right, self.indian)
    }
}
/// As [`Conventions::separates`], in threes or as in India.
pub fn separates(right: usize, indian: bool) -> bool {
    if indian { right >= 3 && right % 2 == 1 } else { right > 0 && right.is_multiple_of(3) }
}

impl Regional {
    pub const ALL: [Regional; 18] = [
        Regional::EsEs,
        Regional::EnUs,
        Regional::EnGb,
        Regional::FrFr,
        Regional::DeDe,
        Regional::ItIt,
        Regional::PtPt,
        Regional::PtBr,
        Regional::CaEs,
        Regional::EsMx,
        Regional::EnAu,
        Regional::EnCa,
        Regional::EnIn,
        Regional::GlEs,
        Regional::EuEs,
        Regional::NlNl,
        Regional::PlPl,
        Regional::EnEu,
    ];
    pub fn conventions(self) -> &'static Conventions {
        match self {
            Regional::EsEs => &ES_ES,
            Regional::EnUs => &EN_US,
            Regional::EnGb => &EN_GB,
            Regional::FrFr => &FR_FR,
            Regional::DeDe => &DE_DE,
            Regional::ItIt => &IT_IT,
            Regional::PtPt => &PT_PT,
            Regional::PtBr => &PT_BR,
            Regional::CaEs => &CA_ES,
            Regional::EsMx => &ES_MX,
            Regional::EnAu => &EN_AU,
            Regional::EnCa => &EN_CA,
            Regional::EnIn => &EN_IN,
            Regional::GlEs => &GL_ES,
            Regional::EuEs => &EU_ES,
            Regional::NlNl => &NL_NL,
            Regional::PlPl => &PL_PL,
            Regional::EnEu => &europe().conventions,
        }
    }
    /// `es-ES`, `en_US.UTF-8`, `fr-BE`, `ca_ES@valencia`, `pt-BR`... Each language gets its
    /// closest locale: other Spanish-speaking regions es-ES (es-MX for Mexico), English ones
    /// en-US unless they write dates day first, French, German and Italian ones their
    /// country's, Portuguese pt-PT (pt-BR for Brazil).
    pub fn from_code(s: &str) -> Option<Regional> {
        let s = s.trim();
        let mut p = s.split(|c: char| matches!(c, '-' | '_' | '.' | '@'));
        let language = p.next()?.to_ascii_lowercase();
        let country = p.next().unwrap_or("").to_ascii_uppercase();
        match language.as_str() {
            "es" | "spa" => Some(if country == "MX" { Regional::EsMx } else { Regional::EsEs }),
            "en" | "eng" => Some(match country.as_str() {
                "GB" | "IE" | "ZA" => Regional::EnGb,
                "AU" | "NZ" => Regional::EnAu,
                "CA" => Regional::EnCa,
                "IN" => Regional::EnIn,
                "150" => Regional::EnEu,
                _ => Regional::EnUs,
            }),
            "fr" | "fra" | "fre" => Some(Regional::FrFr),
            "de" | "deu" | "ger" => Some(Regional::DeDe),
            "it" | "ita" => Some(Regional::ItIt),
            "pt" | "por" => Some(if country == "BR" { Regional::PtBr } else { Regional::PtPt }),
            // Valencian (`ca-ES-valencia`, `ca_ES@valencia`) writes numbers and dates alike.
            "ca" | "cat" | "va" => Some(Regional::CaEs),
            "gl" | "glg" => Some(Regional::GlEs),
            "eu" | "eus" | "baq" => Some(Regional::EuEs),
            "nl" | "nld" | "dut" => Some(Regional::NlNl),
            "pl" | "pol" => Some(Regional::PlPl),
            _ => None,
        }
    }
    fn byte(self) -> u8 {
        self as u8 + 1
    }
}

/// How a country without its own [`Regional`] writes: languages, country, thousands, date and currency.
type Row = (&'static [&'static str], &'static str, char, &'static str, &'static str);
const NBSP: char = '\u{a0}';
#[rustfmt::skip]
const EUROPE: [Row; 32] = [
    (&["sv"], "SE", NBSP, "yyyy-mm-dd", "kr"),
    (&["da"], "DK", '.', "dd-mm-yyyy", "kr."),
    (&["nb", "nn", "no"], "NO", NBSP, "dd.mm.yyyy", "kr"),
    (&["fi"], "FI", NBSP, "dd.mm.yyyy", "€"),
    (&["is"], "IS", '.', "dd.mm.yyyy", "kr."),
    (&["cs"], "CZ", NBSP, "dd.mm.yyyy", "Kč"),
    (&["sk"], "SK", NBSP, "dd.mm.yyyy", "€"),
    (&["hu"], "HU", NBSP, "yyyy-mm-dd", "Ft"),
    (&["ro"], "RO", '.', "dd.mm.yyyy", "lei"),
    (&["bg"], "BG", NBSP, "dd.mm.yyyy", "€"),
    (&["ru"], "RU", NBSP, "dd.mm.yyyy", "₽"),
    (&["uk"], "UA", NBSP, "dd.mm.yyyy", "₴"),
    (&["be"], "BY", NBSP, "dd.mm.yyyy", "Br"),
    (&["tr"], "TR", '.', "dd.mm.yyyy", "₺"),
    (&["el"], "GR", '.', "dd/mm/yyyy", "€"),
    (&["hr"], "HR", '.', "dd.mm.yyyy", "€"),
    (&["sl"], "SI", '.', "dd.mm.yyyy", "€"),
    (&["sr"], "RS", '.', "dd.mm.yyyy", "RSD"),
    (&["bs"], "BA", '.', "dd.mm.yyyy", "KM"),
    (&["mk"], "MK", '.', "dd.mm.yyyy", "den."),
    (&["sq"], "AL", NBSP, "dd.mm.yyyy", "L"),
    (&["lt"], "LT", NBSP, "yyyy-mm-dd", "€"),
    (&["lv"], "LV", NBSP, "dd.mm.yyyy", "€"),
    (&["et"], "EE", NBSP, "dd.mm.yyyy", "€"),
    (&["de"], "DE", '.', "dd.mm.yyyy", "€"),
    (&[], "AT", '.', "dd.mm.yyyy", "€"),
    (&["fr"], "FR", NBSP, "dd/mm/yyyy", "€"),
    (&["it"], "IT", '.', "dd/mm/yyyy", "€"),
    (&["es", "ca", "gl", "eu"], "ES", '.', "dd/mm/yyyy", "€"),
    (&["pt"], "PT", NBSP, "dd/mm/yyyy", "€"),
    (&["nl"], "NL", '.', "dd-mm-yyyy", "€"),
    (&["pl"], "PL", NBSP, "dd.mm.yyyy", "zł"),
];
struct Europe {
    conventions: Conventions,
    /// The built-in formats that depend on them.
    builtins: [(u32, String); 8],
}
static EUROPE_IN_USE: OnceLock<Europe> = OnceLock::new();
fn europe() -> &'static Europe {
    EUROPE_IN_USE.get_or_init(|| written_in(&(&[], "", '.', "dd/mm/yyyy", "€")))
}
fn written_in(&(_, _, thousands, short_date, currency): &Row) -> Europe {
    let date_separator = short_date.chars().find(|c| !c.is_ascii_alphabetic()).unwrap_or('/');
    let conventions = Conventions { regional: Regional::EnEu, code: "en-150", decimal: ',', thousands, separator: ';', column: '\\', date_separator, currency, currency_first: false, short_date, ..EN_GB };
    let money = |n: &str, red: &str| format!("{n}\\ \"{currency}\";{red}\\-{n}\\ \"{currency}\"");
    let accounts = |n: &str, dash: &str| format!("_-* {n}\\ \"{currency}\"_-;\\-* {n}\\ \"{currency}\"_-;_-* {dash}\\ \"{currency}\"_-;_-@_-");
    let (whole, cents) = ("#,##0", "#,##0.00");
    let builtins = [
        (5, money(whole, "")),
        (6, money(whole, "[Red]")),
        (7, money(cents, "")),
        (8, money(cents, "[Red]")),
        (14, short_date.to_string()),
        (22, format!("{short_date} hh:mm")),
        (42, accounts(whole, "\"-\"")),
        (44, accounts(cents, "\"-\"??")),
    ];
    Europe { conventions, builtins }
}
/// Whether numbers have a decimal comma in a system locale (`sv_SE.UTF-8`, `en_DK`) whose names
/// are to be in English. [`Regional::EnEu`] is then as that country writes, if nobody has used it yet.
pub fn europe_as(code: &str) -> bool {
    let mut p = code.trim().split(['-', '_', '.', '@']);
    let (language, country) = (p.next().unwrap_or("").to_ascii_lowercase(), p.next().unwrap_or("").to_ascii_uppercase());
    let own = |r: &&Row| r.0.contains(&&*language) && r.1 == country;
    // Another language of the country («sv_FI»), or English in it («en_DK»).
    let there = |r: &&Row| r.1 == country && (language == "en" || EUROPE.iter().any(|x| x.0.contains(&&*language)));
    // Swiss and Mexican numbers have a point.
    let elsewhere = |r: &&Row| r.0.contains(&&*language) && matches!(country.as_str(), "" | "AR" | "BE" | "BR" | "CL" | "CO" | "CY" | "LU" | "MD" | "ME" | "UY" | "XK");
    let Some(row) = EUROPE.iter().find(own).or_else(|| EUROPE.iter().find(there)).or_else(|| EUROPE.iter().find(elsewhere)) else { return false };
    let _ = EUROPE_IN_USE.set(written_in(row));
    true
}

/// 0: not chosen, Spanish (what the engine always did).
static GLOBAL: AtomicU8 = AtomicU8::new(0);
thread_local! {
    static THREAD_LOCALE: Cell<u8> = const { Cell::new(0) };
}

/// The conventions in force on this thread.
#[inline]
pub fn current() -> &'static Conventions {
    let h = THREAD_LOCALE.with(Cell::get);
    let b = if h != 0 { h } else { GLOBAL.load(Relaxed) };
    match Regional::ALL.get((b as usize).wrapping_sub(1)) {
        Some(r) => r.conventions(),
        None => &ES_ES,
    }
}
/// For the whole process: what the app decides at start and on Preferences.
pub fn set_global(r: Regional) {
    GLOBAL.store(r.byte(), Relaxed);
}
/// Only for this thread (tests run in parallel); `None` follows the process again.
pub fn set_for_thread(r: Option<Regional>) {
    THREAD_LOCALE.with(|c| c.set(r.map_or(0, Regional::byte)));
}
/// What runs `f` with other conventions on this thread, then puts back the old ones.
pub fn with_regional<T>(r: Regional, f: impl FnOnce() -> T) -> T {
    let before = THREAD_LOCALE.with(Cell::get);
    set_for_thread(Some(r));
    let x = f();
    THREAD_LOCALE.with(|c| c.set(before));
    x
}
pub fn selected() -> Regional {
    current().regional
}

/// Built-in number formats that Excel draws with the system locale (short date, currency…),
/// as the locale writes them. `None`: the same in every locale.
pub fn local_builtin(id: u32, r: Regional) -> Option<&'static str> {
    match r {
        Regional::EsEs | Regional::FrFr | Regional::ItIt | Regional::PtPt | Regional::CaEs | Regional::GlEs => None,
        Regional::EuEs => Some(match id {
            14 => "yyyy/mm/dd",
            22 => "yyyy/mm/dd hh:mm",
            _ => return None,
        }),
        Regional::NlNl => Some(match id {
            5 => "\"€\" #,##0;\"€\" \\-#,##0",
            6 => "\"€\" #,##0;[Red]\"€\" \\-#,##0",
            7 => "\"€\" #,##0.00;\"€\" \\-#,##0.00",
            8 => "\"€\" #,##0.00;[Red]\"€\" \\-#,##0.00",
            14 => "dd-mm-yyyy",
            22 => "dd-mm-yyyy hh:mm",
            42 => "_ \"€\" * #,##0_ ;_ \"€\" * \\-#,##0_ ;_ \"€\" * \"-\"_ ;_ @_ ",
            44 => "_ \"€\" * #,##0.00_ ;_ \"€\" * \\-#,##0.00_ ;_ \"€\" * \"-\"??_ ;_ @_ ",
            _ => return None,
        }),
        Regional::PlPl => Some(match id {
            5 => "#,##0\\ \"zł\";\\-#,##0\\ \"zł\"",
            6 => "#,##0\\ \"zł\";[Red]\\-#,##0\\ \"zł\"",
            7 => "#,##0.00\\ \"zł\";\\-#,##0.00\\ \"zł\"",
            8 => "#,##0.00\\ \"zł\";[Red]\\-#,##0.00\\ \"zł\"",
            14 => "dd.mm.yyyy",
            22 => "dd.mm.yyyy hh:mm",
            42 => "_-* #,##0\\ \"zł\"_-;\\-* #,##0\\ \"zł\"_-;_-* \"-\"\\ \"zł\"_-;_-@_-",
            44 => "_-* #,##0.00\\ \"zł\"_-;\\-* #,##0.00\\ \"zł\"_-;_-* \"-\"??\\ \"zł\"_-;_-@_-",
            _ => return None,
        }),
        Regional::DeDe => Some(match id {
            14 => "dd.mm.yyyy",
            15 => "dd. mmm yy",
            16 => "dd. mmm",
            17 => "mmm yy",
            22 => "dd.mm.yyyy hh:mm",
            _ => return None,
        }),
        Regional::EnCa if matches!(id, 14 | 22) => Some(if id == 14 { "yyyy-mm-dd" } else { "yyyy-mm-dd h:mm" }),
        Regional::EnUs | Regional::EnCa => Some(match id {
            5 => "\"$\"#,##0_);\\(\"$\"#,##0\\)",
            6 => "\"$\"#,##0_);[Red]\\(\"$\"#,##0\\)",
            7 => "\"$\"#,##0.00_);\\(\"$\"#,##0.00\\)",
            8 => "\"$\"#,##0.00_);[Red]\\(\"$\"#,##0.00\\)",
            14 => "m/d/yyyy",
            15 => "d-mmm-yy",
            16 => "d-mmm",
            22 => "m/d/yyyy h:mm",
            37 => "#,##0_);\\(#,##0\\)",
            38 => "#,##0_);[Red]\\(#,##0\\)",
            39 => "#,##0.00_);\\(#,##0.00\\)",
            40 => "#,##0.00_);[Red]\\(#,##0.00\\)",
            41 => "_(* #,##0_);_(* \\(#,##0\\);_(* \"-\"_);_(@_)",
            42 => "_(\"$\"* #,##0_);_(\"$\"* \\(#,##0\\);_(\"$\"* \"-\"_);_(@_)",
            43 => "_(* #,##0.00_);_(* \\(#,##0.00\\);_(* \"-\"??_);_(@_)",
            44 => "_(\"$\"* #,##0.00_);_(\"$\"* \\(#,##0.00\\);_(\"$\"* \"-\"??_);_(@_)",
            _ => return None,
        }),
        // Symbol first, a minus before it, day-first dates: as en-GB with another symbol.
        Regional::EnAu | Regional::EsMx => Some(match id {
            5 => "\"$\"#,##0;\\-\"$\"#,##0",
            6 => "\"$\"#,##0;[Red]\\-\"$\"#,##0",
            7 => "\"$\"#,##0.00;\\-\"$\"#,##0.00",
            8 => "\"$\"#,##0.00;[Red]\\-\"$\"#,##0.00",
            42 => "_-\"$\"* #,##0_-;\\-\"$\"* #,##0_-;_-\"$\"* \"-\"_-;_-@_-",
            44 => "_-\"$\"* #,##0.00_-;\\-\"$\"* #,##0.00_-;_-\"$\"* \"-\"??_-;_-@_-",
            _ => return None,
        }),
        Regional::EnIn => Some(match id {
            5 => "\"₹\"#,##0;\\-\"₹\"#,##0",
            6 => "\"₹\"#,##0;[Red]\\-\"₹\"#,##0",
            7 => "\"₹\"#,##0.00;\\-\"₹\"#,##0.00",
            8 => "\"₹\"#,##0.00;[Red]\\-\"₹\"#,##0.00",
            42 => "_-\"₹\"* #,##0_-;\\-\"₹\"* #,##0_-;_-\"₹\"* \"-\"_-;_-@_-",
            44 => "_-\"₹\"* #,##0.00_-;\\-\"₹\"* #,##0.00_-;_-\"₹\"* \"-\"??_-;_-@_-",
            _ => return None,
        }),
        Regional::PtBr => Some(match id {
            5 => "\"R$\" #,##0;\\-\"R$\" #,##0",
            6 => "\"R$\" #,##0;[Red]\\-\"R$\" #,##0",
            7 => "\"R$\" #,##0.00;\\-\"R$\" #,##0.00",
            8 => "\"R$\" #,##0.00;[Red]\\-\"R$\" #,##0.00",
            42 => "_-\"R$\" * #,##0_-;\\-\"R$\" * #,##0_-;_-\"R$\" * \"-\"_-;_-@_-",
            44 => "_-\"R$\" * #,##0.00_-;\\-\"R$\" * #,##0.00_-;_-\"R$\" * \"-\"??_-;_-@_-",
            _ => return None,
        }),
        Regional::EnEu => europe().builtins.iter().find(|x| x.0 == id).map(|x| x.1.as_str()),
        Regional::EnGb => Some(match id {
            5 => "\"£\"#,##0;\\-\"£\"#,##0",
            6 => "\"£\"#,##0;[Red]\\-\"£\"#,##0",
            7 => "\"£\"#,##0.00;\\-\"£\"#,##0.00",
            8 => "\"£\"#,##0.00;[Red]\\-\"£\"#,##0.00",
            14 => "dd/mm/yyyy",
            15 => "dd-mmm-yy",
            16 => "dd-mmm",
            22 => "dd/mm/yyyy hh:mm",
            42 => "_-\"£\"* #,##0_-;\\-\"£\"* #,##0_-;_-\"£\"* \"-\"_-;_-@_-",
            44 => "_-\"£\"* #,##0.00_-;\\-\"£\"* #,##0.00_-;_-\"£\"* \"-\"??_-;_-@_-",
            _ => return None,
        }),
    }
}
/// Ids whose drawing depends on the locale.
pub fn depends(id: u32) -> bool {
    matches!(id, 5..=8 | 14..=17 | 22 | 37..=44)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes() {
        assert_eq!(Regional::from_code("es_ES.UTF-8"), Some(Regional::EsEs));
        assert_eq!(Regional::from_code("es-MX"), Some(Regional::EsMx));
        assert_eq!(Regional::from_code("es_AR.UTF-8"), Some(Regional::EsEs));
        assert_eq!(Regional::from_code("fr_BE.UTF-8"), Some(Regional::FrFr));
        assert_eq!(Regional::from_code("de-CH"), Some(Regional::DeDe));
        assert_eq!(Regional::from_code("pt_BR.UTF-8"), Some(Regional::PtBr));
        assert_eq!(Regional::from_code("pt"), Some(Regional::PtPt));
        assert_eq!(Regional::from_code("ca_ES@valencia"), Some(Regional::CaEs));
        assert_eq!(Regional::from_code("en_NZ"), Some(Regional::EnAu));
        assert_eq!(Regional::from_code("en-IN"), Some(Regional::EnIn));
        assert_eq!(Regional::from_code("en_US.UTF-8"), Some(Regional::EnUs));
        assert_eq!(Regional::from_code("en-GB"), Some(Regional::EnGb));
        assert_eq!(Regional::from_code("en"), Some(Regional::EnUs));
        assert_eq!((Regional::from_code("gl_ES.UTF-8"), Regional::from_code("eu")), (Some(Regional::GlEs), Some(Regional::EuEs)));
        assert_eq!((Regional::from_code("nl_BE"), Regional::from_code("pl_PL.UTF-8")), (Some(Regional::NlNl), Some(Regional::PlPl)));
        assert_eq!((Regional::from_code("ja_JP"), Regional::from_code("")), (None, None));
        for r in Regional::ALL {
            assert_eq!(Regional::from_code(r.conventions().code), Some(r));
            assert_eq!(with_regional(r, selected), r);
        }
    }
    /// Every locale: a comma decimal separates arguments with `;`, a point with `,`;
    /// separators differ; every list is full; codes are distinct.
    #[test]
    fn coherent_tables() {
        let mut codes = std::collections::HashSet::new();
        for r in Regional::ALL {
            let c = r.conventions();
            assert_eq!(c.regional, r);
            assert!(codes.insert(c.code));
            assert_eq!(c.separator, if c.decimal == ',' { ';' } else { ',' }, "{r:?}");
            assert_ne!(c.decimal, c.thousands, "{r:?}");
            assert!(c.months.iter().chain(&c.days).chain(&c.months_short).chain(&c.days_short).all(|m| !m.is_empty()), "{r:?}");
            assert!(c.errors.iter().all(|e| e.starts_with('#')), "{r:?}");
            assert_eq!(c.english, c.language == Language::En, "{r:?}");
        }
    }
    #[test]
    fn as_each_country_writes() {
        let row = |s: &str| europe_as(s);
        assert!(row("sv_SE.UTF-8") && row("en_DK.UTF-8") && row("sv_FI") && row("de_AT") && row("cs") && row("nl_BE"));
        assert!(!row("en_US.UTF-8") && !row("ja_JP") && !row("de_CH") && !row("es_MX") && !row("C") && !row("ar_EG") && !row("he_IL") && !row(""));
        let e = written_in(EUROPE.iter().find(|r| r.1 == "SE").unwrap());
        assert_eq!((e.conventions.decimal, e.conventions.separator, e.conventions.currency, e.conventions.date_separator), (',', ';', "kr", '-'));
        assert_eq!((e.conventions.months[0], e.conventions.true_word), ("January", "TRUE"));
        assert_eq!((&*e.builtins[2].1, &*e.builtins[5].1), ("#,##0.00\\ \"kr\";\\-#,##0.00\\ \"kr\"", "yyyy-mm-dd hh:mm"));
    }
    #[test]
    fn per_thread() {
        assert_eq!(selected(), Regional::EsEs);
        with_regional(Regional::EnUs, || {
            assert_eq!(current().decimal, '.');
            with_regional(Regional::EnGb, || assert_eq!(current().currency, "£"));
            assert_eq!(selected(), Regional::EnUs);
        });
        assert_eq!(selected(), Regional::EsEs);
        // Another thread does not see this one's choice.
        set_for_thread(Some(Regional::EnUs));
        assert_eq!(std::thread::spawn(selected).join().unwrap(), Regional::EsEs);
        set_for_thread(None);
    }
}

//! Locale of the spreadsheet engine: how numbers, dates, booleans and formulas
//! are shown and typed. Files never change: they keep the canonical form
//! (English names, `.` decimal); only what is drawn and what is typed follows this.
//!
//! One process-wide choice, read with [`current`] (an atomic load), so nothing in a
//! hot loop looks anything up by name. Tests pick theirs per thread with [`set_for_thread`].
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Regional {
    EsEs,
    EnUs,
    EnGb,
}

/// Everything that depends on the locale, decided once.
#[derive(Debug)]
pub struct Conventions {
    pub regional: Regional,
    /// BCP 47 tag, as the preferences file stores it.
    pub code: &'static str,
    pub decimal: char,
    pub thousands: char,
    /// Between function arguments.
    pub separator: char,
    /// Between the columns of an inline array; rows always use `;`.
    pub column: char,
    /// Day before month in dates typed or shown with numbers.
    pub day_first: bool,
    pub months: [&'static str; 12],
    pub days: [&'static str; 7],
    pub true_word: &'static str,
    pub fake: &'static str,
    /// Currency symbol and whether it goes before the number.
    pub currency: &'static str,
    pub currency_first: bool,
    /// Function names, errors and messages in English.
    pub english: bool,
    /// Code of a date typed back into a cell (`dd/mm/yyyy` or `m/d/yyyy`).
    pub short_date: &'static str,
}

const MONTHS_ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DAYS_ES: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

pub static ES_ES: Conventions = Conventions {
    regional: Regional::EsEs,
    code: "es-ES",
    decimal: ',',
    thousands: '.',
    separator: ';',
    column: '\\',
    day_first: true,
    months: MONTHS_ES,
    days: DAYS_ES,
    true_word: "VERDADERO",
    fake: "FALSO",
    currency: "€",
    currency_first: false,
    english: false,
    short_date: "dd/mm/yyyy",
};
pub static EN_US: Conventions = Conventions {
    regional: Regional::EnUs,
    code: "en-US",
    decimal: '.',
    thousands: ',',
    separator: ',',
    column: ',',
    day_first: false,
    months: MONTHS,
    days: DAYS,
    true_word: "TRUE",
    fake: "FALSE",
    currency: "$",
    currency_first: true,
    english: true,
    short_date: "m/d/yyyy",
};
pub static EN_GB: Conventions = Conventions {
    regional: Regional::EnGb,
    code: "en-GB",
    day_first: true,
    currency: "£",
    short_date: "dd/mm/yyyy",
    ..EN_US
};

impl Regional {
    pub const ALL: [Regional; 3] = [Regional::EsEs, Regional::EnUs, Regional::EnGb];
    pub fn conventions(self) -> &'static Conventions {
        match self {
            Regional::EsEs => &ES_ES,
            Regional::EnUs => &EN_US,
            Regional::EnGb => &EN_GB,
        }
    }
    /// `es-ES`, `en_US.UTF-8`, `en-GB`, `es`... Other Spanish-speaking regions get es-ES;
    /// English ones get en-US unless they write dates day first, like the UK.
    pub fn from_code(s: &str) -> Option<Regional> {
        let s = s.trim();
        let mut p = s.split(|c: char| matches!(c, '-' | '_' | '.' | '@'));
        let language = p.next()?.to_ascii_lowercase();
        let country = p.next().unwrap_or("").to_ascii_uppercase();
        match language.as_str() {
            "es" | "spa" => Some(Regional::EsEs),
            "en" | "eng" => Some(match country.as_str() {
                "GB" | "IE" | "AU" | "NZ" | "IN" | "ZA" => Regional::EnGb,
                _ => Regional::EnUs,
            }),
            _ => None,
        }
    }
    fn byte(self) -> u8 {
        self as u8 + 1
    }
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
    match b {
        2 => &EN_US,
        3 => &EN_GB,
        _ => &ES_ES,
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
pub(crate) fn local_builtin(id: u32, r: Regional) -> Option<&'static str> {
    match r {
        Regional::EsEs => None,
        Regional::EnUs => Some(match id {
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
pub(crate) fn depends(id: u32) -> bool {
    matches!(id, 5..=8 | 14..=16 | 22 | 37..=44)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes() {
        assert_eq!(Regional::from_code("es_ES.UTF-8"), Some(Regional::EsEs));
        assert_eq!(Regional::from_code("es-MX"), Some(Regional::EsEs));
        assert_eq!(Regional::from_code("en_US.UTF-8"), Some(Regional::EnUs));
        assert_eq!(Regional::from_code("en-GB"), Some(Regional::EnGb));
        assert_eq!(Regional::from_code("en"), Some(Regional::EnUs));
        assert_eq!((Regional::from_code("de_DE"), Regional::from_code("")), (None, None));
        for r in Regional::ALL {
            assert_eq!(Regional::from_code(r.conventions().code), Some(r));
            assert_eq!(with_regional(r, selected), r);
        }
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

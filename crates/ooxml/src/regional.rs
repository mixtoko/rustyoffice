//! Locale of the spreadsheet engine: how numbers, dates, booleans and formulas
//! are shown and typed. Files never change: they keep the canonical form
//! (English names, `.` decimal); only what is drawn and what is typed follows this.
//!
//! One process-wide choice, read with [`actual`] (an atomic load), so nothing in a
//! hot loop looks anything up by name. Tests pick theirs per thread with [`fijar_en_hilo`].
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
pub struct Convenciones {
    pub regional: Regional,
    /// BCP 47 tag, as the preferences file stores it.
    pub codigo: &'static str,
    pub decimal: char,
    pub miles: char,
    /// Between function arguments.
    pub separador: char,
    /// Between the columns of an inline array; rows always use `;`.
    pub columna: char,
    /// Day before month in dates typed or shown with numbers.
    pub dia_primero: bool,
    pub meses: [&'static str; 12],
    pub dias: [&'static str; 7],
    pub verdadero: &'static str,
    pub falso: &'static str,
    /// Currency symbol and whether it goes before the number.
    pub moneda: &'static str,
    pub moneda_delante: bool,
    /// Function names, errors and messages in English.
    pub ingles: bool,
    /// Code of a date typed back into a cell (`dd/mm/yyyy` or `m/d/yyyy`).
    pub fecha_corta: &'static str,
}

const MESES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DIAS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

pub static ES_ES: Convenciones = Convenciones {
    regional: Regional::EsEs,
    codigo: "es-ES",
    decimal: ',',
    miles: '.',
    separador: ';',
    columna: '\\',
    dia_primero: true,
    meses: MESES,
    dias: DIAS,
    verdadero: "VERDADERO",
    falso: "FALSO",
    moneda: "€",
    moneda_delante: false,
    ingles: false,
    fecha_corta: "dd/mm/yyyy",
};
pub static EN_US: Convenciones = Convenciones {
    regional: Regional::EnUs,
    codigo: "en-US",
    decimal: '.',
    miles: ',',
    separador: ',',
    columna: ',',
    dia_primero: false,
    meses: MONTHS,
    dias: DAYS,
    verdadero: "TRUE",
    falso: "FALSE",
    moneda: "$",
    moneda_delante: true,
    ingles: true,
    fecha_corta: "m/d/yyyy",
};
pub static EN_GB: Convenciones = Convenciones {
    regional: Regional::EnGb,
    codigo: "en-GB",
    dia_primero: true,
    moneda: "£",
    fecha_corta: "dd/mm/yyyy",
    ..EN_US
};

impl Regional {
    pub const TODAS: [Regional; 3] = [Regional::EsEs, Regional::EnUs, Regional::EnGb];
    pub fn convenciones(self) -> &'static Convenciones {
        match self {
            Regional::EsEs => &ES_ES,
            Regional::EnUs => &EN_US,
            Regional::EnGb => &EN_GB,
        }
    }
    /// `es-ES`, `en_US.UTF-8`, `en-GB`, `es`... Other Spanish-speaking regions get es-ES;
    /// English ones get en-US unless they write dates day first, like the UK.
    pub fn de_codigo(s: &str) -> Option<Regional> {
        let s = s.trim();
        let mut p = s.split(|c: char| matches!(c, '-' | '_' | '.' | '@'));
        let lengua = p.next()?.to_ascii_lowercase();
        let pais = p.next().unwrap_or("").to_ascii_uppercase();
        match lengua.as_str() {
            "es" | "spa" => Some(Regional::EsEs),
            "en" | "eng" => Some(match pais.as_str() {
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
    static HILO: Cell<u8> = const { Cell::new(0) };
}

/// The conventions in force on this thread.
#[inline]
pub fn actual() -> &'static Convenciones {
    let h = HILO.with(Cell::get);
    let b = if h != 0 { h } else { GLOBAL.load(Relaxed) };
    match b {
        2 => &EN_US,
        3 => &EN_GB,
        _ => &ES_ES,
    }
}
/// For the whole process: what the app decides at start and on Preferences.
pub fn fijar(r: Regional) {
    GLOBAL.store(r.byte(), Relaxed);
}
/// Only for this thread (tests run in parallel); `None` follows the process again.
pub fn fijar_en_hilo(r: Option<Regional>) {
    HILO.with(|c| c.set(r.map_or(0, Regional::byte)));
}
/// What runs `f` with other conventions on this thread, then puts back the old ones.
pub fn con<T>(r: Regional, f: impl FnOnce() -> T) -> T {
    let antes = HILO.with(Cell::get);
    fijar_en_hilo(Some(r));
    let x = f();
    HILO.with(|c| c.set(antes));
    x
}
pub fn elegida() -> Regional {
    actual().regional
}

/// Built-in number formats that Excel draws with the system locale (short date, currency…),
/// as the locale writes them. `None`: the same in every locale.
pub(crate) fn integrado_local(id: u32, r: Regional) -> Option<&'static str> {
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
pub(crate) fn depende(id: u32) -> bool {
    matches!(id, 5..=8 | 14..=16 | 22 | 37..=44)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn codigos() {
        assert_eq!(Regional::de_codigo("es_ES.UTF-8"), Some(Regional::EsEs));
        assert_eq!(Regional::de_codigo("es-MX"), Some(Regional::EsEs));
        assert_eq!(Regional::de_codigo("en_US.UTF-8"), Some(Regional::EnUs));
        assert_eq!(Regional::de_codigo("en-GB"), Some(Regional::EnGb));
        assert_eq!(Regional::de_codigo("en"), Some(Regional::EnUs));
        assert_eq!((Regional::de_codigo("de_DE"), Regional::de_codigo("")), (None, None));
        for r in Regional::TODAS {
            assert_eq!(Regional::de_codigo(r.convenciones().codigo), Some(r));
            assert_eq!(con(r, elegida), r);
        }
    }
    #[test]
    fn por_hilo() {
        assert_eq!(elegida(), Regional::EsEs);
        con(Regional::EnUs, || {
            assert_eq!(actual().decimal, '.');
            con(Regional::EnGb, || assert_eq!(actual().moneda, "£"));
            assert_eq!(elegida(), Regional::EnUs);
        });
        assert_eq!(elegida(), Regional::EsEs);
        // Another thread does not see this one's choice.
        fijar_en_hilo(Some(Regional::EnUs));
        assert_eq!(std::thread::spawn(elegida).join().unwrap(), Regional::EsEs);
        fijar_en_hilo(None);
    }
}

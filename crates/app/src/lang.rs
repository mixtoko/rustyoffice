//! Interface language. The source strings are Spanish; English comes from
//! `i18n/en.tsv` (Spanish<TAB>English), looked up when a string is drawn.
//!
//! Only interface chrome goes through [`tr`]: document text, cell values, file
//! names and what the user types are drawn with the `_crudo` helpers instead.
//! Strings built with `format!` use [`trf!`], which looks up the template.
//!
//! Choice, first match wins: `RUSTYOFFICE_LANG=en|es`, the `idioma_interfaz`
//! key of the preferences file (`$XDG_CONFIG_HOME/rustyoffice/ajustes`, `en` or
//! `es`), the system language. Spanish when the system language is Spanish, English otherwise.
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

const UNDECIDED: u8 = 0;
const ES: u8 = 1;
const EN: u8 = 2;
static CURRENT: AtomicU8 = AtomicU8::new(UNDECIDED);

#[cfg(test)]
thread_local! {
    /// Tests run in parallel threads: each one picks its language without touching the rest.
    static IN_TEST: std::cell::Cell<u8> = const { std::cell::Cell::new(UNDECIDED) };
}

/// The language of the interface, decided on first use.
pub fn lang() -> Lang {
    #[cfg(test)]
    {
        // Spanish unless the test asked for English, whatever the machine says.
        return if IN_TEST.with(|c| c.get()) == EN { Lang::En } else { Lang::Es };
    }
    #[allow(unreachable_code)]
    match CURRENT.load(Relaxed) {
        ES => Lang::Es,
        EN => Lang::En,
        _ => {
            let i = decide();
            CURRENT.store(if i == Lang::En { EN } else { ES }, Relaxed);
            i
        }
    }
}
#[inline]
pub fn english() -> bool {
    lang() == Lang::En
}

/// Forces a language (the settings choice, or a test on its own thread).
#[allow(dead_code)]
pub fn set_global(i: Lang) {
    let v = if i == Lang::En { EN } else { ES };
    #[cfg(test)]
    IN_TEST.with(|c| c.set(v));
    #[cfg(not(test))]
    CURRENT.store(v, Relaxed);
}

fn decide() -> Lang {
    if let Some(i) = std::env::var("RUSTYOFFICE_LANG").ok().as_deref().and_then(code) {
        return i;
    }
    if let Some(i) = saved() {
        return i;
    }
    if from_system().is_some_and(|l| code(&l) == Some(Lang::Es)) {
        Lang::Es
    } else {
        Lang::En
    }
}

/// `es`, `es_ES.UTF-8`, `es-419`... → Spanish; any other language → English.
fn code(s: &str) -> Option<Lang> {
    let s = s.trim();
    let language: String = s.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_lowercase();
    match language.as_str() {
        "" => None,
        "es" | "spa" => Some(Lang::Es),
        _ => Some(Lang::En),
    }
}

/// The `idioma_interfaz` key of the preferences file (`rustyoffice/ajustes`): `es` or `en`;
/// `system` (or nothing) follows the system. The key `lang` there is the spell checker's.
fn saved() -> Option<Lang> {
    from_settings(&crate::settings::current())
}
fn from_settings(a: &crate::settings::Settings) -> Option<Lang> {
    let v = a.value("idioma_interfaz")?;
    if matches!(v, "sistema" | "system" | "auto") {
        return None;
    }
    code(v)
}

/// The system language: on Linux, the variables gettext reads, in its order.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn from_system() -> Option<String> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let local = var("LC_ALL").or_else(|| var("LC_MESSAGES")).or_else(|| var("LANG"));
    // LANGUAGE is a list and only counts when the locale is not C.
    if local.as_deref().is_some_and(|l| l != "C" && l != "POSIX") {
        if let Some(l) = var("LANGUAGE").and_then(|l| l.split(':').find(|x| !x.is_empty()).map(str::to_string)) {
            return Some(l);
        }
    }
    local
}
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn from_system() -> Option<String> {
    sys_locale::get_locale()
}

/// FNV-1a: the keys are short and few, and std's SipHash costs more than the lookup.
#[derive(Default)]
struct Fnv(u64);
impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for x in b {
            h = (h ^ *x as u64).wrapping_mul(0x100_0000_01b3);
        }
        self.0 = h;
    }
}
type Table = HashMap<Cow<'static, str>, Cow<'static, str>, BuildHasherDefault<Fnv>>;

const EN_SOURCE: &str = include_str!("../i18n/en.tsv");

/// `\n`, `\t` and `\\` escapes, so a line of the table holds any string.
fn unescape(s: &'static str) -> Cow<'static, str> {
    if !s.contains('\\') {
        return Cow::Borrowed(s);
    }
    let mut r = String::with_capacity(s.len());
    let mut c = s.chars();
    while let Some(x) = c.next() {
        if x != '\\' {
            r.push(x);
            continue;
        }
        match c.next() {
            Some('n') => r.push('\n'),
            Some('t') => r.push('\t'),
            Some(o) => r.push(o),
            None => r.push('\\'),
        }
    }
    Cow::Owned(r)
}

/// Lines of a table: `(Spanish, English, line number)`, without comments or blanks.
fn entries(font: &'static str) -> impl Iterator<Item = (&'static str, &'static str, usize)> {
    font.lines().enumerate().filter(|(_, l)| !l.is_empty() && !l.starts_with('#')).map(|(i, l)| {
        let (es, en) = l.split_once('\t').unwrap_or((l, ""));
        (es, en, i + 1)
    })
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Table::default();
        t.reserve(1500);
        for (es, en, _) in entries(EN_SOURCE) {
            if !en.is_empty() {
                t.insert(unescape(es), unescape(en));
            }
        }
        t
    })
}

/// The interface string in the current language. In Spanish, the same pointer back.
#[inline]
pub fn tr(s: &str) -> &str {
    if !english() {
        return s;
    }
    translate(s)
}
#[inline(never)]
fn translate(s: &str) -> &str {
    match table().get(s) {
        Some(en) => en,
        None => s,
    }
}

/// [`tr`] for a word whose English depends on where it is: the table key is
/// `context::Spanish` (Spanish "Horizontal" is "Landscape" for paper, "Horizontal" for alignment).
pub fn trc<'a>(context: &str, s: &'a str) -> &'a str {
    if !english() {
        return s;
    }
    let mut k = String::with_capacity(context.len() + 2 + s.len());
    k.push_str(context);
    k.push_str("::");
    k.push_str(s);
    match table().get(k.as_str()) {
        Some(en) => en,
        None => translate(s),
    }
}

/// Fills `{}` in order (or `{0}`, `{1}`... to reorder) with `args`; `{{` and `}}` are braces.
pub fn format_value(template: &str, args: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let mut r = String::with_capacity(template.len() + 16 * args.len());
    let mut next = 0;
    let mut c = template.char_indices().peekable();
    while let Some((i, x)) = c.next() {
        match x {
            '{' if c.peek().map(|p| p.1) == Some('{') => {
                c.next();
                r.push('{');
            }
            '}' if c.peek().map(|p| p.1) == Some('}') => {
                c.next();
                r.push('}');
            }
            '{' => {
                let rest = &template[i + 1..];
                let Some(end) = rest.find('}') else {
                    r.push('{');
                    continue;
                };
                let k = rest[..end].parse::<usize>().unwrap_or_else(|_| {
                    next += 1;
                    next - 1
                });
                if let Some(a) = args.get(k) {
                    let _ = write!(r, "{a}");
                }
                for _ in 0..=end {
                    c.next();
                }
            }
            _ => r.push(x),
        }
    }
    r
}

/// `format!` for interface text: the template is translated, then filled.
/// Only positional `{}` (with explicit arguments) so both languages agree.
macro_rules! trf {
    ($template:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::english() {
            $crate::lang::format_value($crate::lang::tr($template), &[$(&($arg) as &dyn ::std::fmt::Display),*])
        } else {
            format!($template $(, $arg)*)
        }
    };
}

#[cfg(test)]
thread_local! {
    static DRAWN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Every string drawn on this thread, as drawn, so tests can check what was translated.
#[cfg(test)]
pub fn drawn(s: &str) {
    DRAWN.with(|d| d.borrow_mut().push(s.to_string()));
}
#[cfg(test)]
pub fn take_drawn() -> Vec<String> {
    DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_returns_same() {
        set_global(Lang::Es);
        let s = String::from("Guardar");
        assert!(std::ptr::eq(tr(&s), s.as_str()));
        assert_eq!(trf!("Página {} de {}", 2, 7), "Página 2 de 7");
    }

    #[test]
    fn english_translates_and_fills() {
        set_global(Lang::En);
        assert_eq!(tr("Guardar"), "Save");
        assert_eq!(tr("Archivo ▾"), "File ▾");
        assert_eq!(tr("algo que no está"), "algo que no está");
        assert_eq!(trf!("Página {} de {}", 2, 7), "Page 2 of 7");
        assert_eq!(trf!("Diapositiva {} de {}", 1 + 1, 3), "Slide 2 of 3");
        assert_eq!(trc("papel", "Horizontal"), "Landscape");
        assert_eq!(trc("papel", "Guardar"), "Save");
        set_global(Lang::Es);
    }

    #[test]
    fn templates() {
        assert_eq!(format_value("{} de {}", &[&1, &"x"]), "1 de x");
        assert_eq!(format_value("{1} before {0}", &[&"a", &"b"]), "b before a");
        assert_eq!(format_value("{{literal}} {}", &[&5]), "{literal} 5");
        assert_eq!(format_value("sin cerrar {", &[]), "sin cerrar {");
        assert_eq!(format_value("{} {} {}", &[&1]), "1  ");
    }

    #[test]
    fn language_codes() {
        assert_eq!(code("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(code("es-419"), Some(Lang::Es));
        assert_eq!(code("ES"), Some(Lang::Es));
        assert_eq!(code("en_GB.UTF-8"), Some(Lang::En));
        assert_eq!(code("C"), Some(Lang::En));
        assert_eq!(code("fr_FR"), Some(Lang::En));
        assert_eq!(code(""), None);
    }
    #[test]
    fn preferences_setting() {
        let a = |t: &str| from_settings(&crate::settings::Settings::parse(t));
        assert_eq!(a("idioma_interfaz=en\n"), Some(Lang::En));
        assert_eq!(a("idioma_interfaz=es\nidioma=en-US\n"), Some(Lang::Es));
        // The spell checker's `lang` key is not the interface's.
        assert_eq!(a("idioma=en-US\n"), None);
        assert_eq!(a("idioma_interfaz=sistema\n"), None);
        assert_eq!(a("idioma_interfaz=\n"), None);
    }

    /// The table must load cleanly: no duplicates, no empty side, same placeholders.
    #[test]
    fn table_without_duplicates_or_gaps() {
        let mut seen: HashMap<Cow<str>, usize> = HashMap::new();
        let mut failures = vec![];
        for (es, en, n) in entries(EN_SOURCE) {
            if es.trim().is_empty() || en.trim().is_empty() {
                failures.push(format!("line {n}: empty side"));
            }
            if en.contains('\t') {
                failures.push(format!("line {n}: more than one tab"));
            }
            if en.starts_with(' ') != es.starts_with(' ') || en.ends_with(' ') != es.ends_with(' ') {
                failures.push(format!("line {n}: leading or trailing spaces differ"));
            }
            let gaps = |s: &str| format_value(s, &[&"\u{1}", &"\u{1}", &"\u{1}", &"\u{1}", &"\u{1}"]).matches('\u{1}').count();
            if gaps(es) != gaps(en) {
                failures.push(format!("line {n}: placeholders differ"));
            }
            if let Some(m) = seen.insert(unescape(es), n) {
                failures.push(format!("line {n}: duplicate of line {m}"));
            }
        }
        assert!(failures.is_empty(), "en.tsv:\n{}", failures.join("\n"));
        assert!(seen.len() > 100);
    }

    /// Strings the extractor finds without an English entry: a warning, not a failure,
    /// so other branches can add text before someone translates it.
    #[test]
    fn missing_translations() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/i18n_extract.py");
        let Ok(s) = std::process::Command::new("python3").arg(root).output() else { return };
        let missing = String::from_utf8_lossy(&s.stdout);
        let n = missing.lines().count();
        if n > 0 {
            eprintln!("warning: {n} interface strings without English (tools/i18n_extract.py):\n{missing}");
        }
    }

    /// Per-frame cost: a busy screen draws a few hundred strings, each measured and drawn.
    #[test]
    fn cost_per_frame() {
        set_global(Lang::En);
        let sample: Vec<&str> = entries(EN_SOURCE).map(|e| e.0).take(300).chain(["Hoja1", "1.234,56", "=SUMA(A1:A9)"]).collect();
        let _ = tr(sample[0]);
        let t = std::time::Instant::now();
        let mut n = 0;
        for _ in 0..100 {
            for s in &sample {
                n += tr(std::hint::black_box(s)).len();
            }
        }
        let per_frame = t.elapsed() / 100;
        set_global(Lang::Es);
        assert!(n > 0);
        eprintln!("tr() of {} strings: {:?} per frame", sample.len(), per_frame);
        if !cfg!(debug_assertions) {
            assert!(per_frame.as_micros() < 200);
        }
    }
}

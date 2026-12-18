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
pub enum Idioma {
    Es,
    En,
}

const SIN_DECIDIR: u8 = 0;
const ES: u8 = 1;
const EN: u8 = 2;
static ACTUAL: AtomicU8 = AtomicU8::new(SIN_DECIDIR);

#[cfg(test)]
thread_local! {
    /// Tests run in parallel threads: each one picks its language without touching the rest.
    static EN_PRUEBA: std::cell::Cell<u8> = const { std::cell::Cell::new(SIN_DECIDIR) };
}

/// The language of the interface, decided on first use.
pub fn idioma() -> Idioma {
    #[cfg(test)]
    {
        // Spanish unless the test asked for English, whatever the machine says.
        return if EN_PRUEBA.with(|c| c.get()) == EN { Idioma::En } else { Idioma::Es };
    }
    #[allow(unreachable_code)]
    match ACTUAL.load(Relaxed) {
        ES => Idioma::Es,
        EN => Idioma::En,
        _ => {
            let i = decidir();
            ACTUAL.store(if i == Idioma::En { EN } else { ES }, Relaxed);
            i
        }
    }
}
#[inline]
pub fn ingles() -> bool {
    idioma() == Idioma::En
}

/// Forces a language (the settings choice, or a test on its own thread).
#[allow(dead_code)]
pub fn fijar(i: Idioma) {
    let v = if i == Idioma::En { EN } else { ES };
    #[cfg(test)]
    EN_PRUEBA.with(|c| c.set(v));
    #[cfg(not(test))]
    ACTUAL.store(v, Relaxed);
}

fn decidir() -> Idioma {
    if let Some(i) = std::env::var("RUSTYOFFICE_LANG").ok().as_deref().and_then(codigo) {
        return i;
    }
    if let Some(i) = guardado() {
        return i;
    }
    if del_sistema().is_some_and(|l| codigo(&l) == Some(Idioma::Es)) {
        Idioma::Es
    } else {
        Idioma::En
    }
}

/// `es`, `es_ES.UTF-8`, `es-419`... → Spanish; any other language → English.
fn codigo(s: &str) -> Option<Idioma> {
    let s = s.trim();
    let lengua: String = s.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_lowercase();
    match lengua.as_str() {
        "" => None,
        "es" | "spa" => Some(Idioma::Es),
        _ => Some(Idioma::En),
    }
}

/// The `idioma_interfaz` key of the preferences file (`rustyoffice/ajustes`): `es` or `en`;
/// `sistema` (or nothing) follows the system. The key `idioma` there is the spell checker's.
fn guardado() -> Option<Idioma> {
    de_ajustes(&crate::ajustes::actuales())
}
fn de_ajustes(a: &crate::ajustes::Ajustes) -> Option<Idioma> {
    let v = a.valor("idioma_interfaz")?;
    if matches!(v, "sistema" | "system" | "auto") {
        return None;
    }
    codigo(v)
}

/// The system language: on Linux, the variables gettext reads, in its order.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn del_sistema() -> Option<String> {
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
pub(crate) fn del_sistema() -> Option<String> {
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
type Tabla = HashMap<Cow<'static, str>, Cow<'static, str>, BuildHasherDefault<Fnv>>;

const FUENTE_EN: &str = include_str!("../i18n/en.tsv");

/// `\n`, `\t` and `\\` escapes, so a line of the table holds any string.
fn desescapar(s: &'static str) -> Cow<'static, str> {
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
fn entradas(fuente: &'static str) -> impl Iterator<Item = (&'static str, &'static str, usize)> {
    fuente.lines().enumerate().filter(|(_, l)| !l.is_empty() && !l.starts_with('#')).map(|(i, l)| {
        let (es, en) = l.split_once('\t').unwrap_or((l, ""));
        (es, en, i + 1)
    })
}

fn tabla() -> &'static Tabla {
    static T: OnceLock<Tabla> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = Tabla::default();
        t.reserve(1500);
        for (es, en, _) in entradas(FUENTE_EN) {
            if !en.is_empty() {
                t.insert(desescapar(es), desescapar(en));
            }
        }
        t
    })
}

/// The interface string in the current language. In Spanish, the same pointer back.
#[inline]
pub fn tr(s: &str) -> &str {
    if !ingles() {
        return s;
    }
    traducir(s)
}
#[inline(never)]
fn traducir(s: &str) -> &str {
    match tabla().get(s) {
        Some(en) => en,
        None => s,
    }
}

/// [`tr`] for a word whose English depends on where it is: the table key is
/// `context::Spanish` (Spanish "Horizontal" is "Landscape" for paper, "Horizontal" for alignment).
pub fn trc<'a>(contexto: &str, s: &'a str) -> &'a str {
    if !ingles() {
        return s;
    }
    let mut k = String::with_capacity(contexto.len() + 2 + s.len());
    k.push_str(contexto);
    k.push_str("::");
    k.push_str(s);
    match tabla().get(k.as_str()) {
        Some(en) => en,
        None => traducir(s),
    }
}

/// Fills `{}` in order (or `{0}`, `{1}`... to reorder) with `args`; `{{` and `}}` are braces.
pub fn formatear(plantilla: &str, args: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let mut r = String::with_capacity(plantilla.len() + 16 * args.len());
    let mut siguiente = 0;
    let mut c = plantilla.char_indices().peekable();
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
                let resto = &plantilla[i + 1..];
                let Some(fin) = resto.find('}') else {
                    r.push('{');
                    continue;
                };
                let k = resto[..fin].parse::<usize>().unwrap_or_else(|_| {
                    siguiente += 1;
                    siguiente - 1
                });
                if let Some(a) = args.get(k) {
                    let _ = write!(r, "{a}");
                }
                for _ in 0..=fin {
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
    ($plantilla:literal $(, $arg:expr)* $(,)?) => {
        if $crate::idioma::ingles() {
            $crate::idioma::formatear($crate::idioma::tr($plantilla), &[$(&($arg) as &dyn ::std::fmt::Display),*])
        } else {
            format!($plantilla $(, $arg)*)
        }
    };
}

#[cfg(test)]
thread_local! {
    static DIBUJADOS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Every string drawn on this thread, as drawn, so tests can check what was translated.
#[cfg(test)]
pub fn dibujado(s: &str) {
    DIBUJADOS.with(|d| d.borrow_mut().push(s.to_string()));
}
#[cfg(test)]
pub fn tomar_dibujados() -> Vec<String> {
    DIBUJADOS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn espanol_devuelve_lo_mismo() {
        fijar(Idioma::Es);
        let s = String::from("Guardar");
        assert!(std::ptr::eq(tr(&s), s.as_str()));
        assert_eq!(trf!("Página {} de {}", 2, 7), "Página 2 de 7");
    }

    #[test]
    fn ingles_traduce_y_rellena() {
        fijar(Idioma::En);
        assert_eq!(tr("Guardar"), "Save");
        assert_eq!(tr("Archivo ▾"), "File ▾");
        assert_eq!(tr("algo que no está"), "algo que no está");
        assert_eq!(trf!("Página {} de {}", 2, 7), "Page 2 of 7");
        assert_eq!(trf!("Diapositiva {} de {}", 1 + 1, 3), "Slide 2 of 3");
        assert_eq!(trc("papel", "Horizontal"), "Landscape");
        assert_eq!(trc("papel", "Guardar"), "Save");
        fijar(Idioma::Es);
    }

    #[test]
    fn plantillas() {
        assert_eq!(formatear("{} de {}", &[&1, &"x"]), "1 de x");
        assert_eq!(formatear("{1} before {0}", &[&"a", &"b"]), "b before a");
        assert_eq!(formatear("{{literal}} {}", &[&5]), "{literal} 5");
        assert_eq!(formatear("sin cerrar {", &[]), "sin cerrar {");
        assert_eq!(formatear("{} {} {}", &[&1]), "1  ");
    }

    #[test]
    fn codigos_de_idioma() {
        assert_eq!(codigo("es_ES.UTF-8"), Some(Idioma::Es));
        assert_eq!(codigo("es-419"), Some(Idioma::Es));
        assert_eq!(codigo("ES"), Some(Idioma::Es));
        assert_eq!(codigo("en_GB.UTF-8"), Some(Idioma::En));
        assert_eq!(codigo("C"), Some(Idioma::En));
        assert_eq!(codigo("fr_FR"), Some(Idioma::En));
        assert_eq!(codigo(""), None);
    }
    #[test]
    fn ajuste_de_preferencias() {
        let a = |t: &str| de_ajustes(&crate::ajustes::Ajustes::analizar(t));
        assert_eq!(a("idioma_interfaz=en\n"), Some(Idioma::En));
        assert_eq!(a("idioma_interfaz=es\nidioma=en-US\n"), Some(Idioma::Es));
        // The spell checker's `idioma` key is not the interface's.
        assert_eq!(a("idioma=en-US\n"), None);
        assert_eq!(a("idioma_interfaz=sistema\n"), None);
        assert_eq!(a("idioma_interfaz=\n"), None);
    }

    /// The table must load cleanly: no duplicates, no empty side, same placeholders.
    #[test]
    fn tabla_sin_duplicados_ni_huecos() {
        let mut vistos: HashMap<Cow<str>, usize> = HashMap::new();
        let mut fallos = vec![];
        for (es, en, n) in entradas(FUENTE_EN) {
            if es.trim().is_empty() || en.trim().is_empty() {
                fallos.push(format!("line {n}: empty side"));
            }
            if en.contains('\t') {
                fallos.push(format!("line {n}: more than one tab"));
            }
            if en.starts_with(' ') != es.starts_with(' ') || en.ends_with(' ') != es.ends_with(' ') {
                fallos.push(format!("line {n}: leading or trailing spaces differ"));
            }
            let huecos = |s: &str| formatear(s, &[&"\u{1}", &"\u{1}", &"\u{1}", &"\u{1}", &"\u{1}"]).matches('\u{1}').count();
            if huecos(es) != huecos(en) {
                fallos.push(format!("line {n}: placeholders differ"));
            }
            if let Some(m) = vistos.insert(desescapar(es), n) {
                fallos.push(format!("line {n}: duplicate of line {m}"));
            }
        }
        assert!(fallos.is_empty(), "en.tsv:\n{}", fallos.join("\n"));
        assert!(vistos.len() > 100);
    }

    /// Strings the extractor finds without an English entry: a warning, not a failure,
    /// so other branches can add text before someone translates it.
    #[test]
    fn faltan_traducciones() {
        let raiz = concat!(env!("CARGO_MANIFEST_DIR"), "/../../herramientas/i18n_extraer.py");
        let Ok(s) = std::process::Command::new("python3").arg(raiz).output() else { return };
        let faltan = String::from_utf8_lossy(&s.stdout);
        let n = faltan.lines().count();
        if n > 0 {
            eprintln!("warning: {n} interface strings without English (herramientas/i18n_extraer.py):\n{faltan}");
        }
    }

    /// Per-frame cost: a busy screen draws a few hundred strings, each measured and drawn.
    #[test]
    fn coste_por_fotograma() {
        fijar(Idioma::En);
        let muestra: Vec<&str> = entradas(FUENTE_EN).map(|e| e.0).take(300).chain(["Hoja1", "1.234,56", "=SUMA(A1:A9)"]).collect();
        let _ = tr(muestra[0]);
        let t = std::time::Instant::now();
        let mut n = 0;
        for _ in 0..100 {
            for s in &muestra {
                n += tr(std::hint::black_box(s)).len();
            }
        }
        let por_fotograma = t.elapsed() / 100;
        fijar(Idioma::Es);
        assert!(n > 0);
        eprintln!("tr() of {} strings: {:?} per frame", muestra.len(), por_fotograma);
        if !cfg!(debug_assertions) {
            assert!(por_fotograma.as_micros() < 200);
        }
    }
}

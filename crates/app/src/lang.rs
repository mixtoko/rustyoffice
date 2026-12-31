//! Interface language. The source strings are Spanish; the other languages come from
//! `i18n/<lang>.tsv` (`Spanish<TAB>translation`), looked up when a string is drawn.
//! `build.rs` packs them: a number for each Spanish key, the English texts as they are and the
//! rest deflated; only the one in use is unpacked, on the first string drawn.
//! A key a table lacks falls back to English, then to the Spanish key.
//!
//! Only interface chrome goes through [`tr`]: document text, cell values, file
//! names and what the user types are drawn with the `raw_` helpers instead.
//! Strings built with `format!` use `trf!`, which looks up the template.
//!
//! Choice, first match wins: `RUSTYOFFICE_LANG=es|en|fr|de|it|pt|pt-BR|ca|gl|eu|nl|pl`, the
//! `idioma_interfaz` key of the preferences file (`$XDG_CONFIG_HOME/rustyoffice/ajustes`),
//! the first system language RustyOffice has (LANGUAGE, LC_ALL, LC_MESSAGES, LANG on Unix;
//! the user's interface languages on Windows; AppleLanguages on macOS), English otherwise.
use std::borrow::Cow;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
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
impl Lang {
    pub const ALL: [Lang; 12] = [Lang::Es, Lang::En, Lang::Fr, Lang::De, Lang::It, Lang::Pt, Lang::PtBr, Lang::Ca, Lang::Gl, Lang::Eu, Lang::Nl, Lang::Pl];
    /// As the preferences file and `RUSTYOFFICE_LANG` write it; also the table's file name.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Es => "es",
            Lang::En => "en",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::It => "it",
            Lang::Pt => "pt",
            Lang::PtBr => "pt-BR",
            Lang::Ca => "ca",
            Lang::Gl => "gl",
            Lang::Eu => "eu",
            Lang::Nl => "nl",
            Lang::Pl => "pl",
        }
    }
    /// Its own name, as language lists show it whatever the interface language.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Es => "Español",
            Lang::En => "English",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::It => "Italiano",
            Lang::Pt => "Português (Portugal)",
            Lang::PtBr => "Português (Brasil)",
            Lang::Ca => "Català",
            Lang::Gl => "Galego",
            Lang::Eu => "Euskara",
            Lang::Nl => "Nederlands",
            Lang::Pl => "Polski",
        }
    }
    fn byte(self) -> u8 {
        self as u8 + 1
    }
    fn from_byte(b: u8) -> Option<Lang> {
        Lang::ALL.get((b as usize).wrapping_sub(1)).copied()
    }
}

const UNDECIDED: u8 = 0;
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
        // Spanish unless the test asked for another, whatever the machine says.
        return Lang::from_byte(IN_TEST.with(|c| c.get())).unwrap_or(Lang::Es);
    }
    #[allow(unreachable_code)]
    match Lang::from_byte(CURRENT.load(Relaxed)) {
        Some(l) => l,
        None => {
            let i = decide();
            CURRENT.store(i.byte(), Relaxed);
            i
        }
    }
}
/// The interface is not Spanish: strings are translated, and code with a Spanish and an
/// English text of its own takes the English one (the fallback of every other language).
#[inline]
pub fn english() -> bool {
    lang() != Lang::Es
}

/// The interface language as the spreadsheet engine names it: for the function help.
pub fn engine_language() -> ooxml::regional::Language {
    use ooxml::regional::Language;
    match lang() {
        Lang::Es => Language::Es,
        Lang::En => Language::En,
        Lang::Fr => Language::Fr,
        Lang::De => Language::De,
        Lang::It => Language::It,
        Lang::Pt => Language::Pt,
        Lang::PtBr => Language::PtBr,
        Lang::Ca => Language::Ca,
        Lang::Gl => Language::Gl,
        Lang::Eu => Language::Eu,
        Lang::Nl => Language::Nl,
        Lang::Pl => Language::Pl,
    }
}

/// Forces a language (the settings choice, or a test on its own thread).
#[allow(dead_code)]
pub fn set_global(i: Lang) {
    #[cfg(test)]
    IN_TEST.with(|c| c.set(i.byte()));
    #[cfg(not(test))]
    CURRENT.store(i.byte(), Relaxed);
}

fn decide() -> Lang {
    if let Some(i) = std::env::var("RUSTYOFFICE_LANG").ok().as_deref().and_then(code) {
        return i;
    }
    if let Some(i) = saved() {
        return i;
    }
    system_languages().iter().find_map(|l| supported(l)).unwrap_or(Lang::En)
}

/// A language the interface has, from `es`, `es_ES.UTF-8`, `pt-BR`, `ca_ES@valencia`...
pub(crate) fn supported(s: &str) -> Option<Lang> {
    let s = s.trim();
    let mut p = s.split(['-', '_', '.', '@']);
    let language = p.next()?.to_ascii_lowercase();
    let country = p.next().unwrap_or("").to_ascii_uppercase();
    Some(match language.as_str() {
        "es" | "spa" => Lang::Es,
        "en" | "eng" => Lang::En,
        "fr" | "fra" | "fre" => Lang::Fr,
        "de" | "deu" | "ger" => Lang::De,
        "it" | "ita" => Lang::It,
        "pt" | "por" if country == "BR" => Lang::PtBr,
        "pt" | "por" => Lang::Pt,
        // Valencian (`ca-ES-valencia`, `va`) reads the Catalan interface.
        "ca" | "cat" | "va" => Lang::Ca,
        "gl" | "glg" => Lang::Gl,
        "eu" | "eus" | "baq" => Lang::Eu,
        "nl" | "nld" | "dut" => Lang::Nl,
        "pl" | "pol" => Lang::Pl,
        _ => return None,
    })
}
/// A language code as given (`RUSTYOFFICE_LANG`, preferences): one RustyOffice has,
/// or English for any other; nothing when empty.
fn code(s: &str) -> Option<Lang> {
    if !s.trim().chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    supported(s).or(Some(Lang::En))
}

/// The `idioma_interfaz` key of the preferences file (`rustyoffice/ajustes`): a code of
/// [`Lang::code`]; `system` (or nothing) follows the system. The key `idioma` there is the spell checker's.
fn saved() -> Option<Lang> {
    from_settings(&crate::settings::current())
}
/// The preferences key of the interface language.
pub const KEY: &str = "idioma_interfaz";
pub(crate) fn from_settings(a: &crate::settings::Settings) -> Option<Lang> {
    let v = a.value(KEY)?;
    if matches!(v, "sistema" | "system" | "auto") {
        return None;
    }
    code(v)
}
/// What the system gives, without the preferences.
pub fn system_default() -> Lang {
    system_languages().iter().find_map(|l| supported(l)).unwrap_or(Lang::En)
}

/// The system's interface languages, preferred first. On Linux, the variables gettext reads,
/// in its order: LANGUAGE (a list, only when the locale is not C), then LC_ALL, LC_MESSAGES, LANG.
#[cfg(not(any(windows, target_os = "macos")))]
fn system_languages() -> Vec<String> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let local = var("LC_ALL").or_else(|| var("LC_MESSAGES")).or_else(|| var("LANG"));
    let mut v = vec![];
    if local.as_deref().is_some_and(|l| l != "C" && l != "POSIX") {
        if let Some(l) = var("LANGUAGE") {
            v.extend(l.split(':').filter(|x| !x.is_empty()).map(str::to_string));
        }
    }
    v.extend(local);
    v
}
/// Windows: the user's interface languages; macOS: AppleLanguages. Preferred first.
#[cfg(any(windows, target_os = "macos"))]
fn system_languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}
/// The system's first language, for the spell checker's default.
pub(crate) fn from_system() -> Option<String> {
    system_languages().into_iter().next()
}

include!("lang_key.rs");
// Made by build.rs: how many entries there are, and `PACKED: &[(code, deflated texts)]`.
include!(concat!(env!("OUT_DIR"), "/i18n_tables.rs"));
const EN: &str = include_str!(concat!(env!("OUT_DIR"), "/i18n-en.txt"));
/// Where each group of keys starts (one more at the end), the tag of each key, and its entry.
const KEYS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/i18n_keys.bin"));
const TAGS: usize = 2 * ((1 << GROUP_BITS) + 1);
const LINES: usize = TAGS + 4 * ENTRIES;

/// The entry of a Spanish text (in one or several pieces), if the tables have it. Told by its
/// number alone: that another text takes its place is less likely than one in a billion.
fn entry(key: &[&str]) -> Option<usize> {
    let u16_at = |i: usize| u16::from_le_bytes([KEYS[i], KEYS[i + 1]]) as usize;
    let (group, tag) = group_and_tag(key_hash(key));
    let tag = tag.to_le_bytes();
    (u16_at(2 * group)..u16_at(2 * group + 2)).find(|i| KEYS[TAGS + 4 * i..][..4] == tag).map(|i| u16_at(LINES + 2 * i))
}

/// Whether the tables have this Spanish text, with its context if it says one.
#[cfg(test)]
pub(crate) fn is_known(key: &str) -> bool {
    entry(&[key]).is_some()
}

/// The texts of a language, one per entry, with where each one ends.
struct Texts {
    all: Cow<'static, str>,
    ends: Vec<u32>,
}
impl Texts {
    fn new(all: Cow<'static, str>) -> Texts {
        let mut ends = Vec::with_capacity(ENTRIES);
        ends.extend(memchr::memchr_iter(0, all.as_bytes()).map(|i| i as u32));
        Texts { all, ends }
    }
    fn get(&self, i: usize) -> Option<&str> {
        let start = if i == 0 { 0 } else { *self.ends.get(i - 1)? as usize + 1 };
        self.all.get(start..*self.ends.get(i)? as usize).filter(|s| !s.is_empty())
    }
    fn unpack(code: &str) -> Option<Texts> {
        Some(Texts::new(Cow::Owned(inflate(PACKED.iter().find(|p| p.0 == code)?.1)?)))
    }
}
pub(crate) fn inflate(z: &[u8]) -> Option<String> {
    use std::io::Read;
    let mut s = String::with_capacity(z.len() * 4);
    flate2::read::DeflateDecoder::new(z).take(4 << 20).read_to_string(&mut s).ok()?;
    Some(s)
}

/// The texts of a language other than Spanish, and the ones for what those lack (pt for pt-BR).
struct Table(Texts, Option<Texts>);
impl Table {
    fn get(&self, key: &[&str]) -> Option<&str> {
        let i = entry(key)?;
        self.0.get(i).or_else(|| self.1.as_ref()?.get(i))
    }
}
/// The table of a language other than Spanish, unpacked on first use and kept.
fn table(l: Lang) -> &'static Table {
    static T: [OnceLock<Table>; Lang::ALL.len()] = [const { OnceLock::new() }; Lang::ALL.len()];
    T[l as usize].get_or_init(|| {
        let base = if l == Lang::PtBr { Texts::unpack("pt") } else { None };
        Table(Texts::unpack(l.code()).unwrap_or_else(|| Texts::new(Cow::Borrowed(EN))), base)
    })
}

/// The interface string in the current language. In Spanish, the same pointer back.
#[inline]
pub fn tr(s: &str) -> &str {
    let l = lang();
    let r = if l == Lang::Es { s } else { translate(l, s) };
    if MAC && r.contains("+") { with_command(r) } else { r }
}
/// Shortcuts are written with Command and not with Control. Not in the tests, which look for
/// the texts of the tables.
const MAC: bool = cfg!(all(target_os = "macos", not(test)));
/// The few sentences that name a shortcut, with Cmd instead of Ctrl. Each is changed once and
/// kept, as whoever asks only borrows it.
#[cold]
fn with_command(s: &str) -> &str {
    static DONE: std::sync::Mutex<Vec<(String, &'static str)>> = std::sync::Mutex::new(vec![]);
    let Cow::Owned(new) = crate::platform::rules::mac_sentence(s) else { return s };
    let mut v = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = v.iter().find(|x| x.0 == s) {
        return x.1;
    }
    // They come from the program's own texts; what a caller makes up does not pile up here.
    if v.len() >= 200 {
        return s;
    }
    let new: &'static str = Box::leak(new.into_boxed_str());
    v.push((s.to_string(), new));
    new
}
/// A name of the interface to go inside a sentence: in lower case, but in German its nouns.
pub fn inside(s: &str) -> String {
    if lang() == Lang::De { tr(s).to_string() } else { tr(s).to_lowercase() }
}
/// The interface string in a given language, whatever the current one (`.desktop` files).
pub fn in_language(l: Lang, s: &str) -> &str {
    if l == Lang::Es {
        return s;
    }
    translate(l, s)
}
#[inline(never)]
fn translate(l: Lang, s: &str) -> &str {
    table(l).get(&[s]).unwrap_or_else(|| s.strip_prefix(OWN).unwrap_or(s))
}
/// Goes before a name of the document that is also a text of the interface; [`tr`] takes it away.
const OWN: char = '\u{2060}';
/// A name that somebody gave (a layer, a sheet, the title of a column), to go among the texts of
/// the interface: a column called «Fecha» is not «Datum» in German. Only where the control or the
/// menu that shows it is made: never kept, compared or written, as it can have a mark in front.
pub fn own(s: &str) -> String {
    match lang() {
        Lang::Es => s.into(),
        l if table(l).get(&[s]).is_none() => s.into(),
        _ => format!("{OWN}{s}"),
    }
}

/// A finished warning or error of any crate in the current language. Fixed texts are in the
/// table; the ones with data inside («la forma X se ve…») are matched against its templates,
/// and what they carry is translated too, as an error often wraps another. Text nobody
/// translated comes back as it is.
pub fn message(s: &str) -> Cow<'_, str> {
    match lang() {
        Lang::Es => Cow::Borrowed(s),
        l => message_in(l, s, 0),
    }
}
/// The same where it stands alone: with its capital, which those that go inside others do not have.
/// The name of a file at the beginning stays as it is.
pub fn sentence(s: &str) -> String {
    let s = message(s);
    let word = s.split_whitespace().next().unwrap_or("").trim_end_matches([',', '.', ':', ';']);
    if word.contains(|c: char| !c.is_alphabetic() && c != '-') {
        return s.into_owned();
    }
    let mut c = s.chars();
    c.next().map(|x| x.to_uppercase().chain(c).collect()).unwrap_or_default()
}
fn message_in(l: Lang, s: &str, depth: u8) -> Cow<'_, str> {
    // The Spanish messages with data inside, a zero after each one.
    static TEMPLATES: OnceLock<String> = OnceLock::new();
    if let Some(v) = table(l).get(&[s]) {
        return Cow::Borrowed(v);
    }
    if depth > 3 || s.len() > 2000 {
        return Cow::Borrowed(s);
    }
    let inner = unfinished(s);
    if let Some(v) = inner.as_deref().and_then(|i| table(l).get(&[i])) {
        return Cow::Owned(finished(v));
    }
    let mut found: Option<(&str, Vec<&str>)> = None;
    let all = TEMPLATES.get_or_init(|| inflate(include_bytes!(concat!(env!("OUT_DIR"), "/i18n_templates.z"))).unwrap_or_default());
    for t in all.split_terminator('\0') {
        // The one with most text of its own is the one that made the message.
        if found.as_ref().is_none_or(|f| f.0.len() < t.len()) {
            if let Some(v) = captures(t, s) {
                found = Some((t, v));
            }
        }
    }
    if let Some((t, v)) = found {
        let v: Vec<Cow<str>> = v.into_iter().map(|x| message_in(l, x, depth + 1)).collect();
        let args: Vec<&dyn Display> = v.iter().map(|x| x as &dyn Display).collect();
        return Cow::Owned(format_value(translate(l, t), &args));
    }
    if let Some(i) = &inner {
        let v = message_in(l, i, depth + 1);
        if v != **i {
            return Cow::Owned(finished(&v));
        }
    }
    // «Hoja1: warning», or an interface text already translated with an error after it.
    // Only at the outside and a few times, so that text full of colons costs nothing.
    for (i, _) in s.match_indices(": ").take(if depth == 0 { 6 } else { 0 }) {
        let tail = &s[i + 2..];
        let v = message_in(l, tail, depth + 1);
        if v != tail {
            return Cow::Owned(format!("{}: {v}", &s[..i]));
        }
    }
    Cow::Borrowed(s)
}

/// A warning that was made a sentence, with its capital and its full stop, as it was before: so it is in the table.
fn unfinished(s: &str) -> Option<String> {
    let mut c = s.strip_suffix('.')?.chars();
    let first = c.next().filter(|c| c.is_uppercase())?;
    Some(first.to_lowercase().chain(c).collect())
}
fn finished(s: &str) -> String {
    let mut c = s.chars();
    c.next().into_iter().flat_map(char::to_uppercase).chain(c).chain(['.']).collect()
}

/// What each `{}` of a template stands for in `s`, if `s` was made with it.
fn captures<'a>(template: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = template.split("{}");
    let mut rest = s.strip_prefix(parts.next()?)?;
    let mut v = vec![];
    let mut parts = parts.peekable();
    while let Some(p) = parts.next() {
        let at = if parts.peek().is_none() { rest.len().checked_sub(p.len()).filter(|_| rest.ends_with(p))? } else { rest.find(p)? };
        v.push(&rest[..at]);
        rest = &rest[at + p.len()..];
    }
    Some(v)
}

/// A key combination as the interface language writes it: `Ctrl+O` is `Strg+O` in German
/// (the table gives the ones with other key names, like `Ctrl+Mayús+S`).
/// On a Mac, `⌘O` and `⇧⌘S`.
pub fn shortcut(s: &str) -> Cow<'_, str> {
    if MAC {
        return Cow::Owned(crate::platform::rules::mac_shortcut(s, |k| trc("tecla", k)));
    }
    let l = lang();
    if l == Lang::Es || s.len() < 2 {
        return Cow::Borrowed(s);
    }
    // Key by key; the last one can be `+` itself.
    let cut = s.char_indices().next_back().and_then(|(i, _)| s[..i].rfind('+')).map_or(0, |i| i + 1);
    let mut o = String::with_capacity(s.len() + 8);
    for k in s[..cut].split('+').filter(|k| !k.is_empty()) {
        o.push_str(if l == Lang::De && k == "Ctrl" { "Strg" } else { trc("tecla", k) });
        o.push('+');
    }
    o.push_str(trc("tecla", &s[cut..]));
    Cow::Owned(o)
}

/// [`tr`] for a word whose translation depends on where it is: the table key is
/// `context::Spanish` (Spanish "Horizontal" is "Landscape" for paper, "Horizontal" for alignment).
pub fn trc<'a>(context: &str, s: &'a str) -> &'a str {
    let l = lang();
    if l == Lang::Es {
        return s;
    }
    table(l).get(&[context, "::", s]).unwrap_or_else(|| translate(l, s))
}

/// A style of a text, from the name `document` gives it: those of Word and LibreOffice have one in
/// each language and those of the user (`own`) stay as they are. Only what is shown: the file
/// keeps the name it had.
pub fn style_name(name: &str, own: bool) -> String {
    if own {
        return name.into();
    }
    for t in ["Título {}", "Índice {}", "Índice alfabético {}"] {
        if let Some(n) = name.strip_prefix(&t[..t.len() - 2]).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
            return tr(t).replace("{}", n);
        }
    }
    trc("estilo", name).into()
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
    assert!(!s.contains(OWN), "the mark of a name is drawn: {s:?}");
    assert!(!s.contains("::") || !tests::has_context(s), "the context of a text is drawn: {s:?}");
    DRAWN.with(|d| d.borrow_mut().push(s.to_string()));
}
#[cfg(test)]
pub fn take_drawn() -> Vec<String> {
    DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const EN_SOURCE: &str = include_str!("../i18n/en.tsv");
    const EN_ENGINE: &str = include_str!("../i18n/engine/en.tsv");
    fn unescape(s: &str) -> String {
        s.replace("\\\\", "\0").replace("\\n", "\n").replace("\\t", "\t").replace('\0', "\\")
    }
    /// Whether a text still has in front what says where its translation goes (`papel::Vertical`).
    pub(super) fn has_context(s: &str) -> bool {
        static CONTEXTS: OnceLock<std::collections::HashSet<&str>> = OnceLock::new();
        let known = CONTEXTS.get_or_init(|| entries(EN_SOURCE).filter_map(|e| Some(e.0.split_once("::")?.0)).filter(|c| c.chars().all(char::is_alphabetic)).chain(["propio"]).collect());
        s.match_indices("::").any(|(i, _)| known.contains(s[..i].rsplit(|c: char| !c.is_alphabetic()).next().unwrap_or("")))
    }
    /// Lines of a table: `(Spanish, translation, line number)`, without comments or blanks.
    fn entries(s: &str) -> impl Iterator<Item = (&str, &str, usize)> {
        s.lines().enumerate().filter(|(_, l)| !l.is_empty() && !l.starts_with('#')).map(|(i, l)| {
            let (es, tr) = l.split_once('\t').unwrap_or((l, ""));
            (es, tr, i + 1)
        })
    }

    /// In Spanish a text is drawn as it is in the code, so one with its context in front (`papel::Vertical`)
    /// has to go through `menus::named`: the tables of the menus and of the ribbon do.
    #[test]
    fn a_context_is_never_seen() {
        fn sources(d: &std::path::Path, v: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() {
                    sources(&e, v);
                } else if e.extension().is_some_and(|x| x == "rs") {
                    v.push(e);
                }
            }
        }
        let mut files = vec![];
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        ["app", "spreadsheet", "ooxml", "presentation", "document", "odf"].iter().for_each(|c| sources(&crates.join(c).join("src"), &mut files));
        assert!(files.len() > 500);
        for f in files {
            let name = f.to_string_lossy().replace('\\', "/");
            if ["/menus/table.rs", "/menus/table/ribbon.rs", "/app/src/lang.rs", "/ui/guide.rs", "/my_bars/own.rs"].iter().any(|t| name.ends_with(t)) || name.contains("tests") {
                continue;
            }
            for l in std::fs::read_to_string(&f).unwrap().lines() {
                // Where a list has them, what draws it names them.
                if l.starts_with("const NAMES") && name.ends_with("shared/diagram.rs") {
                    continue;
                }
                for (i, _) in l.match_indices('"') {
                    let rest = &l[i + 1..];
                    let text = &rest[..rest.find('"').unwrap_or(0)];
                    let key = text.find("::").is_some_and(|k| has_context(&text[..k + 2]) && text[..k].chars().all(char::is_alphabetic));
                    assert!(!key || l[..i].ends_with("named("), "{name}: {text}");
                }
            }
        }
        for l in Lang::ALL {
            for (es, _, _) in entries(EN_SOURCE).filter(|e| has_context(e.0)) {
                assert!(!in_language(l, es).contains("::") || l == Lang::Es, "{} {es}", l.code());
            }
        }
        assert!(has_context("Tipo: papel::Vertical") && !has_context("std::fmt") && !has_context("a :: b"));
    }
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

    /// Messages of the other crates, with data and other messages inside.
    #[test]
    fn engine_messages() {
        let en = |s: &str| message_in(Lang::En, s, 0).into_owned();
        assert_eq!(en("gráfico 3D mostrado en plano"), "3D chart shown flat");
        assert_eq!(en("la forma cloud se ve como un rectángulo"), "the shape cloud is shown as a rectangle");
        assert_eq!(en("El archivo está dañado o no es válido: no es un documento de Word."), "The file is damaged or not valid: not a Word document.");
        assert_eq!(en("Hoja1: 12 fórmulas sin resultado guardado: se muestra la fórmula"), "Hoja1: 12 formulas without a saved result: the formula is shown");
        assert_eq!(en("Not saved: No se pudo leer el archivo: no tienes permiso."), "Not saved: The file could not be read: you do not have permission.");
        assert_eq!(en("nada que ver: 1 de 2"), "nada que ver: 1 de 2");
        assert_eq!(en(""), "");
        // Hostile text costs little.
        let long = "a: ".repeat(600);
        assert_eq!(en(&long), long);
        assert_eq!(captures("{} de «{}»", "la celda B2 de «Hoja de 3»"), Some(vec!["la celda B2", "Hoja de 3"]));
        assert_eq!(captures("a{}a", "a"), None);
        for (es, tr, n) in entries(EN_ENGINE) {
            assert_eq!(es.matches("{}").count(), tr.matches("{}").count(), "engine/en.tsv line {n}");
            assert!(!tr.is_empty(), "engine/en.tsv line {n}");
        }
    }

    /// The converters make a sentence of what they lost: it is the same message, with a capital and a full stop.
    #[test]
    fn messages_made_a_sentence() {
        let mut n = 0;
        for l in Lang::ALL.into_iter().filter(|l| *l != Lang::Es) {
            for (es, _, _) in entries(EN_ENGINE).filter(|e| !e.0.ends_with('.') && e.0.starts_with(char::is_lowercase)) {
                let es = unescape(es).replace("{}", "7");
                let said = message_in(l, &finished(&es), 0).into_owned();
                assert_eq!(said, finished(&message_in(l, &es, 0)), "{}: {es}", l.code());
                n += 1;
            }
        }
        assert!(n > 5000, "{n}");
        let en = |s: &str| message_in(Lang::En, s, 0).into_owned();
        assert_eq!(en("Algunas animaciones se cambian por la más parecida."), "Some animations are replaced with the closest one.");
        assert_eq!(en("Hoja1: Algunas animaciones se cambian por la más parecida."), "Hoja1: Some animations are replaced with the closest one.");
        assert_eq!(en("Texto de un usuario."), "Texto de un usuario.");
    }

    /// The engine messages in French and German, with data inside, and every language table
    /// with the same `{}` holes as the Spanish key.
    #[test]
    fn engine_messages_translated() {
        let fr = |s: &str| message_in(Lang::Fr, s, 0).into_owned();
        let de = |s: &str| message_in(Lang::De, s, 0).into_owned();
        assert_eq!(fr("ya hay un marcador «x»"), "il existe déjà un signet «\u{a0}x\u{a0}»");
        assert_eq!(de("ya hay un marcador «x»"), "es gibt bereits ein Lesezeichen „x“");
        assert_eq!(de("El archivo está dañado o no es válido: no es un documento de Word."), "Die Datei ist beschädigt oder ungültig: kein Word-Dokument.");
        assert_eq!(fr("la celda B2 de «Hoja de 3»"), "la cellule B2 de «\u{a0}Hoja de 3\u{a0}»");
        for l in Lang::ALL.into_iter().filter(|l| !matches!(l, Lang::Es | Lang::En)) {
            for (es, _, n) in entries(EN_ENGINE) {
                let key = unescape(es);
                let tr = table(l).get(&[&key]).unwrap_or_else(|| panic!("{} lacks engine/en.tsv line {n}", l.code()));
                assert_eq!(key.matches("{}").count(), tr.matches("{}").count(), "{} engine/en.tsv line {n}", l.code());
            }
        }
    }

    #[test]
    fn language_codes() {
        assert_eq!(code("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(code("es-419"), Some(Lang::Es));
        assert_eq!(code("ES"), Some(Lang::Es));
        assert_eq!(code("en_GB.UTF-8"), Some(Lang::En));
        assert_eq!(code("C"), Some(Lang::En));
        assert_eq!(code("fr_FR"), Some(Lang::Fr));
        assert_eq!(code("de_AT.UTF-8"), Some(Lang::De));
        assert_eq!(code("it"), Some(Lang::It));
        assert_eq!(code("pt_PT.UTF-8"), Some(Lang::Pt));
        assert_eq!(code("pt-BR"), Some(Lang::PtBr));
        assert_eq!(code("ca_ES@valencia"), Some(Lang::Ca));
        assert_eq!(code("ca-ES-valencia"), Some(Lang::Ca));
        assert_eq!((code("gl_ES"), code("eu_ES.UTF-8"), code("nl_BE"), code("pl")), (Some(Lang::Gl), Some(Lang::Eu), Some(Lang::Nl), Some(Lang::Pl)));
        assert_eq!((code("ast_ES"), supported("ast_ES"), supported("ja")), (Some(Lang::En), None, None));
        assert_eq!(code(""), None);
        for l in Lang::ALL {
            assert_eq!(code(l.code()), Some(l));
        }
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
        assert_eq!(a("idioma_interfaz=pt-BR\n"), Some(Lang::PtBr));
        assert_eq!(a("idioma_interfaz=ca\n"), Some(Lang::Ca));
    }

    #[test]
    fn other_languages_translate() {
        let case = |l: Lang, es: &str, want: &str| {
            set_global(l);
            assert_eq!(tr(es), want, "{l:?}");
        };
        case(Lang::Fr, "Archivo ▾", "Fichier ▾");
        case(Lang::De, "Archivo ▾", "Datei ▾");
        case(Lang::It, "Herramientas ▾", "Strumenti ▾");
        case(Lang::Pt, "Archivo ▾", "Ficheiro ▾");
        // pt-BR: its own line where it differs, the pt one where not.
        case(Lang::PtBr, "Archivo ▾", "Arquivo ▾");
        case(Lang::PtBr, "Datos ▾", "Dados ▾");
        case(Lang::Ca, "Ayuda ▾", "Ajuda ▾");
        case(Lang::Gl, "Archivo ▾", "Ficheiro ▾");
        case(Lang::Eu, "Archivo ▾", "Fitxategia ▾");
        case(Lang::Nl, "Archivo ▾", "Bestand ▾");
        case(Lang::Pl, "Archivo ▾", "Plik ▾");
        set_global(Lang::De);
        assert_eq!((shortcut("Ctrl+O"), shortcut("Ctrl+Mayús+S")), ("Strg+O".into(), "Strg+Umschalt+S".into()));
        set_global(Lang::Fr);
        assert_eq!((shortcut("Ctrl+O"), shortcut("Ctrl+Mayús+S")), ("Ctrl+O".into(), "Ctrl+Maj+S".into()));
        assert_eq!(trf!("Página {} de {}", 2, 7), "Page 2 sur 7");
        assert_eq!(trc("papel", "Horizontal"), "Paysage");
        assert_eq!(tr("algo que no está"), "algo que no está");
        set_global(Lang::Es);
    }

    /// Each language table on disk: no duplicates, no keys en.tsv lacks, the same
    /// placeholders and edge spaces as the key; full tables (not pt-BR) miss nothing.
    /// And the packed copy in the binary says the same.
    #[test]
    fn every_language_table() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/i18n");
        let keys: Vec<&str> = entries(EN_SOURCE).map(|e| e.0).collect();
        let gaps = |s: &str| format_value(s, &[&"\u{1}", &"\u{1}", &"\u{1}", &"\u{1}", &"\u{1}"]).matches('\u{1}').count();
        let mut failures = vec![];
        for l in Lang::ALL.into_iter().filter(|l| !matches!(l, Lang::Es | Lang::En)) {
            let text = std::fs::read_to_string(format!("{dir}/{}.tsv", l.code())).unwrap();
            let mut seen = HashMap::new();
            for (es, tr, n) in entries(&text) {
                let at = format!("{}.tsv line {n}", l.code());
                if !keys.contains(&es) {
                    failures.push(format!("{at}: not in en.tsv"));
                }
                if tr.trim().is_empty() || tr.contains('\t') {
                    failures.push(format!("{at}: empty or more than one tab"));
                }
                if gaps(es) != gaps(tr) {
                    failures.push(format!("{at}: placeholders differ"));
                }
                if tr.starts_with(' ') != es.starts_with(' ') || tr.ends_with(' ') != es.ends_with(' ') {
                    failures.push(format!("{at}: leading or trailing spaces differ"));
                }
                if let Some(m) = seen.insert(es, n) {
                    failures.push(format!("{at}: duplicate of line {m}"));
                }
            }
            if l != Lang::PtBr && seen.len() != keys.len() {
                failures.push(format!("{}.tsv: {} of {} entries", l.code(), seen.len(), keys.len()));
            }
            for (k, _, n) in entries(EN_SOURCE) {
                let want = entries(&text).find(|e| e.0 == k).map(|e| unescape(e.1));
                if want.is_some() && table(l).0.get(entry(&[&unescape(k)]).unwrap()) != want.as_deref() {
                    failures.push(format!("{}: packed copy differs for en.tsv line {n}", l.code()));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// The first table costs one inflate and one parse: well under a millisecond in release.
    #[test]
    fn table_load_cost() {
        let t = testdir::CpuTimer::start();
        let n = table(Lang::De).0.ends.len();
        let took = t.elapsed();
        eprintln!("German table: {n} entries in {took:?}");
        assert!(n >= entries(EN_SOURCE).count() - 5);
        if !cfg!(debug_assertions) {
            assert!(took.as_millis() < 20);
        }
    }

    /// Every key is found by its number, and no text of another kind is.
    #[test]
    fn keys_by_number() {
        let mut keys: Vec<String> = entries(EN_ENGINE).chain(entries(EN_SOURCE)).map(|e| unescape(e.0)).collect();
        let mut found: Vec<usize> = keys.iter().map(|k| entry(&[k]).unwrap_or_else(|| panic!("{k}"))).collect();
        keys.sort();
        keys.dedup();
        found.sort();
        found.dedup();
        assert_eq!((found.len(), keys.len()), (ENTRIES, ENTRIES));
        assert_eq!(entry(&["papel", "::", "Horizontal"]), entry(&["papel::Horizontal"]));
        for i in 0..200_000u32 {
            assert_eq!(entry(&["celda ", &i.to_string()]), None);
        }
        assert_eq!((entry(&[]), entry(&[""])), (None, None));
    }

    /// The table must load cleanly: no duplicates, no empty side, same placeholders.
    #[test]
    fn table_without_duplicates_or_gaps() {
        let mut seen: HashMap<String, usize> = HashMap::new();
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

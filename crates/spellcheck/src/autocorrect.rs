//! AutoCorrect while typing, with LibreOffice's rules and defaults: pure functions on the
//! text before the cursor, so every app (Writer, Calc cells, Impress text) shares them.
//! They only look at the end of that text, never at the whole document.
use std::collections::{BTreeMap, BTreeSet};

/// Which rules are on. Everything but word completion, as in LibreOffice.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub sentence_case: bool,
    pub two_initial_caps: bool,
    pub replace: bool,
    pub double_quotes: bool,
    pub single_quotes: bool,
    pub dashes: bool,
    /// `*bold*` and `_underline_` (only in text documents).
    pub bold_underline: bool,
    /// Web and mail addresses become hyperlinks (only in text documents).
    pub links: bool,
    /// Word completion (only in text documents): off by default, like a quiet editor.
    pub complete: bool,
    /// «- » or «1. » start a list, and «---» draws a line (only in text documents).
    pub lists: bool,
    /// In French, no-break spaces inside « » and before `: ; ! ?` (only in text documents).
    pub french_spaces: bool,
    /// «-->» and «==>» become arrows as they are typed, and «<--» and «<==» when they end.
    pub arrows: bool,
    /// The spaces around a word that is cut, pasted or dragged (only in text documents).
    pub word_spaces: bool,
}
impl Default for Options {
    fn default() -> Self {
        Options { sentence_case: true, two_initial_caps: true, replace: true, double_quotes: true, single_quotes: true, dashes: true, bold_underline: true, links: true, complete: false, lists: true, french_spaces: true, arrows: true, word_spaces: true }
    }
}
/// Settings keys, in the order the options dialog lists them, with their labels.
pub const KEYS: [(&str, &str); 13] = [
    ("mayuscula_frase", "Poner en mayúscula la primera letra de cada frase"),
    ("dos_mayusculas", "Corregir DOs MAyúsculas iniciales"),
    ("reemplazar", "Usar la tabla de reemplazo"),
    ("comillas_dobles", "Comillas dobles tipográficas"),
    ("comillas_simples", "Comillas simples y apóstrofo tipográficos"),
    ("guiones", "Reemplazar guiones (-- y « - » por –)"),
    ("negrita_subrayado", "*Negrita* y _subrayado_ automáticos"),
    ("enlaces", "Reconocer direcciones web y de correo"),
    ("completar", "Completar palabras"),
    ("listas", "Empezar una lista con «- » o «1. », y trazar una línea con «---»"),
    ("espacios_frances", "En francés, espacios de no separación ante : ; ! ? y en « »"),
    ("flechas", "Cambiar --> , ==> , <-- y <== por flechas"),
    ("espacios_palabras", "Ajustar los espacios al cortar, pegar o arrastrar palabras"),
];
/// Written with two capitals on purpose: units, protocols and German taxes.
const TWO_CAPS: [&str; 14] = ["MHz", "GHz", "THz", "KHz", "MWh", "GWh", "TWh", "IPv", "USt", "ESt", "KSt", "GSt", "VSt", "LSt"];
impl Options {
    pub fn field(&mut self, key: &str) -> Option<&mut bool> {
        Some(match key {
            "mayuscula_frase" => &mut self.sentence_case,
            "dos_mayusculas" => &mut self.two_initial_caps,
            "reemplazar" => &mut self.replace,
            "comillas_dobles" => &mut self.double_quotes,
            "comillas_simples" => &mut self.single_quotes,
            "guiones" => &mut self.dashes,
            "negrita_subrayado" => &mut self.bold_underline,
            "enlaces" => &mut self.links,
            "completar" => &mut self.complete,
            "listas" => &mut self.lists,
            "espacios_frances" => &mut self.french_spaces,
            "flechas" => &mut self.arrows,
            "espacios_palabras" => &mut self.word_spaces,
            _ => return None,
        })
    }
    pub fn value(&self, key: &str) -> bool {
        self.clone().field(key).is_some_and(|b| *b)
    }
    /// Reads `clave=on|no` lines; unknown keys and lines are ignored.
    pub fn read(&mut self, text: &str) {
        for l in text.lines() {
            if let Some((k, v)) = l.trim().split_once('=') {
                if let Some(b) = self.field(k.trim()) {
                    *b = v.trim() != "no";
                }
            }
        }
    }
    pub fn write(&self) -> String {
        KEYS.iter().map(|(k, _)| format!("{k}={}\n", if self.value(k) { "si" } else { "no" })).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Bold,
    Underline,
}
/// Replace bytes `from..until` of the text given to `on_type` with `text`.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub from: usize,
    pub until: usize,
    pub text: String,
    pub style: Option<Style>,
    /// The new text becomes a hyperlink to this address.
    pub link: Option<String>,
}
/// Where the text is typed: a spreadsheet cell gets neither styles nor links, and is left
/// alone when it is a formula or looks like a number or a date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Text,
    Cell,
}

/// Replacement table of one language: what is typed, and what it becomes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    even_pages: BTreeMap<String, String>,
    /// Abbreviations of one's own, after which no sentence starts, without the last full stop.
    pub abbreviations: BTreeSet<String>,
    /// Words that do have two initial capitals.
    pub capitals: BTreeSet<String>,
    /// Quotes instead of those of the language: the double ones and the single ones.
    pub double: Option<[char; 2]>,
    pub single: Option<[char; 2]>,
}
/// Quotes to choose from.
pub const DOUBLE_QUOTES: [[char; 2]; 5] = [['“', '”'], ['«', '»'], ['„', '“'], ['„', '”'], ['”', '”']];
pub const SINGLE_QUOTES: [[char; 2]; 5] = [['‘', '’'], ['‹', '›'], ['‚', '‘'], ['‚', '’'], ['’', '’']];
/// Most exceptions of each kind that are kept.
const MAX_EXCEPTIONS: usize = 5000;
/// Common to every language (as in LibreOffice's lists).
const SYMBOLS: [(&str, &str); 14] = [
    ("(c)", "©"),
    ("(C)", "©"),
    ("(r)", "®"),
    ("(R)", "®"),
    ("(tm)", "™"),
    ("(TM)", "™"),
    ("->", "→"),
    ("<-", "←"),
    ("=>", "⇒"),
    ("<=>", "⇔"),
    ("1/2", "½"),
    ("1/4", "¼"),
    ("3/4", "¾"),
    ("+-", "±"),
];
/// Typos and missing accents where the wrong form is never a word of its own.
const SPANISH: [(&str, &str); 33] = [
    ("qeu", "que"),
    ("porqeu", "porque"),
    ("aunqeu", "aunque"),
    ("tambien", "también"),
    ("despues", "después"),
    ("ademas", "además"),
    ("atras", "atrás"),
    ("jamas", "jamás"),
    ("quizas", "quizás"),
    ("aqui", "aquí"),
    ("alli", "allí"),
    ("asi", "así"),
    ("facil", "fácil"),
    ("dificil", "difícil"),
    ("util", "útil"),
    ("ningun", "ningún"),
    ("algun", "algún"),
    ("tambíen", "también"),
    ("informacion", "información"),
    ("situacion", "situación"),
    ("educacion", "educación"),
    ("atencion", "atención"),
    ("razon", "razón"),
    ("corazon", "corazón"),
    ("camion", "camión"),
    ("cancion", "canción"),
    ("dias", "días"),
    ("telefono", "teléfono"),
    ("musica", "música"),
    ("pagína", "página"),
    ("hechar", "echar"),
    ("expontaneo", "espontáneo"),
    ("ezquema", "esquema"),
];
const ENGLISH: [(&str, &str); 30] = [
    ("teh", "the"),
    ("adn", "and"),
    ("i", "I"),
    ("im", "I'm"),
    ("ive", "I've"),
    ("dont", "don't"),
    ("doesnt", "doesn't"),
    ("didnt", "didn't"),
    ("isnt", "isn't"),
    ("cant", "can't"),
    ("couldnt", "couldn't"),
    ("wouldnt", "wouldn't"),
    ("shouldnt", "shouldn't"),
    ("youre", "you're"),
    ("thier", "their"),
    ("wich", "which"),
    ("becuase", "because"),
    ("untill", "until"),
    ("accross", "across"),
    ("recieve", "receive"),
    ("beleive", "believe"),
    ("seperate", "separate"),
    ("definately", "definitely"),
    ("occured", "occurred"),
    ("tommorow", "tomorrow"),
    ("tomorow", "tomorrow"),
    ("acheive", "achieve"),
    ("goverment", "government"),
    ("wierd", "weird"),
    ("alot", "a lot"),
];

/// `es-ES`, `es_ES` or `ES` → `es`.
pub fn language(lang: &str) -> String {
    lang.trim().split(['-', '_']).next().unwrap_or("").to_ascii_lowercase()
}

impl Table {
    /// The table that ships for a language (`es`, `en`…); others get the symbols only.
    pub fn default_value(lang: &str) -> Table {
        let mut t = Table::default();
        let own: &[(&str, &str)] = match language(lang).as_str() {
            "es" => &SPANISH,
            "en" => &ENGLISH,
            _ => &[],
        };
        for (a, b) in SYMBOLS.iter().chain(own) {
            if a != b && !a.contains(' ') {
                t.even_pages.insert(a.to_string(), b.to_string());
            }
        }
        t
    }
    /// One `typed<TAB>replacement` per line; the exceptions and the quotes have no tab, so that a
    /// version that does not know them skips them. So are bad lines.
    pub fn from_text(s: &str) -> Table {
        let mut t = Table::default();
        for l in s.lines().take(20_000) {
            if let Some((a, b)) = l.split_once('\t') {
                let _ = t.set(a, b);
                continue;
            }
            let Some((k, v)) = l.split_once(' ') else { continue };
            let pair = |of: &[[char; 2]; 5]| of.iter().find(|q| v.chars().eq(q.iter().copied())).copied();
            match k {
                "abreviatura" => drop(t.add_exception(false, v)),
                "mayusculas" => drop(t.add_exception(true, v)),
                "dobles" => t.double = pair(&DOUBLE_QUOTES),
                "simples" => t.single = pair(&SINGLE_QUOTES),
                _ => {}
            }
        }
        t
    }
    pub fn to_text(&self) -> String {
        let quotes = [("dobles", self.double), ("simples", self.single)].into_iter().filter_map(|(k, q)| q.map(|[a, b]| format!("{k} {a}{b}\n")));
        let own = self.abbreviations.iter().map(|a| format!("abreviatura {a}\n")).chain(self.capitals.iter().map(|a| format!("mayusculas {a}\n")));
        self.even_pages.iter().map(|(a, b)| format!("{a}\t{b}\n")).chain(quotes).chain(own).collect()
    }
    /// Adds an exception: an abbreviation, or (`capitals`) a word with two initial capitals.
    /// Returns it as it is kept.
    pub fn add_exception(&mut self, capitals: bool, w: &str) -> Result<String, String> {
        let w = w.trim();
        let w = if capitals { w.to_string() } else { w.trim_end_matches('.').to_lowercase() };
        if w.is_empty() || w.contains(char::is_whitespace) || w.chars().count() > 80 {
            return Err("la excepción debe ser una sola palabra, sin espacios".into());
        }
        let v = if capitals { &mut self.capitals } else { &mut self.abbreviations };
        if v.len() >= MAX_EXCEPTIONS {
            return Err("hay demasiadas excepciones".into());
        }
        v.insert(w.clone());
        Ok(w)
    }
    pub fn remove_exception(&mut self, capitals: bool, w: &str) -> bool {
        if capitals { self.capitals.remove(w) } else { self.abbreviations.remove(w) }
    }
    /// The text ends in an abbreviation of one's own.
    fn ends_in_abbreviation(&self, s: &str) -> bool {
        if self.abbreviations.is_empty() {
            return false;
        }
        let w = s.rsplit(char::is_whitespace).next().unwrap_or("").trim_start_matches(|c| OPENERS.contains(c));
        self.abbreviations.contains(&w.trim_end_matches('.').to_lowercase())
    }
    pub fn find(&self, de: &str) -> Option<&str> {
        self.even_pages.get(de).map(String::as_str)
    }
    pub fn list(&self) -> Vec<(&str, &str)> {
        self.even_pages.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
    }
    pub fn len(&self) -> usize {
        self.even_pages.len()
    }
    pub fn is_empty(&self) -> bool {
        self.even_pages.is_empty()
    }
    /// Adds or changes an entry. What is typed is one word (it is matched when it ends).
    pub fn set(&mut self, de: &str, a: &str) -> Result<(), String> {
        let (de, a) = (de.trim(), a.trim());
        if de.is_empty() || de.contains(char::is_whitespace) {
            return Err("lo que se escribe debe ser una sola palabra, sin espacios".into());
        }
        if a.is_empty() || a.contains(['\t', '\n', '\r']) || de.chars().count() > 80 || a.chars().count() > 200 {
            return Err("ese reemplazo no vale".into());
        }
        self.even_pages.insert(de.to_string(), a.to_string());
        Ok(())
    }
    pub fn remove(&mut self, de: &str) -> bool {
        self.even_pages.remove(de).is_some()
    }
}

/// Opening and closing typographic quotes of a language: double, then single.
pub fn quotes(lang: &str) -> [char; 4] {
    let swiss = lang.to_ascii_uppercase().ends_with("CH");
    match language(lang).as_str() {
        "de" | "fr" | "it" if swiss => ['«', '»', '‹', '›'],
        "de" | "cs" | "sk" | "sl" | "bg" | "lt" | "et" | "is" => ['„', '“', '‚', '‘'],
        "fr" | "nb" | "nn" | "no" | "el" => ['«', '»', '‘', '’'],
        "ru" | "uk" | "be" => ['«', '»', '„', '“'],
        "pl" | "hr" => ['„', '”', '‚', '’'],
        "hu" => ['„', '”', '»', '«'],
        "ro" => ['„', '”', '«', '»'],
        "sv" | "fi" => ['”', '”', '’', '’'],
        // es-ES in LibreOffice uses the English ones too.
        _ => ['“', '”', '‘', '’'],
    }
}

/// What each language writes with a full stop in the middle of a sentence; the first ones, all.
/// Those that are also a word that may end one, such as «mar.», are not here.
#[rustfmt::skip]
const ABBREVIATIONS: [(&str, &[&str]); 12] = [
    ("", &[
        "etc", "sr", "sra", "srta", "sres", "dr", "dra", "ud", "uds", "vd", "vds", "d", "dña", "pág", "págs", "núm", "núms", "cap", "caps", "ej", "aprox", "tel", "av",
        "avda", "fig", "figs", "vol", "vols", "vs", "cf", "pp", "c", "mr", "mrs", "ms", "st", "min", "seg", "máx", "mín", "cit", "ibid", "ibíd", "íbid",
    ]),
    ("en", &[
        "no", "nos", "approx", "dept", "inc", "ltd", "jr", "art", "ed", "eds", "prof", "gen", "rev", "ave", "blvd", "misc", "min", "max", "jan", "feb", "apr", "jul", "aug",
        "sept", "oct", "nov", "dec", "tue", "tues", "thu", "thurs", "fri", "corp", "assn", "assoc", "capt", "col", "cont", "est", "ext", "govt", "gov", "hwy", "intl", "lt",
        "messrs", "mgr", "mt", "natl", "pvt", "rd", "ref", "refs", "sec", "secs", "sgt", "sr", "ste", "supt", "univ", "ch", "chap", "chaps", "para", "paras", "al", "tbsp",
        "tsp", "oz", "lb", "lbs", "ft", "hr", "hrs", "mins", "yr", "yrs", "wk", "wks", "sq", "esq", "dist", "div", "viz", "pt", "pts",
    ]),
    ("es", &[
        "art", "arts", "ed", "eds", "dpto", "prov", "pza", "tfno", "tlf", "tlfno", "telf", "teléf", "izq", "izqda", "dcha", "dcho", "prof", "profa", "admón", "ctra",
        "depto", "vto", "vta", "ntra", "ntro", "excmo", "excma", "ilmo", "ilma", "ene", "feb", "febr", "abr", "jun", "jul", "ago", "agto", "sep", "sept", "oct", "nov",
        "dic", "lun", "mié", "miérc", "jue", "vie", "sáb", "dom", "atte", "cta", "ctas", "cía", "cías", "gral", "hno", "hnos", "hna", "hnas", "lcdo", "lcda", "lic",
        "licda", "ing", "arq", "rte", "sto", "sta", "tít", "trad", "nro", "nros", "ref", "refs", "bibl", "cód", "entlo", "obs", "párr", "párrs", "pdte", "pdta",
        "pral", "ppal", "urb", "apdo", "bco", "pte", "ptas", "mons", "fdo", "rev", "coord", "comp", "cts", "sig", "sigs", "ss", "esc", "edif", "int", "ext", "dtor",
        "dtora", "admr", "dto", "imp", "impr", "incl",
    ]),
    ("ca", &[
        "art", "arts", "ed", "pàg", "pàgs", "núm", "núms", "tel", "prof", "màx", "mín", "pl", "ctra", "dta", "esq", "gen", "febr", "abr", "jul", "ag", "oct", "nov", "des",
        "aprox", "avgda", "cia", "dept", "gral", "hble", "mn", "ntra", "pça", "ref", "trad", "urb", "vegeu", "exp", "sts",
    ]),
    ("gl", &[
        "art", "arts", "ed", "páx", "páxs", "prof", "profa", "máx", "mín", "pza", "dta", "esq", "feb", "abr", "xuñ", "xul", "ago", "out", "nov", "dec", "tfno",
        "depto", "núm", "núms", "ctra", "dna", "ref",
    ]),
    ("pt", &[
        "art", "arts", "ed", "prof", "profa", "exmo", "exma", "máx", "mín", "ref", "refs", "séc", "sécs", "jan", "fev", "abr", "mai", "jun", "jul", "ago", "set", "out",
        "nov", "dez", "ex", "eng", "arq", "dept", "depto", "ltda", "cia", "cód", "fls", "fl", "obs", "sto", "sta", "trad", "tel", "dto", "esq",
    ]),
    ("de", &[
        "usw", "usf", "uswusf", "bzw", "bspw", "ca", "nr", "nrn", "str", "evtl", "ggf", "ggfs", "inkl", "exkl", "einschl", "zzgl", "mio", "mrd", "vgl", "bzgl", "abs",
        "geb", "gest", "std", "hr", "fr", "prof", "bd", "bde", "hrsg", "sog", "tgl", "mtl", "jan", "feb", "apr", "aug", "sept", "okt", "nov", "dez", "dipl", "ing",
        "inh", "mwst", "max", "allg", "bes", "betr", "bez", "entspr", "ehem", "gem", "gez", "gegr", "jh", "jhd", "kath", "evang", "lt", "mind", "od", "pos", "spez", "stk",
        "urspr", "verh", "versch", "vorm", "wg", "zz", "zzt", "ztg", "abb", "abt", "anm", "aufl", "kap", "kl", "lfd", "tel", "frl", "fa", "forts", "hbf", "kfm",
        "nachm", "nördl", "österr", "südl", "westl", "östl", "zit", "ztr", "dgl", "beil", "ev", "ff",
    ]),
    ("fr", &[
        "art", "arts", "ed", "éd", "éds", "env", "réf", "tél", "chap", "max", "janv", "févr", "avr", "juil", "oct", "nov", "déc", "ex", "bd", "boul", "dépt",
        "fasc", "hab", "ibid", "ill", "inéd", "obs", "op", "cit", "quest", "suiv", "sup", "trad", "vol", "bibliogr", "prof", "apr", "ing", "gal", "st", "ste", "ets", "cie",
    ]),
    ("it", &[
        "ecc", "dott", "ing", "sig", "sigg", "pag", "pagg", "art", "artt", "ed", "avv", "prof", "proff", "rag", "geom", "arch", "spett", "egr", "gent", "rif", "nr", "genn",
        "gen", "febbr", "feb", "apr", "giu", "lug", "ag", "sett", "ott", "nov", "dic", "ca", "cfr", "es", "figg", "ord", "prov", "qc", "rev", "segg", "tab",
        "trad", "voll", "uff", "capp", "cod", "all", "gg", "mitt", "oss",
    ]),
    ("nl", &[
        "enz", "bijv", "bv", "blz", "nr", "nrs", "mevr", "mw", "dhr", "ca", "incl", "excl", "resp", "jl", "afd", "prof", "max", "jan", "feb", "mrt", "apr", "aug", "sept",
        "okt", "nov", "dec", "evt", "drs", "ir", "ing", "ong", "pag", "vgl", "zgn", "art", "hfst", "afb", "aant", "jhr", "mln", "mld", "gem", "bijl", "str", "tel", "cq",
    ]),
    ("pl", &[
        "np", "itd", "itp", "ul", "tzw", "tzn", "tj", "ok", "nr", "str", "prof", "inż", "mgr", "hab", "godz", "al", "pl", "im", "sty", "lut", "kwi", "cze", "sie", "wrz",
        "paź", "gru", "tys", "mln", "mld", "lek", "med", "płk", "gen", "kpt", "św", "ks", "pw", "os", "poz", "rys", "ryc", "tab", "woj", "zob", "por", "red", "ww", "wg",
        "zw", "ob", "obr", "odc", "ang", "łac", "niem", "dot", "dosł", "ds", "pkt", "sek", "kl", "in", "br", "wyd", "rozdz",
    ]),
    ("eu", &[
        "zk", "zb", "or", "orr", "tel", "jn", "and", "adib", "urt", "ots", "api", "mai", "eka", "uzt", "abu", "ira", "urr", "aza", "abe", "etab", "al", "ib",
    ]),
];

/// The word before the full stop is an abbreviation or an initial: no new sentence.
pub fn is_abbreviation(before: &str, lang: &str) -> bool {
    let t = before.trim_end_matches('.');
    let last = |f: fn(char) -> bool| t.chars().rev().take(40).take_while(|c| f(*c)).collect::<Vec<_>>().into_iter().rev().collect::<String>();
    let lang = language(lang);
    let w = last(char::is_alphabetic);
    if w.is_empty() {
        // «Am 3. Mai»: these write the ordinals with a full stop.
        let n = last(|c| c.is_ascii_digit());
        return (1..=2).contains(&n.len()) && !t[..t.len() - n.len()].ends_with(['.', ',', ':', '/']) && matches!(lang.as_str(), "de" | "pl" | "eu");
    }
    let mut c = w.chars();
    let (a, b, more) = (c.next(), c.next(), c.next().is_some());
    // An initial, or the plural of one: «EE. UU.», «SS. MM.», «pp.».
    let doubled = !more && a == b && a.is_some_and(char::is_uppercase);
    let l = w.to_lowercase();
    b.is_none() || doubled || listed(&l, &lang)
}
/// Whether an abbreviation, in lower case, is one of the usual ones of a language.
fn listed(w: &str, lang: &str) -> bool {
    ABBREVIATIONS.iter().any(|(k, v)| (k.is_empty() || *k == lang) && v.contains(&w))
}
/// Whether the word of a text between those bytes is a usual abbreviation with its full stop, as in
/// «Uds.», or the end of one, as in «Sig.ra» and «dott.ssa»: dictionaries do not have them.
pub fn abbreviated(s: &str, (a, b): (usize, usize), lang: &str) -> bool {
    let (Some(before), Some(w), Some(after)) = (s.get(..a), s.get(a..b), s.get(b..)) else { return false };
    let lang = language(lang);
    if after.starts_with('.') && listed(&w.to_lowercase(), &lang) {
        return true;
    }
    let Some(t) = before.strip_suffix('.').filter(|_| w.len() <= 3 && w.chars().all(char::is_lowercase)) else { return false };
    let begin = t.char_indices().rev().take(20).take_while(|(_, c)| c.is_alphabetic()).last().map_or(t.len(), |c| c.0);
    begin < t.len() && listed(&t[begin..].to_lowercase(), &lang)
}

/// Ends a word: the corrections of that word happen when one of these is typed.
pub fn separator(c: char) -> bool {
    c.is_whitespace() || ",.;:!?)]}»”’".contains(c)
}
const OPENERS: &str = "¿¡([{\"'«“‘„‚‹";
const CLOSERS: &str = ")]}\"'»”’›.,;:!?…";

/// Address that becomes a link: its destination.
fn address(s: &str) -> Option<String> {
    let l = s.to_ascii_lowercase();
    let body = |p: &str| s.len() > p.len() + 2 && s[p.len()..].contains('.') || p == "mailto:" && s.len() > 9;
    for p in ["http://", "https://", "ftp://", "mailto:"] {
        if l.starts_with(p) && body(p) {
            return Some(s.to_string());
        }
    }
    if l.starts_with("www.") && s.len() > 6 && s[4..].contains('.') {
        return Some(format!("https://{s}"));
    }
    let (u, d) = s.split_once('@')?;
    let ok = !u.is_empty() && !d.starts_with('.') && !d.ends_with('.') && d.contains('.') && !d.contains('@') && s.chars().all(|c| c.is_alphanumeric() || "._%+-@".contains(c));
    ok.then(|| format!("mailto:{s}"))
}
fn looks_like_address(s: &str) -> bool {
    s.contains("://") || s.contains('@') || s.contains('\\') || s.to_ascii_lowercase().starts_with("www.") || s.matches('/').count() >= 2
}

/// Like `Table::find`, also for a capitalised word: `Teh` → `The`.
fn replacement(t: &Table, w: &str) -> Option<String> {
    if let Some(r) = t.find(w) {
        return Some(r.to_string());
    }
    let mut c = w.chars();
    let p = c.next()?;
    if p.is_uppercase() && c.clone().all(|x| !x.is_uppercase()) {
        let r = t.find(&w.to_lowercase())?;
        return Some(capitalize(r));
    }
    None
}
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
}

/// A word is about to end, or a quote was typed: what to change. `s` is the text from the
/// start of the paragraph (or of the cell) up to the cursor, with what was just typed at
/// the end; `start` says if `s` really starts a paragraph. Ranges are bytes of `s`.
pub fn on_type(s: &str, op: &Options, table: &Table, lang: &str, place: Place, start: bool) -> Option<Change> {
    let last_ch = s.chars().next_back()?;
    if place == Place::Cell {
        // Formulas, numbers, dates and the like are typed as they are.
        let c = s.trim_start().chars().next()?;
        if c.is_ascii_digit() || "=+-@".contains(c) {
            return None;
        }
    }
    let change = |from, until, text: String| Some(Change { from, until, text, style: None, link: None });
    let before = s[..s.len() - last_ch.len_utf8()].chars().next_back();
    if op.arrows {
        if let Some(c) = arrow(s, last_ch) {
            return Some(c);
        }
    }
    // Quotes change as they are typed.
    if (last_ch == '"' && op.double_quotes) || (last_ch == '\'' && op.single_quotes) {
        let [ad, cd, single_open, cs] = quotes(lang);
        let ([ad, cd], [single_open, cs]) = (table.double.unwrap_or([ad, cd]), table.single.unwrap_or([single_open, cs]));
        let opener = before.is_none_or(|c| c.is_whitespace() || "([{¿¡-–—/\u{a0}".contains(c) || [ad, single_open, '«', '“', '‘'].contains(&c));
        if last_ch == '"' && text_french(op, lang, place) && [ad, cd] == ['«', '»'] {
            // «« oui »», also when the space was typed.
            let open = s.chars().rev().skip(1).find_map(|c| (c == ad || c == cd).then_some(c == ad)).unwrap_or(false);
            return match (opener, open, before) {
                (_, true, Some(c)) if c != ad => {
                    let space = if c == ' ' { 2 } else { 1 };
                    change(s.len() - space, s.len(), if c == '\u{a0}' { cd.to_string() } else { format!("\u{a0}{cd}") })
                }
                (true, ..) => change(s.len() - 1, s.len(), format!("{ad}\u{a0}")),
                _ => change(s.len() - 1, s.len(), format!("\u{a0}{cd}")),
            };
        }
        let q = match (last_ch, opener) {
            ('"', true) => ad,
            ('"', false) => cd,
            // Apostrophe and closing single quote are the same character, but where they are not it closes what is open.
            (_, true) => single_open,
            (_, false) => {
                let open = || s.chars().rev().skip(1).find_map(|c| (c == single_open || c == cs).then_some(c == single_open)).unwrap_or(false);
                if before.is_some_and(char::is_alphanumeric) && (cs == '’' || !open()) {
                    '’'
                } else {
                    cs
                }
            }
        };
        return change(s.len() - 1, s.len(), q.to_string());
    }
    if !separator(last_ch) {
        return None;
    }
    let body = &s[..s.len() - last_ch.len_utf8()];
    if body.is_empty() {
        return None;
    }
    if last_ch == ' ' && body.ends_with("«\u{a0}") && text_french(op, lang, place) {
        // It is already there.
        return change(body.len(), s.len(), String::new());
    }
    let text = place == Place::Text;
    // *bold* and _underline_, possibly over several words.
    if text && op.bold_underline {
        for (m, style) in [('*', Style::Bold), ('_', Style::Underline)] {
            if let Some(c) = marked(body, m) {
                return Some(Change { style: Some(style), ..c });
            }
        }
    }
    let t0 = body.char_indices().rev().find(|c| c.1.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
    let token = &body[t0..];
    if token.is_empty() {
        return None;
    }
    let lead_of = |f: &str| f.chars().take_while(|c| OPENERS.contains(*c)).map(char::len_utf8).sum::<usize>();
    let core_of = |f: &str| f[lead_of(f)..].trim_end_matches(|c| CLOSERS.contains(c)).to_string();
    let lead = lead_of(token);
    let core = core_of(token);
    if text && op.links {
        if let Some(d) = address(&core) {
            let a = t0 + lead;
            return Some(Change { from: a, until: a + core.len(), text: core, style: None, link: Some(d) });
        }
    }
    if looks_like_address(token) {
        return None;
    }
    let mut fresh = token.to_string();
    if op.replace {
        if fresh.ends_with("...") {
            fresh.truncate(fresh.len() - 3);
            fresh.push('…');
        }
        if let Some(r) = replacement(table, &fresh) {
            fresh = r;
        } else {
            let (l, n) = (lead_of(&fresh), core_of(&fresh));
            if let Some(r) = replacement(table, &n).filter(|_| !n.is_empty()) {
                fresh = format!("{}{r}{}", &fresh[..l], &fresh[l + n.len()..]);
            }
        }
    }
    // Capitals only on words of letters, and not yet after a full stop or a colon: they
    // may be part of an address, and the next space corrects the word anyway.
    let (l, n) = (lead_of(&fresh), core_of(&fresh));
    let letters = !matches!(last_ch, '.' | ':') && !n.is_empty() && n.chars().all(|c| c.is_alphabetic() || "-'’".contains(c)) && n.chars().next().is_some_and(char::is_alphabetic);
    if letters {
        let v: Vec<char> = n.chars().collect();
        let mut w = v.clone();
        let rest_lower = v.len() >= 3 && v[2..].iter().all(|c| !c.is_alphabetic() || c.is_lowercase());
        // «PCs» and «CDs» are plurals of acronyms.
        if op.two_initial_caps && !table.capitals.contains(&n) && rest_lower && v[0].is_uppercase() && v[1].is_uppercase() && !(v.len() == 3 && v[2] == 's') && !TWO_CAPS.contains(&&*n) {
            w[1] = v[1].to_lowercase().next().unwrap_or(v[1]);
        }
        let all_lower = v.iter().all(|c| !c.is_alphabetic() || c.is_lowercase());
        if op.sentence_case && all_lower {
            let previous = body[..t0].trim_end_matches(|c: char| c.is_whitespace() || "¿¡\"«“'‘(-—–".contains(c));
            let starts = previous.is_empty() && start;
            // After an ellipsis the sentence may go on: «empezó a las 9… y acabó».
            let after_full_stop = previous.ends_with(['.', '!', '?']) && !previous.ends_with("..") && !is_abbreviation(previous, lang) && !table.ends_in_abbreviation(previous);
            // «a)», «(a» and «i.» begin a list with that sign.
            let sign = text && starts && op.lists && t0 == 0 && v.len() == 1 && (last_ch == ')' || token.ends_with([')', '.']));
            if (starts || after_full_stop) && !sign {
                let m: Vec<char> = v[0].to_uppercase().collect();
                w.splice(0..1, m);
            }
        }
        if w != v {
            let w: String = w.into_iter().collect();
            fresh = format!("{}{w}{}", &fresh[..l], &fresh[l + n.len()..]);
        }
    }
    // Dashes: «a - b» and «a -- b» get an en dash, «a--b» an em dash.
    let mut begin = t0;
    let mut previous = String::new();
    if op.dashes {
        let (l, n) = (lead_of(&fresh), core_of(&fresh));
        if n.contains("--") {
            let mut r = String::new();
            let cs: Vec<char> = n.chars().collect();
            let mut i = 0;
            while i < cs.len() {
                if cs[i] == '-' && i + 1 < cs.len() && cs[i + 1] == '-' && i > 0 && cs[i - 1].is_alphanumeric() && cs.get(i + 2).is_some_and(|c| c.is_alphanumeric()) {
                    r.push('—');
                    i += 2;
                } else {
                    r.push(cs[i]);
                    i += 1;
                }
            }
            fresh = format!("{}{r}{}", &fresh[..l], &fresh[l + n.len()..]);
        }
        let pre = &body[..t0];
        let starts_ok = core_of(&fresh).chars().next().is_some_and(char::is_alphanumeric);
        for dash in [" -- ", " - "] {
            if let Some(p) = pre.strip_suffix(dash) {
                if starts_ok && p.chars().next_back().is_some_and(|c| !c.is_whitespace() && c != '-') {
                    begin = p.len();
                    previous = " – ".to_string();
                    break;
                }
            }
        }
    }
    if text_french(op, lang, place) {
        let signs = fresh.trim_end_matches([':', ';', '!', '?']).len();
        if signs == 0 && previous.is_empty() {
            // Alone, after a usual space.
            let pre = &body[..begin];
            if pre.ends_with(' ') && pre[..pre.len() - 1].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
                begin -= 1;
                previous = "\u{a0}".to_string();
            }
        } else if signs < fresh.len() && fresh[..signs].chars().next_back().is_some_and(|c| c.is_alphanumeric() || ")]%»".contains(c)) {
            fresh.insert(signs, '\u{a0}');
        }
    }
    let old = &body[begin..];
    let new = format!("{previous}{fresh}");
    if old == new {
        return None;
    }
    // Only the part that changes: the rest keeps its formatting.
    let pre = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    let (vr, nr) = (&old[pre..], &new[pre..]);
    let suf = vr.chars().rev().zip(nr.chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum::<usize>();
    change(begin + pre, begin + old.len() - suf, new[pre..new.len() - suf].to_string())
}

/// The arrow made of dashes that has just been typed, or that has just ended.
fn arrow(s: &str, last_ch: char) -> Option<Change> {
    const RIGHT: [(&str, &str); 4] = [("<-->", "↔"), ("<==>", "⇔"), ("-->", "→"), ("==>", "⇒")];
    const LEFT: [(&str, &str); 2] = [("<--", "←"), ("<==", "⇐")];
    let (list, until) = match last_ch {
        '>' => (&RIGHT[..], s.len()),
        c if separator(c) => (&LEFT[..], s.len() - c.len_utf8()),
        _ => return None,
    };
    let (sign, to) = list.iter().find(|x| s[..until].ends_with(x.0))?;
    let from = until - sign.len();
    // A longer line, or the marks of a comment, are something else.
    let alone = !s[..from].ends_with(['-', '=', '<', '!']);
    alone.then(|| Change { from, until, text: to.to_string(), style: None, link: None })
}

/// Whether the spaces of French are put: not in Switzerland, where they are not written, nor in Canada.
fn text_french(op: &Options, lang: &str, place: Place) -> bool {
    op.french_spaces && place == Place::Text && language(lang) == "fr" && !["CH", "CA"].iter().any(|c| lang.to_ascii_uppercase().ends_with(c))
}

/// `*text*` (or `_text_`) that ends `s`: the change that leaves only `text`.
fn marked(s: &str, m: char) -> Option<Change> {
    let end = s.strip_suffix(m)?;
    let j = end.rfind(m)?;
    let inside = &end[j + 1..];
    let ok_before = s[..j].chars().next_back().is_none_or(|c| c.is_whitespace() || OPENERS.contains(c));
    let ok = ok_before && !inside.is_empty() && !inside.starts_with(char::is_whitespace) && !inside.ends_with(char::is_whitespace) && inside.chars().any(char::is_alphanumeric);
    ok.then(|| Change { from: j, until: s.len(), text: inside.to_string(), style: None, link: None })
}

/// Words worth completing: long enough, letters only.
pub fn collect(text: &str, min: usize, words: &mut BTreeSet<String>) {
    for w in text.split(|c: char| !c.is_alphabetic() && c != '-' && c != '\'') {
        let w = w.trim_matches(['-', '\'']);
        if w.chars().count() >= min && w.len() <= 60 && words.len() < 20_000 {
            words.insert(w.to_string());
        }
    }
}
/// The rest of the first known word that starts with the word being typed (3 letters or more).
pub fn complete<'a>(prefix: &str, words: &'a BTreeSet<String>) -> Option<&'a str> {
    if prefix.chars().count() < 3 || !prefix.chars().all(char::is_alphabetic) {
        return None;
    }
    let w = words.range(prefix.to_string()..).next().filter(|w| w.starts_with(prefix) && w.len() > prefix.len())?;
    Some(&w[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Types `s` char by char through the rules, as an editor would.
    fn type_chars(s: &str, op: &Options, lang: &str, place: Place) -> (String, Vec<Change>) {
        let t = Table::default_value(lang);
        let mut text = String::new();
        let mut v = vec![];
        for c in s.chars() {
            text.push(c);
            if let Some(x) = on_type(&text, op, &t, lang, place, true) {
                text.replace_range(x.from..x.until, &x.text);
                v.push(x);
            }
        }
        (text, v)
    }
    /// Everything of up to four characters that somebody may begin a text with.
    #[test]
    fn short_texts_do_not_crash() {
        const CHARS: [char; 15] = ['A', 'b', 's', 'i', 'İ', 'ß', '1', ' ', '.', ':', '"', '\'', '-', '*', '('];
        let mut o = Options::default();
        for (k, _) in KEYS {
            *o.field(k).unwrap() = true;
        }
        for lang in ["es", "en"] {
            let t = Table::default_value(lang);
            for k in 0..CHARS.len().pow(4) {
                for place in [Place::Text, Place::Cell] {
                    let (mut text, mut k) = (String::new(), k);
                    for _ in 0..4 {
                        text.push(CHARS[k % CHARS.len()]);
                        k /= CHARS.len();
                        if let Some(x) = on_type(&text, &o, &t, lang, place, true) {
                            text.replace_range(x.from..x.until, &x.text);
                        }
                    }
                }
            }
        }
    }
    fn es(s: &str) -> String {
        type_chars(s, &Options::default(), "es-ES", Place::Text).0
    }
    fn only(key: &str) -> Options {
        let mut o = Options::default();
        for (k, _) in KEYS {
            *o.field(k).unwrap() = k == key;
        }
        o
    }

    #[test]
    fn sentence_capital() {
        let o = only("mayuscula_frase");
        let f = |s| type_chars(s, &o, "es", Place::Text).0;
        assert_eq!(f("hola mundo. que tal? bien! y tú… vale... pues "), "Hola mundo. Que tal? Bien! Y tú… vale... pues ");
        // Abbreviations, initials and what is not a word keep their case.
        assert_eq!(f("vino el sr. pérez, la j. garcía etc. y más. www.ejemplo.com. 3 pisos. iPhone "), "Vino el sr. pérez, la j. garcía etc. y más. www.ejemplo.com. 3 pisos. iPhone ");
        assert_eq!(f("¿qué tal? «bien» "), "¿Qué tal? «Bien» ");
        assert_eq!(f("los EE. UU. con ellos. dije que no. luego el art. tres del dpto. de aquí, nº 12. después "), "Los EE. UU. con ellos. Dije que no. Luego el art. tres del dpto. de aquí, nº 12. Después ");
        assert_eq!(f("fríelo 5 min. a fuego lento "), "Fríelo 5 min. a fuego lento ");
        // Each language has its own, and some write the ordinals with a full stop.
        let g = |s, l| type_chars(s, &o, l, Place::Text).0;
        assert_eq!(g("brot usw. und ca. zehn. am 3. und 4. mai. im jahr 2026. dann ", "de"), "Brot usw. und ca. zehn. Am 3. und 4. mai. Im jahr 2026. Dann ");
        assert_eq!(g("er kostet 3,50. dann ", "de"), "Er kostet 3,50. Dann ");
        assert_eq!(g("pane ecc. e il sig. rossi. poi ", "it"), "Pane ecc. e il sig. rossi. Poi ");
        assert_eq!(g("see no. five, usw. and ", "en"), "See no. five, usw. And ");
        // Months, forms of address and others; but «mar.» may be the end of a sentence.
        assert_eq!(f("el 3 de feb. vino con uds. y pagó la cía. entera. hoy no hay mar. mañana "), "El 3 de feb. vino con uds. y pagó la cía. entera. Hoy no hay mar. Mañana ");
        assert_eq!(g("le 2 févr. dans l’éd. de poche. puis ", "fr"), "Le 2 févr. dans l’éd. de poche. Puis ");
        // Not at the start of a paragraph if the text does not start one.
        let t = Table::default();
        assert_eq!(on_type("hola ", &o, &t, "es", Place::Text, false), None);
        assert_eq!(on_type("hola ", &o, &t, "es", Place::Text, true).map(|c| c.text), Some("H".into()));
    }

    #[test]
    fn two_initial_caps() {
        let o = only("dos_mayusculas");
        let f = |s| type_chars(s, &o, "es", Place::Text).0;
        assert_eq!(f("HOla THe PCs CDs ONU OTan MAdrid, "), "Hola The PCs CDs ONU Otan Madrid, ");
        assert_eq!(f("MHz MWh IPv6 USt MHZ, "), "MHz MWh IPv6 USt MHZ, ");
        // A single letter is not two.
        assert_eq!(f("Plan B y A, "), "Plan B y A, ");
    }

    #[test]
    fn replacement_table() {
        let o = only("reemplazar");
        let f = |s, i| type_chars(s, &o, i, Place::Text).0;
        assert_eq!(f("(c) 2026 -> qeu tambien... (r) 1/2 ", "es"), "© 2026 → que también… ® ½ ");
        assert_eq!(f("teh cat adn i dont know. Teh end ", "en"), "the cat and I don't know. The end ");
        // Inside punctuation, and only whole words.
        assert_eq!(f("(tambien) «qeu» tambienes 11/2 ", "es"), "(también) «que» tambienes 11/2 ");
        // Other languages only get the symbols.
        assert_eq!(f("teh (c) ", "fr"), "teh © ");
        let mut t = Table::default_value("es");
        assert!(t.set("dr", "doctor").is_ok());
        assert!(t.set("dos palabras", "x").is_err());
        assert!(t.set("x", "").is_err());
        assert!(t.remove("qeu"));
        let t2 = Table::from_text(&t.to_text());
        assert_eq!(t, t2);
        assert_eq!(t2.find("dr"), Some("doctor"));
        assert_eq!(t2.find("qeu"), None);
    }

    #[test]
    fn quotes_by_language() {
        let o = only("comillas_dobles");
        assert_eq!(type_chars("dijo \"hola\" y (\"no\") ", &o, "es-ES", Place::Text).0, "dijo “hola” y (“no”) ");
        assert_eq!(type_chars("\"ja\" ", &o, "de-DE", Place::Text).0, "„ja“ ");
        assert_eq!(type_chars("\"oui\" ", &o, "fr", Place::Text).0, "«oui» ");
        assert_eq!(type_chars("\"tak\" ", &o, "pl-PL", Place::Text).0, "„tak” ");
        assert_eq!(type_chars("\"ja\" ", &o, "de-CH", Place::Text).0, "«ja» ");
        let o = only("comillas_simples");
        assert_eq!(type_chars("er sagt 'gut' und 'ja', Peter's ", &o, "de-DE", Place::Text).0, "er sagt ‚gut‘ und ‚ja‘, Peter’s ");
        assert_eq!(type_chars("l'été d'or ", &o, "fr-FR", Place::Text).0, "l’été d’or ");
        assert_eq!(type_chars("it's 'so' l'home ", &o, "en", Place::Text).0, "it’s ‘so’ l’home ");
        // Off: straight quotes stay.
        let o = only("guiones");
        assert_eq!(type_chars("\"a\" 'b' ", &o, "es", Place::Text).0, "\"a\" 'b' ");
    }

    #[test]
    fn spaces_of_french() {
        let f = |t: &str, l: &str, p| type_chars(t, &Options::default(), l, p).0.replace('\u{a0}', "~");
        let fr = |t: &str| f(t, "fr-FR", Place::Text);
        assert_eq!(fr("Bonjour ! Ça va? Oui : \"très bien\" et \" non \". Fin!? "), "Bonjour~! Ça va~? Oui~: «~très bien~» et «~non~». Fin~!? ");
        // Times, addresses and what is right already.
        assert_eq!(fr("À 10:30 sur http://a.fr/x?y=1 : ici\u{a0}! "), "À 10:30 sur http://a.fr/x?y=1~: ici~! ");
        assert_eq!(fr("\"\" "), "«~» ");
        assert_eq!(fr("Il dit \"oui\"; bien "), "Il dit «~oui~»~; bien ");
        assert_eq!((f("Va! ", "fr-CH", Place::Text), f("Va! ", "fr-FR", Place::Cell), f("Go! ", "en-US", Place::Text)), ("Va! ".into(), "Va! ".into(), "Go! ".into()));
    }

    #[test]
    fn dashes() {
        let o = only("guiones");
        let f = |s| type_chars(s, &o, "es", Place::Text).0;
        assert_eq!(f("uno - dos y tres -- cuatro, a--b, x-y -5 - "), "uno – dos y tres – cuatro, a—b, x-y -5 - ");
    }

    #[test]
    fn arrows() {
        let f = |s, o: &Options| type_chars(s, o, "es", Place::Text).0;
        let o = only("flechas");
        assert_eq!(f("a --> b==>c <-- d <== e <--> f <==> g", &o), "a → b⇒c ← d ⇐ e ↔ f ⇔ g");
        assert_eq!(f("a ---> b <!-- c <--d ", &o), "a ---> b <!-- c <--d ");
        assert_eq!(f("a --> b", &only("guiones")), "a --> b");
        assert_eq!(f("a --> b, <-- ", &Options::default()), "A → b, ← ");
    }

    #[test]
    fn bold_underline_and_links() {
        let o = Options::default();
        let t = Table::default();
        let c = on_type("es *muy bueno* ", &o, &t, "es", Place::Text, false).unwrap();
        assert_eq!((c.from, c.until, c.text.as_str(), c.style), (3, 14, "muy bueno", Some(Style::Bold)));
        let c = on_type("un _dato_.", &o, &t, "es", Place::Text, false).unwrap();
        assert_eq!((c.text.as_str(), c.style), ("dato", Some(Style::Underline)));
        // Identifiers and lone marks are left alone.
        assert_eq!(on_type("mi_var_ ", &o, &t, "es", Place::Text, false), None);
        assert_eq!(on_type("2 * 3 * ", &o, &t, "es", Place::Text, false), None);
        assert_eq!(on_type("** ", &o, &t, "es", Place::Text, false), None);
        let c = on_type("ve a www.ejemplo.com, ", &o, &t, "es", Place::Text, false).unwrap();
        assert_eq!((c.from, c.text.as_str(), c.link.as_deref()), (5, "www.ejemplo.com", Some("https://www.ejemplo.com")));
        let c = on_type("(https://a.es/x?y=1) ", &o, &t, "es", Place::Text, false).unwrap();
        assert_eq!(c.link.as_deref(), Some("https://a.es/x?y=1"));
        let c = on_type("pepe@correo.es ", &o, &t, "es", Place::Text, false).unwrap();
        assert_eq!(c.link.as_deref(), Some("mailto:pepe@correo.es"));
        // In a cell, neither styles nor links.
        assert_eq!(on_type("*a* www.x.com ", &o, &t, "es", Place::Cell, false), None);
        assert_eq!(on_type("x@y ", &o, &t, "es", Place::Text, false), None);
    }

    #[test]
    fn cells_skip_formulas_and_numbers() {
        let o = Options::default();
        let f = |s| type_chars(s, &o, "es", Place::Cell).0;
        assert_eq!(f("=si(a1=\"x\"; \"hola. que\") "), "=si(a1=\"x\"; \"hola. que\") ");
        assert_eq!(f("1/2 "), "1/2 ");
        assert_eq!(f("-3 (c) "), "-3 (c) ");
        assert_eq!(f("hola qeu (c) \"x\" "), "Hola que © “x” ");
    }

    #[test]
    fn all_together_and_minimal() {
        assert_eq!(es("tambien. teh HOla ... fin "), "También. Teh Hola … fin ");
        // The change is only what differs: the separator and the rest stay.
        let o = Options::default();
        let c = on_type("la camion ", &o, &Table::default_value("es"), "es", Place::Text, false).unwrap();
        assert_eq!((c.from, c.until, c.text.as_str()), (7, 8, "ó"));
        assert_eq!(on_type("", &o, &Table::default(), "es", Place::Text, true), None);
        assert_eq!(on_type(" ", &o, &Table::default(), "es", Place::Text, true), None);
        assert_eq!(on_type("hola", &o, &Table::default(), "es", Place::Text, true), None);
    }

    #[test]
    fn options_read_and_write() {
        let mut o = Options::default();
        o.read("guiones=no\ncompletar=si\nbasura\nzz=no\n");
        assert!(!o.dashes && o.complete && o.replace);
        let mut p = Options::default();
        p.read(&o.write());
        assert_eq!(o, p);
    }

    #[test]
    fn word_completion() {
        let mut v = BTreeSet::new();
        collect("La ortografía, ortográfico y extraordinario-mente; no", 8, &mut v);
        assert!(v.contains("ortografía") && v.contains("extraordinario-mente") && !v.contains("no"));
        assert_eq!(complete("ortogra", &v), Some("fía"));
        assert_eq!(complete("or", &v), None);
        assert_eq!(complete("ortografía", &v), None);
        assert_eq!(complete("zzz", &v), None);
    }

    #[test]
    fn exceptions_and_quotes_are_kept() {
        let mut t = Table::default_value("es");
        assert_eq!(t.add_exception(false, "P.Ej.").unwrap(), "p.ej");
        t.add_exception(true, "MIes").unwrap();
        assert!(t.add_exception(true, "dos palabras").is_err() && t.add_exception(false, "...").is_err());
        (t.double, t.single) = (Some(DOUBLE_QUOTES[1]), Some(SINGLE_QUOTES[1]));
        let back = Table::from_text(&t.to_text());
        assert_eq!(back, t);
        assert_eq!(Table::from_text("dobles xx\nsimples\nabreviatura \nmayusculas a b\nnada"), Table::default());
        let on = |s: &str| on_type(s, &Options::default(), &t, "es", Place::Text, true).map(|c| c.text);
        assert_eq!((on("ver (p.ej. esto "), on("fin. esto ").as_deref()), (None, Some("E")));
        assert_eq!((on("Son MIes "), on("Son ESto ").as_deref()), (None, Some("s")));
        assert_eq!((on("Es \"").as_deref(), on("Es x\"").as_deref(), on("Es \'").as_deref()), (Some("«"), Some("»"), Some("‹")));
        assert!(t.remove_exception(true, "MIes") && !t.remove_exception(false, "nada"));
    }
}

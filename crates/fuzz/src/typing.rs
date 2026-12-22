//! Scripts of somebody typing in a new document, for `rustyoffice::typing`: words of several
//! languages with what autocorrection looks at (capitals, abbreviations, quotes, numbers),
//! symbols, emoji and right-to-left text, keys and everyday shortcuts.
use crate::rng::Rng;

const KINDS: &[&str] = &["docx {} docx", "docx {} docx", "docx {} odt", "xlsx {} xlsx", "xlsx {} ods", "pptx {} pptx", "pptx {} odp", "odg {} odg", "docx {} docx reader"];
const LANGUAGES: &[&str] = &["es", "en", "es", "en", "fr", "de", "it", "pt", "ca", "gl", "eu", "pl"];

const WORDS: &[&str] = &[
    "Plan", "B", "y", "a", "A", "I", "i", "O", "HOla", "ESpaña", "PDFs", "TVs", "iPhone", "NASA", "EE.UU.", "Sr.", "Sra.", "Dr.", "etc.", "p. ej.", "núm.", "pág.", "e.g.", "i.e.", "Mr.", "z.B.", "ca.", "M.", "lunes",
    "monday", "Lundi", "domingo", "enero", "teh", "qeu", "adn", "recieve", "porqeu", "hte", "canción", "niño", "über", "Straße", "ß", "garçon", "œuvre", "l'hora", "d'accord", "qu'il", "rock'n'roll", "don't", "col·legi",
    "Łódź", "źdźbło", "naïve", "İstanbul", "ıssız", "ﬁn", "e\u{301}tude", "n\u{303}", "a\u{308}\u{323}", "1º", "2ª", "1st", "2nd", "3RD", "1ro", "1/2", "3/4", "1/8", "10/12/2026", "12:30", "3,14", "3.14", "1.234,56", "-5", "+7", "50%", "20€",
    "$5", "1e5", "007", "=1+2", "=SUM(A1:A3)", "=A1&\"x\"", "=1/0", "www.example.org", "https://example.org/a?b=c", "a@example.org", "C:\\x", "/usr", "TRUE", "12-3", "1-2-3", "*negrita*", "_x_", "Capítulo",
];
const SCRIPTS: &[&str] = &[
    "مرحبا", "بالعالم", "العربية", "שלום", "עולם", "עִבְרִית", "فارسی", "۱۲۳", "١٢٣", "Привет", "мир", "Ελλάδα", "日本語", "中文", "한국어", "ไทย", "हिन्दी", "क्षत्रिय", "👍", "👨‍👩‍👧‍👦", "🇪🇸", "✍🏽",
];
const SIGNS: &[&str] = &[
    "\"", "'", "\"", "'", "(", ")", "[", "]", "¿", "?", "¡", "!", ",", ".", ";", ":", "...", "-", "--", "---", "->", "<-", "=>", "<=>", "(c)", "(r)", "(tm)", "(C)", ":)", ":-(", "«", "»", "<<", ">>", "*", "#", "=", "&", "<", ">", "\u{a0}", "\u{200d}", "\u{ad}",
    "\u{202e}",
];
/// What makes a list, a line or a heading at the start of a paragraph.
const STARTS: &[&str] = &["- ", "* ", "1. ", "1) ", "a) ", "A. ", "i. ", "I. ", "> ", "# ", "---", "===", "***", "___", "[] ", "+--+"];
/// Of formulas, in the languages of the interface.
const PIECES: &[&str] = &[
    "SUMA(", "SUM(", "SI(", "IF(", "WENN(", "SOMME(", "BUSCARV(", "LET(", "x", "LAMBDA(", "SEQUENCE(3)", "CONCAT(", "A1", "$B$2", "A1:B3", "A:A", "1:1", "A1#", "Hoja1!A1", "'Hoja 1'!A1", "T[a]", "[@a]", "[", "]", "{1;2}", "{", "}", "(", ")", ")", ")", ";", ",", ";", "+",
    "-", "*", "/", "^", "&", "=", "<>", "<=", "%", "@", "#", "#N/A", "#¡DIV/0!", "\"a\"", "\"", "'", "1", "2,5", "2.5", "1E+3", "VERDADERO", "TRUE", " ", ":", "!", "é", "9999999999",
];
const KEYS: &[&str] = &[
    "Enter", "Enter", "Enter", "Enter", "Tab", "+Tab", "Backspace", "Backspace", "Backspace", "Delete", "Delete", "Left", "Right", "Up", "Down", "+Left", "+Right", "+Up", "+Down", "Home", "End", "+Home", "+End", "^Left", "^Right", "^+Left", "^+Right",
    "^Home", "^End", "^+Home", "^+End", "^Backspace", "^Delete", "+Enter",
];
/// Those of the Spanish keys of RustyOffice, with those of others among them.
const SHORTCUTS: &[&str] = &[
    "^b", "^i", "^u", "^n", "^k", "^z", "^z", "^z", "^z", "^y", "^y", "^+z", "^c", "^c", "^x", "^v", "^v", "^v", "^+v", "^a", "^e", "^t", "^j", "^r", "^+l", "^+k", "^1", "^2", "^0", "^d", "^m", "^=", "^+8", "^Enter", "F2", "Esc", "PageDown", "PageUp", "+PageDown",
    "+PageUp",
];

fn word(r: &mut Rng) -> String {
    let w = match r.below(20) {
        0..=2 => return (*r.pick(SCRIPTS)).into(),
        3 => return char::from(b'A' + r.below(26) as u8).into(),
        4 => return char::from(b'a' + r.below(26) as u8).into(),
        5 => return r.below(10_000).to_string(),
        _ => *r.pick(WORDS),
    };
    match r.below(12) {
        0 => w.to_uppercase(),
        1 => w.to_lowercase(),
        // The key that was held too long.
        2 => w.chars().enumerate().flat_map(|(i, c)| if i < 2 { c.to_uppercase().collect::<Vec<_>>() } else { vec![c] }).collect(),
        3 => {
            let v: Vec<char> = w.chars().collect();
            v[..r.below(v.len()) + 1].iter().collect()
        }
        _ => w.into(),
    }
}

fn text(r: &mut Rng) -> String {
    let mut o = String::new();
    if r.one_in(5) {
        o.push_str(r.pick(STARTS));
    }
    for _ in 0..1 + r.below(8) {
        if r.one_in(4) {
            o.push_str(r.pick(SIGNS));
        }
        o.push_str(&word(r));
        if r.one_in(3) {
            o.push_str(r.pick(SIGNS));
        }
        if !r.one_in(8) {
            o.push_str(if r.one_in(12) { "  " } else { " " });
        }
    }
    o
}

/// A formula somebody got right, or not.
fn formula(r: &mut Rng) -> String {
    let mut o = String::from("=");
    for _ in 0..1 + r.below(10) {
        o.push_str(r.pick(PIECES));
    }
    o
}

fn step(r: &mut Rng, sheet: bool, o: &mut String) {
    if sheet && r.one_in(4) {
        o.push_str(&format!("t:{}\nk:{}\n", formula(r), r.pick(&["Enter", "Tab", "Esc"])));
        return;
    }
    match r.below(40) {
        0..=15 => o.push_str(&format!("t:{}\n", text(r))),
        16..=27 => (0..1 + r.below(4)).for_each(|_| o.push_str(&format!("k:{}\n", r.pick(KEYS)))),
        28..=36 => o.push_str(&format!("k:{}\n", r.pick(SHORTCUTS))),
        // Where the page is.
        37 => o.push_str(&format!("c:{},{}\n", 40 + r.below(700), 120 + r.below(340))),
        38 => o.push_str("b:\n"),
        _ => o.push_str("s:\n"),
    }
}

/// A new script.
pub fn script(r: &mut Rng) -> Vec<u8> {
    let mut o = r.pick(KINDS).replace("{}", r.pick(LANGUAGES)) + "\n";
    if o.starts_with("odg") {
        o.push_str("b:\n");
    }
    let sheet = o.starts_with("xlsx");
    for _ in 0..5 + r.len(60) {
        step(r, sheet, &mut o);
    }
    o.into_bytes()
}

/// Changes a line of a script that went well.
pub fn mutate(r: &mut Rng, b: &mut Vec<u8>) {
    let s = String::from_utf8_lossy(b);
    let mut v: Vec<&str> = s.lines().collect();
    let i = 1 + r.below(v.len());
    let mut new = String::new();
    step(r, s.starts_with("xlsx"), &mut new);
    match r.below(4) {
        0 if i < v.len() => {
            v.remove(i);
        }
        1 if i < v.len() => v.insert(i, v[i]),
        _ => v.insert(i.min(v.len()), new.trim_end_matches('\n')),
    }
    *b = (v.join("\n") + "\n").into_bytes();
}

/// Each document, with the text that once closed the program.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut v: Vec<&str> = KINDS.to_vec();
    v.dedup();
    v.iter().map(|k| format!("{}\nb:\nt:Plan B y \nk:Enter\nt:HOla \"mundo\" 1/2 \n", k.replace("{}", "es")).into_bytes()).collect()
}

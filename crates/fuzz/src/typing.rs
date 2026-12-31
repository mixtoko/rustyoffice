//! Scripts of somebody typing in a new document, for `rustyoffice::typing`: words of several
//! languages with what autocorrection looks at (capitals, abbreviations, quotes, numbers),
//! symbols, emoji and right-to-left text, keys and everyday shortcuts.
use crate::rng::Rng;

const KINDS: &[&str] = &["docx {} docx", "docx {} docx", "docx {} odt", "xlsx {} xlsx", "xlsx {} ods", "pptx {} pptx", "pptx {} odp", "odg {} odg", "docx {} docx reader",
    "docx {} docx file", "docx {} odt file", "xlsx {} xlsx file", "xlsx {} ods file", "csv {} csv", "tsv {} tsv", "csv {} xlsx", "csv {} ods", "tsv {} xlsx", "pptx {} pptx file", "pptx {} odp file", "odg {} odg file"];
/// Buttons of a sheet that change where its cells are, and of a document.
const SHEET_ACTIONS: &[&str] = &[
    "rows", "rows", "rows-below", "no-rows", "no-rows", "columns", "columns-right", "no-columns", "sort", "sort-down", "sort-table", "sort-selected", "merge", "merge-first", "merge-all", "subtotals", "subtotals", "sum", "sheet",
];
const TABLE_ACTIONS: &[&str] = &["table", "table-row", "table-column", "table-no-row", "table-no-column", "no-table", "web", "codes", "date", "date", "note", "endnote", "update"];
const PASTED: &[&str] = &["a\tb|1\t2", "7", "x|y|z", "1\t2\t3", "Total\t=1+1|ñ\t", "\t\t|\t5", "\"a b\"\tc|d"];
/// What is replaced in a document, from one paragraph to another.
const REPLACED: &[&str] = &["/^$|", "/\\n| ", "/$| ", "/\\n\\n|\\n", "/(\\w)\\n(\\w)|$2\\n$1", "/ |\\n", "^p| ", "^p^p|^p", " |^p", "^l|^p", "^t|", "a|", "/^.|", "/\\s*\\n|-\\n-"];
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
    "\u{202e}", "\u{85}", "\u{2028}", "\u{2029}", "\u{feff}", "\u{7f}", "\u{e000}", "_x0041_", "_x000D_", "]]>", "&#13;", "<!--", "\0",
];
/// What makes a list, a line or a heading at the start of a paragraph.
const STARTS: &[&str] = &["- ", "* ", "1. ", "1) ", "a) ", "A. ", "i. ", "I. ", "> ", "# ", "---", "===", "***", "___", "[] ", "+--+"];
/// Of formulas, in the languages of the interface.
const PIECES: &[&str] = &[
    "SUMA(", "SUM(", "SI(", "IF(", "WENN(", "SOMME(", "BUSCARV(", "LET(", "x", "LAMBDA(", "SEQUENCE(3)", "CONCAT(", "A1", "$B$2", "A1:B3", "A:A", "1:1", "A1#", "Hoja1!A1", "'Hoja 1'!A1", "T[a]", "[@a]", "[", "]", "{1;2}", "{", "}", "(", ")", ")", ")", ";", ",", ";", "+",
    "-", "*", "/", "^", "&", "=", "<>", "<=", "%", "@", "#", "#N/A", "#¡DIV/0!", "1E308", "-1E308", "COVAR(", "SUMX2PY2(", "CARACTER(13)", "_x0041_", "\"a\"", "\"", "'", "1", "2,5", "2.5", "1E+3", "VERDADERO", "TRUE", " ", ":", "!", "é", "9999999999",
];
const KEYS: &[&str] = &[
    "Enter", "Enter", "Enter", "Enter", "Tab", "+Tab", "Backspace", "Backspace", "Backspace", "Delete", "Delete", "Left", "Right", "Up", "Down", "+Left", "+Right", "+Up", "+Down", "Home", "End", "+Home", "+End", "^Left", "^Right", "^+Left", "^+Right",
    "^Home", "^End", "^+Home", "^+End", "^Backspace", "^Delete", "+Enter", "+F5", "Insert",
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
    if r.one_in(3) {
        // In English its arguments go apart with commas.
        let separator = *r.pick(&[';', ';', ',']);
        return rustyoffice::typing::array_formula(&mut |n| r.below(n), separator);
    }
    let mut o = String::from("=");
    for _ in 0..1 + r.below(10) {
        o.push_str(r.pick(PIECES));
    }
    o
}

/// Clicks and drags over what has just been typed, which is before the cursor.
fn mouse(r: &mut Rng) -> String {
    let drag = if r.one_in(3) { r.below(240) as i32 - 160 } else { 0 };
    let y = if r.one_in(5) { r.below(80) as i32 - 50 } else { 0 };
    format!("m:{},{},{y},{drag}\n", 1 + r.below(3), 10 - r.below(150) as i32)
}

/// The wheel, and what is done first after it.
fn wheel(r: &mut Rng) -> String {
    let mut o = String::new();
    for _ in 0..1 + r.below(3) {
        let far = *r.pick(&[30, 120, 120, 900, 9000]);
        let by = if r.one_in(3) { -far } else { far };
        o.push_str(&match r.below(8) {
            0 => format!("z:^0,{by}\n"),
            1 => format!("z:+0,{by}\n"),
            2 => format!("z:{by},{}\n", r.below(60)),
            _ => format!("z:0,{by}\n"),
        });
    }
    match r.below(4) {
        0 | 1 => o.push_str(&format!("c:{},{}\n", 40 + r.below(700), 120 + r.below(340))),
        2 => o.push_str(&mouse(r)),
        _ => {}
    }
    o
}

fn step(r: &mut Rng, kind: &str, o: &mut String) {
    let sheet = matches!(kind, "xlsx" | "csv" | "tsv");
    match r.below(26) {
        24 | 25 => return o.push_str(&wheel(r)),
        0..=2 => return o.push_str(&mouse(r)),
        3 => return o.push_str(&format!("a:zoom{}\n", r.pick(&["+", "-"]))),
        4..=8 if sheet => {
            // Somewhere else first, and undone or not.
            (0..r.below(3)).for_each(|_| o.push_str(&format!("k:{}\n", r.pick(&["Up", "Down", "Left", "Right", "+Down", "+Right", "^Home", "^a"]))));
            // A CSV has one sheet.
            let a = *r.pick(SHEET_ACTIONS);
            o.push_str(&if r.one_in(5) { format!("p:{}\n", r.pick(PASTED)) } else { format!("a:{}\n", if a == "sheet" && kind != "xlsx" { "sort" } else { a }) });
            (0..r.below(3)).for_each(|_| o.push_str(&format!("k:{}\n", r.pick(&["^z", "^z", "^y"]))));
            return;
        }
        4 if kind == "docx" && r.one_in(3) => return o.push_str(&format!("f:{}\n", r.pick(REPLACED))),
        4 if kind == "docx" => return o.push_str(&format!("a:{}\n", r.pick(TABLE_ACTIONS))),
        _ => {}
    }
    if sheet && r.one_in(4) {
        o.push_str(&format!("t:{}\nk:{}\n", formula(r), r.pick(&["Enter", "Tab", "Esc"])));
        return;
    }
    match r.below(40) {
        0..=15 => {
            o.push_str(&format!("t:{}\n", text(r)));
            if r.one_in(4) {
                o.push_str(&mouse(r));
            }
        }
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
    let kind = o.split(' ').next().unwrap_or_default().to_string();
    for _ in 0..5 + r.len(60) {
        step(r, &kind, &mut o);
    }
    o.into_bytes()
}

/// Changes a line of a script that went well.
pub fn mutate(r: &mut Rng, b: &mut Vec<u8>) {
    let s = String::from_utf8_lossy(b);
    let mut v: Vec<&str> = s.lines().collect();
    let i = 1 + r.below(v.len());
    let mut new = String::new();
    step(r, s.split(' ').next().unwrap_or_default(), &mut new);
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

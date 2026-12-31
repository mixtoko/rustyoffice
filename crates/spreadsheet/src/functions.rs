//! Formulas as the locale shows and types them (`=SUMA(A1;1,5)` or `=SUM(A1,1.5)`),
//! to and from the file's canonical form, and moving references.
use ooxml::light_sort::LightSort as _;
use crate::{letters, MAX_COLS, MAX_ROWS};

use crate::catalog::{by_en_name, by_name, english_names, strip_accents};
use ooxml::regional::{current, Conventions, Language};

/// The name of a function without what the file writes in front of the newer ones and of
/// those only LibreOffice has.
pub(crate) fn strip_prefixes(n: &str) -> &str {
    let mut n = n;
    while n.starts_with(['_', 'O']) {
        match ["_xlfn.", "_xlws.", "ORG.LIBREOFFICE.", "ORG.OPENOFFICE."].iter().find_map(|p| n.strip_prefix(p)) {
            Some(r) => n = r,
            None => break,
        }
    }
    n
}
/// Name of a function of the file as the locale writes it. What is not a function of the
/// catalog may be a defined name: it stays as it is.
fn name(n: &str, cv: &Conventions) -> String {
    let n = strip_prefixes(n);
    let u = n.to_ascii_uppercase();
    match by_en_name(&u) {
        Some(f) if cv.language != Language::En && !english_names() => f.name_in(cv.language).to_string(),
        Some(_) => u,
        None => n.into(),
    }
}
/// Error name as the locale writes it (`#N/D`, `#N/A`, `#WERT!`), from its index.
pub fn error_local(i: usize) -> &'static str {
    current().errors.get(i).copied().or_else(|| crate::error_name(i)).unwrap_or("#¿?")
}

/// The `#` of `A1#` while a formula is being translated.
pub(crate) const SPILLED: &str = "\u{1}";

/// Piece of a formula, borrowed from its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Token<'a> {
    /// Text between double quotes, quotes included.
    Str(&'a str),
    /// Identifier, reference or quoted sheet (includes `!`).
    Ident(&'a str),
    Num(&'a str),
    Error(&'a str),
    Op(&'a str),
}

impl<'a> Token<'a> {
    pub(crate) fn text(&self) -> &'a str {
        match self {
            Token::Ident(t) | Token::Str(t) | Token::Num(t) | Token::Error(t) | Token::Op(t) => t,
        }
    }
}

/// Reading a large workbook goes through here for every formula: nothing is copied.
pub(crate) fn tokens(f: &str) -> Vec<Token<'_>> {
    let b = f.as_bytes();
    // The character at a byte position, which is always the start of one.
    let at = |i: usize| match b.get(i) {
        Some(x) if x.is_ascii() => Some(*x as char),
        Some(_) => f[i..].chars().next(),
        None => None,
    };
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let mut v = Vec::with_capacity(8);
    let mut i = 0;
    while let Some(x) = at(i) {
        let begin = i;
        match x {
            '"' | '\'' => {
                let q = x as u8;
                i += 1;
                while i < b.len() {
                    if b[i] == q {
                        if b.get(i + 1) == Some(&q) {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    i += 1;
                }
                i = (i + 1).min(b.len());
                if x == '\'' && b.get(i) == Some(&b'!') {
                    i += 1;
                }
                let t = &f[begin..i];
                v.push(if x == '"' { Token::Str(t) } else { Token::Ident(t) });
            }
            '#' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'#' | b'/')) {
                    i += 1;
                }
                if matches!(b.get(i), Some(b'!' | b'?')) {
                    i += 1;
                }
                v.push(Token::Error(&f[begin..i]));
            }
            x if x.is_ascii_digit() || x == '.' && digit(i + 1) => {
                while digit(i) || b.get(i) == Some(&b'.') {
                    i += 1;
                }
                if matches!(b.get(i), Some(b'E' | b'e')) {
                    let s = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
                    if digit(i + 1 + s) {
                        i += 1 + s;
                        while digit(i) {
                            i += 1;
                        }
                    }
                }
                // `2026!A1`: a sheet called as a number, without its quotes.
                if b.get(i) == Some(&b'!') && b[begin..i].iter().all(u8::is_ascii_digit) {
                    i += 1;
                    v.push(Token::Ident(&f[begin..i]));
                    continue;
                }
                v.push(Token::Num(&f[begin..i]));
            }
            x if x.is_alphabetic() || matches!(x, '_' | '$' | '\\' | '[') => {
                while let Some(x) = at(i) {
                    if x == '[' {
                        let mut p = 0;
                        while i < b.len() {
                            // `[a']b]`: that one is of the name of the column.
                            if b[i] == b'\'' && matches!(b.get(i + 1), Some(b'[' | b']' | b'#' | b'\'')) {
                                i += 2;
                                continue;
                            }
                            p += (b[i] == b'[') as i32 - (b[i] == b']') as i32;
                            i += 1;
                            if p == 0 {
                                break;
                            }
                        }
                    } else if x.is_alphanumeric() || matches!(x, '_' | '$' | '.' | '\\' | '·') {
                        i += x.len_utf8();
                    } else if x == '!' {
                        i += 1;
                        break;
                    } else {
                        break;
                    }
                }
                v.push(Token::Ident(&f[begin..i]));
            }
            x => {
                i += x.len_utf8();
                if matches!((x, b.get(i)), ('<', Some(b'=' | b'>')) | ('>', Some(b'='))) {
                    i += 1;
                }
                v.push(Token::Op(&f[begin..i]));
            }
        }
    }
    v
}

/// Old name of [`to_local`]: it follows the locale too.
pub fn to_spanish(f: &str) -> String {
    to_local(f)
}
/// A formula of the file (without `=`) as the locale shows it.
pub fn to_local(f: &str) -> String {
    to_regional(f, current())
}
/// A formula of the file as those conventions show it.
pub fn to_regional(f: &str, cv: &Conventions) -> String {
    let signs = crate::arrays::with_signs(f);
    let f = signs.as_deref().unwrap_or(f);
    let v = tokens(f);
    let mut o = String::with_capacity(f.len() + 8);
    let mut braces = 0;
    for (i, x) in v.iter().enumerate() {
        match x {
            Token::Str(t) => o.push_str(t),
            Token::Num(n) if cv.decimal != '.' => o.push_str(&n.replace('.', cv.decimal.encode_utf8(&mut [0; 4]))),
            Token::Num(n) => o.push_str(n),
            Token::Error(e) => {
                let u = e.to_ascii_uppercase();
                o.push_str(crate::ERRORS.iter().position(|x| x.0 == u).map_or(e, |i| cv.errors[i]))
            }
            Token::Ident(t) => {
                let func = v.get(i + 1) == Some(&Token::Op("("));
                let u = t.to_ascii_uppercase();
                if let Some(x) = t.get(6..).filter(|_| u.starts_with("_XLPM.")) {
                    o.push_str(x);
                } else if let Some(x) = t.get(6..).filter(|_| u.starts_with("_XLOP.")) {
                    o.push('[');
                    o.push_str(x);
                    o.push(']');
                } else if let Some(x) = t.get(7..).filter(|_| u.starts_with("_XLETA.")) {
                    o.push_str(&name(x, cv));
                } else if func {
                    o.push_str(&name(t, cv));
                } else if u == "TRUE" || u == "FALSE" {
                    o.push_str(if english_names() { if u == "TRUE" { "TRUE" } else { "FALSE" } } else if u == "TRUE" { cv.true_word } else { cv.fake });
                } else if let Some(x) = t.contains('[').then(|| crate::tables::to_display(t, cv)).flatten() {
                    o.push_str(&x);
                } else {
                    o.push_str(t);
                }
            }
            Token::Op(p) => match *p {
                "{" => {
                    braces += 1;
                    o.push('{');
                }
                "}" => {
                    braces -= 1;
                    o.push('}');
                }
                "," => o.push(if braces > 0 { cv.column } else { cv.separator }),
                SPILLED => o.push('#'),
                p => o.push_str(p),
            },
        }
    }
    o
}

/// Old name of [`from_local`]: it follows the locale too.
pub fn to_english(f: &str) -> Result<String, String> {
    from_local(f)
}
/// What the user types, in the locale's conventions, as the file writes it.
pub fn from_local(f: &str) -> Result<String, String> {
    from_regional(f, current())
}
/// [`from_local`] in a workbook: `known` says whether a name is defined, because one that
/// holds a LAMBDA is called like a function.
pub fn from_local_with(f: &str, known: &dyn Fn(&str) -> bool) -> Result<String, String> {
    from_regional_with(f, current(), known, false)
}
/// The same for what goes in a cell: a function that does not exist is left as it is written, and
/// gives #NAME?, as in the other programs.
pub(crate) fn from_typed(f: &str, known: &dyn Fn(&str) -> bool) -> Result<String, String> {
    from_regional_with(f, current(), known, true)
}
/// The first function that a formula of the file calls and that nobody knows.
pub fn unknown_function(f: &str, known: &dyn Fn(&str) -> bool) -> Option<String> {
    unknown_functions(f, known).next()
}
/// All of them.
pub(crate) fn unknown_functions(f: &str, known: &dyn Fn(&str) -> bool) -> impl Iterator<Item = String> {
    let v = tokens(f);
    let names: Vec<String> = v.iter().zip(v.iter().skip(1)).filter_map(|(n, next)| match n {
        // With a prefix it is a newer one, or that of another program.
        Token::Ident(n) if *next == Token::Op("(") && !n.starts_with('_') && !n.contains(['!', '[', ':']) => {
            let u = n.to_uppercase();
            let foreign = ["ORG.", "COM."].iter().any(|p| u.starts_with(p));
            (!foreign && crate::catalog::by_en_name(&u).is_none() && crate::parse::signature(&u).is_none() && !known(n)).then_some(u)
        }
        _ => None,
    }).collect();
    names.into_iter()
}
/// The functions typed here that do not exist, in capitals: they are `#NAME?` wherever they are, and
/// not something of another program whose result has to be kept.
/// `false`: a formula that was already in the workbook calls it, and its result is not to be lost.
#[derive(Clone, Debug, Default)]
pub(crate) struct Misspelt(std::sync::Arc<std::sync::RwLock<std::collections::BTreeMap<String, bool>>>);
impl Misspelt {
    pub(crate) fn add(&self, l: &crate::Workbook, names: Vec<String>) {
        let mut v = self.0.write().unwrap_or_else(|e| e.into_inner());
        for n in names {
            // Each one is looked for in every formula, only the first time.
            if v.len() < MAX_MISSPELT && !v.contains_key(&n) {
                let own = !is_called(l, &n);
                v.insert(n, own);
            }
        }
    }
    pub(crate) fn has(&self, name: &str) -> bool {
        self.0.read().unwrap_or_else(|e| e.into_inner()).get(name) == Some(&true)
    }
}
const MAX_MISSPELT: usize = 100;
/// Whether a formula of the workbook has that name (in capitals) in it.
fn is_called(l: &crate::Workbook, name: &str) -> bool {
    let within = |t: &str| t.to_uppercase().contains(name);
    let cells = l.sheets.iter().any(|h| {
        h.formulas.iter().any(|(f, c, x)| match x {
            crate::Formula::Own(t) => within(t),
            _ => h.formula(*f, *c as u32).is_some_and(|t| within(&t)),
        })
    });
    cells || l.names.iter().any(|n| within(&n.formula))
}
/// Looks at many formulas for a function that does not exist: those that do are not looked up again.
#[derive(Default)]
pub(crate) struct Called(std::collections::HashSet<String>);
impl Called {
    pub(crate) fn unknown(&mut self, f: &str, known: &dyn Fn(&str) -> bool) -> bool {
        let names = || {
            f.match_indices('(').map(|(i, _)| {
                let from = f[..i].rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).map_or(0, |k| k + f[k..].chars().next().map_or(1, char::len_utf8));
                &f[from..i]
            })
        };
        if names().all(|n| n.is_empty() || self.0.contains(n)) {
            return false;
        }
        let r = unknown_function(f, known).is_some();
        if !r {
            self.0.extend(names().map(String::from));
        }
        r
    }
}
/// What the user types with those conventions, as the file writes it.
pub fn from_regional(f: &str, cv: &Conventions) -> Result<String, String> {
    from_regional_with(f, cv, &|_| false, false)
}
fn from_regional_with(f: &str, cv: &Conventions, known: &dyn Fn(&str) -> bool, lenient: bool) -> Result<String, String> {
    let decimal_comma = cv.decimal == ',';
    let mut t = String::with_capacity(f.len());
    let c: Vec<char> = f.trim().trim_start_matches('=').chars().collect();
    let (mut q, mut braces, mut brackets) = (None, 0, 0);
    let mut i = 0;
    // Punctuation first; names afterwards.
    while i < c.len() {
        let x = c[i];
        if let Some(y) = q {
            if x == y {
                q = None;
            }
            t.push(x);
            i += 1;
            continue;
        }
        if brackets > 0 {
            // A bracket of the name itself is written after an apostrophe.
            if x == '\'' && c.get(i + 1).is_some_and(|y| matches!(y, '[' | ']' | '#' | '\'')) {
                t.extend([x, c[i + 1]]);
                i += 2;
                continue;
            }
            brackets += (x == '[') as i32 - (x == ']') as i32;
            t.push(x);
            i += 1;
            continue;
        }
        if x == '#' {
            let rest: String = c[i..].iter().take(20).collect::<String>().to_uppercase();
            // The locale's name, the English one, or the Spanish one (what es-ES always took).
            let found = crate::ERRORS.iter().enumerate().find_map(|(k, e)| [cv.errors[k], e.0, e.1].into_iter().find(|n| rest.starts_with(&n.to_uppercase())).map(|n| (e.0, n)));
            if let Some((canonical, typed)) = found {
                t.push_str(canonical);
                i += typed.chars().count();
                continue;
            }
            // `A1#`: not to be taken for the beginning of an error.
            if t.ends_with(|x: char| x.is_ascii_alphanumeric()) {
                t.push_str(SPILLED);
                i += 1;
                continue;
            }
        }
        match x {
            '"' | '\'' => {
                q = Some(x);
                t.push(x);
            }
            '{' => {
                braces += 1;
                t.push(x);
            }
            '}' => {
                braces -= 1;
                t.push(x);
            }
            '[' => {
                brackets = 1;
                t.push(x);
            }
            '\\' if braces > 0 => t.push(','),
            ';' => t.push(if braces > 0 { ';' } else { ',' }),
            ',' if decimal_comma => {
                // Decimal only if what comes before is a lone number: «SUMA(A1,5)» is not.
                let digits = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                let previous = t[..t.len() - digits].chars().next_back();
                let loose = !previous.is_some_and(|p| p.is_alphanumeric() || matches!(p, '$' | '_' | '.' | ':'));
                let continues = c.get(i + 1).is_some_and(|d| d.is_ascii_digit());
                t.push(if loose && continues { '.' } else { ',' });
            }
            '“' | '”' => t.push('"'),
            '\n' | '\t' | '\r' | '\u{1}' => t.push(' '),
            x => t.push(x),
        }
        i += 1;
    }
    if q.is_some() {
        return Err("falta cerrar unas comillas".into());
    }
    if brackets > 0 {
        return Err("la fórmula no está bien escrita".into());
    }
    if t.contains(['@', '\u{1}']) {
        t = crate::arrays::without_signs(&t);
    }
    let v = tokens(&t);
    if stuck(&v) {
        return Err("la fórmula no está bien escrita".into());
    }
    let (params, bare) = let_params(&v);
    let mut o = String::new();
    for (i, x) in v.iter().enumerate() {
        match x {
            Token::Ident(n) => {
                let func = v.get(i + 1) == Some(&Token::Op("("));
                let u = n.to_uppercase();
                if func {
                    // With or without accent: ÍNDICE is valid too; and so is the English name.
                    let Some(f) = by_name(&u, cv) else {
                        if params.contains(&u) {
                            o.push_str("_xlpm.");
                        }
                        if params.contains(&u) || u.starts_with("_XLFN.") || known(n) || lenient {
                            o.push_str(n);
                            continue;
                        }
                        return Err(format!("no existe la función {u}"));
                    };
                    o.push_str(f.prefix);
                    o.push_str(f.english);
                } else if params.contains(&u) {
                    o.push_str("_xlpm.");
                    o.push_str(n);
                } else if let Some(p) = n.strip_prefix('[').and_then(|p| p.strip_suffix(']')).filter(|p| params.contains(&p.to_uppercase())) {
                    o.push_str("_xlop.");
                    o.push_str(p);
                } else if let Some(f) = by_name(&u, cv).filter(|f| f.calculable() && bare.contains(&i) && !known(n)) {
                    // `BYROW(A1:C3;SUMA)`: a function without its parentheses.
                    o.push_str("_xleta.");
                    o.push_str(f.english);
                } else if u == cv.true_word || u == cv.fake || u == "TRUE" || u == "FALSE" {
                    o.push_str(if u == cv.fake || u == "FALSE" { "FALSE" } else { "TRUE" });
                } else if crate::parse::read_ref(&v, i).is_some() || ref_a1(n).is_some() {
                    o.push_str(&u);
                } else if i > 0 && crate::parse::read_ref(&v, i.saturating_sub(2)).is_some_and(|r| r.2 == 3) {
                    o.push_str(&u);
                } else if let Some(x) = n.contains('[').then(|| crate::tables::to_file(n, cv)).flatten() {
                    o.push_str(&x);
                } else {
                    o.push_str(n);
                }
            }
            Token::Str(t) | Token::Num(t) | Token::Error(t) | Token::Op(t) => o.push_str(t),
        }
    }
    // Missing parentheses at the end are closed automatically, as in Excel.
    let open = tokens(&o).iter().fold(0i32, |n, x| match x {
        Token::Op(p) if *p == "(" => n + 1,
        Token::Op(p) if *p == ")" => n - 1,
        _ => n,
    });
    if (1..60).contains(&open) {
        o.push_str(&")".repeat(open as usize));
    }
    let o = crate::sheet_span::quoted(&o).unwrap_or(o);
    let e = crate::parse::parse(&o).ok_or("la fórmula no está bien escrita")?;
    arguments(&e, cv)?;
    Ok(o)
}
/// Whether there are two references with nothing between them, as in `1:1A1`. The intersection is a space,
/// and nobody writes it any other way. Only what is typed is looked at: a file is read as it comes.
fn stuck(v: &[Token]) -> bool {
    // What goes after the brackets of a table, as in `T[a]B1`. After those of a workbook goes its sheet.
    let after_table = |t: &str| {
        let own = !t.starts_with('[') || t.starts_with("[@") || t.starts_with("[#");
        own && !t.ends_with([']', '!'])
    };
    let ends = |x: &Token| match x {
        Token::Ident(t) => !t.ends_with('!'),
        // `#REF!A1`: its sheet is gone.
        Token::Error(e) => !e.eq_ignore_ascii_case("#REF!"),
        Token::Op(o) => matches!(*o, ")" | "}" | SPILLED),
        Token::Num(_) | Token::Str(_) => true,
    };
    v.iter().enumerate().any(|(i, x)| match x {
        Token::Ident(t) if !t.starts_with('\'') && t.contains('[') && after_table(t) => true,
        Token::Ident(t) => i > 0 && !t.ends_with('!') && ends(&v[i - 1]),
        _ => false,
    })
}
/// Names given by LET and LAMBDA, which in the file have `_xlpm.` in front, and the places
/// where MAP and company take a function, which may be the bare name of one.
pub(crate) fn let_params(v: &[Token]) -> (Vec<String>, Vec<usize>) {
    #[derive(PartialEq, Clone, Copy)]
    enum Call {
        Let,
        Lambda,
        Applies,
        Other,
    }
    let (mut r, mut bare) = (vec![], vec![]);
    // Each open parenthesis: what it calls and its current argument.
    let mut stack: Vec<(Call, usize)> = vec![];
    let comma = |i: usize| matches!(v.get(i), Some(Token::Op(o)) if *o == "," || *o == ";");
    for (i, x) in v.iter().enumerate() {
        match x {
            Token::Op("(") => {
                let mut call = Call::Other;
                if let Some(Token::Ident(t)) = i.checked_sub(1).and_then(|k| v.get(k)) {
                    let u = t.to_ascii_uppercase();
                    call = match u.rsplit('.').next().unwrap_or("") {
                        "LET" => Call::Let,
                        "LAMBDA" => Call::Lambda,
                        "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY" => Call::Applies,
                        _ => Call::Other,
                    };
                }
                stack.push((call, 0));
            }
            Token::Op(")") => {
                stack.pop();
            }
            Token::Op(",") | Token::Op(";") => {
                if let Some(p) = stack.last_mut() {
                    p.1 += 1;
                }
            }
            Token::Ident(t) => {
                let Some(call) = stack.last() else { continue };
                // The whole argument is this word.
                let first = i > 0 && (comma(i - 1) || v[i - 1] == Token::Op("("));
                match call {
                    (Call::Let, n) if n % 2 == 0 && comma(i + 1) => r.push(t.to_uppercase().trim_start_matches("_XLPM.").to_string()),
                    (Call::Lambda, _) if first && comma(i + 1) => {
                        let t = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')).unwrap_or(t).to_uppercase();
                        r.push(t.trim_start_matches("_XLPM.").trim_start_matches("_XLOP.").to_string());
                    }
                    (Call::Applies, n) if first && *n > 0 && v.get(i + 1) == Some(&Token::Op(")")) => bare.push(i),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    (r, bare)
}
/// Excel considers a file with an impossible number of arguments damaged.
fn arguments(e: &crate::parse::Expr, cv: &Conventions) -> Result<(), String> {
    use crate::parse::Expr::*;
    let wrong = || Err("la fórmula no está bien escrita".into());
    match e {
        Neg(a) | Pct(a) => arguments(a, cv),
        // `T[a]1`: something stuck to a table reference.
        Name(n) if n.contains('[') && !n.ends_with(']') => wrong(),
        // `TRUE#`: only a cell spills.
        F(n, a) if n == "ANCHORARRAY" && matches!(a[..], [V(_)]) => wrong(),
        Bin(_, a, b) => arguments(a, cv).and(arguments(b, cv)),
        F(n, a) => {
            if let Some((min, max, _)) = crate::parse::signature(n) {
                if !(min..=max).contains(&a.len()) {
                    let (n, few) = (name(n, cv), a.len() < min);
                    return Err(if few { format!("{n} tiene pocos argumentos") } else { format!("{n} tiene demasiados argumentos") });
                }
            }
            a.iter().try_for_each(|x| arguments(x, cv))
        }
        _ => Ok(()),
    }
}
/// Names (as the locale writes them) of the functions that start like this, to complete while typing.
pub fn starting_with(p: &str) -> Vec<String> {
    let p = strip_accents(p);
    let mut v: Vec<String> = crate::catalog::every().iter().filter(|f| f.calculable() && strip_accents(f.name()).starts_with(&p)).map(|f| f.name().to_string()).collect();
    v.light_sort_by_key(|x| (x.len(), x.clone()));
    v.truncate(8);
    v
}
/// Format that suits the result of a formula, if it is a date or a time.
pub(crate) fn returns_date(f: &str) -> Option<&'static str> {
    date_code(&strip_prefixes(f.split('(').next().unwrap_or("")).to_ascii_uppercase())
}
/// The same, by the name of the function.
pub(crate) fn date_code(name: &str) -> Option<&'static str> {
    match name {
        "TODAY" | "DATE" | "EDATE" | "EOMONTH" | "WORKDAY" | "DATEVALUE" | "COUPNCD" | "COUPPCD" | "EASTERSUNDAY" => Some("dd/mm/yyyy"),
        "NOW" => Some("dd/mm/yyyy h:mm"),
        "TIME" | "TIMEVALUE" => Some("h:mm"),
        _ => None,
    }
}
/// Sheet name ready for a formula, with quotes if it needs them.
pub fn quote_sheet(n: &str) -> String {
    let simple = n.chars().all(|c| c.is_alphanumeric() || c == '_') && n.chars().next().is_some_and(|c| c.is_alphabetic()) && ref_a1(n).is_none() && crate::parse::col_a1(n).is_none();
    if simple { n.into() } else { format!("'{}'", n.replace('\'', "''")) }
}

/// Two sheets and those between them, as a formula names them: `Ene:Dic`, `'Mes 1:Mes 12'`.
pub fn quote_sheets(a: &str, b: &str) -> String {
    let simple = |n| !quote_sheet(n).starts_with('\'');
    if simple(a) && simple(b) { format!("{a}:{b}") } else { format!("'{}:{}'", a.replace('\'', "''"), b.replace('\'', "''")) }
}

/// A1 reference with its `$` marks: (column, absolute, row, absolute), from zero.
pub(crate) fn ref_a1(t: &str) -> Option<(u32, bool, u32, bool)> {
    let b = t.as_bytes();
    let cf = b.first() == Some(&b'$');
    let mut i = cf as usize;
    let (mut c, mut letters) = (0u32, 0);
    while let Some(x) = b.get(i).filter(|x| x.is_ascii_alphabetic()) {
        letters += 1;
        if letters > 3 {
            return None;
        }
        c = c * 26 + ((x | 32) - b'a') as u32 + 1;
        i += 1;
    }
    let ff = b.get(i) == Some(&b'$');
    let digits = &b[i + ff as usize..];
    if letters == 0 || digits.is_empty() {
        return None;
    }
    let mut f = 0u32;
    for x in digits {
        if !x.is_ascii_digit() {
            return None;
        }
        // Past the end of the sheet however it goes on.
        f = (f * 10 + (x - b'0') as u32).min(MAX_ROWS + 1);
    }
    (f > 0 && f <= MAX_ROWS && c <= MAX_COLS).then(|| (c - 1, cf, f - 1, ff))
}

/// Moves relative references, as when copying the formula to another cell.
pub fn shift(f: &str, df: i64, dc: i64) -> String {
    let mut lost = false;
    let quick = crate::plain::rewrite(f, false, |o, x| {
        let a = &x.a;
        let to = |x: u32, d: i64, fixed: bool, max: u32| if fixed { Some(x) } else { u32::try_from(x as i64 + d).ok().filter(|x| *x < max) };
        if let Some(b) = x.b {
            return match (to(a.0, dc, a.1, MAX_COLS), to(b.0, dc, b.1, MAX_COLS)) {
                (Some(p), Some(q)) => crate::plain::push_columns(o, a, &b, p, q),
                _ => o.push_str("#REF!"),
            };
        }
        match (to(a.2, df, a.3, MAX_ROWS), to(a.0, dc, a.1, MAX_COLS)) {
            (Some(f), Some(c)) => crate::plain::push_ref(o, a, f, c),
            // It may be the end of a range.
            _ => lost = true,
        }
    });
    quick.filter(|_| !lost).unwrap_or_else(|| shift_tokens(f, df, dc))
}
/// The same when its whole row or column goes to another place, as when sorting: what it reads
/// around it goes with it, but not what it reads in another sheet than `own`, that has not moved.
pub(crate) fn carried(f: &str, df: i64, dc: i64, own: &str) -> String {
    if !f.contains('!') {
        return shift(f, df, dc);
    }
    let v = tokens(f);
    let mut at = Vec::with_capacity(v.len() + 1);
    at.push(0);
    for x in &v {
        at.push(at[at.len() - 1] + x.text().len());
    }
    let (mut o, mut done, mut i) = (String::with_capacity(f.len() + 8), 0, 0);
    while i < v.len() {
        let after = match (crate::sheet_span::span(&v, i), &v[i]) {
            (Some((_, _, n)), _) => i + n,
            (None, Token::Ident(t)) if t.ends_with('!') && crate::parse::sheet_name(t).to_lowercase() != own.to_lowercase() => i + 1,
            _ => {
                i += 1;
                continue;
            }
        };
        let end = after + crate::parse::read_ref(&v, after).map_or(0, |r| r.2);
        o.push_str(&shift(&f[at[done]..at[i]], df, dc));
        o.push_str(&f[at[i]..at[end]]);
        (i, done) = (end, end);
    }
    o.push_str(&shift(&f[at[done]..], df, dc));
    o
}
/// The same for any formula.
pub(crate) fn shift_tokens(f: &str, df: i64, dc: i64) -> String {
    let v = tokens(f);
    let mut o = String::with_capacity(f.len() + 8);
    let move_to = |x: u32, d: i64, fixed: bool, max: u32| {
        let y = if fixed { x as i64 } else { x as i64 + d };
        (0..max as i64).contains(&y).then_some(y as u32)
    };
    let mut skip = 0;
    for (i, x) in v.iter().enumerate() {
        if i < skip {
            continue;
        }
        // In `T1:T4!A1` only the last is a cell.
        if let Some((_, _, n)) = crate::sheet_span::span(&v, i) {
            v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
            skip = i + n;
            continue;
        }
        // Whole columns or rows: `A:B` and `1:3`.
        let loose = |x: &Token| matches!(x, Token::Ident(t) if ref_a1(t).is_none()) || matches!(x, Token::Num(_));
        if let Some((a, b, 3)) = crate::parse::read_ref(&v, i).filter(|r| r.2 == 3 && loose(x) && loose(&v[i + 2])) {
            let d = |b: bool| if b { "$" } else { "" };
            let cols = matches!(x, Token::Ident(t) if t.trim_start_matches('$').starts_with(|c: char| c.is_ascii_alphabetic()));
            let para = if cols { (move_to(a.0, dc, a.1, MAX_COLS), move_to(b.0, dc, b.1, MAX_COLS)) } else { (move_to(a.2, df, a.3, MAX_ROWS), move_to(b.2, df, b.3, MAX_ROWS)) };
            o.push_str(&match para {
                (Some(x), Some(y)) if cols => format!("{}{}:{}{}", d(a.1), letters(x), d(b.1), letters(y)),
                (Some(x), Some(y)) => format!("{}{}:{}{}", d(a.3), x + 1, d(b.3), y + 1),
                _ => "#REF!".into(),
            });
            skip = i + 3;
            continue;
        }
        // A range that loses one end is lost whole.
        if let Some((a, b, 3)) = crate::parse::read_ref(&v, i).filter(|_| v.get(i + 3) != Some(&Token::Op("("))) {
            let out = |c: crate::parse::Corner| move_to(c.0, dc, c.1, MAX_COLS).is_none() || move_to(c.2, df, c.3, MAX_ROWS).is_none();
            if out(a) || out(b) {
                o.push_str("#REF!");
                skip = i + 3;
                continue;
            }
        }
        match x {
            Token::Ident(t) => {
                let func = v.get(i + 1) == Some(&Token::Op("("));
                match ref_a1(t).filter(|_| !func) {
                    Some((c, cf, fi, ff)) => {
                        match (move_to(c, dc, cf, MAX_COLS), move_to(fi, df, ff, MAX_ROWS)) {
                            (Some(c), Some(fi)) => {
                                if cf {
                                    o.push('$');
                                }
                                o.push_str(&letters(c));
                                if ff {
                                    o.push('$');
                                }
                                o.push_str(&(fi + 1).to_string());
                            }
                            _ => o.push_str("#REF!"),
                        }
                    }
                    None => o.push_str(t),
                }
            }
            Token::Str(t) | Token::Num(t) | Token::Error(t) | Token::Op(t) => o.push_str(t),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn references_as_cell_ref_reads_them() {
        const P: [&str; 14] = ["$", "A", "xfd", "XFE", "ZZ", "B", "1", "0", "1048576", "1048577", "99999999999", "7", ".", "\u{f1}"];
        let mut n = 5u32;
        let mut yes = 0;
        for _ in 0..50_000 {
            let t: String = (0..5).filter_map(|_| {
                n = n.wrapping_mul(1664525).wrapping_add(1013904223);
                P.get((n >> 16) as usize % (P.len() + 6))
            }).copied().collect();
            let r = t.strip_prefix('$').unwrap_or(&t);
            let letters = r.bytes().take_while(u8::is_ascii_alphabetic).count();
            let (row, fixed) = r[letters..].strip_prefix('$').map_or((&r[letters..], false), |x| (x, true));
            let right = (1..=3).contains(&letters) && !row.is_empty() && row.bytes().all(|b| b.is_ascii_digit());
            let slow = crate::cell_ref(r).filter(|_| right).map(|(f, c)| (c, r.len() != t.len(), f, fixed));
            assert_eq!(super::ref_a1(&t), slow, "{t}");
            yes += slow.is_some() as u32;
        }
        assert!(yes > 1000, "{yes}");
    }
    #[test]
    fn translates() {
        assert_eq!(to_spanish("SUM(A1,B2)"), "SUMA(A1;B2)");
        assert_eq!(to_spanish("IF(A1>=1.5,\"a,b\",#N/A)"), "SI(A1>=1,5;\"a,b\";#N/D)");
        assert_eq!(to_spanish("_xlfn.XLOOKUP(1,'Hoja, 1'!A:A,{1,2;3,4})"), "BUSCARX(1;'Hoja, 1'!A:A;{1\\2;3\\4})");
        assert_eq!(to_spanish("Tabla1[[#This Row],[Coste, €]]*TRUE"), "Tabla1[@[Coste, €]]*VERDADERO");
        assert_eq!(to_spanish("LOG10(A1)+1E+05"), "LOG10(A1)+1E+05");
    }
    #[test]
    fn brackets_are_closed() {
        for f in ["=[", "=T[a", "=SUM(T[[a])", "=[*\"x\"", "=T['[a", "=T[a]1", "=[]1#", "=SUM([]9)", "=TRUE#"] {
            assert!(from_local(f).is_err(), "{f}");
        }
        for f in ["=A1#", "=x#", "=T[a]*2", "=SUM(T[[a]:[b]])"] {
            assert!(from_local(f).is_ok(), "{f}");
        }
        assert_eq!(from_local("=T['[a']]").as_deref(), Ok("T['[a']]"));
    }
    #[test]
    fn two_references_need_something_between_them() {
        use ooxml::regional::EN_US;
        for f in ["=1:1A1", "=[@a]$B$2A1(1:1)", "=[@a]$B$2", "=T[a]B1", "=T[[#Data],[a]]B1", "=INDEX(A1:B2,1,1)A1", "=SUM(A:A 3)", "=(A1)B1", "=A1#B1", "=SUM(1:1A1)", "=\"a\"A1", "=#N/A A1B(", "={1,2}A1"] {
            assert!(from_regional(f, &EN_US).is_err(), "{f}");
        }
        for f in ["A1 B1", "A1:B3 B1:B9", "T[a] B1", "(A1:B3) B1", "SUM(1:1 A:A)", "SUM(A:A 1:1)", "SUM(A1:B3 $2:3)", "Sheet2!A1", "'a b'!A1", "Sheet2!1:1 A1", "[1]Sheet2!A1", "'[1]a b'!A1", "2026!A1", "T[[a]:[b]]", "SUM(Sheet1:Sheet3!A1)", "LAMBDA(x,x+1)(2)"] {
            assert!(from_regional(&format!("={f}"), &EN_US).is_ok(), "{f}: {:?}", from_regional(&format!("={f}"), &EN_US));
        }
        for f in ["#REF!A1", "[1]!name", "[1]name"] {
            assert!(!super::stuck(&super::tokens(f)), "{f}");
        }
        for f in ["=[@a]", "=[@a]*2", "=[@[a b]] B1", "=A1# B1", "=T[@a]"] {
            assert!(from_regional(f, &EN_US).is_ok(), "{f}: {:?}", from_regional(f, &EN_US));
        }
    }
    #[test]
    fn moves() {
        assert_eq!(shift("SUM(A:$B)+SUM(1:$2)+SUM(Otra!C:C)+LOG10(A1)", 1, 1), "SUM(B:$B)+SUM(2:$2)+SUM(Otra!D:D)+LOG10(B2)");
        assert_eq!(shift("SUM(A:A)", 0, -1), "SUM(#REF!)");
        // With one end out all of it is, as in Excel, and the other sheet stays.
        assert_eq!(shift("SUM(B2:B7)+B7", -6, 0), "SUM(#REF!)+B1");
        assert_eq!(shift("SUM(Hoja2!B7:$B$1,C9)", -6, 1), "SUM(Hoja2!C1:$B$1,D3)");
        assert_eq!(shift("SUM(Hoja2!B$7:B2,\"a\")", -6, 0), "SUM(Hoja2!#REF!,\"a\")");
        assert_eq!(shift("A1+$B$2+C$3*LOG10(D4)", 1, 2), "C2+$B$2+E$3*LOG10(F5)");
        assert_eq!(shift("A1&\"A1\"&'A1'!B1", -1, 0), "#REF!&\"A1\"&'A1'!#REF!");
        assert_eq!(shift("SUM(A1:A3)", 1, 0), "SUM(A2:A4)");
    }
    #[test]
    fn does_not_fail_on_garbage() {
        for s in ["", "\"", "'", "[", "#", "ñ(", "{", "1E", "$", "A$", "$$1", "'a''"] {
            to_spanish(s);
            shift(s, 1, 1);
        }
    }
}

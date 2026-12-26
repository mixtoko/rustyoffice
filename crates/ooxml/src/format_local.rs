//! Number format codes as people write them in their language: `dd/mm/aaaa`, `TT.MM.JJJJ`,
//! `#.##0,00`. Files always keep them in English.
use crate::regional::{Conventions, Regional};

/// The letters of the day and of the year in the codes of a language.
fn letters(r: Regional) -> (char, char) {
    use Regional::*;
    match r {
        EsEs | EsMx | PtPt | PtBr | CaEs | GlEs => ('d', 'a'),
        FrFr => ('j', 'a'),
        DeDe => ('t', 'j'),
        ItIt => ('g', 'a'),
        NlNl => ('d', 'j'),
        PlPl => ('d', 'r'),
        _ => ('d', 'y'),
    }
}
/// What other languages call General.
const GENERAL: [&str; 7] = ["Estándar", "Standard", "Generale", "Geral", "Standaard", "Standardowy", "Ogólny"];
/// The colours that go between brackets: in English, Spanish, German, French, Italian, Portuguese, Catalan,
/// Galician, Dutch and Polish.
const COLORS: [[&str; 10]; 8] = [
    ["Red", "Rojo", "Rot", "Rouge", "Rosso", "Vermelho", "Vermell", "Vermello", "Rood", "Czerwony"],
    ["Blue", "Azul", "Blau", "Bleu", "Blu", "Azul", "Blau", "Azul", "Blauw", "Niebieski"],
    ["Green", "Verde", "Grün", "Vert", "Verde", "Verde", "Verd", "Verde", "Groen", "Zielony"],
    ["Black", "Negro", "Schwarz", "Noir", "Nero", "Preto", "Negre", "Negro", "Zwart", "Czarny"],
    ["White", "Blanco", "Weiß", "Blanc", "Bianco", "Branco", "Blanc", "Branco", "Wit", "Biały"],
    ["Yellow", "Amarillo", "Gelb", "Jaune", "Giallo", "Amarelo", "Groc", "Amarelo", "Geel", "Żółty"],
    ["Cyan", "Cian", "Cyan", "Cyan", "Ciano", "Ciano", "Cian", "Ciano", "Cyaan", "Cyjan"],
    ["Magenta", "Magenta", "Magenta", "Magenta", "Magenta", "Magenta", "Magenta", "Maxenta", "Magenta", "Magenta"],
];
/// Which of them are those of a language.
fn color_names(r: Regional) -> usize {
    use Regional::*;
    match r {
        EsEs | EsMx => 1,
        DeDe => 2,
        FrFr => 3,
        ItIt => 4,
        PtPt | PtBr => 5,
        CaEs => 6,
        GlEs => 7,
        NlNl => 8,
        PlPl => 9,
        _ => 0,
    }
}

/// A piece of a code: as it is, or one character that may change.
enum Piece<'a> {
    Kept(&'a str),
    Bracket(&'a str),
    General(&'a str),
    Free(char),
}
/// How many bytes the word General takes there, in English or in another language.
fn general(rest: &str, after: Option<char>) -> Option<usize> {
    let letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
    if letter(after) {
        return None;
    }
    // «Standardowy» before «Standard».
    ["General"].iter().chain(&GENERAL).filter_map(|g| {
        let mut n = 0;
        let mut own = rest.chars();
        for x in g.chars() {
            let c = own.next()?;
            if !c.to_lowercase().eq(x.to_lowercase()) {
                return None;
            }
            n += c.len_utf8();
        }
        (!letter(own.next())).then_some(n)
    }).max()
}
/// Quoted text, escaped characters, brackets and AM/PM are not letters of a date.
fn pieces(code: &str) -> Vec<Piece<'_>> {
    let mut v = vec![];
    let mut i = 0;
    while let Some(c) = code[i..].chars().next() {
        let rest = &code[i..];
        if let Some(n) = c.is_alphabetic().then(|| general(rest, code[..i].chars().next_back())).flatten() {
            v.push(Piece::General(&rest[..n]));
            i += n;
            continue;
        }
        let upto = |end: Option<usize>| end.map_or(rest.len(), |e| e + 2);
        let n = match c {
            '"' => upto(rest[1..].find('"')),
            '[' => upto(rest[1..].find(']')),
            '\\' | '_' | '*' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            _ if rest.get(..5).is_some_and(|x| x.eq_ignore_ascii_case("AM/PM")) => 5,
            _ if rest.get(..3).is_some_and(|x| x.eq_ignore_ascii_case("A/P")) => 3,
            _ => {
                v.push(Piece::Free(c));
                i += c.len_utf8();
                continue;
            }
        };
        v.push(if c == '[' { Piece::Bracket(&rest[..n]) } else { Piece::Kept(&rest[..n]) });
        i += n;
    }
    v
}
fn is_digit(c: Option<char>) -> bool {
    matches!(c, Some('0' | '#' | '?'))
}
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{202f}')
}
/// Which of the characters are separators of a number: next to a digit, or in a row after one.
fn separators(v: &[Piece], sep: impl Fn(char) -> bool) -> Vec<bool> {
    let free = |i: usize| match v.get(i) {
        Some(Piece::Free(c)) => Some(*c),
        _ => None,
    };
    let mut out = vec![false; v.len()];
    for i in 0..v.len() {
        out[i] = free(i).is_some_and(&sep) && (is_digit(free(i + 1)) || i > 0 && (is_digit(free(i - 1)) || out[i - 1]));
    }
    out
}
/// A colour between brackets, whatever its language, with its name in the one of that place.
fn color(b: &str, name: usize) -> Option<String> {
    let n = b.strip_prefix('[')?.strip_suffix(']')?.to_lowercase();
    COLORS.iter().find(|v| v.iter().any(|x| x.to_lowercase() == n)).map(|v| format!("[{}]", v[name]))
}

/// Whether the separators are those of a language with decimal comma, in a formula. Codes copied from elsewhere
/// come in English: `0.00` and `#,##0` are understood in both.
fn comma_decimals(v: &[Piece], seps: &[bool], comma: bool) -> bool {
    let free = |i: usize| match v.get(i) {
        Some(Piece::Free(c)) => Some(*c),
        _ => None,
    };
    let last = (0..v.len()).rev().find(|i| seps[*i] && is_digit(free(i + 1)));
    let Some(i) = last else {
        // Only at the end, to divide by a thousand: «0..».
        return comma && (0..v.len()).any(|i| seps[i] && free(i) == Some('.'));
    };
    let following = (i + 1..v.len()).take_while(|k| is_digit(free(*k))).count();
    // Three digits after the separator with «#» in front are thousands.
    let thousands = following == 3 && (!comma && free(i) == Some(',') || i > 0 && free(i - 1) == Some('#') && free(i + 1) == Some('#'));
    (free(i) == Some(',')) != thousands
}

/// Whether they have to be changed in a code typed where it was shown by `to_local`: the separators
/// are those of the language, so `0,000` has three decimals and `0.000`, thousands. Only what
/// cannot be but English is taken as such: `#,##0.00`, or `0.00` on its own.
fn own_separators(v: &[Piece], seps: &[bool], c: &Conventions) -> bool {
    if c.decimal != ',' {
        return false;
    }
    let free = |i: usize| match v.get(i) {
        Some(Piece::Free(c)) => Some(*c),
        _ => None,
    };
    // Each section of the code on its own.
    let mut last: Option<char> = None;
    for i in 0..v.len() {
        if free(i) == Some(';') {
            last = None;
        }
        if !seps[i] || !is_digit(free(i + 1)) {
            continue;
        }
        let x = free(i);
        // A point after a comma is the decimal one: that is English.
        if x == Some('.') {
            if last == Some(',') {
                return false;
            }
            // «0.00», alone, is not how thousands are written; and where they go with a space, no point is.
            let zeros = (i + 1..v.len()).take_while(|k| free(*k) == Some('0')).count();
            let alone = last.is_none() && !is_digit(free(i + 1 + zeros)) && seps.get(i + 1 + zeros) != Some(&true);
            if c.thousands != '.' || alone && zeros != 3 && !matches!(i.checked_sub(1).and_then(free), Some('#' | '?')) {
                return false;
            }
        }
        last = x;
    }
    true
}

/// A code typed in a formula in that language, in English. Those already in English stay.
pub fn from_local(code: &str, c: &Conventions) -> String {
    english(code, c, true)
}
/// The same for a code that was shown by `to_local` and edited.
pub fn from_shown(code: &str, c: &Conventions) -> String {
    english(code, c, false)
}
fn english(code: &str, c: &Conventions, any: bool) -> String {
    let t = code.trim();
    if GENERAL.iter().any(|g| g.to_lowercase() == t.to_lowercase()) {
        return "General".into();
    }
    let v = pieces(code);
    let has = |x: char| v.iter().any(|p| matches!(p, Piece::Free(c) if c.eq_ignore_ascii_case(&x)));
    let (day, year) = letters(c.regional);
    // In Spanish anywhere, as before: «aaaa» means nothing else.
    let year = if year == 'y' { 'a' } else { year };
    let (year, day) = (Some(year).filter(|_| !has('y')), Some(day).filter(|d| *d != 'd' && !has('d')));
    let seps = separators(&v, |c| matches!(c, ',' | '.'));
    let swap = if any { comma_decimals(&v, &seps, c.decimal == ',') } else { own_separators(&v, &seps, c) };
    // Not in a fraction: «# ?/?».
    let spaces = if c.thousands == '\u{a0}' && !has('/') { separators(&v, is_space) } else { vec![false; v.len()] };
    let next = |i: usize| matches!(v.get(i + 1), Some(Piece::Free(c)) if is_digit(Some(*c)));
    let mut o = String::with_capacity(code.len());
    for (i, p) in v.iter().enumerate() {
        match p {
            Piece::Kept(s) => o.push_str(s),
            Piece::General(_) => o.push_str("General"),
            Piece::Bracket(s) => o.push_str(&color(s, 0).unwrap_or_else(|| s.to_string())),
            // At the end, to divide by a thousand: a space there would be taken for a space.
            Piece::Free(',') if seps[i] && c.thousands == '\u{a0}' && !next(i) => o.push(','),
            Piece::Free(',') if seps[i] && swap => o.push('.'),
            Piece::Free('.') if seps[i] && swap => o.push(','),
            Piece::Free(_) if spaces[i] && next(i) => o.push(','),
            Piece::Free(x) if year.is_some_and(|y| y.eq_ignore_ascii_case(x)) => o.push('y'),
            Piece::Free(x) if day.is_some_and(|d| d.eq_ignore_ascii_case(x)) => o.push('d'),
            Piece::Free(x) => o.push(*x),
        }
    }
    o
}

/// A code of a file as that language writes it, to show it and edit it.
pub fn to_local(code: &str, c: &Conventions) -> String {
    if code.trim().eq_ignore_ascii_case("General") {
        return code.into();
    }
    let v = pieces(code);
    let (day, year) = letters(c.regional);
    let seps = separators(&v, |c| matches!(c, ',' | '.'));
    let next = |i: usize| matches!(v.get(i + 1), Some(Piece::Free(c)) if is_digit(Some(*c)));
    let mut o = String::with_capacity(code.len());
    for (i, p) in v.iter().enumerate() {
        match p {
            Piece::Kept(s) | Piece::General(s) => o.push_str(s),
            Piece::Bracket(s) => o.push_str(&color(s, color_names(c.regional)).unwrap_or_else(|| s.to_string())),
            Piece::Free(',') if seps[i] && c.thousands == '\u{a0}' && !next(i) => o.push(','),
            Piece::Free(',') if seps[i] => o.push(c.thousands),
            Piece::Free('.') if seps[i] => o.push(c.decimal),
            Piece::Free('y' | 'Y') => o.push(year),
            Piece::Free('d' | 'D') => o.push(day),
            Piece::Free(x) => o.push(*x),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use Regional::*;

    /// Shown with the names of each language, and understood again.
    #[test]
    fn colors_of_each_language() {
        let code = "0;[Red]-0;[Color3]0;[Yellow]@";
        for (r, shown) in [(EsEs, "0;[Rojo]-0;[Color3]0;[Amarillo]@"), (DeDe, "0;[Rot]-0;[Color3]0;[Gelb]@"), (EnUs, code), (PlPl, "0;[Czerwony]-0;[Color3]0;[Żółty]@")] {
            assert_eq!(to_local(code, r.conventions()), shown);
            assert_eq!((from_shown(shown, r.conventions()), from_local(shown, r.conventions())), (code.into(), code.into()));
        }
    }
    #[test]
    fn typed_in_each_language() {
        let t = |r: Regional, s: &str| from_local(s, r.conventions());
        assert_eq!(t(EsEs, "dd/mm/aaaa"), "dd/mm/yyyy");
        assert_eq!(t(EsEs, "dddd d \"de aa\" mmmm"), "dddd d \"de aa\" mmmm");
        assert_eq!(t(EsEs, "hh:mm AM/PM aa"), "hh:mm AM/PM yy");
        assert_eq!(t(DeDe, "TT.MM.JJJJ hh:mm"), "dd.MM.yyyy hh:mm");
        assert_eq!(t(DeDe, "TT.MM.JJJJ ss,00"), "dd.MM.yyyy ss.00");
        assert_eq!(t(FrFr, "jj/mm/aaaa"), "dd/mm/yyyy");
        assert_eq!(t(FrFr, "# ##0,00 \"€\""), "#,##0.00 \"€\"");
        assert_eq!(t(ItIt, "gg/mm/aaaa"), "dd/mm/yyyy");
        assert_eq!(t(NlNl, "dd-mm-jjjj"), "dd-mm-yyyy");
        assert_eq!(t(PlPl, "dd.mm.rrrr"), "dd.mm.yyyy");
        assert_eq!(t(EnUs, "dd/mm/yyyy"), "dd/mm/yyyy");
        for (s, e) in [("0,0", "0.0"), ("#.##0,00 €", "#,##0.00 €"), ("#.##0", "#,##0"), ("0..", "0,,"), ("0,00%", "0.00%"), ("0,0;[Rojo]-0,0", "0.0;[Red]-0.0")] {
            assert_eq!(t(EsEs, s), e, "{s}");
        }
        // English codes are understood too.
        for s in ["#,##0.00", "#,##0", "0.00", "dd/mm/yyyy", "General", "@", "[h]:mm:ss", "0.00E+00", "# ?/?"] {
            assert_eq!(t(EsEs, s), s, "{s}");
        }
        assert_eq!(t(DeDe, "Standard"), "General");
        assert_eq!((t(EnUs, "0,000"), t(EsEs, "0,000"), t(FrFr, "# ?/?")), ("0,000".into(), "0.000".into(), "# ?/?".into()));
    }
    /// Three digits after the comma of the language are decimals; after its dot, thousands.
    #[test]
    fn three_digits_after_the_separator() {
        let from_local = from_shown;
        for r in [EsEs, DeDe, ItIt, PtBr, FrFr, PlPl, EnUs] {
            let c = r.conventions();
            for code in ["0,000", "#,#", "#,000", "0.000", "#,##0", "#.###", "#,##0.000", "0,", "0.0,,"] {
                assert_eq!(from_local(&to_local(code, c), c), code, "{r:?} {}", to_local(code, c));
            }
        }
        for (s, e) in [("0,00", "0.00"), ("0.00", "0.00"), ("#,##0.00", "#,##0.00"), ("#.##0", "#,##0"), ("ss.00", "ss.00"), ("0.00;-0.00", "0.00;-0.00")] {
            assert_eq!(from_shown(s, EsEs.conventions()), e, "{s}");
        }
    }
    #[test]
    fn general_is_one_word() {
        for r in [EsEs, DeDe, ItIt, PtBr, FrFr, NlNl, PlPl, EnUs] {
            let c = r.conventions();
            for code in ["General;[Red]-General", "General\" h\"", "General;-General"] {
                assert_eq!(from_local(&to_local(code, c), c), code, "{r:?} {}", to_local(code, c));
            }
        }
        assert_eq!(from_local("Standard;[Rot]-Standard", DeDe.conventions()), "General;[Red]-General");
        assert_eq!(from_local("Standardowy;-Standardowy", PlPl.conventions()), "General;-General");
    }
    #[test]
    fn shown_and_typed_again_it_is_the_same() {
        for r in [EsEs, EsMx, EnUs, EnGb, FrFr, DeDe, ItIt, PtPt, PtBr, CaEs, GlEs, EuEs, NlNl, PlPl] {
            let c = r.conventions();
            for code in (0..50).filter_map(crate::format::builtin).chain(["dd/mm/yyyy", "yyyy\\-mm\\-dd", "[$-40A]d \"de\" mmmm", "#,##0.0,,\" M\"", "#,##0.00\\ \"€\";[Red]\\-#,##0.00\\ \"€\"", "h:mm AM/PM", "#,##0.00\u{a0}€"]) {
                let (seen, again) = (to_local(code, c), from_shown(&to_local(code, c), c));
                assert!(again.eq_ignore_ascii_case(code), "{r:?} {code} {seen} {again}");
            }
        }
        assert_eq!(to_local("dd/mm/yyyy", EsEs.conventions()), "dd/mm/aaaa");
        assert_eq!(to_local("#,##0.00", DeDe.conventions()), "#.##0,00");
    }
    #[test]
    fn broken_codes_do_not_stop_it() {
        for s in ["\"", "[", "\\", "_", "*", "é\\é_ñ\"ñ", ".,.,", "[[]", "a/", "AM/P", "\u{a0}0\u{a0}"] {
            for r in [EsEs, FrFr, PlPl] {
                from_local(s, r.conventions());
                to_local(s, r.conventions());
            }
        }
    }
}

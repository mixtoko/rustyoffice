use super::*;

fn o(caps: bool, word: bool, regex: bool) -> Options {
    Options { caps, word, regex, ..Default::default() }
}
fn find_matches(what: &str, op: Options, t: &str) -> Vec<&'static str> {
    let p = Pattern::new(what, op).unwrap();
    p.find_matches(t).into_iter().map(|(a, b)| &*String::leak(t[a..b].to_string())).collect()
}
fn re(what: &str, t: &str) -> Vec<&'static str> {
    find_matches(what, o(false, false, true), t)
}

#[test]
fn plain_text_without_regex() {
    let t = "Casa casa CASA casamiento ÁRBOL árbol";
    assert_eq!(find_matches("casa", o(false, false, false), t).len(), 4);
    assert_eq!(find_matches("casa", o(true, false, false), t), ["casa", "casa"]);
    assert_eq!(find_matches("casa", o(false, true, false), t), ["Casa", "casa", "CASA"]);
    assert_eq!(find_matches("árbol", o(false, false, false), t), ["ÁRBOL", "árbol"]);
    // Regular expression characters are plain text here.
    assert_eq!(find_matches("a.b", o(false, false, false), "axb a.b"), ["a.b"]);
    // A non-breaking space is found as a space.
    assert_eq!(find_matches("a b", o(false, false, false), "a\u{a0}b"), ["a\u{a0}b"]);
    assert!(Pattern::new("", Options::default()).unwrap().find_matches("abc").is_empty());
    // Not overlapping.
    assert_eq!(find_matches("aa", o(false, false, false), "aaaa"), ["aa", "aa"]);
}

#[test]
fn expressions() {
    assert_eq!(re("c.sa", "casa cosa cesta"), ["casa", "cosa"]);
    assert_eq!(re("ca(s|m)a", "casa cama capa"), ["casa", "cama"]);
    assert_eq!(re("[0-9]+", "a 12 b 345"), ["12", "345"]);
    assert_eq!(re("\\d{2,3}", "1 12 1234"), ["12", "123"]);
    assert_eq!(re("\\bpar\\w*", "par parte apartar parcela"), ["par", "parte", "parcela"]);
    assert_eq!(re("^Hola", "Hola Hola\nHola"), ["Hola", "Hola"]);
    assert_eq!(re("fin$", "fin fin\nfin"), ["fin", "fin"]);
    assert_eq!(re("[^aeiou ]+", "hola mundo"), ["h", "l", "m", "nd"]);
    assert_eq!(re("colou?r", "color colour colouur"), ["color", "colour"]);
    assert_eq!(re("a.*?b", "aXbYb"), ["aXb"]);
    assert_eq!(re("a.*b", "aXbYb"), ["aXbYb"]);
    assert_eq!(re("\\s+", "a  b\tc"), ["  ", "\t"]);
    assert_eq!(re("\\.", "a.b"), ["."]);
    assert_eq!(re("(?:ab)+", "ababx ab"), ["abab", "ab"]);
    // Case folding with accents, also in classes.
    assert_eq!(re("ÁRBOL", "árbol Árbol"), ["árbol", "Árbol"]);
    assert_eq!(re("[a-z]+", "ABC"), ["ABC"]);
    assert_eq!(find_matches("[a-z]+", o(true, false, true), "ABC abc"), ["abc"]);
    // Whole words with a pattern.
    assert_eq!(find_matches("ca.a", o(false, true, true), "casa casas cama"), ["casa", "cama"]);
    // Empty matches are not results.
    assert_eq!(re("x*", "abc"), Vec::<&str>::new());
    assert_eq!(re("\\u00e1", "á"), ["á"]);
}

#[test]
fn errors() {
    let f = |s: &str| Pattern::new(s, o(false, false, true)).err();
    assert_eq!(f("(ab"), Some(RegexError::Paren));
    assert_eq!(f("ab)"), Some(RegexError::Paren));
    assert_eq!(f("[ab"), Some(RegexError::Bracket));
    assert_eq!(f("[z-a]"), Some(RegexError::Bracket));
    assert_eq!(f("*a"), Some(RegexError::Repeat));
    assert_eq!(f("a{3,1}"), Some(RegexError::Repeat));
    assert_eq!(f("a**"), Some(RegexError::Repeat));
    assert_eq!(f("\\q"), Some(RegexError::Escape));
    assert_eq!(f(&"(".repeat(100)), Some(RegexError::TooComplex));
    assert_eq!(f("(a{1000}){1000}"), Some(RegexError::TooComplex));
    // The same text without regular expressions is fine.
    assert!(Pattern::new("(ab", o(false, false, false)).is_ok());
}

#[test]
fn replace_with_groups() {
    let p = Pattern::new("(\\w+)@(\\w+)", o(false, false, true)).unwrap();
    assert_eq!(p.replace("ana@casa y luis@obra", "$2 de $1"), ("casa de ana y obra de luis".into(), 2));
    let p = Pattern::new("\\d+", o(false, false, true)).unwrap();
    assert_eq!(p.replace("12 y 3", "[&]").0, "[12] y [3]");
    assert_eq!(p.replace("12", "\\& \\$1 $x").0, "& $1 $x");
    let t = "a 12 b 345";
    let h = p.find_matches(t);
    assert_eq!(p.substitute(t, h[1], "<$0>"), "<345>");
    // Without regular expressions the replacement is literal.
    let p = Pattern::new("a", Options::default()).unwrap();
    assert_eq!(p.replace("banana", "$1&").0, "b$1&n$1&n$1&");
}

#[test]
fn bad_patterns_do_not_hang() {
    // Exponential for a naive backtracker; here it is bounded.
    let t = "a".repeat(5000);
    let p = Pattern::new("(a*)*b", o(false, false, true)).unwrap();
    let begin = testdir::CpuTimer::start();
    assert!(p.find_matches(&t).is_empty());
    assert!(begin.elapsed().as_secs() < 40);
    let p = Pattern::new("(a|aa)+$", o(false, false, true)).unwrap();
    assert_eq!(p.find_matches(&t).len(), 1);
    // A text too large for the visited set still works, with a step budget.
    let t = "ab".repeat(400_000);
    let p = Pattern::new("b(a|b)", o(false, false, true)).unwrap();
    assert!(!p.find_matches_up_to(&t, 10).is_empty());
}

#[test]
fn accents_aside() {
    let find = |what: &str, t: &str, regex: bool, caps: bool| Pattern::new(what, Options { accents: true, regex, caps, ..Default::default() }).unwrap().find_matches(t).len();
    assert_eq!(find("accion", "Acción, ACCIÓN y accion", false, false), 3);
    assert_eq!(find("Acción", "Acción, ACCIÓN y accion", false, true), 1);
    assert_eq!(find("ano", "año ano ÁNO", false, false), 2);
    assert_eq!(find("c[aeiou]ntico", "cántico", true, false), 1);
    assert_eq!(find("zlaty|cislo", "zlatý číslo ÿ Œ ŀ", true, false), 2);
    // Every one of them stays a letter, and the two halves of the table are in place.
    for (a, b) in ["ÀÖØÝàöøýÿ", "ĀāČčĎďŃńŒœŘřŠšŤťŮůŸŹźŽžĿŀĸŉŦŧ"].iter().zip(["AOØYaoøyy", "AaCcDdNnŒœRrSsTtUuYZzZzĿŀĸŉŦŧ"]) {
        assert_eq!(a.chars().map(plain).collect::<String>(), b);
    }
    assert!(Pattern::new("accion", Options::default()).unwrap().find_matches("acción").is_empty());
}

#[test]
fn accents_aside_of_letters_in_two_pieces() {
    let find = |what: &str, t: &str, regex: bool| {
        let p = Pattern::new(what, Options { accents: true, regex, word: true, ..Default::default() }).unwrap();
        p.find_matches(t).into_iter().map(|(a, b)| t[a..b].to_string()).collect::<Vec<_>>()
    };
    let t = "la accio\u{301}n, ACCIO\u{301}N y acción. an\u{303}o ano";
    let three = ["accio\u{301}n", "ACCIO\u{301}N", "acción"];
    for what in ["accion", "acción", "accio\u{301}n"] {
        assert_eq!((find(what, t, false), find(what, t, true)), (three.map(String::from).to_vec(), three.map(String::from).to_vec()), "{what}");
    }
    // The ñ goes on being another letter.
    assert_eq!(find("ano", t, false), ["ano"]);
    for what in ["año", "an\u{303}o"] {
        assert_eq!(find(what, t, false), ["an\u{303}o"]);
    }
    assert_eq!(find("a", "a\u{301}", false), ["a\u{301}"]);
    assert_eq!(find("a", "\u{301}a", false), ["a"]);
}

#[test]
fn words_that_are_almost_these() {
    let find = |what: &str, t: &str| {
        let p = Pattern::new(what, Options { similar: true, ..Default::default() }).unwrap();
        p.find_matches(t).into_iter().map(|(a, b)| t[a..b].to_string()).collect::<Vec<_>>()
    };
    assert_eq!(find("González", "Gonzales, GONZÁLEZ, Gonález y Gómez"), ["Gonzales", "GONZÁLEZ", "Gonález"]);
    // One changed, one more, one less and two swapped; two of those are too many for a short word.
    assert_eq!(find("casa", "cosa casas caa csaa cosas kosa"), ["cosa", "casas", "caa", "csaa"]);
    assert_eq!(find("de 2025", "de 2026, dé 2025, da 2025"), ["dé 2025"]);
    assert_eq!(find("Mireia Puig", "con Mireya  Puigi, y Mireia"), ["Mireya  Puigi"]);
    assert_eq!(find("accio\u{301}n", "una acio\u{301}n"), ["acio\u{301}n"]);
    assert!(find("...", "a... b").len() == 1 && find("casa", "").is_empty());
    // Long words, one after another, take no more than their letters.
    let clock = testdir::CpuTimer::start();
    let long = "a".repeat(5000);
    assert_eq!(find(&long, &format!("{long} {long}b")), [long.clone()]);
    assert!(find("abcdefghijklmnopqrstuvwxyzabcdefghijkl", &"abcdefghijklmnopqrstuvwxyzabcdefghijkm ".repeat(5000)).len() == 5000);
    assert!(clock.elapsed().as_secs() < 10);
}

#[test]
fn a_whole_cell() {
    let p = |s: &str, regex| Pattern::new(s, o(false, false, regex)).unwrap().whole();
    assert!(p("Ana", false).any("ana") && !p("ana", false).any("anabel") && !p("ana", false).any("ana ana") && !p("aa", false).any("aaaa"));
    // The longest of the alternatives counts, although the first one is found before.
    assert!(p("a|ab", true).any("ab") && !p("a|b", true).any("ab") && !p("b", true).any("ab"));
    assert!(p("a+", true).any("aaa") && !p("a", true).any("a\nb") && p("(a|b)*c", true).any("abac"));
    assert_eq!(p("a(b)", true).replace("ab", "$1").0, "b");
    let aside = Pattern::new("accion", Options { accents: true, ..Default::default() }).unwrap().whole();
    assert!(aside.any("Acción") && aside.any("accio\u{301}n") && !aside.any("acciones"));
    let near = Pattern::new("casa", Options { similar: true, ..Default::default() }).unwrap().whole();
    assert!(near.any("cosa") && near.any("casa") && !near.any("cosa y casa"));
    assert!(p("", true).no_text() && !p("", true).any(""));
}

/// Plain text is found by its first letter without looking at each one: it is what comparing each of
/// them gives.
#[test]
fn like_letter_by_letter() {
    let some = ['a', 'A', 'b', 'B', 'k', '\u{212a}', 'ñ', 'Ñ', 'á', 'İ', 'i', ' ', '\u{a0}', '漢', '-'];
    let mut n = 7usize;
    let mut text = |len: usize| -> String {
        (0..len).map(|_| {
            n = n * 48271 % 2147483647;
            some[n % some.len()]
        }).collect()
    };
    let mut found = 0;
    for i in 0..20_000 {
        let (what, t) = (text(1 + i % 3), text(i % 40));
        let op = Options { caps: i % 2 == 0, word: i % 5 == 0, accents: i % 7 == 0, ..Default::default() };
        let c: Vec<(usize, char)> = t.char_indices().collect();
        let a: Vec<char> = what.chars().map(|c| fold(c, op)).collect();
        let (mut v, mut k) = (vec![], 0);
        while k + a.len() <= c.len() {
            let same = (0..a.len()).all(|j| fold(c[k + j].1, op) == a[j]);
            let edge = |j: Option<usize>| j.and_then(|j| c.get(j)).is_some_and(|x| is_word_char(x.1));
            if same && !(op.word && (edge(k.checked_sub(1)) || edge(Some(k + a.len())))) {
                v.push((c[k].0, c.get(k + a.len()).map_or(t.len(), |x| x.0)));
                k += a.len();
            } else {
                k += 1;
            }
        }
        assert_eq!(Pattern::new(&what, op).unwrap().find_matches(&t), v, "{what:?} in {t:?}");
        found += v.len();
    }
    assert!(found > 5_000, "{found}");
}

/// Of a text of several paragraphs: what is found and what is left, their ends as `|`.
fn lined(what: &str, by: &str, regex: bool, text: &str) -> (usize, String) {
    let text = text.replace('|', "\u{2029}");
    let p = Pattern::lines(what, Options { regex, ..Default::default() }).unwrap();
    let (s, n) = p.replace(&text, &replacement(by, regex));
    (n, s.replace('\u{2029}', "|"))
}
#[test]
fn from_one_paragraph_to_another() {
    let r = |n: usize, s: &str| (n, s.to_string());
    assert_eq!(lined("\\n", " ", true, "a|b|c"), r(2, "a b c"));
    assert_eq!(lined("$", " ", true, "a|b"), r(1, "a b"));
    assert_eq!(lined("\\n\\n", "\\n", true, "a||b|c"), r(1, "a|b|c"));
    assert_eq!(lined("(\\w)\\n(\\w)", "$2\\n$1", true, "ab|cd.|e"), r(1, "ac|bd.|e"));
    assert_eq!(lined("^p^p", "^p", false, "a||b"), r(1, "a|b"));
    assert_eq!(lined("a^pb", "^t^^p", false, "xa|by"), r(1, "x\t^py"));
    assert_eq!(lined("^l", "^p", false, "a\nb"), r(1, "a|b"));
    // Nothing that is not said goes over the end of a paragraph.
    assert_eq!(lined("a.b", "x", true, "a|b a-b"), r(1, "a|b x"));
    assert_eq!(lined("a[^x]b", "x", true, "a|b a-b"), r(1, "a|b x"));
    assert_eq!(lined("^b$", "x", true, "a|b|c"), r(1, "a|x|c"));
    // A `^` of its own is what it is.
    assert_eq!(lined("2^3", "8", false, "2^3"), r(1, "8"));
}
#[test]
fn whether_it_goes_over_the_end_of_a_paragraph() {
    let p = |s: &str, regex: bool| Pattern::lines(s, Options { regex, ..Default::default() }).unwrap();
    assert!(p("a\\nb", true).across() && p("$", true).across() && p("^p", false).across());
    assert!(!p("a$", true).across() && !p("^$", true).across() && !p("a", false).across() && !p("^t", false).across() && !p("\\n", false).across());
    assert!(p("^$", true).blank() && p("^\\s*$", true).blank() && !p("^a$", true).blank());
    assert!(p("^\\s*$", true).fits("  ") && p("^\\s*$", true).fits("") && !p("^\\s*$", true).fits(" a"));
}

#[test]
fn what_replaces_keeps_the_capitals_of_what_was_found() {
    let done = |what: &str, by: &str, t: &str, caps: bool| Pattern::new(what, Options { caps, ..Default::default() }).unwrap().replace(t, by).0;
    assert_eq!(done("casa", "piso", "casa Casa CASA cASA", false), "piso Piso PISO piso");
    assert_eq!(done("casa", "ático", "Casa CASA", false), "Ático ÁTICO");
    assert_eq!(done("casa", "piso", "casa Casa", true), "piso Casa");
    // As it was typed, it is replaced as it was typed.
    assert_eq!(done("IBM", "Microsoft", "IBM", false), "Microsoft");
    assert_eq!(done("Casa", "piso", "Casa", false), "piso");
    // Only its capitals are being changed.
    assert_eq!(done("javascript", "JavaScript", "JAVASCRIPT Javascript", false), "JavaScript JavaScript");
    assert_eq!(done("a", "un", "A la A", false), "Un lun Un");
    assert_eq!(done("casa", "", "CASA", false), "");
    let p = Pattern::new("casa", Options::default()).unwrap();
    assert_eq!(p.substitute("la Casa", (3, 7), "piso"), "Piso");
    assert_eq!(p.as_written().replace("la Casa", "piso").0, "la piso");
}

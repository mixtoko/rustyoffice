use super::*;

fn o(mayusculas: bool, palabra: bool, regex: bool) -> Opciones {
    Opciones { mayusculas, palabra, regex }
}
fn hallar(que: &str, op: Opciones, t: &str) -> Vec<&'static str> {
    let p = Patron::nuevo(que, op).unwrap();
    p.hallar(t).into_iter().map(|(a, b)| &*String::leak(t[a..b].to_string())).collect()
}
fn re(que: &str, t: &str) -> Vec<&'static str> {
    hallar(que, o(false, false, true), t)
}

#[test]
fn texto_sin_expresiones() {
    let t = "Casa casa CASA casamiento ÁRBOL árbol";
    assert_eq!(hallar("casa", o(false, false, false), t).len(), 4);
    assert_eq!(hallar("casa", o(true, false, false), t), ["casa", "casa"]);
    assert_eq!(hallar("casa", o(false, true, false), t), ["Casa", "casa", "CASA"]);
    assert_eq!(hallar("árbol", o(false, false, false), t), ["ÁRBOL", "árbol"]);
    // Regular expression characters are plain text here.
    assert_eq!(hallar("a.b", o(false, false, false), "axb a.b"), ["a.b"]);
    // A non-breaking space is found as a space.
    assert_eq!(hallar("a b", o(false, false, false), "a\u{a0}b"), ["a\u{a0}b"]);
    assert!(Patron::nuevo("", Opciones::default()).unwrap().hallar("abc").is_empty());
    // Not overlapping.
    assert_eq!(hallar("aa", o(false, false, false), "aaaa"), ["aa", "aa"]);
}

#[test]
fn expresiones() {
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
    assert_eq!(hallar("[a-z]+", o(true, false, true), "ABC abc"), ["abc"]);
    // Whole words with a pattern.
    assert_eq!(hallar("ca.a", o(false, true, true), "casa casas cama"), ["casa", "cama"]);
    // Empty matches are not results.
    assert_eq!(re("x*", "abc"), Vec::<&str>::new());
    assert_eq!(re("\\u00e1", "á"), ["á"]);
}

#[test]
fn errores() {
    let f = |s: &str| Patron::nuevo(s, o(false, false, true)).err();
    assert_eq!(f("(ab"), Some(Fallo::Parentesis));
    assert_eq!(f("ab)"), Some(Fallo::Parentesis));
    assert_eq!(f("[ab"), Some(Fallo::Corchete));
    assert_eq!(f("[z-a]"), Some(Fallo::Corchete));
    assert_eq!(f("*a"), Some(Fallo::Repeticion));
    assert_eq!(f("a{3,1}"), Some(Fallo::Repeticion));
    assert_eq!(f("a**"), Some(Fallo::Repeticion));
    assert_eq!(f("\\q"), Some(Fallo::Escape));
    assert_eq!(f(&"(".repeat(100)), Some(Fallo::Demasiado));
    assert_eq!(f("(a{1000}){1000}"), Some(Fallo::Demasiado));
    // The same text without regular expressions is fine.
    assert!(Patron::nuevo("(ab", o(false, false, false)).is_ok());
}

#[test]
fn reemplazar_con_grupos() {
    let p = Patron::nuevo("(\\w+)@(\\w+)", o(false, false, true)).unwrap();
    assert_eq!(p.reemplazar("ana@casa y luis@obra", "$2 de $1"), ("casa de ana y obra de luis".into(), 2));
    let p = Patron::nuevo("\\d+", o(false, false, true)).unwrap();
    assert_eq!(p.reemplazar("12 y 3", "[&]").0, "[12] y [3]");
    assert_eq!(p.reemplazar("12", "\\& \\$1 $x").0, "& $1 $x");
    let t = "a 12 b 345";
    let h = p.hallar(t);
    assert_eq!(p.sustituto(t, h[1], "<$0>"), "<345>");
    // Without regular expressions the replacement is literal.
    let p = Patron::nuevo("a", Opciones::default()).unwrap();
    assert_eq!(p.reemplazar("banana", "$1&").0, "b$1&n$1&n$1&");
}

#[test]
fn patrones_malos_no_cuelgan() {
    // Exponential for a naive backtracker; here it is bounded.
    let t = "a".repeat(5000);
    let p = Patron::nuevo("(a*)*b", o(false, false, true)).unwrap();
    let ini = std::time::Instant::now();
    assert!(p.hallar(&t).is_empty());
    assert!(ini.elapsed().as_secs() < 5);
    let p = Patron::nuevo("(a|aa)+$", o(false, false, true)).unwrap();
    assert_eq!(p.hallar(&t).len(), 1);
    // A text too large for the visited set still works, with a step budget.
    let t = "ab".repeat(400_000);
    let p = Patron::nuevo("b(a|b)", o(false, false, true)).unwrap();
    assert!(!p.hallar_hasta(&t, 10).is_empty());
}

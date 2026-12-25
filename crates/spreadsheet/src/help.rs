//! Argument names and help of the functions in every language but Spanish, which is in the
//! catalogue itself. They come from `help/<lang>.txt`, packed by `build.rs`; a language is
//! inflated the first time one of its texts is asked for, so reading or computing a workbook
//! never does. What a table lacks comes from the regional base (pt for pt-BR), then English.
use ooxml::regional::Language;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/help_tables.rs"));

/// Texts of one table by place in the catalogue: arguments and help.
struct Texts(Vec<(&'static str, &'static str)>);

fn unpack(code: &str) -> Option<Texts> {
    use std::io::Read;
    let (_, z) = PACKED.iter().find(|p| p.0 == code)?;
    let mut s = String::with_capacity(z.len() * 4);
    flate2::read::DeflateDecoder::new(*z).take(1 << 20).read_to_string(&mut s).ok()?;
    // Kept for the life of the program, once per language.
    let lines: Vec<&'static str> = Box::leak(s.into_boxed_str()).split('\n').collect();
    let (arguments, help) = lines.split_at(lines.len() / 2);
    Some(Texts(arguments.iter().copied().zip(help.iter().copied()).collect()))
}

fn table(k: usize) -> &'static Texts {
    const CODES: [&str; 11] = ["en", "fr", "de", "it", "pt", "pt-BR", "ca", "gl", "eu", "nl", "pl"];
    static T: [OnceLock<Texts>; 11] = [const { OnceLock::new() }; 11];
    T[k].get_or_init(|| unpack(CODES[k]).unwrap_or(Texts(vec![])))
}

/// Arguments and help of the function in place `id`, in a language that is not Spanish.
pub(crate) fn texts(id: usize, l: Language) -> (&'static str, &'static str) {
    let layers: &[usize] = match l {
        Language::En | Language::Es => &[0],
        Language::Fr => &[1, 0],
        Language::De => &[2, 0],
        Language::It => &[3, 0],
        Language::Pt => &[4, 0],
        Language::PtBr => &[5, 4, 0],
        Language::Ca => &[6, 0],
        Language::Gl => &[7, 0],
        Language::Eu => &[8, 0],
        Language::Nl => &[9, 0],
        Language::Pl => &[10, 0],
    };
    // The help is never empty in a line that exists; the arguments are, in PI().
    layers.iter().filter_map(|k| table(*k).0.get(id).copied()).find(|t| !t.1.is_empty()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use crate::catalog::every;
    use ooxml::regional::{Language, Regional};
    use std::collections::{HashMap, HashSet};

    const TABLES: [(&str, Language, Regional, &str); 11] = [
        ("en", Language::En, Regional::EnUs, include_str!("help/en.txt")),
        ("fr", Language::Fr, Regional::FrFr, include_str!("help/fr.txt")),
        ("de", Language::De, Regional::DeDe, include_str!("help/de.txt")),
        ("it", Language::It, Regional::ItIt, include_str!("help/it.txt")),
        ("pt", Language::Pt, Regional::PtPt, include_str!("help/pt.txt")),
        ("pt-BR", Language::PtBr, Regional::PtBr, include_str!("help/pt-BR.txt")),
        ("ca", Language::Ca, Regional::CaEs, include_str!("help/ca.txt")),
        ("gl", Language::Gl, Regional::GlEs, include_str!("help/gl.txt")),
        ("eu", Language::Eu, Regional::EuEs, include_str!("help/eu.txt")),
        ("nl", Language::Nl, Regional::NlNl, include_str!("help/nl.txt")),
        ("pl", Language::Pl, Regional::PlPl, include_str!("help/pl.txt")),
    ];
    fn lines(s: &'static str) -> Vec<Vec<&'static str>> {
        s.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('|').collect()).collect()
    }
    /// Optional or not, where it repeats and the number it ends in.
    fn shape(syntax: &str) -> Vec<(bool, bool, String)> {
        let of = |a: &str| {
            let raw = a.trim_matches(['[', ']']);
            (a.starts_with('[') && a.ends_with(']'), a == "…", raw[raw.trim_end_matches(|c: char| c.is_ascii_digit()).len()..].to_string())
        };
        if syntax.is_empty() { vec![] } else { syntax.split(';').map(of).collect() }
    }

    /// No function without help nor with other arguments, in any language.
    #[test]
    fn every_function_in_every_language() {
        let order: Vec<&str> = every().iter().map(|f| f.english).collect();
        for (code, _, _, source) in TABLES {
            let v = lines(source);
            assert!(v.iter().all(|l| l.len() == 3), "{code}");
            let names: Vec<&str> = v.iter().map(|l| l[0]).collect();
            if code == "pt-BR" {
                // Only what differs, in the same order.
                let mut all = order.iter();
                assert!(names.iter().all(|n| all.any(|o| o == n)), "{code}: unknown, repeated or out of order");
                let base: HashMap<&str, Vec<&str>> = lines(TABLES[4].3).into_iter().map(|l| (l[0], l)).collect();
                let same: Vec<_> = v.iter().filter(|l| base[l[0]] == **l).collect();
                assert!(same.is_empty(), "already in pt: {same:?}");
            } else {
                assert_eq!(names, order, "{code}");
            }
        }
        for f in every() {
            for (code, l, ..) in TABLES {
                let (syntax, help) = (f.syntax_in(l), f.help_in(l));
                assert_eq!(shape(syntax), shape(f.syntax), "{code} {}: {syntax}", f.english);
                assert!(help.ends_with(['.', '…']) && help.len() > 3, "{code} {}: {help}", f.english);
                assert!(!syntax.contains([' ', '|', '{']) && !help.contains(['|', '{']), "{code} {}", f.english);
                let named: Vec<&str> = syntax.split(';').filter(|a| *a != "…").collect();
                assert_eq!(named.iter().collect::<HashSet<_>>().len(), named.len(), "{code} {}: two arguments with the same name", f.english);
            }
        }
        // A few are spelt alike («Factorial.»); more would be a table not translated.
        for (code, l, ..) in &TABLES[1..] {
            let same: Vec<_> = every().iter().filter(|f| f.help_in(*l) == f.help_in(Language::En)).map(|f| f.english).collect();
            assert!(same.len() < 5, "{code}, still in English: {same:?}");
        }
    }
    /// A table with a line pasted from another one, or left in English, gives itself away: the short
    /// words of each language, and the argument names of English.
    #[test]
    fn nothing_left_in_another_language() {
        const WORDS: [(&str, &str); 11] = [
            ("es", "el los las una del con según más si celda número"),
            ("en", "the of and is with if from to cell number"),
            ("fr", "le les des une est avec dans du et nombre"),
            ("de", "der die das und mit von einer ist wenn zahl"),
            ("it", "il gli della con una è se numero"),
            ("pt", "o os um uma do da com não se número"),
            ("ca", "els les amb una del i si nombre"),
            ("gl", "o os un unha dun dunha do da co cunha non se número"),
            ("eu", "eta edo du ditu bat baten bada da zenbakia"),
            ("nl", "de het een van met en is als getal"),
            ("pl", "i z w na jest lub jeśli liczba"),
        ];
        // Written as in another language, each with its own meaning.
        const SHARED: [(&str, &str); 4] = [("gl", "de na das en con une z"), ("eu", "z"), ("nl", "of die na z"), ("pl", "do o to co")];
        for (code, shared) in SHARED {
            let l = TABLES.iter().find(|t| t.0 == code).unwrap().1;
            let own = WORDS.iter().find(|w| w.0 == code).unwrap().1;
            let mine: HashSet<&str> = own.split(' ').chain(shared.split(' ')).collect();
            for f in every() {
                let help = f.help_in(l).to_lowercase();
                for w in help.split(|c: char| !c.is_alphanumeric()).filter(|w| !mine.contains(w)) {
                    let other = WORDS.iter().find(|o| o.1.split(' ').any(|x| x == w)).map(|o| o.0);
                    assert_eq!(other, None, "{code} {}: {w} in {help}", f.english);
                }
                let english: HashSet<&str> = f.syntax_in(Language::En).split(';').filter(|a| a.contains('_')).collect();
                assert!(f.syntax_in(l).split(';').all(|a| !english.contains(a)), "{code} {}: {}", f.english, f.syntax_in(l));
            }
        }
    }
    /// A help that mentions a function, a logical value or an error does so as that language writes it.
    #[test]
    fn names_inside_the_help() {
        let english: HashMap<&str, _> = every().iter().filter(|f| f.english.len() > 3).map(|f| (f.english, f)).collect();
        for (code, l, r, _) in TABLES {
            let cv = r.conventions();
            for f in every() {
                for w in f.help_in(l).split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '#' | '/' | '·'))) {
                    let w = w.trim_end_matches('.');
                    if w.starts_with('#') {
                        assert_eq!(w, cv.errors[6], "{code} {}", f.english);
                    } else if let Some(g) = english.get(w) {
                        assert_eq!(w, g.name_in(l), "{code} {}: names {w} in English", f.english);
                    }
                }
                if matches!(f.english, "TRUE" | "FALSE") {
                    let word = if f.english == "TRUE" { cv.true_word } else { cv.fake };
                    assert!(f.help_in(l).contains(word), "{code} {}", f.english);
                }
            }
        }
    }
    #[test]
    fn regional_overlay_and_fallback() {
        let f = |n| crate::catalog::by_en_name(n).unwrap();
        assert_eq!((f("NA").help_in(Language::Pt), f("NA").help_in(Language::PtBr)), ("O erro #N/D.", "O erro #N/DISP."));
        assert_eq!(f("SUM").help_in(Language::PtBr), f("SUM").help_in(Language::Pt));
        assert_eq!((f("PI").syntax_in(Language::De), f("PI").help_in(Language::De)), ("", "Die Zahl Pi."));
        assert_eq!((f("SUM").help_in(Language::Es), f("SUM").syntax_in(Language::Es)), (f("SUM").help, f("SUM").syntax));
        assert_eq!(super::texts(usize::MAX, Language::Fr), ("", ""));
    }
}

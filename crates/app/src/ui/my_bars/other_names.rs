//! What other programs call our orders: «Freeze Panes», «Merge and Center»… so that whoever comes
//! from them finds here what they look for (`shared::palette`). They are in
//! `i18n/other_names/<lang>.txt`, packed by build.rs, and are only unpacked to look for an order.
use super::*;
use crate::lang::{self, Lang};
use crate::ui::shared::palette::folded;

const PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/other_names.z"));
/// The languages in `PACKED`, in order.
const LANGS: &[&str] = include!(concat!(env!("OUT_DIR"), "/guide_langs.rs"));
const SECTIONS: [(Kind, &str); 4] = [(Kind::Writer, "writer"), (Kind::Calc, "calc"), (Kind::Impress, "impress"), (Kind::Draw, "draw")];

/// The key of an order and its other names, of what a language says for a program: those of its section and those of `=all`.
fn rows<'a>(text: &'a str, k: Kind) -> impl Iterator<Item = (&'a str, &'a str)> {
    let name = SECTIONS.iter().find(|s| s.0 == k).map_or("", |s| s.1);
    let mut here = false;
    text.lines().filter_map(move |l| match l.strip_prefix('=') {
        Some(s) => {
            here = s == "all" || s == name;
            None
        }
        None => l.split_once('\t').filter(|_| here),
    })
}
/// What has other names: an order of the lists, or one that is not in them, by the name it has in the
/// menus, which is written after a `~`.
#[derive(Clone, PartialEq, Debug)]
pub(in crate::ui) enum Whose {
    Order(Action),
    Named(String),
}
/// The orders of a program that have other names, and these, in lower case and without accents:
/// in the language of the interface and in English. One with a `!` before goes over the own name of
/// any other order.
pub(in crate::ui) fn others(k: Kind) -> Vec<(Whose, Vec<String>)> {
    if catalog(k).is_empty() {
        return vec![];
    }
    let all = lang::inflate(PACKED).unwrap_or_default();
    let mut v: Vec<(Whose, Vec<String>)> = vec![];
    let mine = lang::lang();
    for l in [mine, Lang::En].into_iter().take(if mine == Lang::En { 1 } else { 2 }) {
        let Some(text) = LANGS.iter().position(|c| *c == l.code()).and_then(|i| all.split('\0').nth(i)) else { continue };
        for (key, names) in rows(text, k) {
            let whose = match key.strip_prefix('~') {
                Some(name) => Whose::Named(folded(lang::tr(name).trim_end_matches('…'))),
                None => match by_key(k, key) {
                    Some(i) => Whose::Order(catalog(k)[i].order),
                    None => continue,
                },
            };
            let names = names.split(';').map(|s| folded(s.trim()));
            match v.iter_mut().find(|x| x.0 == whose) {
                Some(x) => x.1.extend(names),
                None => v.push((whose, names.collect())),
            }
        }
    }
    v
}

/// How an order is written in the lists.
#[cfg(test)]
pub(in crate::ui) fn key_of(k: Kind, a: Action) -> Option<String> {
    by_order(k, a).map(|i| catalog(k)[i].key.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;

    /// Every row is of an order that there is in that program, or in two at least if it is for all.
    #[test]
    fn each_row_is_of_an_order() {
        let mut wrong = vec![];
        let en = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/i18n/en.tsv")).unwrap();
        let known: Vec<&str> = en.lines().filter_map(|l| l.split('\t').next()).collect();
        for l in Lang::ALL {
            let l = l.code();
            let text = std::fs::read_to_string(format!("{}/i18n/other_names/{l}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
            let (mut section, mut seen) = ("", vec![]);
            for (n, r) in text.lines().enumerate().filter(|(_, r)| !r.is_empty() && !r.starts_with('#')) {
                let mut say = |what: &str| wrong.push(format!("{l}.txt line {}: {what}: {r}", n + 1));
                if let Some(s) = r.strip_prefix('=') {
                    section = s;
                    if s != "all" && !SECTIONS.iter().any(|x| x.1 == s) {
                        say("no such program");
                    }
                    continue;
                }
                let Some((key, names)) = r.split_once('\t') else {
                    say("without a tab");
                    continue;
                };
                let by_name = key.strip_prefix('~');
                if by_name.is_some_and(|n| !known.contains(&n)) {
                    say("no such text in the menus");
                }
                let in_them = if by_name.is_some() { 4 } else { SECTIONS.iter().filter(|s| (section == "all" || s.1 == section) && by_key(s.0, key).is_some()).count() };
                if in_them == 0 || section == "all" && in_them < 2 {
                    say("no such order there");
                }
                if seen.contains(&(section, key)) {
                    say("twice");
                }
                seen.push((section, key));
                let mut names: Vec<String> = names.split(';').map(|s| folded(s.trim())).collect();
                if names.iter().any(|s| s.is_empty() || s.contains('\t')) {
                    say("an empty name, or a tab too many");
                }
                let n = names.len();
                names.sort();
                names.dedup();
                if names.len() != n {
                    say("the same name twice");
                }
            }
            for (_, s) in SECTIONS {
                assert!(text.lines().any(|x| x.strip_prefix('=') == Some(s)), "{l}.txt has no ={s}");
            }
        }
        assert!(wrong.is_empty(), "{} rows of i18n/other_names are wrong (the names of the orders are in tests/order_names.txt):\n{}", wrong.len(), wrong.join("\n"));
    }
    #[test]
    fn those_of_the_language_and_the_english_ones() {
        let of = |s: &str| others(Kind::Calc).into_iter().find(|x| x.1.iter().any(|n| n == s)).map(|x| x.0);
        lang::set_global(Lang::De);
        assert_eq!(of("fenster fixieren"), Some(Whose::Order(Action::Freeze)));
        assert_eq!(of("freeze panes"), Some(Whose::Order(Action::Freeze)));
        assert_eq!(of("inmovilizar paneles"), None);
        lang::set_global(Lang::Es);
        assert_eq!(of("inmovilizar paneles"), Some(Whose::Order(Action::Freeze)));
        assert!(others(Kind::Empty).is_empty());
    }
}

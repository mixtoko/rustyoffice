//! What a font can do when it is asked: ligatures, old-style or tabular figures, real small
//! capitals, stylistic sets.
//!
//! They are said as LibreOffice does, after the name of the font: `Name:onum&liga=0&ss01`. Word
//! has elements of its own for some of them, in five groups that go each on its own way.
use std::fmt::Write;

/// Longest list that is kept.
pub const MAX: usize = 400;
/// What goes before a list that takes the place of all that there was under it.
pub const WHOLE: char = '!';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Ligatures,
    /// Lining or old-style figures.
    Figures,
    /// Proportional or tabular figures.
    Widths,
    Sets,
    Contextual,
    /// What Word has no element for.
    Other,
}
use Group::*;
/// Those of Word, in the order of its elements.
pub const OF_WORD: [(Group, &str); 5] = [(Ligatures, "ligatures"), (Figures, "numForm"), (Widths, "numSpacing"), (Sets, "stylisticSets"), (Contextual, "cntxtAlts")];

pub const GROUPS: [Group; 6] = [Ligatures, Figures, Widths, Sets, Contextual, Other];

/// The name of the font and its features, if it has some.
pub fn split(name: &str) -> (&str, Option<&str>) {
    match name.split_once(':') {
        Some((n, f)) if !n.trim().is_empty() && !f.is_empty() && f.len() <= MAX => (n.trim_end(), Some(f)),
        _ => (name, None),
    }
}
/// The name with its features, as LibreOffice has it.
pub fn join(name: &str, features: &str) -> String {
    let f = features.trim_start_matches(WHOLE);
    if f.is_empty() || name.is_empty() { name.into() } else { format!("{name}:{f}") }
}

/// `onum`, `-liga`, `ss01=2`: the letters and the value. `None` for what is no feature.
fn one(s: &str) -> Option<([u8; 4], u16)> {
    let (s, sign) = match s.strip_prefix(['-', '+']) {
        Some(r) => (r, s.starts_with('+')),
        None => (s, true),
    };
    let (tag, v) = s.split_once('=').map_or((s, None), |(t, v)| (t, Some(v)));
    // LibreOffice can say from which letter to which: here it is for all of them.
    let tag: [u8; 4] = tag.split('[').next()?.as_bytes().try_into().ok()?;
    let v = match v {
        None => sign as u16,
        Some("on") => 1,
        Some("off") => 0,
        Some(v) => v.parse().ok()?,
    };
    tag.iter().all(|b| b.is_ascii_alphanumeric()).then_some((tag, v))
}
/// Each feature of a list and its value.
pub fn tags(f: &str) -> impl Iterator<Item = ([u8; 4], u16)> + '_ {
    f.trim_start_matches(WHOLE).split('&').filter_map(one)
}
/// The value of one of them, if the list says it.
pub fn value(f: &str, tag: &str) -> Option<u16> {
    tags(f).filter(|t| t.0 == tag.as_bytes()).last().map(|t| t.1)
}
fn group_of(token: &str) -> Group {
    let Some((t, _)) = one(token) else { return Other };
    match &t {
        b"liga" | b"clig" | b"dlig" | b"hlig" => Ligatures,
        b"lnum" | b"onum" => Figures,
        b"pnum" | b"tnum" => Widths,
        b"calt" => Contextual,
        [b's', b's', a, b] if a.is_ascii_digit() && b.is_ascii_digit() => Sets,
        _ => Other,
    }
}
/// What a list says of a group.
pub fn of(f: &str, g: Group) -> String {
    f.trim_start_matches(WHOLE).split('&').filter(|t| !t.is_empty() && group_of(t) == g).collect::<Vec<_>>().join("&")
}
/// The list with `now` in the place of what it said of that group.
pub fn with(f: &str, g: Group, now: &str) -> String {
    let whole = f.starts_with(WHOLE);
    let mut o = String::from(if whole { "!" } else { "" });
    for t in f.trim_start_matches(WHOLE).split('&').filter(|t| !t.is_empty() && group_of(t) != g).chain(now.split('&').filter(|t| !t.is_empty())) {
        if o.len() + t.len() < MAX {
            let _ = write!(o, "{}{t}", if o.len() > whole as usize { "&" } else { "" });
        }
    }
    o
}
/// `above` over `below`: each group that it speaks of is only as it says.
pub fn over(below: &str, above: &str) -> String {
    if above.starts_with(WHOLE) || below.is_empty() {
        return above.into();
    }
    let mut o = below.to_string();
    for g in OF_WORD.iter().map(|g| g.0).chain([Other]) {
        let new = of(above, g);
        if !new.is_empty() {
            o = with(&o, g, &new);
        }
    }
    o
}
/// Without what only says that something is as always.
pub fn plain(f: &str) -> String {
    let usual = |t: &str| matches!(one(t), Some((t, v)) if if matches!(&t, b"liga" | b"clig" | b"calt" | b"kern") { v == 1 } else { v == 0 });
    f.trim_start_matches(WHOLE).split('&').filter(|t| !t.is_empty() && !usual(t)).collect::<Vec<_>>().join("&")
}

/// Whether a feature is one to choose: the others are what each script needs to be read.
pub fn choosable(tag: &str) -> bool {
    let b = tag.as_bytes();
    let numbered = b.len() == 4 && (b.starts_with(b"ss") || b.starts_with(b"cv")) && b[2..].iter().all(u8::is_ascii_digit);
    numbered || ["liga", "clig", "dlig", "hlig", "calt", "lnum", "onum", "pnum", "tnum", "smcp", "c2sc", "pcap", "c2pc", "unic", "case", "cpsp", "frac", "afrc", "zero", "ordn", "sups", "subs", "sinf", "salt", "swsh", "cswh", "titl", "hist"].contains(&tag)
}
/// What says that a group is as always, when it said `was`.
pub fn usual(g: Group, was: &str) -> String {
    match g {
        Ligatures => "liga=1&clig=1".into(),
        Figures => "onum=0".into(),
        Widths => "tnum=0".into(),
        Sets => "ss01=0".into(),
        Contextual => "calt=1".into(),
        Other => tags(was).filter_map(|t| Some(format!("{}=0", std::str::from_utf8(&t.0).ok()?))).collect::<Vec<_>>().join("&"),
    }
}

/// What an element of Word says of its group; `None` if it is none of them. What it has as
/// always is said too, as it may be otherwise under it.
///
/// `standardContextual` is what fonts do when nobody says anything, and what Word writes in all its new documents.
pub fn from_word<'a>(name: &str, val: Option<&str>, sets: impl Iterator<Item = &'a str>) -> Option<(Group, String)> {
    let v = val.unwrap_or("");
    let on = |b: bool| if b { "1" } else { "0" };
    Some(match name {
        "ligatures" => {
            let v = v.to_ascii_lowercase();
            let has = |k: &str| v == "all" || v.contains(k);
            // `historical` comes with its `Discretional`, and each with what it goes with.
            let mut o = format!("liga={}&clig={}", on(has("standard")), on(has("contextual")));
            for (k, t) in [("discretional", "&dlig"), ("historical", "&hlig")] {
                if has(k) {
                    o.push_str(t);
                }
            }
            (Ligatures, o)
        }
        "numForm" => (Figures, match v { "lining" => "lnum", "oldStyle" => "onum", _ => "onum=0" }.into()),
        "numSpacing" => (Widths, match v { "proportional" => "pnum", "tabular" => "tnum", _ => "tnum=0" }.into()),
        "cntxtAlts" => (Contextual, format!("calt={}", on(!matches!(v, "0" | "false" | "off")))),
        "stylisticSets" => {
            let v: Vec<String> = sets.filter_map(|s| s.parse::<u8>().ok()).filter(|n| (1..=20).contains(n)).take(20).map(|n| format!("ss{n:02}")).collect();
            (Sets, if v.is_empty() { "ss01=0".into() } else { v.join("&") })
        }
        _ => return None,
    })
}
/// What Word says for a group of a list that says something of it: the value, or the sets.
pub fn to_word(f: &str, g: Group) -> Option<Result<&'static str, Vec<u8>>> {
    let said = of(f, g);
    if said.is_empty() {
        return None;
    }
    let is = |t: &str, usual: bool| value(&said, t).map_or(usual, |v| v > 0);
    Some(Ok(match g {
        Ligatures => match (is("liga", true), is("clig", true), is("hlig", false), is("dlig", false)) {
            (false, false, false, false) => "none",
            (true, false, false, false) => "standard",
            (false, true, false, false) => "contextual",
            (false, false, true, false) => "historical",
            (false, false, false, true) => "discretional",
            (true, true, false, false) => "standardContextual",
            (true, false, true, false) => "standardHistorical",
            (false, true, true, false) => "contextualHistorical",
            (true, false, false, true) => "standardDiscretional",
            (false, true, false, true) => "contextualDiscretional",
            (false, false, true, true) => "historicalDiscretional",
            (true, true, true, false) => "standardContextualHistorical",
            (true, true, false, true) => "standardContextualDiscretional",
            (true, false, true, true) => "standardHistoricalDiscretional",
            (false, true, true, true) => "contextualHistoricalDiscretional",
            (true, true, true, true) => "all",
        },
        Figures => if is("onum", false) { "oldStyle" } else if is("lnum", false) { "lining" } else { "default" },
        Widths => if is("tnum", false) { "tabular" } else if is("pnum", false) { "proportional" } else { "default" },
        Contextual => if is("calt", true) { "1" } else { "0" },
        Sets => {
            let mut v: Vec<u8> = tags(&said).filter(|t| t.1 > 0).filter_map(|t| std::str::from_utf8(&t.0[2..]).ok()?.parse().ok()).filter(|n| (1..=20).contains(n)).collect();
            v.dedup();
            return Some(Err(v));
        }
        Other => return None,
    }))
}

/// The elements that say a list in the letters of a DOCX, after all the others.
pub fn write(o: &mut String, f: &str) {
    const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
    for (g, n) in OF_WORD {
        let _ = match to_word(f, g) {
            Some(Ok(v)) => write!(o, "<w14:{n} xmlns:w14=\"{W14}\" w14:val=\"{v}\"/>"),
            Some(Err(v)) => write!(o, "<w14:{n} xmlns:w14=\"{W14}\">{}</w14:{n}>", v.iter().map(|s| format!("<w14:styleSet w14:id=\"{s}\"/>")).collect::<String>()),
            None => Ok(()),
        };
    }
    let rest = if f.starts_with(WHOLE) { f.to_string() } else { of(f, Other) };
    if !rest.is_empty() {
        let _ = write!(o, "<ro:features xmlns:ro=\"{}\" w:val=\"{}\"/>", crate::chart::ODF_URI, crate::properties::xml_escape(&rest));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_with_and_without_features() {
        assert_eq!(split("Carlito:onum&liga=0"), ("Carlito", Some("onum&liga=0")));
        for n in ["Carlito", "", ":x", "Carlito:"] {
            assert_eq!(split(n), (n, None));
        }
        assert_eq!((join("A", "!onum"), join("A", "!"), join("A", "")), ("A:onum".into(), "A".to_string(), "A".to_string()));
        let v: Vec<_> = tags("onum&-liga&ss01=2&+dlig&lang=ca&x&smcp[3:5]&frac=on&zero=x&ñañ").collect();
        assert_eq!(v, [(*b"onum", 1), (*b"liga", 0), (*b"ss01", 2), (*b"dlig", 1), (*b"smcp", 1), (*b"frac", 1)]);
    }
    #[test]
    fn each_group_goes_on_its_own() {
        assert_eq!(over("onum&smcp&ss01", "lnum&ss02&ss03"), "smcp&lnum&ss02&ss03");
        assert_eq!(over("onum", "!tnum"), "!tnum");
        assert_eq!(over("onum", ""), "onum");
        assert_eq!(with("onum&smcp", Figures, ""), "smcp");
        assert_eq!(plain("!liga=1&clig=1&onum=0&smcp&calt=1&liga=0"), "smcp&liga=0");
    }
    #[test]
    fn what_word_says_comes_back() {
        for v in ["none", "standard", "contextual", "historical", "discretional", "standardContextual", "standardHistorical", "contextualHistorical", "standardDiscretional", "contextualDiscretional", "historicalDiscretional", "standardContextualHistorical", "standardContextualDiscretional", "standardHistoricalDiscretional", "contextualHistoricalDiscretional", "all"] {
            let (g, s) = from_word("ligatures", Some(v), [].into_iter()).unwrap();
            assert_eq!(to_word(&s, g), Some(Ok(v)), "{s}");
        }
        for (n, v) in [("numForm", "lining"), ("numForm", "oldStyle"), ("numForm", "default"), ("numSpacing", "tabular"), ("numSpacing", "proportional"), ("numSpacing", "default"), ("cntxtAlts", "0"), ("cntxtAlts", "1")] {
            let (g, s) = from_word(n, Some(v), [].into_iter()).unwrap();
            assert_eq!(to_word(&s, g), Some(Ok(v)), "{s}");
        }
        let (g, s) = from_word("stylisticSets", None, ["1", "15", "99", "x"].into_iter()).unwrap();
        assert_eq!((s.as_str(), to_word(&s, g)), ("ss01&ss15", Some(Err(vec![1, 15]))));
        assert_eq!(plain(&from_word("ligatures", Some("standardContextual"), [].into_iter()).unwrap().1), "");
        assert!(from_word("b", None, [].into_iter()).is_none());
    }
}

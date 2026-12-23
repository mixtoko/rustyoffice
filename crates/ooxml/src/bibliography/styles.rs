//! Citations and references in ISO 690 (first element and date), MLA (9th edition), Chicago
//! (18th edition, author-date) and Harvard (that of Anglia Ruskin, the one Word has). What they
//! write was compared with the styles of the Citation Style Language project; see the tests.
use super::{Source, Style, initials};

/// The words of a language. Those for the edition, the pages and the rest are the ones the
/// Citation Style Language project uses.
struct Terms {
    and: &'static str,
    edition: &'static str,
    issue: &'static str,
    volume: &'static str,
    page: &'static str,
    pages: &'static str,
    inside: &'static str,
    no_date: &'static str,
    /// In full, for ISO 690.
    undated: &'static str,
    online: &'static str,
    at: &'static str,
    anonymous: &'static str,
    quotes: (&'static str, &'static str),
    /// Between the day and the month, and before the year.
    of: &'static str,
    code: &'static str,
}
const EN: Terms = Terms { and: "and", edition: "ed.", issue: "no.", volume: "vol.", page: "p.", pages: "pp.", inside: "In", no_date: "n.d.", undated: "no date", online: "online", at: "Available at", anonymous: "Anon.", quotes: ("“", "”"), of: " ", code: "en" };
const LATIN: (&str, &str) = ("«", "»");
const TERMS: [Terms; 11] = [
    EN,
    Terms { and: "y", issue: "n.º", inside: "En", no_date: "s. f.", undated: "sin fecha", online: "en línea", at: "Disponible en", anonymous: "Anón.", quotes: LATIN, of: " de ", code: "es", ..EN },
    Terms { and: "i", issue: "núm.", inside: "Dins", no_date: "s.d.", undated: "sense data", online: "en línia", at: "Disponible a", anonymous: "Anòn.", quotes: LATIN, of: " de ", code: "ca", ..EN },
    Terms { and: "e", issue: "núm.", page: "páx.", pages: "páxs.", inside: "En", no_date: "s. d.", undated: "sen data", online: "en liña", at: "Dispoñible en", anonymous: "Anón.", quotes: LATIN, of: " de ", code: "gl", ..EN },
    Terms { and: "eta", edition: "arg.", issue: "zenb.", volume: "libk.", page: "or.", pages: "or.", inside: "In", no_date: "d. g.", undated: "datarik gabe", online: "sarean", at: "Eskuragarri", anonymous: "Ezez.", quotes: LATIN, code: "eu", ..EN },
    Terms { and: "et", edition: "éd.", issue: "nᵒ", pages: "p.", inside: "In", no_date: "s. d.", undated: "sans date", online: "en ligne", at: "Disponible sur", quotes: ("«\u{a0}", "\u{a0}»"), code: "fr", ..EN },
    Terms { and: "und", edition: "Aufl.", issue: "Nr.", volume: "Bd.", page: "S.", pages: "S.", no_date: "o. J.", undated: "ohne Datum", at: "Verfügbar unter", anonymous: "o. A.", quotes: ("„", "“"), code: "de", ..EN },
    Terms { and: "e", issue: "fasc.", no_date: "s.d.", undated: "sine data", at: "Disponibile su", quotes: LATIN, code: "it", ..EN },
    Terms { and: "e", issue: "n.º", inside: "Em", no_date: "s.d.", undated: "sem data", online: "em linha", at: "Disponível em", anonymous: "Anón.", quotes: LATIN, of: " de ", code: "pt", ..EN },
    Terms { and: "en", edition: "dr.", issue: "nr.", no_date: "z.d.", undated: "zonder datum", at: "Beschikbaar op", code: "nl", ..EN },
    Terms { and: "i", edition: "wyd.", issue: "nr", volume: "t.", page: "s.", pages: "s.", inside: "W", no_date: "b.d.", undated: "brak daty", at: "Dostępne na", quotes: ("„", "”"), code: "pl", ..EN },
];
fn terms(lang: &str) -> &'static Terms {
    let l = lang.get(..2).unwrap_or("").to_ascii_lowercase();
    TERMS.iter().find(|t| t.code == l).unwrap_or(&TERMS[0])
}

/// «2nd ed.» from what was written as the edition.
fn edition(e: &str, t: &Terms, word: &str) -> String {
    let Ok(n) = e.parse::<u32>() else {
        let said = e.split(|c: char| !c.is_alphabetic()).any(|w| w.to_lowercase().starts_with(&word.trim_end_matches('.').to_lowercase()));
        return if e.is_empty() || said { e.into() } else { format!("{e} {word}") };
    };
    let ordinal = match t.code {
        "en" => match (n % 10, n % 100) {
            (_, 11..=13) => "th",
            (1, _) => "st",
            (2, _) => "nd",
            (3, _) => "rd",
            _ => "th",
        },
        "es" | "pt" => ".ª",
        "it" | "gl" => "ª",
        "ca" => "a",
        "fr" if n == 1 => "re",
        "fr" | "nl" => "e",
        _ => ".",
    };
    format!("{n}{ordinal} {word}")
}
/// The day and the month, and the year if it is asked for.
fn date(s: &Source, t: &Terms, style: Style, year: bool) -> String {
    let month = match s.month.parse::<usize>() {
        Ok(n @ 1..=12) => crate::regional::Regional::from_code(t.code).map_or(s.month.clone(), |r| r.conventions().month_name(n - 1, true).to_string()),
        Ok(_) => String::new(),
        _ => s.month.clone(),
    };
    let month = match month.as_str() {
        "May" | "June" | "July" => month,
        "September" if style == Style::Mla && t.code == "en" => "Sept.".into(),
        m if style == Style::Mla && t.code == "en" && m.is_ascii() && m.len() > 4 => format!("{}.", &m[..3]),
        _ => month,
    };
    let v = [if month.is_empty() { "" } else { &s.day }, &month, if year { &s.year } else { "" }];
    let v: Vec<&str> = v.into_iter().filter(|x| !x.is_empty()).collect();
    if style == Style::Chicago && t.code == "en" && !year { v.into_iter().rev().collect::<Vec<_>>().join(" ") } else { v.join(t.of) }
}

/// Pieces of text, some in italics.
#[derive(Default)]
pub(super) struct Pieces(Vec<(String, bool)>);
impl Pieces {
    pub(super) fn put(&mut self, t: &str, italic: bool) {
        match self.0.last_mut() {
            _ if t.is_empty() => {}
            Some(x) if x.1 == italic => x.0 += t,
            _ => self.0.push((t.into(), italic)),
        }
    }
    fn ends_with(&self, c: &[char]) -> bool {
        self.0.last().is_some_and(|x| x.0.trim_end_matches(['”', '»', '“', '\u{a0}']).ends_with(c))
    }
    /// Nothing yet, or the end of what goes before.
    fn at_start(&self) -> bool {
        self.0.last().is_none_or(|x| x.0.ends_with(' '))
    }
    /// A full stop, unless there is one, and the space after it.
    fn stop(&mut self) {
        if !self.at_start() {
            self.put(if self.ends_with(&['.', '?', '!']) { " " } else { ". " }, false);
        }
    }
    fn comma(&mut self) {
        if !self.at_start() {
            self.put(", ", false);
        }
    }
    fn quoted(&mut self, title: &str, t: &Terms) {
        let own = title.ends_with(['.', '?', '!']);
        // In English the full stop goes inside.
        let (inside, after) = if t.code == "en" { (if own { "" } else { "." }, " ") } else { ("", ". ") };
        self.put(&format!("{}{title}{inside}{}{after}", t.quotes.0, t.quotes.1), false);
    }
    pub(super) fn done(mut self) -> Vec<(String, bool)> {
        if let Some(x) = self.0.last_mut() {
            x.0.truncate(x.0.trim_end().len());
        }
        self.0.retain(|x| !x.0.is_empty());
        self.0
    }
}

/// Up to how many authors a citation names, before leaving only the first.
fn most_named(style: Style) -> usize {
    if matches!(style, Style::Mla | Style::Chicago) { 2 } else { 3 }
}
/// Who a citation names: the authors, or the title.
pub(super) fn who(s: &Source, style: Style, lang: &str) -> String {
    let t = terms(lang);
    if !s.corporate.is_empty() {
        return s.corporate.clone();
    }
    let v: Vec<&str> = s.authors.iter().map(|a| a.0.as_str()).collect();
    match v.split_last() {
        None if style == Style::Harvard => t.anonymous.into(),
        None => s.title.split_whitespace().take(4).collect::<Vec<_>>().join(" "),
        Some((l, [])) => l.to_string(),
        Some(_) if v.len() > most_named(style) => format!("{} et al.", v[0]),
        // «Pérez y Ruiz» in the Spanish version of ISO 690; the others put a comma.
        Some((l, rest)) if style == Style::Iso && !matches!(t.code, "es" | "ca" | "gl" | "eu") => format!("{}, {l}", rest.join(", ")),
        Some((l, rest)) => format!("{} {} {l}", rest.join(", "), t.and),
    }
}
/// One of the sources of a citation, without the brackets.
pub(super) fn cited(s: &Source, letter: &str, pages: &str, several: bool, style: Style, lang: &str) -> String {
    let t = terms(lang);
    let who = who(s, style, lang);
    let label = if pages.contains(['-', '–', ',']) { t.pages } else { t.page };
    if style == Style::Mla {
        let at = if pages.is_empty() { String::new() } else { format!(" {pages}") };
        if !several || (s.authors.is_empty() && s.corporate.is_empty()) {
            return who + &at;
        }
        let title = s.title.split_whitespace().take(4).collect::<Vec<_>>().join(" ");
        let title = if contained(s) { format!("{}{title}{}", t.quotes.0, t.quotes.1) } else { title };
        return format!("{who}, {title}{at}");
    }
    let (sep, unknown) = match style {
        Style::Iso => (" ", format!("[{}]", t.undated)),
        Style::Chicago if s.year.is_empty() => (", ", t.no_date.into()),
        Style::Chicago => (" ", String::new()),
        _ => (", ", t.no_date.into()),
    };
    let year = if s.year.is_empty() { &unknown } else { &s.year };
    let at = match style {
        _ if pages.is_empty() => String::new(),
        Style::Chicago => format!(", {pages}"),
        Style::Harvard => format!(", {label}{pages}"),
        _ => format!(", {label} {pages}"),
    };
    format!("{who}{sep}{year}{letter}{at}")
}

fn is_article(s: &Source) -> bool {
    matches!(s.kind.as_str(), "JournalArticle" | "ArticleInAPeriodical")
}
/// Whether it is a part of something else, whose name is the one in italics.
fn contained(s: &Source) -> bool {
    is_article(s) || (matches!(s.kind.as_str(), "BookSection" | "ConferenceProceedings" | "InternetSite") && !s.container.is_empty())
}
/// Initials without spaces among them, but a particle keeps its own: «J.R.», «M. de».
fn together(s: &str) -> String {
    s.split(' ').enumerate().map(|(i, p)| if i > 0 && p.starts_with(char::is_lowercase) { format!(" {p}") } else { p.into() }).collect()
}
/// The names as they are listed.
fn names(s: &Source, style: Style, t: &Terms) -> String {
    let caps = |x: &str| if style == Style::Iso { x.to_uppercase() } else { x.to_string() };
    if !s.corporate.is_empty() {
        return caps(&s.corporate);
    }
    let direct_after_first = matches!(style, Style::Mla | Style::Chicago);
    let mut v: Vec<String> = s
        .authors
        .iter()
        .enumerate()
        .map(|(i, (l, f))| match f.as_str() {
            "" => caps(l),
            f if direct_after_first && i > 0 => format!("{f} {l}"),
            f => format!("{}, {}", caps(l), if style == Style::Harvard { together(&initials(f)) } else { f.to_string() }),
        })
        .collect();
    let (most, first) = match style {
        Style::Mla => (2, 1),
        Style::Chicago => (6, 3),
        _ => (usize::MAX, 0),
    };
    if v.len() > most {
        v.truncate(first);
        return format!("{}, et al.", v.join(", "));
    }
    match v.split_last() {
        None => String::new(),
        Some((l, [])) => l.clone(),
        Some((l, rest)) => format!("{}{} {} {l}", rest.join(", "), if direct_after_first { "," } else { "" }, t.and),
    }
}
/// A source as it is listed. `letter` tells apart those of the same author and year; `again` is
/// for the ones that follow another of the same author.
pub(super) fn entry(s: &Source, letter: &str, again: bool, style: Style, lang: &str) -> Vec<(String, bool)> {
    let t = terms(lang);
    let mut o = Pieces::default();
    let (article, contained) = (is_article(s), contained(s));
    let (web, meeting) = (s.kind == "InternetSite", s.kind == "ConferenceProceedings");
    let news = s.kind == "ArticleInAPeriodical";
    let colon = if t.code == "fr" { "\u{a0}: " } else { ": " };
    // Of what stands alone, its institution or collection is told if there is no publisher.
    let publisher = if s.publisher.is_empty() && !contained { &s.container } else { &s.publisher };
    let from = |colon: &str| [&s.city, publisher].iter().filter(|x| !x.is_empty()).map(|x| x.as_str()).collect::<Vec<_>>().join(colon);
    let label = if s.pages.contains(['-', '–', ',']) { t.pages } else { t.page };
    let year = |unknown: &str| format!("{}{letter}", if s.year.is_empty() { unknown } else { &s.year });
    let who = names(s, style, t);
    match style {
        Style::Iso => {
            let year = year(&format!("[{}]", t.undated));
            if who.is_empty() {
                o.put(&s.title, !contained);
                o.put(&format!(", {year}"), false);
            } else {
                o.put(&format!("{who}, {year}. "), false);
                o.put(&s.title, !contained);
            }
            o.stop();
            if contained {
                if !article && !web {
                    o.put(&format!("{}{colon}", t.inside), false);
                }
                o.put(&s.container, true);
                o.stop();
            }
            if !s.edition.is_empty() {
                o.put(&edition(&s.edition, t, t.edition), false);
                o.stop();
            }
            if !s.url.is_empty() {
                o.put(&capital(t.online), false);
                o.stop();
            }
            if article || web {
                let when = date(s, t, style, true);
                if !when.is_empty() {
                    o.put(&when, false);
                    o.stop();
                }
            }
            if !article && !web {
                o.put(&from(colon), false);
                if !from(colon).is_empty() {
                    o.stop();
                }
            }
            let mut v = vec![];
            for (w, x) in [(t.volume, &s.volume), (t.issue, &s.issue), (if t.code == "en" { "p." } else { label }, &s.pages)] {
                if !x.is_empty() {
                    v.push(format!("{w} {x}"));
                }
            }
            if !v.is_empty() {
                let v = v.join(", ");
                o.put(&if article && !s.volume.is_empty() { capital(&v) } else { v }, false);
                o.stop();
            }
            if !s.url.is_empty() {
                let at = match t.code {
                    "en" => "Available from",
                    "fr" => "Disponible à l’adresse",
                    _ => t.at,
                };
                o.put(&format!("{at}{colon}{}", s.url), false);
            }
        }
        Style::Harvard => {
            o.put(if who.is_empty() { t.anonymous } else { &who }, false);
            o.put(if who.is_empty() { " " } else { ", " }, false);
            o.put(&year(t.no_date), false);
            o.stop();
            o.put(&s.title, !contained || web);
            let word = if t.code == "en" { "edn." } else { t.edition };
            let url = if s.url.is_empty() { String::new() } else { format!("{}: <{}>.", t.at, s.url) };
            let online = if s.url.is_empty() { String::new() } else { format!("[{}] ", t.online) };
            o.stop();
            if article {
                o.put(&s.container, true);
                if !news {
                    let volume = if s.issue.is_empty() { s.volume.clone() } else { format!("{}({})", s.volume, s.issue) };
                    if !(volume.is_empty() && online.is_empty()) {
                        o.comma();
                        o.put(format!("{online}{volume}").trim_end(), false);
                    }
                } else {
                    let when = date(s, &Terms { of: " ", ..*t }, style, false);
                    if !when.is_empty() {
                        o.comma();
                        o.put(&when, false);
                    }
                }
                if !s.pages.is_empty() {
                    o.comma();
                    o.put(&format!("{label}{}", s.pages), false);
                }
                o.stop();
            } else if web {
                o.put(&online, false);
                if !s.container.is_empty() {
                    o.put(&s.container, false);
                    o.stop();
                }
            } else {
                if contained {
                    o.put(&format!("{}: ", t.inside), false);
                    o.put(&s.container, true);
                }
                if !s.edition.is_empty() {
                    o.put(if contained { ", " } else { "" }, false);
                    o.put(&edition(&s.edition, t, word), false);
                }
                if contained || !s.edition.is_empty() {
                    o.stop();
                }
                if !online.is_empty() {
                    o.put(&online, false);
                }
                if !from(": ").is_empty() {
                    o.put(&from(": "), false);
                    o.stop();
                }
                if !s.pages.is_empty() {
                    o.put(&format!("{label}{}", s.pages), false);
                    o.stop();
                }
            }
            o.put(&url, false);
        }
        Style::Mla => {
            if !who.is_empty() {
                o.put(if again { "———" } else { &who }, false);
                o.stop();
            }
            if contained {
                o.quoted(&s.title, t);
                o.put(&s.container, true);
                if meeting && !s.city.is_empty() {
                    o.put(&format!(" [{}]", s.city), false);
                }
            } else {
                o.put(&s.title, true);
            }
            let mut v = vec![];
            if !article && !s.edition.is_empty() {
                v.push(edition(&s.edition, t, t.edition));
            }
            if !article && !web && !(meeting && contained) {
                v.push(publisher.clone());
            }
            for (w, x) in [(t.volume, &s.volume), (t.issue, &s.issue)] {
                if article && !x.is_empty() {
                    v.push(format!("{w} {x}"));
                }
            }
            v.push(if news || web { date(s, t, style, true) } else { s.year.clone() });
            if !s.pages.is_empty() {
                v.push(format!("{label} {}", s.pages));
            }
            v.push(s.url.clone());
            v.retain(|x| !x.is_empty());
            if !v.is_empty() {
                if contained && !s.container.is_empty() { o.comma() } else { o.stop() }
                o.put(&v.join(", "), false);
            }
            o.stop();
        }
        _ => {
            if who.is_empty() {
                if contained { o.quoted(&s.title, t) } else { o.put(&s.title, true) }
                o.stop();
                o.put(&year(t.no_date), false);
                o.stop();
            } else {
                o.put(&who, false);
                o.stop();
                o.put(&year(t.no_date), false);
                o.stop();
                if contained { o.quoted(&s.title, t) } else { o.put(&s.title, true) }
            }
            if article {
                o.put(&s.container, true);
                if news {
                    let when = date(s, t, style, false);
                    if !when.is_empty() {
                        o.comma();
                        o.put(&when, false);
                    }
                } else {
                    if !s.volume.is_empty() {
                        o.put(if o.at_start() { "" } else { " " }, false);
                        o.put(&s.volume, false);
                    }
                    if !s.issue.is_empty() {
                        o.put(&if s.volume.is_empty() { format!("{}{} {}", if o.at_start() { "" } else { ", " }, t.issue, s.issue) } else { format!(" ({})", s.issue) }, false);
                    }
                    if !s.pages.is_empty() {
                        o.put(&format!("{}{}", if o.at_start() { "" } else if s.volume.is_empty() && s.issue.is_empty() { ", " } else { ": " }, s.pages), false);
                    }
                }
                o.stop();
            } else if web && contained {
                o.put(&s.container, false);
                let when = date(s, t, style, false);
                if !when.is_empty() {
                    o.comma();
                    o.put(&when, false);
                }
                o.stop();
            } else if meeting && contained {
                o.put(&s.container, true);
                if !s.city.is_empty() {
                    o.put(&format!(" ({})", s.city), false);
                }
                if !s.pages.is_empty() {
                    o.put(&format!(", {}", s.pages), false);
                }
                o.stop();
            } else {
                if contained {
                    o.put(&format!("{} ", t.inside), false);
                    o.put(&s.container, true);
                }
                if !s.edition.is_empty() {
                    if contained { o.comma() } else if !who.is_empty() { o.stop() }
                    o.put(&edition(&s.edition, t, t.edition), false);
                }
                o.stop();
                if !publisher.is_empty() {
                    o.put(publisher, false);
                    o.stop();
                }
            }
            if !s.url.is_empty() {
                o.stop();
                o.put(&format!("{}.", s.url), false);
            }
        }
    }
    o.done()
}
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |x| x.to_uppercase().chain(c).collect())
}

#[cfg(test)]
#[path = "styles_tests.rs"]
mod tests;

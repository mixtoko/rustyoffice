//! Bibliographic sources: Word's `b:Sources` part, LibreOffice's `text:bibliography-mark`, and
//! the text of citations and references in the APA, IEEE, ISO 690, MLA, Chicago and Harvard styles.
mod styles;

use crate::tree::escape;
use crate::xml::Node;
use std::collections::HashMap;

pub const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/bibliography";
/// Most sources read from a document.
pub const MAX_SOURCES: usize = 5000;

/// A book, article, page… that is cited. Empty is unknown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    /// Short name the citations use.
    pub tag: String,
    /// Word's name for its kind: `Book`, `JournalArticle`, `InternetSite`…
    pub kind: String,
    /// Surname and given names.
    pub authors: Vec<(String, String)>,
    /// An organisation as the author.
    pub corporate: String,
    pub title: String,
    /// The journal, book, site or conference it is in.
    pub container: String,
    pub year: String,
    pub month: String,
    pub day: String,
    pub city: String,
    pub publisher: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
    pub edition: String,
    pub url: String,
    /// What LibreOffice has besides, with its names (`isbn`, `custom1`…): see `MORE`.
    pub more: Vec<(&'static str, String)>,
}
/// What a source of LibreOffice says and is not in one of the fields, and Word's element for it. Those
/// without one go in the comments, which come first, as `[custom1] text`.
const MORE: [(&str, &str); 19] = [
    ("isbn", "StandardNumber"),
    ("chapter", "ChapterNumber"),
    ("note", "Comments"),
    ("annote", ""),
    ("editor", ""),
    ("booktitle", ""),
    ("howpublished", ""),
    ("institution", ""),
    ("organizations", ""),
    ("report-type", ""),
    ("school", ""),
    ("series", ""),
    ("custom1", ""),
    ("custom2", ""),
    ("custom3", ""),
    ("custom4", ""),
    ("custom5", ""),
    ("local-url", ""),
    ("bibliography-type", ""),
];
/// The comments of a source as those of LibreOffice.
fn from_comments(c: &str) -> Vec<(&'static str, String)> {
    let mut marks: Vec<(usize, usize, &'static str)> = MORE.iter().filter(|m| m.1.is_empty()).filter_map(|m| {
        let mark = format!("[{}] ", m.0);
        c.find(&mark).map(|i| (i, i + mark.len(), m.0))
    }).collect();
    marks.sort_unstable();
    let mut v = vec![("note", c[..marks.first().map_or(c.len(), |m| m.0)].trim().to_string())];
    for (k, m) in marks.iter().enumerate() {
        v.push((m.2, c[m.1..marks.get(k + 1).map_or(c.len(), |n| n.0)].trim().to_string()));
    }
    v.retain(|x| !x.1.is_empty());
    v
}

/// The kinds offered: Word's name, LibreOffice's and Word's element for the container.
pub const KINDS: [(&str, &str, &str); 8] = [
    ("Book", "book", "BookTitle"),
    ("BookSection", "incollection", "BookTitle"),
    ("JournalArticle", "article", "JournalName"),
    ("InternetSite", "www", "InternetSiteTitle"),
    ("ConferenceProceedings", "inproceedings", "ConferenceName"),
    ("Report", "techreport", "Institution"),
    ("ArticleInAPeriodical", "journal", "PeriodicalTitle"),
    ("Misc", "misc", "PublicationTitle"),
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Apa,
    Ieee,
    /// First element and date.
    Iso,
    Mla,
    /// Author-date.
    Chicago,
    /// That of Anglia Ruskin, the one Word has.
    Harvard,
}
/// The styles, as they are offered.
pub const STYLES: [(Style, &str); 6] = [(Style::Apa, "APA"), (Style::Ieee, "IEEE"), (Style::Iso, "ISO 690"), (Style::Mla, "MLA"), (Style::Chicago, "Chicago"), (Style::Harvard, "Harvard")];
impl Style {
    /// By the name Word gives it, or its style sheet; `None` for one that is not written here.
    pub fn read(name: &str) -> Option<Style> {
        let name = name.to_ascii_uppercase();
        let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let starts = |x: &str| words.iter().any(|w| w.starts_with(x));
        let has = |x: &str| name.contains(x);
        Some(match words.first().copied() {
            _ if name.trim().is_empty() || starts("APA") => Style::Apa,
            _ if starts("IEEE") => Style::Ieee,
            _ if starts("MLA") => Style::Mla,
            _ if starts("CHICAGO") && !has("NOTE") && !has("FOOT") => Style::Chicago,
            // There are as many as universities: this one is that of Word.
            Some("HARVARD") if words.len() == 1 || has("ANGLIA") => Style::Harvard,
            Some(w) if w.starts_with("HARVARDANGLIA") => Style::Harvard,
            // Not the one with numbers.
            Some("ISO") if has("FIRST ELEMENT") => Style::Iso,
            Some("ISO690") if words.len() <= 2 && words.get(1).is_none_or(|w| *w == "XSL") => Style::Iso,
            _ => return None,
        })
    }
    /// The same, by the style sheet if there is no name.
    pub fn of(name: Option<&str>, sheet: Option<&str>) -> Option<Style> {
        Style::read(name.filter(|n| !n.trim().is_empty()).or(sheet).unwrap_or(""))
    }
    /// Name, version and style sheet as Word writes them.
    pub fn word(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Style::Apa => ("APA", "6", "\\APASixthEditionOfficeOnline.xsl"),
            Style::Ieee => ("IEEE", "2006", "\\IEEE2006OfficeOnline.xsl"),
            Style::Iso => ("ISO 690 - First Element and Date", "1987", "\\ISO690.XSL"),
            Style::Mla => ("MLA", "7", "\\MLASeventhEditionOfficeOnline.xsl"),
            Style::Chicago => ("Chicago", "16", "\\CHICAGO.XSL"),
            Style::Harvard => ("Harvard - Anglia", "2008", "\\HarvardAnglia2008OfficeOnline.xsl"),
        }
    }
}

/// Name and style sheet of a style that is not written here, such as GOST: what is cited with it
/// has to stay as it is.
pub fn foreign_style(name: Option<&str>, sheet: Option<&str>) -> Option<(String, String)> {
    let (name, sheet) = (name.unwrap_or("").trim(), sheet.unwrap_or("").trim());
    Style::of(Some(name), Some(sheet)).is_none().then(|| (name.to_string(), sheet.to_string()))
}

fn container_element(kind: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == kind).map_or("PublicationTitle", |k| k.2)
}
fn short(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(1000).collect()
}
fn deep_text(n: &Node, o: &mut String) {
    o.push_str(&n.text);
    n.children.iter().for_each(|x| deep_text(x, o));
}

/// The sources of a `b:Sources` element.
pub fn read(root: &Node) -> Vec<Source> {
    root.all_items("Source")
        .take(MAX_SOURCES)
        .map(|s| {
            let t = |k: &str| {
                s.child(k).map_or(String::new(), |x| {
                    let mut o = String::new();
                    deep_text(x, &mut o);
                    short(&o)
                })
            };
            let kind = t("SourceType");
            let author = s.child("Author").and_then(|a| a.child("Author"));
            let mut authors = vec![];
            for p in author.and_then(|a| a.child("NameList")).into_iter().flat_map(|l| l.all_items("Person")).take(100) {
                let g = |k: &str| p.child(k).map_or(String::new(), |x| short(&x.text));
                let names = [g("First"), g("Middle")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ");
                authors.push((g("Last"), names));
            }
            let corporate = author.and_then(|a| a.child("Corporate")).map_or(String::new(), |x| short(&x.text));
            let own = container_element(&kind);
            let container = [own, "BookTitle", "JournalName", "InternetSiteTitle", "ConferenceName", "PeriodicalTitle", "PublicationTitle"].iter().map(|k| t(k)).find(|x| !x.is_empty()).unwrap_or_default();
            Source {
                tag: t("Tag"),
                kind,
                authors,
                corporate,
                title: t("Title"),
                container,
                year: t("Year"),
                month: t("Month"),
                day: t("Day"),
                city: t("City"),
                publisher: t("Publisher"),
                volume: t("Volume"),
                issue: t("Issue"),
                pages: t("Pages"),
                edition: t("Edition"),
                url: t("URL"),
                more: [("isbn", t("StandardNumber")), ("chapter", t("ChapterNumber"))].into_iter().filter(|x| !x.1.is_empty()).chain(from_comments(&t("Comments"))).collect(),
            }
        })
        .filter(|s| !s.tag.is_empty())
        .collect()
}
/// The elements `to_xml` writes besides the containers.
pub const OWN_ELEMENTS: [&str; 14] = ["Tag", "SourceType", "Author", "Title", "Year", "Month", "Day", "City", "Publisher", "Volume", "Issue", "Pages", "Edition", "URL"];

/// The `Source` element, with this prefix (`b:`).
pub fn to_xml(s: &Source, pre: &str) -> String {
    let mut o = format!("<{pre}Source>");
    let mut set = |k: &str, v: &str| {
        if !v.is_empty() {
            o += &format!("<{pre}{k}>{}</{pre}{k}>", escape(v));
        }
    };
    set("Tag", &s.tag);
    set("SourceType", if s.kind.is_empty() { "Misc" } else { &s.kind });
    let mut who = String::new();
    if !s.corporate.is_empty() {
        who = format!("<{pre}Corporate>{}</{pre}Corporate>", escape(&s.corporate));
    } else if !s.authors.is_empty() {
        who = format!("<{pre}NameList>");
        for (last, first) in &s.authors {
            who += &format!("<{pre}Person><{pre}Last>{}</{pre}Last>", escape(last));
            if !first.is_empty() {
                who += &format!("<{pre}First>{}</{pre}First>", escape(first));
            }
            who += &format!("</{pre}Person>");
        }
        who += &format!("</{pre}NameList>");
    }
    let v = [("Title", &s.title), (container_element(&s.kind), &s.container), ("Year", &s.year), ("Month", &s.month), ("Day", &s.day), ("City", &s.city), ("Publisher", &s.publisher), ("Volume", &s.volume), ("Issue", &s.issue), ("Pages", &s.pages), ("Edition", &s.edition), ("URL", &s.url)];
    for (k, x) in v {
        set(k, x);
    }
    for (_, k) in MORE.iter().filter(|m| !m.1.is_empty() && m.1 != "Comments") {
        s.more.iter().filter(|x| MORE.contains(&(x.0, k))).for_each(|x| set(k, &x.1));
    }
    let note = s.more.iter().filter(|x| x.0 == "note").map(|x| x.1.clone());
    let rest = s.more.iter().filter(|x| MORE.contains(&(x.0, ""))).map(|x| format!("[{}] {}", x.0, x.1));
    set("Comments", &note.chain(rest).collect::<Vec<_>>().join(" "));
    if !who.is_empty() {
        o += &format!("<{pre}Author><{pre}Author>{who}</{pre}Author></{pre}Author>");
    }
    o + &format!("</{pre}Source>")
}
/// A whole `b:Sources` part.
pub fn sources_xml(v: &[Source], style: Style) -> String {
    let (name, version, sheet) = style.word();
    with_style(v, name, &format!(" Version=\"{version}\""), sheet)
}
/// The same with a style that is not written here.
pub fn foreign_sources_xml(v: &[Source], style: &(String, String)) -> String {
    with_style(v, &style.0, "", &style.1)
}
fn with_style(v: &[Source], name: &str, version: &str, sheet: &str) -> String {
    let (name, sheet) = (escape(name), escape(sheet));
    let list: String = v.iter().map(|s| to_xml(s, "b:")).collect();
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<b:Sources SelectedStyle=\"{sheet}\" StyleName=\"{name}\"{version} xmlns:b=\"{NS}\" xmlns=\"{NS}\">{list}</b:Sources>")
}
/// The properties part that tells Word what the sources part holds.
pub fn properties_xml() -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<ds:datastoreItem ds:itemID=\"{{6B1C1C5E-3F0B-4F0E-9D55-0B5B1E0C7A11}}\" xmlns:ds=\"http://schemas.openxmlformats.org/officeDocument/2006/customXml\"><ds:schemaRefs><ds:schemaRef ds:uri=\"{NS}\"/></ds:schemaRefs></ds:datastoreItem>")
}
pub const PROPERTIES_TYPE: &str = "application/vnd.openxmlformats-officedocument.customXmlProperties+xml";

/// Authors as one writes them: `Surname, Name; Surname, Name`. Without commas or semicolons it
/// is an organisation (or a single name).
pub fn authors_text(s: &Source) -> String {
    if !s.corporate.is_empty() {
        return s.corporate.clone();
    }
    s.authors.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{l}, {f}") }).collect::<Vec<_>>().join("; ")
}
pub fn set_authors(s: &mut Source, t: &str) {
    s.authors.clear();
    s.corporate.clear();
    if !t.contains([',', ';']) {
        s.corporate = short(t);
        return;
    }
    for p in t.split(';').map(short).filter(|p| !p.is_empty()).take(100) {
        let (l, f) = p.split_once(',').unwrap_or((&p, ""));
        s.authors.push((l.trim().into(), f.trim().into()));
    }
}

// ---------- LibreOffice ----------

/// Attributes of `text:bibliography-mark`, without the prefix.
pub fn to_odf(s: &Source) -> Vec<(&'static str, String)> {
    let kind = KINDS.iter().find(|k| k.0 == s.kind).map_or("misc", |k| k.1);
    let container = match kind {
        "article" | "journal" => "journal",
        "techreport" => "institution",
        _ => "booktitle",
    };
    // Unless it was said to be something else.
    let container = s.more.iter().find(|x| x.1 == s.container && matches!(x.0, "booktitle" | "institution" | "school" | "organizations")).map_or(container, |x| x.0);
    let mut v = vec![("identifier", s.tag.clone()), ("bibliography-type", kind.to_string())];
    let month = if s.day.is_empty() { s.month.clone() } else { format!("{} {}", s.day, s.month) };
    v.extend(
        [("author", authors_text(s)), ("title", s.title.clone()), (container, s.container.clone()), ("year", s.year.clone()), ("month", month), ("address", s.city.clone()), ("publisher", s.publisher.clone()), ("volume", s.volume.clone()), ("number", s.issue.clone()), ("pages", s.pages.clone()), ("edition", s.edition.clone()), ("url", s.url.clone())]
            .into_iter()
            .filter(|x| !x.1.is_empty()),
    );
    for (k, x) in &s.more {
        match v.iter_mut().find(|y| y.0 == *k) {
            // The kind it had, if it is still the one that Word has for it.
            Some(y) if *k == "bibliography-type" && kind_of(x) == s.kind => y.1.clone_from(x),
            Some(_) => {}
            None => v.push((k, x.clone())),
        }
    }
    v
}
/// Word's name for a kind of LibreOffice.
fn kind_of(kind: &str) -> &'static str {
    KINDS.iter().find(|k| k.1 == kind).map_or(match kind { "inbook" => "BookSection", "conference" | "proceedings" => "ConferenceProceedings", "booklet" | "manual" => "Book", _ => "Misc" }, |k| k.0)
}
pub fn from_odf(get: &dyn Fn(&str) -> Option<String>) -> Option<Source> {
    let g = |k: &str| get(k).map_or(String::new(), |x| short(&x));
    let kind = g("bibliography-type");
    let first = |v: &[&str]| v.iter().map(|k| g(k)).find(|x| !x.is_empty()).unwrap_or_default();
    let month = g("month");
    let (day, month) = match month.split_once(' ') {
        Some((d, m)) if d.parse::<u8>().is_ok() => (d.to_string(), m.to_string()),
        _ => (String::new(), month),
    };
    let mut s = Source {
        tag: g("identifier"),
        kind: kind_of(&kind).into(),
        title: g("title"),
        container: first(&["journal", "booktitle", "institution", "school", "organizations"]),
        year: g("year"),
        month,
        day,
        city: g("address"),
        publisher: g("publisher"),
        volume: g("volume"),
        issue: g("number"),
        pages: g("pages"),
        edition: g("edition"),
        url: g("url"),
        ..Default::default()
    };
    let who = g("author");
    if !who.is_empty() {
        set_authors(&mut s, &who);
    }
    let said = to_odf(&s);
    s.more = MORE.iter().map(|m| (m.0, g(m.0))).filter(|(k, x)| !x.is_empty() && !said.iter().any(|y| y.0 == *k && y.1 == *x)).collect();
    (!s.tag.is_empty()).then_some(s)
}

// ---------- Fields ----------

/// A `CITATION` instruction: the sources and, of each, the pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Citation {
    pub items: Vec<(String, String)>,
}
pub fn parse_citation(instr: &str) -> Option<Citation> {
    let mut w = crate::word_fields::words(instr).into_iter();
    if !w.next()?.eq_ignore_ascii_case("CITATION") {
        return None;
    }
    let mut c = Citation { items: vec![(w.next()?, String::new())] };
    while let Some(x) = w.next() {
        match x.as_str() {
            "\\m" => c.items.push((w.next()?, String::new())),
            "\\p" => {
                if let (Some(n), Some(i)) = (w.next(), c.items.last_mut()) {
                    i.1 = n;
                }
            }
            "\\l" | "\\f" | "\\s" | "\\v" => {
                w.next();
            }
            _ => {}
        }
    }
    Some(c)
}
pub fn citation_instruction(c: &Citation) -> String {
    let clean = |s: &str| s.replace(['"', '\\'], "");
    let mut o = String::from("CITATION");
    for (k, (tag, pages)) in c.items.iter().enumerate() {
        o += if k > 0 { " \\m " } else { " " };
        o += &clean(tag);
        if !pages.is_empty() {
            o += &format!(" \\p \"{}\"", clean(pages));
        }
    }
    o
}

// ---------- Styles ----------

/// «and», «no date», «in», «edition», «number» in the language of the document.
fn words(lang: &str) -> [&'static str; 5] {
    match lang.get(..2).unwrap_or("").to_ascii_lowercase().as_str() {
        "es" => ["y", "s.f.", "En", "ed.", "n.º"],
        "ca" => ["i", "s.d.", "Dins", "ed.", "núm."],
        "fr" => ["et", "s. d.", "Dans", "éd.", "nᵒ"],
        "de" => ["und", "o. J.", "In", "Aufl.", "Nr."],
        "it" => ["e", "s.d.", "In", "ed.", "n."],
        "pt" => ["e", "s.d.", "Em", "ed.", "n.º"],
        "gl" => ["e", "s.d.", "En", "ed.", "n.º"],
        "eu" => ["eta", "d.g.", "In", "arg.", "zk."],
        "nl" => ["en", "z.d.", "In", "dr.", "nr."],
        "pl" => ["i", "b.d.", "W", "wyd.", "nr"],
        _ => ["&", "n.d.", "In", "ed.", "no."],
    }
}
fn initials(first: &str) -> String {
    // The particle of a surname is written whole: «Cervantes, M. de», «Beethoven, L. van».
    const WHOLE: [&str; 20] = ["de", "del", "la", "las", "lo", "los", "da", "do", "dos", "das", "di", "du", "van", "von", "der", "den", "ter", "zu", "y", "e"];
    let one = |p: &str| {
        let v: Vec<String> = p.split('-').filter_map(|p| p.chars().next()).map(|c| format!("{}.", c.to_uppercase())).collect();
        v.join("-")
    };
    first.split([' ', '.']).filter(|p| !p.is_empty()).enumerate().map(|(i, p)| if i > 0 && WHOLE.contains(&p) { p.to_string() } else { one(p) }).collect::<Vec<_>>().join(" ")
}
fn or_unknown<'a>(s: &'a str, d: &'a str) -> &'a str {
    if s.is_empty() { d } else { s }
}
/// What the text of a citation needs to know of the rest of the document: the sources, their
/// place in the list and those that would be taken one for another.
pub struct Cited<'a> {
    sources: HashMap<&'a str, &'a Source>,
    numbers: HashMap<&'a str, usize>,
    /// Told apart with a letter after the year.
    letters: HashMap<&'a str, String>,
    /// Those an author has more than one of.
    several: HashMap<String, usize>,
    style: Style,
    lang: &'a str,
}
impl<'a> Cited<'a> {
    /// `order` has the short names of the sources, as they are listed.
    pub fn new(sources: &'a [Source], order: &'a [String], style: Style, lang: &'a str) -> Self {
        let mut c = Cited { sources: HashMap::new(), numbers: HashMap::new(), letters: HashMap::new(), several: HashMap::new(), style, lang };
        for s in sources {
            c.sources.entry(&s.tag).or_insert(s);
        }
        for (i, t) in order.iter().enumerate() {
            c.numbers.entry(t).or_insert(i + 1);
        }
        if matches!(style, Style::Ieee) {
            return c;
        }
        let mut alike: HashMap<(String, &str), Vec<&'a str>> = HashMap::new();
        for s in order.iter().filter_map(|t| c.sources.get(t.as_str())) {
            let who = c.who(s);
            *c.several.entry(who.clone()).or_default() += 1;
            alike.entry((who, &s.year)).or_default().push(&s.tag);
        }
        if style != Style::Mla {
            for v in alike.into_values().filter(|v| v.len() > 1) {
                for (i, t) in v.into_iter().enumerate() {
                    c.letters.insert(t, letters(i));
                }
            }
        }
        c
    }
    pub fn find(&self, tag: &str) -> Option<&'a Source> {
        self.sources.get(tag).copied()
    }
    fn number(&self, tag: &str) -> usize {
        self.numbers.get(tag).copied().unwrap_or(0)
    }
    fn letter(&self, tag: &str) -> &str {
        self.letters.get(tag).map_or("", |x| x)
    }
    fn who(&self, s: &Source) -> String {
        if !matches!(self.style, Style::Apa | Style::Ieee) {
            return styles::who(s, self.style, self.lang);
        }
        let and = words(self.lang)[0];
        match &s.authors[..] {
            _ if !s.corporate.is_empty() => s.corporate.clone(),
            [] => s.title.split_whitespace().take(4).collect::<Vec<_>>().join(" "),
            [a] => a.0.clone(),
            [a, b] => format!("{} {and} {}", a.0, b.0),
            [a, ..] => format!("{} et al.", a.0),
        }
    }
}
/// a, b… z, aa, ab…
fn letters(i: usize) -> String {
    let last = char::from(b'a' + (i % 26) as u8);
    if i < 26 { last.to_string() } else { letters(i / 26 - 1) + &last.to_string() }
}
/// The text of a citation.
pub fn cite(c: &Citation, all: &Cited) -> String {
    let (style, lang) = (all.style, all.lang);
    let no_date = words(lang)[1];
    let part = |tag: &str, pages: &str| -> String {
        let range = pages.contains(['-', '–', ',']);
        let at = if pages.is_empty() { String::new() } else { format!(", {} {pages}", if range { "pp." } else { "p." }) };
        let Some(s) = all.find(tag) else { return format!("{tag}{at}") };
        let who = all.who(s);
        match style {
            Style::Ieee => format!("[{}{at}]", all.number(tag)),
            Style::Apa => format!("{}, {}{}{at}", or_unknown(&who, tag), or_unknown(&s.year, no_date), all.letter(tag)),
            _ => styles::cited(s, all.letter(tag), pages, all.several.get(&who).is_some_and(|n| *n > 1), style, lang),
        }
    };
    let v: Vec<String> = c.items.iter().map(|(t, p)| part(t, p)).collect();
    if style == Style::Ieee { v.join(", ") } else { format!("({})", v.join("; ")) }
}
/// A source as listed in the bibliography: pieces of text, some in italics.
/// `before` is the one above it.
pub fn entry(s: &Source, all: &Cited, before: Option<&Source>) -> Vec<(String, bool)> {
    let (style, lang, number) = (all.style, all.lang, all.number(&s.tag));
    let [and, no_date, inside, ed, issue] = words(lang);
    let mut o = styles::Pieces::default();
    let mut put = |t: String, italic: bool| o.put(&t, italic);
    let article = matches!(s.kind.as_str(), "JournalArticle" | "ArticleInAPeriodical");
    let section = matches!(s.kind.as_str(), "BookSection" | "ConferenceProceedings") && !s.container.is_empty();
    let dot = |t: &str| if t.ends_with(['.', '?', '!']) { t.to_string() } else { format!("{t}.") };
    match style {
        Style::Apa => {
            let names: Vec<String> = if s.corporate.is_empty() { s.authors.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{l}, {}", initials(f)) }).collect() } else { vec![s.corporate.clone()] };
            let who = match names.split_last() {
                None => String::new(),
                Some((l, [])) => l.clone(),
                Some((l, rest)) => format!("{}{} {and} {l}", rest.join(", "), if and == "&" { "," } else { "" }),
            };
            let mut when = or_unknown(&s.year, no_date).to_string() + all.letter(&s.tag);
            if s.kind == "InternetSite" && !s.month.is_empty() {
                when += &format!(", {}", [&s.day, &s.month].iter().filter(|x| !x.is_empty()).map(|x| x.as_str()).collect::<Vec<_>>().join(" "));
            }
            if who.is_empty() {
                put(dot(&s.title), !article && !section);
                put(format!(" ({when})."), false);
            } else {
                put(format!("{} ({when}). ", dot(&who)), false);
                if article || section {
                    put(dot(&s.title), false);
                } else if s.edition.is_empty() {
                    put(dot(&s.title), true);
                } else {
                    put(s.title.clone(), true);
                    put(format!(" ({} {ed})", s.edition), false);
                    put(".".into(), false);
                }
            }
            if article {
                put(" ".into(), false);
                put(s.container.clone(), true);
                if !s.volume.is_empty() {
                    put(", ".into(), false);
                    put(s.volume.clone(), true);
                }
                if !s.issue.is_empty() {
                    put(format!("({})", s.issue), false);
                }
                if !s.pages.is_empty() {
                    put(format!(", {}", s.pages), false);
                }
                put(".".into(), false);
            } else if section {
                put(format!(" {inside} "), false);
                put(s.container.clone(), true);
                put(if s.pages.is_empty() { ".".into() } else { format!(" (pp. {}).", s.pages) }, false);
            } else if !s.container.is_empty() {
                put(format!(" {}", dot(&s.container)), false);
            }
            let from = [&s.city, &s.publisher].iter().filter(|x| !x.is_empty()).map(|x| x.as_str()).collect::<Vec<_>>().join(": ");
            if !from.is_empty() && !article {
                put(format!(" {}", dot(&from)), false);
            }
            if !s.url.is_empty() {
                put(format!(" {}", s.url), false);
            }
        }
        Style::Ieee => {
            let names: Vec<String> = if s.corporate.is_empty() { s.authors.iter().map(|(l, f)| if f.is_empty() { l.clone() } else { format!("{} {l}", initials(f)) }).collect() } else { vec![s.corporate.clone()] };
            let and = if and == "&" { "and" } else { and };
            put(format!("[{number}]\t"), false);
            if let Some((l, rest)) = names.split_last() {
                put(if rest.is_empty() { format!("{l}, ") } else { format!("{} {and} {l}, ", rest.join(", ")) }, false);
            }
            let mut end: Vec<String> = vec![];
            if article || section || s.kind == "InternetSite" {
                put(format!("“{}”", s.title), false);
                if !s.container.is_empty() {
                    put(if section { format!(", {} ", inside.to_lowercase()) } else { ", ".into() }, false);
                    put(s.container.clone(), true);
                }
            } else {
                put(s.title.clone(), true);
                if !s.container.is_empty() {
                    end.push(s.container.clone());
                }
            }
            if !s.edition.is_empty() {
                end.push(format!("{} {ed}", s.edition));
            }
            if !s.volume.is_empty() {
                end.push(format!("vol. {}", s.volume));
            }
            if !s.issue.is_empty() {
                end.push(format!("{issue} {}", s.issue));
            }
            if !s.pages.is_empty() {
                end.push(format!("pp. {}", s.pages));
            }
            let from = [&s.city, &s.publisher].iter().filter(|x| !x.is_empty()).map(|x| x.as_str()).collect::<Vec<_>>().join(": ");
            end.extend([from, or_unknown(&s.year, no_date).to_string()].into_iter().filter(|x| !x.is_empty()));
            put(format!(", {}.", end.join(", ")), false);
            if !s.url.is_empty() {
                put(format!(" {}", s.url), false);
            }
        }
        _ => {
            let again = before.is_some_and(|b| (!s.authors.is_empty() || !s.corporate.is_empty()) && b.authors == s.authors && b.corporate == s.corporate);
            return styles::entry(s, all.letter(&s.tag), again, style, lang);
        }
    }
    o.done()
}
/// What the list is sorted by, in the styles without numbers.
pub fn sort_key(s: &Source, style: Style) -> String {
    let who = if s.corporate.is_empty() { s.authors.iter().map(|a| format!("{} {}", a.0, a.1)).collect::<Vec<_>>().join(" ") } else { s.corporate.clone() };
    format!("{} {} {}", or_unknown(&who, &s.title), if style == Style::Mla { "" } else { &s.year }, s.title).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn book() -> Source {
        Source { tag: "Per20".into(), kind: "Book".into(), authors: vec![("Pérez".into(), "Ana María".into()), ("Ruiz".into(), "Luis".into())], title: "Los <mapas>".into(), year: "2020".into(), city: "Madrid".into(), publisher: "Alba".into(), ..Default::default() }
    }
    fn text(v: Vec<(String, bool)>) -> String {
        v.into_iter().map(|x| if x.1 { format!("*{}*", x.0) } else { x.0 }).collect()
    }
    #[test]
    fn word_and_libreoffice_round_trip() {
        let mut s = book();
        s.kind = "JournalArticle".into();
        s.container = "Revista".into();
        (s.volume, s.issue, s.pages, s.url) = ("3".into(), "2".into(), "10-20".into(), "https://a.es/?a=1&b=2".into());
        let n = Node::read(sources_xml(std::slice::from_ref(&s), Style::Ieee).as_bytes()).unwrap();
        assert_eq!(read(&n), [s.clone()]);
        assert_eq!(Style::read(n.attr("StyleName").unwrap()), Some(Style::Ieee));
        let v = to_odf(&s);
        assert_eq!(from_odf(&|k| v.iter().find(|x| x.0 == k).map(|x| x.1.clone())), Some(s));
        Node::read(properties_xml().as_bytes()).unwrap();
    }
    #[test]
    fn instructions() {
        let c = parse_citation(" CITATION Per20 \\p \"12-14\" \\l 3082 \\m Gar19 ").unwrap();
        assert_eq!(c.items, [("Per20".to_string(), "12-14".to_string()), ("Gar19".into(), String::new())]);
        assert_eq!(parse_citation(&citation_instruction(&c)), Some(c));
        assert_eq!(parse_citation("CITA x"), None);
    }
    #[test]
    fn apa_and_ieee() {
        let (s, order) = ([book()], ["Per20".to_string()]);
        let c = |v: &[(&str, &str)]| Citation { items: v.iter().map(|x| (x.0.to_string(), x.1.to_string())).collect() };
        let all = |style, lang| Cited::new(&s, &order, style, lang);
        assert_eq!(cite(&c(&[("Per20", "")]), &all(Style::Apa, "es-ES")), "(Pérez y Ruiz, 2020)");
        assert_eq!(cite(&c(&[("Per20", "7"), ("No", "")]), &all(Style::Apa, "en")), "(Pérez & Ruiz, 2020, p. 7; No)");
        assert_eq!(cite(&c(&[("Per20", "7")]), &all(Style::Ieee, "en")), "[1, p. 7]");
        assert_eq!(text(entry(&s[0], &all(Style::Apa, "es"), None)), "Pérez, A. M. y Ruiz, L. (2020). *Los <mapas>.* Madrid: Alba.");
        assert_eq!(text(entry(&s[0], &all(Style::Ieee, "es"), None)), "[1]\tA. M. Pérez y L. Ruiz, *Los <mapas>*, Madrid: Alba, 2020.");
        // Two of the same author and year.
        let two = [book(), Source { tag: "b".into(), ..book() }];
        let order = ["Per20".to_string(), "b".into()];
        assert_eq!(cite(&c(&[("b", "")]), &Cited::new(&two, &order, Style::Apa, "es")), "(Pérez y Ruiz, 2020b)");
        assert_eq!([letters(0), letters(25), letters(26), letters(52)], ["a", "z", "aa", "ba"]);
    }
    #[test]
    fn initials_of_a_name() {
        for (t, r) in [("Miguel de", "M. de"), ("Ana María", "A. M."), ("J.R.R.", "J. R. R."), ("Jean-Paul", "J.-P."), ("ludwig van", "L. van"), ("", ""), ("de", "D.")] {
            assert_eq!(initials(t), r, "{t}");
        }
    }
    #[test]
    fn authors_as_typed() {
        let mut s = Source::default();
        set_authors(&mut s, "Pérez, Ana; Ruiz, Luis ;");
        assert_eq!(s.authors.len(), 2);
        assert_eq!(authors_text(&s), "Pérez, Ana; Ruiz, Luis");
        set_authors(&mut s, "Naciones Unidas");
        assert_eq!((s.authors.len(), s.corporate.as_str()), (0, "Naciones Unidas"));
    }
    #[test]
    fn styles_that_are_not_ours() {
        let foreign = |n: &str, s: &str| foreign_style(Some(n), Some(s)).is_some();
        assert!(!foreign("", "") && !foreign("APA", "") && !foreign("APASixthEdition", "") && !foreign("IEEE 2006", "") && !foreign("", "\\APA.XSL"));
        assert!(foreign("GOST", "\\APA.XSL") && foreign("Turabian", "") && foreign("Japanese", "") && foreign("", "\\ISO690Nmerical.XSL"));
        assert!(foreign("ISO 690 - Numerical Reference", "") && foreign("Harvard - Leeds", "") && foreign("Chicago footnotes", ""));
        for (s, _) in STYLES {
            let (name, _, sheet) = s.word();
            assert_eq!([Style::read(name), Style::read(sheet)], [Some(s); 2]);
        }
    }
}

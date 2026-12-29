//! Comments with answers of the cells: in an ODS, LibreOffice 26.8 keeps them inside the note of their cell, and who
//! says them at the end of the workbook. The note itself is what programs without them show.
use super::{cell, escaped, xml_escape};
use ooxml::remarks::{groups, is_done, mentioned, MAX_SAID};
use ooxml::xml::Node;
use ooxml::Package;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

/// Persons of a workbook that are read, and the letters of what is said of them.
const MAX_PEOPLE: usize = 10_000;
const MAX_NAME: usize = 255;
const NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2018/threadedcomments";

/// `{00000000-0000-0000-0000-000000000000}`, which is the only thing that Excel opens.
fn guid(s: &str) -> Option<String> {
    let s = s.trim();
    let right = s.len() == 38 && s.bytes().enumerate().all(|(i, c)| match i {
        0 => c == b'{',
        37 => c == b'}',
        9 | 14 | 19 | 24 => c == b'-',
        _ => c.is_ascii_hexdigit(),
    });
    right.then(|| s.to_ascii_uppercase())
}
fn cut(s: Option<&str>) -> String {
    s.unwrap_or_default().chars().take(MAX_NAME).collect()
}
/// `2026-12-21T10:30:00.00`, or nothing.
fn date(s: Option<&str>) -> &str {
    let s = s.unwrap_or_default().trim();
    let right = (19..=30).contains(&s.len()) && s.is_ascii() && s.bytes().zip(*b"0000-00-00T00:00:00").all(|(c, k)| if k == b'0' { c.is_ascii_digit() } else { c == k }) && s[19..].bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'Z'));
    if right { s } else { "" }
}

struct Remark {
    /// Its own, if it is right.
    id: Option<String>,
    date: String,
    person: String,
    text: String,
    /// Who is named in it: from which letter, how many, and their identifier in the file.
    mentions: Vec<(usize, usize, String)>,
}
/// Persons named in a remark that are read.
const MAX_MENTIONS: usize = 1_000;
/// `0 4 {…}; 9 4 {…}`: LibreOffice has nowhere to say it.
fn mentions(t: Option<&str>) -> Vec<(usize, usize, String)> {
    let one = |x: &str| {
        let mut v = x.trim().splitn(3, ' ');
        Some((v.next()?.parse().ok()?, v.next()?.parse().ok()?, v.next()?.to_string()))
    };
    t.unwrap_or_default().split(';').take(MAX_MENTIONS).filter_map(one).collect()
}
/// The comment of a cell of an ODS, with its answers.
pub(super) struct Thread {
    said: Vec<Remark>,
    done: bool,
}
/// The one that an `office:annotation` has inside.
pub(super) fn of_odf(note: &Node) -> Option<Thread> {
    let t = note.child("threaded-comment")?;
    let one = |n: &Node| Remark {
        id: n.attr("id").and_then(guid),
        date: date(n.attr("date-time")).into(),
        person: cut(n.attr("person-id")),
        text: n.child("text").map(|t| t.text.clone()).unwrap_or_default(),
        mentions: mentions(n.attr("mentions")),
    };
    Some(Thread { said: std::iter::once(t).chain(t.all_items("reply").take(MAX_SAID - 1)).map(one).collect(), done: t.attr("resolved") == Some("true") })
}

/// Who says what in a workbook that is read of an ODS, and the identifiers that are taken.
#[derive(Default)]
pub(super) struct People {
    /// Identifier, name, user and provider.
    list: Vec<[String; 4]>,
    /// Which one each identifier of the file is.
    known: HashMap<String, usize>,
    used: HashSet<String>,
    /// The last one that was made here. It does not go back: a file may have many that look like these.
    made: u64,
}
impl People {
    /// An identifier that nobody has: always the same in the same file.
    fn new_guid(&mut self) -> String {
        loop {
            self.made += 1;
            let s = format!("{{52555354-0000-4000-8000-{:012X}}}", self.made);
            if self.used.insert(s.clone()) {
                return s;
            }
        }
    }
    /// `loext:persons`.
    pub fn read(&mut self, n: &Node) {
        for p in n.all_items("person").take(MAX_PEOPLE) {
            if let Some(i) = p.attr("person-id") {
                self.add(&cut(Some(i)), cut(p.attr("display-name")), cut(p.attr("user-id")), cut(p.attr("provider-id")));
            }
        }
    }
    fn add(&mut self, id: &str, name: String, user: String, provider: String) -> usize {
        if let Some(i) = self.known.get(id) {
            return *i;
        }
        let own = guid(id).filter(|i| self.used.insert(i.clone())).unwrap_or_else(|| self.new_guid());
        self.known.insert(id.into(), self.list.len());
        let user = if user.is_empty() { name.clone() } else { user };
        self.list.push([own, name, user, if provider.is_empty() { "None".into() } else { provider }]);
        self.list.len() - 1
    }
    /// The part with the threads of a sheet, and what the author of the note of each one is called.
    pub fn part(&mut self, threads: &BTreeMap<(u32, u32), (Thread, String)>, escape_x: impl Fn(&str) -> std::borrow::Cow<'_, str>) -> (String, HashMap<(u32, u32), String>) {
        let mut o = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<ThreadedComments xmlns=\"{NS}\">");
        let mut authors = HashMap::new();
        for (p, (t, author)) in threads {
            let mut at = String::new();
            cell(&mut at, p.0, p.1);
            let mut root = String::new();
            for (k, r) in t.said.iter().enumerate() {
                // Of somebody who is not in the list, at least what the note says.
                let unknown = || if k == 0 { author.clone() } else { String::new() };
                let who = match self.known.get(&r.person) {
                    Some(i) => *i,
                    None if k == 0 || !r.person.is_empty() => self.add(&r.person, unknown(), String::new(), String::new()),
                    None => self.add("", String::new(), String::new(), String::new()),
                };
                let id = r.id.clone().filter(|i| self.used.insert(i.clone())).unwrap_or_else(|| self.new_guid());
                let _ = write!(o, "<threadedComment ref=\"{at}\"");
                if !r.date.is_empty() {
                    let _ = write!(o, " dT=\"{}\"", r.date);
                }
                let _ = write!(o, " personId=\"{}\" id=\"{id}\"", self.list[who][0]);
                if k > 0 {
                    let _ = write!(o, " parentId=\"{root}\"");
                } else {
                    authors.insert(*p, format!("tc={id}"));
                    root = id;
                    o.push_str(if t.done { " done=\"1\"" } else { "" });
                }
                let _ = write!(o, "><text>{}</text>", escaped(&escape_x(&r.text)));
                let long = r.text.encode_utf16().count();
                let named: Vec<_> = r.mentions.iter().filter(|m| m.0.checked_add(m.1).is_some_and(|n| n <= long)).filter_map(|m| Some((m, *self.known.get(&m.2)?))).collect();
                if !named.is_empty() {
                    o.push_str("<mentions>");
                    for (m, who) in named {
                        let id = self.new_guid();
                        let _ = write!(o, "<mention mentionpersonId=\"{}\" mentionId=\"{id}\" startIndex=\"{}\" length=\"{}\"/>", self.list[who][0], m.0, m.1);
                    }
                    o.push_str("</mentions>");
                }
                o.push_str("</threadedComment>");
            }
        }
        o.push_str("</ThreadedComments>");
        (o, authors)
    }
    /// The part with the persons, if there is any.
    pub fn list(&self) -> Option<String> {
        if self.list.is_empty() {
            return None;
        }
        let mut o = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<personList xmlns=\"{NS}\">");
        for [id, name, user, provider] in &self.list {
            let _ = write!(o, "<person displayName=\"{}\" id=\"{id}\" userId=\"{}\" providerId=\"{}\"/>", escaped(name), escaped(user), escaped(provider));
        }
        o.push_str("</personList>");
        Some(o)
    }
}

/// What goes in the note of each cell of an ODS, from a part of an XLSX.
pub(super) fn to_odf(n: &Node, place: impl Fn(&str) -> Option<(u32, u32)>, o: &mut HashMap<(u32, u32), String>) {
    for (p, v) in groups(n, place) {
        if o.contains_key(&p) {
            continue;
        }
        let mut x = String::new();
        for (k, r) in v.iter().enumerate() {
            let name = if k == 0 { "threaded-comment" } else { "reply" };
            let _ = write!(x, "<loext:{name}");
            for (a, t) in [("id", r.attr("id")), ("date-time", Some(date(r.attr("dT")))), ("resolved", (k == 0 && is_done(r)).then_some("true")), ("person-id", r.attr("personId"))] {
                if let Some(t) = t.filter(|t| !t.is_empty()) {
                    let _ = write!(x, " loext:{a}=\"{}\"", escaped(&cut(Some(t))));
                }
            }
            // The identifiers of persons are of the file: one with the separator could not be read again.
            let named: Vec<String> = mentioned(r).filter(|m| !m.2.contains(';') && m.2.chars().count() <= MAX_NAME).map(|(a, n, i)| format!("{a} {n} {i}")).collect();
            if !named.is_empty() {
                let _ = write!(x, " ro:mentions=\"{}\"", escaped(&named.join(";")));
            }
            x.push_str("><loext:text>");
            let mut t = r.child("text").map(|t| t.text.clone()).unwrap_or_default();
            ooxml::unescape(&mut t);
            xml_escape(&mut x, &t);
            x.push_str("</loext:text>");
            if k > 0 {
                x.push_str("</loext:reply>");
            }
        }
        x.push_str("</loext:threaded-comment>");
        o.insert(p, x);
    }
}
/// The persons of an XLSX for an ODS.
pub(super) fn persons(q: &mut Package) -> String {
    let Some(n) = ooxml::remarks::people_part(q).and_then(|p| q.xml(&p).ok()) else { return String::new() };
    let mut o = String::from("<loext:persons>");
    for p in n.all_items("person").take(MAX_PEOPLE) {
        o.push_str("<loext:person");
        for (a, k) in [("person-id", "id"), ("display-name", "displayName"), ("user-id", "userId"), ("provider-id", "providerId")] {
            let mut t = p.attr(k).unwrap_or_default().to_string();
            ooxml::unescape(&mut t);
            let _ = write!(o, " loext:{a}=\"{}\"", escaped(&cut(Some(&t))));
        }
        o.push_str("/>");
    }
    o.push_str("</loext:persons>");
    o
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;

//! Comments with answers, as sheets and slides have them: who said each thing and when, and the parts of
//! a workbook where they are.
use crate::light_sort::LightSort as _;
use crate::xml::Node;
use crate::Package;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Answers of a thread that are read.
pub const MAX_SAID: usize = 1_000;
/// Those of a sheet that are read.
const MAX_READ: usize = 100_000;
/// Letters of the name of somebody, as many as Excel lets.
const MAX_NAME: usize = 255;
/// Persons mentioned in each one that are read.
const MAX_MENTIONS: usize = 1_000;
/// Letters of each one next to its cell.
const MAX_SHOWN: usize = 4_000;

/// What somebody says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Remark {
    pub author: String,
    /// Their account, if whoever wrote the file had one.
    pub account: Option<Arc<Person>>,
    /// In universal time, as the file has it: `2026-12-21T10:30:00.00`.
    pub date: String,
    pub text: String,
    pub mentions: Vec<Mention>,
}
/// Somebody of the persons of a workbook.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub name: String,
    pub user: String,
    pub provider: String,
}
impl Person {
    pub fn has_account(&self) -> bool {
        !matches!(self.provider.as_str(), "" | "None")
    }
}
/// Somebody named in what is said, who was told of it: from which letter and how many, in UTF-16.
#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub start: usize,
    pub length: usize,
    pub who: Arc<Person>,
}
/// A comment and its answers, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thread {
    pub said: Vec<Remark>,
    pub done: bool,
}
impl Thread {
    /// All of it as the text of a note.
    pub fn shown(&self) -> String {
        let mut o = String::new();
        for r in &self.said {
            if !o.is_empty() {
                o.push_str("\n\n");
            }
            if !r.author.is_empty() {
                o.push_str(&r.author);
                o.push_str(":\n");
            }
            o.extend(r.text.trim().chars().take(MAX_SHOWN));
        }
        o
    }
    /// All of it for a format that only has notes: each thing with its author and its date, by the clock
    /// of the place, and whether it is resolved.
    pub fn as_note(&self) -> String {
        let mut o = String::new();
        for r in &self.said {
            if !o.is_empty() {
                o.push_str("\n\n");
            }
            let date = crate::when::to_local(&r.date).get(..16).map(|d| d.replace('T', " ")).unwrap_or_default();
            let who = match (r.author.trim(), date.as_str()) {
                ("", "") => String::new(),
                ("", x) | (x, "") => format!("{x}:\n"),
                (a, d) => format!("{a} ({d}):\n"),
            };
            o.push_str(&who);
            o.push_str(r.text.trim());
        }
        if self.done {
            o.push_str(&format!("\n\n[{}]", crate::words::word("Resuelto")));
        }
        o
    }
}

pub type People = HashMap<String, Arc<Person>>;

/// The persons mentioned in a remark, with their identifiers.
pub fn mentioned(n: &Node) -> impl Iterator<Item = (usize, usize, &str)> {
    let v = n.child("mentions").into_iter().flat_map(|m| m.all_items("mention")).take(MAX_MENTIONS);
    v.filter_map(|m| Some((m.attr("startIndex")?.parse().ok()?, m.attr("length")?.parse().ok()?, m.attr("mentionpersonId")?)))
}

pub fn of_node(n: &Node, people: &People) -> Remark {
    let mut text = n.child("text").map(|t| t.text.clone()).unwrap_or_default();
    crate::unescape(&mut text);
    let who = n.attr("personId").and_then(|i| people.get(i));
    Remark {
        author: who.map(|w| w.name.clone()).unwrap_or_default(),
        account: who.filter(|w| w.has_account()).cloned(),
        date: n.attr("dT").unwrap_or_default().chars().take(40).collect(),
        text,
        mentions: mentioned(n).filter_map(|(start, length, i)| Some(Mention { start, length, who: people.get(i)?.clone() })).collect(),
    }
}
pub fn is_done(n: &Node) -> bool {
    matches!(n.attr("done"), Some("1" | "true"))
}
/// The one that starts a thread: the first that answers nobody. If they answer each other in a circle, the
/// first one there is.
pub fn first<T>(v: &[T], parent: impl Fn(&T) -> bool) -> usize {
    v.iter().position(|x| !parent(x)).unwrap_or(0)
}
/// The threads of a part, by their cells, which `place` reads: whom each remark answers matters only to
/// know which is the first.
pub fn read(n: &Node, people: &People, place: impl Fn(&str) -> Option<(u32, u32)>, o: &mut BTreeMap<(u32, u32), Arc<Thread>>) {
    for (p, v) in groups(n, place) {
        o.entry(p).or_insert_with(|| Arc::new(Thread { done: is_done(v[0]), said: v.into_iter().map(|n| of_node(n, people)).collect() }));
    }
}
/// The remarks of each cell of a part, the one that starts the thread first.
pub fn groups(n: &Node, place: impl Fn(&str) -> Option<(u32, u32)>) -> BTreeMap<(u32, u32), Vec<&Node>> {
    let mut o: BTreeMap<(u32, u32), Vec<&Node>> = BTreeMap::new();
    for c in n.all_items("threadedComment").take(MAX_READ) {
        if let Some(p) = c.attr("ref").and_then(&place) {
            o.entry(p).or_default().push(c);
        }
    }
    for v in o.values_mut() {
        let k = first(v, |n| n.attr("parentId").is_some_and(|i| !i.is_empty()));
        let root = v.remove(k);
        v.insert(0, root);
        v.truncate(MAX_SAID);
    }
    o
}
/// The part with the persons of the workbook.
pub fn people_part(q: &mut Package) -> Option<String> {
    let main = q.primary().ok()?;
    let mut v: Vec<String> = q.relationships(&main).values().filter(|r| r.kind == "person" && !r.external).map(|r| r.target.clone()).collect();
    v.light_sort();
    v.push("xl/persons/person.xml".into());
    v.into_iter().find(|p| q.exists(p))
}
/// Who they are, by their identifiers.
pub fn people(q: &mut Package) -> People {
    let Some(n) = people_part(q).and_then(|p| q.xml(&p).ok()) else { return Default::default() };
    n.all_items("person").filter_map(|x| {
        let of = |k: &str| {
            let mut t = x.attr(k)?.to_string();
            crate::unescape(&mut t);
            // It is said with each remark: a long one, many times, would fill the memory.
            Some(t.chars().take(MAX_NAME).collect::<String>())
        };
        let who = Person { name: of("displayName")?, user: of("userId").unwrap_or_default(), provider: of("providerId").unwrap_or_default() };
        Some((x.attr("id")?.to_string(), Arc::new(who)))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_as_a_note() {
        let r = |a: &str, d: &str, t: &str| Remark { author: a.into(), date: d.into(), text: t.into(), ..Default::default() };
        let t = Thread { said: vec![r("Ana", "2026-05-04T10:00:00.00", "One "), r("", "", "Two"), r("Eva", "ñ", "Three")], done: true };
        let when = crate::when::to_local("2026-05-04T10:00:00")[..16].replace('T', " ");
        assert_eq!(t.as_note(), format!("Ana ({when}):\nOne\n\nTwo\n\nEva:\nThree\n\n[Resuelto]"));
    }
}

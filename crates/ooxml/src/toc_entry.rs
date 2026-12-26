//! What each entry of a table of contents is made of: the number of the heading, its text, tabs, the
//! page and whatever is written between them. Word says part of it in its field (`\n` and `\p`);
//! OpenDocument all of it, level by level.

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Number,
    Text,
    /// A tab to a place, in twentieths of a point.
    Stop(u16),
    /// A tab to the edge of the text, with what fills the space.
    Tab,
    Page,
    Say(String),
}
/// Those of each level from the first. One that is missing is as the last; with none, all are the usual ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entries(Vec<Vec<Part>>);

/// How the parts are called where they are written: number, text, tab and page.
pub struct Names<'a> {
    pub parts: [&'a str; 4],
    pub show: &'a dyn Fn(u16) -> String,
    pub read: &'a dyn Fn(&str) -> Option<u16>,
}
const LEVELS: usize = 9;
const MOST: usize = 20;
const LONGEST: usize = 100;
const OWN: Names = Names { parts: ["n", "t", "tab", "p"], show: &|n| n.to_string(), read: &|s| s.parse().ok() };
/// Between the levels.
const NEXT: &str = "{/}";

/// The usual one: the number, the text and the page at the edge.
pub fn usual(pages: bool) -> Vec<Part> {
    let mut v = vec![Part::Number, Part::Text];
    if pages {
        v.extend([Part::Tab, Part::Page]);
    }
    v
}
/// An entry as it is typed: `{n} {t}{tab}{p}`.
pub fn write(v: &[Part], names: &Names) -> String {
    let [n, t, tab, p] = names.parts;
    v.iter()
        .map(|x| match x {
            Part::Number => format!("{{{n}}}"),
            Part::Text => format!("{{{t}}}"),
            Part::Tab => format!("{{{tab}}}"),
            Part::Stop(at) => format!("{{{tab} {}}}", (names.show)(*at)),
            Part::Page => format!("{{{p}}}"),
            Part::Say(s) => s.replace('{', "{{"),
        })
        .collect()
}
/// The parts of an entry that is typed. What is between braces and is not a part is the error.
pub fn read(s: &str, names: &Names) -> Result<Vec<Part>, String> {
    let mut v: Vec<Part> = vec![];
    let mut said = String::new();
    let mut rest = s;
    let end = |said: &mut String, v: &mut Vec<Part>| {
        if !said.is_empty() {
            v.push(Part::Say(std::mem::take(said)));
        }
    };
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        if c != '{' || rest.starts_with('{') {
            rest = if c == '{' { &rest[1..] } else { rest };
            if !c.is_control() && said.chars().count() < LONGEST {
                said.push(c);
            }
            continue;
        }
        let (name, after) = rest.split_once('}').ok_or_else(|| rest.chars().take(LONGEST).collect::<String>())?;
        rest = after;
        end(&mut said, &mut v);
        let name = name.trim();
        let low = name.to_lowercase();
        let stop = || {
            let (a, at) = name.split_once(' ')?;
            (a.to_lowercase() == names.parts[2].to_lowercase()).then_some(())?;
            (names.read)(at.trim()).filter(|n| *n > 0)
        };
        v.push(match names.parts.iter().position(|n| n.to_lowercase() == low) {
            Some(0) => Part::Number,
            Some(1) => Part::Text,
            Some(2) => Part::Tab,
            Some(_) => Part::Page,
            None => Part::Stop(stop().ok_or_else(|| name.chars().take(LONGEST).collect::<String>())?),
        });
    }
    end(&mut said, &mut v);
    v.truncate(MOST);
    Ok(v)
}

impl Entries {
    /// Without what is the same as if it were not there.
    pub fn new(mut v: Vec<Vec<Part>>) -> Entries {
        v.truncate(LEVELS);
        while v.len() > 1 && v[v.len() - 1] == v[v.len() - 2] {
            v.pop();
        }
        if v.len() == 1 && (v[0] == usual(true) || v[0] == usual(false)) {
            v.clear();
        }
        Entries(v)
    }
    pub fn is_usual(&self) -> bool {
        self.0.is_empty()
    }
    /// That of a level, from 0. `pages` says whether the usual ones have the page.
    pub fn of(&self, level: usize, pages: bool) -> Vec<Part> {
        self.0.get(level).or(self.0.last()).cloned().unwrap_or_else(|| usual(pages))
    }
    /// Whether all the levels are the same.
    pub fn alike(&self) -> bool {
        self.0.len() < 2
    }
    /// The same with another one for a level, or for all.
    pub fn with(&self, level: Option<usize>, new: Vec<Part>, pages: bool) -> Entries {
        Entries::new((0..LEVELS).map(|l| if level.is_none_or(|x| x == l) { new.clone() } else { self.of(l, pages) }).collect())
    }
    /// Whether some level has the page; `usual` for the usual ones.
    pub fn pages(&self, usual: bool) -> bool {
        if self.0.is_empty() { usual } else { self.0.iter().flatten().any(|p| *p == Part::Page) }
    }
    /// The page in all the levels, or in none. What only took to it goes with it.
    pub fn set_pages(&self, on: bool) -> Entries {
        let each = |v: &Vec<Part>| {
            let mut v = v.clone();
            if !on {
                while let Some(k) = v.iter().position(|p| *p == Part::Page) {
                    v.remove(k);
                    if k > 0 && k == v.len() && !matches!(v[k - 1], Part::Number | Part::Text) {
                        v.pop();
                    }
                }
            } else if !v.contains(&Part::Page) {
                v.extend([Part::Tab, Part::Page]);
            }
            v
        };
        Entries::new(self.0.iter().map(each).collect())
    }
    /// For a file: `read_code` reads it.
    pub fn code(&self) -> String {
        self.0.iter().map(|v| write(v, &OWN)).collect::<Vec<_>>().join(NEXT)
    }
    pub fn read_code(s: &str) -> Option<Entries> {
        if s.len() > 20_000 {
            return None;
        }
        let v: Result<Vec<_>, _> = s.split(NEXT).take(LEVELS).map(|x| read(x, &OWN)).collect();
        v.ok().map(Entries::new)
    }
    /// What the field of Word says of them, and whether there are page numbers.
    pub fn from_word(instr: &str) -> (Entries, bool) {
        let w = crate::word_fields::words(instr);
        let at = |k: &str| w.iter().position(|x| x.eq_ignore_ascii_case(k));
        let after = |k: &str| at(k).and_then(|i| w.get(i + 1)).filter(|x| !x.starts_with('\\'));
        let range = after("\\n").and_then(|r| {
            let (a, b) = r.split_once('-').unwrap_or((r, r));
            Some((a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?))
        });
        if at("\\n").is_some() && after("\\n").is_none() {
            return (Entries::default(), false);
        }
        let sep = after("\\p").map(|s| s.chars().filter(|c| !c.is_control()).take(LONGEST).collect::<String>()).filter(|s| !s.is_empty());
        if range.is_none() && sep.is_none() {
            return (Entries::default(), true);
        }
        let whole = vec![Part::Number, Part::Text, sep.map_or(Part::Tab, Part::Say), Part::Page];
        let e = Entries::new((1..=LEVELS).map(|l| if range.is_some_and(|r| (r.0..=r.1).contains(&l)) { usual(false) } else { whole.clone() }).collect());
        let pages = e.pages(range.is_none_or(|r| r.0 > 1));
        (e, pages)
    }
    /// The switches of a `TOC` that say as much of it as Word can, after a space.
    pub fn switches(&self, pages: bool) -> String {
        if !self.pages(pages) {
            return " \\n".into();
        }
        let all: Vec<_> = (0..LEVELS).map(|l| self.of(l, pages)).collect();
        let without: Vec<usize> = (0..LEVELS).filter(|l| !all[*l].contains(&Part::Page)).collect();
        let mut s = String::new();
        if let (Some(a), Some(b)) = (without.first(), without.last()) {
            if b - a + 1 == without.len() {
                s += &format!(" \\n {}-{}", a + 1, b + 1);
            }
        }
        // What goes right before the page.
        let mut before = all.iter().filter_map(|v| Some(match v.iter().position(|p| *p == Part::Page)?.checked_sub(1).map(|k| &v[k]) {
            Some(Part::Say(s)) => s.as_str(),
            _ => "",
        }));
        let first = before.next().unwrap_or("");
        if !first.is_empty() && before.all(|b| b == first) {
            s += &format!(" \\p \"{}\"", first.replace('\\', "\\\\").replace('"', "\\\""));
        }
        s
    }
    /// Whether Word can say all of it.
    pub fn in_word(&self, pages: bool) -> bool {
        Entries::from_word(&format!("TOC{}", self.switches(pages))) == (self.clone(), self.pages(pages))
    }
}

/// The beginning of the names of the bookmarks around a chapter with a table of contents of its own (`\b`).
pub const CHAPTER: &str = "_Chapter";
/// The bookmark that a `TOC` keeps to.
pub fn within(instr: &str) -> Option<String> {
    let w = crate::word_fields::words(instr);
    let n = w.get(w.iter().position(|x| x.eq_ignore_ascii_case("\\b"))? + 1)?;
    (!n.starts_with('\\') && !n.is_empty()).then(|| n.chars().filter(|c| !c.is_control() && *c != '"').take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_written_and_read() {
        let v = vec![Part::Number, Part::Say(". {x} ".into()), Part::Text, Part::Stop(850), Part::Tab, Part::Page];
        let s = write(&v, &OWN);
        assert_eq!(s, "{n}. {{x} {t}{tab 850}{tab}{p}");
        assert_eq!(read(&s, &OWN), Ok(v));
        for bad in ["{t", "{x}", "{tab a}", "{}", "{n}{"] {
            assert!(read(bad, &OWN).is_err(), "{bad}");
        }
        let e = Entries::default().with(Some(1), read("{t} ({p})", &OWN).unwrap(), true);
        assert_eq!(e.of(0, true), usual(true));
        assert_eq!(Entries::read_code(&e.code()), Some(e.clone()));
        assert!(!e.alike() && e.with(Some(1), usual(true), true).is_usual());
        assert_eq!(e.set_pages(false).code(), "{n}{t}{/}{t} (){/}{n}{t}");
    }

    #[test]
    fn what_word_says_of_the_entries() {
        for (s, code) in [("", ""), (" \\n", ""), (" \\n 2-9", "{n}{t}{tab}{p}{/}{n}{t}"), (" \\n 1-1", "{n}{t}{/}{n}{t}{tab}{p}"), (" \\p \" - \"", "{n}{t} - {p}"), (" \\n 2-3 \\p \"-\"", "{n}{t}-{p}{/}{n}{t}{/}{n}{t}{/}{n}{t}-{p}")] {
            let (e, pages) = Entries::from_word(&format!("TOC{s}"));
            assert_eq!((e.code().as_str(), e.switches(pages).as_str(), e.in_word(pages)), (code, s, true));
        }
        let e = Entries::default().with(None, read("{t} {p}", &OWN).unwrap(), true);
        assert!(!e.in_word(true) && e.switches(true) == " \\p \" \"");
        assert_eq!(within("TOC \\o \"1-3\" \\b _Chapter2 \\h").as_deref(), Some("_Chapter2"));
        assert_eq!(within("TOC \\b \\h"), None);
    }
}

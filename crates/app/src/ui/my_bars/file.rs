//! How it is written: a text file with a part for each program and a line for each thing. What is
//! not understood, such as a line of a later version, stays where it was.
use super::*;

/// Anything larger than this is not one of these files.
const MAX_FILE: u64 = 256 << 10;
/// What a line is cut at.
const LONGEST: usize = 300;
/// The orders of a bar, at most.
pub const MOST: usize = 200;
/// Of the ribbon.
pub const MOST_TABS: usize = 20;
pub const MOST_GROUPS: usize = 100;
pub const MOST_IN_GROUP: usize = 60;
const MOST_HIDDEN: usize = 400;
const LONGEST_NAME: usize = 40;
/// A separator, and a bar without anything.
pub const LINE: &str = "|";
const NOTHING: &str = "-";
const PARTS: [&str; 4] = ["writer", "calc", "impress", "draw"];
const HEAD: &str = "# RustyOffice bars";

/// What is changed in a program. The orders go by their name in `orders`.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Bars {
    /// The quick access bar, if it is not the one from the factory.
    pub quick: Option<Vec<String>>,
    /// The format bar: its own buttons and, with a `+`, the orders put in it.
    pub bar: Option<Vec<String>>,
    /// Its buttons that are out. `None` while they are only in the settings, where they were.
    pub bar_without: Option<Vec<String>>,
    /// The tabs of the ribbon that are not seen, and the groups, as `Tab/Group`.
    pub without: Vec<String>,
    /// The tabs of the user, and the groups, in those and in the others.
    pub tabs: Vec<String>,
    pub groups: Vec<Group>,
    /// Lines of another version.
    rest: Vec<String>,
}
/// A group that the user made: the tab it is in, its name and its orders.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Group {
    pub tab: String,
    pub name: String,
    pub orders: Vec<String>,
}
/// A name for a tab or a group, if this can be one.
pub fn clean_name(s: &str) -> Option<String> {
    let s: String = s.trim().chars().filter(|c| !c.is_control() && *c != '/').take(LONGEST_NAME).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.into())
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct All {
    pub of: [Bars; 4],
    /// Parts of another version, with their titles.
    rest: Vec<String>,
}

impl Bars {
    fn line(&mut self, l: &str) {
        let (key, v) = l.split_once('=').unwrap_or((l, ""));
        let list = |l: &mut Option<Vec<String>>| {
            let l = l.get_or_insert_default();
            if v != NOTHING && l.len() < MOST {
                l.push(v.into());
            }
        };
        match key {
            "quick" if !v.is_empty() => list(&mut self.quick),
            "bar" if !v.is_empty() => list(&mut self.bar),
            "bar-without" if !v.is_empty() => list(&mut self.bar_without),
            "ribbon-without" if !v.is_empty() => {
                if self.without.len() < MOST_HIDDEN && !self.without.iter().any(|x| x == v) {
                    self.without.push(v.into());
                }
            }
            "tab" if clean_name(v).is_some() => {
                let name = clean_name(v).unwrap_or_default();
                if self.tabs.len() < MOST_TABS && !self.tabs.contains(&name) {
                    self.tabs.push(name);
                }
            }
            "group" if v.split_once('/').is_some_and(|(t, n)| !t.is_empty() && clean_name(n).is_some()) => {
                let (tab, name) = v.split_once('/').unwrap_or_default();
                if self.groups.len() < MOST_GROUPS {
                    self.groups.push(Group { tab: tab.into(), name: clean_name(name).unwrap_or_default(), orders: vec![] });
                }
            }
            "order" if !v.is_empty() && !self.groups.is_empty() => {
                if let Some(g) = self.groups.last_mut().filter(|g| g.orders.len() < MOST_IN_GROUP) {
                    g.orders.push(v.into());
                }
            }
            _ => self.rest.push(l.into()),
        }
    }
    fn text(&self, s: &mut String) {
        let mut say = |key: &str, v: &str| {
            s.push_str(key);
            s.push('=');
            s.push_str(v);
            s.push('\n');
        };
        for (key, v) in [("quick", &self.quick), ("bar", &self.bar), ("bar-without", &self.bar_without)] {
            let Some(v) = v else { continue };
            v.iter().for_each(|x| say(key, x));
            if v.is_empty() {
                say(key, NOTHING);
            }
        }
        self.without.iter().for_each(|x| say("ribbon-without", x));
        self.tabs.iter().for_each(|x| say("tab", x));
        for g in &self.groups {
            say("group", &format!("{}/{}", g.tab, g.name));
            g.orders.iter().for_each(|x| say("order", x));
        }
        for l in &self.rest {
            s.push_str(l);
            s.push('\n');
        }
    }
}
impl All {
    pub fn parse(text: &str) -> All {
        let mut all = All::default();
        // `None` until there is a title; then the program, or `Some(None)` in a part that is not known.
        let mut part: Option<Option<usize>> = None;
        for l in text.lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')) {
            if l.is_empty() || l.starts_with('#') || l.chars().take(LONGEST + 1).count() > LONGEST || l.chars().any(char::is_control) {
                continue;
            }
            if let Some(t) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                part = Some(PARTS.iter().position(|p| *p == t));
                if part == Some(None) {
                    all.rest.push(l.into());
                }
                continue;
            }
            match part {
                Some(Some(i)) => all.of[i].line(l),
                Some(None) => all.rest.push(l.into()),
                None => {}
            }
        }
        all
    }
    pub fn text(&self) -> String {
        let mut s = format!("{HEAD}\n");
        for (b, name) in self.of.iter().zip(PARTS) {
            if *b != Bars::default() {
                s.push_str(&format!("[{name}]\n"));
                b.text(&mut s);
            }
        }
        for l in &self.rest {
            s.push_str(l);
            s.push('\n');
        }
        s
    }
    fn path() -> Option<PathBuf> {
        // Tests never read or write what the user has, and neither does a screenshot.
        if cfg!(test) || crate::settings::in_memory() {
            return None;
        }
        crate::settings::config_dir().map(|d| d.join("barras"))
    }
    /// What is in the file, or as from the factory if there is none.
    pub fn read() -> All {
        use std::io::Read;
        let mut b = vec![];
        let read = All::path().is_some_and(|p| std::fs::File::open(p).and_then(|f| f.take(MAX_FILE).read_to_end(&mut b)).is_ok());
        if read { All::parse(&String::from_utf8_lossy(&b)) } else { All::default() }
    }
    pub fn save(&self) -> Result<(), String> {
        let Some(p) = All::path() else { return Ok(()) };
        let r = if *self == All::default() {
            match std::fs::remove_file(&p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            crate::settings::write_atomic(&p, self.text().as_bytes())
        };
        r.map_err(|e| format!("no se han guardado las preferencias: {e}"))
    }
}

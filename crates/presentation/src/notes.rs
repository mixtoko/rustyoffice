//! Speaker notes with their format: the text as one string, with its lines, the stretches that
//! look the same and the lists. It is what the notes page, the console and the printer draw.
use ooxml::theme::Theme;
use ooxml::xml::Node;

/// Longest notes read from a slide, in bytes.
const MAX_TEXT: usize = 200_000;

/// How some letters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoteLook {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// `None` is the colour of the text.
    pub color: Option<u32>,
    /// As `document::lang` counts them, if it is not the usual one of who writes.
    pub lang: u16,
}
/// The list a line belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NoteList {
    #[default]
    None,
    Bullet(char),
    /// Kind of number (as in the file) and the first one.
    Number(String, u32),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteLine {
    pub list: NoteList,
    pub level: u8,
    /// Goes on in the same paragraph as the line before (a line break).
    pub same: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notes {
    pub text: String,
    /// Where each stretch ends, and its look. They cover the text.
    pub runs: Vec<(usize, NoteLook)>,
    /// One for each line of the text.
    pub lines: Vec<NoteLine>,
}
impl Default for Notes {
    fn default() -> Notes {
        Notes::from("")
    }
}
impl PartialEq<&str> for Notes {
    fn eq(&self, s: &&str) -> bool {
        self.text == *s
    }
}
impl From<&str> for Notes {
    fn from(s: &str) -> Notes {
        let runs = if s.is_empty() { vec![] } else { vec![(s.len(), NoteLook::default())] };
        Notes { text: s.into(), runs, lines: vec![NoteLine::default(); s.split('\n').count()] }
    }
}

/// Where two texts differ: the bytes of the first and of the second that are not the same.
pub(crate) fn difference(a: &str, b: &str) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    let mut p = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(p) || !b.is_char_boundary(p) {
        p -= 1;
    }
    let most = a.len().min(b.len()) - p;
    let mut s = a.bytes().rev().zip(b.bytes().rev()).take(most).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(a.len() - s) || !b.is_char_boundary(b.len() - s) {
        s -= 1;
    }
    (p..a.len() - s, p..b.len() - s)
}

impl Notes {
    /// Without the empty lines and spaces at the end.
    fn trimmed(mut self) -> Notes {
        let n = self.text.trim_end().len();
        self.text.truncate(n);
        let k = self.runs.iter().position(|r| r.0 >= n);
        self.runs.truncate(k.map_or(self.runs.len(), |k| k + 1));
        if let Some(r) = self.runs.last_mut() {
            r.0 = n;
        }
        if n == 0 {
            self.runs.clear();
        }
        self.lines.truncate(self.text.split('\n').count());
        self
    }
    /// The same notes when their text becomes `new` while typing: what is written looks as the
    /// letter before it, and the new lines go on with the list.
    pub fn follow(&self, new: &str) -> Notes {
        if self.text == new {
            return self.clone();
        }
        if self.runs.is_empty() {
            return Notes { lines: if new.is_empty() { self.lines.clone() } else { Notes::from(new).lines }, ..Notes::from(new) };
        }
        let (old, put) = difference(&self.text, new);
        let mut runs: Vec<(usize, NoteLook)> = vec![];
        let mut begin = 0;
        // The stretch what is typed belongs to: that of the letter before.
        let host = self.runs.iter().position(|r| r.0 >= old.start.max(1)).unwrap_or(0);
        for (k, (end, look)) in self.runs.iter().enumerate() {
            let kept = |x: usize| if x <= old.start { x } else if x >= old.end { x - old.end + put.end } else { put.end };
            let e = if k < host { *end } else if k == host { kept((*end).max(old.start)).max(put.end) } else { kept(*end) };
            if e > begin {
                runs.push((e, *look));
                begin = e;
            }
        }
        if let Some(r) = runs.last_mut() {
            r.0 = new.len();
        }
        let line = |s: &str| s.matches('\n').count();
        let (a, gone, more) = (line(&self.text[..old.start]), line(&self.text[old.clone()]), line(&new[put]));
        let mut lines = self.lines.clone();
        let base = lines.get(a).cloned().unwrap_or_default();
        let from = (a + 1).min(lines.len());
        lines.splice(from..(from + gone).min(lines.len()), std::iter::repeat_n(NoteLine { same: false, ..base }, more));
        lines.resize(new.split('\n').count(), NoteLine::default());
        Notes { text: new.into(), runs, lines }
    }
    /// The bytes of each line, without its line break.
    pub fn line_ranges(&self) -> Vec<(usize, usize)> {
        let mut at = 0;
        self.text
            .split('\n')
            .map(|l| {
                let r = (at, at + l.len());
                at = r.1 + 1;
                r
            })
            .collect()
    }
    /// What goes before each line: its sign or its number.
    pub fn marks(&self) -> Vec<String> {
        // Next number of each level, and its kind.
        let mut now: Vec<Option<(String, u32, u32)>> = vec![None; 9];
        self.lines
            .iter()
            .map(|l| {
                if l.same {
                    return String::new();
                }
                let k = l.level.min(8) as usize;
                now[k + 1..].fill(None);
                match &l.list {
                    NoteList::None => {
                        now[k] = None;
                        String::new()
                    }
                    NoteList::Bullet(c) => {
                        now[k] = None;
                        c.to_string()
                    }
                    NoteList::Number(kind, start) => {
                        let n = match &now[k] {
                            Some((t, s, n)) if t == kind && s == start => n + 1,
                            _ => *start,
                        };
                        now[k] = Some((kind.clone(), *start, n));
                        crate::text::numeral(n.into(), kind)
                    }
                }
            })
            .collect()
    }
    /// The look of the letter before byte `i` (or the first one).
    pub fn look_at(&self, i: usize) -> NoteLook {
        self.runs.iter().find(|r| r.0 >= i.max(1)).or(self.runs.last()).map(|r| r.1).unwrap_or_default()
    }
}

/// The notes of a notes part. `theme` gives the colours it names, only if it names any.
pub(crate) fn read(n: &Node, theme: &mut dyn FnMut() -> Theme) -> Notes {
    read_whole(n, theme).trimmed()
}
/// The same with the spaces and empty lines at the end, which may still be being typed.
pub(crate) fn read_whole(n: &Node, theme: &mut dyn FnMut() -> Theme) -> Notes {
    let mut o = Notes { text: String::new(), runs: vec![], lines: vec![] };
    let mut colors: Option<Theme> = None;
    let usual = crate::text_language();
    let bodies = n.path(&["cSld", "spTree"]).into_iter().flat_map(|t| t.all_items("sp")).filter(|s| crate::placeholder(s).is_some_and(|m| m.0 == "body"));
    for p in bodies.filter_map(|s| s.child("txBody")).flat_map(|t| t.all_items("p")) {
        if !o.lines.is_empty() {
            push(&mut o, "\n", NoteLook::default());
        }
        let own = p.child("pPr");
        let list = own.and_then(|q| q.children.iter().find_map(|x| match &*x.name {
            "buChar" => Some(NoteList::Bullet(x.attr("char").and_then(|c| c.chars().next()).map_or('•', document::symbol))),
            "buAutoNum" => Some(NoteList::Number(x.attr("type").unwrap_or("arabicPeriod").into(), x.num::<u32>("startAt").unwrap_or(1).min(32_767))),
            _ => None,
        }));
        let line = NoteLine { list: list.unwrap_or_default(), level: own.and_then(|q| q.num::<u8>("lvl")).unwrap_or(0).min(8), same: false };
        o.lines.push(line.clone());
        for r in &p.children {
            let text = match &*r.name {
                "r" | "fld" => r.child("t").map_or("", |t| t.text.as_str()),
                "br" => "\n",
                _ => continue,
            };
            let mut look = NoteLook::default();
            if let Some(f) = r.child("rPr") {
                let on = |k: &str| matches!(f.attr(k), Some("1" | "true"));
                look.bold = on("b");
                look.italic = on("i");
                look.underline = f.attr("u").is_some_and(|u| u != "none");
                look.strike = f.attr("strike").is_some_and(|u| u != "noStrike");
                look.lang = crate::text::language(f.attr("lang").filter(|l| !l.eq_ignore_ascii_case(&usual)), f.attr("noProof"));
                if let Some(c) = f.child("solidFill").filter(|c| !c.children.iter().any(|c| matches!(c.attr("val"), Some("tx1" | "dk1")) && c.children.is_empty())) {
                    look.color = colors.get_or_insert_with(&mut *theme).color_dml(c);
                }
            }
            for (k, piece) in text.split(['\n', '\u{b}']).enumerate() {
                if k > 0 {
                    push(&mut o, "\n", look);
                    o.lines.push(NoteLine { same: true, ..line.clone() });
                }
                push(&mut o, piece, look);
            }
        }
        if o.text.len() > MAX_TEXT {
            break;
        }
    }
    if o.lines.is_empty() {
        o.lines.push(NoteLine::default());
    }
    o
}
fn push(o: &mut Notes, s: &str, look: NoteLook) {
    if s.is_empty() {
        return;
    }
    o.text += s;
    let n = o.text.len();
    // A line break has no look of its own.
    let same = s == "\n" || o.runs.last().is_some_and(|r| r.1 == look);
    match o.runs.last_mut().filter(|_| same) {
        Some(r) => r.0 = n,
        None => o.runs.push((n, look)),
    }
}

/// Theme of a notes part: that of its master.
pub(crate) fn theme_of(q: &mut ooxml::Package, part: &str) -> Theme {
    let mut at = part.to_string();
    for kind in ["notesMaster", "theme"] {
        let Some(t) = q.relationships(&at).values().find(|r| r.kind == kind).map(|r| r.target.clone()) else { return Theme::default() };
        at = t;
    }
    q.xml(&at).map(|x| Theme::read(&x)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(s: &str) -> NoteLook {
        NoteLook { bold: s.contains('b'), italic: s.contains('i'), color: s.contains('c').then_some(0xFF0000), ..Default::default() }
    }

    #[test]
    fn typing_keeps_the_look() {
        let mut n = Notes::from("one two\nthree");
        n.runs = vec![(4, look("")), (7, look("b")), (13, look("c"))];
        n.lines[1].list = NoteList::Bullet('•');
        // After the bold word, more bold.
        assert_eq!(n.follow("one twoX\nthree").runs, [(4, look("")), (8, look("b")), (14, look("c"))]);
        // The bold word goes.
        assert_eq!(n.follow("one \nthree").runs, [(4, look("")), (10, look("c"))]);
        // A line more in the list.
        let m = n.follow("one two\nthree\nfour");
        assert_eq!((m.lines.len(), &m.lines[2].list), (3, &NoteList::Bullet('•')));
        assert_eq!(n.follow("one two three").lines.len(), 1);
        let gone = n.follow("");
        assert!(gone.runs.is_empty() || gone.runs.last().unwrap().0 == 0);
        // Whatever is typed, the stretches cover the text.
        for s in ["", "é", "one", "two\nthree", "\n\n\n", "three", "one two\nthré", "xone two\nthree"] {
            let m = n.follow(s);
            assert_eq!(m.lines.len(), s.split('\n').count(), "{s:?}");
            assert!(m.runs.windows(2).all(|p| p[0].0 < p[1].0) && m.runs.last().map_or(0, |r| r.0) == s.len(), "{s:?} {:?}", m.runs);
        }
    }

    #[test]
    fn numbers_and_signs() {
        let l = |list: NoteList, level: u8| NoteLine { list, level, same: false };
        let num = || NoteList::Number("arabicPeriod".into(), 1);
        let n = Notes { text: "a\nb\nc\nd\ne".into(), runs: vec![], lines: vec![l(num(), 0), l(NoteList::Bullet('–'), 1), l(num(), 0), l(NoteList::None, 0), l(num(), 0)] };
        assert_eq!(n.marks(), ["1.", "–", "2.", "", "1."]);
    }
}

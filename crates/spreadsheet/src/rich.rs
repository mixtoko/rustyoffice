//! Text of a cell whose letters have several formats: the runs, and the text while it is edited.
//! Cells with a single format have none of this.
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::styles::{Font, Styles};
use crate::stylize::Restyle;
use crate::{Kind, Range, SharedStrings, Workbook};
use ooxml::theme::picked::{plain, sml_text};
use ooxml::tree::escape;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// The letters of a run. The items of its `rPr` stay as they were in the file, understood or not.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RunFont {
    font: Font,
    /// Name of each item and its attributes, written.
    items: Vec<(Box<str>, Box<str>)>,
}
impl std::ops::Deref for RunFont {
    type Target = Font;
    fn deref(&self) -> &Font {
        &self.font
    }
}
/// Letters from a place on, up to the next run.
#[derive(Clone, Debug)]
pub struct Run {
    pub begin: usize,
    pub font: Arc<RunFont>,
}

/// Items that `Font` holds, or that only say again what it does.
const KNOWN: [&str; 13] = ["rFont", "sz", "b", "i", "strike", "u", "color", "vertAlign", "family", "charset", "scheme", "condense", "extend"];
const ORDER: [&str; 15] = ["b", "i", "strike", "condense", "extend", "outline", "shadow", "u", "vertAlign", "sz", "color", "rFont", "family", "charset", "scheme"];
const MAX_FONTS: usize = 1 << 16;

fn attributes(n: &Node) -> String {
    let mut s = String::new();
    for k in ["val", "rgb", "theme", "indexed", "auto", "tint"] {
        if let Some(v) = n.attr(k) {
            let _ = write!(s, " {k}=\"{}\"", escape(v));
        }
    }
    s
}

impl RunFont {
    /// The letters of the cell: size 0.
    pub fn own() -> RunFont {
        RunFont { font: Font { size: 0., ..Default::default() }, items: vec![] }
    }
    pub fn is_own(&self) -> bool {
        self.font.size <= 0.
    }
    /// The font of a cell, with the items of its element in the styles.
    pub(crate) fn of_cell(font: Font, items: Vec<(Box<str>, Box<str>)>) -> RunFont {
        RunFont { font, items }
    }
    fn set(&mut self, name: &str, value: Option<String>) {
        self.items.retain(|x| &*x.0 != name);
        if let Some(v) = value {
            // Where Excel writes it.
            let place = |n: &str| ORDER.iter().position(|x| *x == n).unwrap_or(ORDER.len());
            let i = self.items.iter().position(|x| place(&x.0) > place(name)).unwrap_or(self.items.len());
            self.items.insert(i, (name.into(), v.into()));
        }
    }
    /// The same in another theme, that `styles` has, and whether its name is another. `None` if it
    /// has nothing of the theme that changes.
    pub(crate) fn in_theme<'a>(&self, styles: &Styles, letters: impl Fn(&str) -> Option<&'a str>) -> Option<(RunFont, bool)> {
        let item = |n: &str| self.items.iter().find(|x| &*x.0 == n).map(|x| &*x.1);
        let mut f = self.clone();
        if let Some(a) = item("color").filter(|a| a.contains(" theme=")) {
            f.font.color = Node::read(format!("<color{a}/>").as_bytes()).ok().and_then(|n| styles.color(&n));
        }
        let scheme = item("scheme").and_then(|a| crate::chunks::attributes(a).find(|x| x.0 == "val"));
        let named = scheme.and_then(|x| letters(x.1)).filter(|n| *n != f.font.name).map(str::to_string);
        if let Some(n) = &named {
            f.set("rFont", Some(format!(" val=\"{}\"", escape(n))));
            for k in ["family", "charset"] {
                f.set(k, None);
            }
            f.font.name = n.clone();
        }
        (f != *self).then_some((f, named.is_some()))
    }
    /// What is not in `Font`: outline, shadow, a double underline…
    fn extras(&self) -> impl Iterator<Item = &(Box<str>, Box<str>)> {
        self.items.iter().filter(|x| !KNOWN.contains(&&*x.0) || &*x.0 == "u" && self.font.underline && !x.1.is_empty() && !x.1.contains("\"single\""))
    }
    pub(crate) fn looks_like(&self, o: &RunFont) -> bool {
        self.font == o.font && self.extras().eq(o.extras())
    }
    /// The same with a change; those that are not of the letters do nothing.
    fn change(&mut self, what: &Restyle) {
        let val = |v: &str| Some(format!(" val=\"{}\"", escape(v)));
        let on = |b: bool| b.then(String::new);
        match what {
            Restyle::Bold(b) => (self.font.bold, _) = (*b, self.set("b", on(*b))),
            Restyle::Italic(b) => (self.font.italic, _) = (*b, self.set("i", on(*b))),
            Restyle::Underline(b) => {
                (self.font.underline, self.font.double, self.font.accounting) = (*b, false, false);
                self.set("u", on(*b));
            }
            Restyle::Underlined { double, accounting } => {
                (self.font.underline, self.font.double, self.font.accounting) = (true, *double, *accounting);
                self.set("u", crate::stylize::underline_name(*double, *accounting).map_or(on(true), val));
            }
            Restyle::Strike(b) => (self.font.strike, _) = (*b, self.set("strike", on(*b))),
            Restyle::Size(t) => {
                self.font.size = t.clamp(1., 409.);
                self.set("sz", val(&self.font.size.to_string()));
            }
            Restyle::Grow(d) => self.change(&Restyle::Size(ooxml::letter_sizes::step(self.font.size, *d))),
            Restyle::Font(n) => {
                self.font.name = n.clone();
                self.set("rFont", val(n));
                for k in ["family", "charset", "scheme"] {
                    self.set(k, None);
                }
            }
            Restyle::Color(c) => {
                self.font.color = c.map(plain);
                self.set("color", c.map(sml_text));
            }
            Restyle::Position(p) => {
                self.font.position = *p;
                self.set("vertAlign", if *p == 0 { None } else { val(if *p > 0 { "superscript" } else { "subscript" }) });
            }
            _ => {}
        }
    }
    /// Changes that take the letters of `from` to these.
    fn changes(&self, from: &Font) -> Vec<Restyle> {
        let f = &self.font;
        let mut v = vec![];
        let mut add = |on: bool, r: Restyle| {
            if on {
                v.push(r)
            }
        };
        add(f.name != from.name, Restyle::Font(f.name.clone()));
        add(f.size != from.size, Restyle::Size(f.size));
        add(f.bold != from.bold, Restyle::Bold(f.bold));
        add(f.italic != from.italic, Restyle::Italic(f.italic));
        let same = (f.underline, f.double, f.accounting) == (from.underline, from.double, from.accounting);
        add(!same, if f.underline && (f.double || f.accounting) { Restyle::Underlined { double: f.double, accounting: f.accounting } } else { Restyle::Underline(f.underline) });
        add(f.strike != from.strike, Restyle::Strike(f.strike));
        add(f.color != from.color, Restyle::Color(f.color));
        add(f.position != from.position, Restyle::Position(f.position));
        v
    }
    fn write(&self, o: &mut String, pre: &str) {
        if self.is_own() {
            return;
        }
        let _ = write!(o, "<{pre}rPr>");
        for (n, a) in &self.items {
            let _ = write!(o, "<{pre}{n}{a}/>");
        }
        let _ = write!(o, "</{pre}rPr>");
    }
}

/// Runs of all the rich texts of a workbook.
const MAX_RUNS: usize = 8_000_000;
/// The fonts seen while reading: there are few, and thousands of runs share them.
#[derive(Default)]
pub(crate) struct Fonts(HashMap<String, Arc<RunFont>>, pub Runs);
/// How many runs have been read with them, kept or not.
#[derive(Default)]
pub(crate) struct Runs(usize);
impl Runs {
    /// One more. `false`: there are too many.
    pub fn one_more(&mut self) -> bool {
        self.0 += 1;
        self.0 <= MAX_RUNS
    }
}
impl Fonts {
    /// The one of an `rPr`; without it, the letters of the cell.
    pub fn read(&mut self, n: Option<&Node>, e: &Styles) -> Arc<RunFont> {
        let Some(n) = n else { return self.keep(String::new(), RunFont::own) };
        let mut key = String::from("+");
        let mut items: Vec<(Box<str>, Box<str>)> = Vec::with_capacity(n.children.len());
        for x in n.children.iter().filter(|x| x.name.bytes().all(|b| b.is_ascii_alphanumeric()) && !x.name.is_empty()).take(32) {
            let a = attributes(x);
            let _ = write!(key, "<{}{a}", x.name);
            items.push((x.name.clone(), a.into()));
        }
        self.keep(key, || RunFont { font: e.read_font(n), items })
    }
    fn keep(&mut self, key: String, f: impl FnOnce() -> RunFont) -> Arc<RunFont> {
        if self.0.len() >= MAX_FONTS {
            return self.0.get(&key).cloned().unwrap_or_else(|| Arc::new(f()));
        }
        self.0.entry(key).or_insert_with(|| Arc::new(f())).clone()
    }
}

impl SharedStrings {
    /// Adds a text with runs after those of the file. `None` if there is no room.
    pub(crate) fn add(&mut self, text: &str, runs: Vec<Run>) -> Option<u64> {
        let i = u32::try_from(self.end.len()).ok()?;
        let end = u32::try_from(self.arena.len().checked_add(text.len())?).ok()?;
        self.arena.push_str(text);
        self.end.push(end);
        self.rich_runs.insert(i, runs);
        Some(i as u64)
    }
    /// None has several formats.
    pub(crate) fn is_plain(&self) -> bool {
        self.rich_runs.is_empty()
    }
    /// The letters of one, if it is still that text and it has several formats. `plain`: with no
    /// colours of the theme.
    pub(crate) fn runs(&self, d: u64, text: &str, plain: bool) -> Option<std::borrow::Cow<'_, [Run]>> {
        let runs = self.rich_runs.get(&(d as u32)).filter(|v| !v.is_empty() && self.get(d as usize) == text)?;
        Some(if plain { without_theme(runs).into() } else { runs.into() })
    }
    /// The file has no entry for it: it goes whole in its cell.
    pub(crate) fn is_new(&self, i: u64) -> bool {
        i >= self.file as u64
    }
}

/// The same with colours that do not depend on the theme.
fn without_theme(runs: &[Run]) -> Vec<Run> {
    let own = |r: &Run| {
        let mut f = (*r.font).clone();
        if !f.is_own() {
            f.change(&Restyle::Color(f.font.color));
        }
        Run { begin: r.begin, font: Arc::new(f) }
    };
    runs.iter().map(own).collect()
}
/// The runs of a text, as they go inside `si` or `is`.
pub(crate) fn write(o: &mut String, pre: &str, text: &str, runs: &[Run], escaped: impl Fn(&str) -> String) {
    let mut put = |a: usize, b: usize, f: Option<&RunFont>| {
        let Some(s) = text.get(a..b).filter(|s| !s.is_empty()) else { return };
        let _ = write!(o, "<{pre}r>");
        if let Some(f) = f {
            f.write(o, pre);
        }
        let _ = write!(o, "<{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}r>", escaped(s));
    };
    put(0, runs.first().map_or(text.len(), |r| r.begin), None);
    for (i, r) in runs.iter().enumerate() {
        put(r.begin, runs.get(i + 1).map_or(text.len(), |x| x.begin), Some(&r.font));
    }
}

type Seg = (usize, Option<Arc<RunFont>>);

/// The text of a cell being edited with the format of each part.
#[derive(Clone, Debug)]
pub struct Rich {
    text: String,
    /// Bytes each part takes and its letters; without them, those of the cell.
    segs: Vec<Seg>,
    base: Arc<RunFont>,
    /// Chosen with nothing selected: what is typed there next.
    pending: Option<(usize, Option<Arc<RunFont>>)>,
}
impl Rich {
    /// Some of its letters have a colour of the theme.
    fn names_theme(&self) -> bool {
        self.segs.iter().filter_map(|s| s.1.as_ref()).any(|f| f.items.iter().any(|x| &*x.0 == "color" && x.1.contains(" theme=")))
    }
    /// The same letters with the same formats, whatever is chosen for the next ones.
    pub fn looks_like(&self, o: &Rich) -> bool {
        self.text == o.text && self.segs == o.segs
    }
    pub fn new(text: &str, base: Arc<RunFont>) -> Rich {
        Rich { text: text.into(), segs: vec![(text.len(), None)], base, pending: None }
    }
    /// `skip`: bytes the text has in front of what the cell holds (the apostrophe).
    pub fn with_runs(text: &str, runs: &[Run], skip: usize, base: Arc<RunFont>) -> Rich {
        let mut r = Rich::new(text, base);
        r.segs.clear();
        let n = text.len();
        let at = |i: usize| (i + skip).min(n);
        r.segs.push((runs.first().map_or(n, |x| at(x.begin)), None));
        for (i, x) in runs.iter().enumerate() {
            let end = runs.get(i + 1).map_or(n, |y| at(y.begin));
            r.segs.push((end.saturating_sub(at(x.begin)), Some(x.font.clone()).filter(|f| !f.is_own())));
        }
        r.join();
        r
    }
    /// A text of another program, with what it says of each part on top of the letters of the cell.
    pub fn with_pieces(text: &str, v: &[(usize, Piece)], base: Arc<RunFont>) -> Rich {
        let mut r = Rich::new(text, base);
        for (k, (a, p)) in v.iter().enumerate() {
            let b = v.get(k + 1).map_or(text.len(), |x| x.0);
            let ops = p.ops();
            if *a < b && !ops.is_empty() && text.is_char_boundary(*a) && text.is_char_boundary(b) {
                r.format(*a, b, &ops);
            }
        }
        r.pending = None;
        r
    }
    fn join(&mut self) {
        let base = self.base.clone();
        let mut v: Vec<Seg> = Vec::with_capacity(self.segs.len());
        for (n, f) in self.segs.drain(..).filter(|s| s.0 > 0) {
            let f = f.filter(|f| !f.looks_like(&base));
            match v.last_mut() {
                Some(u) if match (&u.1, &f) {
                    (None, None) => true,
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.looks_like(b),
                    _ => false,
                } => u.0 += n,
                _ => v.push((n, f)),
            }
        }
        self.segs = v;
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Every letter is as the cell says.
    pub fn is_plain(&self) -> bool {
        self.segs.iter().all(|s| s.1.is_none())
    }
    /// The parts: where each starts and ends, and its letters.
    pub fn parts(&self) -> impl Iterator<Item = (usize, usize, &Font)> {
        let mut at = 0;
        self.segs.iter().map(move |s| {
            at += s.0;
            (at - s.0, at, &s.1.as_ref().unwrap_or(&self.base).font)
        })
    }
    /// The seg where a place is cut, splitting it if need be.
    fn cut(&mut self, i: usize) -> usize {
        let mut at = 0;
        for k in 0..self.segs.len() {
            if i == at {
                return k;
            }
            let n = self.segs[k].0;
            if i < at + n {
                let rest = (at + n - i, self.segs[k].1.clone());
                self.segs[k].0 = i - at;
                self.segs.insert(k + 1, rest);
                return k + 1;
            }
            at += n;
        }
        self.segs.len()
    }
    /// Letters of the character that holds byte `i`.
    fn font_of(&self, i: usize) -> Option<Arc<RunFont>> {
        let mut at = 0;
        for s in &self.segs {
            at += s.0;
            if i < at {
                return s.1.clone();
            }
        }
        self.segs.last().and_then(|s| s.1.clone())
    }
    /// Letters of what would be typed over `a..b`.
    fn heir(&self, a: usize, b: usize) -> Option<Arc<RunFont>> {
        match &self.pending {
            Some((i, f)) if *i == a && a == b => f.clone(),
            _ if a < b || a == 0 => self.font_of(a),
            _ => self.font_of(a - 1),
        }
    }
    /// How the letters of a selection are (its first), or those that would be typed at a place.
    pub fn font_at(&self, a: usize, b: usize) -> Font {
        self.heir(a, b).map_or_else(|| self.base.font.clone(), |f| f.font.clone())
    }
    /// Puts other text in place of `a..b`, with those letters or the ones it takes the place of.
    pub fn splice(&mut self, a: usize, b: usize, s: &str) {
        if self.text.get(a..b).is_none() {
            return;
        }
        let f = self.heir(a, b);
        self.text.replace_range(a..b, s);
        let (i, j) = (self.cut(a), self.cut(b));
        self.segs.splice(i..j, [(s.len(), f)]);
        self.pending = None;
        self.join();
    }
    /// The same with the format another text brings.
    pub fn splice_rich(&mut self, a: usize, b: usize, r: &Rich) {
        if self.text.get(a..b).is_none() {
            return;
        }
        self.text.replace_range(a..b, &r.text);
        let (i, j) = (self.cut(a), self.cut(b));
        self.segs.splice(i..j, r.segs.iter().map(|s| (s.0, Some(s.1.clone().unwrap_or_else(|| r.base.clone())))));
        self.pending = None;
        self.join();
    }
    /// A part of the text.
    pub fn slice(&self, a: usize, b: usize) -> Rich {
        let mut r = self.clone();
        let (i, j) = (r.cut(a), r.cut(b));
        r.segs = r.segs[i..j.max(i)].to_vec();
        r.text = self.text.get(a..b).unwrap_or("").into();
        r.pending = None;
        r
    }
    /// Takes the text as it is now, with the cursor at `cur`: what is new has the letters around it.
    pub fn follow(&mut self, now: &str, cur: usize) {
        if self.text == now {
            if self.pending.as_ref().is_some_and(|p| p.0 != cur) {
                self.pending = None;
            }
            return;
        }
        let common = |x: &[u8], y: &[u8]| x.iter().zip(y).take_while(|(a, b)| a == b).count();
        let (old, new) = (self.text.as_bytes(), now.as_bytes());
        // What follows the cursor has just been left as it was; otherwise, whatever ends the same.
        let tail = now.get(cur..).filter(|t| self.text.ends_with(t)).map(str::len);
        let mut tail = tail.unwrap_or_else(|| old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count());
        while !now.is_char_boundary(new.len() - tail) || !self.text.is_char_boundary(old.len() - tail) {
            tail -= 1;
        }
        let mut a = common(&old[..old.len() - tail], &new[..new.len() - tail]);
        while !now.is_char_boundary(a) || !self.text.is_char_boundary(a) {
            a -= 1;
        }
        let (b, s) = (old.len() - tail, &now[a..new.len() - tail]);
        self.splice(a, b, s);
    }
    /// Changes the letters of `a..b`; with nothing there, those of what is typed next.
    pub fn format(&mut self, a: usize, b: usize, what: &[Restyle]) {
        let base = self.base.clone();
        let changed = |f: &Option<Arc<RunFont>>| {
            let mut f = f.clone();
            for x in what {
                if *x == Restyle::Clear {
                    f = None;
                } else {
                    let mut n = (**f.as_ref().unwrap_or(&base)).clone();
                    n.change(x);
                    f = Some(Arc::new(n));
                }
            }
            f
        };
        if a >= b {
            self.pending = Some((a, changed(&self.heir(a, a))));
            return;
        }
        let (i, j) = (self.cut(a), self.cut(b));
        // Runs with the same letters go on sharing them.
        let mut done: Vec<(Option<Arc<RunFont>>, Option<Arc<RunFont>>)> = vec![];
        for s in &mut self.segs[i..j] {
            let same = |x: &Option<Arc<RunFont>>| match (x, &s.1) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            };
            let n = match done.iter().find(|x| same(&x.0)) {
                Some(x) => x.1.clone(),
                None => {
                    let n = changed(&s.1);
                    done.push((s.1.clone(), n.clone()));
                    n
                }
            };
            s.1 = n;
        }
        self.join();
    }
    /// The runs to be kept, for the last `len` bytes of the text.
    fn runs(&self, len: usize) -> Vec<Run> {
        let skip = self.text.len() - len.min(self.text.len());
        let own = Arc::new(RunFont::own());
        let mut v: Vec<Run> = vec![];
        let mut at = 0;
        for s in &self.segs {
            at += s.0;
            if at > skip {
                let begin = (at - s.0).max(skip) - skip;
                v.push(Run { begin, font: s.1.clone().unwrap_or_else(|| own.clone()) });
            }
        }
        if v.iter().all(|r| r.font.is_own()) { vec![] } else { v }
    }
    /// The same letters from end to end, other than the cell's: a format of the whole cell.
    fn uniform(&self) -> Option<&RunFont> {
        match &self.segs[..] {
            [(_, Some(f))] if f.extras().next().is_none() => Some(f),
            _ => None,
        }
    }
    /// The text as a page that other programs understand.
    pub fn html(&self) -> String {
        let body: String = self.parts().map(|(a, b, f)| html_part(&self.text[a..b], f)).collect();
        format!("{}{body}<!--EndFragment--></body></html>", page_head())
    }
}

/// How a page of ours begins: it says which font is that of a cell where nobody chose one.
pub(crate) fn page_head() -> String {
    let f = Font::default();
    format!("<html><head><meta charset=\"utf-8\"><meta name=\"generator\" content=\"RustyOffice\"><meta name=\"rusty-font\" content=\"{};{}\"></head><body><!--StartFragment-->", f.size, escape(&f.name))
}
/// The text of a cell with runs, in HTML.
pub(crate) fn runs_html(text: &str, runs: &[Run], cell: &Font) -> String {
    let begin = runs.first().map_or(text.len(), |r| r.begin);
    let mut o = text.get(..begin).filter(|s| !s.is_empty()).map(|s| html_part(s, cell)).unwrap_or_default();
    for (i, r) in runs.iter().enumerate() {
        let end = runs.get(i + 1).map_or(text.len(), |x| x.begin);
        if let Some(s) = text.get(r.begin..end).filter(|s| !s.is_empty()) {
            o += &html_part(s, if r.font.is_own() { cell } else { &r.font });
        }
    }
    o
}

/// Some letters in HTML: tags that every program reads, and the size in CSS.
pub(crate) fn html_part(s: &str, f: &Font) -> String {
    let mut o = format!("<font face=\"{}\"", escape(&f.name));
    if let Some(c) = f.color {
        let _ = write!(o, " color=\"#{:06X}\"", c & 0xFFFFFF);
    }
    let _ = write!(o, " style=\"font-size:{}pt\">", (f.size * 10.).round() / 10.);
    let tags: Vec<&str> = [(f.bold, "b"), (f.italic, "i"), (f.underline, "u"), (f.strike, "s"), (f.position > 0, "sup"), (f.position < 0, "sub")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
    for t in &tags {
        let _ = write!(o, "<{t}>");
    }
    o += &crate::clip_table::escape(s).replace('\n', "<br>");
    for t in tags.iter().rev() {
        let _ = write!(o, "</{t}>");
    }
    o + "</font>"
}

/// What is written in a cell.
#[derive(Clone, Debug)]
pub enum Typed {
    Plain(String),
    Rich(Rich),
}
impl From<&str> for Typed {
    fn from(t: &str) -> Typed {
        Typed::Plain(t.into())
    }
}
impl Typed {
    fn text(&self) -> &str {
        match self {
            Typed::Plain(t) => t,
            Typed::Rich(r) => &r.text,
        }
    }
}

/// Letters read from another program: what it says of them, and nothing else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    /// Bold, italic, underlined and struck.
    pub marks: [Option<bool>; 4],
    pub color: Option<u32>,
    pub font: Option<String>,
    pub size: Option<f32>,
    pub position: Option<i8>,
}
impl Piece {
    fn ops(&self) -> Vec<Restyle> {
        let mut v = vec![];
        for (m, f) in self.marks.iter().zip([Restyle::Bold, Restyle::Italic, Restyle::Underline, Restyle::Strike]) {
            v.extend(m.map(f));
        }
        v.extend(self.color.map(|c| Restyle::Color(Some(c).filter(|c| *c != 0))));
        v.extend(self.font.clone().map(Restyle::Font));
        v.extend(self.size.filter(|s| (1. ..=409.).contains(s)).map(Restyle::Size));
        v.extend(self.position.map(Restyle::Position));
        v
    }
}
/// Leaves out what all the pieces say the same: it is of the whole cell.
pub(crate) fn only_partial(v: &mut [(usize, Piece)]) {
    let Some(a) = v.first().map(|x| x.1.clone()) else { return };
    for k in 0..4 {
        if v.iter().all(|x| x.1.marks[k].unwrap_or(false) == a.marks[k].unwrap_or(false)) {
            v.iter_mut().for_each(|x| x.1.marks[k] = None);
        }
    }
    if v.iter().all(|x| x.1.color.unwrap_or(0) == a.color.unwrap_or(0)) {
        v.iter_mut().for_each(|x| x.1.color = None);
    }
    if v.iter().all(|x| x.1.font == a.font) {
        v.iter_mut().for_each(|x| x.1.font = None);
    }
    if v.iter().all(|x| x.1.size == a.size) {
        v.iter_mut().for_each(|x| x.1.size = None);
    }
    if v.iter().all(|x| x.1.position.unwrap_or(0) == a.position.unwrap_or(0)) {
        v.iter_mut().for_each(|x| x.1.position = None);
    }
}

/// The text a cell with runs is left with when its whole format changes.
pub(crate) enum After {
    Plain(String),
    Shared(u64),
}
/// Cells with runs whose format is being changed whole, by sheet, row and column.
pub(crate) type Restyled = HashMap<(usize, u32, u32), After>;

impl Editor {
    /// The letters of a cell, with what its styles say of them that is not understood.
    pub fn cell_letters(&mut self, l: &Workbook, i: usize, f: u32, c: u32) -> R<Arc<RunFont>> {
        let style = l.sheets[i].style(f, c);
        self.letters_of(l, style)
    }
    pub(crate) fn letters_of(&mut self, l: &Workbook, style: u16) -> R<Arc<RunFont>> {
        let items = self.table_styles()?.font_items(style);
        Ok(Arc::new(RunFont::of_cell(l.styles.font(l.styles.style(style)).clone(), items)))
    }
    /// Text of a cell to edit it with its format, when it has several.
    pub fn rich(&mut self, l: &Workbook, i: usize, f: u32, c: u32, shown: &str) -> Option<Rich> {
        let h = &l.sheets[i];
        let x = h.cell(f, c).filter(|x| !x.formula)?;
        let (runs, raw) = (l.rich_runs(x)?, l.raw(h, x));
        let skip = shown.strip_suffix(raw)?.len();
        let base = self.cell_letters(l, i, f, c).ok()?;
        Some(Rich::with_runs(shown, runs, skip, base))
    }
    /// What a cell holds with that text and format, and the format of the cell if it changes.
    pub(crate) fn rich_content(&mut self, l: &mut Workbook, style: u16, x: Content, r: &Rich) -> R<(Content, Option<u16>)> {
        if r.is_plain() || x.formula.is_some() || self.is_csv() {
            return Ok((x, None));
        }
        if let Some(f) = r.uniform() {
            let mut s = style;
            for k in f.changes(&l.styles.font(l.styles.style(style)).clone()) {
                s = self.derive(l, s, &k)?;
            }
            return Ok((x, Some(s)));
        }
        // Numbers and dates have no parts.
        let Value::Txt(t) = &x.value else { return Ok((x, None)) };
        if t.is_empty() || !r.text.ends_with(t.as_str()) {
            return Ok((x, None));
        }
        let runs = r.runs(t.len());
        if runs.is_empty() {
            return Ok((x, None));
        }
        let shared = Arc::make_mut(&mut l.texts).add(t, runs);
        Ok((Content { shared, ..x }, None))
    }
    /// Writes texts as if the user typed them, some of them with several formats.
    pub fn write_rich(&mut self, l: &mut Workbook, i: usize, v: Vec<(u32, u32, Typed)>) -> R<()> {
        let plain: Vec<(u32, u32, String)> = v.iter().map(|x| (x.0, x.1, x.2.text().to_string())).collect();
        if v.iter().all(|x| matches!(x.2, Typed::Plain(_))) {
            return self.write(l, i, plain);
        }
        self.name_books(l, plain.iter().map(|x| &*x.2))?;
        if let Some(r) = self.write_in_tables(l, i, &plain) {
            return r;
        }
        let Some(focus) = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))) else { return Ok(()) };
        let mut o = vec![];
        for (f, c, r) in v {
            let (x, format) = self.read(l, i, f, c, r.text())?;
            let style = l.sheets[i].style(f, c);
            let mut e = format.map(|k| self.derive(l, style, &Restyle::Format(k.into()))).transpose()?;
            if let Typed::Rich(r) = &r {
                if r.names_theme() {
                    self.with_theme()?;
                }
            }
            let (x, s) = match &r {
                Typed::Rich(r) => self.rich_content(l, style, x, r)?,
                Typed::Plain(_) => (x, None),
            };
            e = s.or(e);
            o.push((f, c, Some(x), e));
        }
        let rows = o.iter().map(|x| x.0).collect();
        self.change(l, i, o, focus)?;
        self.heights(l, i, rows);
        Ok(())
    }
    /// Writes a correction of the text of a cell, which keeps the format of its letters.
    pub fn correct(&mut self, l: &mut Workbook, i: usize, f: u32, c: u32, text: String) -> R<()> {
        let shown = l.edit_text(&l.sheets[i], f, c);
        let x = match self.rich(l, i, f, c, &shown) {
            Some(mut r) => {
                r.follow(&text, usize::MAX);
                Typed::Rich(r)
            }
            None => Typed::Plain(text),
        };
        self.write_rich(l, i, vec![(f, c, x)])
    }
    /// The text of a cell with other pieces in place of some of its own, each with the letters it
    /// takes the place of. `None` if the cell has a single format.
    pub fn rich_replaced(&mut self, l: &Workbook, i: usize, f: u32, c: u32, shown: &str, v: &[(usize, usize, String)]) -> Option<Rich> {
        let mut r = self.rich(l, i, f, c, shown)?;
        for (a, b, s) in v.iter().rev() {
            r.splice(*a, *b, s);
        }
        Some(r)
    }
    /// Notes how the cells with runs of `v` are left by a change of their whole format, for when
    /// it is made.
    pub(crate) fn restyle_runs(&mut self, l: &mut Workbook, i: usize, v: &[Range], what: &dyn Fn(usize, u32, u32) -> Vec<Restyle>) {
        self.restyled.clear();
        if l.texts.rich_runs.is_empty() {
            return;
        }
        let h = l.sheets[i].clone();
        // Cells with the same text and change share the result.
        let mut memo: HashMap<(u64, u16, String), Option<u64>> = HashMap::new();
        for (k, r) in v.iter().enumerate() {
            for (f, x) in h.in_range(*r).filter(|(f, x)| x.kind == Kind::SharedStr && !x.formula && !h.filtered(*f)) {
                let c = x.col as u32;
                let place = (i, f, c);
                let datum = match self.restyled.get(&place) {
                    Some(After::Plain(_)) => continue,
                    Some(After::Shared(n)) => *n,
                    None => x.datum,
                };
                let Some(runs) = l.texts.rich_runs.get(&(datum as u32)) else { continue };
                let mut ops: Vec<Restyle> = what(k, f, c).into_iter().filter(is_of_letters).collect();
                ops.retain(|o| !matches!(o, Restyle::NamedStyle(n) if self.table_styles().is_ok_and(|t| !t.has_letters(*n))));
                if ops.is_empty() {
                    continue;
                }
                let key = (datum, x.style, format!("{ops:?}"));
                let text = l.raw(&h, x);
                let new = match memo.get(&key) {
                    Some(n) => *n,
                    None => {
                        let runs = restyled_runs(runs, l.styles.font(l.styles.style(x.style)), text, &ops);
                        let text = text.to_string();
                        let n = runs.and_then(|r| Arc::make_mut(&mut l.texts).add(&text, r));
                        memo.insert(key, n);
                        n
                    }
                };
                let after = new.map_or_else(|| After::Plain(l.raw(&h, x).into()), After::Shared);
                self.restyled.insert(place, after);
            }
        }
    }
}

fn is_of_letters(r: &Restyle) -> bool {
    use Restyle::*;
    matches!(r, Bold(_) | Italic(_) | Underline(_) | Strike(_) | Size(_) | Grow(_) | Font(_) | Color(_) | Position(_) | Clear | NamedStyle(_))
}
/// The runs after a change of the whole cell; `None` if a single format is left.
fn restyled_runs(runs: &[Run], cell: &Font, text: &str, ops: &[Restyle]) -> Option<Vec<Run>> {
    if ops.iter().any(|o| matches!(o, Restyle::Clear | Restyle::NamedStyle(_))) {
        return None;
    }
    let mut base = RunFont::of_cell(cell.clone(), vec![]);
    let v: Vec<Run> = runs
        .iter()
        .map(|r| {
            if r.font.is_own() {
                return r.clone();
            }
            let mut f = (*r.font).clone();
            ops.iter().for_each(|o| f.change(o));
            Run { begin: r.begin, font: Arc::new(f) }
        })
        .collect();
    ops.iter().for_each(|o| base.change(o));
    let r = Rich::with_runs(text, &v, 0, Arc::new(base));
    Some(r.runs(text.len())).filter(|v| !v.is_empty())
}
/// The runs over a text with the same number of characters, which may take other bytes. `None` if
/// it is not possible to know where each one goes.
fn moved_runs(runs: &[Run], old: &str, new: &str) -> Option<Vec<Run>> {
    if old.chars().count() != new.chars().count() {
        return None;
    }
    let mut places = old.char_indices().map(|x| x.0).zip(new.char_indices().map(|x| x.0)).chain([(old.len(), new.len())]);
    runs.iter().map(|r| places.find(|p| p.0 >= r.begin).map(|p| Run { begin: p.1, font: r.font.clone() })).collect()
}
impl Workbook {
    /// Keeps the runs of a cell for its text once changed letter by letter (its case). `None` if
    /// they do not fit it.
    pub(crate) fn same_runs_for(&mut self, d: u64, new: &str) -> Option<u64> {
        let runs = moved_runs(self.texts.rich_runs.get(&(d as u32))?, self.texts.get(d as usize), new)?;
        Arc::make_mut(&mut self.texts).add(new, runs)
    }
    /// Brings a text with runs of another workbook; its colours stop depending on that theme.
    pub(crate) fn bring_rich(&mut self, from: &Workbook, d: u64) -> Option<u64> {
        let runs = without_theme(from.texts.rich_runs.get(&(d as u32))?);
        Arc::make_mut(&mut self.texts).add(from.texts.get(d as usize), runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;

    fn book() -> (Workbook, Editor) {
        let b = crate::blank::template("Hoja1").write().unwrap();
        open(&b)
    }
    fn open(b: &[u8]) -> (Workbook, Editor) {
        (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
    }
    fn typed(l: &Workbook, e: &mut Editor, t: &str) -> Rich {
        Rich::new(t, e.cell_letters(l, 0, 0, 0).unwrap())
    }
    /// `texto` in bold, `^` superscript, `*` red: each part with the marks of its letters.
    fn seen(l: &Workbook, f: u32, c: u32) -> String {
        let h = &l.sheets[0];
        let x = h.cell(f, c).unwrap();
        let t = l.raw(h, x);
        let Some(r) = l.rich_runs(x) else { return t.into() };
        let mut o = t[..r[0].begin].to_string();
        for (i, k) in r.iter().enumerate() {
            let s = &t[k.begin..r.get(i + 1).map_or(t.len(), |x| x.begin)];
            let marks: String = [(k.font.bold, 'b'), (k.font.italic, 'i'), (k.font.underline, 'u'), (k.font.position > 0, '^'), (k.font.color == Some(0xFF0000), 'r')].iter().filter(|m| m.0).map(|m| m.1).collect();
            o += &if marks.is_empty() { s.to_string() } else { format!("[{marks}:{s}]") };
        }
        o
    }

    #[test]
    fn typing_follows_the_letters_around() {
        let (l, mut e) = book();
        let mut r = typed(&l, &mut e, "uno dos tres");
        r.format(4, 7, &[Restyle::Bold(true)]);
        let marks = |r: &Rich| r.parts().map(|p| format!("{}{}", if p.2.bold { "*" } else { "" }, &r.text()[p.0..p.1])).collect::<Vec<_>>().join("|");
        assert_eq!(marks(&r), "uno |*dos| tres");
        // After a bold letter, bold; the cursor tells which of the equal letters is new.
        r.follow("uno doss tres", 8);
        assert_eq!(marks(&r), "uno |*doss| tres");
        r.follow("uno doss  tres", 10);
        assert_eq!(marks(&r), "uno |*doss|  tres");
        // Chosen with nothing selected.
        r.format(0, 0, &[Restyle::Bold(true)]);
        assert!(r.font_at(0, 0).bold);
        r.follow("ñuno doss  tres", 2);
        assert_eq!(marks(&r), "*ñ|uno |*doss|  tres");
        // Over a selection, those of its first letter; and what is deleted joins the rest.
        r.follow("ñuno X  tres", 7);
        assert_eq!(marks(&r), "*ñ|uno |*X|  tres");
        r.follow("ñuno   tres", 6);
        assert_eq!(marks(&r), "*ñ|uno   tres");
        r.format(0, 2, &[Restyle::Clear]);
        assert!(r.is_plain());
        r.follow("", 0);
        r.follow("a", 1);
        assert_eq!(marks(&r), "a");
    }

    #[test]
    fn written_kept_and_undone() {
        let (mut l, mut e) = book();
        let mut r = typed(&l, &mut e, "H2O & <más>_x0041_");
        r.format(1, 2, &[Restyle::Position(1)]);
        r.format(4, 5, &[Restyle::Bold(true), Restyle::Color(Some(0xFF0000))]);
        e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r.clone()))]).unwrap();
        let want = "H[^:2]O [br:&] <más>_x0041_";
        assert_eq!(seen(&l, 0, 0), want);
        let b = e.bytes(&l).unwrap();
        let (l2, mut e2) = open(&b);
        assert_eq!(seen(&l2, 0, 0), want);
        assert_eq!(e2.rich(&l2, 0, 0, 0, "H2O & <más>_x0041_").unwrap().runs(19).len(), 5);
        // Saving again without touching it leaves the same.
        let b = e.bytes(&l).unwrap();
        assert_eq!(seen(&open(&b).0, 0, 0), want);
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].cell(0, 0).is_none());
        e.undo(&mut l, true).unwrap();
        assert_eq!(seen(&l, 0, 0), want);
        // All with one format is a format of the cell.
        let mut r = typed(&l, &mut e, "todo");
        r.format(0, 4, &[Restyle::Italic(true)]);
        e.write_rich(&mut l, 0, vec![(1, 0, Typed::Rich(r))]).unwrap();
        assert_eq!(seen(&l, 1, 0), "todo");
        assert!(l.styles.font(l.styles.style(l.sheets[0].style(1, 0))).italic);
        // A number has no parts, and an apostrophe is not of the text.
        let mut r = typed(&l, &mut e, "123");
        r.format(0, 1, &[Restyle::Bold(true)]);
        e.write_rich(&mut l, 0, vec![(2, 0, Typed::Rich(r))]).unwrap();
        assert_eq!(l.sheets[0].cell(2, 0).unwrap().kind, Kind::Num);
        let mut r = typed(&l, &mut e, "'123");
        r.format(1, 2, &[Restyle::Bold(true)]);
        e.write_rich(&mut l, 0, vec![(3, 0, Typed::Rich(r))]).unwrap();
        assert_eq!(seen(&l, 3, 0), "[b:1]23");
        let r = e.rich(&l, 0, 3, 0, "'123").unwrap();
        assert_eq!(r.parts().map(|p| (p.0, p.1, p.2.bold)).collect::<Vec<_>>(), [(0, 1, false), (1, 2, true), (2, 4, false)]);
    }

    #[test]
    fn whole_cell_formats_copies_and_replacements() {
        let (mut l, mut e) = book();
        let mut r = typed(&l, &mut e, "uno dos uno");
        r.format(0, 3, &[Restyle::Bold(true), Restyle::Color(Some(0xFF0000))]);
        e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r))]).unwrap();
        let a1 = Range::single(0, 0);
        // Pasted and sorted, it goes with its cell.
        let c = Editor::copy(&l, 0, a1, String::new(), false);
        e.paste(&mut l, 0, Range::single(2, 2), &c, false).unwrap();
        assert_eq!(seen(&l, 2, 2), "[br:uno] dos uno");
        // A property of the whole cell takes the place of the one of its parts.
        e.style(&mut l, 0, a1, &|_, _| vec![Restyle::Bold(true)]).unwrap();
        assert_eq!(seen(&l, 0, 0), "[br:uno] dos uno");
        e.style_many(&mut l, 0, &[a1, Range::single(2, 2)], &|_, _, _| vec![Restyle::Color(None)]).unwrap();
        assert_eq!((seen(&l, 0, 0), seen(&l, 2, 2)), ("uno dos uno".into(), "[b:uno] dos uno".into()));
        e.undo(&mut l, false).unwrap();
        assert_eq!(seen(&l, 0, 0), "[br:uno] dos uno");
        // The whole column too.
        e.style(&mut l, 0, Range { f0: 0, f1: crate::MAX_ROWS - 1, c0: 0, c1: 0 }, &|_, _| vec![Restyle::Italic(true)]).unwrap();
        assert_eq!(seen(&l, 0, 0), "[bir:uno] dos uno");
        let v = [(0, 3, "tres".to_string()), (8, 11, "tres".to_string())];
        let r = e.rich_replaced(&l, 0, 0, 0, "uno dos uno", &v).unwrap();
        e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r))]).unwrap();
        assert_eq!(seen(&l, 0, 0), "[bir:tres] dos tres");
        e.change_texts(&mut l, 0, &[a1], &|t| t.to_uppercase()).unwrap();
        assert_eq!(seen(&l, 0, 0), "[bir:TRES] DOS TRES");
        let back = open(&e.bytes(&l).unwrap()).0;
        assert_eq!(seen(&back, 0, 0), "[bir:TRES] DOS TRES");
        e.style(&mut l, 0, a1, &|_, _| vec![Restyle::Clear]).unwrap();
        assert_eq!(seen(&l, 0, 0), "TRES DOS TRES");
    }

    #[test]
    fn an_equation_of_another_program_is_what_is_seen_of_it() {
        let h = "<body><!--StartFragment-->See <!--[if gte msEquation 12]><m:oMath><m:f><m:num><m:r>a</m:r></m:num></m:f></m:oMath><![endif]--><![if !msEquation]>(a)/(b)<![endif]> <b>end</b><!--EndFragment--></body>";
        let plain = "<body><!--StartFragment-->See (a)/(b) <b>end</b><!--EndFragment--></body>";
        assert_eq!(crate::clip_table::read_fragment(h).unwrap(), crate::clip_table::read_fragment(plain).unwrap());
    }
    #[test]
    fn to_and_from_html() {
        use crate::clip_table::{read_fragment, read_html, Table};
        let (mut l, mut e) = book();
        let mut r = typed(&l, &mut e, "uno dos\ntres");
        r.format(0, 3, &[Restyle::Bold(true), Restyle::Color(Some(0xFF0000))]);
        r.format(6, 9, &[Restyle::Position(1), Restyle::Size(20.)]);
        e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r))]).unwrap();
        let want = seen(&l, 0, 0);
        assert_eq!(want, "[br:uno] do[^:s\nt]res");
        let h = Table::copy(&l, &l.sheets[0], Range::single(0, 0)).html();
        assert!(h.contains("<b>uno</b></font>") && h.contains("<sup>s<br>t</sup>"), "{h}");
        e.paste_table(&mut l, 0, (4, 0), &read_html(&h).unwrap(), true).unwrap();
        assert_eq!(seen(&l, 4, 0), want);
        let x = *l.sheets[0].cell(4, 0).unwrap();
        assert_eq!(l.rich_runs(&x).unwrap()[2].font.size, 20.);
        // As the programs of others write it.
        let h = "<table><tr><td>a <b>b <i>c</i></b><span style='color:#f00;font-weight:700'> d</span></td><td><b>todo</b></td><td style='font-weight:bold'>x <span style='font-weight:normal'>y</span></td></tr></table>";
        e.paste_table(&mut l, 0, (6, 0), &read_html(h).unwrap(), true).unwrap();
        assert_eq!((seen(&l, 6, 0), seen(&l, 6, 1)), ("a [b:b ][bi:c][br: d]".into(), "todo".into()));
        assert_eq!(seen(&l, 6, 2), "x y");
        assert!(l.styles.font(l.styles.style(l.sheets[0].style(6, 2))).bold);
        assert!(!l.rich_runs(l.sheets[0].cell(6, 2).unwrap()).unwrap()[1].font.bold);
        let (t, v) = read_fragment("<meta charset='utf-8'><p>H<sub>2</sub>O</p>").unwrap();
        assert_eq!((t.as_str(), v.len()), ("H2O", 3));
        let (t, v) = read_fragment("<body><!--StartFragment--><b> toda </b><!--EndFragment--></body>").unwrap();
        assert_eq!((t.as_str(), v.len(), v[0].1.marks[0]), (" toda ", 1, Some(true)));
        assert!(read_fragment("<table><tr><td>a</td></tr></table>").is_none());
        // Without formats, only the text.
        e.paste_table(&mut l, 0, (8, 0), &read_html(h).unwrap(), false).unwrap();
        assert_eq!(seen(&l, 8, 0), "a b c d");
    }

    #[test]
    fn what_is_not_understood_stays() {
        let (mut l, mut e) = book();
        let r = typed(&l, &mut e, "x");
        e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r))]).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let s = s.replace("<is><t xml:space=\"preserve\">x</t></is>", "<is><r><t>ab</t></r><r><rPr><b/><outline/><u val=\"double\"/><sz val=\"14\"/><color theme=\"4\" tint=\"0.5\"/><rFont val=\"Arial\"/><family val=\"2\"/></rPr><t>cde</t></r></is>");
        assert!(s.contains("outline"));
        q.set("xl/worksheets/sheet1.xml", s.into_bytes());
        let (mut l, mut e) = open(&q.write().unwrap());
        let mut r = e.rich(&l, 0, 0, 0, "abcde").unwrap();
        r.format(3, 4, &[Restyle::Italic(true)]);
        e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r))]).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert_eq!(s.matches("<outline/><u val=\"double\"/><sz val=\"14\"/><color theme=\"4\" tint=\"0.5\"/><rFont val=\"Arial\"/><family val=\"2\"/>").count(), 3, "{s}");
        assert_eq!(s.matches("<i/>").count(), 1);
    }
}

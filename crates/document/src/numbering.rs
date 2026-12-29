//! Numbered and bulleted lists.
use crate::number_words::in_words;
use crate::Align;
use ooxml::xml::Node;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct Level {
    pub(crate) start: i64,
    pub(crate) format: String,
    pub(crate) text: String,
    pub align: Align,
    pub tab: bool,
    pub space: bool,
    pub ppr: Option<Node>,
    pub rpr: Option<Node>,
    pub style: Option<String>,
    pub(crate) legal: bool,
    /// Its bullet is one of `Numbering::pictures`.
    pub(crate) picture: Option<i64>,
}
/// The lists of a document: their levels and the count so far.
#[derive(Clone, Debug, Default)]
pub struct Numbering {
    abstract_nums: HashMap<i64, HashMap<usize, Level>>,
    linked: HashMap<i64, String>,
    nums: HashMap<i64, (i64, HashMap<usize, (Option<i64>, Option<Level>)>)>,
    counts: HashMap<i64, [Option<i64>; 9]>,
    started: HashSet<(i64, usize)>,
    /// Those of the bullets: their relationship, and how wide they are for each point of height.
    pub(crate) pictures: HashMap<i64, (String, f32)>,
}

/// Longest level text kept, in characters: Word's are a few placeholders and punctuation. A
/// marker is laid out as one unbreakable word, which a huge one turns into a hang.
const MAX_LEVEL_TEXT: usize = 255;

/// Pictures of bullets that are looked at.
const MAX_PICTURES: usize = 1000;

/// The picture of a `w:numPicBullet`, in VML or in DrawingML.
fn bullet(b: &Node) -> Option<(String, f32)> {
    fn find<'n>(n: &'n Node, is: &dyn Fn(&Node) -> bool, deep: u8) -> Option<&'n Node> {
        n.children.iter().find_map(|x| if is(x) { Some(x) } else { find(x, is, deep.checked_sub(1)?) })
    }
    let id = find(b, &|x| x.is("imagedata"), 8).and_then(|i| i.rel("id")).or_else(|| find(b, &|x| x.is("blip"), 8)?.rel("embed"))?;
    let size = match find(b, &|x| x.is("extent"), 8) {
        Some(e) => e.num::<f32>("cx").zip(e.num::<f32>("cy")),
        None => find(b, &|x| x.attr("style").is_some_and(|s| s.contains("height")), 8).and_then(|s| {
            let s = crate::reader::VmlStyle::from_node(s);
            s.length("width").zip(s.length("height"))
        }),
    };
    // One that says it is a hair or a banner is as wide as tall.
    let shape = size.map(|(w, h)| w / h).filter(|s| (0.1..=10.).contains(s)).unwrap_or(1.);
    Some((id.into(), shape))
}

fn level(n: &Node) -> Level {
    let v = |k: &str| n.child(k).and_then(|x| x.attr("val"));
    // One without a name goes apart, with another for those that do not know it.
    let other = n.child("AlternateContent");
    let zeros = other.and_then(|x| x.child("Choice")?.child("numFmt")).or(n.child("numFmt")).and_then(|x| x.attr("format")).filter(|f| ooxml::word_fields::zeros(f).is_some());
    let fallback = || other?.child("Fallback")?.child("numFmt")?.attr("val");
    Level {
        start: v("start").and_then(|s| s.parse().ok()).unwrap_or(0),
        format: zeros.or(v("numFmt")).or_else(fallback).unwrap_or("decimal").into(),
        text: v("lvlText").unwrap_or("").chars().take(MAX_LEVEL_TEXT).collect(),
        align: match v("lvlJc") {
            Some("right" | "end") => Align::Right,
            Some("center") => Align::Center,
            _ => Align::Left,
        },
        tab: !matches!(v("suff"), Some("space" | "nothing")),
        space: v("suff") == Some("space"),
        ppr: n.child("pPr").cloned(),
        rpr: n.child("rPr").cloned(),
        style: v("pStyle").map(Into::into),
        legal: n.child("isLgl").is_some_and(|x| x.active()),
        picture: n.child("lvlPicBulletId").and_then(|x| x.num("val")),
    }
}

fn letter(n: i64) -> String {
    // Word repeats the letter: a..z, aa, bb...
    if n < 1 {
        return String::new();
    }
    let c = (b'a' + ((n - 1) % 26) as u8) as char;
    c.to_string().repeat((((n - 1) / 26) + 1).min(20) as usize)
}
fn roman(mut n: i64) -> String {
    if !(1..=3999).contains(&n) {
        return n.to_string();
    }
    let mut s = String::new();
    for (v, t) in [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"),
        (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ] {
        while n >= v {
            s.push_str(t);
            n -= v;
        }
    }
    s
}
pub fn number(n: i64, f: &str) -> String {
    match f {
        "lowerLetter" => letter(n),
        "upperLetter" => letter(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperRoman" => roman(n).to_uppercase(),
        "decimalZero" => format!("{n:02}"),
        "ordinal" => format!("{n}.º"),
        "numberInDash" => format!("- {n} -"),
        "none" => String::new(),
        "chicago" => ["*", "†", "‡", "§"][(n - 1).rem_euclid(4) as usize].repeat(((n - 1) / 4 + 1).clamp(1, 9) as usize),
        f => match ooxml::word_fields::zeros(f) {
            Some(w) => format!("{n:0w$}"),
            None => n.to_string(),
        },
    }
}

/// Symbol and Wingdings symbols in Unicode.
pub fn symbol(c: char) -> char {
    let k = c as u32;
    if !(0xF000..=0xF0FF).contains(&k) {
        return c;
    }
    match k & 0xFF {
        0xB7 | 0x6C | 0x9F => '•',
        0xA7 | 0x6E => '▪',
        0xA8 | 0x6F | 0x71 | 0x72 => '☐',
        0xD8 => '➢',
        0xFC => '✓',
        0xFE => '☑',
        0xFB => '✗',
        0xE0 | 0xE8 => '→',
        0x76 => '❖',
        0x77 | 0x75 => '◆',
        0x2D => '–',
        0x20 => ' ',
        x @ 0x21..=0x7E => x as u8 as char,
        _ => '•',
    }
}

/// The same as `symbol`, of a font whose table may be known: an alpha of Symbol is not an `a`.
pub fn symbol_of(font: &str, c: char) -> char {
    ooxml::symbol_fonts::known(font, c).unwrap_or_else(|| symbol(c))
}
/// How far each list has counted.
type Count = (HashMap<i64, [Option<i64>; 9]>, HashSet<(i64, usize)>);

impl Numbering {
    /// Counts from the beginning, for a text apart from the rest: what there was, for [`Numbering::count_on`].
    pub(crate) fn own_count(&mut self) -> Count {
        (std::mem::take(&mut self.counts), std::mem::take(&mut self.started))
    }
    pub(crate) fn count_on(&mut self, c: Count) {
        (self.counts, self.started) = c;
    }
    pub fn read(n: &Node) -> Numbering {
        let mut s = Numbering::default();
        s.pictures = n.all_items("numPicBullet").take(MAX_PICTURES).filter_map(|b| Some((b.num("numPicBulletId")?, bullet(b)?))).collect();
        for a in n.all_items("abstractNum") {
            let Some(id) = a.num("abstractNumId") else { continue };
            let v = a.all_items("lvl").filter_map(|l| Some((l.num::<usize>("ilvl").filter(|i| *i < 9)?, level(l)))).collect();
            s.abstract_nums.insert(id, v);
            if let Some(e) = a.child("numStyleLink").and_then(|x| x.attr("val")) {
                s.linked.insert(id, e.into());
            }
        }
        for x in n.all_items("num") {
            let (Some(id), Some(a)) = (x.num("numId"), x.child("abstractNumId").and_then(|a| a.num("val"))) else { continue };
            let o = x
                .all_items("lvlOverride")
                .filter_map(|o| {
                    Some((
                        o.num::<usize>("ilvl").filter(|i| *i < 9)?,
                        (o.child("startOverride").and_then(|s| s.num("val")), o.child("lvl").map(level)),
                    ))
                })
                .collect();
            s.nums.insert(id, (a, o));
        }
        s
    }
    /// Follows the links to list styles.
    pub fn link(&mut self, style_num_of: &dyn Fn(&str) -> Option<i64>) {
        for (a, e) in std::mem::take(&mut self.linked) {
            let another = style_num_of(&e).and_then(|n| self.nums.get(&n)).map(|n| n.0);
            if let Some(v) = another.and_then(|o| self.abstract_nums.get(&o)).cloned() {
                self.abstract_nums.insert(a, v);
            }
        }
    }
    pub fn level(&self, num: i64, l: usize) -> Option<&Level> {
        let (a, o) = self.nums.get(&num)?;
        o.get(&l).and_then(|x| x.1.as_ref()).or_else(|| self.abstract_nums.get(a)?.get(&l))
    }
    /// The definition a list takes its levels and its count from, unless it changes a level.
    pub(crate) fn shared(&self, num: i64) -> Option<i64> {
        let (a, o) = self.nums.get(&num)?;
        (self.abstract_nums.contains_key(a) && o.values().all(|x| x.1.is_none())).then_some(*a)
    }
    /// Numbers a list starts again from, by level.
    pub(crate) fn restarts(&self, num: i64) -> [Option<i64>; 9] {
        let mut v = [None; 9];
        for (l, x) in self.nums.get(&num).into_iter().flat_map(|n| &n.1) {
            if let Some(v) = v.get_mut(*l) {
                *v = x.0;
            }
        }
        v
    }
    /// Level the list assigns to a paragraph style.
    pub fn level_for_style(&self, num: i64, style: &str) -> Option<usize> {
        (0..9).find(|l| self.level(num, *l).is_some_and(|n| n.style.as_deref() == Some(style)))
    }
    /// Advances the count and returns the paragraph's marker.
    pub fn next(&mut self, num: i64, l: usize) -> Option<String> {
        self.next_mark(num, l, "").map(|m| m.0)
    }
    /// The same, with where the number itself starts and ends in the marker. `language` is that of
    /// the numbers in words.
    pub fn next_mark(&mut self, num: i64, l: usize, language: &str) -> Option<(String, (u16, u16))> {
        let l = l.min(8);
        let language = if language.is_empty() { ooxml::regional::current().code } else { language };
        let abs = self.nums.get(&num)?.0;
        let forced = self.nums.get(&num)?.1.get(&l).and_then(|o| o.0);
        let start = |s: &Self, i: usize| s.level(num, i).map_or(1, |n| n.start);
        let n0 = start(self, l);
        let mut c = self.counts.get(&abs).copied().unwrap_or([None; 9]);
        if forced.is_some() && self.started.insert((num, l)) {
            c[l] = forced;
        } else {
            c[l] = Some(c[l].map_or(n0, |x| x.saturating_add(1)));
        }
        c[l + 1..].fill(None);
        for (i, x) in c.iter_mut().enumerate().take(l) {
            if x.is_none() {
                *x = Some(start(self, i));
            }
        }
        self.counts.insert(abs, c);
        let nv = self.level(num, l)?;
        if nv.format == "bullet" {
            return Some((nv.text.chars().map(symbol).collect(), (0, 0)));
        }
        if nv.format == "none" && !nv.text.contains('%') {
            return Some((nv.text.clone(), (0, 0)));
        }
        let mut o = String::new();
        let mut at: Option<(usize, usize)> = None;
        let mut it = nv.text.chars().peekable();
        while let Some(ch) = it.next() {
            match it.peek().and_then(|d| d.to_digit(10)) {
                Some(d @ 1..=9) if ch == '%' => {
                    it.next();
                    let i = d as usize - 1;
                    let f = self.level(num, i).map_or("decimal", |n| n.format.as_str());
                    let f = if nv.legal && i < l { "decimal" } else { f };
                    let from = at.map_or(o.len(), |a| a.0);
                    let n = c[i].unwrap_or(1);
                    let words = matches!(f, "ordinalText" | "cardinalText").then(|| in_words(n, f == "ordinalText", language)).flatten();
                    o.push_str(&words.unwrap_or_else(|| number(n, f)));
                    at = Some((from, o.len()));
                }
                _ => o.push(ch),
            }
        }
        let (a, b) = at.unwrap_or_default();
        Some((o, (a.try_into().ok()?, b.try_into().ok()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multilevel() {
        let x = "<n><abstractNum abstractNumId='0'><lvl ilvl='0'><start val='1'/><numFmt val='decimal'/><lvlText val='%1.'/></lvl><lvl ilvl='1'><start val='1'/><numFmt val='lowerLetter'/><lvlText val='%1.%2.'/></lvl></abstractNum><num numId='1'><abstractNumId val='0'/></num><num numId='2'><abstractNumId val='0'/><lvlOverride ilvl='0'><startOverride val='5'/></lvlOverride></num></n>";
        let mut n = Numbering::read(&Node::read(x.as_bytes()).unwrap());
        let mut s = |i, l| n.next(i, l).unwrap();
        assert_eq!([s(1, 0), s(1, 1), s(1, 1), s(1, 0), s(1, 1), s(2, 0), s(2, 0)], ["1.", "1.a.", "1.b.", "2.", "2.a.", "5.", "6."]);
        assert_eq!(n.next(9, 0), None);
    }
    #[test]
    fn in_words_of_the_language_of_the_text() {
        let x = "<n><abstractNum abstractNumId='0'><lvl ilvl='0'><start val='1'/><numFmt val='ordinalText'/><lvlText val='%1.-'/></lvl><lvl ilvl='1'><start val='99'/><numFmt val='cardinalText'/><lvlText val='%2'/></lvl></abstractNum><num numId='1'><abstractNumId val='0'/></num></n>";
        let mut n = Numbering::read(&Node::read(x.as_bytes()).unwrap());
        let mut s = |l, g: &str| n.next_mark(1, l, g).unwrap().0;
        assert_eq!([s(0, "es-ES"), s(0, "es-ES"), s(0, "en-US"), s(0, "ja-JP")], ["Primero.-", "Segundo.-", "Third.-", "4.-"]);
        assert_eq!([s(1, "es-ES"), s(1, "es-ES")], ["Noventa y nueve", "100"]);
    }
    /// Found by the fuzzer: a level text of a megabyte made the marker a single unbreakable
    /// word that the layout took seconds to break, line by line.
    #[test]
    fn huge_level_text_is_cut() {
        for f in ["decimal", "bullet", "none"] {
            let x = format!("<n><abstractNum abstractNumId='0'><lvl ilvl='0'><numFmt val='{f}'/><lvlText val='{}'/></lvl></abstractNum><num numId='1'><abstractNumId val='0'/></num></n>", "1e9 %1".repeat(100_000));
            let mut n = Numbering::read(&Node::read(x.as_bytes()).unwrap());
            assert!(n.next(1, 0).unwrap().chars().count() <= 2 * MAX_LEVEL_TEXT, "{f}");
        }
    }
    #[test]
    fn formats() {
        assert_eq!((number(28, "lowerLetter"), number(1994, "upperRoman"), number(0, "lowerLetter")), ("bb".into(), "MCMXCIV".into(), "".into()));
        number(0, "chicago");
        number(i64::MAX, "lowerLetter");
        assert_eq!(symbol('\u{F0B7}'), '•');
        let all = |f: &str, t: &str| t.chars().map(|c| symbol_of(f, c)).collect::<String>();
        assert_eq!(all("Symbol", "\u{F061}\u{F06D}\u{F057}\u{F0A3}\u{F0B1} a"), "αμΩ≤± a");
        assert_eq!(all("Wingdings", "\u{F04A}\u{F0E0}\u{F0FC}\u{F081}"), "☺→✓①");
    }
}

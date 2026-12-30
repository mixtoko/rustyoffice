//! Fill handle helpers: the lists that continue (weekdays and months, in Spanish and English,
//! full and short, and the other languages of the program), which also serve as custom sort orders, and filling by copying.
use crate::edit::{Content, Editor};
use crate::eval::Value;
use crate::edit::MAX_CELLS;
use ooxml::format;
use std::collections::HashMap;
use crate::cells::Side;
use crate::{functions, Kind, Range, Sheet, Workbook};

/// Lists that the fill handle continues and that sorting can follow.
pub const LISTS: &[&[&str]] = &[
    &["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
    &["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
    &["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    &["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    &["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
    &["mon", "tue", "wed", "thu", "fri", "sat", "sun"],
    &["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"],
    &["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"],
    &["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
    &["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    &["montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag"],
    &["mo", "di", "mi", "do", "fr", "sa", "so"],
    &["januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"],
    &["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"],
    &["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
    &["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"],
    &["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
    &["dilluns", "dimarts", "dimecres", "dijous", "divendres", "dissabte", "diumenge"],
    &["gener", "febrer", "març", "abril", "maig", "juny", "juliol", "agost", "setembre", "octubre", "novembre", "desembre"],
    &["luns", "martes", "mércores", "xoves", "venres", "sábado", "domingo"],
    &["xaneiro", "febreiro", "marzo", "abril", "maio", "xuño", "xullo", "agosto", "setembro", "outubro", "novembro", "decembro"],
    &["astelehena", "asteartea", "asteazkena", "osteguna", "ostirala", "larunbata", "igandea"],
    &["urtarrila", "otsaila", "martxoa", "apirila", "maiatza", "ekaina", "uztaila", "abuztua", "iraila", "urria", "azaroa", "abendua"],
    &["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"],
    &["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    &["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"],
    &["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"],
];

/// The lists of the user, that go after those of the program. Each text, and in lower case.
type Own = Vec<Vec<(String, String)>>;
static OWN: std::sync::RwLock<Option<std::sync::Arc<Own>>> = std::sync::RwLock::new(None);
/// Lists of the user, texts of each one and letters of each text.
pub const MOST: (usize, usize, usize) = (200, 1000, 255);

fn own() -> Option<std::sync::Arc<Own>> {
    OWN.read().unwrap_or_else(|e| e.into_inner()).clone()
}
/// The lists written one in each line, with their texts between commas or semicolons. A list needs two different ones.
fn read_own(text: &str) -> Own {
    let list = |l: &str| {
        let mut v: Vec<(String, String)> = vec![];
        let mut seen = std::collections::HashSet::new();
        for t in l.split([',', ';']).map(str::trim).filter(|t| !t.is_empty() && t.chars().count() <= MOST.2) {
            let low = t.to_lowercase();
            if v.len() < MOST.1 && seen.insert(low.clone()) {
                v.push((t.to_string(), low));
            }
        }
        v
    };
    text.lines().map(list).filter(|v| v.len() > 1).take(MOST.0).collect()
}
/// Whether there is more than is kept.
pub fn over(text: &str) -> bool {
    let texts = |l: &str| l.split([',', ';']).filter(|t| !t.trim().is_empty()).count();
    text.lines().filter(|l| !l.trim().is_empty()).count() > MOST.0 || text.lines().any(|l| texts(l) > MOST.1 || l.split([',', ';']).any(|t| t.trim().chars().count() > MOST.2))
}
/// Sets the lists of the user, as `own_text` gives them.
pub fn set_own(text: &str) {
    let v = read_own(text);
    *OWN.write().unwrap_or_else(|e| e.into_inner()) = (!v.is_empty()).then(|| v.into());
}
/// How those lists are understood, to write them back.
pub fn clean(text: &str) -> String {
    read_own(text).iter().map(|l| l.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join("\n")
}
/// The first texts of each list, those of the program and those of the user.
pub fn names() -> Vec<String> {
    let name = |v: Vec<&str>, all: usize| format!("{}{}", v.join(", "), if all > v.len() { ", …" } else { "" });
    let mut o: Vec<String> = LISTS.iter().map(|l| name(l[..3].to_vec(), l.len())).collect();
    o.extend(own().iter().flat_map(|v| v.iter()).map(|l| name(l.iter().take(3).map(|t| t.0.as_str()).collect(), l.len())));
    o
}

/// Position of a text in a list, ignoring case; `only` restricts the search to that list.
pub fn find(text: &str, only: Option<usize>) -> Option<(usize, usize)> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    let own = own();
    let at = |i: usize| match LISTS.get(i) {
        Some(_) if t.len() > 16 => None,
        Some(l) => l.iter().position(|x| *x == t),
        None => own.as_ref()?.get(i - LISTS.len())?.iter().position(|x| x.1 == t),
    };
    match only {
        Some(i) => at(i).map(|p| (i, p)),
        None => order().into_iter().find_map(|i| at(i).map(|p| (i, p))),
    }
}
/// The lists, those of the user first and then those of the language in use: "abril" goes on differently in each one.
fn order() -> Vec<usize> {
    let own = spoken();
    let user = self::own().map_or(0, |v| v.len());
    (LISTS.len()..LISTS.len() + user).chain(own.clone()).chain((0..LISTS.len()).filter(move |i| !own.contains(i))).collect()
}
/// Those of the language in use.
fn spoken() -> std::ops::Range<usize> {
    use ooxml::regional::Language::*;
    match ooxml::regional::current().language {
        Es => 0..4,
        En => 4..8,
        Fr => 8..10,
        De => 10..13,
        It => 13..15,
        Pt | PtBr => 15..17,
        Ca => 17..19,
        Gl => 19..21,
        Eu => 21..23,
        Nl => 23..25,
        Pl => 25..27,
    }
}

/// The lists of the program each word is in, and its place there.
static WORDS: std::sync::LazyLock<HashMap<&'static str, Vec<(usize, u32)>>> = std::sync::LazyLock::new(|| {
    let mut m: HashMap<&'static str, Vec<(usize, u32)>> = HashMap::new();
    for (i, l) in LISTS.iter().enumerate() {
        l.iter().enumerate().for_each(|(k, w)| m.entry(w).or_default().push((i, k as u32)));
    }
    m
});
/// Where each text is in the list that most of them are of, or nothing if there is none. Of the
/// lists of other languages, only one where all of them are.
pub(crate) fn places(texts: &[Option<&str>]) -> Option<Vec<Option<u32>>> {
    let own = own();
    let mine: HashMap<&str, Vec<(usize, u32)>> = own.iter().flat_map(|v| v.iter().enumerate()).fold(HashMap::new(), |mut m, (i, l)| {
        l.iter().enumerate().for_each(|(k, w)| m.entry(w.1.as_str()).or_default().push((LISTS.len() + i, k as u32)));
        m
    });
    // No word is longer, in bytes and in lower case.
    let most = own.iter().flat_map(|v| v.iter().flatten()).map(|w| w.1.len()).max().unwrap_or(0).max(16);
    let mut count = vec![0usize; LISTS.len() + own.as_ref().map_or(0, |v| v.len())];
    let all = texts.iter().flatten().count();
    let of: Vec<Vec<(usize, u32)>> = texts
        .iter()
        .map(|t| {
            let Some(t) = t.map(str::trim).filter(|t| !t.is_empty() && t.len() <= most * 2) else { return vec![] };
            let t = t.to_lowercase();
            let v: Vec<_> = WORDS.get(&*t).into_iter().chain(mine.get(&*t)).flatten().copied().collect();
            v.iter().for_each(|x| count[x.0] += 1);
            v
        })
        .collect();
    let near = own.as_ref().map_or(0, |v| v.len()) + spoken().len();
    let mut best: Option<usize> = None;
    for (n, i) in order().into_iter().enumerate() {
        if count[i] > best.map_or(0, |b| count[b]) && (n < near || count[i] == all && all > 1) {
            best = Some(i);
        }
    }
    let best = best?;
    Some(of.into_iter().map(|v| v.into_iter().find(|x| x.0 == best).map(|x| x.1)).collect())
}

/// Writes `word` with the capitalisation of `like`.
fn cased(word: &str, like: &str) -> String {
    let letters: Vec<char> = like.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        word.to_uppercase()
    } else if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut c = word.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    } else {
        word.to_string()
    }
}

/// A list series taken from the cells a fill starts from.
pub(crate) struct Series {
    /// The texts of the list, as they are written with the capitals of `like`.
    list: Vec<String>,
    first: i64,
    step: i64,
}
impl Series {
    /// All the cells are texts of the same list at a constant distance (one text goes one by one).
    pub(crate) fn of(texts: &[Option<&str>]) -> Option<Series> {
        let first = texts.first().copied().flatten()?;
        // A short Spanish "mar" is martes or marzo: the list where all of them are decides.
        order().into_iter().find_map(|list| {
            let (_, p0) = find(first, Some(list))?;
            let mut pos = vec![p0 as i64];
            for t in &texts[1..] {
                pos.push(find((*t)?, Some(list))?.1 as i64);
            }
            let own = list.checked_sub(LISTS.len()).and_then(|k| self::own()?.get(k).cloned());
            let list: Vec<String> = match own {
                // As the user wrote them, unless the cell is all in capitals or all in lower case.
                Some(v) if v[p0].0 == first.trim() => v.into_iter().map(|t| t.0).collect(),
                Some(v) if v[p0].1 == first.trim() => v.into_iter().map(|t| t.1).collect(),
                Some(v) => v.into_iter().map(|t| cased(&t.0, first)).collect(),
                None => LISTS.get(list)?.iter().map(|t| cased(t, first)).collect(),
            };
            let n = list.len() as i64;
            let step = if pos.len() == 1 { 1 } else { (pos[1] - pos[0]).rem_euclid(n) };
            if pos.windows(2).any(|w| (w[1] - w[0]).rem_euclid(n) != step) {
                return None;
            }
            Some(Series { list, first: p0 as i64, step })
        })
    }
    /// The text `d` cells away from the first.
    pub(crate) fn at(&self, d: i64) -> String {
        self.list[(self.first + self.step * d).rem_euclid(self.list.len() as i64) as usize].clone()
    }
}

/// Texts with a number that counts: «Factura 7», «Factura 9»… or «1.º», «2 abril»…
pub(crate) struct Counted {
    before: String,
    after: String,
    first: i64,
    step: i64,
    /// Digits it has at least, when it starts with zeros.
    width: usize,
}
impl Counted {
    /// The same text in all the cells, with numbers at a constant distance (one goes one by one).
    pub(crate) fn of(texts: &[Option<&str>]) -> Option<Counted> {
        let digit = |c: char| c.is_ascii_digit();
        let v = texts.iter().map(|t| {
            let t = (*t)?;
            let end = t.len() - t.trim_end_matches(digit).len();
            let start = t.len() - t.trim_start_matches(digit).len();
            let (a, b) = if end > 0 { (t.len() - end, t.len()) } else { (0, start) };
            // At the start it counts when it is on its own or is an ordinal, not in «3kg».
            let after = t[b..].strip_prefix('.').unwrap_or(&t[b..]);
            let counts = end > 0 || after.starts_with([' ', 'º', 'ª', '°']);
            let n = &t[a..b];
            ((1..10).contains(&n.len()) && n.len() < t.len() && counts).then_some(())?;
            Some((&t[..a], n.parse::<i64>().ok()?, &t[b..], if n.starts_with('0') { n.len() } else { 1 }))
        }).collect::<Option<Vec<_>>>()?;
        let first = *v.first()?;
        let step = v.get(1).map_or(1, |x| x.1 - first.1);
        if v.windows(2).any(|w| w[1].1 - w[0].1 != step || (w[0].0, w[0].2) != (w[1].0, w[1].2)) {
            return None;
        }
        Some(Counted { before: first.0.into(), after: first.2.into(), first: first.1, step, width: first.3 })
    }
    /// The text `d` cells away from the first, if it has one.
    pub(crate) fn at(&self, d: i64) -> Option<String> {
        let n = self.first + self.step * d;
        (n >= 0).then(|| format!("{}{n:0w$}{}", self.before, self.after, w = self.width))
    }
}
const SECONDS: f64 = 86_400.;
/// What several numbers grow each time, if it is always the same. `days`: they are times or dates.
fn pace(nums: &[f64], days: bool) -> Option<f64> {
    let n = (nums.len() - 1) as f64;
    let d = (nums[nums.len() - 1] - nums[0]) / n;
    if !nums.windows(2).all(|w| ((w[1] - w[0]) - d).abs() <= 1e-9 * d.abs().max(1.)) {
        return None;
    }
    // Taking one from the other leaves digits that nobody wrote, which would add up further down.
    let seconds = (d * SECONDS).round();
    if days && seconds != 0. && (d * SECONDS - seconds).abs() <= 2e-6 {
        return Some(seconds / SECONDS);
    }
    let clean: f64 = format!("{d:.11e}").parse().unwrap_or(d);
    let largest = nums.iter().fold(0f64, |m, x| m.max(x.abs()));
    Some(if (clean - d).abs() * n <= 2. * f64::EPSILON * largest { clean } else { d })
}
/// The number `n` places after the first of a series.
pub(crate) fn along(first: f64, step: f64, n: f64, days: bool) -> f64 {
    let x = first + step * n;
    if x.fract() == 0. && x.abs() < 1e15 {
        return x;
    }
    // A whole second, as if it had been typed.
    let seconds = (x * SECONDS).round();
    if days && (x * SECONDS - seconds).abs() <= 1e-5 {
        return seconds / SECONDS;
    }
    // The digits that are seen of a number: with fewer, 11:00 would be 10:59.
    format!("{x:.14e}").parse().unwrap_or(x)
}
/// How what the fill handle fills may be.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filled {
    Copy,
    Series,
    /// Only how the cells look.
    Formats,
    /// Without how they look.
    Contents,
}
/// The cells of each column, or of each row, that a fill starts from, with their styles.
fn lines(l: &Workbook, i: usize, from: Range, way: &Way) -> Vec<(u32, Vec<(Content, u16)>)> {
    let cell = |f: u32, c: u32| (Editor::copied(l, i, Range::single(f, c), f, c), l.sheets[i].style(f, c));
    let across = if way.vertical { from.c0..=from.c1 } else { from.f0..=from.f1 };
    across.map(|x| (x, way.sources.iter().map(|k| if way.vertical { cell(*k, x) } else { cell(x, *k) }).collect())).collect()
}
/// The rows, or the columns, that a fill goes over. Down a list with a filter only those that are seen count.
pub(crate) struct Way {
    pub(crate) vertical: bool,
    /// The filter hides some of them: what would be a series is copied, as in Excel, unless it is asked for.
    pub(crate) filtered: bool,
    /// Where what is filled comes from.
    pub(crate) sources: Vec<u32>,
    /// Those that are filled, and how far each is from the first of the sources.
    pub(crate) targets: Vec<(u32, i64)>,
}
impl Way {
    pub(crate) fn of(l: &Workbook, i: usize, from: Range, to: Range) -> Way {
        let vertical = to.c0 == from.c0 && to.c1 == from.c1;
        let (a0, a1, b0, b1) = if vertical { (from.f0, from.f1, to.f0, to.f1) } else { (from.c0, from.c1, to.c0, to.c1) };
        let h = &l.sheets[i];
        let filtered = vertical && h.has_filtered(to.f0, to.f1);
        let seen = |k: &u32| !filtered || !h.filtered(*k);
        let mut sources: Vec<u32> = (a0..=a1).filter(seen).collect();
        if sources.is_empty() {
            sources = (a0..=a1).collect();
        }
        let n = sources.len() as i64;
        let mut targets: Vec<(u32, i64)> = (b0..a0).rev().filter(seen).zip(1..).map(|(k, d)| (k, -d)).collect();
        targets.reverse();
        targets.extend((a1 + 1..=b1).filter(seen).zip(n..));
        Way { vertical, filtered, sources, targets }
    }
    /// Which of the sources goes `d` away from the first one.
    pub(crate) fn source(&self, d: i64) -> usize {
        d.rem_euclid(self.sources.len() as i64) as usize
    }
    /// A formula of that source, in row or column `k`.
    pub(crate) fn moved(&self, t: &str, source: usize, k: u32) -> String {
        let m = k as i64 - self.sources[source] as i64;
        if self.vertical { functions::shift(t, m, 0) } else { functions::shift(t, 0, m) }
    }
}
/// Whether the fill handle goes on with a series there by itself, and whether there may be one.
pub fn can_go_on(l: &Workbook, i: usize, from: Range, to: Range) -> Option<(bool, bool)> {
    l.sheets.get(i)?;
    if (from.f1 - from.f0 + 1) as u64 * (from.c1 - from.c0 + 1) as u64 > MAX_CELLS {
        return None;
    }
    let way = Way::of(l, i, from, to);
    let v = lines(l, i, from, &way);
    let goes_on = v.iter().any(|o| Line::of(l, &o.1).at(o.1.len() as i64).is_some());
    let number = v.iter().any(|o| matches!(&o.1[..], [(c, _)] if c.formula.is_none() && matches!(c.value, Value::Num(_))));
    Some((goes_on && !way.filtered, goes_on || number))
}
/// How the cells of a column, or of a row, go on.
pub(crate) enum Line {
    Months(Months),
    /// The first number, what it grows and whether they are times or dates.
    Step(f64, f64, bool),
    Named(Series),
    Counted(Counted),
    /// They are repeated, their formulas moved.
    Again,
}
impl Line {
    /// The one of those cells, with their styles.
    pub(crate) fn of(l: &Workbook, origin: &[(Content, u16)]) -> Line {
        let nums: Vec<f64> = origin.iter().map_while(|o| if let (Value::Num(x), None) = (&o.0.value, &o.0.formula) { Some(*x) } else { None }).collect();
        let Some(format) = origin.first().map(|o| l.styles.format(o.1)) else { return Line::Again };
        if nums.len() == origin.len() {
            if let Some(m) = format.is_date().then(|| Months::of(&nums, format.is_month(), l.f1904)).flatten() {
                return Line::Months(m);
            }
            // Two or more numbers set the step; a single date advances one day.
            let days = format.is_date();
            let step = match nums[..] {
                [_] => format.is_date().then_some(if format.is_time() { 1. / 24. } else { 1. }),
                _ => pace(&nums, days),
            };
            return step.map_or(Line::Again, |d| Line::Step(nums[0], d, days));
        }
        if origin.iter().any(|o| o.0.formula.is_some()) {
            return Line::Again;
        }
        let texts: Vec<Option<&str>> = origin.iter().map(|o| if let Value::Txt(t) = &o.0.value { Some(t.as_str()) } else { None }).collect();
        // «Factura 7» continues with «Factura 8».
        Series::of(&texts).map(Line::Named).or_else(|| Counted::of(&texts).map(Line::Counted)).unwrap_or(Line::Again)
    }
    /// What goes `d` cells away from the first. `None`: the same as in the one it repeats.
    pub(crate) fn at(&self, d: i64) -> Option<Value> {
        match self {
            Line::Months(m) => m.at(d).map(Value::Num),
            Line::Step(first, step, days) => Some(Value::Num(along(*first, *step, d as f64, *days))),
            Line::Named(s) => Some(Value::Txt(s.at(d))),
            Line::Counted(t) => t.at(d).map(Value::Txt),
            Line::Again => None,
        }
    }
}
/// What the first cells of a range begin, for the series that goes on with them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Begun {
    /// What each number grows.
    Step(f64),
    /// How many times the one before each number is.
    Times(f64),
    /// Dates that go by days, or by months.
    Days(i64),
    Months(i64),
    /// Nothing that a single step goes on with: a series would change what is written.
    Other,
}
/// `None` if no column (or row, to the sides) begins with two numbers, or if there is nothing left to fill.
/// `times`: whether each is so many times the one before goes first.
pub fn begun(l: &Workbook, h: &Sheet, r: Range, side: Side, times: bool) -> Option<Begun> {
    /// Beyond them nobody has begun a series by hand.
    const MOST: u32 = 200;
    let in_rows = matches!(side, Side::Right | Side::Left);
    let (rows, cols) = (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1);
    let (len, lines) = if in_rows { (cols, rows) } else { (rows, cols) };
    let mut all: Option<Begun> = None;
    let mut full = true;
    for k in 0..lines.min(MOST) {
        let place = |n: u32| match side {
            Side::Down => (r.f0 + n, r.c0 + k),
            Side::Up => (r.f1 - n, r.c0 + k),
            Side::Right => (r.f0 + k, r.c0 + n),
            Side::Left => (r.f0 + k, r.c1 - n),
        };
        let nums: Vec<f64> = (0..len.min(MOST)).map_while(|n| {
            let (f, c) = place(n);
            h.cell(f, c).filter(|x| x.kind == Kind::Num).and_then(|x| l.number(x))
        }).collect();
        full &= nums.len() as u32 == len;
        if nums.len() < 2 {
            continue;
        }
        let one = begins(&nums, l.styles.format(h.style(place(0).0, place(0).1)), times, l.f1904);
        if all.is_some_and(|x| x != one) {
            return Some(Begun::Other);
        }
        all = Some(one);
    }
    all.filter(|x| !(full && *x == Begun::Other))
}
fn begins(nums: &[f64], format: &format::Format, times: bool, f1904: bool) -> Begun {
    let even = pace(nums, format.is_date());
    // Without the digits that only come from dividing them.
    let q = nums[1] / nums[0];
    let q = Some(format!("{q:.11e}").parse().unwrap_or(q)).filter(|c: &f64| (nums[0] * c - nums[1]).abs() <= 2. * f64::EPSILON * nums[1].abs()).unwrap_or(q);
    let grows = q.is_finite() && q != 0. && nums.windows(2).all(|w| (w[0] * q - w[1]).abs() <= 1e-9 * w[1].abs().max(1e-9));
    if format.is_date() {
        if let Some(m) = Months::of(nums, format.is_month(), f1904) {
            return Begun::Months(m.step);
        }
        return match even {
            Some(d) if d.fract() == 0. && d != 0. => Begun::Days(d as i64),
            Some(d) => Begun::Step(d),
            None => Begun::Other,
        };
    }
    match (even, grows) {
        (_, true) if times => Begun::Times(q),
        (Some(d), _) => Begun::Step(d),
        (_, true) => Begun::Times(q),
        _ => Begun::Other,
    }
}
/// Dates that go from month to month: the same day of each one, or its last.
pub(crate) struct Months {
    first: i64,
    step: i64,
    day: u32,
    /// Part of a day.
    time: f64,
    f1904: bool,
}
impl Months {
    /// `month`: the format says no day, so a single one goes on with the next month.
    pub(crate) fn of(v: &[f64], month: bool, f1904: bool) -> Option<Months> {
        let time = v.first()?.fract();
        let days = v.iter().map(|x| {
            let (y, m, d, _) = format::date(x.floor() as i64, f1904);
            (*x >= 1. && *x < 2_900_000. && x.fract() == time).then_some((y * 12 + m as i64 - 1, d))
        }).collect::<Option<Vec<_>>>()?;
        let (first, day) = days[0];
        let last = |p: &(i64, u32)| days_in(p.0) == p.1;
        let step = match days.get(1) {
            Some(x) => x.0 - first,
            None if month => 1,
            None => return None,
        };
        let day = if days.iter().all(|p| p.1 == day) { day } else if days.iter().all(last) { 31 } else { return None };
        (step != 0 && days.windows(2).all(|w| w[1].0 - w[0].0 == step)).then_some(Months { first, step, day, time, f1904 })
    }
    pub(crate) fn at(&self, d: i64) -> Option<f64> {
        let m = self.first + self.step * d;
        format::series(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, self.day.min(days_in(m)), self.f1904).map(|x| x + self.time)
    }
}
/// Days of a month, counted from that of the year 0.
fn days_in(m: i64) -> u32 {
    let y = m.div_euclid(12);
    match m.rem_euclid(12) {
        1 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        1 => 28,
        3 | 5 | 8 | 10 => 30,
        _ => 31,
    }
}

impl Editor {
    /// Fills from `from` to `to` in one of the ways that are offered once it is done. `series`: how the
    /// contents go when only they do.
    pub fn fill_as(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range, what: Filled, series: bool) -> Result<(), String> {
        if (to.f1 - to.f0 + 1) as u64 * (to.c1 - to.c0 + 1) as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let way = Way::of(l, i, from, to);
        let series = what == Filled::Series || what == Filled::Contents && series;
        let mut v = vec![];
        for (x, origin) in lines(l, i, from, &way) {
            let line = if series { Line::of(l, &origin) } else { Line::Again };
            for &(k, d) in &way.targets {
                let s = way.source(d);
                let o = &origin[s];
                let content = || {
                    if let Some(x) = line.at(d) {
                        return crate::edit::Content::from_value(x);
                    }
                    let mut c = o.0.clone();
                    if let Some(t) = &c.formula {
                        c.formula = Some(way.moved(t, s, k));
                    } else if let (Value::Num(x), 1, true) = (&c.value, origin.len(), series) {
                        c = crate::edit::Content::from_value(Value::Num(x + d as f64));
                    }
                    c
                };
                let (f, c) = if way.vertical { (k, x) } else { (x, k) };
                if !l.sheets[i].filtered(f) {
                    v.push((f, c, (what != Filled::Formats).then(content), (what != Filled::Contents).then_some(o.1)));
                }
            }
        }
        let rules = if what == Filled::Contents || l.sheets[i].has_filtered(to.f0, to.f1) { Default::default() } else { self.filled_rules(l, i, &[crate::carried_rules::Spread { from, to, transpose: false }]) };
        self.change_with_rules(l, i, v, to, rules)
    }
    /// The fill handle dragged with Ctrl, as in Excel: what would be a series is copied (formulas
    /// with their relative references moved), and a single number counts up by one instead.
    pub fn fill_copy(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range) -> Result<(), String> {
        if (to.f1 - to.f0 + 1) as u64 * (to.c1 - to.c0 + 1) as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let way = Way::of(l, i, from, to);
        let mut v = vec![];
        for x in if way.vertical { from.c0..=from.c1 } else { from.f0..=from.f1 } {
            let pos = |k: u32| if way.vertical { (k, x) } else { (x, k) };
            for &(k, d) in &way.targets {
                let source = way.source(d);
                let s = pos(way.sources[source]);
                let mut c = Self::content(l, i, s.0, s.1);
                if let (Value::Num(x), None, 1) = (&c.value, &c.formula, way.sources.len()) {
                    c = crate::edit::Content::from_value(Value::Num(x + d as f64));
                } else if let Some(t) = &c.formula {
                    c.formula = Some(way.moved(t, source, k));
                    c.value = Value::Empty;
                }
                let (f, q) = pos(k);
                if !l.sheets[i].filtered(f) {
                    v.push((f, q, Some(c), Some(l.sheets[i].style(s.0, s.1))));
                }
            }
        }
        let rules = if l.sheets[i].has_filtered(to.f0, to.f1) { Default::default() } else { self.filled_rules(l, i, &[crate::carried_rules::Spread { from, to, transpose: false }]) };
        self.change_with_rules(l, i, v, to, rules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_that_count() {
        let at = |v: &[&str], d| Counted::of(&v.iter().map(|t| Some(*t)).collect::<Vec<_>>()).and_then(|c| c.at(d)).unwrap_or_default();
        assert_eq!([at(&["Factura 7"], 1), at(&["Factura 7", "Factura 8"], 2), at(&["Factura 7", "Factura 9"], 3)], ["Factura 8", "Factura 9", "Factura 13"]);
        assert_eq!([at(&["F-009"], 1), at(&["1.º"], 1), at(&["2ª planta"], 2), at(&["1 trimestre"], -1)], ["F-010", "2.º", "4ª planta", "0 trimestre"]);
        for v in [&["3kg"][..], &["a"], &["7"], &["A 1", "B 2"], &["A 1", "A 2", "A 4"], &["A 1"], &["A 12345678901"]] {
            assert_eq!(at(v, -2), "", "{v:?}");
        }
    }
    #[test]
    fn dates_from_month_to_month() {
        let day = |y, m, d| format::series(y, m, d, false).unwrap();
        let at = |v: &[f64], month, d| Months::of(v, month, false).and_then(|c| c.at(d)).map(|x| format::format_value(x, "yyyy-mm-dd", false).text).unwrap_or_default();
        let (a, b) = (day(2026, 1, 1), day(2026, 2, 1));
        assert_eq!([at(&[a, b], false, 2), at(&[a], true, 13), at(&[a], true, -1), at(&[a], false, 1)], ["2026-03-01", "2027-02-01", "2025-12-01", ""]);
        // The last of each month, also in February, and every year.
        assert_eq!(at(&[day(2026, 1, 31), day(2026, 2, 28)], false, 2), "2026-03-31");
        assert_eq!(at(&[day(2024, 2, 29), day(2025, 2, 28)], false, 4), "2028-02-29");
        // From week to week it is not of months, nor are those with another time.
        assert_eq!([at(&[a, a + 7.], false, 2), at(&[a, b + 0.5], false, 2), at(&[a, a], false, 2)], ["", "", ""]);
    }

    #[test]
    fn lists_continue_with_their_case() {
        let s = Series::of(&[Some("Lunes")]).unwrap();
        assert_eq!((s.at(1), s.at(6), s.at(7), s.at(-1)), ("Martes".into(), "Domingo".into(), "Lunes".into(), "Domingo".into()));
        let s = Series::of(&[Some("JAN"), Some("MAR")]).unwrap();
        assert_eq!((s.at(2), s.at(5)), ("MAY".into(), "NOV".into()));
        let s = Series::of(&[Some("mar"), Some("abr")]).unwrap();
        assert_eq!(s.at(2), "may");
        assert!(Series::of(&[Some("enero"), Some("marzo"), Some("abril")]).is_none());
        assert!(Series::of(&[Some("enero"), None]).is_none());
        assert!(Series::of(&[Some("Factura")]).is_none());
        assert_eq!(find("Miércoles", None), Some((0, 2)));
        // A text that is in two languages goes on in the one all of them are in.
        let s = Series::of(&[Some("Gener"), Some("Febrer")]).unwrap();
        assert_eq!((s.at(2), s.at(11)), ("Març".into(), "Desembre".into()));
        assert_eq!(Series::of(&[Some("Donnerstag")]).unwrap().at(1), "Freitag");
        assert_eq!(Series::of(&[Some("terça-feira")]).unwrap().at(5), "domingo");
    }
    /// The only test that sets them: they are of the whole program.
    #[test]
    fn lists_of_the_user() {
        let text = "Zeta Norte; zeta SUR ,Zeta Este,, zeta norte\nsolo\n\nQa,Qb\r\n";
        assert_eq!(clean(text), "Zeta Norte, zeta SUR, Zeta Este\nQa, Qb");
        assert_eq!(clean(&clean(text)), clean(text));
        set_own(text);
        let at = |t: &str, d| Series::of(&[Some(t)]).map(|s| s.at(d));
        assert_eq!((at("Zeta Norte", 1), at("Zeta Norte", 3), at("zeta norte", 1)), (Some("zeta SUR".into()), Some("Zeta Norte".into()), Some("zeta sur".into())));
        assert_eq!((at("ZETA ESTE", -1), at("Qa", 1), at("lunes", 1)), (Some("ZETA SUR".into()), Some("Qb".into()), Some("martes".into())));
        let i = LISTS.len();
        assert_eq!((find("ZETA este", None), find("Qb", Some(i + 1)), find("Qb", Some(i)), find("Qb", Some(i + 9))), (Some((i, 2)), Some((i + 1, 1)), None, None));
        assert_eq!(names()[i..], ["Zeta Norte, zeta SUR, Zeta Este", "Qa, Qb"]);
        // Sorting follows them too.
        use crate::sort_options::{compare_with, SortOptions};
        let by = SortOptions { custom: Some(i), ..Default::default() };
        let t = |s: &str| Value::Txt(s.into());
        assert_eq!(compare_with(&t("Zeta sur"), &t("Zeta este"), &by), std::cmp::Ordering::Less);
        // One that is no longer there orders as the alphabet does.
        set_own("");
        assert_eq!(compare_with(&t("Zeta sur"), &t("Zeta este"), &by), std::cmp::Ordering::Greater);
        assert_eq!((at("Zeta Norte", 1), names().len()), (None, i));
        let huge = (0..5000).map(|k| format!("q{k},")).collect::<String>().repeat(3);
        assert_eq!(read_own(&huge)[0].len(), MOST.1);
        assert_eq!(read_own(&"a,b\n".repeat(900)).len(), MOST.0);
    }
}

#[cfg(test)]
mod fill_tests {
    use crate::edit::Editor;
    use crate::{Workbook, Range};
    use ooxml::Package;

    #[test]
    fn fill_handle_series_and_copies() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let r = |s: &str| Range::read(s).unwrap();
        let w = |s: &str, t: &str| (r(s).f0, r(s).c0, t.to_string());
        e.write(&mut l, 0, vec![w("A1", "5"), w("B1", "Lunes"), w("C1", "ene"), w("C2", "mar"), w("D1", "=A1*2"), w("E1", "Mon")]).unwrap();
        e.fill_in(&mut l, 0, r("A1"), r("A1:A3")).unwrap();
        e.fill_in(&mut l, 0, r("B1"), r("B1:B8")).unwrap();
        e.fill_in(&mut l, 0, r("C1:C2"), r("C1:C4")).unwrap();
        e.fill_in(&mut l, 0, r("E1"), r("E1:G1")).unwrap();
        let shown = |l: &Workbook, s: &str| l.visible(&l.sheets[0], r(s).f0, r(s).c0);
        assert_eq!([shown(&l, "A3"), shown(&l, "B2"), shown(&l, "B8"), shown(&l, "C4"), shown(&l, "G1")], ["5", "Martes", "Lunes", "jul", "Wed"]);
        // Ctrl: a single number counts, the rest is copied, formulas still relative.
        e.fill_copy(&mut l, 0, r("A1"), r("A1:A6")).unwrap();
        e.fill_copy(&mut l, 0, r("D1"), r("D1:D3")).unwrap();
        e.fill_copy(&mut l, 0, r("B1:B2"), r("B1:B5")).unwrap();
        assert_eq!([shown(&l, "A6"), shown(&l, "B5")], ["10", "Lunes"]);
        assert_eq!(l.sheets[0].formula(2, 3).as_deref(), Some("A3*2"));
        // Hours, months and texts that count; tenths without a tail.
        e.write(&mut l, 0, vec![w("H1", "10:00"), w("I1", "1/1/26"), w("I2", "1/2/26"), w("J1", "Factura 7"), w("J2", "Factura 8"), w("K1", "0,1"), w("K2", "0,2"), w("L1", "ene-2026")]).unwrap();
        for (a, b) in [("H1", "H1:H15"), ("I1:I2", "I1:I4"), ("J1:J2", "J1:J4"), ("K1:K2", "K1:K4"), ("L1", "L1:L3")] {
            e.fill_in(&mut l, 0, r(a), r(b)).unwrap();
        }
        assert_eq!([shown(&l, "H2"), shown(&l, "H3"), shown(&l, "H12"), shown(&l, "I4"), shown(&l, "J4"), shown(&l, "L3")], ["11:00", "12:00", "21:00", "01/04/2026", "Factura 10", "mar-26"]);
        assert_eq!(crate::eval::cell_value(&l, &l.sheets[0], 2, 10), crate::eval::Value::Num(0.3));
    }
    /// Up and to the left it goes on backwards, and what is filled is the same as in the other two sides.
    #[test]
    fn up_and_to_the_left() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        // What there is, and what comes before it.
        let cases: [(&[&str], [&str; 4]); 13] = [
            (&["5"], ["5", "5", "5", "5"]),
            (&["5", "7"], ["3", "1", "-1", "-3"]),
            (&["0,1", "0,2"], ["0", "-0,1", "-0,2", "-0,3"]),
            (&["1", "2", "4"], ["4", "2", "1", "4"]),
            (&["Lunes"], ["Domingo", "Sábado", "Viernes", "Jueves"]),
            (&["ene", "mar"], ["nov", "sep", "jul", "may"]),
            (&["01/01/2026"], ["31/12/2025", "30/12/2025", "29/12/2025", "28/12/2025"]),
            (&["31/03/2026", "30/04/2026"], ["28/02/2026", "31/01/2026", "31/12/2025", "30/11/2025"]),
            (&["10:00"], ["9:00", "8:00", "7:00", "6:00"]),
            (&["Factura 7", "Factura 8"], ["Factura 6", "Factura 5", "Factura 4", "Factura 3"]),
            (&["a", "b"], ["b", "a", "b", "a"]),
            (&["1", "a"], ["a", "1", "a", "1"]),
            (&["VERDADERO", "x", "y"], ["y", "x", "VERDADERO", "y"]),
        ];
        let mut wrong = vec![];
        for (k, (what, before)) in cases.iter().enumerate() {
            for down in [true, false] {
                let n = what.len() as u32;
                // The rows of the first half go up, and the columns of the other to the left.
                let k = k as u32 * 2 + 30;
                let at = |i: u32| if down { (4 + i, k) } else { (k, 4 + i) };
                e.write(&mut l, 0, (0..n).map(|i| (at(i).0, at(i).1, what[i as usize].to_string())).collect()).unwrap();
                let (a, z, o) = (at(0), at(n - 1), if down { (0, k) } else { (k, 0) });
                let de = Range { f0: a.0, c0: a.1, f1: z.0, c1: z.1 };
                e.fill_in(&mut l, 0, de, Range { f0: o.0, c0: o.1, ..de }).unwrap();
                let got: Vec<String> = (0..4).map(|i| if down { (3 - i, k) } else { (k, 3 - i) }).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect();
                if got != before {
                    wrong.push(format!("{what:?} {down}: {got:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
        // Formulas name what is at the same distance, and there is nothing before the first row.
        e.write(&mut l, 0, vec![(9, 9, "=J9+$A$1+A10".into())]).unwrap();
        e.fill_in(&mut l, 0, Range::single(9, 9), Range { f0: 7, c0: 9, f1: 9, c1: 9 }).unwrap();
        e.fill_in(&mut l, 0, Range::single(9, 9), Range { f0: 9, c0: 8, f1: 9, c1: 9 }).unwrap();
        assert_eq!([(7, 9), (9, 8)].map(|(f, c)| l.sheets[0].formula(f, c).unwrap().to_string()), ["J7+$A$1+A8", "I9+$A$1+#REF!"]);
    }
}

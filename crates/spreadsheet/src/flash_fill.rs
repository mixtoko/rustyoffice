//! Fills a column by example, as Excel's Flash Fill: from what is typed in some of its cells it
//! works out which pieces of the other columns they were made of, and does the same with the rest.
//!
//! What it finds is a list of pieces one after another: a whole cell, a word, a number, an initial,
//! what is between two signs, or some fixed text. Each has a cost, higher the stranger it is, and
//! the cheapest list that gives all the examples is chosen. If another almost as cheap gives
//! something else in some row, nothing is filled: that row is the one to type.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::{Kind, Range, Sheet, Workbook};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Examples that are looked at, columns they may come from and letters of a cell.
const EXAMPLES: usize = 12;
const COLUMNS: u32 = 12;
const LETTERS: usize = 400;
/// Rows in which one rule is compared with another.
const COMPARED: usize = 2000;
/// Places in the texts that are tried, and rules compared.
const STEPS: usize = 4000;
const RIVALS: usize = 300;
/// Letters read to tell the pieces apart: with long texts, all alike, fewer rows are looked at.
const READ: usize = 60_000_000;
/// Costs are in tenths. Two rules this close are both likely.
const MARGIN: u32 = 15;

#[derive(Debug, PartialEq)]
pub enum Flash {
    /// How many cells it wrote, and how many of the rows with data it could do nothing with.
    Done(usize, usize),
    /// In that cell two rules give different things.
    Doubt(u32, u32),
    /// There is no example.
    Empty,
    /// No rule gives all the examples.
    NoRule,
    /// Nothing is left to fill.
    Full,
}

/// What counts as a word.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Class {
    Letters,
    Digits,
    /// Letters and digits together.
    Mixed,
    /// Anything but spaces.
    Solid,
}
impl Class {
    fn has(self, c: char) -> bool {
        match self {
            Class::Letters => c.is_alphabetic(),
            Class::Digits => c.is_ascii_digit(),
            Class::Mixed => c.is_alphanumeric(),
            Class::Solid => !c.is_whitespace(),
        }
    }
}
/// Places are counted from the start, or from the end if negative: 1 is the first, -1 the last.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cut {
    Whole,
    Token(Class, i8),
    /// The first or the last letters of a word.
    Start(Class, i8, u8),
    End(Class, i8, u8),
    /// What a sign separates.
    Field(char, i8),
    /// Up to the last one of a sign, and from the first.
    BeforeLast(char),
    AfterFirst(char),
    /// A fixed place in the cell.
    Fixed(u16, u16),
    FixedEnd(u16),
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Shape {
    Same,
    Upper,
    Lower,
    /// Lower case and without accents, as in an address.
    Plain,
    /// Each word with a capital.
    Title,
    /// A number without the zeros before it.
    NoZeros,
}
const SHAPES: [Shape; 6] = [Shape::Same, Shape::Upper, Shape::Lower, Shape::Plain, Shape::Title, Shape::NoZeros];

fn tokens(s: &str, k: Class) -> impl Iterator<Item = &str> {
    s.split(move |c| !k.has(c)).filter(|t| !t.is_empty())
}
fn nth<'a>(v: impl Iterator<Item = &'a str>, k: i8) -> Option<&'a str> {
    let n = k.unsigned_abs() as usize - 1;
    if k > 0 {
        let mut v = v;
        return v.nth(n);
    }
    let v: Vec<&str> = v.collect();
    v.len().checked_sub(n + 1).map(|i| v[i])
}
fn first(s: &str, n: usize) -> Option<&str> {
    if n == 0 {
        return None;
    }
    let (i, c) = s.char_indices().nth(n - 1)?;
    Some(&s[..i + c.len_utf8()])
}
fn last(s: &str, n: usize) -> Option<&str> {
    s.char_indices().rev().nth(n.checked_sub(1)?).map(|x| &s[x.0..])
}
impl Cut {
    fn of(self, s: &str) -> Option<&str> {
        let t = match self {
            Cut::Whole => s,
            Cut::Token(k, i) => nth(tokens(s, k), i)?,
            Cut::Start(k, i, n) => first(nth(tokens(s, k), i)?, n as usize)?,
            Cut::End(k, i, n) => last(nth(tokens(s, k), i)?, n as usize)?,
            // Without the sign there are no parts.
            Cut::Field(c, i) => {
                if !s.contains(c) {
                    return None;
                }
                nth(s.split(c), i)?
            }
            Cut::BeforeLast(c) => s.rsplit_once(c)?.0,
            Cut::AfterFirst(c) => s.split_once(c)?.1,
            Cut::Fixed(a, n) => {
                let from = s.char_indices().nth(a as usize)?.0;
                first(&s[from..], n as usize)?
            }
            Cut::FixedEnd(n) => last(s, n as usize)?,
        };
        Some(t.trim()).filter(|t| !t.is_empty())
    }
    fn cost(self) -> u32 {
        // The first and the last are the likely ones; the second, less.
        let place = |k: i8| match k {
            1 | -1 => 0,
            2.. => 3 + 2 * k as u32,
            _ => 12 + 2 * k.unsigned_abs() as u32,
        };
        match self {
            Cut::Whole => 0,
            Cut::Token(k, i) => 20 + place(i) + if k == Class::Mixed { 1 } else { 0 },
            Cut::Field(_, i) => 21 + place(i),
            Cut::Start(_, i, 1) => 30 + place(i),
            Cut::Start(_, i, n) | Cut::End(_, i, n) => 36 + n as u32 + place(i),
            Cut::BeforeLast(_) | Cut::AfterFirst(_) => 23,
            Cut::FixedEnd(_) => 42,
            Cut::Fixed(0, _) => 42,
            Cut::Fixed(_, n) => 48 + if n < 3 { 15 } else { 0 },
        }
    }
}
/// Signs that go inside a word do not start another: «O'Brien», «l·l».
fn titled(s: &str) -> String {
    let mut before = ' ';
    s.chars()
        .flat_map(|c| {
            let up = !before.is_alphanumeric() && before != '·' && before != '\'' && before != '’';
            before = c;
            let v: Vec<char> = if up { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
            v
        })
        .collect()
}
impl Shape {
    fn put(self, s: &str) -> Option<String> {
        Some(match self {
            Shape::Same => s.to_string(),
            Shape::Upper => s.to_uppercase(),
            Shape::Lower => s.to_lowercase(),
            Shape::Plain => crate::catalog::strip_accents(s).to_lowercase().replace('ñ', "n"),
            Shape::Title => titled(s),
            Shape::NoZeros => {
                if !s.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let t = s.trim_start_matches('0');
                if t.is_empty() { "0" } else { t }.to_string()
            }
        })
    }
    fn cost(self) -> u32 {
        match self {
            Shape::Same => 0,
            Shape::Upper | Shape::Lower | Shape::Title => 20,
            Shape::Plain => 24,
            Shape::NoZeros => 5,
        }
    }
}

/// A piece of the result: from a column of the row, or a text always the same.
#[derive(Clone, PartialEq, Debug)]
enum Piece {
    Cell(usize, Cut, Shape),
    Text(Rc<str>),
}
type Row = Vec<String>;
impl Piece {
    fn of(&self, row: &Row) -> Option<String> {
        match self {
            Piece::Cell(c, k, s) => s.put(k.of(&row[*c])?),
            Piece::Text(t) => Some(t.to_string()),
        }
    }
}
/// A letter alone comes from a cell much more often than it is always the same; a word does not
/// come letter by letter. With more examples a text that is in all of them is less of a chance.
fn text_cost(s: &str, examples: usize) -> u32 {
    let n = examples as u32;
    let (first, next) = ((80 / n).max(16), (10 / n).max(4));
    let mut before = 0;
    let of = s.chars().map(|c| {
        let kind = if c.is_ascii_digit() { 2 } else { c.is_alphanumeric() as u8 };
        match (kind, std::mem::replace(&mut before, kind)) {
            (0, _) => 2,
            (a, b) if a == b => next,
            _ => first,
        }
    });
    8 + of.sum::<u32>()
}
fn run(p: &[&Piece], row: &Row) -> Option<String> {
    let mut o = String::new();
    for x in p {
        o.push_str(&x.of(row)?);
    }
    Some(o)
}

struct Candidate {
    piece: Piece,
    cost: u32,
    /// What it gives in each example.
    gives: Vec<String>,
}

/// The pieces of the cells that are part of all the results.
fn candidates(rows: &[Row], results: &[String], others: &[Row]) -> Vec<Candidate> {
    let mut found: Vec<(usize, Cut, Shape, Vec<String>)> = vec![];
    for c in 0..rows[0].len() {
        let s = &rows[0][c];
        if s.is_empty() {
            continue;
        }
        let long = s.chars().count().min(LETTERS) as u16;
        let mut cuts = vec![Cut::Whole];
        for k in [Class::Letters, Class::Digits, Class::Mixed, Class::Solid] {
            let n = tokens(s, k).count().min(8) as i8;
            for i in (1..=n).flat_map(|i| [i, -i]) {
                cuts.push(Cut::Token(k, i));
                if k != Class::Mixed {
                    cuts.extend((1..=4).flat_map(|n| [Cut::Start(k, i, n), Cut::End(k, i, n)]));
                }
            }
        }
        let mut signs: Vec<char> = vec![];
        for x in s.chars().filter(|x| !x.is_alphanumeric()) {
            if !signs.contains(&x) && signs.len() < 8 {
                signs.push(x);
            }
        }
        for x in signs {
            let n = s.split(x).count().min(6) as i8;
            cuts.extend((1..=n).flat_map(|i| [Cut::Field(x, i), Cut::Field(x, -i)]));
            cuts.extend([Cut::BeforeLast(x), Cut::AfterFirst(x)]);
        }
        let most = results[0].chars().count().min(24) as u16;
        for n in 1..=most.min(long) {
            cuts.push(Cut::FixedEnd(n));
            cuts.extend((0..=(long - n).min(40)).map(|a| Cut::Fixed(a, n)));
        }
        for k in cuts {
            for shape in SHAPES {
                let p = Piece::Cell(c, k, shape);
                let Some(gives) = rows.iter().zip(results).map(|(r, o)| p.of(r).filter(|t| o.contains(&**t))).collect::<Option<Vec<_>>>() else { continue };
                found.push((c, k, shape, gives));
            }
        }
    }
    let letters: Vec<usize> = (0..rows[0].len()).map(|c| others.iter().map(|r| r[c].len() + 16).sum()).collect();
    let every = found.iter().map(|x| letters[x.0]).sum::<usize>().div_ceil(READ).max(1);
    let looked = others.len().div_ceil(every).max(1);
    let mut v: Vec<Candidate> = vec![];
    // Two that give the same everywhere are one, the cheapest.
    let mut seen: HashMap<(Vec<String>, u64), usize> = HashMap::new();
    for (c, k, shape, gives) in found {
        let p = Piece::Cell(c, k, shape);
        let mut rest = std::hash::DefaultHasher::new();
        let mut lacks = 0;
        for r in others.iter().step_by(every) {
            let t = p.of(r);
            lacks += (t.is_none() && !r[c].is_empty()) as usize;
            t.hash(&mut rest);
        }
        // One that is not in many rows is hardly the rule.
        // And a number is that, more than a word that happens to have only figures.
        let loose = matches!(k, Cut::Token(Class::Mixed | Class::Solid, _)) && gives.iter().all(|t| t.bytes().all(|b| b.is_ascii_digit()));
        let cost = 10 + k.cost() + shape.cost() + 14 * loose as u32 + (30 * lacks / looked) as u32;
        let all = (gives.clone(), rest.finish());
        match seen.get(&all) {
            Some(&i) => {
                if v[i].cost > cost {
                    v[i] = Candidate { piece: p, cost, gives };
                }
            }
            None => {
                seen.insert(all, v.len());
                v.push(Candidate { piece: p, cost, gives });
            }
        }
    }
    v
}

/// Where each example is at.
type At = Vec<u16>;
struct Step {
    from: usize,
    to: usize,
    piece: Piece,
    cost: u32,
}
/// The cheapest rule that gives the results, and the others that are almost as cheap.
fn rules(cands: &[Candidate], results: &[String]) -> Option<(Vec<Piece>, Vec<Vec<Piece>>)> {
    let mut places: Vec<At> = vec![vec![0; results.len()]];
    let mut index: HashMap<At, usize> = HashMap::from([(places[0].clone(), 0)]);
    let mut cost: Vec<u32> = vec![0];
    let mut steps: Vec<Step> = vec![];
    let end: At = results.iter().map(|r| r.len() as u16).collect();
    let mut heap = BinaryHeap::from([Reverse((0u32, 0usize))]);
    let mut done: HashSet<usize> = HashSet::new();
    let mut limit = u32::MAX;
    while let Some(Reverse((d, s))) = heap.pop() {
        if d > limit || done.len() >= STEPS {
            break;
        }
        if !done.insert(s) {
            continue;
        }
        if places[s] == end {
            limit = d + MARGIN;
            continue;
        }
        let at = places[s].clone();
        let left: Vec<&str> = results.iter().zip(&at).map(|(r, a)| &r[*a as usize..]).collect();
        let mut next: Vec<(Piece, u32, At)> = vec![];
        for k in cands {
            if k.gives.iter().zip(&left).all(|(g, l)| l.starts_with(&**g)) {
                next.push((k.piece.clone(), k.cost, at.iter().zip(&k.gives).map(|(a, g)| a + g.len() as u16).collect()));
            }
        }
        let same = left[1..].iter().fold(left[0].len(), |n, l| left[0].char_indices().take_while(|(i, c)| l[(*i).min(l.len())..].starts_with(*c)).map(|(i, c)| i + c.len_utf8()).last().unwrap_or(0).min(n));
        for (i, c) in left[0][..same].char_indices().take(60) {
            let t = &left[0][..i + c.len_utf8()];
            next.push((Piece::Text(t.into()), text_cost(t, results.len()), at.iter().map(|a| a + t.len() as u16).collect()));
        }
        for (piece, c, to) in next {
            let to = *index.entry(to.clone()).or_insert_with(|| {
                places.push(to);
                cost.push(u32::MAX);
                places.len() - 1
            });
            cost[to] = cost[to].min(d + c);
            heap.push(Reverse((d + c, to)));
            steps.push(Step { from: s, to, piece, cost: c });
        }
    }
    let end = *index.get(&end).filter(|e| done.contains(e))?;
    // The cheapest way here, and from here to the end.
    let mut into: Vec<Option<usize>> = vec![None; places.len()];
    let mut out: Vec<Option<usize>> = vec![None; places.len()];
    for (k, s) in steps.iter().enumerate() {
        if into[s.to].is_none() && cost[s.from].saturating_add(s.cost) == cost[s.to] {
            into[s.to] = Some(k);
        }
    }
    let mut after = vec![u32::MAX; places.len()];
    after[end] = 0;
    // Every piece goes forward in the first example, so this order settles each place once.
    let mut order: Vec<usize> = (0..steps.len()).collect();
    order.light_sort_by_key(|k| Reverse(places[steps[*k].from][0]));
    for k in order {
        let s = &steps[k];
        let c = after[s.to].saturating_add(s.cost);
        if c < after[s.from] {
            after[s.from] = c;
            out[s.from] = Some(k);
        }
    }
    let through = |k: usize| {
        let mut v = vec![k];
        while let Some(p) = into[steps[v[v.len() - 1]].from] {
            v.push(p);
        }
        v.reverse();
        while let Some(n) = out[steps[v[v.len() - 1]].to] {
            v.push(n);
        }
        v.into_iter().map(|k| steps[k].piece.clone()).collect::<Vec<Piece>>()
    };
    let total = |s: &Step| cost[s.from].saturating_add(s.cost).saturating_add(after[s.to]);
    let mut near: Vec<(u32, usize)> = steps.iter().enumerate().map(|(k, s)| (total(s), k)).filter(|x| x.0 <= cost[end].saturating_add(MARGIN)).collect();
    near.sort();
    let best = through(near.first()?.1);
    Some((best, near[1..].iter().take(RIVALS).map(|x| through(x.1)).collect()))
}

/// What is in the cell as it is seen, if it is of use.
fn seen(l: &Workbook, h: &Sheet, f: u32, c: u32) -> String {
    let t = l.visible(h, f, c);
    let t = t.trim();
    if t.chars().nth(LETTERS).is_some() { String::new() } else { t.to_string() }
}

impl Editor {
    /// Fills the empty cells of the column of `at`, inside `block`, after those that have something.
    pub fn flash_fill(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), block: Range, header: bool) -> R<Flash> {
        let c = at.1;
        let h = l.sheets[i].clone();
        let from: Vec<u32> = {
            let mut v: Vec<u32> = (block.c0..=block.c1).filter(|x| *x != c).collect();
            v.light_sort_by_key(|x| x.abs_diff(c));
            v.truncate(COLUMNS as usize);
            v.sort();
            v
        };
        if from.is_empty() {
            return Ok(Flash::Empty);
        }
        let row = |f: u32| -> Row { from.iter().map(|x| seen(l, &h, f, *x)).collect() };
        let (mut examples, mut empty): (Vec<u32>, Vec<u32>) = (vec![], vec![]);
        // What a merged cell covers is not seen: it is not an empty one.
        let mut covered: Vec<(u32, u32)> = h.merged.iter().filter(|m| (m.c0..=m.c1).contains(&c)).map(|m| (m.f0 + (m.c0 == c) as u32, m.f1)).collect();
        covered.sort_unstable();
        let mut covered = covered.into_iter().peekable();
        for f in block.f0 + header as u32..=block.f1 {
            while covered.next_if(|m| m.1 < f).is_some() {}
            if h.filtered(f) || covered.peek().is_some_and(|m| m.0 <= f) {
                continue;
            }
            match h.cell(f, c) {
                Some(x) if x.formula || h.array(f, c).is_some() => {}
                Some(x) if x.kind != Kind::Blank => examples.push(f),
                _ => empty.push(f),
            }
        }
        // What is above the first example may be a title.
        empty.retain(|f| examples.first().is_some_and(|e| f > e));
        if examples.is_empty() {
            return Ok(Flash::Empty);
        }
        let last = examples[examples.len() - 1];
        // The nearest to the cursor are the ones just typed.
        examples.light_sort_by_key(|f| (f.abs_diff(at.0), *f));
        examples.truncate(EXAMPLES);
        examples.sort();
        empty.retain(|f| from.iter().any(|x| h.cell(*f, *x).is_some_and(|x| x.formula || x.kind != Kind::Blank)));
        if empty.is_empty() {
            return Ok(Flash::Full);
        }
        // All the columns, only of some rows; of the others, those that the rule uses.
        let compared: Vec<u32> = empty.iter().step_by(empty.len().div_ceil(COMPARED)).copied().collect();
        let rows_compared: Vec<Row> = compared.iter().map(|f| row(*f)).collect();
        let attempt = |examples: &[u32]| {
            let rows: Vec<Row> = examples.iter().map(|f| row(*f)).collect();
            let results: Vec<String> = examples.iter().map(|f| seen(l, &h, *f, c)).collect();
            if results.iter().any(String::is_empty) {
                return None;
            }
            rules(&candidates(&rows, &results, &rows_compared), &results).filter(|r| r.0.iter().any(|p| matches!(p, Piece::Cell(..))))
        };
        // The first row may be a title that nothing says it is: it is not made of the others.
        let title = || {
            let t = seen(l, &h, block.f0, c).to_lowercase();
            examples.len() > 1 && examples[0] == block.f0 && !row(block.f0).iter().any(|x| tokens(&x.to_lowercase(), Class::Mixed).any(|w| t.contains(w)))
        };
        let found = attempt(&examples).or_else(|| title().then(|| attempt(&examples[1..])).flatten());
        let Some((best, rivals)) = found else { return Ok(Flash::NoRule) };
        let best: Vec<&Piece> = best.iter().collect();
        let wanted: Vec<Option<String>> = rows_compared.iter().map(|r| run(&best, r)).collect();
        for p in &rivals {
            let p: Vec<&Piece> = p.iter().collect();
            for ((f, r), a) in compared.iter().zip(&rows_compared).zip(&wanted) {
                if let (Some(a), Some(b)) = (a, run(&p, r)) {
                    if *a != b {
                        return Ok(Flash::Doubt(*f, c));
                    }
                }
            }
        }
        let used: Vec<bool> = (0..from.len()).map(|k| best.iter().any(|p| matches!(p, Piece::Cell(x, ..) if *x == k))).collect();
        // Numbers and dates, if the examples are; never what would be read as something else.
        let number = h.cell(last, c).is_some_and(|x| x.kind == Kind::Num);
        let today = crate::eval::today(l.f1904);
        let is_number = |t: &str| number && !t.starts_with(['=', '\'']) && crate::input::number(t.trim(), today, l.f1904).is_some();
        let (mut numbers, mut texts, mut lacking) = (vec![], vec![], 0);
        let mut one: Row = vec![String::new(); from.len()];
        for f in &empty {
            for (k, x) in from.iter().enumerate().filter(|x| used[x.0]) {
                one[k] = seen(l, &h, *f, *x);
            }
            match run(&best, &one) {
                Some(t) if is_number(&t) => numbers.push((*f, c, t)),
                Some(t) => texts.push((*f, c, Some(Content::from_value(Value::Txt(t))), None)),
                None => lacking += row(*f).iter().any(|t| !t.is_empty()) as usize,
            }
        }
        let n = numbers.len() + texts.len();
        if n + lacking == 0 {
            return Ok(Flash::Full);
        }
        let focus = Range { f0: empty[0], c0: c, f1: empty[empty.len() - 1], c1: c };
        if numbers.is_empty() {
            self.change(l, i, texts, focus)?;
        } else if texts.is_empty() {
            self.write(l, i, numbers)?;
        } else {
            self.joined(l, |s, l| {
                s.write(l, i, numbers)?;
                s.change(l, i, texts, focus)
            })?;
        }
        Ok(Flash::Done(n, lacking))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(columns: &[&[&str]], examples: &[(u32, &str)]) -> (Flash, Vec<String>) {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let (rows, c) = (columns[0].len() as u32, columns.len() as u32);
        let mut v: Vec<(u32, u32, String)> = columns.iter().enumerate().flat_map(|(c, x)| x.iter().enumerate().map(move |(f, t)| (f as u32, c as u32, t.to_string()))).collect();
        v.extend(examples.iter().map(|(f, t)| (*f, c, t.to_string())));
        e.write(&mut l, 0, v).unwrap();
        let block = Range { f0: 0, c0: 0, f1: rows - 1, c1: c };
        let before = e.version();
        let r = e.flash_fill(&mut l, 0, (examples.last().map_or(0, |x| x.0) + 1, c), block, false).unwrap();
        let out = (0..rows).map(|f| l.visible(&l.sheets[0], f, c)).collect();
        if matches!(r, Flash::Done(..)) {
            // One step back leaves only the examples.
            e.undo(&mut l, false);
        } else {
            assert_eq!(e.version(), before, "nothing is written");
        }
        assert_eq!((0..rows).filter(|f| !l.visible(&l.sheets[0], *f, c).is_empty()).count(), examples.len());
        (r, out)
    }
    const NAMES: &[&str] = &["Juan García", "Ana Pérez", "José Núñez", "Marta Gil"];

    #[test]
    fn the_everyday_ones() {
        let done = |columns: &[&[&str]], examples: &[(u32, &str)], wanted: &[&str]| {
            let (r, v) = fill(columns, examples);
            assert_eq!(r, Flash::Done(wanted.len() - examples.len(), 0), "{examples:?} {v:?}");
            assert_eq!(v, wanted);
        };
        done(&[NAMES], &[(0, "Juan")], &["Juan", "Ana", "José", "Marta"]);
        done(&[NAMES], &[(0, "García")], &["García", "Pérez", "Núñez", "Gil"]);
        done(&[NAMES], &[(0, "J.G.")], &["J.G.", "A.P.", "J.N.", "M.G."]);
        done(&[NAMES], &[(0, "García, Juan")], &["García, Juan", "Pérez, Ana", "Núñez, José", "Gil, Marta"]);
        done(&[NAMES], &[(0, "JUAN GARCÍA")], &["JUAN GARCÍA", "ANA PÉREZ", "JOSÉ NÚÑEZ", "MARTA GIL"]);
        done(&[&["JUAN GARCÍA", "ANA PÉREZ", "JOSÉ NÚÑEZ"]], &[(0, "Juan García")], &["Juan García", "Ana Pérez", "José Núñez"]);
        done(&[&["Juan", "Ana", "José"], &["García", "Pérez", "Núñez"]], &[(0, "Juan García")], &["Juan García", "Ana Pérez", "José Núñez"]);
        done(&[&["ana@uno.es", "luis.gil@dos.com", "eva@tres.net"]], &[(0, "uno.es")], &["uno.es", "dos.com", "tres.net"]);
        done(&[&["REF-0012-A", "REF-0345-B", "REF-6789-C"]], &[(0, "A")], &["A", "B", "C"]);
        done(&[&["12345678Z", "87654321X", "11111111H"]], &[(0, "12345678-Z")], &["12345678-Z", "87654321-X", "11111111-H"]);
        done(&[&["612345678", "698765432", "655443322"]], &[(0, "612 345 678")], &["612 345 678", "698 765 432", "655 443 322"]);
    }
    #[test]
    fn it_asks_instead_of_guessing() {
        // Is it the second word or the last one?
        let v = &["Juan García", "Ana María López", "Luis Gil"];
        assert_eq!(fill(&[v], &[(0, "García")]).0, Flash::Doubt(1, 1));
        assert_eq!(fill(&[v], &[(0, "García"), (1, "López")]), (Flash::Done(1, 0), vec!["García".into(), "López".into(), "Gil".into()]));
        // With the accent or without it?
        assert_eq!(fill(&[NAMES], &[(0, "juan@uno.es")]).0, Flash::Doubt(2, 1));
        assert_eq!(fill(&[NAMES], &[(0, "juan@uno.es"), (2, "jose@uno.es")]).1, ["juan@uno.es", "ana@uno.es", "jose@uno.es", "marta@uno.es"]);
        // 05 may be 5, or its last figure.
        assert_eq!(fill(&[&["a05", "a12", "a07"]], &[(0, "5")]).0, Flash::Doubt(1, 1));
        // Nothing to do with the rest of the row, not enough, and nothing left.
        assert_eq!(fill(&[NAMES], &[(0, "coche")]).0, Flash::NoRule);
        assert_eq!(fill(&[NAMES], &[(0, "Juan"), (1, "Pérez")]).0, Flash::NoRule);
        assert_eq!(fill(&[NAMES], &[]).0, Flash::Empty);
        assert_eq!(fill(&[&["a", "b"]], &[(0, "a"), (1, "b")]).0, Flash::Full);
    }
    #[test]
    fn titles_gaps_and_numbers() {
        // The title of the column does not get in the way.
        let names = &["Nombre completo", "Juan García", "Ana Pérez", "Eva Gil"];
        assert_eq!(fill(&[names], &[(0, "Pila"), (1, "Juan")]).1, ["Pila", "Juan", "Ana", "Eva"]);
        assert_eq!(fill(&[names], &[(1, "Juan")]).1, ["", "Juan", "Ana", "Eva"], "nothing is put above");
        // A row without what is asked stays empty, and it is said.
        assert_eq!(fill(&[&["a-1", "b-2", "c", "d-4"]], &[(0, "a")]).0, Flash::Done(3, 0));
        let r = fill(&[&["uno 1.", "dos 2.", "tres", "seis 6."]], &[(0, "k1")]);
        assert_eq!(r, (Flash::Done(2, 1), vec!["k1".into(), "k2".into(), "".into(), "k6".into()]));
    }
    #[test]
    fn it_does_not_take_long() {
        let v: Vec<String> = (0..20_000).map(|i| format!("Nombre{i} Apellido{i} Segundo{i}")).collect();
        let v: Vec<&str> = v.iter().map(|s| &**s).collect();
        let t = testdir::CpuTimer::start();
        assert_eq!(fill(&[&v], &[(0, "Apellido0, Nombre0")]).0, Flash::Done(19_999, 0));
        assert!(t.elapsed().as_secs() < 3, "{:?}", t.elapsed());
        // Long and with the same letter over and over.
        let long = "a".repeat(390);
        assert_eq!(fill(&[&[&long, &long, "b"]], &[(0, &long[..380])]).0, Flash::Done(1, 1));
        // Many columns, all long and alike: nearly every piece of them is in the result.
        let figures = "1234567890 ".repeat(30);
        let column = vec![figures.trim_end(); 2500];
        let t = testdir::CpuTimer::start();
        assert_eq!(fill(&[&column[..]; 12], &[(0, &figures[..21])]).0, Flash::Done(2499, 0));
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    }
    #[test]
    fn what_is_made_is_not_a_formula() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let v = ["a:'=2+x", "b:=1+1", "c:'5", "d:34", "e:TRUE", "f:12"];
        e.write(&mut l, 0, v.iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).chain([(0, 1, "''=2+x".into()), (5, 1, "12".into())]).collect()).unwrap();
        let before = e.version();
        let r = e.flash_fill(&mut l, 0, (1, 1), Range { f0: 0, c0: 0, f1: 5, c1: 1 }, false).unwrap();
        assert_eq!(r, Flash::Done(4, 0));
        let h = &l.sheets[0];
        assert_eq!((0..6).map(|f| l.visible(h, f, 1)).collect::<Vec<_>>(), ["'=2+x", "=1+1", "'5", "34", "TRUE", "12"]);
        assert!(h.formulas.is_empty());
        assert_eq!((0..6).filter(|f| h.cell(*f, 1).unwrap().kind == Kind::Num).count(), 2);
        e.undo(&mut l, false);
        assert_eq!(e.version(), before);
    }
    #[test]
    fn covered_cells_are_not_filled() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let names = ["Juan García", "Ana Pérez", "José Núñez", "Marta Gil", "Eva Sanz"];
        e.write(&mut l, 0, names.iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).chain([(0, 1, "Juan".into())]).collect()).unwrap();
        e.merge(&mut l, 0, Range::read("B2:B3").unwrap()).unwrap();
        e.merge(&mut l, 0, Range::read("A4:B4").unwrap()).unwrap();
        assert_eq!(e.flash_fill(&mut l, 0, (1, 1), Range { f0: 0, c0: 0, f1: 4, c1: 1 }, false).unwrap(), Flash::Done(2, 0));
        let h = &l.sheets[0];
        assert_eq!((0..5).map(|f| l.visible(h, f, 1)).collect::<Vec<_>>(), ["Juan", "Ana", "", "", "Eva"]);
    }
}

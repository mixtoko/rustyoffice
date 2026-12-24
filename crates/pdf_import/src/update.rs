//! The incremental updates of a file read strictly (ISO 32000-2, 7.5.6): what comes after a
//! signed revision must be only objects, their cross-references and nothing else, written in a
//! way every reader takes the same. The rest of the crate reads broken files as well as it
//! can; here anything that is not as it should be is an error, since two readers may then see
//! two different documents.
use ooxml::light_sort::LightSort as _;
use crate::file::{Entry, File};
use crate::object::{is_white, Dict, Lexer, Obj, Stream, Tok};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Why an update is not taken, in English.
pub(crate) type Why = String;

fn no<T>(s: &str) -> Result<T, Why> {
    Err(s.to_string())
}

/// Work left, shared by everything that is compared in a file.
pub(crate) struct Budget(Cell<u64>);

impl Budget {
    pub fn new(n: u64) -> Budget {
        Budget(Cell::new(n))
    }
    pub fn spend(&self, n: usize) -> Result<(), Why> {
        let left = self.0.get().saturating_sub(n as u64 + 1);
        self.0.set(left);
        if left == 0 {
            return no("the file has too much to compare");
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn left(&self) -> u64 {
        self.0.get()
    }
}

/// One cross-reference section of an update.
#[derive(Default)]
struct Section {
    /// Number, generation and place of each object.
    rows: Vec<(u32, u32, Entry)>,
    /// Where it ends.
    end: usize,
    /// The number of the stream it is, if it is one.
    stream: Option<u32>,
}

/// What the updates define.
pub(crate) struct Updates {
    /// By number: the section that defines it now (0 is the newest) and its generation.
    pub numbers: HashMap<u32, (usize, u32)>,
}

/// Every reader takes the same from `o`: no dictionary has a key twice, nor is a number too
/// large for some.
pub(crate) fn clear(o: &Obj, budget: &Budget) -> Result<(), Why> {
    let mut stack = vec![o];
    // Others keep whole numbers in 32 bits: a larger one is another number for them.
    let fits = |o: &Obj| match o {
        Obj::Int(n) => i32::try_from(*n).is_ok(),
        Obj::Real(r) => r.abs() < 2147483648.,
        _ => true,
    };
    let dict = |d: &Dict| -> Result<(), Why> {
        budget.spend(d.0.len())?;
        // Those with more keys are sorted when they are read, and said to have lost some.
        if d.0.len() <= 32 && d.0.iter().enumerate().any(|(i, (k, _))| d.0[..i].iter().any(|x| x.0 == *k)) {
            return no("a dictionary has the same key twice");
        }
        Ok(())
    };
    while let Some(o) = stack.pop() {
        if !fits(o) {
            return no("a number is too large for other readers");
        }
        match o {
            Obj::Array(a) => {
                budget.spend(a.len())?;
                if !a.iter().all(fits) {
                    return no("a number is too large for other readers");
                }
                stack.extend(a.iter().filter(|x| matches!(x, Obj::Array(_) | Obj::Dict(_))));
            }
            Obj::Dict(d) => {
                dict(d)?;
                stack.extend(d.0.iter().map(|x| &x.1));
            }
            Obj::Stream(s) => {
                dict(&s.dict)?;
                stack.extend(s.dict.0.iter().map(|x| &x.1));
            }
            _ => {}
        }
    }
    Ok(())
}

fn whole(l: &Lexer, o: &Obj, budget: &Budget) -> Result<(), Why> {
    if l.lossy || l.odd || l.cut {
        return no("an object that was changed is not well written");
    }
    clear(o, budget)
}

/// The object at `off` of a signed revision that is changed later is written in a way every
/// reader takes the same (its end and its data do not matter).
pub(crate) fn plain(f: &File, off: usize, budget: &Budget) -> Result<(), Why> {
    let mut l = Lexer::new(f.data(), off);
    let _ = (l.token(), l.token(), l.token());
    match l.object(0) {
        Some(o) => whole(&l, &o, budget),
        None => no("an object of the signed revision cannot be read"),
    }
}

/// `N G obj … endobj` at `off`: its number, its generation, the object (of a stream, its data
/// only if it is needed: object and cross-reference streams) and where it ends.
fn object(f: &File, off: usize, budget: &Budget) -> Result<(u32, u32, Obj, usize), Why> {
    const BAD: &str = "an object of an update is not well written";
    let b = f.data();
    if !b.get(off).is_some_and(u8::is_ascii_digit) {
        return no("the cross-reference of an update does not point at an object");
    }
    let mut l = Lexer::new(b, off);
    let (n, g) = match (l.token(), l.token(), l.token()) {
        (Some(Tok::Obj(Obj::Int(n))), Some(Tok::Obj(Obj::Int(g))), Some(Tok::Keyword(k))) if k == b"obj" && (1..=u32::MAX as i64).contains(&n) && (0..=65535).contains(&g) => (n as u32, g as u32),
        _ => return no("the cross-reference of an update does not point at an object"),
    };
    let Some(o) = l.object(0) else { return no(BAD) };
    whole(&l, &o, budget)?;
    budget.spend((l.pos - off) / 16)?;
    let o = match (o, l.token()) {
        (o, Some(Tok::Keyword(k))) if k == b"endobj" => return Ok((n, g, o, l.pos)),
        (Obj::Dict(d), Some(Tok::Keyword(k))) if k == b"stream" => {
            let start = match b.get(l.pos..) {
                Some([b'\r', b'\n', ..]) => l.pos + 2,
                Some([b'\n', ..]) => l.pos + 1,
                _ => return no(BAD),
            };
            let len = match d.get(b"Length") {
                Some(Obj::Int(n)) => *n,
                Some(r @ Obj::Ref(..)) => match *f.resolve(r) {
                    Obj::Int(n) => n,
                    _ => return no(BAD),
                },
                _ => return no(BAD),
            };
            let end = usize::try_from(len).ok().and_then(|n| start.checked_add(n)).filter(|e| *e <= b.len());
            let Some(end) = end else { return no(BAD) };
            l.pos = end;
            l.skip_white();
            if !b[l.pos..].starts_with(b"endstream") {
                return no(BAD);
            }
            l.pos += 9;
            let kind = d.get(b"Type").and_then(Obj::as_name);
            let raw = if matches!(kind, Some(b"ObjStm" | b"XRef")) { b[start..end].to_vec() } else { vec![] };
            Obj::Stream(Rc::new(Stream { dict: d, raw }))
        }
        _ => return no(BAD),
    };
    match l.token() {
        Some(Tok::Keyword(k)) if k == b"endobj" => Ok((n, g, o, l.pos)),
        _ => no(BAD),
    }
}

/// The structure of a file is in its own dictionaries, not in objects that may change.
fn direct(d: &Dict, keys: &[&[u8]]) -> bool {
    keys.iter().all(|k| match d.get(k) {
        Some(Obj::Ref(..)) => false,
        Some(Obj::Array(a)) => a.iter().all(|x| match x {
            Obj::Ref(..) => false,
            Obj::Dict(d) => d.0.iter().all(|(_, v)| !matches!(v, Obj::Ref(..))),
            _ => true,
        }),
        Some(Obj::Dict(d)) => d.0.iter().all(|(_, v)| !matches!(v, Obj::Ref(..))),
        _ => true,
    })
}

/// How a structure stream is encoded, if it says it, is said plainly.
fn encoded(d: &Dict) -> bool {
    let fine = |o: &Obj| matches!(o, Obj::Name(_) | Obj::Dict(_));
    direct(d, &[b"Filter", b"DecodeParms"])
        && [&b"Filter"[..], b"DecodeParms"].iter().all(|k| match d.get(k) {
            None => true,
            Some(Obj::Array(a)) => a.iter().all(fine),
            Some(o) => fine(o),
        })
}

/// The largest object number, and the largest size, that common readers take.
const LAST_NUMBER: u32 = 8_388_607;
/// White space together outside objects, at most: more than this can only be there to push the
/// end of the file away from where readers look for it.
pub(crate) const MAX_WHITE: usize = 32;

/// After the end of line at the start of `b`, if there is one.
fn line(b: &[u8]) -> Option<&[u8]> {
    b.strip_prefix(b"\r\n").or(b.strip_prefix(b"\n")).or(b.strip_prefix(b"\r"))
}

/// `startxref`, a number and `%%EOF`, each in its line and nothing else: the number and what
/// follows (after one end of line, if there is one).
fn tail(b: &[u8]) -> Option<(usize, &[u8])> {
    let b = line(b.strip_prefix(b"startxref")?)?;
    let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
    let at = std::str::from_utf8(&b[..n]).ok().filter(|_| n <= 10)?.parse().ok()?;
    let b = line(&b[n..])?.strip_prefix(b"%%EOF")?;
    Some((at, line(b).unwrap_or(b)))
}

const TRAILER: [&[u8]; 6] = [b"Size", b"Prev", b"W", b"Index", b"Filter", b"DecodeParms"];

/// The entries of a classic table at `off`, each of exactly 20 bytes, and its trailer.
fn table(f: &File, off: usize, budget: &Budget) -> Result<(Section, Dict), Why> {
    const BAD: &str = "the cross-reference of an update is not well written";
    let b = f.data();
    let mut l = Lexer::new(b, off + 4);
    let mut s = Section::default();
    let digits = |x: &[u8]| -> Option<u64> { x.iter().all(u8::is_ascii_digit).then(|| x.iter().fold(0, |a, c| a * 10 + (c - b'0') as u64)) };
    loop {
        match l.token() {
            Some(Tok::Keyword(k)) if k == b"trailer" => break,
            Some(Tok::Obj(Obj::Int(first))) if (0..=u32::MAX as i64).contains(&first) => {
                let Some(Tok::Obj(Obj::Int(n @ 1..))) = l.token() else { return no(BAD) };
                l.skip_white();
                let Some(rows) = usize::try_from(n).ok().and_then(|n| n.checked_mul(20)).and_then(|n| b.get(l.pos..l.pos.checked_add(n)?)) else { return no(BAD) };
                budget.spend(rows.len() / 20)?;
                for (i, r) in rows.chunks_exact(20).enumerate() {
                    let (Some(o), Some(g)) = (digits(&r[..10]), digits(&r[11..16])) else { return no(BAD) };
                    if r[10] != b' ' || r[16] != b' ' || !matches!(&r[18..], b" \n" | b" \r" | b"\r\n") || first + i as i64 > u32::MAX as i64 {
                        return no(BAD);
                    }
                    let at = match r[17] {
                        b'n' => Entry::At(o as usize),
                        b'f' => Entry::At(usize::MAX),
                        _ => return no(BAD),
                    };
                    s.rows.push(((first + i as i64) as u32, g as u32, at));
                }
                l.pos += rows.len();
            }
            _ => return no(BAD),
        }
    }
    let Some(o) = l.object(0) else { return no(BAD) };
    whole(&l, &o, budget)?;
    s.end = l.pos;
    match o {
        Obj::Dict(d) => Ok((s, d)),
        _ => no(BAD),
    }
}

/// The entries of a cross-reference stream at `off`, and its dictionary.
fn stream(f: &File, off: usize, budget: &Budget) -> Result<(Section, Dict), Why> {
    const BAD: &str = "the cross-reference of an update is not well written";
    let (n, g, o, end) = object(f, off, budget)?;
    let Some(st) = o.as_stream().filter(|s| g == 0 && s.dict.get(b"Type").and_then(Obj::as_name) == Some(b"XRef")) else { return no(BAD) };
    let d = &st.dict;
    let int = |o: &Obj| match o {
        Obj::Int(n) => usize::try_from(*n).ok(),
        _ => None,
    };
    let ints = |k: &[u8]| -> Option<Vec<usize>> { d.get(k)?.as_array()?.iter().map(int).collect() };
    let Some(size) = d.get(b"Size").and_then(int) else { return no(BAD) };
    let Some(w) = ints(b"W").filter(|w| w.len() == 3 && w[0] <= 1 && (1..=4).contains(&w[1]) && w[2] <= 4) else { return no(BAD) };
    let index = if d.get(b"Index").is_some() { ints(b"Index") } else { Some(vec![0, size]) };
    let Some(index) = index.filter(|x| x.len() % 2 == 0 && direct(d, &TRAILER) && encoded(d)) else { return no(BAD) };
    let Some((data, crate::filters::Codec::None)) = f.decode(st) else { return no(BAD) };
    let row = w.iter().sum::<usize>();
    let total = index.chunks_exact(2).try_fold(0usize, |a, x| a.checked_add(x[1]));
    if data.len() % row != 0 || total != Some(data.len() / row) {
        return no(BAD);
    }
    budget.spend(data.len() / row)?;
    let mut s = Section { end, stream: Some(n), ..Default::default() };
    let field = |r: &[u8]| r.iter().fold(0u64, |a, c| a << 8 | *c as u64);
    let mut rows = data.chunks_exact(row);
    for pair in index.chunks_exact(2) {
        for k in 0..pair[1] {
            let (Some(r), Some(n)) = (rows.next(), pair[0].checked_add(k).and_then(|n| u32::try_from(n).ok())) else { return no(BAD) };
            let t = if w[0] == 0 { 1 } else { field(&r[..w[0]]) };
            let (a, c) = (field(&r[w[0]..w[0] + w[1]]), field(&r[w[0] + w[1]..]));
            let (Ok(a), Ok(c)) = (usize::try_from(a), u32::try_from(c)) else { return no(BAD) };
            s.rows.push(match t {
                0 => (n, c, Entry::At(usize::MAX)),
                1 => (n, c, Entry::At(a)),
                2 => (n, 0, Entry::In(u32::try_from(a).map_err(|_| BAD.to_string())?, c)),
                _ => return no(BAD),
            });
        }
    }
    Ok((s, st.dict.clone()))
}

/// The numbers of the objects in an object stream, in order, each of them well written.
fn inside(f: &File, s: &Stream, budget: &Budget) -> Result<Vec<u32>, Why> {
    const BAD: &str = "an object stream of an update is not well written";
    let int = |k: &[u8]| match s.dict.get(k) {
        Some(Obj::Int(n)) => usize::try_from(*n).ok(),
        _ => None,
    };
    let (Some(n), Some(first)) = (int(b"N"), int(b"First")) else { return no(BAD) };
    if !encoded(&s.dict) {
        return no(BAD);
    }
    let Some((data, crate::filters::Codec::None)) = f.decode(s) else { return no(BAD) };
    budget.spend(data.len() / 16)?;
    let mut l = Lexer::new(&data, 0);
    let mut v = vec![];
    for _ in 0..n {
        budget.spend(1)?;
        match (l.token(), l.token()) {
            (Some(Tok::Obj(Obj::Int(n))), Some(Tok::Obj(Obj::Int(o)))) if (1..=u32::MAX as i64).contains(&n) && o >= 0 => v.push((n as u32, first.saturating_add(o as usize))),
            _ => return no(BAD),
        }
    }
    let mut from = l.pos.max(first);
    if l.pos > first {
        return no(BAD);
    }
    for (_, o) in &v {
        if *o < from || *o >= data.len() {
            return no(BAD);
        }
        l.pos = *o;
        let Some(x) = l.object(0) else { return no(BAD) };
        whole(&l, &x, budget)?;
        from = l.pos;
    }
    Ok(v.into_iter().map(|x| x.0).collect())
}

/// Reads what comes after `end`, where a revision ends: `later` are the cross-reference
/// sections there, newest first, and `size` and `root` what the trailer of that revision says.
pub(crate) fn read(f: &File, end: usize, later: &[usize], last: usize, old: &Dict, budget: &Budget) -> Result<Updates, Why> {
    let b = f.data();
    let mut out = Updates { numbers: HashMap::new() };
    // Where each object is: its number, its generation and its section.
    let mut placed: HashMap<usize, (u32, u32, usize)> = HashMap::new();
    let mut ends: HashMap<usize, usize> = HashMap::new();
    // Object streams: section and number, with the objects said to be in each.
    let mut packed: HashMap<(usize, u32), Vec<(u32, u32)>> = HashMap::new();
    let size = |d: &Dict| match d.get(b"Size") {
        Some(Obj::Int(n)) if (1..=LAST_NUMBER as i64 + 1).contains(n) => Ok(*n as u32),
        _ => no("a trailer does not say its size"),
    };
    let mut least = size(old)?;
    for (i, &off) in later.iter().enumerate().rev() {
        if off < end {
            return no("an update uses a cross-reference that is not its own");
        }
        let (s, t) = if b[off.min(b.len())..].starts_with(b"xref") { table(f, off, budget)? } else { stream(f, off, budget)? };
        if t.get(b"XRefStm").is_some() {
            return no("an update has two cross-references");
        }
        let n = size(&t)?;
        if n < least {
            return no("an update has fewer objects than there were");
        }
        least = n;
        let prev = later.get(i + 1).copied().unwrap_or(last);
        if t.get(b"Prev") != Some(&Obj::Int(prev as i64)) || t.get(b"Root") != old.get(b"Root") || t.get(b"Encrypt") != old.get(b"Encrypt") || !direct(&t, &TRAILER) {
            return no("the document catalog was replaced");
        }
        let mut seen = HashSet::new();
        for &(num, g, e) in &s.rows {
            if !seen.insert(num) {
                return no("an update defines an object twice");
            }
            if num > LAST_NUMBER || num >= n && s.stream != Some(num) || num == 0 && e != Entry::At(usize::MAX) {
                return no("an update defines an object out of its size");
            }
            match e {
                Entry::At(usize::MAX) => {}
                Entry::At(o) => {
                    if o < end || placed.insert(o, (num, g, i)).is_some() {
                        return no("an update points at what is not in it");
                    }
                }
                Entry::In(s, k) => packed.entry((i, s)).or_default().push((k, num)),
            }
            if num > 0 {
                // From the oldest to the newest.
                out.numbers.insert(num, (i, g));
            }
        }
        if let Some(n) = s.stream {
            if n > LAST_NUMBER {
                return no("an update defines an object out of its size");
            }
            // Its own entry may be missing.
            match placed.get(&off) {
                Some(&(m, 0, j)) if m == n && j == i => {}
                None if !seen.contains(&n) => {
                    placed.insert(off, (n, 0, i));
                    out.numbers.insert(n, (i, 0));
                }
                _ => return no("an update defines an object twice"),
            }
        }
        ends.insert(off, s.end);
    }
    // Every byte of the update is one of those objects, or a cross-reference.
    if end > 0 && end < b.len() && !is_white(b[end - 1]) && !is_white(b[end]) {
        return no("the update is not apart from what was signed");
    }
    let mut pos = end;
    let mut start = None;
    let mut closed = false;
    loop {
        let from = pos;
        while b.get(pos).is_some_and(|c| is_white(*c)) {
            pos += 1;
        }
        if pos - from > if closed { 0 } else { MAX_WHITE } {
            return no("an update has too much white space");
        }
        let Some(rest) = b.get(pos..).filter(|r| !r.is_empty()) else { break };
        budget.spend(1)?;
        closed = false;
        if rest[0] == b'%' {
            let n = rest.iter().position(|c| matches!(c, b'\n' | b'\r')).unwrap_or(rest.len());
            let line = &rest[..n];
            budget.spend(n / 16)?;
            if [&b"obj"[..], b"xref", b"trailer"].iter().any(|w| line.windows(w.len()).any(|x| x == *w)) {
                return no("an update has something hidden in a comment");
            }
            pos += n;
            continue;
        }
        if rest.starts_with(b"startxref") {
            match tail(rest) {
                Some((n, after)) if later.contains(&n) => {
                    start = Some(n);
                    pos = b.len() - after.len();
                    closed = true;
                }
                _ => return no("an update does not end as it should"),
            }
            continue;
        }
        if rest.starts_with(b"xref") {
            match ends.remove(&pos) {
                Some(e) => pos = e,
                None => return no("an update has a cross-reference that is not used"),
            }
            continue;
        }
        let Some((num, g, i)) = placed.remove(&pos) else { return no("an update has something without a cross-reference") };
        let (n, h, o, e) = object(f, pos, budget)?;
        if (n, h) != (num, g) {
            return no("the cross-reference of an update points at another object");
        }
        if let Some(s) = o.as_stream().filter(|s| s.dict.get(b"Type").and_then(Obj::as_name) == Some(b"ObjStm")) {
            let has = inside(f, s, budget)?;
            let mut said = packed.remove(&(i, num)).unwrap_or_default();
            said.light_sort();
            if h != 0 || said.len() != has.len() || said.iter().zip(&has).enumerate().any(|(i, ((k, n), m))| *k as usize != i || n != m) {
                return no("an object stream of an update has other objects than it should");
            }
        }
        ends.remove(&pos);
        pos = e;
    }
    if !closed || start != later.first().copied() || !placed.is_empty() || !ends.is_empty() || !packed.is_empty() {
        return no("an update does not end as it should");
    }
    Ok(out)
}

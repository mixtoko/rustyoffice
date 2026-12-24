//! What a file would be if its cross-reference were lost. Readers that do not like something
//! of a file look for every `N G obj` in it and keep the last of each number: an object that
//! no cross-reference lists is then shown, although nothing pointed at it when the file was
//! signed. A signed revision is only what it seems if both ways of reading it agree.
use ooxml::light_sort::LightSort as _;
use crate::file::{Entry, File};
use crate::object::{is_white, Dict, Lexer, Obj, Tok};
use crate::update::{Budget, Why};
use std::collections::{HashMap, HashSet};

fn no<T>(s: &str) -> Result<T, Why> {
    Err(s.to_string())
}

/// What is found at one place of the file.
enum Kind {
    /// `N G obj`: number, generation and what matters of its dictionary.
    Object(u32, u32, What),
    Trailer(What),
    /// It looks like an object to some readers, but its header is not a plain one.
    Unclear,
}

#[derive(Default)]
struct What {
    /// It is not read the same by everybody.
    unclear: bool,
    /// It is an object stream.
    stream: bool,
    catalog: bool,
    /// `/Root` and `/Encrypt`, of trailers and cross-reference streams.
    root: Option<(Option<Obj>, Option<Obj>)>,
}

struct Place {
    start: usize,
    /// Where its keyword ends.
    end: usize,
    kind: Kind,
}

/// Everything in the bytes of a file that a reader without its cross-reference would find.
pub(crate) struct Places(Vec<Place>);

/// Whether the word at `i`, of `n` bytes, is a token of its own.
fn alone(b: &[u8], i: usize, n: usize) -> bool {
    let edge = |c: Option<&u8>| c.is_none_or(|c| is_white(*c) || crate::object::is_delim(*c));
    edge(i.checked_sub(1).and_then(|i| b.get(i))) && edge(b.get(i + n))
}

/// The header before the keyword `obj` at `i`: where it starts, its number and generation.
/// `Err(true)`: something else that some readers may take for one.
fn header(b: &[u8], i: usize) -> Result<(usize, u32, u32), bool> {
    let mut j = i;
    // Longer headers than this are not read by anybody, and make this take long.
    let least = i.saturating_sub(256);
    let mut back = |f: fn(&u8) -> bool| {
        let e = j;
        while j > least && f(&b[j - 1]) {
            j -= 1;
        }
        (j, e)
    };
    let (gap, _) = back(|c| is_white(*c));
    let (g, ge) = back(u8::is_ascii_digit);
    let (space, _) = back(|c| is_white(*c));
    let (n, ne) = back(u8::is_ascii_digit);
    if g == ge || space == g || n == ne {
        return Err(gap < i && alone(b, i, 3));
    }
    let number = |a: usize, z: usize| std::str::from_utf8(&b[a..z]).ok().and_then(|s| s.parse::<u32>().ok());
    match (number(n, ne), number(g, ge)) {
        (Some(x), Some(y)) if gap < i && n > least => Ok((n, x, y)),
        _ => Err(true),
    }
}

/// The dictionary after `pos`, if there is one.
fn what(b: &[u8], pos: usize, trailer: bool, budget: &Budget) -> Result<What, Why> {
    let mut l = Lexer::new(b, pos);
    let mut w = What::default();
    l.skip_white();
    if !b[l.pos..].starts_with(b"<<") {
        budget.spend((l.pos - pos) / 4)?;
        return Ok(w);
    }
    let o = l.object(0);
    budget.spend((l.pos - pos) / 4)?;
    let Some(Obj::Dict(d)) = o else { return Ok(w) };
    w.unclear = l.lossy || l.cut;
    // With a key twice, any of its values may be the one others take.
    let is = |t: &[u8]| d.0.iter().any(|(k, v)| k == b"Type" && v.as_name() == Some(t));
    let twice = |d: &Dict, k: &[u8]| d.0.iter().filter(|x| x.0 == k).count() > 1;
    w.catalog = is(b"Catalog");
    if trailer || is(b"XRef") {
        w.unclear |= twice(&d, b"Root") || twice(&d, b"Encrypt");
        w.root = Some((d.get(b"Root").cloned(), d.get(b"Encrypt").cloned()));
    }
    if l.token() == Some(Tok::Keyword(b"stream".to_vec())) {
        w.stream = is(b"ObjStm");
        w.unclear |= matches!(d.get(b"Type"), Some(Obj::Ref(..)));
    }
    Ok(w)
}

impl Places {
    /// Looks at the bytes of a file, from its header.
    pub fn find(b: &[u8], budget: &Budget) -> Result<Places, Why> {
        budget.spend(b.len() / 64)?;
        let mut v = vec![];
        for i in memchr::memmem::find_iter(b, b"obj") {
            if b[..i].ends_with(b"end") {
                continue;
            }
            let end = i + 3;
            budget.spend(1)?;
            v.push(match header(b, i) {
                Ok((start, n, g)) => Place { start, end, kind: Kind::Object(n, g, what(b, end, false, budget)?) },
                Err(true) => Place { start: i, end, kind: Kind::Unclear },
                Err(false) => continue,
            });
        }
        for i in memchr::memmem::find_iter(b, b"trailer") {
            budget.spend(1)?;
            let w = what(b, i + 7, true, budget)?;
            if w.root.is_some() {
                v.push(Place { start: i, end: i + 7, kind: Kind::Trailer(w) });
            }
        }
        v.light_sort_by_key(|p| p.start);
        Ok(Places(v))
    }

    /// `f`, which is the first bytes of the file these are of, is the same read by its
    /// cross-reference and without it.
    pub fn agree(&self, f: &File, budget: &Budget) -> Result<(), Why> {
        const HIDDEN: &str = "there is an object that the cross-reference does not list";
        const OTHER: &str = "without its cross-reference the file would be another";
        let end = f.data().len();
        let chain: HashSet<usize> = f.chain.iter().copied().collect();
        // What any section says is at each place, and in each object stream.
        let mut at: HashMap<usize, (u32, u32)> = HashMap::new();
        let mut within: HashSet<(u32, u32, u32)> = HashSet::new();
        for off in &f.chain {
            let mut n = 0;
            let mut twice = false;
            let t = f.rows(*off, usize::MAX, &mut |m, g, e| {
                n += 1;
                match e {
                    Entry::At(usize::MAX) => {}
                    Entry::At(o) => twice |= at.insert(o, (m, g)).is_some_and(|x| x != (m, g)),
                    Entry::In(s, k) => {
                        within.insert((s, k, m));
                    }
                }
            });
            budget.spend(n)?;
            if t.is_none() || twice {
                return no(OTHER);
            }
        }
        let root = f.trailer.get(b"Root");
        let encrypt = f.trailer.get(b"Encrypt");
        let same = |w: &What| w.root.as_ref().is_none_or(|(r, e)| (r.is_none() || r.as_ref() == root) && (e.is_none() || e.as_ref() == encrypt));
        let is_root = |n: u32| matches!(root, Some(Obj::Ref(r, _)) if *r == n);
        // The last of each number, as those readers find them.
        let mut last: HashMap<u32, (Entry, u32)> = HashMap::new();
        for p in self.0.iter().take_while(|p| p.start < end).filter(|p| p.end <= end) {
            budget.spend(1)?;
            let (n, g, w) = match &p.kind {
                Kind::Unclear => return no(HIDDEN),
                Kind::Trailer(w) if w.unclear || !same(w) => return no(OTHER),
                Kind::Trailer(_) => continue,
                Kind::Object(n, g, w) => (*n, *g, w),
            };
            match at.get(&p.start) {
                Some(x) if *x == (n, g) => {}
                // A cross-reference stream need not list itself.
                None if chain.contains(&p.start) => {}
                _ => return no(HIDDEN),
            }
            if w.unclear || !same(w) || w.catalog && !is_root(n) {
                return no(OTHER);
            }
            // Some readers keep the highest generation, wherever it is.
            if last.insert(n, (Entry::At(p.start), g)).is_some_and(|x| x.1 > g) {
                return no(OTHER);
            }
            if !w.stream {
                continue;
            }
            if f.entries().get(&n) != Some(&Entry::At(p.start)) {
                // Its number was given to another object: what is in it can no longer be told.
                return no(OTHER);
            }
            let Some((list, _)) = f.object_stream(n) else { return no(OTHER) };
            budget.spend(list.len())?;
            for (k, (m, _)) in list.iter().enumerate() {
                if !within.contains(&(n, k as u32, *m)) {
                    return no(HIDDEN);
                }
                if last.insert(*m, (Entry::In(n, k as u32), 0)).is_some_and(|x| x.1 > 0) {
                    return no(OTHER);
                }
                if f.entries().get(m) == Some(&Entry::In(n, k as u32)) && !is_root(*m) {
                    let o = f.get(*m);
                    if o.as_deref().and_then(Obj::as_dict).is_some_and(|d| d.0.iter().any(|(k, v)| k == b"Type" && v.as_name() == Some(b"Catalog"))) {
                        return no(OTHER);
                    }
                }
            }
        }
        for (n, (e, _)) in &last {
            match f.entries().get(n) {
                Some(x) if x == e => {}
                None if matches!(e, Entry::At(o) if chain.contains(o)) => {}
                _ => return no(OTHER),
            }
        }
        Ok(())
    }
}

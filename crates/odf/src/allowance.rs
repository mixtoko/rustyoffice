//! How much of what is kept of another format (`text::word_kept`, `slides::ppt_kept`…) goes in one document.
//!
//! What each element has is limited where it is read. But one style with a lot can be that of a hundred
//! thousand pieces of text, and in the other format each of them says it all. Here what is the same is in
//! memory once, and all that is written has a limit: from there on it is not kept, and it is said.
use std::borrow::Borrow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

/// What is kept in memory, and what is written, at most.
const MAX: usize = 32 << 20;
/// Up to here it takes about what the element that has it does, and is not counted.
const SMALL: usize = 200;
/// Said when something did not fit.
pub(crate) const FULL: &str = "El documento repite demasiadas veces lo que solo conoce su formato original: una parte no se guarda.";

/// The attributes of an ODF that have it.
const SAID: [&str; 3] = [" ro:word=\"", " ro:ppt=\"", " ro:fill=\""];

/// What is the same, once; and what two of them give together, by where they are: all of them stay
/// here, so nothing else is in their place.
pub(crate) struct Shared<T: ?Sized> {
    all: HashSet<Arc<T>>,
    pairs: HashMap<[usize; 2], Option<Arc<T>>>,
}
impl<T: ?Sized> Default for Shared<T> {
    fn default() -> Self {
        Shared { all: HashSet::new(), pairs: HashMap::new() }
    }
}
/// Where it is.
fn at<T: ?Sized>(x: &Arc<T>) -> usize {
    Arc::as_ptr(x) as *const u8 as usize
}
#[derive(Default)]
pub(crate) struct State {
    /// Conversions one inside another, for what a document has embedded.
    deep: usize,
    read: usize,
    written: usize,
    /// The addresses of `outside`, for all of it.
    links: Vec<Arc<str>>,
    link: HashMap<Arc<str>, usize>,
    /// The document is only one XML, and not a package.
    flat: bool,
    /// What is said of all of it, once.
    notes: Vec<&'static str>,
    full: bool,
    texts: Shared<str>,
    bits: Shared<[crate::text::word_kept::Bit]>,
    /// What an attribute says, once read, for each table that it is read with.
    said: HashMap<usize, HashMap<Box<str>, Option<Arc<str>>>>,
}
impl State {
    fn take(&mut self, n: usize, written: bool) -> bool {
        if self.deep == 0 || n <= SMALL {
            return true;
        }
        let all = if written { &mut self.written } else { &mut self.read };
        if *all + n > MAX {
            self.full = true;
            return false;
        }
        *all += n;
        true
    }
}
thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}
struct Inside;
impl Drop for Inside {
    fn drop(&mut self) {
        // What it had is dropped out of there.
        let _old = STATE.with_borrow_mut(|s| {
            s.deep -= 1;
            (s.deep == 0).then(|| std::mem::take(s))
        });
    }
}
/// A whole conversion, with those that it does of what it has inside.
pub(crate) fn whole(f: impl FnOnce() -> crate::ConvResult) -> crate::ConvResult {
    STATE.with_borrow_mut(|s| s.deep += 1);
    let _inside = Inside;
    let mut c = f()?;
    c.bytes = crate::outside::settle(c.bytes)?;
    STATE.with_borrow(|s| if s.deep == 1 {
        c.warnings.extend(s.notes.iter().map(|n| n.to_string()));
        c.warnings.extend(s.full.then(|| FULL.to_string()));
    });
    Ok(c)
}
/// A conversion of an ODF.
pub(crate) fn whole_of(odf: &[u8], f: impl FnOnce() -> crate::ConvResult) -> crate::ConvResult {
    whole(|| {
        STATE.with_borrow_mut(|s| s.flat |= s.deep == 1 && crate::slides::is_flat(odf));
        f()
    })
}
pub(crate) fn is_flat() -> bool {
    STATE.with_borrow(|s| s.flat)
}
/// Something that the document loses, to be said at the end.
pub(crate) fn say(note: &'static str) {
    STATE.with_borrow_mut(|s| if s.deep > 0 && !s.notes.contains(&note) {
        s.notes.push(note);
    });
}
/// The number of an address that is only named, among those of this conversion. None out of one.
pub(crate) fn linked(target: String, most: usize) -> Option<usize> {
    STATE.with_borrow_mut(|s| {
        if let Some(i) = s.link.get(&*target) {
            return Some(*i);
        }
        (s.deep > 0 && s.links.len() < most).then(|| {
            let target: Arc<str> = target.into();
            s.links.push(target.clone());
            s.link.insert(target, s.links.len() - 1);
            s.links.len() - 1
        })
    })
}
pub(crate) fn links() -> Vec<Arc<str>> {
    STATE.with_borrow(|s| s.links.clone())
}
/// Whether that many bytes more of these can be written.
pub(crate) fn write(n: usize) -> bool {
    STATE.with_borrow_mut(|s| s.take(n, true))
}

/// Of one of the two kinds that there are.
pub(crate) trait Piece: Hash + Eq + 'static {
    fn size(&self) -> usize;
    fn shared(s: &mut State) -> &mut Shared<Self>;
}
impl Piece for str {
    fn size(&self) -> usize {
        self.len()
    }
    fn shared(s: &mut State) -> &mut Shared<str> {
        &mut s.texts
    }
}
impl Piece for [crate::text::word_kept::Bit] {
    fn size(&self) -> usize {
        self.iter().map(|b| b.xml.len()).sum()
    }
    fn shared(s: &mut State) -> &mut Shared<Self> {
        &mut s.bits
    }
}
/// The one that there is already like that, or that one; none if there is no more room.
pub(crate) fn share<T: Piece + ?Sized>(x: impl Borrow<T> + Into<Arc<T>>) -> Option<Arc<T>> {
    STATE.with_borrow_mut(|s| {
        if s.deep == 0 {
            return Some(x.into());
        }
        if let Some(k) = T::shared(s).all.get(x.borrow()) {
            return Some(k.clone());
        }
        if !s.take(x.borrow().size(), false) {
            return None;
        }
        let x: Arc<T> = x.into();
        T::shared(s).all.insert(x.clone());
        Some(x)
    })
}
/// What `f` gives for those two, that is asked once. Without room it is that of `a`.
pub(crate) fn both<T: Piece + ?Sized>(a: &Arc<T>, b: &Arc<T>, f: impl FnOnce() -> Option<Arc<T>>) -> Option<Arc<T>> {
    let k = [at(a), at(b)];
    let known = STATE.with_borrow_mut(|s| (s.deep > 0).then(|| T::shared(s).pairs.get(&k).cloned()).flatten());
    known.unwrap_or_else(|| {
        let r = f().or_else(|| Some(a.clone()));
        STATE.with_borrow_mut(|s| {
            let all = T::shared(s);
            if all.all.contains(a) && all.all.contains(b) {
                all.pairs.insert(k, r.clone());
            }
        });
        r
    })
}
/// What `f` reads in an attribute, that is read once for all that have the same.
pub(crate) fn once<R>(rule: &'static R, s: &str, f: impl FnOnce() -> Option<Arc<str>>) -> Option<Arc<str>> {
    if s.len() <= SMALL {
        return f();
    }
    let k = rule as *const R as usize;
    if let Some(r) = STATE.with_borrow(|t| t.said.get(&k)?.get(s).cloned()) {
        return r;
    }
    let r = f();
    STATE.with_borrow_mut(|t| {
        if t.deep > 0 && r.as_ref().is_some_and(|r| t.texts.all.contains(r)) {
            t.said.entry(k).or_default().insert(s.into(), r.clone());
        }
    });
    r
}

/// The properties of a style that is written for the first time: without what is kept, if it does not fit.
pub(crate) fn style(body: &mut String) {
    let of = |s: &str, k: &str| s.find(k).and_then(|i| Some(i..i + k.len() + s[i + k.len()..].find('"')? + 1));
    let n: usize = SAID.iter().filter_map(|k| of(body, k)).map(|r| r.len()).sum();
    if n > SMALL && !write(n) {
        for k in SAID {
            while let Some(r) = of(body, k) {
                body.replace_range(r, "");
            }
        }
    }
}

#[cfg(test)]
#[path = "allowance_tests.rs"]
mod tests;

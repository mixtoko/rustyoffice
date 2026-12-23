//! Pictures of embedded objects that say nothing by themselves: those LibreOffice leaves in its
//! own format, and the dot of an object that comes without one. Each carries behind it which
//! content it is of and how big it is seen, and is painted from there when it is going to be
//! shown, not when the document is opened. The file is left as it was.
use crate::Package;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};

/// How LibreOffice's metafiles start.
pub const METAFILE: &[u8] = b"VCLMTF";
/// A transparent dot, for an object that comes without a picture.
pub const NO_PICTURE: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\x0bIDATx\xdac`\x00\x02\x00\x00\x05\x00\x01\xe9\xfa\xdc\xd8\x00\x00\x00\x00IEND\xaeB`\x82";
const MARK: &[u8] = b"\0ro-object:";
/// The content in 32 figures, and the width and the height in 8 each.
const TAIL: usize = MARK.len() + 48;
/// What the pictures already painted may take.
const MAX_PAINTED: usize = 128 << 20;
/// Documents one inside another that are painted, and how many inside of one.
const MAX_DEPTH: usize = 3;
const MAX_INSIDE: usize = 50;

pub type Bytes = Arc<Vec<u8>>;
/// Content and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub content: u128,
    size: [u32; 2],
}
impl Key {
    pub fn new(content: u128, (w, h): (f32, f32)) -> Key {
        let ok = |v: f32| if v.is_finite() { v.clamp(1., 5000.) } else { 1. };
        // What two units of measure make of one size is the same picture.
        Key { content, size: [ok(w), ok(h)].map(|v| ((v * 4.).round() / 4.).to_bits()) }
    }
    /// In points.
    pub fn size(&self) -> (f32, f32) {
        (f32::from_bits(self.size[0]), f32::from_bits(self.size[1]))
    }
}

/// Whether a picture says nothing here.
pub fn is(b: &[u8]) -> bool {
    b.starts_with(METAFILE) || b.starts_with(NO_PICTURE)
}
/// Tells contents apart (FNV-1a).
pub fn content(b: &[u8]) -> u128 {
    b.iter().fold(0x6c62272e07bb014262b821756295c58d, |h, c| (h ^ *c as u128).wrapping_mul(0x0000000001000000000000000000013B))
}
/// The picture with what it is of behind.
pub fn marked(picture: &[u8], k: &Key) -> Vec<u8> {
    let mut b = split(picture).0.to_vec();
    b.extend(MARK);
    b.extend(format!("{:032x}{:08x}{:08x}", k.content, k.size[0], k.size[1]).bytes());
    b
}
/// What a picture that says nothing is of, if it is known.
pub fn of(b: &[u8]) -> Option<Key> {
    split(b).1
}
/// The picture as it came, and what it is of.
pub fn split(b: &[u8]) -> (&[u8], Option<Key>) {
    let read = || {
        let (a, t) = b.split_at_checked(b.len().checked_sub(TAIL)?)?;
        let t = std::str::from_utf8(t.strip_prefix(MARK)?).ok().filter(|t| t.bytes().all(|c| c.is_ascii_hexdigit()))?;
        let side = |i: usize| u32::from_str_radix(t.get(i..i + 8)?, 16).ok().map(f32::from_bits);
        Some((a, Key::new(u128::from_str_radix(t.get(..32)?, 16).ok()?, (side(32)?, side(40)?))))
    };
    match Some(b).filter(|b| is(b)).and_then(|_| read()) {
        Some((a, k)) => (a, Some(k)),
        None => (b, None),
    }
}

/// The contents of the objects of a package, by what tells them apart.
type Contents = HashMap<u128, Bytes>;
type Lazy = LazyLock<Contents, Box<dyn FnOnce() -> Contents + Send>>;
fn contents(b: Bytes) -> Contents {
    let mut o = HashMap::new();
    let Ok(mut q) = Package::from_shared(b) else { return o };
    let names: Vec<String> = q.names().filter(|n| n.contains("/embeddings/")).take(4 * crate::embedded::MAX_OBJECTS).map(String::from).collect();
    for n in names {
        if let Some(b) = q.part(&n).ok().filter(|b| b.len() <= crate::embedded::MAX_BYTES) {
            o.insert(content(&b), Arc::new(b));
        }
    }
    o
}
/// Whether it is worth looking for objects in a package.
fn has_objects(b: &Bytes) -> bool {
    Package::from_shared(b.clone()).is_ok_and(|q| q.names().any(|n| n.contains("/embeddings/")))
}

#[derive(Default)]
struct State {
    /// The documents that are open.
    open: Vec<(String, Arc<Lazy>)>,
    /// What was painted, or that it could not be, and when it was last shown.
    painted: HashMap<Key, (Option<Bytes>, u64)>,
    uses: u64,
    /// The last one asked for is painted first: it is the one being looked at.
    wanted: Vec<Key>,
    working: bool,
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
/// How a content is painted at a size in points: a PNG.
pub static PAINT: OnceLock<fn(&[u8], (f32, f32)) -> Option<Vec<u8>>> = OnceLock::new();
/// What to call, from another thread, when there is something new to show.
pub static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

thread_local! {
    /// The documents that are being painted here, one inside another, and what is left to paint.
    static INSIDE: std::cell::RefCell<(Vec<Arc<Lazy>>, usize)> = const { std::cell::RefCell::new((Vec::new(), MAX_INSIDE)) };
}
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}
fn lazy(b: &Bytes) -> Arc<Lazy> {
    let b = b.clone();
    Arc::new(LazyLock::new(Box::new(move || contents(b))))
}

/// A document that is going to be shown, until `close`.
pub fn open(id: String, package: &Bytes) {
    if !has_objects(package) {
        return;
    }
    let l = lazy(package);
    let mut s = state();
    s.open.retain(|o| o.0 != id);
    s.open.push((id, l.clone()));
    // Another one may have what was missing.
    s.painted.retain(|_, p| p.0.is_some());
    drop(s);
    // Aside: afterwards the package is not needed.
    let _ = std::thread::Builder::new().name("objetos".into()).spawn(move || LazyLock::force(&l).len());
}
pub fn close(id: &str) {
    state().open.retain(|o| o.0 != id);
}
/// It is called something else now.
pub fn renamed_to(id: &str, new: String) {
    if let Some(o) = state().open.iter_mut().find(|o| o.0 == id) {
        o.0 = new;
    }
}
/// While `f` paints a document that is inside another, its own objects are looked for in it.
pub fn within<T>(package: &Bytes, f: impl FnOnce() -> T) -> T {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            INSIDE.with_borrow_mut(|i| {
                i.0.pop();
                if i.0.is_empty() {
                    i.1 = MAX_INSIDE;
                }
            });
        }
    }
    INSIDE.with_borrow_mut(|i| i.0.push(lazy(package)));
    let _back = Back;
    f()
}

fn known(s: &mut State, k: &Key) -> Option<Option<Bytes>> {
    s.uses += 1;
    let uses = s.uses;
    let p = s.painted.get_mut(k)?;
    p.1 = uses;
    Some(p.0.clone())
}
/// What is seen of a picture that says nothing, painting it if nobody did.
pub fn now(picture: &[u8]) -> Option<Bytes> {
    paint(split(picture).1?)
}
fn paint(k: Key) -> Option<Bytes> {
    let mut s = state();
    if let Some(p) = known(&mut s, &k) {
        return p;
    }
    let open: Vec<_> = s.open.iter().map(|o| o.1.clone()).collect();
    drop(s);
    let inside = INSIDE.with_borrow(|i| i.0.clone());
    if inside.len() >= MAX_DEPTH {
        return None;
    }
    let b = inside.iter().rev().chain(open.iter().rev()).find_map(|l| LazyLock::force(l).get(&k.content).cloned());
    if !inside.is_empty() && !INSIDE.with_borrow_mut(|i| i.1.checked_sub(1).map(|n| i.1 = n).is_some()) {
        return None;
    }
    let p = b.and_then(|b| PAINT.get()?(&b, k.size())).map(Arc::new);
    keep(&mut state(), k, p.clone());
    p
}
fn keep(s: &mut State, k: Key, p: Option<Bytes>) {
    s.uses += 1;
    let uses = s.uses;
    s.painted.insert(k, (p, uses));
    let size = |p: &(Option<Bytes>, u64)| p.0.as_ref().map_or(0, |b| b.len());
    let mut total: usize = s.painted.values().map(size).sum();
    while total > MAX_PAINTED && s.painted.len() > 1 {
        let Some(old) = s.painted.iter().filter(|x| x.1 .0.is_some()).min_by_key(|x| x.1 .1).map(|x| *x.0) else { break };
        total -= s.painted.remove(&old).map_or(0, |p| size(&p));
    }
}
/// Like `now` without waiting: `None` until it is known, and then `WAKE` is called.
pub fn soon(picture: &[u8]) -> Option<Option<Bytes>> {
    let Some(k) = split(picture).1 else { return Some(None) };
    let mut s = state();
    if let Some(p) = known(&mut s, &k) {
        return Some(p);
    }
    s.wanted.retain(|w| *w != k);
    s.wanted.push(k);
    if !s.working {
        // As deep as the readers of the documents need.
        s.working = std::thread::Builder::new().name("objetos".into()).stack_size(64 << 20).spawn(work).is_ok();
    }
    None
}
fn work() {
    loop {
        let mut s = state();
        let Some(k) = s.wanted.pop() else {
            s.working = false;
            return;
        };
        drop(s);
        let _ = std::panic::catch_unwind(|| paint(k)).inspect_err(|_| keep(&mut state(), k, None));
        if let Some(w) = WAKE.get() {
            w();
        }
    }
}

/// The document with those pictures painted, for the programs that would not see them. `paint`
/// gets a content and a size in points. `None` if there is nothing to change.
pub fn painted(b: &Bytes, paint: &mut dyn FnMut(&[u8], (f32, f32)) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut q = Package::from_shared(b.clone()).ok()?;
    if !q.names().any(|n| n.contains("/embeddings/")) {
        return None;
    }
    let mut pictures: Vec<String> = q.names().filter(|n| n.contains("/media/") && (n.ends_with(".svm") || n.ends_with(".png"))).map(String::from).collect();
    pictures.sort();
    let all = contents(b.clone());
    let mut moved: Vec<(String, String)> = vec![];
    for p in pictures {
        if !q.head(&p, NO_PICTURE.len() as u64).is_ok_and(|b| is(&b)) {
            continue;
        }
        let Some(k) = q.part(&p).ok().and_then(|b| split(&b).1) else { continue };
        let before = known(&mut state(), &k).flatten().map(|b| b.to_vec());
        let Some(png) = before.or_else(|| paint(all.get(&k.content)?, k.size())) else { continue };
        if p.ends_with(".png") {
            q.set(&p, png);
            continue;
        }
        let new = format!("{}-objeto.png", &p[..p.len() - 4]);
        q.set(&new, png);
        q.delete(&p);
        moved.push((p, new));
    }
    if q.changes.is_empty() {
        return None;
    }
    if !moved.is_empty() {
        let end = |p: &str| p.rsplit('/').next().unwrap_or("").to_string();
        let names: HashMap<String, String> = moved.iter().map(|(a, b)| (end(a), end(b))).collect();
        let rels: Vec<String> = q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
        for r in rels {
            let Some(t) = q.part(&r).ok().and_then(|b| String::from_utf8(b).ok()) else { continue };
            let new = renamed(&t, "media/", &|n| names.get(&n.to_ascii_lowercase()).cloned());
            if new != t {
                q.set(&r, new.into_bytes());
            }
        }
        let types = String::from_utf8(q.part("[Content_Types].xml").ok()?).ok()?;
        if !types.to_ascii_lowercase().contains("extension=\"png\"") {
            let k = types.find("<Default").or_else(|| types.find("<Override"))?;
            q.set("[Content_Types].xml", format!("{}<Default Extension=\"png\" ContentType=\"image/png\"/>{}", &types[..k], &types[k..]).into_bytes());
        }
    }
    q.write().ok()
}
/// A text with other names for what is in a folder.
pub fn renamed(s: &str, folder: &str, new: &dyn Fn(&str) -> Option<String>) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(folder) {
        let (before, after) = rest.split_at(i + folder.len());
        o.push_str(before);
        let end = after.find('"').unwrap_or(after.len());
        match new(&after[..end]).filter(|_| end < after.len()) {
            Some(n) => o.push_str(&n),
            None => o.push_str(&after[..end]),
        }
        rest = &after[end..];
    }
    o + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks() {
        let k = Key::new(content(b"dentro"), (170.08, f32::NAN));
        assert_eq!(k.size(), (170., 1.));
        for p in [NO_PICTURE, b"VCLMTF algo"] {
            let m = marked(p, &k);
            assert_eq!(split(&m), (p, Some(k)));
            assert_eq!(marked(&m, &k), m);
            assert_eq!(split(p), (p, None));
        }
        // Of others, whatever they have behind; and broken ones.
        let m = marked(b"VCLMTF", &k);
        assert_eq!(split(&m[6..]).1, None);
        assert_eq!(split(&[&m[..], b"0"].concat()).1, None);
        assert_ne!(content(b"a"), content(b"b"));
    }

    #[test]
    fn painted_when_asked() {
        fn draw(b: &[u8], s: (f32, f32)) -> Option<Vec<u8>> {
            (b != b"nada").then(|| format!("{} {}x{}", String::from_utf8_lossy(b), s.0, s.1).into_bytes())
        }
        PAINT.get_or_init(|| draw);
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        WAKE.get_or_init(|| Box::new(move || tx.lock().unwrap().send(()).unwrap_or(())));
        let q = Arc::new(Package::new(&[("word/embeddings/a.xlsx", "uno"), ("word/embeddings/b.xlsx", "nada")]).write().unwrap());
        let of = |b: &[u8]| marked(NO_PICTURE, &Key::new(content(b), (10., 20.)));
        assert_eq!(now(&of(b"uno")), None);
        open("a.odt".into(), &q);
        assert_eq!(soon(&of(b"uno")), None);
        rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        assert_eq!(soon(&of(b"uno")).unwrap().unwrap().as_slice(), b"uno 10x20");
        assert_eq!(now(&of(b"nada")), None);
        close("a.odt");
        // Already painted, it is still there; what is inside another is found only there.
        assert!(now(&of(b"uno")).is_some());
        let r = Arc::new(Package::new(&[("xl/embeddings/a.xlsx", "dos")]).write().unwrap());
        assert_eq!(within(&r, || now(&of(b"dos"))).unwrap().as_slice(), b"dos 10x20");
        assert_eq!(now(&of(b"tres")), None);
    }

    #[test]
    fn for_other_programs() {
        let k = |b: &[u8], w| Key::new(content(b), (w, 20.));
        let (a, b) = (marked(b"VCLMTF x", &k(b"uno", 10.)), marked(NO_PICTURE, &k(b"uno", 30.)));
        let mut q = Package::new(&[("[Content_Types].xml", "<Types><Default Extension=\"svm\" ContentType=\"x\"/></Types>"), ("word/embeddings/a.xlsx", "uno"), ("word/_rels/document.xml.rels", "<R Target=\"media/Imagen1.svm\"/><R Target=\"media/imagen2.png\"/>")]);
        q.set("word/media/Imagen1.svm", a);
        q.set("word/media/imagen2.png", b);
        let b = painted(&Arc::new(q.write().unwrap()), &mut |b, s| Some(format!("{} {}", b.len(), s.0).into_bytes())).unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        assert_eq!(q.part("word/media/imagen1-objeto.png").unwrap(), b"3 10");
        assert_eq!(q.part("word/media/imagen2.png").unwrap(), b"3 30");
        assert!(String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap().contains("media/imagen1-objeto.png\"/><R Target=\"media/imagen2.png"));
        assert!(String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap().contains("Extension=\"png\""));
    }
}

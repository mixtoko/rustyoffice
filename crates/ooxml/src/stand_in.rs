//! Pictures of embedded objects that say nothing by themselves: those LibreOffice leaves in its
//! own format, and the dot of an object that comes without one. Each carries behind it which
//! content it is of and how big it is seen, and is painted from there when it is going to be
//! shown, not when the document is opened. The file is left as it was.
use crate::light_sort::LightSort as _;
use crate::Package;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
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
/// For a document that others will read: objects that are painted, and sizes of theirs besides the
/// first. From there on, one seen at another size serves.
const MAX_FOR_OTHERS: usize = 500;
const MAX_SIZES: usize = 64;
/// Threads that paint those. An object of more than this takes much memory: they go one by one.
const THREADS: usize = 8;
const LARGE: usize = 256 << 10;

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
/// Tells contents apart, also those made to be taken for others: what is painted is shared by all
/// the documents.
pub fn content(b: &[u8]) -> u128 {
    use sha2::Digest;
    let h = sha2::Sha256::digest(b);
    h.iter().take(16).fold(0, |a, c| a << 8 | *c as u128)
}
/// The picture with what it is of behind.
pub fn marked(picture: &[u8], k: &Key) -> Vec<u8> {
    let mut b = split(picture).0.to_vec();
    b.extend(mark(k));
    b
}
/// What goes behind it.
pub fn mark(k: &Key) -> Vec<u8> {
    [MARK, format!("{:032x}{:08x}{:08x}", k.content, k.size[0], k.size[1]).as_bytes()].concat()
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
/// Those of a package, once they have been needed.
struct Lazy {
    package: Mutex<Option<Bytes>>,
    found: OnceLock<Contents>,
}
impl Lazy {
    fn of(b: &Bytes) -> Arc<Lazy> {
        Arc::new(Lazy { package: Mutex::new(Some(b.clone())), found: OnceLock::new() })
    }
    fn get(&self) -> &Contents {
        self.found.get_or_init(|| {
            let b = self.package.lock().unwrap_or_else(|e| e.into_inner()).take();
            b.map(contents).unwrap_or_default()
        })
    }
    /// Without looking for it.
    fn has(&self, content: u128) -> bool {
        self.found.get().is_some_and(|c| c.contains_key(&content))
    }
}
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
pub fn has_objects(b: &Bytes) -> bool {
    Package::from_shared(b.clone()).is_ok_and(|q| q.names().any(|n| n.contains("/embeddings/")))
}

#[derive(Default)]
struct State {
    /// The documents that are open.
    open: Vec<(u64, Arc<Lazy>)>,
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

/// A document that is going to be shown, with the number of its tab, until `close`; none if it is
/// `closed` already.
pub fn open(id: u64, package: &Bytes, closed: &dyn Fn() -> bool) {
    if !has_objects(package) {
        return;
    }
    let l = Lazy::of(package);
    let mut s = state();
    // With the state in hand: who closes it says so before calling `close`.
    if closed() {
        return;
    }
    s.open.retain(|o| o.0 != id);
    s.open.push((id, l.clone()));
    // Another one may have what was missing.
    s.painted.retain(|_, p| p.0.is_some());
    drop(s);
    // Aside: afterwards the package is not needed.
    let _ = std::thread::Builder::new().name("objetos".into()).spawn(move || l.get().len());
}
/// It is read again, with another number.
pub fn renumbered(id: u64, new: u64) {
    if let Some(o) = state().open.iter_mut().find(|o| o.0 == id) {
        o.0 = new;
    }
}
/// Nothing of what it had inside stays, unless another one that is open has the same.
pub fn close(id: u64) {
    let mut s = state();
    let State { open, painted, .. } = &mut *s;
    let before = open.len();
    open.retain(|o| o.0 != id);
    if open.len() < before {
        painted.retain(|k, p| p.0.is_none() || open.iter().any(|o| o.1.has(k.content)));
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
    INSIDE.with_borrow_mut(|i| i.0.push(Lazy::of(package)));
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
    let b = inside.iter().rev().chain(open.iter().rev()).find_map(|l| l.get().get(&k.content).cloned());
    if !inside.is_empty() && !INSIDE.with_borrow_mut(|i| i.1.checked_sub(1).map(|n| i.1 = n).is_some()) {
        return None;
    }
    let p = b.and_then(|b| PAINT.get()?(&b, k.size())).map(Arc::new);
    let mut s = state();
    // It may have been closed meanwhile.
    if p.is_none() || !inside.is_empty() || s.open.iter().any(|o| o.1.has(k.content)) {
        keep(&mut s, k, p.clone());
    }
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

/// How a content is painted, from any thread.
type Paint<'a> = &'a (dyn Fn(&[u8], (f32, f32)) -> Option<Vec<u8>> + Sync);
/// What `paint` makes of each, in as many threads as they can use.
fn all_painted(wanted: &[(Key, Bytes)], paint: Paint) -> HashMap<Key, Vec<u8>> {
    let (next, large, done) = (AtomicUsize::new(0), Mutex::new(()), Mutex::new(HashMap::new()));
    let work = || {
        while let Some((k, b)) = wanted.get(next.fetch_add(1, Relaxed)) {
            let _alone = (b.len() > LARGE).then(|| large.lock().unwrap_or_else(|e| e.into_inner()));
            if let Some(p) = paint(b, k.size()) {
                done.lock().unwrap_or_else(|e| e.into_inner()).insert(*k, p);
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(THREADS).min(wanted.len());
    std::thread::scope(|s| {
        // As deep as the readers of the documents need.
        let started = (0..threads).filter(|_| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, work).is_ok()).count();
        if started == 0 {
            work();
        }
    });
    done.into_inner().unwrap_or_else(|e| e.into_inner())
}

/// What `painted` makes of a document.
#[derive(Default)]
pub struct Painted {
    /// `None` if there is nothing to change.
    pub bytes: Option<Vec<u8>>,
    /// Some picture stays as it was, and others will not see it.
    pub unseen: bool,
}
/// The document with those pictures painted, for the programs that would not see them. `paint`
/// gets a content and a size in points.
pub fn painted(b: &Bytes, paint: Paint) -> Painted {
    let mut r = Painted::default();
    r.bytes = with_painted(b, paint, &mut r.unseen);
    r
}
fn with_painted(b: &Bytes, paint: Paint, unseen: &mut bool) -> Option<Vec<u8>> {
    let mut q = Package::from_shared(b.clone()).ok()?;
    if !q.names().any(|n| n.contains("/embeddings/")) {
        return None;
    }
    let mut names: Vec<String> = q.names().filter(|n| n.contains("/media/") && (n.ends_with(".svm") || n.ends_with(".png"))).map(String::from).collect();
    names.light_sort();
    let mut pictures: Vec<(String, Key)> = vec![];
    for p in names {
        if !q.head(&p, NO_PICTURE.len() as u64).is_ok_and(|b| is(&b)) {
            continue;
        }
        match q.part(&p).ok().and_then(|b| split(&b).1) {
            Some(k) => pictures.push((p, k)),
            None => *unseen |= p.ends_with(".svm"),
        }
    }
    if pictures.is_empty() {
        return None;
    }
    // One size of each, and then the others.
    let mut firsts: HashMap<u128, Key> = HashMap::new();
    let mut keys = std::collections::HashSet::new();
    let (mut wanted, mut sizes): (Vec<Key>, Vec<Key>) = (vec![], vec![]);
    for (_, k) in &pictures {
        if keys.insert(*k) {
            if firsts.contains_key(&k.content) { &mut sizes } else { &mut wanted }.push(*k);
            firsts.entry(k.content).or_insert(*k);
        }
    }
    let mut done: HashMap<Key, Vec<u8>> = HashMap::new();
    {
        let mut s = state();
        for k in &keys {
            if let Some(p) = known(&mut s, k).flatten() {
                done.insert(*k, p.to_vec());
            }
        }
    }
    wanted.retain(|k| !done.contains_key(k));
    sizes.retain(|k| !done.contains_key(k));
    wanted.truncate(MAX_FOR_OTHERS);
    sizes.truncate(MAX_SIZES);
    wanted.append(&mut sizes);
    if !wanted.is_empty() {
        let all = contents(b.clone());
        let wanted: Vec<(Key, Bytes)> = wanted.into_iter().filter_map(|k| Some((k, all.get(&k.content)?.clone()))).collect();
        done.extend(all_painted(&wanted, paint));
    }
    // The part of each one painted; the first of each content also stands for those that are not.
    let mut parts: HashMap<Key, String> = HashMap::new();
    let mut of_content: HashMap<u128, String> = HashMap::new();
    let mut moved: Vec<(String, String)> = vec![];
    let mut left = vec![];
    for (p, k) in pictures {
        if let Some(to) = parts.get(&k) {
            moved.push((p, to.clone()));
            continue;
        }
        let Some(png) = done.remove(&k) else {
            left.push((p, k));
            continue;
        };
        let to = if p.ends_with(".png") { p.clone() } else { format!("{}-objeto.png", &p[..p.len() - 4]) };
        q.set(&to, png);
        if to != p {
            moved.push((p, to.clone()));
        }
        of_content.entry(k.content).or_insert_with(|| to.clone());
        parts.insert(k, to);
    }
    for (p, k) in left {
        match of_content.get(&k.content) {
            Some(to) => moved.push((p, to.clone())),
            None => {
                *unseen = true;
                // What is behind it is only for this program.
                if let Ok(b) = q.part(&p) {
                    q.set(&p, split(&b).0.to_vec());
                }
            }
        }
    }
    if !moved.is_empty() {
        let end = |p: &str| p.rsplit('/').next().unwrap_or("").to_string();
        let names: HashMap<String, String> = moved.iter().map(|(a, b)| (end(a), end(b))).collect();
        for (p, _) in &moved {
            q.delete(p);
        }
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
        // The beginning of its SHA-256.
        assert_eq!(content(b"abc"), 0xba7816bf8f01cfea414140de5dae2223);
    }

    #[test]
    fn painted_when_asked() {
        // What is painted is kept for all: these contents are of no other test.
        fn draw(b: &[u8], s: (f32, f32)) -> Option<Vec<u8>> {
            (b != b"nada").then(|| format!("{} {}x{}", String::from_utf8_lossy(b), s.0, s.1).into_bytes())
        }
        PAINT.get_or_init(|| draw);
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        WAKE.get_or_init(|| Box::new(move || tx.lock().unwrap().send(()).unwrap_or(())));
        let q = Arc::new(Package::new(&[("word/embeddings/a.xlsx", "solo aqui"), ("word/embeddings/b.xlsx", "nada")]).write().unwrap());
        let of = |b: &[u8]| marked(NO_PICTURE, &Key::new(content(b), (10., 20.)));
        assert_eq!(now(&of(b"solo aqui")), None);
        open(1, &q, &|| true);
        assert!(state().open.is_empty(), "closed while it was read");
        open(1, &q, &|| false);
        assert_eq!(soon(&of(b"solo aqui")), None);
        rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        assert_eq!(soon(&of(b"solo aqui")).unwrap().unwrap().as_slice(), b"solo aqui 10x20");
        assert_eq!(now(&of(b"nada")), None);
        // Closed, nothing of it stays, unless another one has the same.
        open(2, &q, &|| false);
        state().open[1].1.clone().get();
        close(1);
        assert!(state().painted.values().any(|p| p.0.is_some()));
        close(2);
        assert!(!state().painted.values().any(|p| p.0.is_some()));
        assert_eq!(now(&of(b"solo aqui")), None);
        // What is inside another is found only there.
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
        let b = painted(&Arc::new(q.write().unwrap()), &|b, s| Some(format!("{} {}", b.len(), s.0).into_bytes())).bytes.unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        assert_eq!(q.part("word/media/imagen1-objeto.png").unwrap(), b"3 10");
        assert_eq!(q.part("word/media/imagen2.png").unwrap(), b"3 30");
        assert!(String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap().contains("media/imagen1-objeto.png\"/><R Target=\"media/imagen2.png"));
        assert!(String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap().contains("Extension=\"png\""));

        // Many sizes of one: some are painted, and the others show one of them.
        let mut q = Package::new(&[("[Content_Types].xml", "<Types><Default Extension=\"png\" ContentType=\"x\"/></Types>"), ("word/embeddings/a.xlsx", "uno"), ("word/embeddings/b.xlsx", "cuatro")]);
        let mut rels = String::from("<R Target=\"media/otro.svm\"/>");
        for n in 0..400 {
            q.set(&format!("word/media/i{n}.png"), marked(NO_PICTURE, &k(b"uno", 10. + n as f32)));
            rels += &format!("<R Target=\"media/i{n}.png\"/>");
        }
        q.set("word/media/otro.svm", marked(b"VCLMTF y", &k(b"cuatro", 10.)));
        q.set("word/_rels/document.xml.rels", rels.into_bytes());
        let count = AtomicUsize::new(0);
        let r = painted(&Arc::new(q.write().unwrap()), &|b, s| {
            count.fetch_add(1, Relaxed);
            (b == b"uno").then(|| format!("{}", s.0).into_bytes())
        });
        // One that cannot be painted is said, and goes as it came.
        assert!(r.unseen);
        assert!(count.into_inner() <= MAX_SIZES + 2);
        let mut q = Package::from_bytes(r.bytes.unwrap()).unwrap();
        assert_eq!(q.part("word/media/otro.svm").unwrap(), b"VCLMTF y");
        let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
        let shown: Vec<&str> = rels.split("Target=\"").skip(1).map(|t| t.split('"').next().unwrap()).collect();
        assert_eq!(shown.len(), 401);
        assert!(shown.iter().all(|t| q.exists(&format!("word/{t}"))));
        assert_eq!(q.names().filter(|n| n.ends_with(".png")).count(), MAX_SIZES + 1);
    }
}

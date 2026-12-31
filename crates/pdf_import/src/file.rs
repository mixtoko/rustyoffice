//! The file structure (ISO 32000-2, 7.5): cross-reference tables and streams, object streams,
//! incremental updates and, when all that is broken, a scan of the whole file for `N G obj`.
//! Objects are parsed only when asked for, and kept.
use crate::filters;
use crate::object::{Dict, Lexer, Obj, Stream, Tok};
use encryption::pdf_read::{Decryptor, Handler, Method};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Largest file read.
pub const MAX_FILE: usize = 512 << 20;
/// Most objects in the cross-reference.
const MAX_OBJECTS: usize = 8 << 20;
/// Most sections followed through `/Prev`.
const MAX_SECTIONS: usize = 64;
/// Most objects in one object stream.
const MAX_IN_STREAM: usize = 1 << 20;
/// Bytes of stream data copied out of the file, beyond its own size (streams whose length is
/// wrong may overlap).
const MAX_COPIED_EXTRA: usize = 64 << 20;
/// Bytes decompressed in all, for the whole document.
const MAX_INFLATED: usize = 2 << 30;
/// Decompressed data kept for reuse (object streams, forms, shared contents).
const MAX_KEPT: usize = 96 << 20;
/// Work for the whole document: bytes of content played, and some for each operator.
const MAX_WORK: usize = 1 << 30;
/// Samples of the images decoded (and bytes inflated for them), for the whole document: time,
/// not memory (each image is let go once written). It grows with the file: many large images
/// come with much data, and a small file must not keep the reader busy for long.
const MIN_SAMPLES: u64 = 1 << 30;
const MAX_SAMPLES: u64 = 8 << 30;
const SAMPLES_PER_BYTE: u64 = 256;
/// Memory for the text of the fonts (`ToUnicode`), for the whole document.
const MAX_FONT_TEXT: usize = 128 << 20;
/// Bytes of the notes on the pages, for the whole document (with some for each note).
const MAX_NOTES: usize = 8 << 20;
const NOTE_SIZE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Entry {
    /// At this offset, or free (`usize::MAX`).
    At(usize),
    /// In object stream `.0`, at index `.1`.
    In(u32, u32),
}

#[derive(Debug, PartialEq)]
pub enum Error {
    NotPdf,
    TooLarge,
    /// The file is encrypted and the password does not open it (`None`: none was given).
    Password(bool),
    Unsupported(String),
    Damaged(String),
}

pub struct File {
    data: Vec<u8>,
    xref: HashMap<u32, Entry>,
    pub trailer: Dict,
    cache: RefCell<HashMap<u32, Rc<Obj>>>,
    streams: RefCell<HashMap<u32, Rc<Vec<(u32, usize)>>>>,
    /// Decoded data of objects, with when it was last used, within `MAX_KEPT` in all.
    kept: RefCell<HashMap<u32, (Rc<Vec<u8>>, u64)>>,
    kept_bytes: Cell<usize>,
    uses: Cell<u64>,
    /// Resources of forms, by the form (kept alive with them, so that its address stays its).
    form_resources: RefCell<HashMap<usize, (Rc<Stream>, Rc<Dict>)>>,
    /// Objects whose data could not be decoded: not tried again.
    failed: RefCell<std::collections::HashSet<u32>>,
    copied: Cell<usize>,
    inflated: Cell<usize>,
    work: Cell<usize>,
    samples: Cell<u64>,
    /// Set by whoever asked for the conversion to stop it.
    pub cancel: RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    max_samples: u64,
    /// Time left for JPEG 2000 pictures.
    pub jpx_time: Cell<std::time::Duration>,
    /// The data of a JPEG 2000 picture stop before their end: it is seen without its detail, or its colours.
    pub cut_picture: Cell<bool>,
    font_text: Cell<usize>,
    notes: Cell<usize>,
    /// A budget ran out: part of the document was left out.
    pub exhausted: Cell<bool>,
    /// Something in the objects read was dropped or guessed.
    pub lossy: Cell<bool>,
    max_inflated: Cell<usize>,
    /// Fonts read, by object number, shared by all the pages.
    pub fonts: RefCell<HashMap<crate::content::FontKey, (Option<Rc<Dict>>, Rc<crate::font::Font>)>>,
    /// Objects being read: a reference to one of them is a loop.
    reading: RefCell<Vec<u32>>,
    crypt: Option<Decryptor>,
    encrypt_obj: Option<u32>,
    /// The permissions are there, and a method that is known.
    crypt_told: bool,
    /// The cross-reference had to be rebuilt.
    pub rebuilt: bool,
    /// Offsets of the cross-reference sections read, newest first (with the streams of
    /// hybrid files after the table they belong to).
    pub chain: Vec<usize>,
}

/// A resolved object: borrowed when it was direct, shared when it came from the file.
pub enum Res<'a> {
    B(&'a Obj),
    O(Rc<Obj>),
    /// A reference to nothing.
    N(Obj),
}
impl std::ops::Deref for Res<'_> {
    type Target = Obj;
    fn deref(&self) -> &Obj {
        match self {
            Res::B(o) => o,
            Res::O(o) => o,
            Res::N(o) => o,
        }
    }
}

fn find_last(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).rposition(|w| w == n)
}

impl File {
    /// Reads the structure, and opens the encryption with `password` (an empty one is tried
    /// first).
    pub fn open(data: Vec<u8>, password: Option<&str>) -> Result<File, Error> {
        if data.len() > MAX_FILE {
            return Err(Error::TooLarge);
        }
        let head = &data[..data.len().min(1024)];
        let Some(start) = head.windows(5).position(|w| w == b"%PDF-") else { return Err(Error::NotPdf) };
        // Offsets count from the header when there is junk before it.
        let data = if start > 0 { data[start..].to_vec() } else { data };
        let max_samples = (data.len() as u64).saturating_mul(SAMPLES_PER_BYTE).clamp(MIN_SAMPLES, MAX_SAMPLES);
        let mut f = File {
            data,
            xref: HashMap::new(),
            trailer: Dict::default(),
            cache: Default::default(),
            streams: Default::default(),
            kept: Default::default(),
            kept_bytes: Cell::new(0),
            uses: Cell::new(0),
            failed: Default::default(),
            form_resources: Default::default(),
            copied: Cell::new(0),
            inflated: Cell::new(0),
            work: Cell::new(0),
            samples: Cell::new(0),
            cancel: RefCell::new(None),
            max_samples,
            jpx_time: Cell::new(crate::jpx::TIME),
            cut_picture: Cell::new(false),
            font_text: Cell::new(0),
            notes: Cell::new(0),
            exhausted: Cell::new(false),
            lossy: Cell::new(false),
            max_inflated: Cell::new(MAX_INFLATED),
            fonts: Default::default(),
            reading: Default::default(),
            crypt: None,
            encrypt_obj: None,
            crypt_told: true,
            rebuilt: false,
            chain: vec![],
        };
        let good = f.read_xref();
        // The catalog may be in a stream, which is encrypted: the key goes first.
        let opened = if good { f.open_crypt(password) } else { Ok(()) };
        if let Err(Error::Password(wrong)) = opened {
            return Err(Error::Password(wrong));
        }
        if !good || f.root().is_none() {
            (f.crypt, f.encrypt_obj) = (None, None);
            f.rebuild();
            f.open_crypt(password)?;
        } else {
            opened?;
        }
        if f.root().is_none() {
            return Err(Error::Damaged("falta el catálogo del documento".into()));
        }
        Ok(f)
    }

    fn root(&self) -> Option<Rc<Obj>> {
        let r = self.trailer.get(b"Root")?;
        let o = self.resolve(r);
        o.as_dict()?;
        Some(match o {
            Res::O(o) => o,
            Res::B(o) => Rc::new(o.clone()),
            Res::N(o) => Rc::new(o),
        })
    }
    pub fn catalog(&self) -> Dict {
        self.root().and_then(|o| o.as_dict().cloned()).unwrap_or_default()
    }

    fn read_xref(&mut self) -> bool {
        let tail = &self.data[self.data.len().saturating_sub(2048)..];
        let Some(i) = find_last(tail, b"startxref") else { return false };
        let mut l = Lexer::new(tail, i + 9);
        let Some(Tok::Obj(Obj::Int(mut off))) = l.token() else { return false };
        let mut seen = vec![];
        let mut first = true;
        while off >= 0 && seen.len() < MAX_SECTIONS && !seen.contains(&off) {
            seen.push(off);
            let Some(t) = self.section(off as usize) else { return !first };
            self.chain.push(off as usize);
            if first {
                self.trailer = Self::trailer_part(t);
                first = false;
            } else {
                for (k, v) in Self::trailer_part(t).0 {
                    if self.trailer.get(&k).is_none() {
                        self.trailer.insert(&k, v);
                    }
                }
            }
            // A hybrid file: the stream with the compressed objects of this section.
            if let Some(x) = t_get(&self.trailer_of(off), b"XRefStm") {
                if !seen.contains(&x) && self.section(x as usize).is_some() {
                    self.chain.push(x as usize);
                }
            }
            match t_get(&self.trailer_of(off), b"Prev") {
                Some(p) => off = p,
                None => break,
            }
        }
        !self.xref.is_empty()
    }
    /// Of a trailer, the keys that are read: a trailer of many keys is not copied nor joined.
fn trailer_part(d: Dict) -> Dict {
    const KEYS: [&[u8]; 7] = [b"Root", b"Info", b"Encrypt", b"ID", b"Size", b"Prev", b"XRefStm"];
    Dict(d.0.into_iter().filter(|(k, _)| KEYS.contains(&k.as_slice())).collect())
}

/// The trailer of the section at `off`, read again (cheap: only its dictionary).
    pub(crate) fn trailer_of(&self, off: i64) -> Dict {
        let b = &self.data;
        let off = off as usize;
        if b.get(off..off + 4) == Some(b"xref") {
            if let Some(t) = b.get(off..).and_then(|s| s.windows(7).position(|w| w == b"trailer")) {
                let mut l = Lexer::new(b, off + t + 7);
                if let Some(Obj::Dict(d)) = l.object(0) {
                    if l.lossy {
                        self.lossy.set(true);
                    }
                    return d;
                }
            }
            return Dict::default();
        }
        let mut l = Lexer::new(b, off);
        let _ = (l.token(), l.token(), l.token());
        match l.object(0) {
            Some(Obj::Dict(d)) => d,
            _ => Dict::default(),
        }
    }
    /// Reads one cross-reference section into `xref` (entries already there win: they are
    /// newer) and gives its trailer.
    fn section(&mut self, off: usize) -> Option<Dict> {
        let mut xref = std::mem::take(&mut self.xref);
        let room = MAX_OBJECTS - xref.len().min(MAX_OBJECTS);
        let t = self.rows(off, room, &mut |n, _, e| {
            // Free in a newer section: older ones must not bring it back.
            xref.entry(n).or_insert(e);
        });
        self.xref = xref;
        t
    }
    /// The entries of one cross-reference section (number, generation and place), at most
    /// `room`, and its trailer.
    pub(crate) fn rows(&self, off: usize, mut room: usize, row: &mut dyn FnMut(u32, u32, Entry)) -> Option<Dict> {
        let b = &self.data;
        let mut l = Lexer::new(b, off);
        l.skip_white();
        if b.get(l.pos..l.pos + 4) == Some(b"xref") {
            l.pos += 4;
            loop {
                let save = l.pos;
                match (l.token(), l.token()) {
                    (Some(Tok::Obj(Obj::Int(s))), Some(Tok::Obj(Obj::Int(n)))) if s >= 0 && n >= 0 => {
                        if n as u64 > room as u64 {
                            return None;
                        }
                        room -= n as usize;
                        l.skip_white();
                        for k in 0..n {
                            // `oooooooooo ggggg n` with any line ending; read by tokens.
                            let (o, g, t) = (l.token(), l.token(), l.token());
                            let (Some(Tok::Obj(Obj::Int(o))), Some(Tok::Keyword(t))) = (o, t) else { break };
                            let Some(num) = s.checked_add(k) else { break };
                            let g = match g {
                                Some(Tok::Obj(Obj::Int(g))) => g.clamp(0, u32::MAX as i64) as u32,
                                _ => u32::MAX,
                            };
                            if num <= u32::MAX as i64 {
                                row(num as u32, g, Entry::At(if t == b"n" && o > 0 { o as usize } else { usize::MAX }));
                            }
                        }
                    }
                    _ => {
                        l.pos = save;
                        break;
                    }
                }
            }
            l.skip_white();
            if b.get(l.pos..l.pos + 7) == Some(b"trailer") {
                l.pos += 7;
                if let Some(Obj::Dict(d)) = l.object(0) {
                    return Some(d);
                }
            }
            return None;
        }
        // A cross-reference stream.
        let (Some(Tok::Obj(Obj::Int(num))), Some(Tok::Obj(Obj::Int(_))), Some(Tok::Keyword(k))) = (l.token(), l.token(), l.token()) else { return None };
        if k != b"obj" {
            return None;
        }
        let o = self.object_at(off, num as u32, false)?;
        let s = o.as_stream()?;
        if s.dict.get(b"Type").and_then(|t| t.as_name()) != Some(b"XRef") {
            return None;
        }
        let (data, _) = self.decode(s)?;
        let w: Vec<usize> = s.dict.get(b"W")?.as_array()?.iter().map(|x| x.as_i64().unwrap_or(0).clamp(0, 8) as usize).collect();
        if w.len() < 3 {
            return None;
        }
        let size = s.dict.get(b"Size").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, MAX_OBJECTS as i64);
        let index: Vec<i64> = match s.dict.get(b"Index").and_then(|x| x.as_array()) {
            Some(a) => a.iter().filter_map(|x| x.as_i64()).collect(),
            None => vec![0, size],
        };
        let len = w[0] + w[1] + w[2];
        if len == 0 {
            return None;
        }
        let field = |r: &[u8], from: usize, n: usize| r[from..from + n].iter().fold(0u64, |a, b| a << 8 | *b as u64);
        let mut rows = data.chunks_exact(len);
        for pair in index.chunks_exact(2) {
            let (start, n) = (pair[0].max(0), pair[1].clamp(0, MAX_OBJECTS as i64));
            for k in 0..n {
                let Some(r) = rows.next() else { break };
                let t = if w[0] == 0 { 1 } else { field(r, 0, w[0]) };
                let (a, c) = (field(r, w[0], w[1]), field(r, w[0] + w[1], w[2]));
                let num = start.saturating_add(k);
                if num > u32::MAX as i64 || room == 0 {
                    continue;
                }
                let (g, e) = match t {
                    0 => (c, Entry::At(usize::MAX)),
                    1 => (c, Entry::At(a as usize)),
                    2 if a <= u32::MAX as u64 && c <= u32::MAX as u64 => (0, Entry::In(a as u32, c as u32)),
                    _ => continue,
                };
                room -= 1;
                row(num as u32, g.min(u32::MAX as u64) as u32, e);
            }
        }
        Some(s.dict.clone())
    }

    /// Finds every `N G obj` in the file; the last one of each number wins, as in an update.
    fn rebuild(&mut self) {
        self.rebuilt = true;
        self.chain.clear();
        self.xref.clear();
        self.cache.borrow_mut().clear();
        let b = &self.data;
        let mut found: Vec<(u32, usize)> = vec![];
        let mut i = 0;
        while let Some(k) = b[i..].windows(3).position(|w| w == b"obj") {
            let at = i + k;
            i = at + 3;
            if let Some(h) = header_before(b, at) {
                if found.len() < MAX_OBJECTS {
                    found.push(h);
                }
            }
        }
        for (n, at) in &found {
            self.xref.insert(*n, Entry::At(*at));
        }
        // Trailers: the last one with a root; without any, a catalog.
        let mut t = Dict::default();
        let mut i = 0;
        while let Some(k) = b[i..].windows(7).position(|w| w == b"trailer") {
            let mut l = Lexer::new(b, i + k + 7);
            if let Some(Obj::Dict(d)) = l.object(0) {
                for (k, v) in Self::trailer_part(d).0 {
                    t.insert(&k, v);
                }
            }
            i += k + 7;
        }
        self.trailer = t;
        // Objects in object streams, and the trailer of a cross-reference stream. Only the
        // dictionaries are read here: the objects themselves when they are asked for.
        let mut catalog = None;
        // Where the last of each number is: an object stream after it has a newer one.
        let mut place: HashMap<u32, usize> = found.iter().copied().collect();
        for &(n, at) in &found {
            // Not one that was replaced by a later object of its number.
            if self.xref.get(&n) != Some(&Entry::At(at)) {
                continue;
            }
            let Some(d) = self.dict_at(at, n) else { continue };
            match d.get(b"Type").and_then(|t| t.as_name()) {
                Some(b"ObjStm") => {
                    if let Some((list, _)) = self.object_stream(n) {
                        for (k, (m, _)) in list.iter().enumerate() {
                            let p = place.entry(*m).or_insert(0);
                            if *p <= at && *m != n {
                                *p = at;
                                self.xref.insert(*m, Entry::In(n, k as u32));
                            }
                        }
                    }
                    // Its data is not kept: there may be many of them.
                    self.forget_kept();
                    self.cache.borrow_mut().clear();
                }
                Some(b"XRef") => {
                    for k in [&b"Root"[..], b"Info", b"Encrypt", b"ID"] {
                        if let (Some(v), None) = (d.get(k), self.trailer.get(k)) {
                            self.trailer.insert(k, v.clone());
                        }
                    }
                }
                Some(b"Catalog") => catalog = Some(n),
                _ => {}
            }
        }
        if self.root().is_none() {
            if let Some(n) = catalog {
                self.trailer.insert(b"Root", Obj::Ref(n, 0));
            }
        }
        self.cache.borrow_mut().clear();
        // What was copied while looking is gone.
        self.copied.set(0);
    }

    fn open_crypt(&mut self, password: Option<&str>) -> Result<(), Error> {
        let Some(e) = self.trailer.get(b"Encrypt").cloned() else { return Ok(()) };
        if let Obj::Ref(n, _) = e {
            self.encrypt_obj = Some(n);
        }
        let e = self.resolve(&e);
        let Some(d) = e.as_dict() else { return Ok(()) };
        let num = |k: &[u8], v: i64| d.get(k).and_then(|o| o.as_i64()).unwrap_or(v);
        let s = |k: &[u8]| d.get(k).and_then(|o| o.as_str()).map(|x| x.to_vec()).unwrap_or_default();
        if d.get(b"Filter").and_then(|f| f.as_name()) != Some(b"Standard") {
            return Err(Error::Unsupported("un cifrado distinto del estándar".into()));
        }
        let v = num(b"V", 0);
        let r = num(b"R", 2);
        let mut length = (num(b"Length", 40).clamp(40, 256) / 8) as usize;
        let guessed = Cell::new(false);
        let method = |name: Option<&[u8]>| -> (Method, Option<usize>) {
            let Some(name) = name else { return (Method::None, None) };
            if name == b"Identity" {
                return (Method::None, None);
            }
            let f = d.get(b"CF").map(|c| self.resolve(c)).and_then(|c| c.as_dict().and_then(|c| c.get(name)).map(|x| self.resolve(x).as_dict().cloned()));
            let f = f.flatten().unwrap_or_default();
            let l = f.get(b"Length").and_then(|o| o.as_i64()).map(|l| if l > 32 { l as usize / 8 } else { l as usize });
            match f.get(b"CFM").and_then(|o| o.as_name()) {
                Some(b"AESV2") => (Method::Aes128, l),
                Some(b"AESV3") => (Method::Aes256, l),
                Some(b"None") => (Method::None, l),
                m => {
                    guessed.set(guessed.get() || m != Some(b"V2"));
                    (Method::Rc4, l)
                }
            }
        };
        let p = d.get(b"P").and_then(|p| self.resolve(p).as_i64());
        let (strings, streams) = if v >= 4 {
            let (a, la) = method(d.get(b"StrF").and_then(|o| o.as_name()).or(Some(b"Identity")));
            let (b, lb) = method(d.get(b"StmF").and_then(|o| o.as_name()).or(Some(b"Identity")));
            length = filter_key_length(la.or(lb), d.get(b"Length").map(|_| length), [a, b]);
            (a, b)
        } else {
            (Method::Rc4, Method::Rc4)
        };
        if v == 1 {
            length = 5;
        }
        if r >= 5 {
            length = 32;
        }
        let id = self.trailer.get(b"ID").and_then(|o| o.as_array()).and_then(|a| a.first()).and_then(|o| o.as_str()).map(|x| x.to_vec()).unwrap_or_default();
        let h = Handler {
            v,
            r,
            length: length.clamp(5, 32),
            o: s(b"O"),
            u: s(b"U"),
            oe: s(b"OE"),
            ue: s(b"UE"),
            p: p.unwrap_or(-1) as i32,
            perms: s(b"Perms"),
            encrypt_metadata: d.get(b"EncryptMetadata") != Some(&Obj::Bool(false)),
            strings,
            streams,
            id,
        };
        let told = p.is_some() && !guessed.get();
        drop(e);
        let tried = match Decryptor::open(&h, "") {
            // Anyone opens it, but that of the owner gives more rights.
            Ok(x) => Ok(password.filter(|p| !p.is_empty() && !x.owner).and_then(|p| Decryptor::open(&h, p).ok()).filter(|k| k.owner).unwrap_or(x)),
            Err(encryption::Error::WrongPassword) => match password {
                Some(p) if !p.is_empty() => Decryptor::open(&h, p).map_err(|e| match e {
                    encryption::Error::WrongPassword => Error::Password(true),
                    e => Error::Unsupported(e.to_string()),
                }),
                _ => Err(Error::Password(false)),
            },
            Err(e) => Err(Error::Unsupported(e.to_string())),
        };
        self.crypt = Some(tried?);
        self.crypt_told = told;
        // What was read before knowing the key was read encrypted.
        self.cache.borrow_mut().clear();
        self.streams.borrow_mut().clear();
        self.forget_kept();
        Ok(())
    }

    /// The bytes of the file, from its header.
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    /// Where object `n` is in the file, if it is there by itself (not in an object stream).
    pub fn offset(&self, n: u32) -> Option<usize> {
        match self.xref.get(&n) {
            Some(Entry::At(o)) if *o != usize::MAX => Some(*o),
            _ => None,
        }
    }
    /// Object `n` is in an object stream.
    pub fn compressed(&self, n: u32) -> bool {
        matches!(self.xref.get(&n), Some(Entry::In(..)))
    }
    /// The entries of the cross-reference, all sections together.
    pub(crate) fn entries(&self) -> &HashMap<u32, Entry> {
        &self.xref
    }
    /// Object `n` is said to be in the file, whether it can be read or not.
    pub fn listed(&self, n: u32) -> bool {
        self.offset(n).is_some() || self.compressed(n)
    }
    /// Lowers the bytes that may be decompressed in all.
    pub fn limit_inflated(&self, n: usize) {
        self.max_inflated.set(n.min(MAX_INFLATED));
    }

    /// Whether the file is encrypted (and opened).
    pub fn encrypted(&self) -> bool {
        self.crypt.is_some()
    }

    /// Whether the permissions of an encrypted file let its form be filled in.
    pub fn may_fill(&self) -> bool {
        self.crypt.as_ref().is_none_or(|c| self.crypt_told && c.may_fill())
    }
    /// Whether the permissions of an encrypted file let a signature be added to it.
    pub fn may_sign(&self) -> bool {
        self.crypt.as_ref().is_none_or(|c| self.crypt_told && c.may_sign())
    }
    /// Whether it is the object that says how the file is encrypted.
    pub fn is_encrypt(&self, n: u32) -> bool {
        self.encrypt_obj == Some(n)
    }
    /// An object as it goes in the file, with number `n`: encrypted if the rest is.
    pub fn seal(&self, o: &Obj, n: u32, g: u16) -> Result<Obj, Error> {
        match &self.crypt {
            Some(_) if !self.crypt_told || self.is_encrypt(n) => Err(Error::Unsupported("el cifrado del PDF no se puede escribir".into())),
            Some(c) => seal(c, o, n, g, 0),
            None => Ok(o.clone()),
        }
    }

    pub fn resolve<'a>(&self, o: &'a Obj) -> Res<'a> {
        match o {
            Obj::Ref(n, _) => match self.get(*n) {
                Some(x) => Res::O(x),
                None => Res::N(Obj::Null),
            },
            o => Res::B(o),
        }
    }
    /// Object `n`, or `None` if it is free, missing or broken.
    pub fn get(&self, n: u32) -> Option<Rc<Obj>> {
        if let Some(o) = self.cache.borrow().get(&n) {
            return Some(o.clone());
        }
        if self.reading.borrow().contains(&n) || self.reading.borrow().len() > 32 {
            return None;
        }
        self.reading.borrow_mut().push(n);
        let o = match self.xref.get(&n).copied() {
            Some(Entry::At(off)) if off != usize::MAX => self.object_at(off, n, true),
            Some(Entry::In(s, k)) => self.in_stream(s, k, n),
            _ => None,
        };
        self.reading.borrow_mut().retain(|x| *x != n);
        let o = Rc::new(o?);
        self.cache.borrow_mut().insert(n, o.clone());
        Some(o)
    }

    /// `N G obj …` at `off`, checking it is object `n`.
    pub(crate) fn object_at(&self, off: usize, n: u32, decrypt: bool) -> Option<Obj> {
        let b = &self.data;
        if off >= b.len() {
            return None;
        }
        let mut l = Lexer::new(b, off);
        let (Some(Tok::Obj(Obj::Int(num))), Some(Tok::Obj(Obj::Int(g))), Some(Tok::Keyword(k))) = (l.token(), l.token(), l.token()) else { return None };
        if num != n as i64 || k != b"obj" {
            return None;
        }
        let g = g.clamp(0, 65535) as u16;
        let o = l.object(0)?;
        if l.cut {
            self.exhausted.set(true);
        }
        if l.lossy {
            self.lossy.set(true);
        }
        let o = match (o, l.token()) {
            (Obj::Dict(d), Some(Tok::Keyword(k))) if k == b"stream" => {
                let mut p = l.pos;
                // `stream` is followed by CRLF or LF (a lone CR is tolerated).
                if b.get(p) == Some(&b'\r') {
                    p += 1;
                }
                if b.get(p) == Some(&b'\n') {
                    p += 1;
                }
                let len = d.get(b"Length").map(|x| self.resolve(x).as_i64().unwrap_or(-1)).unwrap_or(-1);
                let fits = |len: i64| -> bool {
                    if len < 0 {
                        return false;
                    }
                    let e = p.saturating_add(len as usize);
                    let after = b.get(e..(e + 30).min(b.len())).unwrap_or(&[]);
                    after.windows(9).any(|w| w == b"endstream")
                };
                let end = if fits(len) {
                    p + len as usize
                } else {
                    // A wrong length: up to the next `endstream`, without the line end before;
                    // without one, up to where the next object begins.
                    let mut e = stream_end(b, p);
                    if e > p && b[e - 1] == b'\n' {
                        e -= 1;
                    }
                    if e > p && b[e - 1] == b'\r' {
                        e -= 1;
                    }
                    e
                };
                let end = end.min(b.len());
                let copied = self.copied.get() + (end - p);
                if copied > b.len().saturating_add(MAX_COPIED_EXTRA) {
                    self.exhausted.set(true);
                    return None;
                }
                self.copied.set(copied);
                let mut raw = b[p..end].to_vec();
                if decrypt && Some(n) != self.encrypt_obj {
                    if let Some(c) = &self.crypt {
                        let xref = d.get(b"Type").and_then(|t| t.as_name()) == Some(b"XRef");
                        let identity = filter_is_identity_crypt(&d);
                        if !xref && !identity {
                            raw = c.decrypt(n, g, &raw, false);
                        }
                    }
                }
                let mut d = d;
                if decrypt {
                    self.decrypt_strings_dict(&mut d, n, g);
                }
                Obj::Stream(Rc::new(Stream { dict: d, raw }))
            }
            (mut o, _) => {
                if decrypt {
                    self.decrypt_strings(&mut o, n, g, 0);
                }
                o
            }
        };
        Some(o)
    }

    fn decrypt_strings_dict(&self, d: &mut Dict, n: u32, g: u16) {
        for (_, v) in d.0.iter_mut() {
            self.decrypt_strings(v, n, g, 1);
        }
    }
    /// Whether how the file is encrypted is said, and it is one of the known ways.
    pub(crate) fn told(&self) -> bool {
        self.crypt_told
    }
    /// Whether the data of object `n`, if it is a stream, can be decrypted whole.
    pub(crate) fn whole_stream(&self, n: u32) -> bool {
        let (Some(c), Some(off)) = (&self.crypt, self.offset(n)) else { return true };
        let mut l = Lexer::new(&self.data, off);
        let g = match (l.token(), l.token()) {
            (_, Some(Tok::Obj(Obj::Int(g)))) => g.clamp(0, 65535) as u16,
            _ => 0,
        };
        match self.object_at(off, n, false) {
            Some(Obj::Stream(s)) => !filter_is_identity_crypt(&s.dict) && c.is_whole(n, g, &s.raw, false),
            o => o.is_some(),
        }
    }
    /// Whether every string of an object, as it is in the file, can be decrypted whole.
    fn whole_strings(&self, o: &Obj, n: u32, g: u16, depth: usize) -> bool {
        let Some(c) = &self.crypt else { return true };
        if depth > crate::object::MAX_DEPTH {
            return false;
        }
        match o {
            Obj::Str(s) => c.is_whole(n, g, s, true),
            Obj::Array(a) => a.iter().all(|x| self.whole_strings(x, n, g, depth + 1)),
            Obj::Dict(d) => d.0.iter().all(|x| is_signature(d) && x.0 == b"Contents" || self.whole_strings(&x.1, n, g, depth + 1)),
            _ => true,
        }
    }
    fn decrypt_strings(&self, o: &mut Obj, n: u32, g: u16, depth: usize) {
        let Some(c) = &self.crypt else { return };
        if Some(n) == self.encrypt_obj || depth > crate::object::MAX_DEPTH {
            return;
        }
        match o {
            Obj::Str(s) => *s = c.decrypt(n, g, s, true),
            Obj::Array(a) => a.iter_mut().for_each(|x| self.decrypt_strings(x, n, g, depth + 1)),
            Obj::Dict(d) => {
                let signature = is_signature(d);
                d.0.iter_mut().filter(|x| !(signature && x.0 == b"Contents")).for_each(|x| self.decrypt_strings(&mut x.1, n, g, depth + 1));
            }
            _ => {}
        }
    }

    /// The numbers and offsets of the objects of object stream `s`, and its data.
    pub(crate) fn object_stream(&self, s: u32) -> Option<(Rc<Vec<(u32, usize)>>, Rc<Vec<u8>>)> {
        let idx = self.streams.borrow().get(&s).cloned();
        if let (Some(i), Some(d)) = (&idx, self.kept_data(s)) {
            return Some((i.clone(), d));
        }
        if self.failed.borrow().contains(&s) {
            return None;
        }
        let o = self.get(s)?;
        let st = o.as_stream()?;
        let Some((data, _)) = self.decode(st) else {
            self.failed.borrow_mut().insert(s);
            return None;
        };
        let data = self.keep(s, data);
        if let Some(i) = idx {
            return Some((i, data));
        }
        let n = st.dict.get(b"N").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, MAX_IN_STREAM as i64) as usize;
        let first = st.dict.get(b"First").and_then(|x| x.as_i64()).unwrap_or(0).max(0) as usize;
        let mut l = Lexer::new(&data, 0);
        let mut v = Vec::with_capacity(n.min(4096));
        for _ in 0..n {
            let (Some(Tok::Obj(Obj::Int(num))), Some(Tok::Obj(Obj::Int(off)))) = (l.token(), l.token()) else { break };
            if (0..=u32::MAX as i64).contains(&num) && off >= 0 {
                v.push((num as u32, first.saturating_add(off as usize)));
            }
        }
        let v = Rc::new(v);
        self.streams.borrow_mut().insert(s, v.clone());
        Some((v, data))
    }
    fn in_stream(&self, s: u32, k: u32, n: u32) -> Option<Obj> {
        let (idx, data) = self.object_stream(s)?;
        // By index, or by number when the index is wrong.
        let off = match idx.get(k as usize) {
            Some(&(m, off)) if m == n => off,
            _ => idx.iter().find(|x| x.0 == n)?.1,
        };
        let mut l = Lexer::new(&data, off);
        let o = l.object(0);
        if l.cut {
            self.exhausted.set(true);
        }
        if l.lossy || l.odd {
            self.lossy.set(true);
        }
        o
    }

    /// Whether all that object `n` says is understood: writing it again loses nothing.
    pub fn faithful(&self, n: u32) -> bool {
        let (was, cut) = (self.lossy.replace(false), self.exhausted.replace(false));
        let o = match self.xref.get(&n).copied() {
            Some(Entry::At(off)) if off != usize::MAX => {
                // `object_at` does not tell numbers written oddly.
                let mut l = Lexer::new(&self.data, off);
                l.token();
                let g = match l.token() {
                    Some(Tok::Obj(Obj::Int(g))) => g.clamp(0, 65535) as u16,
                    _ => 0,
                };
                l.token();
                l.object(0).filter(|o| !l.odd && !l.lossy && !l.cut && !self.is_encrypt(n) && self.whole_strings(o, n, g, 0))
            }
            Some(Entry::In(s, k)) => self.in_stream(s, k, n),
            _ => None,
        };
        let good = o.is_some() && !self.lossy.get() && !self.exhausted.get();
        self.lossy.set(was);
        self.exhausted.set(cut);
        good
    }

    fn tick(&self) -> u64 {
        self.uses.set(self.uses.get() + 1);
        self.uses.get()
    }
    fn kept_data(&self, n: u32) -> Option<Rc<Vec<u8>>> {
        let t = self.tick();
        let mut k = self.kept.borrow_mut();
        let e = k.get_mut(&n)?;
        e.1 = t;
        Some(e.0.clone())
    }
    fn keep(&self, n: u32, d: Vec<u8>) -> Rc<Vec<u8>> {
        let d = Rc::new(d);
        let t = self.tick();
        let mut k = self.kept.borrow_mut();
        let mut total = self.kept_bytes.get() + d.len();
        if let Some(old) = k.insert(n, (d.clone(), t)) {
            total -= old.0.len();
        }
        // The least recently used go first (looked for only when something has to go).
        while total > MAX_KEPT && k.len() > 1 {
            let Some((&m, _)) = k.iter().filter(|e| *e.0 != n).min_by_key(|e| e.1 .1) else { break };
            total -= k.remove(&m).map_or(0, |e| e.0.len());
        }
        self.kept_bytes.set(total);
        d
    }
    /// The resources `r` of the form `s`, read once for all the times it is drawn.
    pub fn resources_of(&self, s: &Rc<Stream>, r: &Obj) -> Option<Rc<Dict>> {
        let key = Rc::as_ptr(s) as usize;
        if let Some(d) = self.form_resources.borrow().get(&key) {
            return Some(d.1.clone());
        }
        let d = Rc::new(self.resolve(r).as_dict()?.clone());
        let mut m = self.form_resources.borrow_mut();
        if m.len() < 4096 {
            m.insert(key, (s.clone(), d.clone()));
        } else {
            // Copied again each time: counted as the work it is.
            drop(m);
            self.spend(d.0.len().saturating_mul(64));
        }
        Some(d)
    }
    fn forget_kept(&self) {
        self.kept.borrow_mut().clear();
        self.failed.borrow_mut().clear();
        self.kept_bytes.set(0);
    }

    /// The decoded data of a stream given by reference (or directly), kept for the next time:
    /// forms drawn many times and contents shared by pages are decoded once.
    pub fn decode_shared(&self, o: &Obj) -> Option<Rc<Vec<u8>>> {
        let n = if let Obj::Ref(n, _) = o { Some(*n) } else { None };
        if let Some(n) = n {
            if let Some(d) = self.kept_data(n) {
                return Some(d);
            }
            if self.failed.borrow().contains(&n) {
                return None;
            }
        }
        let r = self.resolve(o);
        let decoded = r.as_stream().and_then(|s| self.decode(s)).filter(|x| x.1 == filters::Codec::None);
        let Some((d, _)) = decoded else {
            if let Some(n) = n {
                self.failed.borrow_mut().insert(n);
            }
            return None;
        };
        Some(match n {
            Some(n) => self.keep(n, d),
            None => Rc::new(d),
        })
    }

    #[cfg(test)]
    pub fn kept_bytes(&self) -> usize {
        self.kept.borrow().values().map(|x| x.0.len()).sum()
    }
    #[cfg(test)]
    pub fn copied_bytes(&self) -> usize {
        self.copied.get()
    }
    #[cfg(test)]
    pub fn inflated_bytes(&self) -> usize {
        self.inflated.get()
    }

    /// Counts `n` units of work; false once the document has used its share.
    pub fn spend(&self, n: usize) -> bool {
        !self.cancelled() && self.charge(&self.work, n, MAX_WORK)
    }
    /// Whoever asked for the conversion no longer wants it: all work stops.
    pub fn cancelled(&self) -> bool {
        self.cancel.borrow().as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed))
    }
    /// Counts the samples of an image; false once the document has decoded its share.
    pub fn spend_samples(&self, n: usize) -> bool {
        if self.cancelled() {
            return false;
        }
        let v = self.samples.get().saturating_add(n as u64);
        self.samples.set(v.min(self.max_samples));
        if v > self.max_samples {
            self.exhausted.set(true);
        }
        v <= self.max_samples
    }
    /// What is left for the text of the fonts.
    pub fn font_text_left(&self) -> usize {
        MAX_FONT_TEXT.saturating_sub(self.font_text.get())
    }
    pub fn spend_font_text(&self, n: usize) {
        self.charge(&self.font_text, n, MAX_FONT_TEXT);
    }
    /// Counts a note with `n` bytes of text; false once the document has too many.
    pub fn spend_note(&self, n: usize) -> bool {
        self.charge(&self.notes, n.saturating_add(NOTE_SIZE), MAX_NOTES)
    }
    fn charge(&self, c: &Cell<usize>, n: usize, max: usize) -> bool {
        let v = c.get().saturating_add(n);
        c.set(v.min(max));
        if v > max {
            self.exhausted.set(true);
        }
        v <= max
    }

    /// `N G obj <<…>>` at `off`, only the dictionary (no stream data is copied).
    fn dict_at(&self, off: usize, n: u32) -> Option<Dict> {
        let mut l = Lexer::new(&self.data, off);
        let (Some(Tok::Obj(Obj::Int(num))), Some(Tok::Obj(Obj::Int(_))), Some(Tok::Keyword(k))) = (l.token(), l.token(), l.token()) else { return None };
        if num != n as i64 || k != b"obj" {
            return None;
        }
        match l.object(0)? {
            Obj::Dict(d) => Some(d),
            _ => None,
        }
    }

    /// The decoded data of a stream, up to an image codec.
    /// The data of an image, of at most `cap` bytes (what its size takes): counted with the
    /// samples of the images, not with what is inflated for the rest.
    pub fn decode_image(&self, s: &Stream, cap: usize) -> Option<(Vec<u8>, filters::Codec)> {
        if self.samples.get() >= self.max_samples {
            self.exhausted.set(true);
            return None;
        }
        let mut used = 0;
        let r = filters::decode_counting(&s.raw, &s.dict, filters::MAX_OUTPUT.min(cap), &mut used).ok();
        if !self.spend_samples(used) {
            return None;
        }
        r
    }
    pub fn decode(&self, s: &Stream) -> Option<(Vec<u8>, filters::Codec)> {
        let left = self.max_inflated.get().saturating_sub(self.inflated.get());
        if left == 0 {
            self.exhausted.set(true);
            return None;
        }
        // What came out counts, also when it failed.
        let mut used = 0;
        let r = filters::decode_counting(&s.raw, &s.dict, filters::plain_limit(s.raw.len()).min(left), &mut used);
        if r == Err(filters::Error::TooLarge) {
            // It is left out: that is told.
            self.exhausted.set(true);
        }
        let r = r.ok();
        self.inflated.set(self.inflated.get().saturating_add(used));
        r
    }
}

fn t_get(d: &Dict, k: &[u8]) -> Option<i64> {
    d.get(k).and_then(|o| o.as_i64()).filter(|v| *v >= 0)
}

/// A signature: its `/Contents` is never encrypted.
fn is_signature(d: &Dict) -> bool {
    d.get(b"ByteRange").is_some()
}

/// An object with its strings, and the data if it is a stream, encrypted for number `n`.
pub(crate) fn seal(c: &Decryptor, o: &Obj, n: u32, g: u16, depth: usize) -> Result<Obj, Error> {
    let code = |b: &[u8], string| c.encrypt(n, g, b, string).map_err(|_| Error::Unsupported("el cifrado del PDF no se puede escribir".into()));
    let dict = |d: &Dict| -> Result<Dict, Error> {
        let signature = is_signature(d);
        let one = |(k, v): &(Vec<u8>, Obj)| Ok((k.clone(), if signature && k == b"Contents" { v.clone() } else { seal(c, v, n, g, depth + 1)? }));
        Ok(Dict(d.0.iter().map(one).collect::<Result<_, Error>>()?))
    };
    if depth > crate::object::MAX_DEPTH {
        return Err(Error::TooLarge);
    }
    Ok(match o {
        Obj::Str(s) => Obj::Str(code(s, true)?),
        Obj::Array(a) => Obj::Array(a.iter().map(|x| seal(c, x, n, g, depth + 1)).collect::<Result<_, _>>()?),
        Obj::Dict(d) => Obj::Dict(dict(d)?),
        Obj::Stream(s) => {
            let raw = code(&s.raw, false)?;
            let mut d = dict(&s.dict)?;
            d.insert(b"Length", Obj::Int(raw.len() as i64));
            Obj::Stream(Rc::new(Stream { dict: d, raw }))
        }
        o => o.clone(),
    })
}

/// A stream whose filters say `/Crypt` with `/Identity`: not encrypted.
fn filter_is_identity_crypt(d: &Dict) -> bool {
    let crypt = match d.get(b"Filter") {
        Some(Obj::Name(n)) => n == b"Crypt",
        Some(Obj::Array(a)) => a.first().and_then(|x| x.as_name()) == Some(b"Crypt"),
        _ => false,
    };
    if !crypt {
        return false;
    }
    let p = match d.get(b"DecodeParms") {
        Some(Obj::Dict(p)) => Some(p),
        Some(Obj::Array(a)) => a.first().and_then(|x| x.as_dict()),
        _ => None,
    };
    p.and_then(|p| p.get(b"Name")).and_then(|n| n.as_name()).is_none_or(|n| n == b"Identity")
}

/// The object header `N G obj` whose keyword starts at `at`: its number and where it starts.
fn header_before(b: &[u8], at: usize) -> Option<(u32, usize)> {
    let mut j = at;
    let back = |j: &mut usize, digits: bool| {
        let e = *j;
        while *j > 0 && (if digits { b[*j - 1].is_ascii_digit() } else { crate::object::is_white(b[*j - 1]) }) {
            *j -= 1;
        }
        e - *j
    };
    if back(&mut j, false) == 0 || back(&mut j, true) == 0 || back(&mut j, false) == 0 {
        return None;
    }
    let ns = j;
    if back(&mut j, true) == 0 || (j > 0 && b[j - 1].is_ascii_alphanumeric()) {
        return None;
    }
    let n = std::str::from_utf8(&b[j..ns]).ok()?.trim().parse::<u32>().ok()?;
    Some((n, j))
}

/// Where a stream starting at `p` ends when its length is wrong: at `endstream`, or else at
/// the `endobj` or the header of the next object, the trailer, or at the end of the file.
fn stream_end(b: &[u8], p: usize) -> usize {
    let mut i = p;
    while let Some(k) = b[i..].iter().position(|c| matches!(c, b'e' | b'o' | b't' | b'x')) {
        let at = i + k;
        i = at + 1;
        let rest = &b[at..];
        let line = at == 0 || matches!(b[at - 1], b'\n' | b'\r');
        if rest.starts_with(b"endstream") || rest.starts_with(b"endobj") || (line && (rest.starts_with(b"trailer") || rest.starts_with(b"xref"))) {
            let mut e = at;
            while e > p && matches!(b[e - 1], b'\n' | b'\r') && !rest.starts_with(b"end") {
                e -= 1;
            }
            return e;
        }
        if rest.starts_with(b"obj") {
            if let Some((_, h)) = header_before(b, at) {
                if h >= p {
                    return h;
                }
            }
        }
    }
    b.len()
}

/// Bytes of the key of crypt filters (V 4): their `/Length`, or the handler's; without either,
/// 128 bits, which AESV2 always has.
fn filter_key_length(filter: Option<usize>, handler: Option<usize>, methods: [Method; 2]) -> usize {
    if methods.contains(&Method::Aes128) {
        return 16;
    }
    filter.or(handler).unwrap_or(16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_crypt_filters() {
        assert_eq!(filter_key_length(None, None, [Method::Aes128, Method::Aes128]), 16);
        assert_eq!(filter_key_length(Some(5), None, [Method::Aes128, Method::None]), 16);
        assert_eq!(filter_key_length(None, None, [Method::Rc4, Method::Rc4]), 16);
        assert_eq!(filter_key_length(None, Some(5), [Method::Rc4, Method::Rc4]), 5);
        assert_eq!(filter_key_length(Some(7), Some(5), [Method::Rc4, Method::Rc4]), 7);
    }
}

//! The file structure (ISO 32000-2, 7.5): cross-reference tables and streams, object streams,
//! incremental updates and, when all that is broken, a scan of the whole file for `N G obj`.
//! Objects are parsed only when asked for, and kept.
use crate::filters;
use crate::object::{Dict, Lexer, Obj, Stream, Tok};
use encryption::pdf_read::{Decryptor, Handler, Method};
use std::cell::RefCell;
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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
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
    stream_data: RefCell<HashMap<u32, Rc<Vec<u8>>>>,
    /// Objects being read: a reference to one of them is a loop.
    reading: RefCell<Vec<u32>>,
    crypt: Option<Decryptor>,
    encrypt_obj: Option<u32>,
    /// The cross-reference had to be rebuilt.
    pub rebuilt: bool,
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
        let mut f = File {
            data,
            xref: HashMap::new(),
            trailer: Dict::default(),
            cache: Default::default(),
            streams: Default::default(),
            stream_data: Default::default(),
            reading: Default::default(),
            crypt: None,
            encrypt_obj: None,
            rebuilt: false,
        };
        if !f.read_xref() || f.root().is_none() {
            f.rebuild();
        }
        if f.root().is_none() {
            return Err(Error::Damaged("no document catalog".into()));
        }
        f.open_crypt(password)?;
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
            if first {
                self.trailer = t.clone();
                first = false;
            } else {
                for (k, v) in t.0 {
                    if self.trailer.get(&k).is_none() {
                        self.trailer.insert(&k, v);
                    }
                }
            }
            // A hybrid file: the stream with the compressed objects of this section.
            if let Some(x) = t_get(&self.trailer_of(off), b"XRefStm") {
                if !seen.contains(&x) {
                    let _ = self.section(x as usize);
                }
            }
            match t_get(&self.trailer_of(off), b"Prev") {
                Some(p) => off = p,
                None => break,
            }
        }
        !self.xref.is_empty()
    }
    /// The trailer of the section at `off`, read again (cheap: only its dictionary).
    fn trailer_of(&self, off: i64) -> Dict {
        let b = &self.data;
        let off = off as usize;
        if b.get(off..off + 4) == Some(b"xref") {
            if let Some(t) = b.get(off..).and_then(|s| s.windows(7).position(|w| w == b"trailer")) {
                let mut l = Lexer::new(b, off + t + 7);
                if let Some(Obj::Dict(d)) = l.object(0) {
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
        let b = &self.data;
        let mut l = Lexer::new(b, off);
        l.skip_white();
        if b.get(l.pos..l.pos + 4) == Some(b"xref") {
            l.pos += 4;
            loop {
                let save = l.pos;
                match (l.token(), l.token()) {
                    (Some(Tok::Obj(Obj::Int(s))), Some(Tok::Obj(Obj::Int(n)))) if s >= 0 && n >= 0 => {
                        if self.xref.len() + n as usize > MAX_OBJECTS {
                            return None;
                        }
                        l.skip_white();
                        for k in 0..n {
                            // `oooooooooo ggggg n` with any line ending; read by tokens.
                            let (o, _g, t) = (l.token(), l.token(), l.token());
                            let (Some(Tok::Obj(Obj::Int(o))), Some(Tok::Keyword(t))) = (o, t) else { break };
                            let num = s + k;
                            if t == b"n" && o > 0 && num <= u32::MAX as i64 {
                                self.xref.entry(num as u32).or_insert(Entry::At(o as usize));
                            } else if num <= u32::MAX as i64 {
                                // Free in a newer section: older ones must not bring it back.
                                self.xref.entry(num as u32).or_insert(Entry::At(usize::MAX));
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
        let (data, _) = filters::decode(&s.raw, &s.dict, filters::MAX_OUTPUT).ok()?;
        let w: Vec<usize> = s.dict.get(b"W")?.as_array()?.iter().map(|x| x.as_i64().unwrap_or(0).clamp(0, 8) as usize).collect();
        if w.len() < 3 {
            return None;
        }
        let size = s.dict.get(b"Size").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, MAX_OBJECTS as i64);
        let index: Vec<i64> = match s.dict.get(b"Index").and_then(|x| x.as_array()) {
            Some(a) => a.iter().filter_map(|x| x.as_i64()).collect(),
            None => vec![0, size],
        };
        let row = w[0] + w[1] + w[2];
        if row == 0 {
            return None;
        }
        let field = |r: &[u8], from: usize, n: usize| r[from..from + n].iter().fold(0u64, |a, b| a << 8 | *b as u64);
        let mut rows = data.chunks_exact(row);
        for pair in index.chunks_exact(2) {
            let (start, n) = (pair[0].max(0), pair[1].clamp(0, MAX_OBJECTS as i64));
            for k in 0..n {
                let Some(r) = rows.next() else { break };
                let t = if w[0] == 0 { 1 } else { field(r, 0, w[0]) };
                let (a, c) = (field(r, w[0], w[1]), field(r, w[0] + w[1], w[2]));
                let num = start + k;
                if num > u32::MAX as i64 || self.xref.len() >= MAX_OBJECTS {
                    continue;
                }
                let e = match t {
                    0 => Entry::At(usize::MAX),
                    1 => Entry::At(a as usize),
                    2 if a <= u32::MAX as u64 && c <= u32::MAX as u64 => Entry::In(a as u32, c as u32),
                    _ => continue,
                };
                self.xref.entry(num as u32).or_insert(e);
            }
        }
        Some(s.dict.clone())
    }

    /// Finds every `N G obj` in the file; the last one of each number wins, as in an update.
    fn rebuild(&mut self) {
        self.rebuilt = true;
        self.xref.clear();
        self.cache.borrow_mut().clear();
        let b = &self.data;
        let mut found: Vec<(u32, usize)> = vec![];
        let mut i = 0;
        while let Some(k) = b[i..].windows(3).position(|w| w == b"obj") {
            let at = i + k;
            i = at + 3;
            // Back over `N G `.
            let mut j = at;
            let back = |j: &mut usize, digits: bool| {
                let e = *j;
                while *j > 0 && (if digits { b[*j - 1].is_ascii_digit() } else { crate::object::is_white(b[*j - 1]) }) {
                    *j -= 1;
                }
                e - *j
            };
            if back(&mut j, false) == 0 || back(&mut j, true) == 0 || back(&mut j, false) == 0 {
                continue;
            }
            let ns = j;
            if back(&mut j, true) == 0 || (j > 0 && b[j - 1].is_ascii_alphanumeric()) {
                continue;
            }
            let Ok(n) = std::str::from_utf8(&b[j..ns]).unwrap_or("").trim().parse::<u32>() else { continue };
            if found.len() < MAX_OBJECTS {
                found.push((n, j));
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
                for (k, v) in d.0 {
                    t.insert(&k, v);
                }
            }
            i += k + 7;
        }
        self.trailer = t;
        // Objects in object streams, and the trailer of a cross-reference stream.
        let nums: Vec<u32> = found.iter().map(|x| x.0).collect();
        for n in nums {
            let Some(o) = self.get(n) else { continue };
            let Some(d) = o.as_dict() else { continue };
            match d.get(b"Type").and_then(|t| t.as_name()) {
                Some(b"ObjStm") => {
                    if let Some(list) = self.stream_index(n) {
                        for (k, (m, _)) in list.iter().enumerate() {
                            self.xref.entry(*m).or_insert(Entry::In(n, k as u32));
                        }
                    }
                }
                Some(b"XRef") => {
                    for k in [&b"Root"[..], b"Info", b"Encrypt", b"ID"] {
                        if let (Some(v), None) = (d.get(k), self.trailer.get(k)) {
                            self.trailer.insert(k, v.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        if self.root().is_none() {
            let mut catalog = None;
            for (n, _) in &found {
                if self.get(*n).and_then(|o| o.as_dict().and_then(|d| d.get(b"Type")).and_then(|t| t.as_name()).map(|t| t == b"Catalog")) == Some(true) {
                    catalog = Some(*n);
                }
            }
            if let Some(n) = catalog {
                self.trailer.insert(b"Root", Obj::Ref(n, 0));
            }
        }
        self.cache.borrow_mut().clear();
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
            return Err(Error::Unsupported("security handler other than the standard one".into()));
        }
        let v = num(b"V", 0);
        let r = num(b"R", 2);
        let mut length = (num(b"Length", 40).clamp(40, 256) / 8) as usize;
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
                _ => (Method::Rc4, l),
            }
        };
        let (strings, streams) = if v >= 4 {
            let (a, la) = method(d.get(b"StrF").and_then(|o| o.as_name()).or(Some(b"Identity")));
            let (b, lb) = method(d.get(b"StmF").and_then(|o| o.as_name()).or(Some(b"Identity")));
            if let Some(l) = la.or(lb) {
                length = l;
            }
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
            p: num(b"P", -1) as i32,
            encrypt_metadata: d.get(b"EncryptMetadata") != Some(&Obj::Bool(false)),
            strings,
            streams,
            id,
        };
        drop(e);
        let tried = match Decryptor::open(&h, "") {
            Ok(x) => Ok(x),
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
        // What was read before knowing the key was read encrypted.
        self.cache.borrow_mut().clear();
        self.streams.borrow_mut().clear();
        self.stream_data.borrow_mut().clear();
        Ok(())
    }

    /// Whether the file is encrypted (and opened).
    pub fn encrypted(&self) -> bool {
        self.crypt.is_some()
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
    fn object_at(&self, off: usize, n: u32, decrypt: bool) -> Option<Obj> {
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
                    // A wrong length: up to the next `endstream`, without the line end before.
                    let e = b[p..].windows(9).position(|w| w == b"endstream").map_or(b.len(), |k| p + k);
                    let mut e = e;
                    if e > p && b[e - 1] == b'\n' {
                        e -= 1;
                    }
                    if e > p && b[e - 1] == b'\r' {
                        e -= 1;
                    }
                    e
                };
                let mut raw = b[p..end.min(b.len())].to_vec();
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
    fn decrypt_strings(&self, o: &mut Obj, n: u32, g: u16, depth: usize) {
        let Some(c) = &self.crypt else { return };
        if Some(n) == self.encrypt_obj || depth > crate::object::MAX_DEPTH {
            return;
        }
        match o {
            Obj::Str(s) => *s = c.decrypt(n, g, s, true),
            Obj::Array(a) => a.iter_mut().for_each(|x| self.decrypt_strings(x, n, g, depth + 1)),
            Obj::Dict(d) => d.0.iter_mut().for_each(|x| self.decrypt_strings(&mut x.1, n, g, depth + 1)),
            _ => {}
        }
    }

    /// The numbers and offsets of the objects of object stream `s`.
    fn stream_index(&self, s: u32) -> Option<Rc<Vec<(u32, usize)>>> {
        if let Some(x) = self.streams.borrow().get(&s) {
            return Some(x.clone());
        }
        let o = self.get(s)?;
        let st = o.as_stream()?;
        let (data, _) = filters::decode(&st.raw, &st.dict, filters::MAX_OUTPUT).ok()?;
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
        self.stream_data.borrow_mut().insert(s, Rc::new(data));
        Some(v)
    }
    fn in_stream(&self, s: u32, k: u32, n: u32) -> Option<Obj> {
        let idx = self.stream_index(s)?;
        let data = self.stream_data.borrow().get(&s)?.clone();
        // By index, or by number when the index is wrong.
        let off = match idx.get(k as usize) {
            Some(&(m, off)) if m == n => off,
            _ => idx.iter().find(|x| x.0 == n)?.1,
        };
        let mut l = Lexer::new(&data, off);
        l.object(0)
    }

    /// The decoded data of a stream, up to an image codec.
    pub fn decode(&self, s: &Stream) -> Option<(Vec<u8>, filters::Codec)> {
        filters::decode(&s.raw, &s.dict, filters::MAX_OUTPUT).ok()
    }
}

fn t_get(d: &Dict, k: &[u8]) -> Option<i64> {
    d.get(k).and_then(|o| o.as_i64()).filter(|v| *v >= 0)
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

//! Incremental updates (ISO 32000-2, 7.5.6): objects written as PDF syntax and added after the
//! end of a file, which stays as it was, byte by byte.
use crate::file::File;
use crate::object::{Dict, Lexer, Obj, Stream};
use crate::Error;
use std::collections::{BTreeMap, BTreeSet};

/// Writes an object as PDF syntax. Streams are not rewritten here (`stream`).
pub fn write(o: &Obj, out: &mut Vec<u8>) -> Result<(), Error> {
    use std::io::Write as _;
    match o {
        Obj::Null => out.extend_from_slice(b"null"),
        Obj::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Obj::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Obj::Real(r) => {
            let _ = write!(out, "{}", if r.is_finite() { *r } else { 0. });
        }
        Obj::Str(s) => {
            out.push(b'<');
            for c in s {
                let _ = write!(out, "{c:02X}");
            }
            out.push(b'>');
        }
        Obj::Name(n) => name(n, out),
        Obj::Array(a) => {
            out.push(b'[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                write(x, out)?;
            }
            out.push(b']');
        }
        Obj::Dict(d) => dict(d, out)?,
        Obj::Stream(_) => return Err(Error::Unsupported("a stream would have to be rewritten".into())),
        Obj::Ref(n, g) => {
            let _ = write!(out, "{n} {g} R");
        }
    }
    Ok(())
}

pub fn name(n: &[u8], out: &mut Vec<u8>) {
    out.push(b'/');
    for &c in n {
        if (0x21..0x7F).contains(&c) && !crate::object::is_delim(c) && c != b'#' {
            out.push(c);
        } else {
            out.extend_from_slice(format!("#{c:02X}").as_bytes());
        }
    }
}

fn dict(d: &Dict, out: &mut Vec<u8>) -> Result<(), Error> {
    out.extend_from_slice(b"<<");
    for (k, v) in &d.0 {
        name(k, out);
        out.push(b' ');
        write(v, out)?;
    }
    out.extend_from_slice(b">>");
    Ok(())
}

/// Writes a stream, with the data as it is.
pub fn stream(s: &Stream, out: &mut Vec<u8>) -> Result<(), Error> {
    dict(&s.dict, out)?;
    out.extend_from_slice(b"stream\n");
    out.extend_from_slice(&s.raw);
    out.extend_from_slice(b"\nendstream");
    Ok(())
}

/// A cheap identifier for a file that had none (`/ID`): not secret, only different.
fn identifier(b: &[u8], salt: &str) -> String {
    let mut h: [u64; 2] = [0xcbf29ce484222325, 0x84222325cbf29ce4];
    let head = &b[..b.len().min(1 << 20)];
    let tail = &b[b.len().saturating_sub(1 << 20)..];
    for (i, part) in [head, tail, salt.as_bytes(), &(b.len() as u64).to_le_bytes()].iter().enumerate() {
        for &c in *part {
            for (j, x) in h.iter_mut().enumerate() {
                *x ^= c as u64 ^ (i + j) as u64;
                *x = x.wrapping_mul(0x100000001b3);
            }
        }
    }
    format!("{:016X}{:016X}", h[0], h[1])
}

/// Objects of the update: number, generation and the bytes between `obj` and `endobj`.
pub type Objects = BTreeMap<u32, (u16, Vec<u8>)>;

/// The dictionary of an object, to change it.
pub fn dict_of(f: &File, n: u32) -> Result<Dict, Error> {
    match f.get(n).as_deref() {
        Some(Obj::Dict(d)) => Ok(d.clone()),
        Some(Obj::Stream(_)) => Err(Error::Unsupported("a stream would have to be rewritten".into())),
        _ => Err(Error::Damaged("an object of the document is missing".into())),
    }
}

/// What is going to be added to a file.
pub struct Update<'a> {
    b: &'a [u8],
    f: &'a File,
    pub objs: Objects,
    /// The first number not used.
    pub next: u32,
    /// The catalog.
    pub root: (u32, u16),
    prev: usize,
    stream_xref: bool,
    /// The objects that went through `set`: in an encrypted file, all have to.
    sealed: BTreeSet<u32>,
}

/// Where each object of the update is.
pub type Offsets = BTreeMap<u32, (usize, u16)>;

impl<'a> Update<'a> {
    /// An update of the file `b`, open as `f`.
    pub fn new(b: &'a [u8], f: &'a File) -> Result<Update<'a>, Error> {
        if f.rebuilt {
            return Err(Error::Damaged("la tabla de referencias cruzadas está rota".into()));
        }
        // One that says it is encrypted and could not be understood.
        if !f.encrypted() && f.trailer.get(b"Encrypt").is_some_and(|e| *e != Obj::Null) {
            return Err(Error::Unsupported("el cifrado del PDF no se puede escribir".into()));
        }
        let prev = *f.chain.first().ok_or_else(|| Error::Damaged("no hay tabla de referencias cruzadas".into()))?;
        let size = f.trailer.get(b"Size").and_then(Obj::as_i64).filter(|s| (1..(1 << 30)).contains(s)).ok_or_else(|| Error::Damaged("falta /Size".into()))? as u32;
        // The table may have more objects than it says, free ones too: none is written over.
        let used = f.entries().keys().max().copied().unwrap_or(0);
        let next = used.checked_add(1).map(|n| n.max(size)).filter(|n| *n < 1 << 30).ok_or(Error::TooLarge)?;
        let Some(Obj::Ref(rn, rg)) = f.trailer.get(b"Root").cloned() else { return Err(Error::Damaged("falta el catálogo del documento".into())) };
        let stream_xref = {
            let mut l = Lexer::new(b, prev);
            l.skip_white();
            !b[l.pos..].starts_with(b"xref")
        };
        Ok(Update { b, f, objs: Objects::new(), next, root: (rn, rg), prev, stream_xref, sealed: BTreeSet::new() })
    }

    /// Changes object `n`, or adds it, encrypted if the file is.
    pub fn set(&mut self, n: u32, g: u16, o: &Obj) -> Result<(), Error> {
        let mut v = vec![];
        match self.f.seal(o, n, g)? {
            Obj::Stream(s) => stream(&s, &mut v)?,
            o => write(&o, &mut v)?,
        }
        self.objs.insert(n, (g, v));
        self.sealed.insert(n);
        Ok(())
    }
    /// Object `n` already written, with its strings encrypted if the file is (`File::seal`).
    pub fn set_written(&mut self, n: u32, g: u16, v: Vec<u8>) {
        self.objs.insert(n, (g, v));
        self.sealed.insert(n);
    }
    /// Adds a new object, encrypted if the file is, and gives its number.
    pub fn add_sealed(&mut self, o: &Obj) -> Result<u32, Error> {
        let n = self.next;
        self.set(n, 0, o)?;
        self.next += 1;
        Ok(n)
    }

    /// The file with the update after it. `salt`: something of this update, for the `/ID` of a
    /// file without one.
    pub fn finish(self, salt: &str) -> Result<(Vec<u8>, Offsets), Error> {
        use std::io::Write as _;
        let Update { b, f, objs, mut next, root: (rn, rg), prev, stream_xref, sealed } = self;
        if f.encrypted() && objs.keys().any(|n| !sealed.contains(n)) {
            return Err(Error::Unsupported("el cifrado del PDF no se puede escribir".into()));
        }
        let mut out = b.to_vec();
        if !out.ends_with(b"\n") && !out.ends_with(b"\r") {
            out.push(b'\n');
        }
        let mut offsets: BTreeMap<u32, (usize, u16)> = BTreeMap::new();
        for (num, (g, body)) in &objs {
            offsets.insert(*num, (out.len(), *g));
            let _ = write!(out, "{num} {g} obj\n");
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let as_it_is = |k: &str| -> Result<String, Error> {
            let mut v = vec![];
            if let Some(o) = f.trailer.get(k.as_bytes()) {
                name(k.as_bytes(), &mut v);
                v.push(b' ');
                write(o, &mut v)?;
            }
            Ok(String::from_utf8_lossy(&v).into_owned())
        };
        let id = match f.trailer.get(b"ID").map(|x| f.resolve(x).clone()) {
            Some(Obj::Array(a)) if a.len() == 2 && a.iter().all(|x| x.as_str().is_some()) => {
                let mut v = vec![];
                write(&Obj::Array(a), &mut v)?;
                String::from_utf8_lossy(&v).into_owned()
            }
            _ => {
                let x = identifier(b, salt);
                format!("[<{x}><{x}>]")
            }
        };
        // The key of an encrypted file comes from both: not even one that is missing is mended.
        let id = if f.encrypted() { format!("{}{}", as_it_is("ID")?, as_it_is("Encrypt")?) } else { format!("/ID{id}") };
        let info = match f.trailer.get(b"Info") {
            Some(Obj::Ref(i, g)) => format!("/Info {i} {g} R"),
            _ => String::new(),
        };
        let xref_at = out.len();
        if stream_xref && xref_at > u32::MAX as usize {
            // The cross-reference stream has room for 4-byte offsets.
            return Err(Error::TooLarge);
        }
        if stream_xref {
            let me = next;
            next += 1;
            offsets.insert(me, (xref_at, 0));
            let (mut rows, mut index) = (vec![], String::new());
            let nums: Vec<u32> = offsets.keys().copied().collect();
            let mut i = 0;
            while i < nums.len() {
                let mut j = i;
                while j + 1 < nums.len() && nums[j + 1] == nums[j] + 1 {
                    j += 1;
                }
                let _ = std::fmt::Write::write_fmt(&mut index, format_args!("{} {} ", nums[i], j - i + 1));
                for k in &nums[i..=j] {
                    let (o, g) = offsets[k];
                    rows.push(1u8);
                    rows.extend_from_slice(&(o as u32).to_be_bytes());
                    rows.extend_from_slice(&g.to_be_bytes());
                }
                i = j + 1;
            }
            let _ = write!(out, "{me} 0 obj\n<</Type/XRef/Size {next}/W[1 4 2]/Index[{}]/Root {rn} {rg} R{info}{id}/Prev {prev}/Length {}>>stream\n", index.trim_end(), rows.len());
            out.extend_from_slice(&rows);
            out.extend_from_slice(b"\nendstream\nendobj\n");
        } else {
            out.extend_from_slice(b"xref\n");
            let nums: Vec<u32> = offsets.keys().copied().collect();
            let mut i = 0;
            while i < nums.len() {
                let mut j = i;
                while j + 1 < nums.len() && nums[j + 1] == nums[j] + 1 {
                    j += 1;
                }
                let _ = write!(out, "{} {}\n", nums[i], j - i + 1);
                for k in &nums[i..=j] {
                    let (o, g) = offsets[k];
                    let _ = write!(out, "{o:010} {g:05} n \n");
                }
                i = j + 1;
            }
            let _ = write!(out, "trailer\n<</Size {next}/Root {rn} {rg} R{info}{id}/Prev {prev}>>\n");
        }
        let _ = write!(out, "startxref\n{xref_at}\n%%EOF\n");
        Ok((out, offsets))
    }
}

/// Checks that an update only changed what filling in or signing changes: each object there was
/// is as it was, but for some keys of the dictionaries of fields, pages and the catalog.
/// For the tests and the fuzzer.
#[doc(hidden)]
pub fn check_kept(before: &[u8], after: &[u8], password: Option<&str>) -> Result<(), String> {
    kept(before, after, password, false)
}
/// The same for signing, which also adds to the lists of annotations and fields, and to the tags.
#[doc(hidden)]
pub fn check_signed(before: &[u8], after: &[u8], password: Option<&str>) -> Result<(), String> {
    kept(before, after, password, true)
}
fn kept(before: &[u8], after: &[u8], password: Option<&str>, signed: bool) -> Result<(), String> {
    const CHANGE: [&[u8]; 13] = [b"V", b"I", b"RV", b"AS", b"AP", b"XFA", b"AcroForm", b"Annots", b"Fields", b"SigFlags", b"StructTreeRoot", b"Extensions", b"Version"];
    const TAGS: [&[u8]; 5] = [b"K", b"Nums", b"ParentTree", b"ParentTreeNextKey", b"Tabs"];
    let open = |b: &[u8]| File::open(b.to_vec(), password).map_err(|e| format!("{e:?}"));
    let (old, new) = (open(before)?, open(after)?);
    // A string or a dictionary that nobody closes goes on to the end of the file: with something
    // after it, it says more, though not a byte of it has changed.
    let open_ended = |n: u32| {
        let Some(crate::file::Entry::At(at)) = old.entries().get(&n).copied() else { return false };
        let mut l = Lexer::new(old.data(), at);
        for _ in 0..3 {
            l.token();
        }
        l.object(0);
        l.skip_white();
        l.pos >= old.data().len()
    };
    if old.encrypted() {
        for k in [&b"Encrypt"[..], b"ID"] {
            if old.trailer.get(k) != new.trailer.get(k) {
                return Err(format!("/{} is not the one there was", String::from_utf8_lossy(k)));
            }
        }
    }
    let rest = |o: &Obj| match o {
        Obj::Dict(d) => Obj::Dict(Dict(d.0.iter().filter(|(k, _)| !CHANGE.contains(&&k[..]) && !(signed && TAGS.contains(&&k[..]))).cloned().collect())),
        o => o.clone(),
    };
    // `160.` is written again as `160`: the same number.
    fn plain(o: &Obj) -> Obj {
        match o {
            Obj::Real(v) if v.fract() == 0. && v.abs() < 1e15 => Obj::Int(*v as i64),
            Obj::Array(a) => Obj::Array(a.iter().map(plain).collect()),
            Obj::Dict(d) => Obj::Dict(Dict(d.0.iter().map(|(k, v)| (k.clone(), plain(v))).collect())),
            o => o.clone(),
        }
    }
    for n in old.entries().keys() {
        let (a, b) = (old.get(*n), new.get(*n));
        let same = match (a.as_deref(), b.as_deref()) {
            (Some(Obj::Array(a)), Some(Obj::Array(b))) if signed => b.starts_with(a) || b.len() >= a.len() && a.iter().zip(b).all(|(a, b)| plain(a) == plain(b)),
            (Some(a), Some(b)) => a == b || plain(&rest(a)) == plain(&rest(b)),
            // What could not be read before is nothing to keep.
            (a, _) => a.is_none(),
        };
        // One that cannot be read for how much there is says nothing.
        if !same && !old.exhausted.get() && !new.exhausted.get() && !open_ended(*n) {
            return Err(format!("object {n} is not the one there was"));
        }
    }
    Ok(())
}

//! The ZIP container of ODF and OOXML, as the signature checks read it.
use ooxml::light_sort::LightSort as _;
use crate::c14n;
use crate::dsig::{Problem, Reference, Transform};
use crate::Error;
use std::io::{Cursor, Read};

/// Largest part hashed (the readers of the suite stop at the same size).
pub const MAX_PART: u64 = 512 << 20;
/// Largest signature part read.
pub const MAX_SIGNATURE_PART: u64 = 4 << 20;
/// Most entries in a package.
pub const MAX_ENTRIES: usize = 100_000;

/// Parts hashed for all the signatures of a document, at most (repeated references are hashed
/// once), and bytes read for them.
pub const MAX_DIGESTS: usize = 4096;
pub const MAX_BYTES: u64 = 2 << 30;

/// The digests of the parts of one document, shared by all its signatures: a reference that
/// repeats a part, its transforms and hash costs nothing, and the work has a ceiling.
pub struct Digests {
    cache: std::collections::HashMap<String, Result<Vec<u8>, Problem>>,
    left: usize,
    bytes: u64,
}

impl Default for Digests {
    fn default() -> Self {
        Digests { cache: Default::default(), left: MAX_DIGESTS, bytes: MAX_BYTES }
    }
}

impl Digests {
    /// Counts a digest that is not kept (its work has side effects for each signature).
    pub fn charge(&mut self) -> Result<(), Problem> {
        if self.left == 0 {
            return Err(Problem::Unsupported("too many references".into()));
        }
        self.left -= 1;
        Ok(())
    }
    /// The digest of part `n` for reference `r`, worked out by `f` with what may still be read.
    pub fn get(&mut self, n: &str, r: &Reference, f: impl FnOnce(u64) -> Result<(Vec<u8>, u64), Problem>) -> Result<Vec<u8>, Problem> {
        let key = format!("{n}\0{:?}\0{:?}", r.transforms, r.hash);
        if let Some(d) = self.cache.get(&key) {
            return d.clone();
        }
        if self.left == 0 {
            return Err(Problem::Unsupported("too many references".into()));
        }
        self.left -= 1;
        let d = f(self.bytes.min(MAX_PART)).map(|(d, read)| {
            self.bytes = self.bytes.saturating_sub(read);
            d
        });
        self.cache.insert(key, d.clone());
        d
    }
}

pub struct Package<'a> {
    zip: zip::ZipArchive<Cursor<&'a [u8]>>,
    /// The names of the entries that are files, as they are in the ZIP.
    pub names: Vec<String>,
}

/// How the readers of the suite compare part names.
pub fn normal(n: &str) -> String {
    n.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}

impl<'a> Package<'a> {
    pub fn open(b: &'a [u8]) -> Result<Package<'a>, Error> {
        let zip = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| Error::Malformed("not a ZIP package".into()))?;
        if zip.len() > MAX_ENTRIES {
            return Err(Error::Malformed("too many entries".into()));
        }
        let mut names = vec![];
        let mut seen = std::collections::HashSet::new();
        for n in zip.file_names() {
            let n = n.map_err(|_| Error::Malformed("name of an entry".into()))?;
            let n: &str = &n;
            // Two entries the readers would take for the same part: what is shown could be
            // the one that was not checked.
            if !seen.insert(normal(n)) {
                return Err(Error::Malformed("the package has two parts with the same name".into()));
            }
            if !n.ends_with('/') {
                names.push(n.to_string());
            }
        }
        names.light_sort();
        Ok(Package { zip, names })
    }
    pub fn has(&self, n: &str) -> bool {
        self.names.iter().any(|x| x == n)
    }
    /// The content of an entry, by its exact name.
    pub fn read(&mut self, n: &str, limit: u64) -> Result<Vec<u8>, Problem> {
        if !self.has(n) {
            return Err(Problem::Missing);
        }
        let f = self.zip.by_name(n).map_err(|_| Problem::Missing)?;
        if f.size() > limit {
            return Err(Problem::Unsupported("part too large".into()));
        }
        // The declared size is the file's word: room for more is made as the bytes come.
        let mut v = Vec::with_capacity(f.size().min(1 << 20) as usize);
        // A wrong CRC or a truncated stream ends in an error here.
        f.take(limit + 1).read_to_end(&mut v).map_err(|_| Problem::Changed)?;
        if v.len() as u64 > limit {
            return Err(Problem::Unsupported("part too large".into()));
        }
        Ok(v)
    }
}

/// The part a package reference points to: a relative path, percent-decoded. `None` for
/// anything else (absolute addresses, other schemes, `..`).
pub fn part_name(uri: &str, absolute_ok: bool) -> Option<String> {
    let path = uri.split('?').next()?;
    if path.contains('#') || path.contains(':') || path.contains('\\') {
        return None;
    }
    let path = match path.strip_prefix('/') {
        Some(p) if absolute_ok => p,
        Some(_) => return None,
        None => path,
    };
    let b = path.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(out).ok()?;
    if s.is_empty() || s.split('/').any(|x| x.is_empty() || x == "." || x == "..") {
        return None;
    }
    Some(s)
}

/// A part name as a URI reference: what is not safe in one is percent-encoded.
pub fn uri_of(name: &str) -> String {
    let mut s = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/!$&'()*+,;=@".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Hashes the bytes of a part with the transforms of its reference (none, or one
/// canonicalization).
pub fn digest_part(r: &Reference, b: &[u8]) -> Result<Vec<u8>, Problem> {
    match r.transforms.as_slice() {
        [] => Ok(r.hash.digest(b)),
        [Transform::C14n(m, p)] => {
            let mut h = r.hash.hasher();
            c14n::document(b, *m, p, &mut h).map_err(|e| match e {
                Error::Unsupported(w) => Problem::Unsupported(w),
                // XML that does not read is not what was signed.
                _ => Problem::Changed,
            })?;
            Ok(h.finish())
        }
        _ => Err(Problem::Unsupported("transforms of a part".into())),
    }
}

/// Random identifiers for the elements of a new signature.
pub fn random_id() -> String {
    let mut b = [0u8; 16];
    if getrandom::fill(&mut b).is_err() {
        // Uniqueness inside one file is all that is needed.
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b = t.to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_references() {
        assert_eq!(part_name("content.xml", false).as_deref(), Some("content.xml"));
        assert_eq!(part_name("Pictures/a%20b.png", false).as_deref(), Some("Pictures/a b.png"));
        assert_eq!(part_name("/word/document.xml?ContentType=x", true).as_deref(), Some("word/document.xml"));
        for u in ["/abs.xml", "../x", "a//b", "http://x/y", "a/./b", "%zz", "", "a#b"] {
            assert_eq!(part_name(u, false), None, "{u}");
        }
        assert_eq!(part_name(&uri_of("Pictures/a b ñ.png"), false).as_deref(), Some("Pictures/a b ñ.png"));
    }
    /// Found by the fuzzer: one byte of the size a 5 KB package declares for a part made its
    /// reader reserve 352 MB.
    #[test]
    fn a_declared_size_reserves_nothing() {
        let mut b = include_bytes!("../tests/data/libreoffice-xmlsec1.odt").to_vec();
        // The entry of content.xml in the central directory; its size is 22 bytes before the name.
        let at = b.windows(4).enumerate().filter(|(i, w)| *w == b"PK\x01\x02" && b[i + 46..].starts_with(b"content.xml")).map(|x| x.0).next().unwrap();
        b[at + 27] = 0x16;
        let v = Package::open(&b).unwrap().read("content.xml", MAX_PART).unwrap_or_default();
        assert!(v.capacity() < 4 << 20, "{}", v.capacity());
    }
}

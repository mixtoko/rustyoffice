//! OpenDocument package encryption (ODF 1.2-1.4, section 3.8 of part 2 of the standard, plus
//! LibreOffice's whole-package variant).
//!
//! Two layouts exist:
//! - Per entry: every file of the package (except `mimetype` and the manifest) is deflated,
//!   then encrypted on its own, and `META-INF/manifest.xml` describes how in an
//!   `encryption-data` element: AES-256-CBC (or Blowfish-CFB in OpenOffice 1 and 2), a key
//!   from PBKDF2-HMAC-SHA1 over a SHA-1 or SHA-256 start key, and a checksum of the first
//!   kilobyte to tell a wrong password.
//! - Whole package (recent LibreOffice): the plain package as one `encrypted-package` entry,
//!   AES-256-GCM with an Argon2id key.
//!
//! Decryption returns the plain package for the ODF readers; encryption turns a plain package
//! into either layout.
use ooxml::light_sort::LightSort;
use crate::primitives::{base64_decode, base64_encode, random, Aes, Hash, Secret};
use crate::{xml, Error, Result, MAX_SIZE};
use std::io::{Cursor, Read, Write};
use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scheme {
    /// Each entry with AES-256-CBC and PBKDF2: what ODF 1.2 and 1.3 define and every
    /// LibreOffice and OpenOffice since 2011 reads.
    #[default]
    PerEntry,
    /// The whole package in one entry, AES-256-GCM with Argon2id (LibreOffice 24.2 and later).
    WholePackage,
}

pub struct Decrypted {
    pub bytes: Vec<u8>,
    /// How it was encrypted, to encrypt it the same way when saving.
    pub scheme: Scheme,
}

const MANIFEST: &str = "META-INF/manifest.xml";
const WHOLE: &str = "encrypted-package";
const MAX_ENTRIES: usize = 20_000;
const MAX_MANIFEST: u64 = 16 << 20;
/// Most memory taken ahead on the word of a size the file declares; beyond it, buffers grow as
/// the data comes, so a small file cannot make the reader allocate what it claims.
const INITIAL: u64 = 1 << 20;
/// Bounds on what a file may ask the key derivation to do.
const MAX_ITERATIONS: u32 = 2_000_000;
/// Argon2id: at most four times LibreOffice's memory (64 MiB) and a few times its passes (3).
const MAX_ARGON_MEMORY_KIB: u32 = 256 << 10;
const MAX_ARGON_PASSES: u32 = 10;
/// Work a whole file may ask for: SHA-1 blocks of PBKDF2 over all its keys (LibreOffice's
/// 100,000 rounds of a 32-byte key, two blocks, for a thousand entries with their own salt).
const MAX_TOTAL_ITERATIONS: u64 = 200_000_000;
/// Of that, what the keys may ask for beyond what LibreOffice does for each: a small file cannot keep the program at work.
const MAX_BEYOND: u64 = 20_000_000;
const USUAL: u64 = 2 * PBKDF2_ITERATIONS as u64;
/// What LibreOffice writes.
const PBKDF2_ITERATIONS: u32 = 100_000;
const ARGON: (u32, u32, u32) = (3, 65_536, 4);

const AES256_CBC: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";
const AES256_GCM: &str = "http://www.w3.org/2009/xmlenc11#aes256-gcm";
const SHA256: &str = "http://www.w3.org/2000/09/xmldsig#sha256";
const SHA256_1K: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256-1k";
const ARGON2ID: &str = "urn:org:documentfoundation:names:experimental:office:manifest:argon2id";

fn damaged(what: &str) -> Error {
    Error::Damaged(what.into())
}

fn archive(b: &[u8]) -> Result<ooxml::Archive<'_>> {
    let z = ooxml::archive(b).map_err(|_| damaged("not a ZIP package"))?;
    if z.len() > MAX_ENTRIES {
        return Err(damaged("too many entries"));
    }
    Ok(z)
}

fn read_entry(z: &mut ooxml::Archive, name: &str, max: u64) -> Option<Vec<u8>> {
    let f = z.by_name(name).ok()?;
    if f.size() > max {
        return None;
    }
    // The declared size is the file's word: room for it is made as the bytes come.
    let mut v = Vec::with_capacity(f.size().min(INITIAL) as usize);
    f.take(max).read_to_end(&mut v).ok()?;
    Some(v)
}

/// Whether an OpenDocument package has encrypted entries. Only the manifest is read.
pub fn is_encrypted(b: &[u8]) -> bool {
    let Ok(mut z) = archive(b) else { return false };
    if z.index_for_name(WHOLE).is_some() {
        return true;
    }
    read_entry(&mut z, MANIFEST, MAX_MANIFEST).is_some_and(|m| has_encryption_data(&m))
}

/// Whether a manifest has an `encryption-data` element (the text alone may be in a name).
fn has_encryption_data(m: &[u8]) -> bool {
    // The quick look first: almost every manifest is plain.
    memchr_str(m, b"encryption-data") && xml::tags(&String::from_utf8_lossy(m)).any(|t| t.name == "encryption-data" && !t.closing)
}

fn memchr_str(h: &[u8], n: &[u8]) -> bool {
    h.windows(n.len()).any(|w| w == n)
}

/// How one entry is encrypted, from its `manifest:file-entry`.
#[derive(Debug, Default, Clone)]
struct EntryCrypto {
    path: String,
    size: Option<u64>,
    checksum_type: Option<String>,
    checksum: Option<Vec<u8>>,
    algorithm: String,
    iv: Vec<u8>,
    start_key: Option<String>,
    derivation: String,
    iterations: u32,
    salt: Vec<u8>,
    key_size: usize,
    argon: (u32, u32, u32),
}

struct Manifest {
    entries: Vec<EntryCrypto>,
    /// Byte ranges of the `encryption-data` elements, to remove them.
    spans: Vec<(usize, usize)>,
}

fn parse_manifest(text: &str) -> Result<Manifest> {
    let mut entries = vec![];
    let mut spans = vec![];
    let mut current: Option<EntryCrypto> = None;
    let mut data_start = None;
    let num = |t: &xml::Tag, n: &str| t.get(n).and_then(|v| v.trim().parse::<u64>().ok());
    for t in xml::tags(text) {
        match (t.name, t.closing) {
            ("file-entry", false) => {
                let e = EntryCrypto { path: t.get("full-path").unwrap_or("").to_string(), size: num(&t, "size"), ..Default::default() };
                current = if t.empty { None } else { Some(e) };
            }
            ("file-entry", true) => current = None,
            ("encryption-data", false) => {
                if let Some(e) = current.as_mut() {
                    e.checksum_type = t.get("checksum-type").map(String::from);
                    e.checksum = t.get("checksum").and_then(base64_decode);
                    e.algorithm = "Blowfish CFB".into();
                    e.derivation = "PBKDF2".into();
                    data_start = Some(t.span.0);
                }
            }
            ("encryption-data", true) => {
                if let (Some(e), Some(s)) = (current.as_ref(), data_start.take()) {
                    spans.push((s, t.span.1));
                    entries.push(e.clone());
                }
            }
            ("algorithm", false) => {
                if let Some(e) = current.as_mut() {
                    e.algorithm = t.get("algorithm-name").unwrap_or("").to_string();
                    e.iv = t.get("initialisation-vector").and_then(base64_decode).unwrap_or_default();
                }
            }
            ("start-key-generation", false) => {
                if let Some(e) = current.as_mut() {
                    e.start_key = t.get("start-key-generation-name").map(String::from);
                }
            }
            ("key-derivation", false) => {
                if let Some(e) = current.as_mut() {
                    e.derivation = t.get("key-derivation-name").unwrap_or("").to_string();
                    e.iterations = num(&t, "iteration-count").unwrap_or(0).min(u32::MAX as u64) as u32;
                    e.salt = t.get("salt").and_then(base64_decode).unwrap_or_default();
                    e.key_size = num(&t, "key-size").unwrap_or(16).min(64) as usize;
                    let a = |n: &str| num(&t, n).unwrap_or(0).min(u32::MAX as u64) as u32;
                    e.argon = (a("argon2-iterations"), a("argon2-memory"), a("argon2-lanes"));
                }
            }
            _ => {}
        }
    }
    Ok(Manifest { entries, spans })
}

fn start_key(e: &EntryCrypto, password: &[u8]) -> Result<Secret> {
    match e.start_key.as_deref() {
        None | Some("SHA1") | Some("http://www.w3.org/2000/09/xmldsig#sha1") => Ok(Hash::Sha1.digest(&[password])),
        Some(SHA256) | Some("http://www.w3.org/2001/04/xmlenc#sha256") | Some("urn:oasis:names:tc:opendocument:xmlns:manifest:1.0#sha256") => {
            Ok(Hash::Sha256.digest(&[password]))
        }
        Some(o) => Err(Error::Unsupported(format!("start key {o}"))),
    }
}

fn derive_key(e: &EntryCrypto, start: &[u8]) -> Result<Secret> {
    if e.salt.is_empty() || e.key_size < 16 {
        return Err(damaged("key derivation"));
    }
    let mut key = Zeroizing::new(vec![0u8; e.key_size]);
    if e.derivation == "PBKDF2" || e.derivation.ends_with("#pbkdf2") {
        if e.iterations == 0 || e.iterations > MAX_ITERATIONS {
            return Err(damaged("iteration count"));
        }
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(start, &e.salt, e.iterations, &mut key);
    } else if e.derivation.ends_with("argon2id") {
        let (t, m, p) = e.argon;
        if t == 0 || t > MAX_ARGON_PASSES || m > MAX_ARGON_MEMORY_KIB || p == 0 || p > 255 {
            return Err(damaged("Argon2 parameters"));
        }
        let params = argon2::Params::new(m, t, p, Some(e.key_size)).map_err(|_| damaged("Argon2 parameters"))?;
        argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
            .hash_password_into(start, &e.salt, &mut key)
            .map_err(|_| damaged("Argon2"))?;
    } else {
        return Err(Error::Unsupported(format!("key derivation {}", e.derivation)));
    }
    Ok(key)
}

/// Decrypts one entry's bytes to its compressed plain bytes. `None`: wrong key (for GCM).
fn decipher(e: &EntryCrypto, key: &[u8], data: &[u8]) -> Result<Option<Vec<u8>>> {
    let a = e.algorithm.as_str();
    if a.ends_with("-cbc") && a.contains("#aes") {
        if e.iv.len() != 16 || data.len() % 16 != 0 {
            return Err(damaged("AES-CBC data"));
        }
        let mut v = data.to_vec();
        Aes::new(key)?.cbc_decrypt(&e.iv, &mut v);
        // W3C padding: only the last byte counts.
        let pad = *v.last().unwrap_or(&0) as usize;
        if pad == 0 || pad > 16 || pad > v.len() {
            return Ok(None);
        }
        v.truncate(v.len() - pad);
        return Ok(Some(v));
    }
    if a.ends_with("-gcm") && a.contains("#aes") {
        use aes_gcm::aead::{Aead, KeyInit};
        // XML Encryption 1.1: the nonce goes in front of the cipher text (and the tag after it).
        if data.len() < 28 {
            return Err(damaged("AES-GCM data"));
        }
        let (nonce, data) = data.split_at(12);
        let nonce = aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(nonce).map_err(|_| damaged("AES-GCM nonce"))?;
        let r = match key.len() {
            32 => aes_gcm::Aes256Gcm::new_from_slice(key).map_err(|_| damaged("key"))?.decrypt(&nonce, data),
            16 => aes_gcm::Aes128Gcm::new_from_slice(key).map_err(|_| damaged("key"))?.decrypt(&nonce, data),
            n => return Err(Error::Unsupported(format!("AES-GCM key of {n} bytes"))),
        };
        return Ok(r.ok());
    }
    if a == "Blowfish CFB" || a.ends_with("#blowfish") {
        use blowfish::cipher::KeyInit;
        if e.iv.len() != 8 {
            return Err(damaged("Blowfish IV"));
        }
        let c = <blowfish::Blowfish>::new_from_slice(key).map_err(|_| damaged("Blowfish key"))?;
        Ok(Some(blowfish_cfb(&c, &e.iv, data, false)))
    } else {
        Err(Error::Unsupported(format!("algorithm {a}")))
    }
}

/// Blowfish in 64-bit CFB, as OpenOffice's `rtl_Cipher_ModeStream` does.
fn blowfish_cfb(c: &blowfish::Blowfish, iv: &[u8], data: &[u8], encrypt: bool) -> Vec<u8> {
    use blowfish::cipher::{Array, BlockCipherEncrypt};
    let mut reg: Array<u8, _> = Array::default();
    reg.copy_from_slice(&iv[..8]);
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks(8) {
        let mut k = reg.clone();
        c.encrypt_block(&mut k);
        let start = out.len();
        out.extend(chunk.iter().zip(k.iter()).map(|(x, k)| x ^ k));
        let cipher = if encrypt { &out[start..] } else { chunk };
        reg[..cipher.len()].copy_from_slice(cipher);
    }
    out
}

/// Raw deflate, charged to the room the file has left: a declared size is reserved before
/// inflating, an undeclared one chunk by chunk as it comes, so the limit depends on what the
/// entries hold and not on the order threads run. `None`: not deflate data, or not the
/// declared size (nothing stays charged then).
fn inflate(data: &[u8], size: Option<u64>, keys: &Keys) -> Result<Option<Vec<u8>>> {
    let mut d = flate2::read::DeflateDecoder::new(data);
    if let Some(s) = size {
        let s = usize::try_from(s).ok().filter(|s| *s <= MAX_SIZE).ok_or_else(|| damaged("too large"))?;
        keys.reserve(s)?;
        let mut v = Vec::with_capacity(s.min(INITIAL as usize));
        if (&mut d).take(s as u64 + 1).read_to_end(&mut v).is_err() || v.len() != s {
            keys.give_back(s);
            return Ok(None);
        }
        return Ok(Some(v));
    }
    let mut v = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        match d.read(&mut chunk) {
            Ok(0) => return Ok(Some(v)),
            Ok(n) => {
                if let Err(e) = keys.reserve(n) {
                    keys.give_back(v.len());
                    return Err(e);
                }
                v.extend_from_slice(&chunk[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                keys.give_back(v.len());
                return Ok(None);
            }
        }
    }
}

fn checksum_ok(e: &EntryCrypto, compressed: &[u8]) -> Result<bool> {
    let Some(want) = &e.checksum else { return Ok(true) };
    let t = e.checksum_type.as_deref().unwrap_or("SHA1/1K");
    let lower = t.to_ascii_lowercase();
    let hash = if lower.contains("sha256") { Hash::Sha256 } else if lower.contains("sha1") { Hash::Sha1 } else { return Err(Error::Unsupported(format!("checksum {t}"))) };
    let part = if lower.ends_with("1k") { &compressed[..compressed.len().min(1024)] } else { compressed };
    Ok(hash.digest(&[part])[..] == want[..])
}

/// What a key depends on: entries that share it share the key (and its cost).
#[derive(PartialEq, Eq, Clone)]
struct KeyParams {
    start: Option<String>,
    derivation: String,
    iterations: u32,
    salt: Vec<u8>,
    key_size: usize,
    argon: (u32, u32, u32),
    latin1: bool,
}

/// Derived keys of one file, shared by the threads that decrypt its entries, with the budget
/// of work the file may still ask for.
struct Keys<'a> {
    password: &'a str,
    /// OpenOffice hashed the password as UTF-8; very old files may have used Windows-1252.
    latin1: Option<Zeroizing<Vec<u8>>>,
    known: std::sync::Mutex<Vec<(KeyParams, Secret)>>,
    iterations: std::sync::atomic::AtomicU64,
    beyond: std::sync::atomic::AtomicU64,
    argon: std::sync::Mutex<u32>,
    /// The key just used to encrypt, to check the result without deriving it again.
    fixed: Option<Secret>,
    /// Plain bytes the file may still inflate to, reserved before inflating.
    room: std::sync::atomic::AtomicUsize,
}

impl<'a> Keys<'a> {
    fn new(password: &'a str) -> Keys<'a> {
        let latin1 = (!password.is_ascii() && password.chars().all(|c| (c as u32) < 256)).then(|| Zeroizing::new(password.chars().map(|c| c as u8).collect()));
        Keys { password, latin1, known: Default::default(), iterations: Default::default(), beyond: Default::default(), argon: Default::default(), fixed: None, room: MAX_SIZE.into() }
    }
    /// Takes `want` bytes of the room left, or says the file is too large.
    fn reserve(&self, want: usize) -> Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        self.room.try_update(Relaxed, Relaxed, |r| r.checked_sub(want)).map(|_| ()).map_err(|_| damaged("too large"))
    }
    fn give_back(&self, n: usize) {
        self.room.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    }
    fn get(&self, e: &EntryCrypto, latin1: bool) -> Result<Secret> {
        if let Some(k) = &self.fixed {
            return Ok(k.clone());
        }
        let k = KeyParams { start: e.start_key.clone(), derivation: e.derivation.clone(), iterations: e.iterations, salt: e.salt.clone(), key_size: e.key_size, argon: e.argon, latin1 };
        let known = || self.known.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, key)) = known().iter().find(|x| x.0 == k) {
            return Ok(key.clone());
        }
        let pw = match (&self.latin1, latin1) {
            (Some(l), true) => &l[..],
            _ => self.password.as_bytes(),
        };
        let start = start_key(e, pw)?;
        let key = if e.derivation.ends_with("argon2id") {
            // One at a time: each may take hundreds of megabytes.
            // LibreOffice derives one per file, for the whole package (a second one is allowed
            // for the Windows-1252 retry).
            let mut n = self.argon.lock().unwrap_or_else(|p| p.into_inner());
            *n += 1;
            if *n > 1 + latin1 as u32 {
                return Err(damaged("too many Argon2 keys"));
            }
            derive_key(e, &start)?
        } else {
            // PBKDF2 runs its rounds once per block of SHA-1 output (20 bytes) in the key.
            let work = e.iterations as u64 * e.key_size.div_ceil(20) as u64;
            let spent = self.iterations.fetch_add(work, std::sync::atomic::Ordering::Relaxed) + work;
            let more = work.saturating_sub(USUAL);
            let beyond = self.beyond.fetch_add(more, std::sync::atomic::Ordering::Relaxed) + more;
            if spent > MAX_TOTAL_ITERATIONS || beyond > MAX_BEYOND {
                return Err(damaged("too much key derivation work"));
            }
            derive_key(e, &start)?
        };
        known().push((k, key.clone()));
        Ok(key)
    }
}

/// Decrypts one entry: plain (inflated) bytes, or `WrongPassword`.
fn open_entry(e: &EntryCrypto, keys: &Keys, data: &[u8]) -> Result<Vec<u8>> {
    let mut last = Error::WrongPassword;
    for latin1 in [false, true] {
        if latin1 && keys.latin1.is_none() {
            break;
        }
        let key = keys.get(e, latin1)?;
        let Some(compressed) = decipher(e, &key, data)? else { continue };
        if !checksum_ok(e, &compressed)? {
            continue;
        }
        if let Some(v) = inflate(&compressed, e.size, keys)? {
            return Ok(v);
        }
        // Stored without compression (some writers do it for images); only when a checksum
        // said the password is right, as the padding alone passes by chance.
        if e.checksum.is_some() && e.size.is_none_or(|s| s == compressed.len() as u64) {
            keys.reserve(compressed.len())?;
            return Ok(compressed);
        }
        if e.checksum.is_none() {
            continue;
        }
        // Right checksum but nothing to inflate: broken, not a wrong password.
        last = damaged("entry does not inflate");
    }
    Err(last)
}

/// Runs `f` over `items` in a few threads (no more than the machine has, nor eight), in order.
fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8).min(items.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: std::sync::Mutex<Vec<Option<Result<R>>>> = std::sync::Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(item) = items.get(i) else { break };
                let r = f(item);
                let failed = r.is_err();
                results.lock().unwrap_or_else(|p| p.into_inner())[i] = Some(r);
                if failed {
                    // The rest would be wasted work.
                    next.store(items.len(), std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    let results = results.into_inner().unwrap_or_else(|p| p.into_inner());
    // An error first, if any; skipped items only happen after one.
    if let Some(e) = results.iter().find_map(|r| r.as_ref().and_then(|r| r.as_ref().err())) {
        return Err(e.clone());
    }
    results.into_iter().map(|r| r.unwrap_or_else(|| Err(damaged("not decrypted")))).collect()
}

/// The plain package of an encrypted OpenDocument file.
pub fn decrypt(b: &[u8], password: &str) -> Result<Decrypted> {
    decrypt_with(b, &Keys::new(password))
}

/// Entries that may be in the clear next to encrypted ones; anything else would be content
/// put there by someone without the password.
enum Clear {
    Keep,
    /// Not content, and not trustworthy: the preview and signatures, which LibreOffice
    /// does not write in encrypted packages.
    Drop,
    Refuse,
}
fn clear_entry(name: &str, dir: bool) -> Clear {
    if dir || name == "mimetype" || name == MANIFEST {
        Clear::Keep
    } else if thumbnail(name) || name.starts_with("META-INF/") {
        Clear::Drop
    } else {
        Clear::Refuse
    }
}

fn decrypt_with(b: &[u8], keys: &Keys) -> Result<Decrypted> {
    let mut z = archive(b)?;
    let manifest = read_entry(&mut z, MANIFEST, MAX_MANIFEST).ok_or_else(|| damaged("no manifest"))?;
    let text = String::from_utf8_lossy(&manifest).into_owned();
    let m = parse_manifest(&text)?;
    if m.entries.is_empty() {
        return Err(damaged("no encrypted entries"));
    }
    if let Some(e) = m.entries.iter().find(|e| e.path == WHOLE) {
        let data = read_entry(&mut z, WHOLE, MAX_SIZE as u64).ok_or_else(|| damaged("encrypted-package"))?;
        let inner = open_entry(e, keys, &data)?;
        // What is inside must be a package itself.
        archive(&inner)?;
        return Ok(Decrypted { bytes: inner, scheme: Scheme::WholePackage });
    }

    // Read every encrypted entry, then derive and decrypt them in a few threads: each entry
    // may have its own salt, and the key derivation is the slow part.
    let mut work = vec![];
    let mut read = 0;
    for e in &m.entries {
        if e.derivation.ends_with("argon2id") {
            // Only the whole package uses Argon2 (one key); per entry it could ask for many.
            return Err(Error::Unsupported("Argon2 per entry".into()));
        }
        let data = read_entry(&mut z, &e.path, (MAX_SIZE - read) as u64).ok_or_else(|| damaged("missing or too large entry"))?;
        read += data.len();
        work.push((e, data));
    }
    // A wrong password fails on the first (smallest) entry before trying the rest.
    work.light_sort_by_key(|w| w.1.len());
    let first = open_entry(work[0].0, keys, &work[0].1)?;
    let rest = in_parallel(&work[1..], |(e, d)| open_entry(e, keys, d))?;
    let mut plain: Vec<(String, Vec<u8>)> = vec![(work[0].0.path.clone(), first)];
    plain.extend(work[1..].iter().map(|w| w.0.path.clone()).zip(rest));

    // The manifest without its encryption-data elements.
    let mut clean = String::with_capacity(text.len());
    let mut at = 0;
    for (s, e) in &m.spans {
        clean.push_str(&text[at..*s]);
        at = *e;
    }
    clean.push_str(&text[at..]);

    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(b.len() * 2)));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).compression_level(Some(1));
    let ioerr = |_| damaged("writing the plain package");
    if let Some(mt) = read_entry(&mut z, "mimetype", 1024) {
        w.start_file("mimetype", stored).map_err(ioerr)?;
        w.write_all(&mt).map_err(|_| damaged("mimetype"))?;
    }
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|_| damaged("entry"))?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        if name == "mimetype" || name == MANIFEST {
            continue;
        }
        if let Some(p) = plain.iter_mut().find(|p| p.0 == name) {
            drop(f);
            w.start_file(name.as_str(), deflated).map_err(ioerr)?;
            w.write_all(&std::mem::take(&mut p.1)).map_err(|_| damaged("entry"))?;
            continue;
        }
        match clear_entry(&name, f.is_dir()) {
            Clear::Keep => w.raw_copy_file(f).map_err(ioerr)?,
            Clear::Drop => {}
            Clear::Refuse => return Err(damaged("an entry is not encrypted")),
        }
    }
    w.start_file(MANIFEST, deflated).map_err(ioerr)?;
    w.write_all(clean.as_bytes()).map_err(|_| damaged("manifest"))?;
    let bytes = w.finish().map_err(ioerr)?.into_inner();
    Ok(Decrypted { bytes, scheme: Scheme::PerEntry })
}

fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::with_capacity(data.len() / 2), flate2::Compression::new(6));
    e.write_all(data).map_err(|_| damaged("deflate"))?;
    e.finish().map_err(|_| damaged("deflate"))
}

fn aes_cbc_encrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    // W3C padding written as PKCS#7, which every reader accepts.
    let pad = 16 - data.len() % 16;
    let mut v = data.to_vec();
    v.resize(data.len() + pad, pad as u8);
    Aes::new(key)?.cbc_encrypt(iv, &mut v);
    Ok(v)
}

fn aes_gcm_encrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    let nonce = aes_gcm::Nonce::<aes_gcm::aead::consts::U12>::try_from(iv).map_err(|_| damaged("nonce"))?;
    let sealed = aes_gcm::Aes256Gcm::new_from_slice(key).map_err(|_| damaged("key"))?.encrypt(&nonce, data).map_err(|_| damaged("AES-GCM"))?;
    // The nonce in front, as XML Encryption 1.1 (and LibreOffice) expect.
    let mut v = iv.to_vec();
    v.extend_from_slice(&sealed);
    Ok(v)
}

/// The costly half of a password, derived once for a scheme. Files encrypted with it share its
/// salt, and each has its own initialisation vectors.
pub struct Key {
    salt: Vec<u8>,
    key: Secret,
    cost: Cost,
}

#[derive(Clone, Copy)]
enum Cost {
    /// PBKDF2 rounds, for a file encrypted entry by entry.
    Rounds(u32),
    /// Argon2id passes, KiB and lanes, for a whole package.
    Argon(u32, u32, u32),
}

impl Key {
    pub fn new(password: &str, scheme: Scheme) -> Result<Key> {
        Key::with_cost(password, match scheme {
            Scheme::PerEntry => Cost::Rounds(PBKDF2_ITERATIONS),
            Scheme::WholePackage => Cost::Argon(ARGON.0, ARGON.1, ARGON.2),
        })
    }
    fn with_cost(password: &str, cost: Cost) -> Result<Key> {
        let salt = random(16)?;
        let key = match cost {
            Cost::Rounds(n) => {
                let mut key = Zeroizing::new(vec![0u8; 32]);
                pbkdf2::pbkdf2_hmac::<sha1::Sha1>(&Hash::Sha256.digest(&[password.as_bytes()]), &salt, n, &mut key);
                key
            }
            Cost::Argon(t, m, p) => {
                let e = EntryCrypto { start_key: Some(SHA256.into()), derivation: ARGON2ID.into(), salt: salt.clone(), key_size: 32, argon: (t, m, p), ..Default::default() };
                derive_key(&e, &start_key(&e, password.as_bytes())?)?
            }
        };
        Ok(Key { salt, key, cost })
    }
}

/// Encrypts a plain OpenDocument package with `password`.
pub fn encrypt(plain: &[u8], password: &str, scheme: Scheme) -> Result<Vec<u8>> {
    encrypt_with_key(plain, &Key::new(password, scheme)?)
}

/// Like `encrypt`, with a key already derived. The result is decrypted again with it: a
/// package that would not open is never returned.
pub fn encrypt_with_key(plain: &[u8], key: &Key) -> Result<Vec<u8>> {
    let out = match key.cost {
        Cost::Rounds(n) => encrypt_per_entry(plain, key, n)?,
        Cost::Argon(t, m, p) => encrypt_whole(plain, key, (t, m, p))?,
    };
    verify(&out, key)?;
    Ok(out)
}

/// Like `encrypt`, with `iterations` PBKDF2 rounds (per entry) or Argon2id `(passes, KiB,
/// lanes)` (whole package) instead of LibreOffice's: cheap files for the fuzzer and the tests.
/// Never for files a user keeps.
#[doc(hidden)]
pub fn encrypt_with_cost(plain: &[u8], password: &str, scheme: Scheme, iterations: u32, argon: (u32, u32, u32)) -> Result<Vec<u8>> {
    let cost = match scheme {
        Scheme::PerEntry => Cost::Rounds(iterations),
        Scheme::WholePackage => Cost::Argon(argon.0, argon.1, argon.2),
    };
    encrypt_with_key(plain, &Key::with_cost(password, cost)?)
}

fn verify(out: &[u8], key: &Key) -> Result<()> {
    let keys = Keys { fixed: Some(key.key.clone()), ..Keys::new("") };
    decrypt_with(out, &keys).map(|_| ()).map_err(|_| damaged("the encrypted package does not open"))
}

fn mimetype_of(z: &mut ooxml::Archive) -> Result<String> {
    let m = read_entry(z, "mimetype", 1024).ok_or_else(|| damaged("no mimetype"))?;
    String::from_utf8(m).map(|s| s.trim().to_string()).map_err(|_| damaged("mimetype"))
}

fn encrypt_whole(plain: &[u8], Key { salt, key, .. }: &Key, (t, m, p): (u32, u32, u32)) -> Result<Vec<u8>> {
    let mut z = archive(plain)?;
    let mime = mimetype_of(&mut z)?;
    let iv = random(12)?;
    let data = aes_gcm_encrypt(key, &iv, &deflate(plain)?)?;
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.4" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0">
 <manifest:file-entry manifest:full-path="{WHOLE}" manifest:media-type="{}" manifest:size="{}">
  <manifest:encryption-data>
   <manifest:algorithm manifest:algorithm-name="{AES256_GCM}" manifest:initialisation-vector="{}"/>
   <manifest:start-key-generation manifest:start-key-generation-name="http://www.w3.org/2001/04/xmlenc#sha256" manifest:key-size="32"/>
   <manifest:key-derivation manifest:key-derivation-name="{ARGON2ID}" loext:argon2-iterations="{t}" loext:argon2-memory="{m}" loext:argon2-lanes="{p}" manifest:salt="{}" manifest:key-size="32"/>
  </manifest:encryption-data>
 </manifest:file-entry>
</manifest:manifest>
"#,
        xml::escape(&mime),
        plain.len(),
        base64_encode(&iv),
        base64_encode(salt)
    );
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(data.len() + 4096)));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let ioerr = |_| damaged("writing the package");
    w.start_file("mimetype", stored).map_err(ioerr)?;
    w.write_all(mime.as_bytes()).map_err(|_| damaged("write"))?;
    w.start_file(WHOLE, stored).map_err(ioerr)?;
    w.write_all(&data).map_err(|_| damaged("write"))?;
    w.start_file(MANIFEST, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).map_err(ioerr)?;
    w.write_all(manifest.as_bytes()).map_err(|_| damaged("write"))?;
    Ok(w.finish().map_err(ioerr)?.into_inner())
}

/// A start tag without one attribute (by local name), to write it again with a new value.
fn without_attr(tag: &str, name: &str) -> String {
    let mut out = tag.to_string();
    for q in ['"', '\''] {
        for prefix in [format!(":{name}={q}"), format!(" {name}={q}")] {
            if let Some(i) = out.find(&prefix) {
                let start = out[..i + 1].rfind(char::is_whitespace).unwrap_or(i);
                let value = i + prefix.len();
                if let Some(end) = out[value..].find(q) {
                    out.replace_range(start..value + end + 1, "");
                }
            }
        }
    }
    out
}

/// The preview image would show the first page in clear: LibreOffice leaves it out of
/// encrypted files, and so does this.
fn thumbnail(name: &str) -> bool {
    name.starts_with("Thumbnails/")
}

fn encrypt_per_entry(plain: &[u8], Key { salt, key, .. }: &Key, iterations: u32) -> Result<Vec<u8>> {
    let mut z = archive(plain)?;
    let mime = mimetype_of(&mut z)?;
    let manifest = read_entry(&mut z, MANIFEST, MAX_MANIFEST).ok_or_else(|| damaged("no manifest"))?;
    let manifest = String::from_utf8_lossy(&manifest).into_owned();
    if has_encryption_data(manifest.as_bytes()) {
        return Err(damaged("already encrypted"));
    }
    // Entries to encrypt: every file but the two that must stay readable.
    let mut entries: Vec<(String, Vec<u8>)> = vec![];
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|_| damaged("entry"))?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        if f.is_dir() || name == "mimetype" || name == MANIFEST || thumbnail(&name) {
            continue;
        }
        let mut v = Vec::with_capacity(f.size().min(INITIAL) as usize);
        (&mut f).take(MAX_SIZE as u64).read_to_end(&mut v).map_err(|_| damaged("entry"))?;
        entries.push((name, v));
    }
    // One salt and key for the file, a fresh IV per entry.
    struct Sealed {
        name: String,
        size: usize,
        data: Vec<u8>,
        checksum: Vec<u8>,
        iv: Vec<u8>,
        salt: Vec<u8>,
    }
    let sealed = in_parallel(&entries, |(name, data)| {
        let compressed = deflate(data)?;
        let checksum = Hash::Sha256.digest(&[&compressed[..compressed.len().min(1024)]]).to_vec();
        let iv = random(16)?;
        let sealed = aes_cbc_encrypt(key, &iv, &compressed)?;
        Ok(Sealed { name: name.clone(), size: data.len(), data: sealed, checksum, iv, salt: salt.clone() })
    })?;

    // The manifest: each encrypted entry gets its size and its encryption-data.
    let encryption_data = |s: &Sealed| {
        format!(
            "\n  <manifest:encryption-data manifest:checksum-type=\"{SHA256_1K}\" manifest:checksum=\"{}\">\n   <manifest:algorithm manifest:algorithm-name=\"{AES256_CBC}\" manifest:initialisation-vector=\"{}\"/>\n   <manifest:start-key-generation manifest:start-key-generation-name=\"{SHA256}\" manifest:key-size=\"32\"/>\n   <manifest:key-derivation manifest:key-derivation-name=\"PBKDF2\" manifest:key-size=\"32\" manifest:iteration-count=\"{iterations}\" manifest:salt=\"{}\"/>\n  </manifest:encryption-data>\n ",
            base64_encode(&s.checksum),
            base64_encode(&s.iv),
            base64_encode(&s.salt)
        )
    };
    let mut out_manifest = String::with_capacity(manifest.len() + sealed.len() * 700);
    let mut at = 0;
    let mut listed = vec![false; sealed.len()];
    let mut root_end = None;
    for t in xml::tags(&manifest) {
        if t.name == "manifest" && t.closing {
            root_end = Some(t.span.0);
        }
        if t.name != "file-entry" || t.closing {
            continue;
        }
        if t.empty && t.get("full-path").is_some_and(thumbnail) {
            out_manifest.push_str(&manifest[at..t.span.0]);
            at = t.span.1;
            continue;
        }
        let Some(k) = sealed.iter().position(|s| Some(s.name.as_str()) == t.get("full-path")) else { continue };
        listed[k] = true;
        let tag = &manifest[t.span.0..t.span.1];
        let open = without_attr(tag.trim_end_matches('>').trim_end_matches('/').trim_end(), "size");
        out_manifest.push_str(&manifest[at..t.span.0]);
        out_manifest.push_str(&format!("{open} manifest:size=\"{}\">{}", sealed[k].size, encryption_data(&sealed[k])));
        // An entry written as a start tag keeps its own end tag; an empty one gets one here.
        if t.empty {
            out_manifest.push_str("</manifest:file-entry>");
        }
        at = t.span.1;
    }
    let tail_start = root_end.filter(|r| *r >= at).unwrap_or(manifest.len());
    out_manifest.push_str(&manifest[at..tail_start]);
    // Entries the manifest did not list: LibreOffice wants every encrypted file described.
    for (_, s) in sealed.iter().enumerate().filter(|(k, _)| !listed[*k]) {
        out_manifest.push_str(&format!(" <manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"\" manifest:size=\"{}\">{}</manifest:file-entry>\n", xml::escape(&s.name), s.size, encryption_data(s)));
    }
    out_manifest.push_str(&manifest[tail_start..]);

    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(plain.len() + 8192)));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let ioerr = |_| damaged("writing the package");
    w.start_file("mimetype", stored).map_err(ioerr)?;
    w.write_all(mime.as_bytes()).map_err(|_| damaged("write"))?;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|_| damaged("entry"))?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        if name == "mimetype" || name == MANIFEST || thumbnail(&name) {
            continue;
        }
        match sealed.iter().find(|s| s.name == name) {
            Some(s) => {
                drop(f);
                w.start_file(name.as_str(), stored).map_err(ioerr)?;
                w.write_all(&s.data).map_err(|_| damaged("write"))?;
            }
            None => w.raw_copy_file(f).map_err(ioerr)?,
        }
    }
    w.start_file(MANIFEST, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).map_err(ioerr)?;
    w.write_all(out_manifest.as_bytes()).map_err(|_| damaged("write"))?;
    Ok(w.finish().map_err(ioerr)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain_package() -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        let st = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let de = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        w.start_file("mimetype", st).unwrap();
        w.write_all(b"application/vnd.oasis.opendocument.text").unwrap();
        let content = format!("<office:document-content>{}</office:document-content>", "Hello secret world. ".repeat(200));
        for (n, d) in [("content.xml", content.as_bytes()), ("styles.xml", b"<office:document-styles/>"), ("Thumbnails/thumbnail.png", b"\x89PNG fake"), ("Pictures/a.png", &[0u8; 3000][..])] {
            w.start_file(n, de).unwrap();
            w.write_all(d).unwrap();
        }
        w.add_directory("Configurations2/", de).unwrap();
        w.start_file(MANIFEST, de).unwrap();
        w.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">
 <manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="application/vnd.oasis.opendocument.text"/>
 <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
 <manifest:file-entry manifest:full-path="Thumbnails/thumbnail.png" manifest:media-type="image/png"/>
 <manifest:file-entry manifest:full-path="Pictures/a.png" manifest:media-type="image/png" manifest:size="1"></manifest:file-entry>
</manifest:manifest>"#,
        )
        .unwrap();
        w.finish().unwrap().into_inner()
    }

    fn entry(b: &[u8], name: &str) -> Option<Vec<u8>> {
        read_entry(&mut archive(b).unwrap(), name, 1 << 30)
    }

    #[test]
    fn per_entry_round_trip() {
        let plain = plain_package();
        assert!(!is_encrypted(&plain));
        let enc = encrypt_with_cost(&plain, "pässwörd", Scheme::PerEntry, 1000, ARGON).unwrap();
        assert!(is_encrypted(&enc));
        // Readable from outside: the type, and nothing of the content.
        assert_eq!(entry(&enc, "mimetype").unwrap(), b"application/vnd.oasis.opendocument.text");
        assert!(!enc.windows(12).any(|w| w == b"Hello secret"));
        assert!(entry(&enc, "Thumbnails/thumbnail.png").is_none());
        let m = String::from_utf8(entry(&enc, MANIFEST).unwrap()).unwrap();
        assert!(!m.contains("Thumbnails"), "{m}");
        // Every file described once, including the one the manifest forgot (styles.xml).
        assert_eq!(m.matches("<manifest:encryption-data").count(), 3, "{m}");
        assert_eq!(m.matches("manifest:size=").count(), 3, "{m}");
        // One key per file (as LibreOffice writes), each entry with its own IV.
        let salts: std::collections::HashSet<_> = m.split("manifest:salt=\"").skip(1).map(|x| x.split('"').next()).collect();
        let ivs: std::collections::HashSet<_> = m.split("manifest:initialisation-vector=\"").skip(1).map(|x| x.split('"').next()).collect();
        assert_eq!((salts.len(), ivs.len()), (1, 3), "{m}");
        let d = decrypt(&enc, "pässwörd").unwrap();
        assert_eq!(d.scheme, Scheme::PerEntry);
        for n in ["content.xml", "styles.xml", "Pictures/a.png"] {
            assert_eq!(entry(&d.bytes, n), entry(&plain, n), "{n}");
        }
        assert!(!is_encrypted(&d.bytes));
        assert_eq!(decrypt(&enc, "passwörd").err(), Some(Error::WrongPassword));
    }

    #[test]
    fn key_derivation_work_is_bounded() {
        // A file whose keys add up to more rounds than allowed stops with "damaged", not a hang.
        let enc = encrypt_with_cost(&plain_package(), "x", Scheme::PerEntry, 1, ARGON).unwrap();
        let m = String::from_utf8(entry(&enc, MANIFEST).unwrap()).unwrap();
        let m = m.replace("iteration-count=\"1\"", &format!("iteration-count=\"{MAX_ITERATIONS}\""));
        let parsed = parse_manifest(&m).unwrap();
        let keys = Keys::new("x");
        keys.iterations.store(MAX_TOTAL_ITERATIONS - 1, std::sync::atomic::Ordering::Relaxed);
        assert!(matches!(keys.get(&parsed.entries[0], false), Err(Error::Damaged(_))));
        // What LibreOffice writes is only in the first count, and the rest has one of its own.
        let e = |n: u32, salt: u8| EntryCrypto { iterations: n, salt: vec![salt; 16], ..parsed.entries[0].clone() };
        let keys = Keys::new("x");
        keys.beyond.store(MAX_BEYOND, std::sync::atomic::Ordering::Relaxed);
        assert!(keys.get(&e(PBKDF2_ITERATIONS, 1), false).is_ok());
        assert!(matches!(keys.get(&e(PBKDF2_ITERATIONS + 1, 2), false), Err(Error::Damaged(_))));
        assert!(matches!(Keys::new("x").get(&e(MAX_ITERATIONS + 1, 3), false), Err(Error::Damaged(_))));
    }

    /// `b` again, with another manifest and extra entries in the clear.
    fn rezip(b: &[u8], manifest: Option<&str>, extra: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = archive(b).unwrap();
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        for i in 0..z.len() {
            let f = z.by_index(i).unwrap();
            if manifest.is_some() && f.name().unwrap() == MANIFEST {
                continue;
            }
            w.raw_copy_file(f).unwrap();
        }
        let de = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (n, d) in extra.iter().copied().chain(manifest.map(|m| (MANIFEST, m.as_bytes()))) {
            w.start_file(n, de).unwrap();
            w.write_all(d).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn plain_entries_next_to_encrypted_ones() {
        let enc = encrypt_with_cost(&plain_package(), "x", Scheme::PerEntry, 1, ARGON).unwrap();
        // Content slipped in by someone without the password: refused.
        let evil = rezip(&enc, None, &[("evil.xml", b"<x/>")]);
        assert!(matches!(decrypt(&evil, "x"), Err(Error::Damaged(_))));
        // A preview or a signature in the clear: dropped.
        let extra = rezip(&enc, None, &[("Thumbnails/thumbnail.png", b"png"), ("META-INF/documentsignatures.xml", b"<s/>")]);
        let d = decrypt(&extra, "x").unwrap();
        assert!(entry(&d.bytes, "Thumbnails/thumbnail.png").is_none() && entry(&d.bytes, "META-INF/documentsignatures.xml").is_none());
        assert!(entry(&d.bytes, "content.xml").is_some());
    }

    #[test]
    fn detection_looks_for_the_element() {
        let plain = plain_package();
        let m = String::from_utf8(entry(&plain, MANIFEST).unwrap()).unwrap();
        let named = rezip(&plain, Some(&m.replace("Pictures/a.png", "Pictures/encryption-data.png")), &[]);
        assert!(!is_encrypted(&named));
        assert!(is_encrypted(&encrypt_with_cost(&plain, "x", Scheme::PerEntry, 1, ARGON).unwrap()));
    }

    #[test]
    fn argon2_per_entry_is_refused() {
        let enc = encrypt_with_cost(&plain_package(), "x", Scheme::PerEntry, 1, ARGON).unwrap();
        let m = String::from_utf8(entry(&enc, MANIFEST).unwrap()).unwrap();
        let argon = rezip(&enc, Some(&m.replace("key-derivation-name=\"PBKDF2\"", &format!("key-derivation-name=\"{ARGON2ID}\" loext:argon2-iterations=\"1\" loext:argon2-memory=\"64\" loext:argon2-lanes=\"1\""))), &[]);
        assert!(matches!(decrypt(&argon, "x"), Err(Error::Unsupported(_))));
    }

    #[test]
    fn without_checksum_a_wrong_password_never_opens() {
        let enc = encrypt_with_cost(&plain_package(), "right", Scheme::PerEntry, 1, ARGON).unwrap();
        let m = String::from_utf8(entry(&enc, MANIFEST).unwrap()).unwrap();
        let mut bare = String::new();
        for (i, part) in m.split(" manifest:checksum-type=").enumerate() {
            // Each piece after the first starts with the two checksum attributes.
            bare.push_str(if i == 0 { part } else { &part[part.find('>').unwrap()..] });
        }
        assert!(!bare.contains("checksum"));
        let f = rezip(&enc, Some(&bare), &[]);
        assert!(decrypt(&f, "right").is_ok());
        for k in 0..64 {
            assert_eq!(decrypt(&f, &format!("wrong{k}")).err(), Some(Error::WrongPassword), "{k}");
        }
    }

    #[test]
    fn undeclared_sizes_are_charged_as_they_come() {
        let enc = encrypt_with_cost(&plain_package(), "x", Scheme::PerEntry, 1, ARGON).unwrap();
        let m = String::from_utf8(entry(&enc, MANIFEST).unwrap()).unwrap();
        let mut bare = String::new();
        for (i, part) in m.split(" manifest:size=\"").enumerate() {
            bare.push_str(if i == 0 { part } else { &part[part.find('"').unwrap() + 1..] });
        }
        assert!(!bare.contains("manifest:size"));
        let f = rezip(&enc, Some(&bare), &[]);
        let total: usize = ["content.xml", "styles.xml", "Pictures/a.png"].iter().map(|n| entry(&plain_package(), n).unwrap().len()).sum();
        // The same answer every time, whatever order the threads take: exactly enough room
        // is enough, one byte less is not.
        for _ in 0..20 {
            let keys = Keys::new("x");
            keys.room.store(total, std::sync::atomic::Ordering::Relaxed);
            assert!(decrypt_with(&f, &keys).is_ok());
            let keys = Keys::new("x");
            keys.room.store(total - 1, std::sync::atomic::Ordering::Relaxed);
            assert!(matches!(decrypt_with(&f, &keys), Err(Error::Damaged(_))));
        }
    }

    #[test]
    fn declared_sizes_are_charged_before_inflating() {
        let enc = encrypt_with_cost(&plain_package(), "x", Scheme::PerEntry, 1, ARGON).unwrap();
        let keys = Keys::new("x");
        keys.room.store(100, std::sync::atomic::Ordering::Relaxed);
        assert!(matches!(decrypt_with(&enc, &keys), Err(Error::Damaged(_))));
        assert!(decrypt(&enc, "x").is_ok());
    }

    #[test]
    fn whole_package_round_trip() {
        let plain = plain_package();
        let enc = encrypt_with_cost(&plain, "secret", Scheme::WholePackage, 1, (1, 64, 1)).unwrap();
        assert!(is_encrypted(&enc));
        let d = decrypt(&enc, "secret").unwrap();
        assert_eq!(d.scheme, Scheme::WholePackage);
        assert_eq!(d.bytes, plain);
        assert_eq!(decrypt(&enc, "Secret").err(), Some(Error::WrongPassword));
    }

    #[test]
    fn blowfish_cfb_matches_openssl() {
        // openssl enc -bf-cfb -K 000102030405060708090a0b0c0d0e0f -iv 0707070707070707
        use blowfish::cipher::KeyInit;
        let key: Vec<u8> = (0..16).collect();
        let c = <blowfish::Blowfish>::new_from_slice(&key).unwrap();
        let p = b"OpenOffice Blowfish CFB8 check 123";
        let ct = blowfish_cfb(&c, &[7; 8], p, true);
        assert_eq!(base64_encode(&ct[..6]), base64_encode(&[0xdf, 0x1a, 0xdc, 0x79, 0xff, 0xf9]));
        assert_eq!(ct[ct.len() - 2..], [0x0b, 0x9d]);
        assert_eq!(blowfish_cfb(&c, &[7; 8], &ct, false), p);
    }

    #[test]
    fn old_openoffice_blowfish_entry() {
        // What OpenOffice 1 and 2 wrote: SHA-1 start key, PBKDF2 with 1024 rounds, a 16-byte
        // key, Blowfish CFB and a SHA-1 checksum of the first kilobyte.
        use blowfish::cipher::KeyInit;
        let content = "<office:document-content>Viejo</office:document-content>".repeat(50);
        let compressed = deflate(content.as_bytes()).unwrap();
        let (salt, iv) = ([1u8; 16], [2u8; 8]);
        let mut key = [0u8; 16];
        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(&Hash::Sha1.digest(&[b"old"]), &salt, 1024, &mut key);
        let data = blowfish_cfb(&<blowfish::Blowfish>::new_from_slice(&key).unwrap(), &iv, &compressed, true);
        let checksum = Hash::Sha1.digest(&[&compressed[..compressed.len().min(1024)]]);
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        let st = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        w.start_file("mimetype", st).unwrap();
        w.write_all(b"application/vnd.sun.xml.writer").unwrap();
        w.start_file("content.xml", st).unwrap();
        w.write_all(&data).unwrap();
        w.start_file(MANIFEST, st).unwrap();
        w.write_all(format!(r#"<manifest:manifest xmlns:manifest="http://openoffice.org/2001/manifest"><manifest:file-entry manifest:media-type="text/xml" manifest:full-path="content.xml" manifest:size="{}"><manifest:encryption-data manifest:checksum-type="SHA1/1K" manifest:checksum="{}"><manifest:algorithm manifest:algorithm-name="Blowfish CFB" manifest:initialisation-vector="{}"/><manifest:key-derivation manifest:key-derivation-name="PBKDF2" manifest:iteration-count="1024" manifest:salt="{}"/></manifest:encryption-data></manifest:file-entry></manifest:manifest>"#,
            content.len(), base64_encode(&checksum), base64_encode(&iv), base64_encode(&salt)).as_bytes()).unwrap();
        let f = w.finish().unwrap().into_inner();
        assert!(is_encrypted(&f));
        let d = decrypt(&f, "old").unwrap();
        assert_eq!(entry(&d.bytes, "content.xml").unwrap(), content.as_bytes());
        assert_eq!(decrypt(&f, "new").err(), Some(Error::WrongPassword));
    }

    #[test]
    fn broken_packages_do_not_panic() {
        let enc = encrypt_with_cost(&plain_package(), "x", Scheme::PerEntry, 10, ARGON).unwrap();
        let mut seed = 99u32;
        for _ in 0..300 {
            let mut g = enc.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let i = seed as usize % g.len();
                g[i] ^= (seed >> 16) as u8 | 1;
            }
            let _ = is_encrypted(&g);
            let _ = decrypt(&g, "x");
        }
        // A manifest asking for absurd work is refused before doing it.
        let m = String::from_utf8(entry(&enc, MANIFEST).unwrap()).unwrap();
        let e = parse_manifest(&m.replace("iteration-count=\"10\"", "iteration-count=\"4000000000\"")).unwrap();
        assert!(matches!(derive_key(&e.entries[0], b"k"), Err(Error::Damaged(_))));
        let mut a = e.entries[0].clone();
        a.derivation = ARGON2ID.into();
        a.argon = (3, u32::MAX, 4);
        assert!(matches!(derive_key(&a, b"k"), Err(Error::Damaged(_))));
    }
}

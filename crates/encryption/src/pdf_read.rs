//! Reading encrypted PDF files: the standard security handler (ISO 32000-2, 7.6.4) from
//! revision 2 to 6. RC4 with 40 to 128-bit keys, AES-128 (crypt filters `AESV2`) and AES-256
//! (`AESV3`, revisions 5 and 6). The user password, or the owner's, gives back the file key;
//! strings and streams are then decrypted object by object.
use crate::pdf::{hash, prepare};
use crate::primitives::{md5, Aes, Hash, Rc4, Secret};
use crate::{Error, Result};
use zeroize::Zeroizing;

/// The 32 bytes a short password is padded with (Algorithm 2, step a).
const PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

/// How the strings or the streams of a file are encrypted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Not encrypted (`/Identity`).
    None,
    Rc4,
    Aes128,
    Aes256,
}

/// What the `/Encrypt` dictionary and the first `/ID` string say.
#[derive(Clone, Debug)]
pub struct Handler {
    pub v: i64,
    pub r: i64,
    /// Key length in bytes (5 to 16 for RC4 and AES-128, 32 for AES-256).
    pub length: usize,
    pub o: Vec<u8>,
    pub u: Vec<u8>,
    pub oe: Vec<u8>,
    pub ue: Vec<u8>,
    pub p: i32,
    pub encrypt_metadata: bool,
    pub strings: Method,
    pub streams: Method,
    pub id: Vec<u8>,
}

/// The file key, found with a password.
pub struct Decryptor {
    key: Secret,
    strings: Method,
    streams: Method,
    /// The password was the owner's.
    pub owner: bool,
}

impl std::fmt::Debug for Decryptor {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Decryptor({:?}, {:?})", self.strings, self.streams)
    }
}

/// Characters of PDFDocEncoding that differ from Latin-1: those of 0x18 to 0x1F and of 0x80
/// to 0xA0 (ISO 32000-2, annex D.2).
const PDF_DOC: [(u8, char); 48] = [
    (0x18, '\u{02D8}'), (0x19, '\u{02C7}'), (0x1A, '\u{02C6}'), (0x1B, '\u{02D9}'), (0x1C, '\u{02DD}'), (0x1D, '\u{02DB}'), (0x1E, '\u{02DA}'), (0x1F, '\u{02DC}'),
    (0x80, '\u{2022}'), (0x81, '\u{2020}'), (0x82, '\u{2021}'), (0x83, '\u{2026}'), (0x84, '\u{2014}'), (0x85, '\u{2013}'), (0x86, '\u{0192}'), (0x87, '\u{2044}'),
    (0x88, '\u{2039}'), (0x89, '\u{203A}'), (0x8A, '\u{2212}'), (0x8B, '\u{2030}'), (0x8C, '\u{201E}'), (0x8D, '\u{201C}'), (0x8E, '\u{201D}'), (0x8F, '\u{2018}'),
    (0x90, '\u{2019}'), (0x91, '\u{201A}'), (0x92, '\u{2122}'), (0x93, '\u{FB01}'), (0x94, '\u{FB02}'), (0x95, '\u{0141}'), (0x96, '\u{0152}'), (0x97, '\u{0160}'),
    (0x98, '\u{0178}'), (0x99, '\u{017D}'), (0x9A, '\u{0131}'), (0x9B, '\u{0142}'), (0x9C, '\u{0153}'), (0x9D, '\u{0161}'), (0x9E, '\u{017E}'), (0xA0, '\u{20AC}'),
    // Latin-1 characters that PDFDocEncoding does not have at their own place.
    (0, '\u{18}'), (0, '\u{19}'), (0, '\u{1A}'), (0, '\u{1B}'), (0, '\u{1C}'), (0, '\u{1D}'), (0, '\u{1E}'), (0, '\u{1F}'),
];

/// A password as revisions 2 to 4 take it: in PDFDocEncoding. `None` if it has a character
/// that encoding cannot write (no other password can then be the same).
fn pdf_doc(p: &str) -> Option<Secret> {
    let mut v = Zeroizing::new(Vec::with_capacity(32));
    for c in p.chars().take(32) {
        let b = match PDF_DOC.iter().find(|x| x.1 == c) {
            Some(&(0, _)) => return None,
            Some(&(b, _)) => b,
            None if (c as u32) < 0x80 || (0xA1..0x100).contains(&(c as u32)) => c as u8,
            None => return None,
        };
        v.push(b);
    }
    Some(v)
}

fn padded(p: &[u8]) -> [u8; 32] {
    let mut o = PADDING;
    let n = p.len().min(32);
    o[..n].copy_from_slice(&p[..n]);
    o[n..].copy_from_slice(&PADDING[..32 - n]);
    o
}

impl Handler {
    fn n(&self) -> usize {
        if self.r == 2 { 5 } else { self.length.clamp(5, 16) }
    }
    /// Algorithm 2: the file key a user password would give.
    fn key_r4(&self, password: &[u8]) -> Secret {
        let p = self.p.to_le_bytes();
        let no_metadata = [0xFFu8; 4];
        let mut parts: Vec<&[u8]> = vec![];
        let pad = padded(password);
        parts.push(&pad);
        parts.push(&self.o[..self.o.len().min(32)]);
        parts.push(&p);
        parts.push(&self.id);
        if self.r >= 4 && !self.encrypt_metadata {
            parts.push(&no_metadata);
        }
        let mut k = md5(&parts);
        let n = self.n();
        if self.r >= 3 {
            for _ in 0..50 {
                k = md5(&[&k[..n]]);
            }
        }
        k.truncate(n);
        k
    }
    /// Algorithms 4 and 5: the `/U` entry for a key.
    fn u_r4(&self, key: &[u8]) -> Vec<u8> {
        if self.r == 2 {
            let mut v = PADDING.to_vec();
            Rc4::new(key).apply(&mut v);
            return v;
        }
        let mut v = md5(&[&PADDING, &self.id]).to_vec();
        for i in 0..20u8 {
            let k: Vec<u8> = key.iter().map(|b| b ^ i).collect();
            Rc4::new(&k).apply(&mut v);
        }
        v
    }
    fn user_r4(&self, password: &[u8]) -> Option<Secret> {
        let k = self.key_r4(password);
        let u = self.u_r4(&k);
        let n = if self.r == 2 { 32 } else { 16 };
        (self.u.len() >= n && u[..n] == self.u[..n]).then_some(k)
    }
    /// Algorithm 7: the owner password decrypts `/O` into the user password.
    fn owner_r4(&self, password: &[u8]) -> Option<Secret> {
        let mut k = md5(&[&padded(password)]);
        let n = self.n();
        if self.r >= 3 {
            for _ in 0..50 {
                k = md5(&[&k[..n]]);
            }
        }
        let k = &k[..n];
        let mut user = Zeroizing::new(self.o.get(..32)?.to_vec());
        if self.r == 2 {
            Rc4::new(k).apply(&mut user);
        } else {
            for i in (0..20u8).rev() {
                let x: Vec<u8> = k.iter().map(|b| b ^ i).collect();
                Rc4::new(&x).apply(&mut user);
            }
        }
        self.user_r4(&user)
    }
    /// Revisions 5 and 6: the hash of a password (revision 5 is a single SHA-256).
    fn hash6(&self, password: &[u8], salt: &[u8], user: &[u8]) -> Result<Secret> {
        if self.r == 5 {
            let mut k = Hash::Sha256.digest(&[password, salt, user]);
            k.truncate(32);
            return Ok(k);
        }
        hash(password, salt, user)
    }
    fn unwrap6(&self, password: &[u8], owner: bool) -> Result<Option<Secret>> {
        let (v, wrapped, user) = if owner { (&self.o, &self.oe, self.u.get(..48)) } else { (&self.u, &self.ue, Some(&[][..])) };
        let (Some(user), true, true) = (user, v.len() >= 48, wrapped.len() >= 32) else { return Err(Error::Damaged("PDF password entries".into())) };
        if self.hash6(password, &v[32..40], user)?[..] != v[..32] {
            return Ok(None);
        }
        let mut k = Zeroizing::new(wrapped[..32].to_vec());
        Aes::new(&self.hash6(password, &v[40..48], user)?)?.cbc_decrypt(&[0; 16], &mut k);
        Ok(Some(k))
    }
}

impl Decryptor {
    /// The file key from `password` (user or owner); an empty one is tried by whoever reads.
    pub fn open(h: &Handler, password: &str) -> Result<Decryptor> {
        if !(2..=6).contains(&h.r) {
            return Err(Error::Unsupported(format!("PDF security handler revision {}", h.r)));
        }
        let found = if h.r >= 5 {
            // A password that cannot be prepared cannot be the right one.
            let Ok(p) = prepare(password) else { return Err(Error::WrongPassword) };
            match h.unwrap6(&p, true)? {
                Some(k) => Some((k, true)),
                None => h.unwrap6(&p, false)?.map(|k| (k, false)),
            }
        } else {
            let Some(p) = pdf_doc(password) else { return Err(Error::WrongPassword) };
            h.user_r4(&p).map(|k| (k, false)).or_else(|| h.owner_r4(&p).map(|k| (k, true)))
        };
        let (key, owner) = found.ok_or(Error::WrongPassword)?;
        Ok(Decryptor { key, strings: h.strings, streams: h.streams, owner })
    }
    /// Algorithm 1: the key of one object.
    fn object_key(&self, num: u32, generation: u16, aes: bool) -> Secret {
        let n = num.to_le_bytes();
        let g = generation.to_le_bytes();
        let salt: &[u8] = if aes { b"sAlT" } else { b"" };
        let mut k = md5(&[&self.key, &n[..3], &g, salt]);
        k.truncate((self.key.len() + 5).min(16));
        k
    }
    /// A string (`string`) or the data of a stream of object `num`, decrypted. Broken AES
    /// data gives what could be decrypted, never an error.
    pub fn decrypt(&self, num: u32, generation: u16, data: &[u8], string: bool) -> Vec<u8> {
        let m = if string { self.strings } else { self.streams };
        match m {
            Method::None => data.to_vec(),
            Method::Rc4 => {
                let mut v = data.to_vec();
                Rc4::new(&self.object_key(num, generation, false)).apply(&mut v);
                v
            }
            Method::Aes128 | Method::Aes256 => {
                let key = if m == Method::Aes256 { self.key.clone() } else { self.object_key(num, generation, true) };
                aes_cbc(&key, data)
            }
        }
    }
    /// Whether streams are encrypted at all (with `/Identity` they are not).
    pub fn streams(&self) -> Method {
        self.streams
    }
}

/// AES-CBC with the vector in the first 16 bytes and PKCS#5 padding, which is removed if valid.
fn aes_cbc(key: &[u8], data: &[u8]) -> Vec<u8> {
    let Ok(a) = Aes::new(key) else { return vec![] };
    if data.len() < 16 {
        return vec![];
    }
    let mut v = data[16..data.len() - (data.len() - 16) % 16].to_vec();
    a.cbc_decrypt(&data[..16], &mut v);
    if let Some(&pad) = v.last() {
        let pad = pad as usize;
        if (1..=16).contains(&pad) && pad <= v.len() && v[v.len() - pad..].iter().all(|b| *b as usize == pad) {
            v.truncate(v.len() - pad);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{Keys, Permissions};
    use crate::Password;

    #[test]
    fn passwords_in_pdf_doc_encoding() {
        assert_eq!(pdf_doc("a€ñ").as_deref().map(|v| v.as_slice()), Some(&[b'a', 0xA0, 0xF1][..]));
        assert_eq!(pdf_doc("“x”").as_deref().map(|v| v.as_slice()), Some(&[0x8D, b'x', 0x8E][..]));
        // What the encoding cannot write is no other password, such as `a?`.
        assert!(pdf_doc("a\u{4E2D}").is_none() && pdf_doc("\u{80}").is_none());
    }

    /// Algorithm 3: `/O` for revisions 2 to 4.
    fn owner_entry(h: &Handler, owner: &[u8], user: &[u8]) -> Vec<u8> {
        let mut k = md5(&[&padded(owner)]);
        let n = h.n();
        if h.r >= 3 {
            for _ in 0..50 {
                k = md5(&[&k[..n]]);
            }
        }
        let mut v = padded(user).to_vec();
        if h.r == 2 {
            Rc4::new(&k[..n]).apply(&mut v);
        } else {
            for i in 0..20u8 {
                let x: Vec<u8> = k[..n].iter().map(|b| b ^ i).collect();
                Rc4::new(&x).apply(&mut v);
            }
        }
        v
    }
    fn handler(r: i64, length: usize, m: Method) -> Handler {
        let mut h = Handler { v: if r >= 4 { 4 } else { r - 1 }, r, length, o: vec![], u: vec![], oe: vec![], ue: vec![], p: -3904, encrypt_metadata: true, strings: m, streams: m, id: b"0123456789abcdef".to_vec() };
        h.o = owner_entry(&h, b"jefe", b"clave");
        let k = h.key_r4(b"clave");
        let mut u = h.u_r4(&k);
        u.resize(32, 0);
        h.u = u;
        h
    }

    #[test]
    fn rc4_and_aes128_with_both_passwords() {
        for (r, len, m) in [(2, 5, Method::Rc4), (3, 16, Method::Rc4), (3, 7, Method::Rc4), (4, 16, Method::Aes128)] {
            let h = handler(r, len, m);
            let user = Decryptor::open(&h, "clave").unwrap();
            assert!(!user.owner);
            let owner = Decryptor::open(&h, "jefe").unwrap();
            assert!(owner.owner);
            assert_eq!(user.key[..], owner.key[..], "{r}");
            assert_eq!(Decryptor::open(&h, "otra").unwrap_err(), Error::WrongPassword);
            assert_eq!(Decryptor::open(&h, "").unwrap_err(), Error::WrongPassword);
            // Encrypting is the same operation for RC4; for AES, the reverse of `aes_cbc`.
            let plain = b"BT /F1 12 Tf (Hola) Tj ET".to_vec();
            let k = user.object_key(7, 0, m == Method::Aes128);
            let sealed = if m == Method::Rc4 {
                let mut v = plain.clone();
                Rc4::new(&k).apply(&mut v);
                v
            } else {
                let pad = 16 - plain.len() % 16;
                let mut v = vec![9u8; 16];
                v.extend_from_slice(&plain);
                v.resize(v.len() + pad, pad as u8);
                let (iv, body) = v.split_at_mut(16);
                Aes::new(&k).unwrap().cbc_encrypt(iv, body);
                v
            };
            assert_eq!(user.decrypt(7, 0, &sealed, false), plain);
            assert_ne!(user.decrypt(8, 0, &sealed, false), plain);
        }
        // An empty user password opens without asking.
        let mut h = handler(3, 16, Method::Rc4);
        h.o = owner_entry(&h, b"jefe", b"");
        let k = h.key_r4(b"");
        h.u = h.u_r4(&k);
        assert!(!Decryptor::open(&h, "").unwrap().owner);
    }

    #[test]
    fn aes256_of_our_writer() {
        let p = |s: &str| Password::take(&mut s.to_string());
        let keys = Keys::new(Some(&p("abrir ñ")), Some(&p("dueña")), Permissions::ALL).unwrap();
        let d = keys.dictionary();
        let value = |k: &str| {
            let i = d.find(&format!("/{k}<")).unwrap() + k.len() + 2;
            let x = &d[i..i + d[i..].find('>').unwrap()];
            (0..x.len()).step_by(2).map(|j| u8::from_str_radix(&x[j..j + 2], 16).unwrap()).collect::<Vec<u8>>()
        };
        let h = Handler { v: 5, r: 6, length: 32, o: value("O"), u: value("U"), oe: value("OE"), ue: value("UE"), p: -4, encrypt_metadata: true, strings: Method::Aes256, streams: Method::Aes256, id: vec![] };
        let sealed = keys.seal(b"stream data").unwrap();
        for (pw, owner) in [("abrir ñ", false), ("dueña", true)] {
            let x = Decryptor::open(&h, pw).unwrap();
            assert_eq!(x.owner, owner);
            assert_eq!(x.decrypt(1, 0, &sealed, false), b"stream data");
        }
        assert_eq!(Decryptor::open(&h, "x").unwrap_err(), Error::WrongPassword);
        // Damaged entries or data: errors and empty results, never a panic.
        let mut bad = h.clone();
        bad.u.truncate(10);
        assert!(matches!(Decryptor::open(&bad, "x"), Err(Error::Damaged(_))));
        let x = Decryptor::open(&h, "dueña").unwrap();
        for n in [0, 5, 16, 17, 31, 33] {
            let _ = x.decrypt(1, 0, &sealed[..n.min(sealed.len())], true);
        }
        bad = h.clone();
        bad.r = 9;
        assert!(matches!(Decryptor::open(&bad, ""), Err(Error::Unsupported(_))));
    }
}

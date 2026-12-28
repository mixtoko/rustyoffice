//! Legacy .doc, .xls and .ppt files with a password to open ([MS-OFFCRYPTO] 2.3.5 to 2.3.7):
//! XOR obfuscation, Office binary RC4 (MD5) and RC4 CryptoAPI (SHA-1, 40 to 128 bits). Only
//! decrypting: saving goes to the modern formats. Which bytes are encrypted in each format is
//! known by `binary::protected`.
//!
//! None of these schemes tells a changed file from a good one, and all are weak today; they are
//! read because the files exist.
use crate::primitives::{fit, md5, Hash, Rc4, Secret};
use crate::{Error, Result, MAX_SIZE};
use binary::protected::{self, Cipher, Header};
use binary::Kind;
use zeroize::Zeroizing;

#[doc(hidden)]
pub mod writer;

/// What Excel encrypts with when a workbook has its structure protected and no password to
/// open: Excel and LibreOffice open such files without asking.
pub const DEFAULT_PASSWORD: &str = "VelvetSweatshop";
/// The same for PowerPoint, which encrypts so the presentations with a password to modify and
/// none to open ([MS-OFFCRYPTO] 2.4.2.3).
pub const DEFAULT_PASSWORD_SLIDES: &str = "/01Hannes Ruescher/01";
/// The legacy programs take no more characters than these.
const MAX_CHARS: usize = 15;

fn damaged(what: impl Into<String>) -> Error {
    Error::Damaged(what.into())
}

/// Whether it is a legacy file with a password to open (not an encrypted OOXML package).
pub fn is_encrypted(b: &[u8]) -> bool {
    protected::kind(b).is_some()
}

/// The same file without its encryption, for the readers of `binary`.
pub fn decrypt(b: &[u8], password: &str) -> Result<Vec<u8>> {
    if b.len() > MAX_SIZE {
        return Err(damaged("size"));
    }
    let p = protected::open(b).map_err(damaged)?;
    let mut c = cipher(&p.header, p.kind, password)?;
    protected::decrypt(b, &p, &mut *c).map_err(damaged)
}

/// A workbook or a presentation encrypted with its default password, decrypted; `None` if it is
/// not one.
pub fn decrypt_default(b: &[u8]) -> Option<Vec<u8>> {
    let password = match protected::kind(b)? {
        Kind::Sheet => DEFAULT_PASSWORD,
        Kind::Presentation => DEFAULT_PASSWORD_SLIDES,
        _ => return None,
    };
    decrypt(b, password).ok()
}

/// The cipher of a header, with the password verified.
fn cipher(h: &Header, kind: Kind, password: &str) -> Result<Box<dyn Cipher>> {
    if password.is_empty() {
        return Err(Error::WrongPassword);
    }
    match h {
        Header::Xor { key, verifier } => {
            let k = single_byte(password).into_iter().map(|p| XorKey::new(&p)).find(|k| (k.key, k.verifier) == (*key, *verifier));
            let array = k.ok_or(Error::WrongPassword)?.array;
            Ok(if kind == Kind::Sheet { Box::new(XorExcel(array)) } else { Box::new(XorWord(array)) })
        }
        Header::Rc4(h) => {
            let i = Rc4Info::read(h)?;
            // Programs that cut a long password do it without saying so.
            let mut keys = utf16(password).into_iter().map(|p| i.key(&p));
            let key = keys.find(|k| i.verify(k)).ok_or(Error::WrongPassword)?;
            Ok(Box::new(Rc4Blocks { key, now: None }))
        }
    }
}

// RC4.

/// The password in UTF-16LE: whole and, if it is longer, cut to what the old programs take.
fn utf16(password: &str) -> Vec<Secret> {
    let mut v: Vec<Secret> = vec![Zeroizing::new(password.encode_utf16().flat_map(|c| c.to_le_bytes()).collect())];
    if v[0].len() > 2 * MAX_CHARS {
        v.push(Zeroizing::new(v[0][..2 * MAX_CHARS].to_vec()));
    }
    v
}

/// Header of either RC4 scheme.
struct Rc4Info {
    /// Bytes of the CryptoAPI key; `None` for Office binary RC4.
    api: Option<usize>,
    salt: [u8; 16],
    /// Encrypted verifier, followed by its encrypted hash.
    verifier: Vec<u8>,
}

/// What the keys of the blocks come from.
enum BlockKey {
    Binary(Secret),
    Api(Secret, usize),
}

impl Rc4Info {
    fn read(h: &[u8]) -> Result<Rc4Info> {
        let u16_at = |i: usize| h.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| damaged("version"));
        let u32_at = |i: usize| h.get(i..i.saturating_add(4)).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| damaged("header"));
        let salt_at = |i: usize| h.get(i..i.saturating_add(16)).and_then(|s| s.try_into().ok()).ok_or_else(|| damaged("salt"));
        match (u16_at(0)?, u16_at(2)?) {
            (1, 1) => Ok(Rc4Info { api: None, salt: salt_at(4)?, verifier: h.get(20..52).ok_or_else(|| damaged("verifier"))?.to_vec() }),
            (2..=4, 2) => {
                // Version, flags, size of the header; the header; the verifier.
                let (flags, size) = (u32_at(4)?, u32_at(8)? as usize);
                let (alg, hash, bits) = (u32_at(20)?, u32_at(24)?, u32_at(28)?);
                const AES: u32 = 0x20;
                const EXTERNAL: u32 = 0x10;
                if flags & (AES | EXTERNAL) != 0 || !matches!(alg, 0 | 0x6801) {
                    return Err(Error::Unsupported(format!("algorithm {alg:#x}")));
                }
                if !matches!(hash, 0 | 0x8004) {
                    return Err(Error::Unsupported(format!("hash {hash:#x}")));
                }
                // Zero means 40.
                let bits = if bits == 0 { 40 } else { bits };
                if !(40..=128).contains(&bits) || bits % 8 != 0 {
                    return Err(Error::Unsupported(format!("RC4-{bits}")));
                }
                let v = 12usize.saturating_add(size);
                if size < 32 || u32_at(v)? != 16 || u32_at(v + 36)? != 20 {
                    return Err(damaged("verifier"));
                }
                let mut verifier = h[v + 20..v + 36].to_vec();
                verifier.extend_from_slice(h.get(v + 40..v + 60).ok_or_else(|| damaged("verifier"))?);
                Ok(Rc4Info { api: Some(bits as usize / 8), salt: salt_at(v + 4)?, verifier })
            }
            (a, b) => Err(Error::Unsupported(format!("encryption version {a}.{b}"))),
        }
    }

    fn key(&self, password: &[u8]) -> BlockKey {
        match self.api {
            Some(n) => BlockKey::Api(Hash::Sha1.digest(&[&self.salt, password]), n),
            None => {
                let h = md5(&[password]);
                let mut b = Zeroizing::new(Vec::with_capacity(21 * 16));
                for _ in 0..16 {
                    b.extend_from_slice(&h[..5]);
                    b.extend_from_slice(&self.salt);
                }
                BlockKey::Binary(fit(&md5(&[&b]), 5, 0))
            }
        }
    }

    fn verify(&self, k: &BlockKey) -> bool {
        let mut v = Zeroizing::new(self.verifier.clone());
        k.block(0).apply(&mut v);
        let (plain, hash) = v.split_at(16);
        match self.api {
            Some(_) => Hash::Sha1.digest(&[plain])[..] == *hash,
            None => md5(&[plain])[..] == *hash,
        }
    }
}

impl BlockKey {
    fn block(&self, n: u32) -> Rc4 {
        match self {
            BlockKey::Binary(h) => Rc4::new(&md5(&[h, &n.to_le_bytes()])),
            BlockKey::Api(h, bytes) => {
                let k = Hash::Sha1.digest(&[h, &n.to_le_bytes()]);
                // A 40-bit key is used as one of 128 with the rest at zero.
                Rc4::new(&fit(&k[..*bytes], if *bytes == 5 { 16 } else { *bytes }, 0))
            }
        }
    }
}

/// RC4 with a new key for each block, going forward inside one without starting over.
struct Rc4Blocks {
    key: BlockKey,
    now: Option<(u32, usize, Rc4)>,
}

impl Cipher for Rc4Blocks {
    fn apply(&mut self, block: u32, offset: usize, data: &mut [u8]) {
        let (at, mut c) = match self.now.take() {
            Some((b, at, c)) if b == block && at <= offset => (at, c),
            _ => (0, self.key.block(block)),
        };
        c.skip(offset - at);
        c.apply(data);
        self.now = Some((block, offset + data.len(), c));
    }
}

// XOR obfuscation.

/// The password in single bytes, at most 15: in Windows-1252, as the programs of that time had
/// it, and as [MS-OFFCRYPTO] 2.3.7.4 says (the low byte of each character, or the high one).
fn single_byte(password: &str) -> Vec<Secret> {
    let units: Zeroizing<Vec<u16>> = Zeroizing::new(password.encode_utf16().take(MAX_CHARS).collect());
    let low = Zeroizing::new(units.iter().map(|&u| if u & 0xFF != 0 { u as u8 } else { (u >> 8) as u8 }).collect());
    let mut v = vec![low];
    if let Some(b) = password.chars().take(MAX_CHARS).map(binary::cp1252_byte).collect::<Option<Vec<u8>>>() {
        v.push(Zeroizing::new(b));
    }
    v
}

/// Key, verifier and the 16 bytes the data is combined with ([MS-OFFCRYPTO] 2.3.7.1 and 2.3.7.2).
struct XorKey {
    key: u16,
    verifier: u16,
    array: Zeroizing<[u8; 16]>,
}

impl XorKey {
    fn new(p: &[u8]) -> XorKey {
        const PAD: [u8; 15] = [0xBB, 0xFF, 0xFF, 0xBA, 0xFF, 0xFF, 0xB9, 0x80, 0x00, 0xBE, 0x0F, 0x00, 0xBF, 0x0F, 0x00];
        // The tables of the specification are the states of this shift register.
        let step = |r: u16| {
            let r = r.rotate_left(1);
            if r & 1 != 0 { r ^ 0x1020 } else { r }
        };
        let (mut key, mut base, mut end) = (0u16, 0x8000u16, 0xFFFFu16);
        for &c in p.iter().rev() {
            for bit in 0..8 {
                base = step(base);
                end = step(end);
                if bit < 7 && c >> bit & 1 != 0 {
                    key ^= base;
                }
            }
        }
        key ^= end;
        let mut verifier = p.len() as u16 ^ 0xCE4B;
        for (i, &c) in p.iter().enumerate() {
            // Rotated in 15 bits.
            let (c, n) = (c as u32, (i as u32 + 1) % 15);
            verifier ^= ((c << n | c >> (15 - n)) & 0x7FFF) as u16;
        }
        let mut array = Zeroizing::new([0u8; 16]);
        for (i, (a, c)) in array.iter_mut().zip(p.iter().chain(&PAD)).enumerate() {
            *a = (c ^ key.to_le_bytes()[i & 1]).rotate_right(1);
        }
        XorKey { key, verifier, array }
    }
}

/// The two halves of the key Word makes from a password: the XOR key and the verifier.
pub(crate) fn xor_key(password: &str) -> (u16, u16) {
    let k = XorKey::new(&single_byte(password)[0]);
    (k.key, k.verifier)
}

/// Data transformation method 1.
struct XorExcel(Zeroizing<[u8; 16]>);
impl Cipher for XorExcel {
    fn apply(&mut self, _: u32, offset: usize, data: &mut [u8]) {
        for (i, b) in data.iter_mut().enumerate() {
            *b = (*b ^ self.0[(offset + i) % 16]).rotate_left(3);
        }
    }
}

/// Data transformation method 2: zeros, and what would become zero, stay as they are.
struct XorWord(Zeroizing<[u8; 16]>);
impl Cipher for XorWord {
    fn apply(&mut self, _: u32, offset: usize, data: &mut [u8]) {
        for (i, b) in data.iter_mut().enumerate() {
            let k = self.0[(offset + i) % 16];
            if *b != 0 && *b != k {
                *b ^= k;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::writer::{protect, Scheme};
    use super::*;

    const XLS: &[u8] = include_bytes!("../../binary/tests/fixtures/mixed.xls");
    const DOC: &[u8] = include_bytes!("../../binary/tests/fixtures/mixed.doc");
    const PPT: &[u8] = include_bytes!("../../binary/tests/fixtures/mixed.ppt");

    #[test]
    fn known_verifiers() {
        // The verifier Excel writes for its default password.
        assert_eq!(XorKey::new(DEFAULT_PASSWORD.as_bytes()).verifier, 0x9A0A);
        // Office binary RC4, from a file written by Office.
        let mut h = vec![1, 0, 1, 0];
        h.extend_from_slice(b"\xe8w,\x1d\x91\xc5j7\x96Ga\xb2\x80\x182\x17");
        h.extend_from_slice(b"\xc9\xe9\x97\xd4T\x97=1\x0b\xb1\xbap\x14&\x83~");
        h.extend_from_slice(b"\xb1\xde\x17\x8f\x07\xe9\x89\xc4M\xae^L\xf9j\xc4\x07");
        assert!(cipher(&Header::Rc4(h.clone()), Kind::Text, "password1").is_ok());
        assert_eq!(cipher(&Header::Rc4(h.clone()), Kind::Text, "password2").err(), Some(Error::WrongPassword));
        assert_eq!(cipher(&Header::Rc4(h), Kind::Text, "").err(), Some(Error::WrongPassword));
    }

    /// What the readers make of a file, encrypted or not.
    fn translated(b: &[u8]) -> Vec<u8> {
        match binary::kind(b) {
            Some(Kind::Sheet) => binary::xls::to_xlsx(b),
            Some(Kind::Text) => binary::doc::to_docx(b),
            Some(Kind::Presentation) => binary::ppt::to_pptx(b),
            k => panic!("{k:?}"),
        }
        .unwrap()
        .bytes
    }

    #[test]
    fn every_scheme_in_every_format() {
        let all = [Scheme::Xor, Scheme::Binary, Scheme::Api(0), Scheme::Api(40), Scheme::Api(56), Scheme::Api(128)];
        for (plain, kind) in [(XLS, Kind::Sheet), (DOC, Kind::Text), (PPT, Kind::Presentation)] {
            let expected = translated(plain);
            for scheme in all {
                if kind == Kind::Presentation && !matches!(scheme, Scheme::Api(_)) {
                    continue;
                }
                let f = protect(plain, scheme, "contraseña €").unwrap();
                assert_eq!(binary::kind(&f), Some(Kind::Encrypted), "{kind:?} {scheme:?}");
                assert_eq!(protected::kind(&f), Some(kind));
                assert_eq!(decrypt(&f, "contrasena €"), Err(Error::WrongPassword), "{kind:?} {scheme:?}");
                let d = decrypt(&f, "contraseña €").unwrap();
                assert!(!is_encrypted(&d));
                assert!(translated(&d) == expected, "{kind:?} {scheme:?}");
                assert_eq!(decrypt_default(&f), None);
            }
        }
        // A password longer than the old programs take, which they cut.
        let f = protect(XLS, Scheme::Binary, "123456789012345").unwrap();
        assert!(decrypt(&f, "1234567890123456").is_ok());
        assert!(decrypt(&f, "12345678901234").is_err());
        let f = protect(XLS, Scheme::Xor, DEFAULT_PASSWORD).unwrap();
        assert!(translated(&decrypt_default(&f).unwrap()) == translated(XLS));
        let f = protect(DOC, Scheme::Xor, DEFAULT_PASSWORD).unwrap();
        assert_eq!(decrypt_default(&f), None);
        let f = protect(PPT, Scheme::Api(40), DEFAULT_PASSWORD_SLIDES).unwrap();
        assert!(translated(&decrypt_default(&f).unwrap()) == translated(PPT));
        let f = protect(PPT, Scheme::Api(40), DEFAULT_PASSWORD).unwrap();
        assert_eq!(decrypt_default(&f), None);
    }

    /// PowerPoint encrypts them with a password everybody knows; the one to modify is inside.
    #[test]
    fn presentations_with_a_password_to_modify() {
        use crate::modify::{Modify, Verifier};
        let plain = writer::ppt_to_modify(PPT, "clavé").unwrap();
        let f = protect(&plain, Scheme::Api(128), DEFAULT_PASSWORD_SLIDES).unwrap();
        assert_eq!(Modify::from_legacy(&f), Modify::default());
        for b in [plain.clone(), decrypt_default(&f).unwrap()] {
            let m = Modify::from_legacy(&b);
            assert!(matches!(&m.verifier, Some(Verifier::Plain(p)) if p.as_str() == "clavé") && !m.recommended);
            assert!(m.verifier.unwrap().check("clavé"));
            assert!(translated(&b) == translated(PPT));
        }
        assert_eq!(Modify::from_legacy(PPT), Modify::default());
        assert_eq!(Modify::from_legacy(&writer::ppt_to_modify(PPT, "").unwrap()), Modify::default());
        // Too long a one is cut, and whatever is broken does not matter.
        let long = writer::ppt_to_modify(PPT, &"x".repeat(5000)).unwrap();
        assert!(Modify::from_legacy(&long).verifier.unwrap().check(&"x".repeat(255)));
        let at = plain.windows(8).position(|w| w == [0x30, 0, 0xBA, 0x0F, 10, 0, 0, 0]).unwrap();
        for i in at.saturating_sub(90)..at + 18 {
            for x in [0, 0x7F, 0xFF] {
                let mut b = plain.clone();
                b[i] = x;
                Modify::from_legacy(&b);
            }
        }
    }

    #[test]
    fn unknown_ciphers_and_broken_headers() {
        let mut h = vec![0u8; 12 + 32 + 60];
        h[0] = 2;
        h[2] = 2;
        h[4] = 0x24;
        h[8] = 32;
        h[20..24].copy_from_slice(&0x660Eu32.to_le_bytes());
        assert!(matches!(Rc4Info::read(&h), Err(Error::Unsupported(_))));
        h[4] = 4;
        h[20..24].copy_from_slice(&0x6801u32.to_le_bytes());
        assert!(matches!(Rc4Info::read(&h), Err(Error::Damaged(_))));
        h[44] = 16;
        h[80] = 20;
        assert!(Rc4Info::read(&h).is_ok());
        h[28] = 200;
        assert!(matches!(Rc4Info::read(&h), Err(Error::Unsupported(_))));
        h[28] = 0;
        h[8..12].fill(0xFF);
        assert!(Rc4Info::read(&h).is_err());
        for n in 0..h.len() {
            assert!(Rc4Info::read(&h[..n]).is_err());
        }
    }

    #[test]
    fn broken_files_do_not_panic() {
        let files = [(XLS, Scheme::Binary), (DOC, Scheme::Api(128)), (DOC, Scheme::Xor), (PPT, Scheme::Api(128))];
        let mut seed = 99u32;
        for (plain, scheme) in files {
            let f = protect(plain, scheme, "x").unwrap();
            for _ in 0..150 {
                let mut g = f.clone();
                for _ in 0..4 {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    let i = seed as usize % g.len();
                    g[i] ^= (seed >> 16) as u8 | 1;
                }
                if let Ok(d) = decrypt(&g, "x") {
                    let _ = (binary::xls::to_xlsx(&d), binary::doc::to_docx(&d), binary::ppt::to_pptx(&d));
                }
            }
            for n in [0, 8, 511, 512, 3000] {
                let _ = decrypt(&f[..n], "x");
            }
        }
    }
}

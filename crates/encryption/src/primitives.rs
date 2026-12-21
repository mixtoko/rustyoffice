//! Small building blocks shared by both formats: hashes by name, AES-CBC without padding,
//! random bytes and base64. Everything that holds key material is zeroed when dropped.
use crate::{Error, Result};
use aes::cipher::{Array, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use sha1::Digest;
use zeroize::Zeroizing;

pub type Secret = Zeroizing<Vec<u8>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    /// By the names MS-OFFCRYPTO uses (`SHA512`, `SHA-1`...).
    pub fn from_office(name: &str) -> Result<Hash> {
        match name.to_ascii_uppercase().replace('-', "").as_str() {
            "SHA1" => Ok(Hash::Sha1),
            "SHA256" => Ok(Hash::Sha256),
            "SHA384" => Ok(Hash::Sha384),
            "SHA512" => Ok(Hash::Sha512),
            _ => Err(Error::Unsupported(format!("hash {name}"))),
        }
    }
    pub fn office_name(self) -> &'static str {
        match self {
            Hash::Sha1 => "SHA1",
            Hash::Sha256 => "SHA256",
            Hash::Sha384 => "SHA384",
            Hash::Sha512 => "SHA512",
        }
    }
    pub fn size(self) -> usize {
        match self {
            Hash::Sha1 => 20,
            Hash::Sha256 => 32,
            Hash::Sha384 => 48,
            Hash::Sha512 => 64,
        }
    }
    /// Hash of the concatenation of `parts`.
    pub fn digest(self, parts: &[&[u8]]) -> Secret {
        fn run<D: Digest>(parts: &[&[u8]]) -> Secret {
            let mut d = D::new();
            for p in parts {
                d.update(p);
            }
            Zeroizing::new(d.finalize().to_vec())
        }
        match self {
            Hash::Sha1 => run::<sha1::Sha1>(parts),
            Hash::Sha256 => run::<sha2::Sha256>(parts),
            Hash::Sha384 => run::<sha2::Sha384>(parts),
            Hash::Sha512 => run::<sha2::Sha512>(parts),
        }
    }
    pub fn hmac(self, key: &[u8], data: &[u8]) -> Vec<u8> {
        use hmac::{Mac, SimpleHmac};
        fn run<D: Digest + hmac::digest::common::BlockSizeUser>(key: &[u8], data: &[u8]) -> Vec<u8> {
            // Any key length is valid for HMAC.
            let mut m = <SimpleHmac<D> as hmac::digest::KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
            m.update(data);
            m.finalize().into_bytes().to_vec()
        }
        match self {
            Hash::Sha1 => run::<sha1::Sha1>(key, data),
            Hash::Sha256 => run::<sha2::Sha256>(key, data),
            Hash::Sha384 => run::<sha2::Sha384>(key, data),
            Hash::Sha512 => run::<sha2::Sha512>(key, data),
        }
    }
}

/// MD5 of the concatenation of `parts` (legacy Office files only).
pub fn md5(parts: &[&[u8]]) -> Secret {
    let mut d = md5::Md5::new();
    for p in parts {
        d.update(p);
    }
    Zeroizing::new(d.finalize().to_vec())
}

/// The RC4 stream cipher (legacy Office files only). Encrypting and decrypting are the same.
pub struct Rc4 {
    s: Zeroizing<[u8; 256]>,
    i: u8,
    j: u8,
}

impl Rc4 {
    /// `key` must not be empty.
    pub fn new(key: &[u8]) -> Rc4 {
        let mut s = Zeroizing::new([0u8; 256]);
        for (k, x) in s.iter_mut().enumerate() {
            *x = k as u8;
        }
        let mut j = 0u8;
        for (i, k) in (0..256).zip(key.iter().cycle()) {
            j = j.wrapping_add(s[i]).wrapping_add(*k);
            s.swap(i, j as usize);
        }
        Rc4 { s, i: 0, j: 0 }
    }
    fn next(&mut self) -> u8 {
        self.i = self.i.wrapping_add(1);
        let a = self.s[self.i as usize];
        self.j = self.j.wrapping_add(a);
        let b = self.s[self.j as usize];
        self.s[self.i as usize] = b;
        self.s[self.j as usize] = a;
        self.s[a.wrapping_add(b) as usize]
    }
    pub fn skip(&mut self, n: usize) {
        for _ in 0..n {
            self.next();
        }
    }
    pub fn apply(&mut self, data: &mut [u8]) {
        for b in data {
            *b ^= self.next();
        }
    }
}

/// `v` cut or padded with `pad` to `n` bytes (MS-OFFCRYPTO does this with keys and IVs).
pub fn fit(v: &[u8], n: usize, pad: u8) -> Secret {
    let mut o = Zeroizing::new(v[..v.len().min(n)].to_vec());
    o.resize(n, pad);
    o
}

/// AES with a 128, 192 or 256-bit key.
pub enum Aes {
    A128(aes::Aes128),
    A192(aes::Aes192),
    A256(aes::Aes256),
}

impl Aes {
    pub fn new(key: &[u8]) -> Result<Aes> {
        let bad = |_| Error::Damaged("AES key".into());
        Ok(match key.len() {
            16 => Aes::A128(aes::Aes128::new_from_slice(key).map_err(bad)?),
            24 => Aes::A192(aes::Aes192::new_from_slice(key).map_err(bad)?),
            32 => Aes::A256(aes::Aes256::new_from_slice(key).map_err(bad)?),
            n => return Err(Error::Unsupported(format!("AES key of {n} bytes"))),
        })
    }
    fn encrypt(&self, b: &mut [u8]) {
        let b: &mut Array<u8, _> = b.try_into().expect("16-byte block");
        match self {
            Aes::A128(c) => c.encrypt_block(b),
            Aes::A192(c) => c.encrypt_block(b),
            Aes::A256(c) => c.encrypt_block(b),
        }
    }
    fn decrypt(&self, b: &mut [u8]) {
        let b: &mut Array<u8, _> = b.try_into().expect("16-byte block");
        match self {
            Aes::A128(c) => c.decrypt_block(b),
            Aes::A192(c) => c.decrypt_block(b),
            Aes::A256(c) => c.decrypt_block(b),
        }
    }
    /// CBC decryption in place; a trailing partial block is left as is (it is never valid).
    pub fn cbc_decrypt(&self, iv: &[u8], data: &mut [u8]) {
        let mut prev = [0u8; 16];
        prev.copy_from_slice(&iv[..16]);
        for b in data.chunks_exact_mut(16) {
            let mut c = [0u8; 16];
            c.copy_from_slice(b);
            self.decrypt(b);
            for (x, p) in b.iter_mut().zip(prev) {
                *x ^= p;
            }
            prev = c;
        }
    }
    /// CBC encryption in place: `data` must be a whole number of blocks.
    pub fn cbc_encrypt(&self, iv: &[u8], data: &mut [u8]) {
        debug_assert!(data.len() % 16 == 0);
        let mut prev = [0u8; 16];
        prev.copy_from_slice(&iv[..16]);
        for b in data.chunks_exact_mut(16) {
            for (x, p) in b.iter_mut().zip(prev) {
                *x ^= p;
            }
            self.encrypt(b);
            prev.copy_from_slice(b);
        }
    }
    pub fn ecb_decrypt(&self, data: &mut [u8]) {
        for b in data.chunks_exact_mut(16) {
            self.decrypt(b);
        }
    }
    #[cfg(test)]
    pub fn ecb_encrypt(&self, data: &mut [u8]) {
        for b in data.chunks_exact_mut(16) {
            self.encrypt(b);
        }
    }
}

/// Bytes from the operating system's random source.
pub fn random(n: usize) -> Result<Vec<u8>> {
    let mut v = vec![0u8; n];
    getrandom::fill(&mut v).map_err(|e| Error::Damaged(format!("no random source: {e}")))?;
    Ok(v)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(b: &[u8]) -> String {
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            o.push(if k <= c.len() { B64[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    o
}

/// Lenient decoder: skips whitespace, stops at `=`; `None` on any other stray character.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            o.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for n in 0..20 {
            let v: Vec<u8> = (0..n).map(|i| (i * 37 + 5) as u8).collect();
            assert_eq!(base64_decode(&base64_encode(&v)).unwrap(), v);
        }
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
        assert!(base64_decode("T*").is_none());
    }

    #[test]
    fn aes_cbc_known_vector() {
        // NIST SP 800-38A, F.2.5 (CBC-AES256), first block.
        let key: Vec<u8> = (0..32).map(|i| [0x60, 0x3d, 0xeb, 0x10, 0x15, 0xca, 0x71, 0xbe, 0x2b, 0x73, 0xae, 0xf0, 0x85, 0x7d, 0x77, 0x81, 0x1f, 0x35, 0x2c, 0x07, 0x3b, 0x61, 0x08, 0xd7, 0x2d, 0x98, 0x10, 0xa3, 0x09, 0x14, 0xdf, 0xf4][i]).collect();
        let iv: Vec<u8> = (0..16u8).collect();
        let mut b = [0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93, 0x17, 0x2a];
        let a = Aes::new(&key).unwrap();
        a.cbc_encrypt(&iv, &mut b);
        assert_eq!(b, [0xf5, 0x8c, 0x4c, 0x04, 0xd6, 0xe5, 0xf1, 0xba, 0x77, 0x9e, 0xab, 0xfb, 0x5f, 0x7b, 0xfb, 0xd6]);
        a.cbc_decrypt(&iv, &mut b);
        assert_eq!(b[0], 0x6b);
    }

    #[test]
    fn rc4_known_vectors() {
        // RFC 6229: key 0102030405, keystream at 0 and at 240.
        let mut c = Rc4::new(&[1, 2, 3, 4, 5]);
        let mut b = [0u8; 4];
        c.apply(&mut b);
        assert_eq!(b, [0xb2, 0x39, 0x63, 0x05]);
        c.skip(236);
        let mut b = [0u8; 4];
        c.apply(&mut b);
        assert_eq!(b, [0x28, 0xcb, 0x11, 0x32]);
        assert_eq!(md5(&[b"a", b"bc"])[..4], [0x90, 0x01, 0x50, 0x98]);
    }

    #[test]
    fn hashes_and_fit() {
        assert_eq!(Hash::Sha1.digest(&[b"a", b"bc"])[..4], [0xa9, 0x99, 0x3e, 0x36]);
        assert_eq!(Hash::from_office("SHA-512").unwrap().size(), 64);
        assert!(Hash::from_office("MD5").is_err());
        assert_eq!(&fit(b"ab", 4, 0x36)[..], b"ab66");
        // RFC 4231 test case 2 (HMAC-SHA256).
        assert_eq!(Hash::Sha256.hmac(b"Jefe", b"what do ya want for nothing?")[..4], [0x5b, 0xdc, 0xc1, 0x46]);
    }
}

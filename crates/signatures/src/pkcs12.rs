//! PKCS#12 files (.p12, .pfx; RFC 7292): a private key and its certificate, protected by a
//! password, as certification authorities, browsers and systems export them.
//!
//! Integrity: HMAC with the PKCS#12 key derivation (SHA-1/224/256/384/512) or PBMAC1 (RFC
//! 9579). Encryption of the bags: PBES2 (PBKDF2 with HMAC-SHA1/224/256/384/512 and AES-CBC or
//! DES-EDE3-CBC), and the PKCS#12 PBEs with SHA-1 (3DES, 2DES, RC2-128 and RC2-40), which older
//! exports use.
//!
//! The password and every key derived from it, and the private key once decrypted, live in
//! buffers wiped when dropped.
use crate::crypto::{Hash, PrivateKey};
use crate::der::{self, Reader, Tlv};
use crate::x509::Certificate;
use crate::{oid, Error};
use aes::cipher::{Array, BlockCipherDecrypt, KeyInit};
use zeroize::Zeroizing;

/// Largest file accepted.
pub const MAX_FILE: usize = 1 << 20;
/// Most iterations of a key derivation (programs export with 2000 to 600 000), and of all those
/// of a file together: beyond them a file would keep the program busy for seconds.
pub const MAX_ITERATIONS: u64 = 1_000_000;
pub const MAX_TOTAL_ITERATIONS: u64 = 4_000_000;

thread_local! {
    /// Iterations still allowed while a file is opened.
    static BUDGET: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Takes `n` iterations from what the file being opened may still use.
fn spend(n: u64) -> Result<(), Error> {
    BUDGET.with(|b| match b.get().checked_sub(n) {
        Some(left) if n > 0 && n <= MAX_ITERATIONS => {
            b.set(left);
            Ok(())
        }
        _ => Err(Error::Unsupported("number of iterations".into())),
    })
}
/// Most bags read.
const MAX_BAGS: usize = 256;

/// What a .p12 file holds for signing.
pub struct Identity {
    pub key: PrivateKey,
    /// The certificate of that key.
    pub cert: Certificate,
    /// The other certificates in the file (usually the chain of the signer).
    pub chain: Vec<Certificate>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Identity({})", self.cert.subject.display())
    }
}

fn bad(w: &str) -> Error {
    Error::Malformed(format!("PKCS#12: {w}"))
}

/// The password as the PKCS#12 derivation takes it: UTF-16BE with two zero bytes at the end.
fn bmp(password: &str) -> Zeroizing<Vec<u8>> {
    let mut v = Zeroizing::new(Vec::with_capacity(password.len() * 2 + 2));
    for u in password.encode_utf16() {
        v.extend_from_slice(&u.to_be_bytes());
    }
    v.extend_from_slice(&[0, 0]);
    v
}

/// The key derivation of RFC 7292, appendix B. `id`: 1 key, 2 IV, 3 MAC key.
fn kdf(h: Hash, password: &[u8], salt: &[u8], id: u8, iterations: u64, n: usize) -> Result<Zeroizing<Vec<u8>>, Error> {
    spend(iterations)?;
    let u = h.len();
    let v = if matches!(h, Hash::Sha384 | Hash::Sha512) { 128 } else { 64 };
    let fill = |x: &[u8]| -> Zeroizing<Vec<u8>> {
        if x.is_empty() {
            return Zeroizing::new(vec![]);
        }
        let len = x.len().div_ceil(v) * v;
        Zeroizing::new(x.iter().copied().cycle().take(len).collect())
    };
    let mut i = fill(salt);
    i.extend_from_slice(&fill(password));
    let mut out = Zeroizing::new(Vec::with_capacity(n + u));
    loop {
        let mut hs = h.hasher();
        hs.update(&vec![id; v]);
        hs.update(&i);
        let mut a = Zeroizing::new(hs.finish());
        for _ in 1..iterations {
            *a = h.digest(&a);
        }
        out.extend_from_slice(&a);
        if out.len() >= n {
            out.truncate(n);
            return Ok(out);
        }
        let b: Vec<u8> = a.iter().copied().cycle().take(v).collect();
        for block in i.chunks_mut(v) {
            // block = block + b + 1, as big-endian numbers of v bytes.
            let mut carry = 1u16;
            for k in (0..block.len()).rev() {
                let s = block[k] as u16 + b[k] as u16 + carry;
                block[k] = s as u8;
                carry = s >> 8;
            }
        }
        let _ = u;
    }
}

fn hmac(h: Hash, key: &[u8], data: &[u8]) -> Vec<u8> {
    use hmac::{KeyInit as _, Mac, SimpleHmac};
    fn run<D: digest::Digest + digest::common::BlockSizeUser + Clone>(key: &[u8], data: &[u8]) -> Vec<u8> {
        let Ok(mut m) = <SimpleHmac<D>>::new_from_slice(key) else { return vec![] };
        m.update(data);
        m.finalize().into_bytes().to_vec()
    }
    match h {
        Hash::Sha1 => run::<sha1::Sha1>(key, data),
        Hash::Sha224 => run::<sha2::Sha224>(key, data),
        Hash::Sha256 => run::<sha2::Sha256>(key, data),
        Hash::Sha384 => run::<sha2::Sha384>(key, data),
        Hash::Sha512 => run::<sha2::Sha512>(key, data),
    }
}

fn pbkdf2(h: Hash, password: &[u8], salt: &[u8], iterations: u64, n: usize) -> Result<Zeroizing<Vec<u8>>, Error> {
    if n > 64 {
        return Err(Error::Unsupported("key derivation".into()));
    }
    spend(iterations)?;
    let mut k = Zeroizing::new(vec![0; n]);
    let r = iterations as u32;
    match h {
        Hash::Sha1 => pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, salt, r, &mut k),
        Hash::Sha224 => pbkdf2::pbkdf2_hmac::<sha2::Sha224>(password, salt, r, &mut k),
        Hash::Sha256 => pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password, salt, r, &mut k),
        Hash::Sha384 => pbkdf2::pbkdf2_hmac::<sha2::Sha384>(password, salt, r, &mut k),
        Hash::Sha512 => pbkdf2::pbkdf2_hmac::<sha2::Sha512>(password, salt, r, &mut k),
    }
    Ok(k)
}

fn hmac_alg(o: &[u8]) -> Option<Hash> {
    Some(match o {
        oid::HMAC_SHA1 => Hash::Sha1,
        oid::HMAC_SHA224 => Hash::Sha224,
        oid::HMAC_SHA256 => Hash::Sha256,
        oid::HMAC_SHA384 => Hash::Sha384,
        oid::HMAC_SHA512 => Hash::Sha512,
        _ => return None,
    })
}

/// CBC decryption with PKCS#7 padding; `None` if the padding is wrong (a wrong key, mostly).
fn cbc<C: BlockCipherDecrypt>(c: &C, iv: &[u8], data: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let n = C::block_size();
    if iv.len() != n || data.is_empty() || data.len() % n != 0 {
        return None;
    }
    let mut out = Zeroizing::new(data.to_vec());
    let mut prev = iv.to_vec();
    for b in out.chunks_exact_mut(n) {
        let saved = b.to_vec();
        let blk: &mut Array<u8, C::BlockSize> = b.try_into().ok()?;
        c.decrypt_block(blk);
        for (x, p) in b.iter_mut().zip(&prev) {
            *x ^= p;
        }
        prev = saved;
    }
    let p = *out.last()? as usize;
    if p == 0 || p > n || out[out.len() - p..].iter().any(|&x| x as usize != p) {
        return None;
    }
    let keep = out.len() - p;
    out.truncate(keep);
    Some(out)
}

fn cipher_by_name(alg: &[u8], key: &[u8], iv: &[u8], data: &[u8]) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
    let k = |_| Error::Malformed("key size".into());
    Ok(match alg {
        oid::AES128_CBC => cbc(&aes::Aes128::new_from_slice(key).map_err(k)?, iv, data),
        oid::AES192_CBC => cbc(&aes::Aes192::new_from_slice(key).map_err(k)?, iv, data),
        oid::AES256_CBC => cbc(&aes::Aes256::new_from_slice(key).map_err(k)?, iv, data),
        oid::DES_EDE3_CBC | oid::PBE_SHA1_3DES => cbc(&des::TdesEde3::new_from_slice(key).map_err(k)?, iv, data),
        oid::PBE_SHA1_2DES => cbc(&des::TdesEde2::new_from_slice(key).map_err(k)?, iv, data),
        oid::PBE_SHA1_RC2_128 => cbc(&rc2::Rc2::new_with_eff_key_len(key, 128), iv, data),
        oid::PBE_SHA1_RC2_40 => cbc(&rc2::Rc2::new_with_eff_key_len(key, 40), iv, data),
        _ => return Err(Error::Unsupported("cipher of the .p12 file".into())),
    })
}

/// Decrypts what an AlgorithmIdentifier of a password-based scheme says. `Err(WrongPassword)`
/// when it does not decrypt.
fn decrypt(alg: &Tlv, password: &str, data: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    let mut a = alg.reader()?;
    let o = a.expect(der::OID)?.oid()?;
    let params = a.read()?;
    let plain = match o {
        oid::PBE_SHA1_3DES | oid::PBE_SHA1_2DES | oid::PBE_SHA1_RC2_128 | oid::PBE_SHA1_RC2_40 => {
            let mut p = params.reader()?;
            let salt = p.read()?.octets()?;
            let iterations = p.expect(der::INTEGER)?.small()?;
            let (klen, ivlen) = match o {
                oid::PBE_SHA1_3DES => (24, 8),
                oid::PBE_SHA1_2DES => (16, 8),
                oid::PBE_SHA1_RC2_128 => (16, 8),
                _ => (5, 8),
            };
            let pw = bmp(password);
            let key = kdf(Hash::Sha1, &pw, &salt, 1, iterations, klen)?;
            let iv = kdf(Hash::Sha1, &pw, &salt, 2, iterations, ivlen)?;
            cipher_by_name(o, &key, &iv, data)?
        }
        oid::PBES2 => {
            let mut p = params.reader()?;
            let kdf_alg = p.expect(der::SEQUENCE)?;
            let enc = p.expect(der::SEQUENCE)?;
            let mut k = kdf_alg.reader()?;
            if k.expect(der::OID)?.oid()? != oid::PBKDF2 {
                return Err(Error::Unsupported("key derivation of the .p12 file".into()));
            }
            let kp = k.expect(der::SEQUENCE)?;
            let (salt, iterations, prf) = pbkdf2_params(&kp)?;
            let mut e = enc.reader()?;
            let cipher = e.expect(der::OID)?.oid()?;
            let iv = e.read()?.octets()?;
            let klen = match cipher {
                oid::AES128_CBC => 16,
                oid::AES192_CBC => 24,
                oid::AES256_CBC | oid::DES_EDE3_CBC => if cipher == oid::DES_EDE3_CBC { 24 } else { 32 },
                _ => return Err(Error::Unsupported("cipher of the .p12 file".into())),
            };
            // PBES2 takes the password as bytes: UTF-8, as OpenSSL and the browsers do.
            let key = pbkdf2(prf, password.as_bytes(), &salt, iterations, klen)?;
            cipher_by_name(cipher, &key, &iv, data)?
        }
        _ => return Err(Error::Unsupported("encryption of the .p12 file".into())),
    };
    plain.ok_or(Error::WrongPassword)
}

/// PBKDF2-params: salt, iterations and the PRF (HMAC-SHA1 if absent). A key length, if
/// present, is the one of the cipher.
fn pbkdf2_params<'a>(t: &Tlv<'a>) -> Result<(std::borrow::Cow<'a, [u8]>, u64, Hash), Error> {
    let mut r = t.reader()?;
    let salt = r.expect(der::OCTET_STRING)?.octets()?;
    let iterations = r.expect(der::INTEGER)?.small()?;
    r.optional(der::INTEGER)?;
    let prf = match r.optional(der::SEQUENCE)? {
        Some(a) => hmac_alg(a.reader()?.expect(der::OID)?.oid()?).ok_or_else(|| Error::Unsupported("PRF of the .p12 file".into()))?,
        None => Hash::Sha1,
    };
    Ok((salt, iterations, prf))
}

/// Checks the MAC of the file.
fn check_mac(mac: &Tlv, password: &str, data: &[u8]) -> Result<(), Error> {
    let mut m = mac.reader()?;
    let info = m.expect(der::SEQUENCE)?;
    let salt = m.expect(der::OCTET_STRING)?.octets()?;
    let iterations = match m.optional(der::INTEGER)? {
        Some(i) => i.small()?,
        None => 1,
    };
    let mut i = info.reader()?;
    let alg = i.expect(der::SEQUENCE)?;
    let expected = i.expect(der::OCTET_STRING)?.value;
    let mut a = alg.reader()?;
    let o = a.expect(der::OID)?.oid()?;
    let ok = if o == oid::PBMAC1 {
        // RFC 9579: PBKDF2 gives the HMAC key; the salt and iterations of MacData are ignored.
        let p = a.expect(der::SEQUENCE)?;
        let mut p = p.reader()?;
        let k = p.expect(der::SEQUENCE)?;
        let scheme = p.expect(der::SEQUENCE)?;
        let mut k = k.reader()?;
        if k.expect(der::OID)?.oid()? != oid::PBKDF2 {
            return Err(Error::Unsupported("PBMAC1 derivation".into()));
        }
        let kp = k.expect(der::SEQUENCE)?;
        let mut kr = kp.reader()?;
        let ksalt = kr.expect(der::OCTET_STRING)?.octets()?;
        let kiter = kr.expect(der::INTEGER)?.small()?;
        let klen = kr.optional(der::INTEGER)?.map(|x| x.small()).transpose()?;
        let prf = match kr.optional(der::SEQUENCE)? {
            Some(a) => hmac_alg(a.reader()?.expect(der::OID)?.oid()?).ok_or_else(|| Error::Unsupported("PBMAC1 PRF".into()))?,
            None => Hash::Sha1,
        };
        let h = hmac_alg(scheme.reader()?.expect(der::OID)?.oid()?).ok_or_else(|| Error::Unsupported("PBMAC1 MAC".into()))?;
        let klen = klen.unwrap_or(h.len() as u64) as usize;
        let key = pbkdf2(prf, password.as_bytes(), &ksalt, kiter, klen)?;
        let _ = (&salt, iterations);
        eq(&hmac(h, &key, data), expected)
    } else {
        let h = Hash::from_oid(o).ok_or_else(|| Error::Unsupported("MAC of the .p12 file".into()))?;
        let try_with = |pw: &[u8]| -> Result<bool, Error> {
            let key = kdf(h, pw, &salt, 3, iterations, h.len())?;
            Ok(eq(&hmac(h, &key, data), expected))
        };
        // An empty password is, for some programs, no password at all (no two zero bytes).
        try_with(&bmp(password))? || password.is_empty() && try_with(&[])?
    };
    if ok {
        Ok(())
    } else {
        Err(Error::WrongPassword)
    }
}

/// Comparison that takes the same time wherever the first difference is.
fn eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The content of a ContentInfo of type data.
fn data<'a>(ci: &Tlv<'a>) -> Result<std::borrow::Cow<'a, [u8]>, Error> {
    let mut r = ci.reader()?;
    if r.expect(der::OID)?.oid()? != oid::DATA {
        return Err(Error::Unsupported("PKCS#12 file signed with a public key".into()));
    }
    let c = r.expect(der::ctx(0))?;
    c.reader()?.read()?.octets()
}

struct Found {
    keys: Vec<(Zeroizing<Vec<u8>>, Option<Vec<u8>>)>,
    certs: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    bags: usize,
}

fn bags(b: &[u8], password: &str, found: &mut Found, depth: usize) -> Result<(), Error> {
    let top = Reader::new(b).expect(der::SEQUENCE)?;
    let mut r = top.reader()?;
    while !r.is_empty() {
        found.bags += 1;
        if found.bags > MAX_BAGS || depth > 4 {
            return Err(bad("too many bags"));
        }
        let bag = r.expect(der::SEQUENCE)?;
        let mut g = bag.reader()?;
        let id = g.expect(der::OID)?.oid()?;
        let value = g.expect(der::ctx(0))?;
        let value = value.reader()?.read()?;
        let mut key_id = None;
        if let Some(attrs) = g.optional(der::SET)? {
            let mut a = attrs.reader()?;
            while !a.is_empty() {
                let at = a.expect(der::SEQUENCE)?;
                let mut at = at.reader()?;
                let o = at.expect(der::OID)?.oid()?;
                let vals = at.expect(der::SET)?;
                if o == oid::LOCAL_KEY_ID {
                    key_id = Some(vals.reader()?.read()?.octets()?.into_owned());
                }
            }
        }
        match id {
            oid::KEY_BAG => found.keys.push((Zeroizing::new(value.raw.to_vec()), key_id)),
            oid::SHROUDED_KEY_BAG => {
                let mut e = value.reader()?;
                let alg = e.expect(der::SEQUENCE)?;
                let enc = e.read()?.octets()?;
                found.keys.push((decrypt(&alg, password, &enc)?, key_id));
            }
            oid::CERT_BAG => {
                let mut c = value.reader()?;
                if c.expect(der::OID)?.oid()? == oid::X509_CERTIFICATE {
                    let v = c.expect(der::ctx(0))?;
                    found.certs.push((v.reader()?.read()?.octets()?.into_owned(), key_id));
                }
            }
            oid::SAFE_CONTENTS_BAG => bags(value.raw, password, found, depth + 1)?,
            // CRLs, secrets and the like: nothing to sign with.
            _ => {}
        }
    }
    Ok(())
}

/// Opens a .p12 file with its password.
pub fn open(b: &[u8], password: &str) -> Result<Identity, Error> {
    BUDGET.with(|x| x.set(MAX_TOTAL_ITERATIONS));
    let r = open_inner(b, password);
    BUDGET.with(|x| x.set(0));
    r
}

fn open_inner(b: &[u8], password: &str) -> Result<Identity, Error> {
    if b.len() > MAX_FILE {
        return Err(bad("too large"));
    }
    let pfx = Reader::new(b).expect(der::SEQUENCE).map_err(|_| Error::Malformed("not a PKCS#12 file".into()))?;
    let mut r = pfx.reader()?;
    if r.expect(der::INTEGER)?.small()? != 3 {
        return Err(Error::Unsupported("version of the PKCS#12 file".into()));
    }
    let auth = r.expect(der::SEQUENCE)?;
    let content = data(&auth)?;
    match r.optional(der::SEQUENCE)? {
        Some(mac) => check_mac(&mac, password, &content)?,
        // Without a MAC, a wrong password shows when the bags do not decrypt.
        None => {}
    }
    let mut found = Found { keys: vec![], certs: vec![], bags: 0 };
    let list = Reader::new(&content).expect(der::SEQUENCE)?;
    let mut l = list.reader()?;
    while !l.is_empty() {
        let ci = l.expect(der::SEQUENCE)?;
        let mut c = ci.reader()?;
        let kind = c.expect(der::OID)?.oid()?;
        match kind {
            oid::DATA => {
                let d = data(&ci)?;
                bags(&d, password, &mut found, 0)?;
            }
            oid::ENCRYPTED_DATA => {
                let e = c.expect(der::ctx(0))?;
                let ed = e.reader()?.expect(der::SEQUENCE)?;
                let mut ed = ed.reader()?;
                ed.expect(der::INTEGER)?;
                let eci = ed.expect(der::SEQUENCE)?;
                let mut eci = eci.reader()?;
                eci.expect(der::OID)?;
                let alg = eci.expect(der::SEQUENCE)?;
                let enc = eci.read()?;
                // [0] IMPLICIT OCTET STRING: primitive or, in BER, constructed.
                let enc = match enc.tag {
                    0x80 => std::borrow::Cow::Borrowed(enc.value),
                    0xA0 => {
                        let mut out = vec![];
                        let mut p = enc.reader()?;
                        while !p.is_empty() {
                            out.extend_from_slice(&p.read()?.octets()?);
                        }
                        out.into()
                    }
                    _ => return Err(bad("encrypted content")),
                };
                let plain = decrypt(&alg, password, &enc)?;
                bags(&plain, password, &mut found, 0)?;
            }
            _ => return Err(Error::Unsupported("content of the PKCS#12 file".into())),
        }
    }
    let certs: Vec<(Certificate, Option<Vec<u8>>)> = found.certs.into_iter().filter_map(|(d, id)| Certificate::from_der(&d).ok().map(|c| (c, id))).collect();
    let mut last = Err(Error::Unsupported("the file has no private key".into()));
    for (k, id) in &found.keys {
        let key = match PrivateKey::from_pkcs8(k) {
            Ok(k) => k,
            Err(e) => {
                last = Err(e);
                continue;
            }
        };
        let public = key.public();
        // The certificate of the key: the one with its public key (the local key id helps when
        // there are several).
        let pick = certs.iter().position(|(c, cid)| c.key == public && (id.is_none() || cid.is_none() || cid == id)).or_else(|| certs.iter().position(|(c, _)| c.key == public));
        if let Some(i) = pick {
            let cert = certs[i].0.clone();
            let chain = certs.into_iter().enumerate().filter(|(j, _)| *j != i).map(|(_, c)| c.0).collect();
            return Ok(Identity { key, cert, chain });
        }
        last = Err(Error::Unsupported("the file has no certificate for its key".into()));
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(n: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn opens_every_kind_of_export() {
        for f in ["user-aes.p12", "user-legacy.p12", "user-3des-rc2.p12", "user-pbmac1.p12"] {
            let id = open(&data(f), "prueba").unwrap_or_else(|e| panic!("{f}: {e:?}"));
            assert_eq!(id.cert.subject.display(), "FICTICIO PRUEBA - 00000000T", "{f}");
            assert!(matches!(id.key, PrivateKey::Rsa(_)));
            assert_eq!(open(&data(f), "otra").err(), Some(Error::WrongPassword), "{f}");
        }
        assert_eq!(open(&data("user-aes.p12"), "prueba").unwrap().chain.len(), 1);
        let ec = open(&data("ec.p12"), "prueba").unwrap();
        assert!(matches!(ec.key, PrivateKey::P256(_)));
    }

    #[test]
    fn the_key_signs_for_its_certificate() {
        for f in ["user-aes.p12", "ec.p12"] {
            let id = open(&data(f), "prueba").unwrap();
            let s = id.key.scheme();
            let d = s.hash().digest(b"hola");
            let sig = id.key.sign(&d, false).unwrap();
            assert!(id.cert.key.verify(s, &d, &sig, false));
            assert!(!id.cert.key.verify(s, &s.hash().digest(b"adios"), &sig, false));
        }
    }

    #[test]
    fn kdf_vectors() {
        // From the test vectors of OpenSSL / BouncyCastle for PKCS#12 (password "smeg").
        let salt = [0x0a, 0x58, 0xCF, 0x64, 0x53, 0x0D, 0x82, 0x3F];
        BUDGET.with(|x| x.set(2));
        let k = kdf(Hash::Sha1, &bmp("smeg"), &salt, 1, 1, 24).unwrap();
        assert_eq!(k[..], [0x8A, 0xAA, 0xE6, 0x29, 0x7B, 0x6C, 0xB0, 0x46, 0x42, 0xAB, 0x5B, 0x07, 0x78, 0x51, 0x28, 0x4E, 0xB7, 0x12, 0x8F, 0x1A, 0x2A, 0x7F, 0xBC, 0xA3]);
        let iv = kdf(Hash::Sha1, &bmp("smeg"), &salt, 2, 1, 8).unwrap();
        assert_eq!(iv[..], [0x79, 0x99, 0x3D, 0xFE, 0x04, 0x8D, 0x3B, 0x76]);
    }

    #[test]
    fn a_file_has_a_ceiling_of_work() {
        BUDGET.with(|x| x.set(MAX_TOTAL_ITERATIONS));
        assert!(spend(MAX_ITERATIONS + 1).is_err() && spend(0).is_err());
        for _ in 0..4 {
            spend(MAX_ITERATIONS).unwrap();
        }
        assert!(spend(1).is_err());
        // And each open starts again.
        assert!(open(&data("user-aes.p12"), "prueba").is_ok());
    }

    #[test]
    fn broken_files_never_panic() {
        let b = data("user-legacy.p12");
        for cut in (0..b.len()).step_by(97) {
            let _ = open(&b[..cut], "prueba");
        }
        for i in (0..b.len()).step_by(13) {
            let mut c = b.clone();
            c[i] ^= 0x55;
            let _ = open(&c, "prueba");
        }
        assert!(open(b"not a p12", "x").is_err());
    }
}

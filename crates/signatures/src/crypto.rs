//! Digests, signature checks (RSA PKCS#1 v1.5 and PSS, ECDSA P-256 and P-384) and RSA or ECDSA
//! signing, over the RustCrypto crates.
use crate::der::{self, Reader, Tlv};
use crate::{oid, Error};
use digest::Digest;
use rsa::{BoxedUint, Pkcs1v15Sign};

/// Largest RSA modulus accepted, in bits.
const MAX_RSA_BITS: usize = 8192;
/// Smallest one: anything shorter is broken today.
const MIN_RSA_BITS: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hash {
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn len(self) -> usize {
        match self {
            Hash::Sha1 => 20,
            Hash::Sha224 => 28,
            Hash::Sha256 => 32,
            Hash::Sha384 => 48,
            Hash::Sha512 => 64,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Hash::Sha1 => "SHA1",
            Hash::Sha224 => "SHA224",
            Hash::Sha256 => "SHA256",
            Hash::Sha384 => "SHA384",
            Hash::Sha512 => "SHA512",
        }
    }
    pub fn hasher(self) -> Hasher {
        Hasher(match self {
            Hash::Sha1 => H::Sha1(sha1::Sha1::new()),
            Hash::Sha224 => H::Sha224(sha2::Sha224::new()),
            Hash::Sha256 => H::Sha256(sha2::Sha256::new()),
            Hash::Sha384 => H::Sha384(sha2::Sha384::new()),
            Hash::Sha512 => H::Sha512(sha2::Sha512::new()),
        })
    }
    pub fn digest(self, b: &[u8]) -> Vec<u8> {
        let mut h = self.hasher();
        h.update(b);
        h.finish()
    }
    /// The algorithm of a `DigestMethod` of XML-DSig (RFC 6931).
    pub fn from_uri(u: &str) -> Option<Hash> {
        Some(match u {
            "http://www.w3.org/2000/09/xmldsig#sha1" => Hash::Sha1,
            "http://www.w3.org/2001/04/xmldsig-more#sha224" => Hash::Sha224,
            "http://www.w3.org/2001/04/xmlenc#sha256" => Hash::Sha256,
            "http://www.w3.org/2001/04/xmldsig-more#sha384" => Hash::Sha384,
            "http://www.w3.org/2001/04/xmlenc#sha512" => Hash::Sha512,
            _ => return None,
        })
    }
    pub fn uri(self) -> &'static str {
        match self {
            Hash::Sha1 => "http://www.w3.org/2000/09/xmldsig#sha1",
            Hash::Sha224 => "http://www.w3.org/2001/04/xmldsig-more#sha224",
            Hash::Sha256 => "http://www.w3.org/2001/04/xmlenc#sha256",
            Hash::Sha384 => "http://www.w3.org/2001/04/xmldsig-more#sha384",
            Hash::Sha512 => "http://www.w3.org/2001/04/xmlenc#sha512",
        }
    }
    pub fn from_oid(o: &[u8]) -> Option<Hash> {
        Some(match o {
            oid::SHA1 => Hash::Sha1,
            oid::SHA224 => Hash::Sha224,
            oid::SHA256 => Hash::Sha256,
            oid::SHA384 => Hash::Sha384,
            oid::SHA512 => Hash::Sha512,
            _ => return None,
        })
    }
    pub fn oid(self) -> &'static [u8] {
        match self {
            Hash::Sha1 => oid::SHA1,
            Hash::Sha224 => oid::SHA224,
            Hash::Sha256 => oid::SHA256,
            Hash::Sha384 => oid::SHA384,
            Hash::Sha512 => oid::SHA512,
        }
    }
    /// The DigestInfo of PKCS#1 v1.5 before the hash itself.
    fn prefix(self) -> Vec<u8> {
        let alg = der::write::seq(&[&der::write::oid(self.oid()), &[der::NULL, 0]]);
        let mut info = der::write::seq(&[&alg, &der::write::tlv(der::OCTET_STRING, &vec![0; self.len()])]);
        info.truncate(info.len() - self.len());
        info
    }
}

enum H {
    Sha1(sha1::Sha1),
    Sha224(sha2::Sha224),
    Sha256(sha2::Sha256),
    Sha384(sha2::Sha384),
    Sha512(sha2::Sha512),
}

/// A digest being computed; also an `io::Write`, so a canonicalizer can write into it.
pub struct Hasher(H);

impl Hasher {
    pub fn update(&mut self, b: &[u8]) {
        match &mut self.0 {
            H::Sha1(h) => h.update(b),
            H::Sha224(h) => h.update(b),
            H::Sha256(h) => h.update(b),
            H::Sha384(h) => h.update(b),
            H::Sha512(h) => h.update(b),
        }
    }
    pub fn finish(self) -> Vec<u8> {
        match self.0 {
            H::Sha1(h) => h.finalize().to_vec(),
            H::Sha224(h) => h.finalize().to_vec(),
            H::Sha256(h) => h.finalize().to_vec(),
            H::Sha384(h) => h.finalize().to_vec(),
            H::Sha512(h) => h.finalize().to_vec(),
        }
    }
}

impl std::io::Write for Hasher {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.update(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// How a signature is made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheme {
    RsaPkcs1(Hash),
    /// RSASSA-PSS with MGF1 of the same hash and this salt length.
    RsaPss(Hash, usize),
    Ecdsa(Hash),
}

impl Scheme {
    pub fn hash(self) -> Hash {
        match self {
            Scheme::RsaPkcs1(h) | Scheme::RsaPss(h, _) | Scheme::Ecdsa(h) => h,
        }
    }
    /// The algorithm of a `SignatureMethod` of XML-DSig (RFC 6931).
    pub fn from_uri(u: &str) -> Option<Scheme> {
        let more = "http://www.w3.org/2001/04/xmldsig-more#";
        let more07 = "http://www.w3.org/2007/05/xmldsig-more#";
        Some(match u {
            "http://www.w3.org/2000/09/xmldsig#rsa-sha1" => Scheme::RsaPkcs1(Hash::Sha1),
            _ if u.starts_with(more) => match &u[more.len()..] {
                "rsa-sha224" => Scheme::RsaPkcs1(Hash::Sha224),
                "rsa-sha256" => Scheme::RsaPkcs1(Hash::Sha256),
                "rsa-sha384" => Scheme::RsaPkcs1(Hash::Sha384),
                "rsa-sha512" => Scheme::RsaPkcs1(Hash::Sha512),
                "ecdsa-sha1" => Scheme::Ecdsa(Hash::Sha1),
                "ecdsa-sha224" => Scheme::Ecdsa(Hash::Sha224),
                "ecdsa-sha256" => Scheme::Ecdsa(Hash::Sha256),
                "ecdsa-sha384" => Scheme::Ecdsa(Hash::Sha384),
                "ecdsa-sha512" => Scheme::Ecdsa(Hash::Sha512),
                _ => return None,
            },
            _ if u.starts_with(more07) => {
                let h = match &u[more07.len()..] {
                    "sha1-rsa-MGF1" => Hash::Sha1,
                    "sha224-rsa-MGF1" => Hash::Sha224,
                    "sha256-rsa-MGF1" => Hash::Sha256,
                    "sha384-rsa-MGF1" => Hash::Sha384,
                    "sha512-rsa-MGF1" => Hash::Sha512,
                    _ => return None,
                };
                Scheme::RsaPss(h, h.len())
            }
            _ => return None,
        })
    }
    pub fn uri(self) -> &'static str {
        match self {
            Scheme::RsaPkcs1(Hash::Sha1) => "http://www.w3.org/2000/09/xmldsig#rsa-sha1",
            Scheme::RsaPkcs1(Hash::Sha224) => "http://www.w3.org/2001/04/xmldsig-more#rsa-sha224",
            Scheme::RsaPkcs1(Hash::Sha256) => "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256",
            Scheme::RsaPkcs1(Hash::Sha384) => "http://www.w3.org/2001/04/xmldsig-more#rsa-sha384",
            Scheme::RsaPkcs1(Hash::Sha512) => "http://www.w3.org/2001/04/xmldsig-more#rsa-sha512",
            Scheme::Ecdsa(Hash::Sha1) => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha1",
            Scheme::Ecdsa(Hash::Sha224) => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha224",
            Scheme::Ecdsa(Hash::Sha256) => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256",
            Scheme::Ecdsa(Hash::Sha384) => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha384",
            Scheme::Ecdsa(Hash::Sha512) => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha512",
            Scheme::RsaPss(Hash::Sha1, _) => "http://www.w3.org/2007/05/xmldsig-more#sha1-rsa-MGF1",
            Scheme::RsaPss(Hash::Sha224, _) => "http://www.w3.org/2007/05/xmldsig-more#sha224-rsa-MGF1",
            Scheme::RsaPss(Hash::Sha256, _) => "http://www.w3.org/2007/05/xmldsig-more#sha256-rsa-MGF1",
            Scheme::RsaPss(Hash::Sha384, _) => "http://www.w3.org/2007/05/xmldsig-more#sha384-rsa-MGF1",
            Scheme::RsaPss(Hash::Sha512, _) => "http://www.w3.org/2007/05/xmldsig-more#sha512-rsa-MGF1",
        }
    }
    /// A signature AlgorithmIdentifier of X.509 or CMS.
    pub fn from_algorithm(t: &Tlv) -> Result<Scheme, Error> {
        let mut r = t.reader()?;
        let o = r.expect(der::OID)?.oid()?;
        Ok(match o {
            oid::SHA1_WITH_RSA => Scheme::RsaPkcs1(Hash::Sha1),
            oid::SHA224_WITH_RSA => Scheme::RsaPkcs1(Hash::Sha224),
            oid::SHA256_WITH_RSA => Scheme::RsaPkcs1(Hash::Sha256),
            oid::SHA384_WITH_RSA => Scheme::RsaPkcs1(Hash::Sha384),
            oid::SHA512_WITH_RSA => Scheme::RsaPkcs1(Hash::Sha512),
            oid::ECDSA_SHA1 => Scheme::Ecdsa(Hash::Sha1),
            oid::ECDSA_SHA256 => Scheme::Ecdsa(Hash::Sha256),
            oid::ECDSA_SHA384 => Scheme::Ecdsa(Hash::Sha384),
            oid::ECDSA_SHA512 => Scheme::Ecdsa(Hash::Sha512),
            oid::RSA_PSS => pss_params(&r.read()?)?,
            _ => return Err(Error::Unsupported("signature algorithm of a certificate".into())),
        })
    }
}

/// RSASSA-PSS-params (RFC 4055): only MGF1 with the same hash and the usual trailer.
fn pss_params(t: &Tlv) -> Result<Scheme, Error> {
    let mut r = t.reader()?;
    let mut hash = Hash::Sha1;
    let mut salt = 20;
    if let Some(h) = r.optional(der::ctx(0))? {
        let a = h.reader()?.expect(der::SEQUENCE)?;
        hash = Hash::from_oid(a.reader()?.expect(der::OID)?.oid()?).ok_or_else(|| Error::Unsupported("PSS hash".into()))?;
    }
    let mut mgf_hash = Hash::Sha1;
    if let Some(m) = r.optional(der::ctx(1))? {
        let a = m.reader()?.expect(der::SEQUENCE)?;
        let mut a = a.reader()?;
        if a.expect(der::OID)?.oid()? != oid::MGF1 {
            return Err(Error::Unsupported("PSS mask".into()));
        }
        let inner = a.expect(der::SEQUENCE)?;
        mgf_hash = Hash::from_oid(inner.reader()?.expect(der::OID)?.oid()?).ok_or_else(|| Error::Unsupported("PSS mask hash".into()))?;
    }
    if let Some(s) = r.optional(der::ctx(2))? {
        salt = s.reader()?.expect(der::INTEGER)?.small()? as usize;
    }
    if let Some(t) = r.optional(der::ctx(3))? {
        if t.reader()?.expect(der::INTEGER)?.small()? != 1 {
            return Err(Error::Unsupported("PSS trailer".into()));
        }
    }
    if mgf_hash != hash || salt > 512 {
        return Err(Error::Unsupported("PSS parameters".into()));
    }
    Ok(Scheme::RsaPss(hash, salt))
}

/// A public key, from a certificate.
#[derive(Clone, Debug)]
pub enum PublicKey {
    Rsa(rsa::PublicKey),
    P256(p256::ecdsa::VerifyingKey),
    P384(p384::ecdsa::VerifyingKey),
}

impl PartialEq for PublicKey {
    fn eq(&self, o: &PublicKey) -> bool {
        match (self, o) {
            (PublicKey::Rsa(a), PublicKey::Rsa(b)) => a == b,
            (PublicKey::P256(a), PublicKey::P256(b)) => a == b,
            (PublicKey::P384(a), PublicKey::P384(b)) => a == b,
            _ => false,
        }
    }
}

fn uint(b: &[u8]) -> BoxedUint {
    BoxedUint::from_be_slice_vartime(b)
}

impl PublicKey {
    /// From a SubjectPublicKeyInfo.
    pub fn from_spki(t: &Tlv) -> Result<PublicKey, Error> {
        let mut r = t.reader()?;
        let alg = r.expect(der::SEQUENCE)?;
        let key = r.expect(der::BIT_STRING)?.bits()?;
        let mut a = alg.reader()?;
        match a.expect(der::OID)?.oid()? {
            oid::RSA_ENCRYPTION | oid::RSA_PSS => {
                let k = Reader::new(key).expect(der::SEQUENCE)?;
                let mut k = k.reader()?;
                let n = k.expect(der::INTEGER)?.unsigned()?;
                let e = k.expect(der::INTEGER)?.unsigned()?;
                rsa_public(n, e).map(PublicKey::Rsa)
            }
            oid::EC_PUBLIC_KEY => {
                let curve = a.expect(der::OID)?.oid()?;
                let bad = |_| Error::Malformed("EC public key".into());
                match curve {
                    oid::P256 => p256::ecdsa::VerifyingKey::from_sec1_bytes(key).map(PublicKey::P256).map_err(bad),
                    oid::P384 => p384::ecdsa::VerifyingKey::from_sec1_bytes(key).map(PublicKey::P384).map_err(bad),
                    _ => Err(Error::Unsupported("elliptic curve".into())),
                }
            }
            _ => Err(Error::Unsupported("public key algorithm".into())),
        }
    }
    /// Checks a signature over a digest computed with `scheme`'s hash. ECDSA signatures are
    /// `r || s` in XML-DSig and DER in X.509 and CMS (`der`).
    pub fn verify(&self, scheme: Scheme, digest: &[u8], sig: &[u8], der_ecdsa: bool) -> bool {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;
        if digest.len() != scheme.hash().len() {
            return false;
        }
        match (self, scheme) {
            (PublicKey::Rsa(k), Scheme::RsaPkcs1(h)) => {
                let pad = Pkcs1v15Sign { hash_len: Some(h.len()), prefix: h.prefix().into_boxed_slice() };
                k.verify(pad, digest, sig).is_ok()
            }
            (PublicKey::Rsa(k), Scheme::RsaPss(h, salt)) => {
                let r = match h {
                    Hash::Sha1 => k.verify(rsa::pss::Pss::<sha1::Sha1>::new_with_salt(salt), digest, sig),
                    Hash::Sha224 => k.verify(rsa::pss::Pss::<sha2::Sha224>::new_with_salt(salt), digest, sig),
                    Hash::Sha256 => k.verify(rsa::pss::Pss::<sha2::Sha256>::new_with_salt(salt), digest, sig),
                    Hash::Sha384 => k.verify(rsa::pss::Pss::<sha2::Sha384>::new_with_salt(salt), digest, sig),
                    Hash::Sha512 => k.verify(rsa::pss::Pss::<sha2::Sha512>::new_with_salt(salt), digest, sig),
                };
                r.is_ok()
            }
            (PublicKey::P256(k), Scheme::Ecdsa(_)) => {
                let s = if der_ecdsa { p256::ecdsa::Signature::from_der(sig) } else { p256::ecdsa::Signature::from_slice(sig) };
                s.is_ok_and(|s| k.verify_prehash(digest, &s).is_ok())
            }
            (PublicKey::P384(k), Scheme::Ecdsa(_)) => {
                let s = if der_ecdsa { p384::ecdsa::Signature::from_der(sig) } else { p384::ecdsa::Signature::from_slice(sig) };
                s.is_ok_and(|s| k.verify_prehash(digest, &s).is_ok())
            }
            _ => false,
        }
    }
    /// Size of the key in bits, to show.
    pub fn bits(&self) -> usize {
        use rsa::traits::PublicKeyParts;
        match self {
            PublicKey::Rsa(k) => k.n().bit_width() as usize,
            PublicKey::P256(_) => 256,
            PublicKey::P384(_) => 384,
        }
    }
    pub fn kind(&self) -> &'static str {
        match self {
            PublicKey::Rsa(_) => "RSA",
            PublicKey::P256(_) => "ECDSA P-256",
            PublicKey::P384(_) => "ECDSA P-384",
        }
    }
}

fn rsa_public(n: &[u8], e: &[u8]) -> Result<rsa::PublicKey, Error> {
    let bits = n.len() * 8;
    if !(MIN_RSA_BITS - 8..=MAX_RSA_BITS).contains(&bits) || e.len() > 8 {
        return Err(Error::Unsupported("size of the RSA key".into()));
    }
    rsa::PublicKey::new_with_size_limits(uint(n), uint(e), MIN_RSA_BITS..=MAX_RSA_BITS).map_err(|_| Error::Malformed("RSA key".into()))
}

/// A private key, read from a PKCS#12 file. Wiped from memory when dropped.
pub enum PrivateKey {
    Rsa(Box<rsa::PrivateKey>),
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}

impl std::fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("PrivateKey(…)")
    }
}

impl PrivateKey {
    /// From a PrivateKeyInfo (PKCS#8).
    pub fn from_pkcs8(b: &[u8]) -> Result<PrivateKey, Error> {
        let t = Reader::new(b).expect(der::SEQUENCE)?;
        let mut r = t.reader()?;
        r.expect(der::INTEGER)?;
        let alg = r.expect(der::SEQUENCE)?;
        let key = r.expect(der::OCTET_STRING)?.value;
        let mut a = alg.reader()?;
        let bad = || Error::Malformed("private key".into());
        match a.expect(der::OID)?.oid()? {
            oid::RSA_ENCRYPTION => {
                let k = Reader::new(key).expect(der::SEQUENCE)?;
                let mut k = k.reader()?;
                if k.expect(der::INTEGER)?.small()? != 0 {
                    return Err(Error::Unsupported("RSA key with more than two primes".into()));
                }
                let mut v = vec![];
                for _ in 0..5 {
                    v.push(k.expect(der::INTEGER)?.unsigned()?);
                }
                let (n, e) = (v[0], v[1]);
                rsa_public(n, e)?;
                let key = rsa::PrivateKey::from_components(uint(n), uint(e), uint(v[2]), vec![uint(v[3]), uint(v[4])]).map_err(|_| bad())?;
                Ok(PrivateKey::Rsa(Box::new(key)))
            }
            oid::EC_PUBLIC_KEY => {
                let curve = a.expect(der::OID)?.oid()?;
                let k = Reader::new(key).expect(der::SEQUENCE)?;
                let mut k = k.reader()?;
                k.expect(der::INTEGER)?;
                let d = k.expect(der::OCTET_STRING)?.value;
                match curve {
                    oid::P256 => p256::ecdsa::SigningKey::from_slice(d).map(PrivateKey::P256).map_err(|_| bad()),
                    oid::P384 => p384::ecdsa::SigningKey::from_slice(d).map(PrivateKey::P384).map_err(|_| bad()),
                    _ => Err(Error::Unsupported("elliptic curve".into())),
                }
            }
            _ => Err(Error::Unsupported("private key algorithm".into())),
        }
    }
    pub fn public(&self) -> PublicKey {
        match self {
            PrivateKey::Rsa(k) => PublicKey::Rsa(k.to_public_key()),
            PrivateKey::P256(k) => PublicKey::P256(*k.verifying_key()),
            PrivateKey::P384(k) => PublicKey::P384(*k.verifying_key()),
        }
    }
    /// The scheme this key signs with.
    pub fn scheme(&self) -> Scheme {
        match self {
            PrivateKey::Rsa(_) => Scheme::RsaPkcs1(Hash::Sha256),
            PrivateKey::P256(_) => Scheme::Ecdsa(Hash::Sha256),
            PrivateKey::P384(_) => Scheme::Ecdsa(Hash::Sha384),
        }
    }
    /// Signs a digest made with the hash of `scheme()`. ECDSA signatures come as `r || s`, or as
    /// DER if `der_ecdsa`.
    pub fn sign(&self, digest: &[u8], der_ecdsa: bool) -> Result<Vec<u8>, Error> {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        fn failed<E>(_: E) -> Error {
            Error::Malformed("the key could not sign".into())
        }
        match self {
            PrivateKey::Rsa(k) => {
                let h = Hash::Sha256;
                let pad = Pkcs1v15Sign { hash_len: Some(h.len()), prefix: h.prefix().into_boxed_slice() };
                // With the system's random numbers for blinding (the `getrandom` feature of rsa).
                k.sign(pad, digest).map_err(failed)
            }
            PrivateKey::P256(k) => {
                let s: p256::ecdsa::Signature = k.sign_prehash(digest).map_err(failed)?;
                Ok(if der_ecdsa { s.to_der().as_bytes().to_vec() } else { s.to_bytes().to_vec() })
            }
            PrivateKey::P384(k) => {
                let s: p384::ecdsa::Signature = k.sign_prehash(digest).map_err(failed)?;
                Ok(if der_ecdsa { s.to_der().as_bytes().to_vec() } else { s.to_bytes().to_vec() })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_are_those_of_pkcs1() {
        // RFC 8017, 9.2 note 1.
        assert_eq!(Hash::Sha256.prefix(), [0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20]);
        assert_eq!(Hash::Sha1.prefix(), [0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14]);
    }

    #[test]
    fn uris_go_both_ways() {
        for h in [Hash::Sha1, Hash::Sha224, Hash::Sha256, Hash::Sha384, Hash::Sha512] {
            assert_eq!(Hash::from_uri(h.uri()), Some(h));
            for s in [Scheme::RsaPkcs1(h), Scheme::Ecdsa(h), Scheme::RsaPss(h, h.len())] {
                assert_eq!(Scheme::from_uri(s.uri()), Some(s));
            }
        }
        assert_eq!(Scheme::from_uri("http://www.w3.org/2000/09/xmldsig#hmac-sha1"), None);
    }
}

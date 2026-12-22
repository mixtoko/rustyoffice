//! CMS SignedData (RFC 5652) as PDF signatures use it: one signer, the content outside
//! (detached) or a digest inside (`adbe.pkcs7.sha1`), signed attributes, and the
//! certificates of the signer. Reading checks; writing makes what PAdES calls CAdES-BES.
use ooxml::light_sort::LightSort as _;
use crate::crypto::{Hash, Scheme};
use crate::der::{self, write, Reader, Tlv};
use crate::pkcs12::Identity;
use crate::x509::{self, Certificate};
use crate::{oid, Error};

/// Largest SignedData read.
pub const MAX_SIZE: usize = 1 << 20;
/// Certificates kept from one SignedData.
pub const MAX_CERTS: usize = 16;
/// Signed attributes read.
const MAX_ATTRS: usize = 64;

fn bad(w: &str) -> Error {
    Error::Malformed(format!("CMS: {w}"))
}

enum Sid {
    IssuerSerial(Vec<u8>, Vec<u8>),
    KeyId,
}

/// A parsed SignedData with its only signer.
pub struct SignedData {
    /// The digest algorithm of the signer: what the content is hashed with.
    pub hash: Hash,
    /// The encapsulated content, if it is there (the digest of `adbe.pkcs7.sha1`).
    pub content: Option<Vec<u8>>,
    pub certs: Vec<Certificate>,
    sid: Sid,
    /// The signed attributes, as they were encoded (`[0]` tag included).
    attrs: Option<Vec<u8>>,
    sig_alg: Vec<u8>,
    signature: Vec<u8>,
}

/// What the check of a SignedData came to.
#[derive(Debug, Default)]
pub struct Outcome {
    /// The certificate whose key made the signature.
    pub signer: Option<Certificate>,
    /// The signature value is right over the signed attributes (or the digest).
    pub value_ok: bool,
    /// The digest of the content is the one signed.
    pub digest_ok: bool,
    /// signingTime, if signed.
    pub time: Option<i64>,
    /// SHA-1 or a short RSA key.
    pub weak: bool,
    /// What is wrong with the structure, in English: never valid.
    pub problem: Option<String>,
    /// Something this code does not implement.
    pub unsupported: Option<String>,
}

fn algorithm_hash(t: &Tlv) -> Result<Hash, Error> {
    let mut r = t.reader()?;
    Hash::from_oid(r.expect(der::OID)?.oid()?).ok_or_else(|| Error::Unsupported("digest algorithm".into()))
}

impl SignedData {
    /// A ContentInfo with a SignedData; trailing zeros (the padding of `/Contents`) are allowed.
    pub fn parse(b: &[u8]) -> Result<SignedData, Error> {
        if b.len() > MAX_SIZE {
            return Err(bad("too large"));
        }
        let mut top = Reader::new(b);
        let ci = top.expect(der::SEQUENCE)?;
        if !top.rest().iter().all(|&c| c == 0) {
            return Err(bad("trailing data"));
        }
        let mut r = ci.reader()?;
        if r.expect(der::OID)?.oid()? != oid::SIGNED_DATA {
            return Err(bad("not a SignedData"));
        }
        let sd = r.expect(der::ctx(0))?.reader()?.expect(der::SEQUENCE)?;
        let mut s = sd.reader()?;
        s.expect(der::INTEGER)?;
        s.expect(der::SET)?;
        let eci = s.expect(der::SEQUENCE)?;
        let mut e = eci.reader()?;
        if e.expect(der::OID)?.oid()? != oid::DATA {
            return Err(Error::Unsupported("content that is not data".into()));
        }
        let content = match e.optional(der::ctx(0))? {
            Some(c) => Some(c.reader()?.read()?.octets()?.into_owned()),
            None => None,
        };
        let mut certs = vec![];
        if let Some(c) = s.optional(der::ctx(0))? {
            let mut c = c.reader()?;
            while !c.is_empty() {
                let t = c.read()?;
                // Other kinds of certificates ([1] to [3]) are of no use here.
                if t.tag == der::SEQUENCE && certs.len() < MAX_CERTS {
                    if let Ok(x) = Certificate::from_der(t.raw) {
                        certs.push(x);
                    }
                }
            }
        }
        s.optional(der::ctx(1))?;
        let infos = s.expect(der::SET)?;
        let mut infos = infos.reader()?;
        let si = infos.expect(der::SEQUENCE)?;
        if !infos.is_empty() {
            return Err(Error::Unsupported("more than one signer".into()));
        }
        let mut i = si.reader()?;
        i.expect(der::INTEGER)?;
        let sid = match i.peek_tag() {
            Some(der::SEQUENCE) => {
                let x = i.read()?;
                let mut x = x.reader()?;
                let issuer = x.expect(der::SEQUENCE)?.raw.to_vec();
                let serial = x.expect(der::INTEGER)?.value.to_vec();
                Sid::IssuerSerial(issuer, serial)
            }
            Some(t) if t == der::ctx_prim(0) => {
                i.read()?;
                Sid::KeyId
            }
            _ => return Err(bad("signer identifier")),
        };
        let hash = algorithm_hash(&i.expect(der::SEQUENCE)?)?;
        let attrs = i.optional(der::ctx(0))?.map(|a| a.raw.to_vec());
        let sig_alg = i.expect(der::SEQUENCE)?.raw.to_vec();
        let signature = i.expect(der::OCTET_STRING)?.octets()?.into_owned();
        Ok(SignedData { hash, content, certs, sid, attrs, sig_alg, signature })
    }

    /// How the signature was made: its algorithm, which must agree with the digest one.
    fn scheme(&self) -> Result<Scheme, Error> {
        let t = Reader::new(&self.sig_alg).expect(der::SEQUENCE)?;
        let o = t.reader()?.expect(der::OID)?.oid()?;
        let s = match o {
            oid::RSA_ENCRYPTION => Scheme::RsaPkcs1(self.hash),
            oid::EC_PUBLIC_KEY => Scheme::Ecdsa(self.hash),
            _ => Scheme::from_algorithm(&t)?,
        };
        if s.hash() != self.hash {
            return Err(bad("the signature and the digest use different hashes"));
        }
        Ok(s)
    }

    /// Checks the signature, `digest` being the digest (with `self.hash`) of the content.
    pub fn check(&self, digest: &[u8]) -> Outcome {
        let mut o = Outcome { weak: self.hash == Hash::Sha1, ..Default::default() };
        let scheme = match self.scheme() {
            Ok(s) => s,
            Err(Error::Unsupported(w)) => {
                o.unsupported = Some(w);
                return o;
            }
            Err(e) => {
                o.problem = Some(e.to_string());
                return o;
            }
        };
        // What the key signed: the signed attributes as a SET, or the digest itself.
        let signed = match &self.attrs {
            Some(a) => {
                let mut s = a.clone();
                s[0] = der::SET;
                self.hash.digest(&s)
            }
            None => digest.to_vec(),
        };
        let ecdsa = matches!(scheme, Scheme::Ecdsa(_));
        let candidates: Vec<&Certificate> = match &self.sid {
            Sid::IssuerSerial(issuer, serial) => self.certs.iter().filter(|c| &c.issuer.der == issuer && &c.serial == serial).collect(),
            Sid::KeyId => self.certs.iter().collect(),
        };
        o.signer = candidates.iter().find(|c| c.key.verify(scheme, &signed, &self.signature, ecdsa)).map(|c| (*c).clone());
        o.value_ok = o.signer.is_some();
        if o.signer.is_none() {
            o.signer = candidates.first().map(|c| (*c).clone());
        }
        if o.signer.as_ref().is_some_and(|c| x509::weak_key(&c.key)) {
            o.weak = true;
        }
        let Some(a) = &self.attrs else {
            o.digest_ok = o.value_ok;
            return o;
        };
        if let Err(e) = self.attributes(a, digest, &mut o) {
            o.problem = Some(e.to_string());
        }
        o
    }

    fn attributes(&self, a: &[u8], digest: &[u8], o: &mut Outcome) -> Result<(), Error> {
        let t = Reader::new(a).read()?;
        let mut r = t.reader()?;
        let mut seen: Vec<Vec<u8>> = vec![];
        let (mut content_type, mut message) = (false, false);
        while !r.is_empty() {
            let at = r.expect(der::SEQUENCE)?;
            let mut x = at.reader()?;
            let id = x.expect(der::OID)?.oid()?.to_vec();
            if seen.contains(&id) {
                return Err(bad("an attribute is there twice"));
            }
            if seen.len() >= MAX_ATTRS {
                return Err(bad("too many attributes"));
            }
            seen.push(id.clone());
            let values = x.expect(der::SET)?;
            let mut v = values.reader()?;
            let first = v.read()?;
            let single = v.is_empty();
            match id.as_slice() {
                oid::CONTENT_TYPE => {
                    if !single || first.oid()? != oid::DATA {
                        return Err(bad("content type"));
                    }
                    content_type = true;
                }
                oid::MESSAGE_DIGEST => {
                    if !single {
                        return Err(bad("message digest"));
                    }
                    o.digest_ok = *first.octets()? == *digest;
                    message = true;
                }
                oid::SIGNING_TIME => o.time = x509::time(&first).ok(),
                oid::SIGNING_CERT_V2 | oid::SIGNING_CERT => {
                    let v2 = id.as_slice() == oid::SIGNING_CERT_V2;
                    if let Some(s) = &o.signer {
                        if !names_the_signer(&first, s, v2)? {
                            return Err(bad("the signing certificate attribute names another certificate"));
                        }
                    }
                    if !v2 {
                        o.weak = true;
                    }
                }
                _ => {}
            }
        }
        if !content_type || !message {
            return Err(bad("signed attributes without content type or message digest"));
        }
        Ok(())
    }
}

/// Whether the first certificate of a SigningCertificate(V2) attribute is `signer`.
fn names_the_signer(t: &Tlv, signer: &Certificate, v2: bool) -> Result<bool, Error> {
    let mut r = t.reader()?;
    let certs = r.expect(der::SEQUENCE)?;
    let id = certs.reader()?.expect(der::SEQUENCE)?;
    let mut id = id.reader()?;
    let hash = if v2 && id.peek_tag() == Some(der::SEQUENCE) { algorithm_hash(&id.read()?)? } else if v2 { Hash::Sha256 } else { Hash::Sha1 };
    let want = id.expect(der::OCTET_STRING)?.octets()?.into_owned();
    Ok(signer.fingerprint(hash) == want)
}

fn attribute(id: &[u8], value: &[u8]) -> Vec<u8> {
    write::seq(&[&write::oid(id), &write::tlv(der::SET, value)])
}

fn time(t: i64) -> Vec<u8> {
    let (y, mo, d, h, mi, s) = crate::date::from_unix(t);
    if (1950..2050).contains(&y) {
        write::tlv(der::UTC_TIME, format!("{:02}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z", y % 100).as_bytes())
    } else {
        write::tlv(der::GENERALIZED_TIME, format!("{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z").as_bytes())
    }
}

/// A SignedData by `id` over content whose digest (with the hash of `id`'s key) is `digest`:
/// detached, with contentType, signingTime, messageDigest and signingCertificateV2 signed, and
/// the certificate of the signer and the rest of its chain.
pub fn sign(digest: &[u8], id: &Identity, now: i64) -> Result<Vec<u8>, Error> {
    let scheme = id.key.scheme();
    let h = scheme.hash();
    if digest.len() != h.len() {
        return Err(Error::Malformed("digest of the wrong length".into()));
    }
    let alg = write::seq(&[&write::oid(h.oid())]);
    let serial = write::tlv(der::INTEGER, &id.cert.serial);
    let issuer_serial = write::seq(&[&write::seq(&[&write::tlv(0xA4, &id.cert.issuer.der)]), &serial]);
    let cert_id = write::seq(&[&write::tlv(der::OCTET_STRING, &id.cert.fingerprint(Hash::Sha256)), &issuer_serial]);
    let mut attrs = [
        attribute(oid::CONTENT_TYPE, &write::oid(oid::DATA)),
        attribute(oid::SIGNING_TIME, &time(now)),
        attribute(oid::MESSAGE_DIGEST, &write::tlv(der::OCTET_STRING, digest)),
        attribute(oid::SIGNING_CERT_V2, &write::seq(&[&write::seq(&[&cert_id])])),
    ];
    // DER: the elements of a SET OF in the order of their encodings.
    attrs.light_sort();
    let attrs = attrs.concat();
    let value = id.key.sign(&h.digest(&write::tlv(der::SET, &attrs)), true)?;
    let sig_alg = match scheme {
        Scheme::Ecdsa(Hash::Sha384) => write::seq(&[&write::oid(oid::ECDSA_SHA384)]),
        Scheme::Ecdsa(_) => write::seq(&[&write::oid(oid::ECDSA_SHA256)]),
        _ => write::seq(&[&write::oid(oid::SHA256_WITH_RSA), &[der::NULL, 0]]),
    };
    let info = write::seq(&[&write::unsigned(&[1]), &write::seq(&[&id.cert.issuer.der, &serial]), &alg, &write::tlv(der::ctx(0), &attrs), &sig_alg, &write::tlv(der::OCTET_STRING, &value)]);
    let mut certs = id.cert.der.clone();
    for c in id.chain.iter().filter(|c| c.der != id.cert.der).take(MAX_CERTS - 1) {
        certs.extend_from_slice(&c.der);
    }
    let sd = write::seq(&[&write::unsigned(&[1]), &write::tlv(der::SET, &alg), &write::seq(&[&write::oid(oid::DATA)]), &write::tlv(der::ctx(0), &certs), &write::tlv(der::SET, &info)]);
    Ok(write::seq(&[&write::oid(oid::SIGNED_DATA), &write::tlv(der::ctx(0), &sd)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::identity;

    #[test]
    fn what_is_signed_checks_and_nothing_else_does() {
        for p12 in ["user-aes.p12", "ec.p12"] {
            let id = identity(p12);
            let h = id.key.scheme().hash();
            let d = h.digest(b"content");
            let now = crate::date::to_unix(2026, 12, 22, 10, 30, 0);
            let b = sign(&d, &id, now).unwrap();
            let sd = SignedData::parse(&b).unwrap();
            assert_eq!(sd.hash, h);
            let o = sd.check(&d);
            assert!(o.value_ok && o.digest_ok && o.problem.is_none() && !o.weak, "{o:?}");
            assert_eq!(o.time, Some(now));
            assert_eq!(o.signer.as_ref().map(|c| c.subject.display()), Some(id.cert.subject.display()));
            assert!(sd.content.is_none());
            // Other content: the value still checks, the digest does not.
            let o = sd.check(&h.digest(b"other"));
            assert!(o.value_ok && !o.digest_ok);
            // Padding zeros are fine; anything else after it is not.
            let mut p = b.clone();
            p.extend_from_slice(&[0; 100]);
            assert!(SignedData::parse(&p).is_ok());
            p.push(1);
            assert!(SignedData::parse(&p).is_err());
            // A changed signed attribute breaks the value.
            let mut x = b.clone();
            let i = x.windows(d.len()).position(|w| w == d).unwrap();
            x[i] ^= 1;
            let o = SignedData::parse(&x).unwrap().check(&d);
            assert!(!o.value_ok);
        }
    }

    #[test]
    fn another_certificate_named_is_a_problem() {
        let id = identity("user-aes.p12");
        let d = Hash::Sha256.digest(b"x");
        let b = sign(&d, &id, 0).unwrap();
        // The certificate hash of signingCertificateV2 changed (and so the value fails too).
        let fp = id.cert.fingerprint(Hash::Sha256);
        let mut x = b.clone();
        let i = x.windows(fp.len()).position(|w| w == fp).unwrap();
        x[i] ^= 1;
        let o = SignedData::parse(&x).unwrap().check(&d);
        assert!(o.problem.is_some() && !o.value_ok);
    }

    #[test]
    fn broken_input_never_panics() {
        let id = identity("ec.p12");
        let b = sign(&Hash::Sha256.digest(b"x"), &id, 0).unwrap();
        for n in 0..b.len() {
            let _ = SignedData::parse(&b[..n]).map(|s| s.check(&[0; 32]));
            let mut x = b.clone();
            x[n] ^= 0x55;
            let _ = SignedData::parse(&x).map(|s| s.check(&[0; 32]));
        }
    }
}

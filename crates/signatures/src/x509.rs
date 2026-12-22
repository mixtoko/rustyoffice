//! X.509 certificates (RFC 5280): what is needed to show who signed, and to check a chain.
use crate::crypto::{PublicKey, Scheme};
use crate::der::{self, Reader, Tlv};
use crate::{oid, Error};

/// Largest certificate accepted.
pub const MAX_CERT: usize = 64 << 10;

/// A distinguished name: its encoding, to compare, and its attributes, to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub der: Vec<u8>,
    /// (short name of the attribute, value), in the order of the encoding.
    pub parts: Vec<(String, String)>,
}

impl Name {
    /// The first value of an attribute (`"CN"`, `"O"`…).
    pub fn get(&self, k: &str) -> Option<&str> {
        self.parts.iter().find(|p| p.0 == k).map(|p| p.1.as_str())
    }
    /// What a person would call it: the common name, else the organization, else everything.
    pub fn display(&self) -> String {
        if let Some(c) = self.get("CN").or_else(|| self.get("O")).or_else(|| self.get("OU")) {
            return c.to_string();
        }
        self.rfc4514()
    }
    /// The string form of RFC 4514 (last attribute first), as XML-DSig writes issuer names.
    pub fn rfc4514(&self) -> String {
        let esc = |v: &str| {
            let mut s = String::new();
            for (i, c) in v.chars().enumerate() {
                if matches!(c, ',' | '+' | '"' | '\\' | '<' | '>' | ';' | '=') || (i == 0 && (c == '#' || c == ' ')) || (i + 1 == v.chars().count() && c == ' ') {
                    s.push('\\');
                }
                s.push(c);
            }
            s
        };
        self.parts.iter().rev().map(|(k, v)| format!("{k}={}", esc(v))).collect::<Vec<_>>().join(",")
    }
}

#[derive(Clone, Debug)]
pub struct Certificate {
    pub der: Vec<u8>,
    tbs: (usize, usize),
    pub serial: Vec<u8>,
    pub issuer: Name,
    pub subject: Name,
    /// Validity, in seconds since 1970 (UTC).
    pub not_before: i64,
    pub not_after: i64,
    pub key: PublicKey,
    scheme: Scheme,
    signature: Vec<u8>,
    /// Basic constraints: whether it is a CA, and its path length.
    pub ca: bool,
    pub path_len: Option<u64>,
    /// Key usage bits (bit 0 digitalSignature, 1 nonRepudiation, 5 keyCertSign), if present.
    pub key_usage: Option<u16>,
    /// It has a critical extension this code does not know.
    pub unknown_critical: bool,
    /// Extended key usage, the identifiers as DER content, if present.
    pub eku: Option<Vec<Vec<u8>>>,
    /// It has name constraints (which are not checked here).
    pub name_constraints: bool,
}

/// Extended key usages that allow signing documents: anyExtendedKeyUsage, emailProtection,
/// documentSigning (RFC 9336), Microsoft document signing and Adobe Authentic Documents.
const DOCUMENT_EKUS: &[&[u8]] = &[
    &[0x55, 0x1D, 0x25, 0x00],
    &[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x04],
    &[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x24],
    &[0x2B, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0A, 0x03, 0x0C],
    &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x2F, 0x01, 0x01, 0x05],
];
const EXT_KEY_USAGE: &[u8] = &[0x55, 0x1D, 0x25];
const NAME_CONSTRAINTS: &[u8] = &[0x55, 0x1D, 0x1E];
/// Key usage bit of certificate signing.
pub const KEY_CERT_SIGN: u16 = 1 << 5;

impl PartialEq for Certificate {
    fn eq(&self, o: &Certificate) -> bool {
        self.der == o.der
    }
}

fn bad(w: &str) -> Error {
    Error::Malformed(format!("certificate: {w}"))
}

impl Certificate {
    pub fn from_der(b: &[u8]) -> Result<Certificate, Error> {
        if b.len() > MAX_CERT {
            return Err(bad("too large"));
        }
        let mut top = Reader::new(b);
        let c = top.expect(der::SEQUENCE)?;
        top.finish()?;
        let mut r = c.reader()?;
        let tbs = r.expect(der::SEQUENCE)?;
        let alg = r.expect(der::SEQUENCE)?;
        let sig = r.expect(der::BIT_STRING)?.bits()?.to_vec();
        r.finish()?;
        let scheme = Scheme::from_algorithm(&alg)?;
        let start = tbs.raw.as_ptr() as usize - b.as_ptr() as usize;
        let mut t = tbs.reader()?;
        t.optional(der::ctx(0))?;
        let serial = t.expect(der::INTEGER)?;
        // Some CAs once wrote negative serial numbers: kept as they are.
        let serial = serial.value.to_vec();
        let inner_alg = t.expect(der::SEQUENCE)?;
        if inner_alg.raw != alg.raw {
            return Err(bad("two different signature algorithms"));
        }
        let issuer = name(&t.expect(der::SEQUENCE)?)?;
        let validity = t.expect(der::SEQUENCE)?;
        let mut v = validity.reader()?;
        let not_before = time(&v.read()?)?;
        let not_after = time(&v.read()?)?;
        let subject = name(&t.expect(der::SEQUENCE)?)?;
        let key = PublicKey::from_spki(&t.expect(der::SEQUENCE)?)?;
        t.optional(der::ctx_prim(1))?;
        t.optional(der::ctx_prim(2))?;
        let mut cert = Certificate {
            der: b.to_vec(),
            tbs: (start, start + tbs.raw.len()),
            serial,
            issuer,
            subject,
            not_before,
            not_after,
            key,
            scheme,
            signature: sig,
            ca: false,
            path_len: None,
            key_usage: None,
            unknown_critical: false,
            eku: None,
            name_constraints: false,
        };
        if let Some(x) = t.optional(der::ctx(3))? {
            let list = x.reader()?.expect(der::SEQUENCE)?;
            let mut l = list.reader()?;
            while !l.is_empty() {
                let e = l.expect(der::SEQUENCE)?;
                let mut e = e.reader()?;
                let id = e.expect(der::OID)?.oid()?;
                let critical = match e.optional(der::BOOLEAN)? {
                    Some(b) => b.value.first().is_some_and(|&v| v != 0),
                    None => false,
                };
                let value = e.expect(der::OCTET_STRING)?.value;
                match id {
                    oid::BASIC_CONSTRAINTS => {
                        let s = Reader::new(value).expect(der::SEQUENCE)?;
                        let mut s = s.reader()?;
                        if let Some(b) = s.optional(der::BOOLEAN)? {
                            cert.ca = b.value.first().is_some_and(|&v| v != 0);
                        }
                        if let Some(n) = s.optional(der::INTEGER)? {
                            cert.path_len = Some(n.small()?);
                        }
                    }
                    oid::KEY_USAGE => cert.key_usage = Some(Reader::new(value).read()?.flags()?),
                    EXT_KEY_USAGE => {
                        let s = Reader::new(value).expect(der::SEQUENCE)?;
                        let mut s = s.reader()?;
                        let mut v = vec![];
                        while !s.is_empty() {
                            let o = s.expect(der::OID)?.oid()?;
                            if v.len() < 32 {
                                v.push(o.to_vec());
                            }
                        }
                        cert.eku = Some(v);
                    }
                    NAME_CONSTRAINTS => cert.name_constraints = true,
                    // Policies, names, key identifiers, distribution points, OCSP and the like:
                    // not needed to tell who signed.
                    _ if !critical => {}
                    // Extended key usage, name constraints, policy constraints...: a chain
                    // with one of these critical is not checked here.
                    _ => cert.unknown_critical = true,
                }
            }
        }
        Ok(cert)
    }
    pub fn from_pem(s: &str) -> Vec<Certificate> {
        let mut out = vec![];
        let mut rest = s;
        while let Some(a) = rest.find("-----BEGIN CERTIFICATE-----") {
            let body = &rest[a + 27..];
            let Some(e) = body.find("-----END CERTIFICATE-----") else { break };
            if let Some(c) = crate::base64::decode(&body[..e]).and_then(|b| Certificate::from_der(&b).ok()) {
                out.push(c);
            }
            rest = &body[e + 25..];
        }
        out
    }
    pub fn tbs(&self) -> &[u8] {
        &self.der[self.tbs.0..self.tbs.1]
    }
    /// Whether `issuer`'s key made this certificate's signature.
    pub fn signed_by(&self, issuer: &Certificate) -> bool {
        let digest = self.scheme.hash().digest(self.tbs());
        issuer.key.verify(self.scheme, &digest, &self.signature, true)
    }
    pub fn self_issued(&self) -> bool {
        self.issuer.der == self.subject.der
    }
    pub fn valid_at(&self, t: i64) -> bool {
        self.not_before <= t && t <= self.not_after
    }
    /// The serial number in decimal, as XML-DSig writes it.
    pub fn serial_decimal(&self) -> String {
        decimal(&self.serial)
    }
    /// Whether it may sign documents: key usage absent, or with digitalSignature or
    /// nonRepudiation.
    pub fn signs_documents(&self) -> bool {
        self.key_usage.is_none_or(|k| k & 0b11 != 0) && self.eku_allows_documents()
    }
    /// Extended key usage absent, or with one that allows signing documents (a TLS server
    /// certificate does not).
    pub fn eku_allows_documents(&self) -> bool {
        self.eku.as_ref().is_none_or(|v| v.iter().any(|o| DOCUMENT_EKUS.contains(&o.as_slice())))
    }
    /// Signed with SHA-1, or an RSA key under 2048 bits.
    pub fn weak(&self) -> bool {
        self.scheme.hash() == crate::crypto::Hash::Sha1 || weak_key(&self.key)
    }
    pub fn fingerprint(&self, h: crate::crypto::Hash) -> Vec<u8> {
        h.digest(&self.der)
    }
}

/// A big-endian unsigned number in decimal.
pub fn decimal(b: &[u8]) -> String {
    let mut n: Vec<u8> = b.iter().copied().skip_while(|&x| x == 0).collect();
    if n.is_empty() {
        return "0".into();
    }
    let mut digits = vec![];
    while !n.is_empty() {
        let mut rem = 0u32;
        for x in n.iter_mut() {
            let v = rem << 8 | *x as u32;
            *x = (v / 10) as u8;
            rem = v % 10;
        }
        digits.push(b'0' + rem as u8);
        let z = n.iter().take_while(|&&x| x == 0).count();
        n.drain(..z);
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// A decimal number as big-endian bytes; `None` if it is not one.
pub fn from_decimal(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.is_empty() || s.len() > 200 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut n: Vec<u8> = vec![];
    for c in s.bytes() {
        let mut carry = (c - b'0') as u32;
        for x in n.iter_mut().rev() {
            let v = *x as u32 * 10 + carry;
            *x = v as u8;
            carry = v >> 8;
        }
        while carry > 0 {
            n.insert(0, carry as u8);
            carry >>= 8;
        }
    }
    Some(n)
}

fn short(o: &[u8]) -> String {
    match o {
        oid::CN => "CN",
        oid::SURNAME => "SN",
        oid::SERIAL_NUMBER => "serialNumber",
        oid::C => "C",
        oid::L => "L",
        oid::ST => "ST",
        oid::O => "O",
        oid::OU => "OU",
        oid::TITLE => "title",
        oid::GIVEN_NAME => "GN",
        oid::ORG_ID => "organizationIdentifier",
        oid::EMAIL => "emailAddress",
        oid::DC => "DC",
        oid::UID => "UID",
        _ => return dotted(o),
    }
    .into()
}

/// An OID as text: 2.5.4.3.
fn dotted(o: &[u8]) -> String {
    let mut parts = vec![];
    let mut v: u64 = 0;
    for (i, &b) in o.iter().enumerate() {
        v = v.saturating_mul(128) | (b & 0x7F) as u64;
        if b & 0x80 == 0 {
            if parts.is_empty() {
                let first = if v < 80 { v / 40 } else { 2 };
                parts.push(first);
                parts.push(v - first * 40);
            } else {
                parts.push(v);
            }
            v = 0;
        }
        if i > 64 {
            break;
        }
    }
    parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(".")
}

/// The text of a directory string.
pub fn text(t: &Tlv) -> String {
    match t.tag {
        der::BMP_STRING => {
            let u: Vec<u16> = t.value.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&u)
        }
        der::UNIVERSAL_STRING => t.value.chunks_exact(4).filter_map(|c| char::from_u32(u32::from_be_bytes([c[0], c[1], c[2], c[3]]))).collect(),
        // Teletex is in practice Latin-1.
        der::T61_STRING => t.value.iter().map(|&b| b as char).collect(),
        _ => String::from_utf8_lossy(t.value).into_owned(),
    }
}

fn name(t: &Tlv) -> Result<Name, Error> {
    let mut parts = vec![];
    let mut r = t.reader()?;
    while !r.is_empty() {
        let set = r.expect(der::SET)?;
        let mut s = set.reader()?;
        while !s.is_empty() {
            let a = s.expect(der::SEQUENCE)?;
            let mut a = a.reader()?;
            let o = a.expect(der::OID)?.oid()?;
            let v = a.read()?;
            if parts.len() < 64 {
                parts.push((short(o), text(&v)));
            }
        }
    }
    Ok(Name { der: t.raw.to_vec(), parts })
}

/// An RSA key under 2048 bits.
pub fn weak_key(k: &crate::crypto::PublicKey) -> bool {
    matches!(k, crate::crypto::PublicKey::Rsa(_)) && k.bits() < 2048
}

/// UTCTime or GeneralizedTime, in seconds since 1970.
pub fn time(t: &Tlv) -> Result<i64, Error> {
    let s = std::str::from_utf8(t.value).map_err(|_| bad("time"))?;
    // Digits only: a multibyte character would split the slices below.
    if !s.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'Z' | b'.')) {
        return Err(bad("time"));
    }
    let s = s.strip_suffix('Z').ok_or_else(|| bad("time not in UTC"))?;
    let (y, rest) = match t.tag {
        der::UTC_TIME if s.len() == 12 || s.len() == 10 => {
            let y: i64 = s[..2].parse().map_err(|_| bad("time"))?;
            (if y < 50 { 2000 + y } else { 1900 + y }, &s[2..])
        }
        der::GENERALIZED_TIME if s.len() >= 14 => (s[..4].parse().map_err(|_| bad("time"))?, &s[4..]),
        _ => return Err(bad("time")),
    };
    let n = |i: usize| -> Result<i64, Error> { rest.get(i..i + 2).and_then(|x| x.parse().ok()).ok_or_else(|| bad("time")) };
    let sec = if rest.len() >= 10 { n(8)? } else { 0 };
    Ok(crate::date::to_unix(y, n(0)?, n(2)?, n(4)?, n(6)?, sec))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(n: &str) -> String {
        std::fs::read_to_string(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn reads_a_chain() {
        let root = Certificate::from_pem(&data("root.pem")).remove(0);
        let ca = Certificate::from_pem(&data("ca.pem")).remove(0);
        let user = Certificate::from_pem(&data("user.pem")).remove(0);
        assert_eq!(user.subject.display(), "FICTICIO PRUEBA - 00000000T");
        assert_eq!(user.subject.get("serialNumber"), Some("IDCES-00000000T"));
        assert_eq!(user.issuer.der, ca.subject.der);
        assert!(user.signed_by(&ca) && ca.signed_by(&root) && root.signed_by(&root));
        assert!(!user.signed_by(&root));
        assert!(ca.ca && !user.ca && root.self_issued());
        assert!(user.signs_documents());
        assert_eq!(user.key.bits(), 2048);
        assert!(user.not_after > user.not_before);
        assert!(ca.subject.rfc4514().starts_with("CN=RustyOffice Test Intermediate,O=RustyOffice Test,C=ES"));
        let old = Certificate::from_pem(&data("old.pem")).remove(0);
        assert!(old.valid_at(crate::date::to_unix(2000, 6, 1, 0, 0, 0)) && !old.valid_at(crate::date::now()));
        let ec = Certificate::from_pem(&data("ec.pem")).remove(0);
        assert!(ec.signed_by(&ec));
    }

    #[test]
    fn times_with_other_characters_are_refused() {
        for (tag, v) in [(der::UTC_TIME, "é0101000000Z"), (der::GENERALIZED_TIME, "20é1010100000Z"), (der::UTC_TIME, "26010100000éZ")] {
            let b = der::write::tlv(tag, v.as_bytes());
            assert!(time(&Reader::new(&b).read().unwrap()).is_err());
        }
    }
    #[test]
    fn decimal_serials() {
        assert_eq!(decimal(&[0x01, 0x00]), "256");
        assert_eq!(decimal(&[0]), "0");
        let b = [0x7f, 0xff, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x11];
        assert_eq!(from_decimal(&decimal(&b)).unwrap(), b);
    }

    #[test]
    fn broken_certificates_are_errors() {
        let user = Certificate::from_pem(&data("user.pem")).remove(0);
        for cut in [0, 1, 10, 100, user.der.len() - 1] {
            assert!(Certificate::from_der(&user.der[..cut]).is_err());
        }
        let mut d = user.der.clone();
        let n = d.len();
        d[n - 10] ^= 1;
        let c = Certificate::from_der(&d).unwrap();
        let ca = Certificate::from_pem(&data("ca.pem")).remove(0);
        assert!(!c.signed_by(&ca));
    }
}

//! XML-DSig (XML Signature Syntax and Processing 1.1) with the XAdES signed properties.
//!
//! The rules that keep a wrapped or rearranged signature from passing:
//! - a `Signature` must be `SignedInfo`, `SignatureValue`, at most one `KeyInfo`, then
//!   `Object`s, in that order, with nothing else;
//! - what is canonicalized and checked against the signature value is that `SignedInfo`, the
//!   first child, and nothing found by searching;
//! - a same-document reference (`#id`) must name an identifier that appears once in the whole
//!   signature document, on an element inside an `Object` of this same signature;
//! - everything shown about the signature (time, signing certificate, description) is read from
//!   elements whose reference was checked, never from elsewhere in the file;
//! - the certificate is the one whose key verifies the signature value; if the signed
//!   properties name a certificate (XAdES), it must be that one.
use crate::c14n::{self, Method};
use crate::crypto::{Hash, Scheme};
use crate::x509::Certificate;
use crate::xml::{Element, Node};
use crate::{base64, Error};

pub const DSIG: &str = "http://www.w3.org/2000/09/xmldsig#";
pub const XADES: &str = "http://uri.etsi.org/01903/v1.3.2#";
pub const XADES141: &str = "http://uri.etsi.org/01903/v1.4.1#";
pub const SIGNED_PROPERTIES_TYPE: &str = "http://uri.etsi.org/01903#SignedProperties";
pub const EXC_NS: &str = "http://www.w3.org/2001/10/xml-exc-c14n#";
pub const RELATIONSHIP_TRANSFORM: &str = "http://schemas.openxmlformats.org/package/2006/RelationshipTransform";
pub const MDSSI: &str = "http://schemas.openxmlformats.org/package/2006/digital-signature";
const DC: &str = "http://purl.org/dc/elements/1.1/";

const MAX_REFERENCES: usize = 256;
const MAX_CERTS: usize = 16;
const MAX_TRANSFORMS: usize = 4;

/// Which relationships a relationship transform keeps.
#[derive(Clone, Debug, PartialEq)]
pub enum Selector {
    Id(String),
    Type(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Transform {
    C14n(Method, Vec<String>),
    /// The relationship transform of OPC (ECMA-376 part 2, 13.2.4.24).
    Relationships(Vec<Selector>),
}

#[derive(Clone, Debug)]
pub struct Reference {
    pub uri: String,
    pub kind: Option<String>,
    pub transforms: Vec<Transform>,
    pub hash: Hash,
    pub digest: Vec<u8>,
}

/// Why a reference does not check.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// What it points to is not the same as when it was signed.
    Changed,
    /// It points to nothing (or to something it may not point to).
    Missing,
    /// It uses something not implemented here.
    Unsupported(String),
}

/// How an external reference (a part of the package) is resolved and hashed.
pub trait Resolver {
    fn digest(&mut self, r: &Reference) -> Result<Vec<u8>, Problem>;
}

/// A signature, checked.
#[derive(Debug, Clone, Default)]
pub struct Checked {
    pub id: Option<String>,
    /// The certificate whose key made the signature value; `None` if no certificate did.
    pub signer: Option<Certificate>,
    /// Every certificate in `KeyInfo` (the signer's chain, usually).
    pub certs: Vec<Certificate>,
    /// The signature value is that of the canonical `SignedInfo`.
    pub value_ok: bool,
    /// Each reference and what was found.
    pub references: Vec<(Reference, Result<(), Problem>)>,
    /// XAdES signed properties, checked.
    pub xades: bool,
    /// When it was signed, from a checked element.
    pub time: Option<i64>,
    /// That time had no zone: it is the clock of whoever signed, not UTC.
    pub time_local: bool,
    /// SHA-1 in the signature or in a reference, or an RSA key under 2048 bits.
    pub weak: bool,
    /// The comment written when signing, from a checked element.
    pub description: Option<String>,
    /// Something wrong with the signature as a whole (structure, certificate substitution).
    pub problem: Option<String>,
    /// The identifiers of the same-document references that check.
    pub checked_ids: Vec<String>,
}

impl Checked {
    /// Everything checks.
    pub fn valid(&self) -> bool {
        self.value_ok && self.signer.is_some() && self.problem.is_none() && self.references.iter().all(|r| r.1.is_ok())
    }
    /// The parts of the package covered by references that check.
    pub fn covered(&self) -> Vec<&str> {
        self.references.iter().filter(|r| r.1.is_ok() && !r.0.uri.starts_with('#')).map(|r| r.0.uri.as_str()).collect()
    }
}

fn bad(w: &str) -> Error {
    Error::Malformed(format!("signature: {w}"))
}

/// The element children, refusing text that is not whitespace.
fn strict_children(e: &Element) -> Result<Vec<&Element>, Error> {
    if e.has_mixed_content() {
        return Err(bad("text where only elements may be"));
    }
    Ok(e.elements().collect())
}

fn algorithm(e: &Element) -> Result<&str, Error> {
    e.attr("Algorithm").ok_or_else(|| bad("missing Algorithm"))
}

fn transform(t: &Element) -> Result<Transform, Problem> {
    let a = t.attr("Algorithm").unwrap_or("");
    if let Some(m) = Method::from_uri(a) {
        let mut prefixes = vec![];
        if m.exclusive {
            if let Some(inc) = t.child(EXC_NS, "InclusiveNamespaces") {
                for p in inc.attr("PrefixList").unwrap_or("").split_whitespace().take(64) {
                    prefixes.push(if p == "#default" { String::new() } else { p.to_string() });
                }
            }
        }
        return Ok(Transform::C14n(m, prefixes));
    }
    if a == RELATIONSHIP_TRANSFORM {
        let mut v = vec![];
        for s in t.elements().take(1024) {
            match (s.ns(), s.local()) {
                (MDSSI, "RelationshipReference") => v.push(Selector::Id(s.attr("SourceId").unwrap_or("").to_string())),
                (MDSSI, "RelationshipsGroupReference") => v.push(Selector::Type(s.attr("SourceType").unwrap_or("").to_string())),
                _ => return Err(Problem::Unsupported("relationship transform".into())),
            }
        }
        return Ok(Transform::Relationships(v));
    }
    Err(Problem::Unsupported(format!("transform {}", a.chars().take(80).collect::<String>())))
}

/// A `Reference` element. Errors that make only this reference fail come as `Err(Problem)`.
pub(crate) fn reference(r: &Element) -> Result<Result<Reference, (String, Problem)>, Error> {
    let uri = r.attr("URI").ok_or_else(|| bad("reference without URI"))?.to_string();
    let kids = strict_children(r)?;
    let mut i = 0;
    let mut transforms = vec![];
    let mut failed = None;
    if let Some(t) = kids.first().filter(|k| k.is(DSIG, "Transforms")) {
        i = 1;
        let list = strict_children(t)?;
        if list.is_empty() || list.len() > MAX_TRANSFORMS {
            failed = Some(Problem::Unsupported("number of transforms".into()));
        }
        for x in list {
            if !x.is(DSIG, "Transform") {
                return Err(bad("strange element in Transforms"));
            }
            match transform(x) {
                Ok(t) => transforms.push(t),
                Err(p) => failed = failed.or(Some(p)),
            }
        }
    }
    let dm = kids.get(i).filter(|k| k.is(DSIG, "DigestMethod")).ok_or_else(|| bad("reference without DigestMethod"))?;
    let dv = kids.get(i + 1).filter(|k| k.is(DSIG, "DigestValue")).ok_or_else(|| bad("reference without DigestValue"))?;
    if kids.len() != i + 2 {
        return Err(bad("strange element in Reference"));
    }
    let digest = base64::decode(&dv.text()).ok_or_else(|| bad("DigestValue is not Base64"))?;
    let Some(hash) = Hash::from_uri(algorithm(dm)?) else {
        return Ok(Err((uri, Problem::Unsupported("digest algorithm".into()))));
    };
    if let Some(p) = failed {
        return Ok(Err((uri, p)));
    }
    Ok(Ok(Reference { uri, kind: r.attr("Type").map(str::to_string), transforms, hash, digest }))
}

/// Every element with an identifier attribute, by its value.
pub(crate) fn identifiers<'d>(root: &'d Element) -> Vec<(&'d str, &'d Element)> {
    let mut v = vec![];
    root.walk(&mut |e| {
        for a in e.start.attrs.iter().filter(|a| a.ns.is_empty() && matches!(a.name.as_str(), "Id" | "ID" | "id")) {
            v.push((a.value.as_str(), e));
        }
    });
    v
}

/// The fragment of a same-document reference, and whether comments are kept.
fn fragment(uri: &str) -> Option<(&str, bool)> {
    let f = uri.strip_prefix('#')?;
    if let Some(x) = f.strip_prefix("xpointer(id(").and_then(|x| x.strip_suffix("))")) {
        let x = x.trim_matches(|c| c == '\'' || c == '"');
        return Some((x, true));
    }
    if f.is_empty() || f.starts_with("xpointer(") {
        return None;
    }
    Some((f, false))
}

fn same_document(r: &Reference, target: &Element) -> Result<Vec<u8>, Problem> {
    let (m, prefixes) = match r.transforms.as_slice() {
        [] => (Method::INCLUSIVE, vec![]),
        [Transform::C14n(m, p)] => (*m, p.clone()),
        _ => return Err(Problem::Unsupported("transforms of a same-document reference".into())),
    };
    let comments = fragment(&r.uri).is_some_and(|f| f.1);
    Ok(r.hash.digest(&c14n::element(target, m, &prefixes, comments)))
}


/// Checks one `Signature` element of the document whose root is `root`.
pub fn check(root: &Element, sig: &Element, resolver: &mut dyn Resolver) -> Checked {
    let mut out = Checked { id: sig.attr("Id").map(str::to_string), ..Default::default() };
    if let Err(e) = check_into(root, sig, resolver, &mut out) {
        out.problem = Some(e.to_string());
    }
    out
}

fn check_into(root: &Element, sig: &Element, resolver: &mut dyn Resolver, out: &mut Checked) -> Result<(), Error> {
    if !sig.is(DSIG, "Signature") {
        return Err(bad("not a Signature"));
    }
    let kids = strict_children(sig)?;
    let (info, value) = match kids.as_slice() {
        [i, v, ..] if i.is(DSIG, "SignedInfo") && v.is(DSIG, "SignatureValue") => (*i, *v),
        _ => return Err(bad("SignedInfo and SignatureValue must come first")),
    };
    let mut key_info = None;
    let mut objects = vec![];
    for (n, k) in kids[2..].iter().enumerate() {
        match (k.ns(), k.local()) {
            (DSIG, "KeyInfo") if n == 0 => key_info = Some(*k),
            (DSIG, "Object") => objects.push(*k),
            _ => return Err(bad("strange element in Signature")),
        }
    }
    // SignedInfo: CanonicalizationMethod, SignatureMethod, references.
    let si = strict_children(info)?;
    let (cm, sm) = match si.as_slice() {
        [c, s, ..] if c.is(DSIG, "CanonicalizationMethod") && s.is(DSIG, "SignatureMethod") => (*c, *s),
        _ => return Err(bad("SignedInfo out of order")),
    };
    let method = Method::from_uri(algorithm(cm)?).ok_or_else(|| Error::Unsupported("canonicalization".into()))?;
    let mut prefixes = vec![];
    if method.exclusive {
        if let Some(inc) = cm.child(EXC_NS, "InclusiveNamespaces") {
            prefixes = inc.attr("PrefixList").unwrap_or("").split_whitespace().take(64).map(|p| if p == "#default" { String::new() } else { p.to_string() }).collect();
        }
    }
    if sm.elements().next().is_some() {
        // HMACOutputLength and the like: truncated MACs are an old attack.
        return Err(Error::Unsupported("parameters of the signature method".into()));
    }
    let scheme = Scheme::from_uri(algorithm(sm)?).ok_or_else(|| Error::Unsupported("signature algorithm".into()))?;
    let refs = &si[2..];
    if refs.is_empty() || refs.len() > MAX_REFERENCES || refs.iter().any(|r| !r.is(DSIG, "Reference")) {
        return Err(bad("references of SignedInfo"));
    }
    // Certificates.
    if let Some(ki) = key_info {
        for d in ki.children_named(DSIG, "X509Data") {
            for c in d.children_named(DSIG, "X509Certificate") {
                if out.certs.len() >= MAX_CERTS {
                    break;
                }
                let der = base64::decode(&c.text()).ok_or_else(|| bad("certificate is not Base64"))?;
                if let Ok(c) = Certificate::from_der(&der) {
                    if !out.certs.contains(&c) {
                        out.certs.push(c);
                    }
                }
            }
        }
    }
    // LibreOffice also writes the chain in the unsigned properties: only used to build it.
    for o in &objects {
        o.walk(&mut |e| {
            if (e.ns() == XADES || e.ns() == XADES141) && e.local() == "EncapsulatedX509Certificate" && out.certs.len() < MAX_CERTS {
                if let Some(c) = base64::decode(&e.text()).and_then(|d| Certificate::from_der(&d).ok()) {
                    if !out.certs.contains(&c) {
                        out.certs.push(c);
                    }
                }
            }
        });
    }
    // The signature value over the canonical SignedInfo, with each certificate's key.
    let sv = base64::decode(&value.text()).ok_or_else(|| bad("SignatureValue is not Base64"))?;
    let canonical = c14n::element(info, method, &prefixes, true);
    let digest = scheme.hash().digest(&canonical);
    out.signer = out.certs.iter().find(|c| c.key.verify(scheme, &digest, &sv, false)).cloned();
    out.value_ok = out.signer.is_some();
    out.weak = scheme.hash() == Hash::Sha1 || out.signer.as_ref().is_some_and(|c| crate::x509::weak_key(&c.key));
    // References.
    // Each identifier with its elements, and the elements inside the Objects of this signature:
    // found once, not for every reference.
    let mut by_id: std::collections::HashMap<&str, Vec<&Element>> = std::collections::HashMap::new();
    for (id, e) in identifiers(root) {
        by_id.entry(id).or_default().push(e);
    }
    let mut inside = std::collections::HashSet::new();
    for o in &objects {
        o.walk(&mut |e| {
            inside.insert(e as *const Element);
        });
    }
    let mut checked_elements: Vec<&Element> = vec![];
    for r in refs {
        let r = match reference(r)? {
            Ok(r) => r,
            Err((uri, p)) => {
                out.references.push((Reference { uri, kind: None, transforms: vec![], hash: Hash::Sha256, digest: vec![] }, Err(p)));
                continue;
            }
        };
        let result = if let Some((id, _)) = fragment(&r.uri) {
            match by_id.get(id).map(Vec::as_slice).unwrap_or_default() {
                [t] if inside.contains(&(*t as *const Element)) => match same_document(&r, t) {
                    Ok(d) if d == r.digest => {
                        checked_elements.push(t);
                        out.checked_ids.push(id.to_string());
                        Ok(())
                    }
                    Ok(_) => Err(Problem::Changed),
                    Err(p) => Err(p),
                },
                _ => Err(Problem::Missing),
            }
        } else if r.uri.is_empty() || r.uri.starts_with('#') {
            Err(Problem::Unsupported("reference to the whole signature document".into()))
        } else {
            match resolver.digest(&r) {
                Ok(d) if d == r.digest => Ok(()),
                Ok(_) => Err(Problem::Changed),
                Err(p) => Err(p),
            }
        };
        out.weak |= r.hash == Hash::Sha1;
        out.references.push((r, result));
    }
    // What the checked elements say.
    let signer_digest = |h: Hash| out.signer.as_ref().map(|c| c.fingerprint(h));
    let sig_target = out.id.as_ref().map(|i| format!("#{i}"));
    let mut bound = None;
    for e in &checked_elements {
        let is_xades = |x: &Element| x.ns() == XADES || x.ns() == XADES141;
        if is_xades(e) && e.local() == "SignedProperties" {
            // Its QualifyingProperties must be for this signature.
            let qp = objects.iter().flat_map(|o| o.elements()).find(|q| is_xades(q) && q.local() == "QualifyingProperties" && q.elements().any(|x| std::ptr::eq(x, *e)));
            let Some(qp) = qp else { continue };
            if sig_target.is_none() || qp.attr("Target") != sig_target.as_deref() {
                out.problem = Some("the signed properties are for another signature".into());
                continue;
            }
            out.xades = true;
            let Some(ssp) = e.elements().find(|x| is_xades(x) && x.local() == "SignedSignatureProperties") else { continue };
            for p in ssp.elements() {
                match p.local() {
                    "SigningTime" if is_xades(p) && out.time.is_none() => {
                        if let Some((t, zone)) = crate::date::parse_iso_zone(&p.text()) {
                            (out.time, out.time_local) = (Some(t), !zone);
                        }
                    }
                    "SigningCertificate" | "SigningCertificateV2" if is_xades(p) => {
                        let mut any = false;
                        for cert in p.elements().filter(|c| c.local() == "Cert") {
                            let Some(cd) = cert.elements().find(|c| c.local() == "CertDigest") else { continue };
                            let (Some(dm), Some(dv)) = (cd.child(DSIG, "DigestMethod"), cd.child(DSIG, "DigestValue")) else { continue };
                            let (Some(h), Some(v)) = (dm.attr("Algorithm").and_then(Hash::from_uri), base64::decode(&dv.text())) else { continue };
                            any |= signer_digest(h).as_ref() == Some(&v);
                        }
                        bound = Some(any);
                    }
                    _ => {}
                }
            }
        }
        // ODF: dc:date and dc:description in a SignatureProperty; OOXML: SignatureTime.
        let mut when = None;
        e.walk(&mut |x| match (x.ns(), x.local()) {
            (DC, "date") | (MDSSI, "Value") if when.is_none() => when = crate::date::parse_iso_zone(&x.text()),
            (DC, "description") if out.description.is_none() => out.description = Some(x.text()).filter(|t| !t.is_empty()),
            _ => {}
        });
        if let (None, Some((t, zone))) = (out.time, when) {
            (out.time, out.time_local) = (Some(t), !zone);
        }
    }
    if bound == Some(false) && out.signer.is_some() {
        out.problem = Some("the certificate is not the one the signature names".into());
    }
    Ok(())
}

/// Unused here but kept for the tests: the signature elements of a document, in order.
pub fn signatures(root: &Element) -> Vec<&Element> {
    if root.is(DSIG, "Signature") {
        return vec![root];
    }
    root.children.iter().filter_map(|c| if let Node::Element(e) = c { Some(e) } else { None }).filter(|e| e.is(DSIG, "Signature")).collect()
}

/// Writes XML text, escaped.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\r' => o.push_str("&#13;"),
            _ => o.push(c),
        }
    }
    o
}

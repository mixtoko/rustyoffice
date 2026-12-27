//! Signatures of ODF packages (ODF 1.2+, part 3, 5.4): `META-INF/documentsignatures.xml`, one
//! XML-DSig signature per signer with XAdES signed properties, as LibreOffice writes them.
use crate::crypto::Hash;
use crate::dsig::{self, esc, Problem, Reference, Resolver, DSIG, XADES};
use crate::package::{self, Package};
use crate::pkcs12::Identity;
use crate::report::{Report, Signature};
use crate::trust::Store;
use crate::xml::{Document, Element, Limits};
use crate::{base64, c14n, Error};

pub const SIGNATURES: &str = "META-INF/documentsignatures.xml";
const NS: &str = "urn:oasis:names:tc:opendocument:xmlns:digitalsignature:1.0";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const MANIFEST_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0";
/// Most signatures read from one document.
const MAX_SIGNATURES: usize = 16;

/// The signatures themselves, which no signature covers.
fn is_signature(n: &str) -> bool {
    matches!(n, SIGNATURES | "META-INF/macrosignatures.xml" | "META-INF/packagesignatures.xml")
}

/// What a document signature need not cover: the signatures and the type (signed by
/// LibreOffice since 7.x, not by older versions).
fn unsigned(n: &str) -> bool {
    n == "mimetype" || is_signature(n)
}

/// Whether a package with these entries has document signatures.
pub fn is_signed<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|n| n == SIGNATURES)
}

struct Parts<'p, 'a>(&'p mut Package<'a>, &'p mut package::Digests);

impl Resolver for Parts<'_, '_> {
    fn digest(&mut self, r: &Reference) -> Result<Vec<u8>, Problem> {
        let n = package::part_name(&r.uri, false).ok_or(Problem::Missing)?;
        if is_signature(&n) {
            return Err(Problem::Missing);
        }
        let pkg = &mut *self.0;
        self.1.get(&n, r, |limit| {
            let b = pkg.read(&n, limit)?;
            Ok((package::digest_part(r, &b)?, b.len() as u64))
        })
    }
}

/// Checks every signature of an ODF package.
pub fn verify(b: &[u8], store: Option<&Store>, now: i64) -> Report {
    match verify_inner(b, store, now) {
        Ok(r) => r,
        Err(e) => Report { problem: Some(e.to_string()), ..Default::default() },
    }
}

fn verify_inner(b: &[u8], store: Option<&Store>, now: i64) -> Result<Report, Error> {
    let mut pkg = Package::open(b)?;
    if !pkg.has(SIGNATURES) {
        return Ok(Report::default());
    }
    let x = pkg.read(SIGNATURES, package::MAX_SIGNATURE_PART).map_err(|_| Error::Malformed("the signatures cannot be read".into()))?;
    let doc = Document::parse(&x, Limits::SIGNATURE)?;
    if !doc.root.is(NS, "document-signatures") {
        return Err(Error::Malformed("not a list of signatures".into()));
    }
    let sigs: Vec<&Element> = doc.root.elements().collect();
    if sigs.len() > MAX_SIGNATURES || sigs.iter().any(|s| !s.is(DSIG, "Signature")) {
        return Err(Error::Malformed("strange content in the list of signatures".into()));
    }
    let mut report = Report::default();
    let mut digests = package::Digests::default();
    for s in sigs {
        let c = dsig::check(&doc.root, s, &mut Parts(&mut pkg, &mut digests));
        let covered = c.covered();
        let uncovered = pkg.names.iter().filter(|n| !unsigned(n) && !covered.iter().any(|c| package::part_name(c, false).as_deref() == Some(n.as_str()))).cloned().collect();
        report.signatures.push(Signature::from_checked(&c, uncovered, store, now));
    }
    Ok(report)
}

/// What a new signature says besides the document.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The comment of whoever signs.
    pub description: Option<String>,
    /// When, in seconds since 1970 (UTC), and the offset of local time, for `dc:date`.
    pub now: i64,
    pub utc_offset: i64,
}

/// The XML parts, by the manifest (canonicalized when hashed, as LibreOffice does).
fn xml_parts(pkg: &mut Package) -> Result<Vec<String>, Error> {
    let Ok(m) = pkg.read("META-INF/manifest.xml", package::MAX_SIGNATURE_PART * 4) else { return Ok(vec![]) };
    let d = Document::parse(&m, Limits::PART)?;
    let mut v = vec![];
    for e in d.root.elements().filter(|e| e.is(MANIFEST_NS, "file-entry")) {
        let attr = |n: &str| e.start.attrs.iter().find(|a| a.ns == MANIFEST_NS && a.local() == n).map(|a| a.value.clone());
        // What is encrypted is signed as it is in the package: only bytes.
        if e.elements().any(|x| x.local() == "encryption-data") {
            continue;
        }
        if attr("media-type").as_deref() == Some("text/xml") {
            if let Some(p) = attr("full-path") {
                v.push(p);
            }
        }
    }
    Ok(v)
}

fn x509_issuer_serial(cert: &crate::x509::Certificate) -> String {
    format!("<X509IssuerName>{}</X509IssuerName><X509SerialNumber>{}</X509SerialNumber>", esc(&cert.issuer.rfc4514()), cert.serial_decimal())
}

/// Signs an ODF package with the key of `id`: XAdES-BES, as LibreOffice does. Signatures
/// already in the document are kept.
pub fn sign(b: &[u8], id: &Identity, o: &Options) -> Result<Vec<u8>, Error> {
    let mut pkg = Package::open(b)?;
    let xml = xml_parts(&mut pkg)?;
    let existing = if pkg.has(SIGNATURES) { Some(pkg.read(SIGNATURES, package::MAX_SIGNATURE_PART).map_err(|_| Error::Malformed("signatures".into()))?) } else { None };
    let hash = Hash::Sha256;
    let c14n_uri = c14n::C14N;
    let mut refs = String::new();
    let names: Vec<String> = pkg.names.iter().filter(|n| !is_signature(n)).cloned().collect();
    if names.is_empty() {
        return Err(Error::Malformed("nothing to sign".into()));
    }
    for n in &names {
        let data = pkg.read(n, package::MAX_PART).map_err(|_| Error::Malformed(format!("part {n}")))?;
        let is_xml = xml.iter().any(|x| x == n);
        let r = Reference {
            uri: package::uri_of(n),
            kind: None,
            transforms: if is_xml { vec![dsig::Transform::C14n(c14n::Method::INCLUSIVE, vec![])] } else { vec![] },
            hash,
            digest: vec![],
        };
        let d = package::digest_part(&r, &data).map_err(|p| Error::Malformed(format!("part {n}: {p:?}")))?;
        let transforms = if is_xml { format!("<Transforms><Transform Algorithm=\"{c14n_uri}\"/></Transforms>") } else { String::new() };
        refs.push_str(&format!("<Reference URI=\"{}\">{transforms}<DigestMethod Algorithm=\"{}\"/><DigestValue>{}</DigestValue></Reference>", esc(&r.uri), hash.uri(), base64::encode(&d)));
    }
    let u = package::random_id();
    let sig_id = format!("ID_{u}");
    let prop_id = format!("idSignatureProperty_{u}");
    let sp_id = format!("idSignedProperties_{u}");
    let cert = &id.cert;
    let local = o.now + o.utc_offset;
    let (y, mo, d, h, mi, s) = crate::date::from_unix(local);
    let dc_date = format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.000000000");
    let mut props = format!("<dc:date xmlns:dc=\"{DC}\">{dc_date}</dc:date>");
    if let Some(t) = o.description.as_deref().filter(|t| !t.is_empty()) {
        props.push_str(&format!("<dc:description xmlns:dc=\"{DC}\">{}</dc:description>", esc(t)));
    }
    let objects = format!(
        "<Object><SignatureProperties><SignatureProperty Id=\"{prop_id}\" Target=\"#{sig_id}\">{props}</SignatureProperty></SignatureProperties></Object>\
<Object><xd:QualifyingProperties xmlns:xd=\"{XADES}\" Target=\"#{sig_id}\"><xd:SignedProperties Id=\"{sp_id}\"><xd:SignedSignatureProperties><xd:SigningTime>{}</xd:SigningTime>\
<xd:SigningCertificate><xd:Cert><xd:CertDigest><DigestMethod Algorithm=\"{}\"/><DigestValue>{}</DigestValue></xd:CertDigest><xd:IssuerSerial>{}</xd:IssuerSerial></xd:Cert></xd:SigningCertificate>\
<xd:SignaturePolicyIdentifier><xd:SignaturePolicyImplied/></xd:SignaturePolicyIdentifier></xd:SignedSignatureProperties></xd:SignedProperties></xd:QualifyingProperties></Object>",
        crate::date::iso(o.now),
        hash.uri(),
        base64::encode(&cert.fingerprint(hash)),
        x509_issuer_serial(cert),
    );
    let scheme = id.key.scheme();
    let mut certs = format!("<X509Data><X509IssuerSerial>{}</X509IssuerSerial><X509Certificate>{}</X509Certificate></X509Data>", x509_issuer_serial(cert), base64::encode(&cert.der));
    for c in &id.chain {
        certs.push_str(&format!("<X509Data><X509Certificate>{}</X509Certificate></X509Data>", base64::encode(&c.der)));
    }
    let signature = |info: &str, value: &str| {
        format!("<Signature xmlns=\"{DSIG}\" Id=\"{sig_id}\">{info}<SignatureValue>{value}</SignatureValue><KeyInfo>{certs}</KeyInfo>{objects}</Signature>")
    };
    let whole = |sig: &str| -> Result<String, Error> {
        Ok(match &existing {
            Some(x) => {
                let s = std::str::from_utf8(x).map_err(|_| Error::Malformed("signatures are not UTF-8".into()))?;
                let at = s.rfind("</").ok_or_else(|| Error::Malformed("signatures".into()))?;
                format!("{}{sig}{}", &s[..at], &s[at..])
            }
            None => format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<document-signatures xmlns=\"{NS}\">{sig}</document-signatures>"),
        })
    };
    // The canonical forms depend on the namespaces in scope: they are taken from the document
    // as it will be, read back.
    let digest_of = |text: &str, id: &str, hash: Hash| -> Result<Vec<u8>, Error> {
        let d = Document::parse(text.as_bytes(), Limits::SIGNATURE)?;
        let mut found = None;
        d.root.walk(&mut |e| {
            if e.attr("Id") == Some(id) {
                found = Some(c14n::element(e, c14n::Method::INCLUSIVE, &[], false));
            }
        });
        Ok(hash.digest(&found.ok_or_else(|| Error::Malformed("lost element".into()))?))
    };
    let info0 = |extra: &str| format!("<SignedInfo><CanonicalizationMethod Algorithm=\"{c14n_uri}\"/><SignatureMethod Algorithm=\"{}\"/>{refs}{extra}</SignedInfo>", scheme.uri());
    let draft = whole(&signature(&info0(""), ""))?;
    let pd = digest_of(&draft, &prop_id, hash)?;
    let sd = digest_of(&draft, &sp_id, hash)?;
    let extra = format!(
        "<Reference URI=\"#{prop_id}\"><DigestMethod Algorithm=\"{h}\"/><DigestValue>{}</DigestValue></Reference><Reference Type=\"{}\" URI=\"#{sp_id}\"><Transforms><Transform Algorithm=\"{c14n_uri}\"/></Transforms><DigestMethod Algorithm=\"{h}\"/><DigestValue>{}</DigestValue></Reference>",
        base64::encode(&pd),
        dsig::SIGNED_PROPERTIES_TYPE,
        base64::encode(&sd),
        h = hash.uri()
    );
    let info = info0(&extra);
    let draft = whole(&signature(&info, ""))?;
    let d = Document::parse(draft.as_bytes(), Limits::SIGNATURE)?;
    let mut canonical = None;
    d.root.walk(&mut |e| {
        if e.is(DSIG, "SignedInfo") && canonical.is_none() && e.elements().any(|r| r.attr("URI") == Some(&format!("#{sp_id}"))) {
            canonical = Some(c14n::element(e, c14n::Method::INCLUSIVE, &[], false));
        }
    });
    let canonical = canonical.ok_or_else(|| Error::Malformed("lost SignedInfo".into()))?;
    let value = id.key.sign(&scheme.hash().digest(&canonical), false)?;
    let text = whole(&signature(&info, &base64::encode(&value)))?;
    let mut out = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| Error::Malformed(e.to_string()))?;
    out.set(SIGNATURES, text.into_bytes());
    out.write().map_err(|e| Error::Malformed(e.to_string()))
}

/// The package without its document signatures.
pub fn strip(b: Vec<u8>) -> Result<Vec<u8>, Error> {
    let has = Package::open(&b).map(|p| p.has(SIGNATURES)).unwrap_or(false);
    if !has {
        return Ok(b);
    }
    let mut q = ooxml::Package::from_bytes(b).map_err(|e| Error::Malformed(e.to_string()))?;
    q.delete(SIGNATURES);
    q.write().map_err(|e| Error::Malformed(e.to_string()))
}

#[cfg(test)]
mod tests;

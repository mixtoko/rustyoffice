//! Signatures of OOXML packages (ECMA-376 part 2, 13; MS-OFFCRYPTO 2.5.2): the parts under
//! `_xmlsignatures/` reached from the package's origin relationship, each an XML-DSig signature
//! whose `Manifest` lists the parts signed, as Microsoft Office and LibreOffice write them.
use ooxml::light_sort::LightSort as _;
use crate::crypto::Hash;
use crate::dsig::{self, esc, Problem, Reference, Resolver, Selector, Transform, DSIG, XADES};
use crate::package::{self, Package};
use crate::pkcs12::Identity;
use crate::report::{Report, Signature};
use crate::trust::Store;
use crate::xml::{Document, Element, Limits};
use crate::{base64, c14n, Error};

const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const ORIGIN: &str = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin";
const SIGNATURE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/signature";
const ORIGIN_CT: &str = "application/vnd.openxmlformats-package.digital-signature-origin";
const SIGNATURE_CT: &str = "application/vnd.openxmlformats-package.digital-signature-xmlsignature+xml";
const RELS_CT: &str = "application/vnd.openxmlformats-package.relationships+xml";
const OFFICE_NS: &str = "http://schemas.microsoft.com/office/2006/digsig";
const MAX_SIGNATURES: usize = 16;
/// Relationships that signatures leave out, as Office does: the document properties, the
/// thumbnail and the signatures themselves.
const UNSIGNED_RELS: &[&str] = &[
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties",
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties",
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail",
    ORIGIN,
];

/// What a new signature leaves out, as Office does.
fn unsigned(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    l == "[content_types].xml" || l.starts_with("_xmlsignatures/") || matches!(l.as_str(), "docprops/core.xml" | "docprops/app.xml" | "docprops/custom.xml") || l.starts_with("docprops/thumbnail.")
}

impl Layout {
    /// Parts that a signature does not cover by design: the content types, the properties,
    /// the thumbnail the package names, and the signatures with their origin. Any other part,
    /// also under `_xmlsignatures/`, has to be covered.
    fn exempt(&self, n: &str) -> bool {
        let l = package::normal(n);
        let is = |x: &str| package::normal(x) == l;
        let sig_rels = |p: &String| p.rsplit_once('/').is_some_and(|(d, f)| is(&format!("{d}/_rels/{f}.rels")));
        matches!(l.as_str(), "[content_types].xml" | "docprops/core.xml" | "docprops/app.xml" | "docprops/custom.xml")
            || self.thumbnail.as_deref().is_some_and(is)
            || (!self.origin.is_empty() && (is(&self.origin) || is(&self.origin_rels)))
            || self.parts.iter().any(|p| is(p) || sig_rels(p))
    }
}

pub fn is_signed<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|n| n.to_ascii_lowercase().starts_with("_xmlsignatures/") && n.to_ascii_lowercase().ends_with(".xml") && !n.contains("_rels/"))
}

/// The relationships of a part, (Id, Type, Target, TargetMode).
fn relationships(b: &[u8]) -> Result<Vec<(String, String, String, String)>, Error> {
    let d = Document::parse(b, Limits::PART)?;
    if !d.root.is(RELS_NS, "Relationships") {
        return Err(Error::Malformed("relationships".into()));
    }
    Ok(d.root
        .children_named(RELS_NS, "Relationship")
        .map(|r| {
            let a = |n: &str| r.attr(n).unwrap_or("").to_string();
            (a("Id"), a("Type"), a("Target"), r.attr("TargetMode").unwrap_or("Internal").to_string())
        })
        .collect())
}

/// The relationships of a signed part, read strictly: readers that look only at local names
/// would also take a `Relationship` of another namespace, or an `x:Id`, and a part where they
/// could differ from what was signed is taken as changed.
fn strict_relationships(b: &[u8]) -> Option<Vec<(String, String, String, String)>> {
    let d = Document::parse(b, Limits::PART).ok()?;
    if !d.root.is(RELS_NS, "Relationships") || !d.root.start.attrs.is_empty() {
        return None;
    }
    let mut v: Vec<(String, String, String, String)> = vec![];
    for r in d.root.elements() {
        if !r.is(RELS_NS, "Relationship") || r.elements().next().is_some() {
            return None;
        }
        let mut seen = vec![];
        for a in &r.start.attrs {
            if !a.ns.is_empty() || !matches!(a.name.as_str(), "Id" | "Type" | "Target" | "TargetMode") || seen.contains(&a.name.as_str()) {
                return None;
            }
            seen.push(a.name.as_str());
        }
        let (Some(id), Some(ty), Some(target)) = (r.attr("Id"), r.attr("Type"), r.attr("Target")) else { return None };
        let mode = r.attr("TargetMode").unwrap_or("Internal");
        if !matches!(mode, "Internal" | "External") || v.iter().any(|x| x.0 == id) {
            return None;
        }
        v.push((id.to_string(), ty.to_string(), target.to_string(), mode.to_string()));
    }
    Some(v)
}

/// The relationship transform: the selected relationships, sorted by Id, as XML; and each
/// relationship a signature should cover, with whether this one selects it.
fn relationship_transform(b: &[u8], sel: &[Selector]) -> Result<(Vec<u8>, Vec<(String, bool)>), Problem> {
    let mut rels = strict_relationships(b).ok_or(Problem::Changed)?;
    let picked = |r: &(String, String, String, String)| sel.iter().any(|s| matches!(s, Selector::Id(i) if *i == r.0) || matches!(s, Selector::Type(t) if *t == r.1));
    let seen: Vec<(String, bool)> = rels.iter().filter(|r| !UNSIGNED_RELS.contains(&r.1.as_str())).map(|r| (r.0.clone(), picked(r))).collect();
    rels.retain(picked);
    rels.light_sort_by(|a, b| a.0.cmp(&b.0));
    let mut s = format!("<Relationships xmlns=\"{RELS_NS}\">");
    for (id, ty, target, mode) in rels {
        s.push_str(&format!("<Relationship Id=\"{}\" Target=\"{}\" TargetMode=\"{}\" Type=\"{}\"></Relationship>", esc(&id), esc(&target), esc(&mode), esc(&ty)));
    }
    s.push_str("</Relationships>");
    Ok((s.into_bytes(), seen))
}

/// The content type of each part, from `[Content_Types].xml`.
struct Types {
    defaults: Vec<(String, String)>,
    overrides: Vec<(String, String)>,
}

impl Types {
    fn read(pkg: &mut Package) -> Types {
        let mut t = Types { defaults: vec![], overrides: vec![] };
        let Ok(b) = pkg.read("[Content_Types].xml", package::MAX_SIGNATURE_PART) else { return t };
        let Ok(d) = Document::parse(&b, Limits::PART) else { return t };
        for e in d.root.elements() {
            let ct = e.attr("ContentType").unwrap_or("").to_string();
            match (e.ns(), e.local()) {
                (CT_NS, "Default") => t.defaults.push((e.attr("Extension").unwrap_or("").to_ascii_lowercase(), ct)),
                (CT_NS, "Override") => t.overrides.push((package::normal(e.attr("PartName").unwrap_or("")), ct)),
                _ => {}
            }
        }
        t
    }
    fn of(&self, part: &str) -> Option<&str> {
        let n = package::normal(part);
        if let Some(o) = self.overrides.iter().find(|o| o.0 == n) {
            return Some(&o.1);
        }
        let ext = n.rsplit_once('.').map(|x| x.1)?;
        self.defaults.iter().find(|d| d.0 == ext).map(|d| d.1.as_str())
    }
}

struct Parts<'p, 'a> {
    pkg: &'p mut Package<'a>,
    types: &'p Types,
    /// The relationships of signed parts, as `part#Id`, and whether a reference selects them.
    rels: Vec<(String, bool)>,
    digests: &'p mut package::Digests,
}

impl Resolver for Parts<'_, '_> {
    fn digest(&mut self, r: &Reference) -> Result<Vec<u8>, Problem> {
        let n = package::part_name(&r.uri, true).ok_or(Problem::Missing)?;
        if n.to_ascii_lowercase().starts_with("_xmlsignatures/") {
            return Err(Problem::Missing);
        }
        // The content type the reference names must be the one the package says.
        if let Some(q) = r.uri.split_once('?').map(|x| x.1) {
            let want = q.strip_prefix("ContentType=").ok_or(Problem::Unsupported("query of a reference".into()))?;
            if self.types.of(&n) != Some(want) {
                return Err(Problem::Changed);
            }
        }
        match r.transforms.as_slice() {
            [Transform::Relationships(sel), rest @ ..] => {
                // Small parts, read for each signature: which relationships it leaves out
                // is what matters.
                self.digests.charge()?;
                let b = self.pkg.read(&n, package::MAX_SIGNATURE_PART)?;
                let (t, seen) = relationship_transform(&b, sel)?;
                self.rels.extend(seen.into_iter().take(4096).map(|(id, on)| (format!("{n}#{id}"), on)));
                let r2 = Reference { transforms: rest.to_vec(), ..r.clone() };
                if rest.is_empty() {
                    // The output of the transform is a node set: canonicalized all the same.
                    let r3 = Reference { transforms: vec![Transform::C14n(c14n::Method::INCLUSIVE, vec![])], ..r.clone() };
                    return package::digest_part(&r3, &t);
                }
                package::digest_part(&r2, &t)
            }
            _ => {
                let pkg = &mut *self.pkg;
                self.digests.get(&n, r, |limit| {
                    let b = pkg.read(&n, limit)?;
                    Ok((package::digest_part(r, &b)?, b.len() as u64))
                })
            }
        }
    }
}

/// The signature parts, from the origin.
fn signature_parts(pkg: &mut Package) -> Result<Vec<String>, Error> {
    Ok(signature_layout(pkg)?.parts)
}

/// Where the signatures are: the origin part, its relationships, the signature parts, and the
/// thumbnail of the package (the only parts besides the properties that signatures leave out).
#[derive(Default)]
struct Layout {
    origin: String,
    origin_rels: String,
    parts: Vec<String>,
    thumbnail: Option<String>,
}

fn signature_layout(pkg: &mut Package) -> Result<Layout, Error> {
    let rels = pkg.read("_rels/.rels", package::MAX_SIGNATURE_PART).map_err(|_| Error::Malformed("no package relationships".into()))?;
    let rels = relationships(&rels)?;
    let mut out = Layout::default();
    let thumbnails: Vec<&(String, String, String, String)> = rels.iter().filter(|r| r.1 == UNSIGNED_RELS[3] && r.3 == "Internal").collect();
    if let [t] = thumbnails.as_slice() {
        out.thumbnail = package::part_name(&t.2, true);
    }
    let Some(origin) = rels.into_iter().find(|r| r.1 == ORIGIN && r.3 == "Internal") else { return Ok(out) };
    let origin = package::part_name(&origin.2, true).ok_or_else(|| Error::Malformed("origin".into()))?;
    let (dir, file) = origin.rsplit_once('/').unwrap_or(("", &origin));
    let orels = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
    (out.origin, out.origin_rels) = (origin.clone(), orels.clone());
    let Ok(b) = pkg.read(&orels, package::MAX_SIGNATURE_PART) else { return Ok(out) };
    let mut v = vec![];
    for r in relationships(&b)?.into_iter().filter(|r| r.1 == SIGNATURE_REL && r.3 == "Internal") {
        let t = ooxml::resolve(dir, &r.2);
        // As stored in the ZIP, whatever case the relationship uses.
        if let Some(n) = pkg.names.iter().find(|n| package::normal(n) == package::normal(&t)) {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
    }
    out.parts = v;
    Ok(out)
}

pub fn verify(b: &[u8], store: Option<&Store>, now: i64) -> Report {
    match verify_inner(b, store, now) {
        Ok(r) => r,
        Err(e) => Report { problem: Some(e.to_string()), ..Default::default() },
    }
}

fn verify_inner(b: &[u8], store: Option<&Store>, now: i64) -> Result<Report, Error> {
    let mut pkg = Package::open(b)?;
    if !is_signed(pkg.names.iter().map(String::as_str)) {
        return Ok(Report::default());
    }
    let types = Types::read(&mut pkg);
    let layout = signature_layout(&mut pkg)?;
    let parts = &layout.parts;
    if parts.is_empty() {
        return Err(Error::Malformed("signature parts that the package does not list".into()));
    }
    let mut report = Report::default();
    let mut digests = package::Digests::default();
    report.skipped = parts.len().saturating_sub(MAX_SIGNATURES);
    for p in parts.iter().take(MAX_SIGNATURES) {
        let x = pkg.read(p, package::MAX_SIGNATURE_PART).map_err(|_| Error::Malformed("signature part".into()))?;
        let doc = Document::parse(&x, Limits::SIGNATURE)?;
        let mut res = Parts { pkg: &mut pkg, types: &types, rels: vec![], digests: &mut digests };
        let mut c = dsig::check(&doc.root, &doc.root, &mut res);
        // The parts are listed in a Manifest inside a checked Object.
        let ids = dsig::identifiers(&doc.root);
        let mut manifests = 0;
        for o in doc.root.children_named(DSIG, "Object") {
            let Some(id) = o.attr("Id") else { continue };
            if !c.checked_ids.iter().any(|x| x == id) {
                continue;
            }
            if ids.iter().filter(|x| x.0 == id).count() != 1 {
                continue;
            }
            for m in o.children_named(DSIG, "Manifest") {
                manifests += 1;
                for r in m.elements() {
                    if !r.is(DSIG, "Reference") || c.references.len() > 4096 {
                        c.problem = Some("strange content in a Manifest".into());
                        continue;
                    }
                    match dsig::reference(r) {
                        Ok(Ok(r)) => {
                            let d = res.digest(&r);
                            let ok = match d {
                                Ok(d) if d == r.digest => Ok(()),
                                Ok(_) => Err(Problem::Changed),
                                Err(p) => Err(p),
                            };
                            c.weak |= r.hash == Hash::Sha1;
                            c.references.push((r, ok));
                        }
                        Ok(Err((uri, p))) => c.references.push((Reference { uri, kind: None, transforms: vec![], hash: Hash::Sha256, digest: vec![] }, Err(p))),
                        Err(e) => c.problem = Some(e.to_string()),
                    }
                }
            }
        }
        if manifests > 1 {
            c.problem = Some("more than one Manifest".into());
        }
        let covered: Vec<String> = c.covered().iter().filter_map(|u| package::part_name(u, true)).collect();
        let left: Vec<String> = res.rels.iter().filter(|r| !r.1 && !res.rels.iter().any(|x| x.1 && x.0 == r.0)).map(|r| r.0.clone()).collect();
        let mut uncovered: Vec<String> = pkg.names.iter().filter(|n| !layout.exempt(n) && !covered.iter().any(|c| c == *n)).cloned().collect();
        for l in left {
            if !uncovered.contains(&l) {
                uncovered.push(l);
            }
        }
        report.signatures.push(Signature::from_checked(&c, uncovered, store, now));
    }
    Ok(report)
}

/// Inserts `s` before the last end tag of an XML text.
fn before_end(xml: &[u8], s: &str) -> Result<Vec<u8>, Error> {
    let t = std::str::from_utf8(xml).map_err(|_| Error::Malformed("not UTF-8".into()))?;
    let at = t.rfind("</").ok_or_else(|| Error::Malformed("no end tag".into()))?;
    Ok(format!("{}{s}{}", &t[..at], &t[at..]).into_bytes())
}

/// Signs an OOXML package with the key of `id`, the way Office does (XAdES-BES).
pub fn sign(b: &[u8], id: &Identity, o: &crate::odf::Options) -> Result<Vec<u8>, Error> {
    let mut pkg = Package::open(b)?;
    let mut out = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| Error::Malformed(e.to_string()))?;
    let types = Types::read(&mut pkg);
    // Where the signatures go, and the name of this one.
    let existing = signature_parts(&mut pkg)?;
    let n = (1..).find(|i| !pkg.names.iter().any(|x| package::normal(x) == format!("_xmlsignatures/sig{i}.xml"))).unwrap_or(1);
    let sig_name = format!("_xmlsignatures/sig{n}.xml");
    let root_rels = pkg.read("_rels/.rels", package::MAX_SIGNATURE_PART).map_err(|_| Error::Malformed("no package relationships".into()))?;
    let has_origin = relationships(&root_rels)?.iter().any(|r| r.1 == ORIGIN);
    if !has_origin {
        let used = relationships(&root_rels)?;
        let rid = (1..).map(|i| format!("rIdSig{i}")).find(|r| !used.iter().any(|u| &u.0 == r)).unwrap_or_default();
        out.set("_rels/.rels", before_end(&root_rels, &format!("<Relationship Id=\"{rid}\" Type=\"{ORIGIN}\" Target=\"_xmlsignatures/origin.sigs\"/>"))?);
        out.set("_xmlsignatures/origin.sigs", vec![]);
    }
    let orels = "_xmlsignatures/_rels/origin.sigs.rels";
    let mut rels = match pkg.read(orels, package::MAX_SIGNATURE_PART) {
        Ok(b) if !existing.is_empty() || has_origin => b,
        _ => format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"{RELS_NS}\"></Relationships>").into_bytes(),
    };
    rels = before_end(&rels, &format!("<Relationship Id=\"rId{}\" Type=\"{SIGNATURE_REL}\" Target=\"sig{n}.xml\"/>", package::random_id()))?;
    out.set(orels, rels);
    let ct = pkg.read("[Content_Types].xml", package::MAX_SIGNATURE_PART).map_err(|_| Error::Malformed("no content types".into()))?;
    let mut add = String::new();
    if !types.defaults.iter().any(|d| d.0 == "sigs") {
        add.push_str(&format!("<Default Extension=\"sigs\" ContentType=\"{ORIGIN_CT}\"/>"));
    }
    add.push_str(&format!("<Override PartName=\"/{sig_name}\" ContentType=\"{SIGNATURE_CT}\"/>"));
    out.set("[Content_Types].xml", before_end(&ct, &add)?);
    // The manifest: every part but the unsigned ones; relationships through the transform.
    let hash = Hash::Sha256;
    let mut manifest = String::new();
    for name in pkg.names.clone().iter().filter(|n| !unsigned(n)) {
        let Some(ctype) = types.of(name).map(str::to_string) else { continue };
        let data = pkg.read(name, package::MAX_PART).map_err(|_| Error::Malformed(format!("part {name}")))?;
        let uri = format!("/{}?ContentType={ctype}", package::uri_of(name));
        let (transforms, digest) = if ctype == RELS_CT {
            let rels = relationships(&data)?;
            let keep: Vec<Selector> = rels.iter().filter(|r| !UNSIGNED_RELS.contains(&r.1.as_str())).map(|r| Selector::Id(r.0.clone())).collect();
            let t = relationship_transform(&data, &keep).map_err(|_| Error::Malformed("relationships".into()))?.0;
            let mut h = hash.hasher();
            c14n::document(&t, c14n::Method::INCLUSIVE, &[], &mut h)?;
            let refs: String = keep.iter().map(|s| if let Selector::Id(i) = s { format!("<mdssi:RelationshipReference xmlns:mdssi=\"{}\" SourceId=\"{}\"/>", dsig::MDSSI, esc(i)) } else { String::new() }).collect();
            (format!("<Transforms><Transform Algorithm=\"{}\">{refs}</Transform><Transform Algorithm=\"{}\"/></Transforms>", dsig::RELATIONSHIP_TRANSFORM, c14n::C14N), h.finish())
        } else {
            (String::new(), hash.digest(&data))
        };
        manifest.push_str(&format!("<Reference URI=\"{}\">{transforms}<DigestMethod Algorithm=\"{}\"/><DigestValue>{}</DigestValue></Reference>", esc(&uri), hash.uri(), base64::encode(&digest)));
    }
    let cert = &id.cert;
    let issuer_serial = format!("<X509IssuerName>{}</X509IssuerName><X509SerialNumber>{}</X509SerialNumber>", esc(&cert.issuer.rfc4514()), cert.serial_decimal());
    let time = crate::date::iso(o.now);
    let comments = esc(o.description.as_deref().unwrap_or(""));
    let objects = format!(
        "<Object Id=\"idPackageObject\"><Manifest>{manifest}</Manifest><SignatureProperties><SignatureProperty Id=\"idSignatureTime\" Target=\"#idPackageSignature\"><mdssi:SignatureTime xmlns:mdssi=\"{}\"><mdssi:Format>YYYY-MM-DDThh:mm:ssTZD</mdssi:Format><mdssi:Value>{time}</mdssi:Value></mdssi:SignatureTime></SignatureProperty></SignatureProperties></Object>\
<Object Id=\"idOfficeObject\"><SignatureProperties><SignatureProperty Id=\"idOfficeV1Details\" Target=\"#idPackageSignature\"><SignatureInfoV1 xmlns=\"{OFFICE_NS}\"><SetupID></SetupID><SignatureText></SignatureText><SignatureImage/><SignatureComments>{comments}</SignatureComments><WindowsVersion>10.0</WindowsVersion><OfficeVersion>16.0</OfficeVersion><ApplicationVersion>16.0</ApplicationVersion><Monitors>1</Monitors><HorizontalResolution>1920</HorizontalResolution><VerticalResolution>1080</VerticalResolution><ColorDepth>32</ColorDepth><SignatureProviderId>{{00000000-0000-0000-0000-000000000000}}</SignatureProviderId><SignatureProviderUrl></SignatureProviderUrl><SignatureProviderDetails>9</SignatureProviderDetails><SignatureType>1</SignatureType></SignatureInfoV1></SignatureProperty></SignatureProperties></Object>\
<Object><xd:QualifyingProperties xmlns:xd=\"{XADES}\" Target=\"#idPackageSignature\"><xd:SignedProperties Id=\"idSignedProperties\"><xd:SignedSignatureProperties><xd:SigningTime>{time}</xd:SigningTime><xd:SigningCertificate><xd:Cert><xd:CertDigest><DigestMethod Algorithm=\"{}\"/><DigestValue>{}</DigestValue></xd:CertDigest><xd:IssuerSerial>{issuer_serial}</xd:IssuerSerial></xd:Cert></xd:SigningCertificate><xd:SignaturePolicyIdentifier><xd:SignaturePolicyImplied/></xd:SignaturePolicyIdentifier></xd:SignedSignatureProperties></xd:SignedProperties></xd:QualifyingProperties></Object>",
        dsig::MDSSI,
        hash.uri(),
        base64::encode(&cert.fingerprint(hash)),
    );
    let scheme = id.key.scheme();
    let mut certs = format!("<X509Data><X509Certificate>{}</X509Certificate></X509Data>", base64::encode(&cert.der));
    for c in &id.chain {
        certs.push_str(&format!("<X509Data><X509Certificate>{}</X509Certificate></X509Data>", base64::encode(&c.der)));
    }
    let whole = |info: &str, value: &str| {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Signature xmlns=\"{DSIG}\" Id=\"idPackageSignature\">{info}<SignatureValue>{value}</SignatureValue><KeyInfo>{certs}</KeyInfo>{objects}</Signature>")
    };
    let draft = whole("<SignedInfo/>", "");
    let d = Document::parse(draft.as_bytes(), Limits::SIGNATURE)?;
    let mut digests = std::collections::HashMap::new();
    d.root.walk(&mut |e| {
        if let Some(i) = e.attr("Id").filter(|i| matches!(*i, "idPackageObject" | "idOfficeObject" | "idSignedProperties")) {
            digests.insert(i.to_string(), base64::encode(&hash.digest(&c14n::element(e, c14n::Method::INCLUSIVE, &[], false))));
        }
    });
    let get = |k: &str| digests.get(k).cloned().unwrap_or_default();
    let h = hash.uri();
    let info = format!(
        "<SignedInfo><CanonicalizationMethod Algorithm=\"{c}\"/><SignatureMethod Algorithm=\"{}\"/>\
<Reference Type=\"http://www.w3.org/2000/09/xmldsig#Object\" URI=\"#idPackageObject\"><DigestMethod Algorithm=\"{h}\"/><DigestValue>{}</DigestValue></Reference>\
<Reference Type=\"http://www.w3.org/2000/09/xmldsig#Object\" URI=\"#idOfficeObject\"><DigestMethod Algorithm=\"{h}\"/><DigestValue>{}</DigestValue></Reference>\
<Reference Type=\"{}\" URI=\"#idSignedProperties\"><Transforms><Transform Algorithm=\"{c}\"/></Transforms><DigestMethod Algorithm=\"{h}\"/><DigestValue>{}</DigestValue></Reference></SignedInfo>",
        scheme.uri(),
        get("idPackageObject"),
        get("idOfficeObject"),
        dsig::SIGNED_PROPERTIES_TYPE,
        get("idSignedProperties"),
        c = c14n::C14N,
    );
    let draft = whole(&info, "");
    let d = Document::parse(draft.as_bytes(), Limits::SIGNATURE)?;
    let si = d.root.child(DSIG, "SignedInfo").ok_or_else(|| Error::Malformed("lost SignedInfo".into()))?;
    let value = id.key.sign(&scheme.hash().digest(&c14n::element(si, c14n::Method::INCLUSIVE, &[], false)), false)?;
    out.set(&sig_name, whole(&info, &base64::encode(&value)).into_bytes());
    out.write().map_err(|e| Error::Malformed(e.to_string()))
}

/// Takes the elements of one kind out of an XML text when `drop` says so (for relationships
/// and content types, which are written by programs and simple).
fn drop_elements(xml: &[u8], tag: &str, drop: impl Fn(&Element) -> bool) -> Result<Vec<u8>, Error> {
    let t = std::str::from_utf8(xml).map_err(|_| Error::Malformed("not UTF-8".into()))?;
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    let open = format!("<{tag}");
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        if !after.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>') {
            out.push_str(&rest[..i + open.len()]);
            rest = after;
            continue;
        }
        let gt = after.find('>').ok_or_else(|| Error::Malformed("unterminated tag".into()))?;
        let mut end = i + open.len() + gt + 1;
        if !after[..gt].ends_with('/') {
            let close = format!("</{tag}>");
            end = rest[end..].find(&close).map(|e| end + e + close.len()).ok_or_else(|| Error::Malformed("unterminated element".into()))?;
        }
        let elem = &rest[i..end];
        let wrapped = format!("<r xmlns=\"{RELS_NS}\">{elem}</r>");
        let gone = Document::parse(wrapped.as_bytes(), Limits::SIGNATURE).ok().and_then(|d| d.root.elements().next().map(&drop)).unwrap_or(false);
        out.push_str(&rest[..i]);
        if !gone {
            out.push_str(elem);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    Ok(out.into_bytes())
}

/// The package without its signatures: the parts, the origin relationship and their types.
pub fn strip(b: Vec<u8>) -> Result<Vec<u8>, Error> {
    let pkg = Package::open(&b)?;
    let gone: Vec<String> = pkg.names.iter().filter(|n| n.to_ascii_lowercase().starts_with("_xmlsignatures/")).cloned().collect();
    drop(pkg);
    if gone.is_empty() {
        return Ok(b);
    }
    let mut q = ooxml::Package::from_bytes(b).map_err(|e| Error::Malformed(e.to_string()))?;
    for n in &gone {
        q.delete(n);
    }
    if let Ok(r) = q.part("_rels/.rels") {
        q.set("_rels/.rels", drop_elements(&r, "Relationship", |e| e.attr("Type") == Some(ORIGIN))?);
    }
    if let Ok(c) = q.part("[Content_Types].xml") {
        let c = drop_elements(&c, "Override", |e| e.attr("PartName").is_some_and(|p| p.to_ascii_lowercase().starts_with("/_xmlsignatures/")))?;
        q.set("[Content_Types].xml", c);
    }
    q.write().map_err(|e| Error::Malformed(e.to_string()))
}

#[cfg(test)]
mod tests;

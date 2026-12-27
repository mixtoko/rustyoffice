//! What the checks of a document's signatures come to, for the interface.
use crate::dsig::{Checked, Problem};
use crate::trust::{self, Store};
pub use crate::trust::{Reason, Trust};
use crate::x509::Certificate;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// The signature and everything it references check.
    Valid,
    /// It uses something not implemented here: it cannot be said whether it is valid.
    Unsupported,
    /// The signature value is right, but something signed has changed since.
    Changed,
    /// The signature itself is not right.
    Invalid,
}

/// What a PDF got after a signature, in incremental updates that leave its pages as they were.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Added {
    #[default]
    Nothing,
    /// Other signatures.
    Signatures,
    /// Metadata or data no reader shows.
    Other,
    /// Other signatures, valid, and with a box that is seen over a page.
    Boxes,
}

#[derive(Clone, Debug)]
pub struct Signature {
    /// Who signed: the common name of the certificate that made the signature (or that the
    /// signature names, if none did).
    pub signer: String,
    pub issuer: String,
    pub cert: Option<Certificate>,
    pub time: Option<i64>,
    /// The time had no zone (LibreOffice writes the signer's local clock): show it as it is.
    pub time_local: bool,
    pub status: Status,
    /// Made or certified with SHA-1 or an RSA key under 2048 bits.
    pub weak: bool,
    pub trust: Trust,
    /// The parts of the package no checked reference covers.
    pub uncovered: Vec<String>,
    /// The comment of whoever signed.
    pub description: Option<String>,
    /// Signed with XAdES properties (LibreOffice and Office write them).
    pub xades: bool,
    /// Why it is not valid, in English, for the details.
    pub detail: Option<String>,
    /// A PDF: what was appended to the file after this signature.
    pub added: Added,
}

impl Signature {
    pub fn from_checked(c: &Checked, uncovered: Vec<String>, store: Option<&Store>, now: i64) -> Signature {
        let cert = c.signer.clone().or_else(|| c.certs.first().cloned());
        let refs_problem = c.references.iter().find_map(|r| r.1.as_ref().err());
        let (status, detail) = if !c.value_ok {
            (Status::Invalid, Some(if c.certs.is_empty() { "no certificate".to_string() } else { "the signature value does not match".to_string() }))
        } else if let Some(p) = &c.problem {
            (Status::Invalid, Some(p.clone()))
        } else {
            match refs_problem {
                None => (Status::Valid, None),
                Some(Problem::Unsupported(w)) => (Status::Unsupported, Some(w.clone())),
                Some(Problem::Changed) | Some(Problem::Missing) => {
                    let which: Vec<&str> = c.references.iter().filter(|r| r.1.is_err()).map(|r| r.0.uri.as_str()).take(8).collect();
                    (Status::Changed, Some(format!("changed: {}", which.join(", "))))
                }
            }
        };
        let trust = match (&c.signer, status) {
            (Some(s), Status::Valid | Status::Changed) => trust::check(s, &c.certs, store, now),
            _ => Trust::Unchecked,
        };
        Signature {
            signer: cert.as_ref().map(|c| c.subject.display()).unwrap_or_default(),
            issuer: cert.as_ref().map(|c| c.issuer.display()).unwrap_or_default(),
            cert,
            time: c.time,
            time_local: c.time_local,
            status,
            weak: c.weak || c.certs.iter().filter(|x| !x.self_issued()).any(Certificate::weak),
            trust,
            uncovered,
            description: c.description.clone(),
            xades: c.xades,
            detail,
            added: Added::Nothing,
        }
    }
    /// The certificate is outside its validity now.
    pub fn expired(&self, now: i64) -> bool {
        self.cert.as_ref().is_some_and(|c| !c.valid_at(now))
    }
}

/// The signatures of a document.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub signatures: Vec<Signature>,
    /// The signatures could not be read at all.
    pub problem: Option<String>,
    /// Signatures beyond those checked (a document has at most 16).
    pub skipped: usize,
    /// A PDF has a signature that is no longer one of the document: an update left it out.
    pub removed: bool,
    /// The signatures of a PDF file (shown in RustyDraw as a drawing converted from it).
    pub pdf: bool,
}

impl Report {
    pub fn is_signed(&self) -> bool {
        !self.signatures.is_empty() || self.problem.is_some() || self.removed
    }
    /// The worst status of all.
    pub fn worst(&self) -> Option<Status> {
        if self.problem.is_some() {
            return Some(Status::Invalid);
        }
        let skipped = (self.skipped > 0).then_some(Status::Unsupported);
        self.signatures.iter().map(|s| s.status).chain(skipped).max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SHA-1 or a short RSA key anywhere is weak, in the signature or in the chain.
    #[test]
    fn weak_algorithms_are_noticed() {
        let all = Certificate::from_pem(&std::fs::read_to_string(format!("{}/tests/data/trust-cases.pem", env!("CARGO_MANIFEST_DIR"))).unwrap());
        let weak = all.iter().find(|c| c.subject.get("CN") == Some("weak")).unwrap().clone();
        let mail = all.iter().find(|c| c.subject.get("CN") == Some("mail")).unwrap().clone();
        let c = Checked { certs: vec![mail.clone()], value_ok: true, signer: Some(mail.clone()), ..Default::default() };
        assert!(!Signature::from_checked(&c, vec![], None, 0).weak);
        let c = Checked { certs: vec![mail.clone(), weak], value_ok: true, signer: Some(mail.clone()), ..Default::default() };
        assert!(Signature::from_checked(&c, vec![], None, 0).weak);
        let c = Checked { certs: vec![mail.clone()], value_ok: true, signer: Some(mail), weak: true, ..Default::default() };
        assert!(Signature::from_checked(&c, vec![], None, 0).weak);
    }
}

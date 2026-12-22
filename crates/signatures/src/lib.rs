//! Digital signatures of documents.
//!
//! Verifies the signatures of ODF packages (`META-INF/documentsignatures.xml`) and OOXML
//! packages (`_xmlsignatures/`), both XML-DSig with XAdES, and of PDF files (PAdES, CMS), and
//! signs all three with the key and certificate of a PKCS#12 file. Everything comes from untrusted files: sizes and
//! nesting are bounded, nothing panics, and nothing is fetched from the network (no OCSP, no
//! CRL), so revocation is never known.
//!
//! What a report says is signed is exactly what was hashed and checked: same-document
//! references only reach elements inside the signature being checked, identifiers must be
//! unique, and the parts of a package that no reference covers are listed.
pub mod base64;
pub mod c14n;
pub mod cms;
pub mod crypto;
pub mod date;
pub mod der;
pub mod dsig;
pub mod odf;
mod oid;
pub mod package;
pub mod pades;
pub mod ooxml;
pub mod pkcs12;
pub mod report;
pub mod trust;
pub mod x509;
pub mod xml;
#[cfg(test)]
mod testing;

pub use report::{Added, Report, Signature, Status, Trust};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The password does not open the .p12 file.
    WrongPassword,
    /// Something this code does not implement; the text says what.
    Unsupported(String),
    /// Broken, truncated or not what it should be.
    Malformed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::WrongPassword => write!(f, "wrong password"),
            Error::Unsupported(s) => write!(f, "unsupported: {s}"),
            Error::Malformed(s) => write!(f, "malformed: {s}"),
        }
    }
}

/// Whether a package (ODF or OOXML) carries document signatures, from its entries only.
pub fn is_signed(b: &[u8]) -> bool {
    package::Package::open(b).is_ok_and(|p| odf::is_signed(p.names.iter().map(String::as_str)) || ooxml::is_signed(p.names.iter().map(String::as_str)))
}

/// The same for a file, reading only its list of entries: what opening an unsigned document
/// costs, so that it stays the same.
pub fn file_is_signed(path: &std::path::Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else { return false };
    let mut magic = [0; 4];
    if f.read_exact(&mut magic).is_err() || &magic != b"PK\x03\x04" {
        return false;
    }
    let Ok(z) = zip::ZipArchive::new(Box::new(std::io::BufReader::new(f)) as Box<dyn ::ooxml::Font>) else { return false };
    if z.len() > package::MAX_ENTRIES {
        return false;
    }
    let names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect();
    odf::is_signed(names.iter().map(String::as_str)) || ooxml::is_signed(names.iter().map(String::as_str))
}

fn is_odf(b: &[u8]) -> bool {
    package::Package::open(b).is_ok_and(|p| p.has("META-INF/manifest.xml") || p.has("mimetype"))
}

/// Checks the signatures of a document. `store`: the roots to trust (`trust::system()`).
pub fn verify(b: &[u8], store: Option<&trust::Store>, now: i64) -> Report {
    if pades::is_pdf(b) {
        pades::verify(b, store, now)
    } else if is_odf(b) {
        odf::verify(b, store, now)
    } else {
        ooxml::verify(b, store, now)
    }
}

/// Adds a signature with the key and certificate of a .p12 file.
pub fn sign(b: &[u8], id: &pkcs12::Identity, o: &odf::Options) -> Result<Vec<u8>, Error> {
    if pades::is_pdf(b) {
        pades::sign(b, id, o)
    } else if is_odf(b) {
        odf::sign(b, id, o)
    } else {
        ooxml::sign(b, id, o)
    }
}

/// The document without its signatures, for saving it after a change.
pub fn strip(b: Vec<u8>) -> Result<Vec<u8>, Error> {
    if is_odf(&b) {
        odf::strip(b)
    } else {
        ooxml::strip(b)
    }
}

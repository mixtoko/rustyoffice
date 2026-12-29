//! Legacy binary Office formats (Word 97-2003, Excel 97-2003 and PowerPoint 97-2003).
//!
//! As with ODF, the engines only speak OOXML: here a `.doc`, `.xls`, `.xlsb` or `.ppt` is translated
//! in memory into its modern equivalent. Reading only: on save, the app offers the
//! modern format. Whatever is not translated is reported in `warnings`.
mod art;
pub mod cfb;
pub mod doc;
pub mod modify;
mod write;
mod filters;
pub mod ole;
mod reading;
pub mod ppt;
mod placed;
pub mod protected;
pub mod rtf;
pub mod xls;
pub mod xlsb;

pub use odf::{Converted, ConvResult};
pub use reading::cp1252_byte;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Sheet,
    Presentation,
    /// Password protected: an encrypted OOXML (which also comes in a compound file) or a
    /// legacy binary (`protected::kind` tells which).
    Encrypted,
}

/// Signature of an OLE compound file (CFB).
pub const CFB_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Larger files are not opened: a real .xls or .doc rarely exceeds a few tens of MB.
pub const MAX_FILE: usize = 512 << 20;

pub(crate) const ENCRYPTED_MSG: &str = "El archivo tiene contraseña.";

/// Kind of a legacy binary file, from its contents, or `None` if it is not one.
pub fn kind(b: &[u8]) -> Option<Kind> {
    if !b.starts_with(&CFB_MAGIC) {
        return None;
    }
    let c = cfb::Cfb::open(b).ok()?;
    if c.find("EncryptedPackage").is_some() || c.find("EncryptedSummary").is_some() {
        return Some(Kind::Encrypted);
    }
    if let Some(i) = c.find("Workbook").or_else(|| c.find("Book")) {
        let w = c.read(i)?;
        return Some(if xls::encrypted(&w) { Kind::Encrypted } else { Kind::Sheet });
    }
    if let Some(i) = c.find("WordDocument") {
        let w = c.read(i)?;
        return Some(if doc::encrypted(&w) { Kind::Encrypted } else { Kind::Text });
    }
    if c.find("PowerPoint Document").is_some() {
        return Some(if ppt::encrypted(&c) { Kind::Encrypted } else { Kind::Presentation });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kind_by_streams() {
        assert_eq!(kind(b"no es nada"), None);
        let f = cfb::tests::create(&[("EncryptedPackage", b"x"), ("EncryptionInfo", b"y")]);
        assert_eq!(kind(&f), Some(Kind::Encrypted));
        let f = cfb::tests::create(&[("PowerPoint Document", b"x")]);
        assert_eq!(kind(&f), Some(Kind::Presentation));
        // BIFF8 BOF and then FILEPASS: encrypted.
        let mut w = vec![0x09, 0x08, 4, 0, 0, 6, 5, 0];
        w.extend_from_slice(&[0x2F, 0, 2, 0, 1, 0]);
        let f = cfb::tests::create(&[("Workbook", &w)]);
        assert_eq!(kind(&f), Some(Kind::Encrypted));
        let f = cfb::tests::create(&[("Workbook", &w[..8])]);
        assert_eq!(kind(&f), Some(Kind::Sheet));
        let mut d = vec![0u8; 64];
        d[0] = 0xEC;
        d[1] = 0xA5;
        let f = cfb::tests::create(&[("WordDocument", &d)]);
        assert_eq!(kind(&f), Some(Kind::Text));
        d[0x0B] = 0x01;
        let f = cfb::tests::create(&[("WordDocument", &d)]);
        assert_eq!(kind(&f), Some(Kind::Encrypted));
    }
}

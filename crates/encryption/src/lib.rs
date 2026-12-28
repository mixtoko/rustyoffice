//! Password-protected documents: encrypted OOXML ([MS-OFFCRYPTO], a compound file around the
//! ZIP) and OpenDocument package encryption (per-entry or whole-package). Both decrypt to the
//! plain package the readers already know, and encrypt it back when saving. Legacy .doc, .xls
//! and .ppt files (`legacy`) are only decrypted.
//!
//! Passwords are taken as `&str` and never kept; derived keys live in buffers that are zeroed
//! when dropped. Inputs are untrusted: sizes and work factors are bounded, nothing panics.
mod cfb_writer;
pub mod legacy;
pub mod modify;
pub mod odf;
pub mod office;
pub mod pdf;
pub mod pdf_read;
mod primitives;
mod xml;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The password does not open the file.
    WrongPassword,
    /// Encrypted with something not implemented here; the text says what (for the log of the
    /// user's report, never shown as the whole message).
    Unsupported(String),
    /// Broken, truncated or tampered with.
    Damaged(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::WrongPassword => write!(f, "wrong password"),
            Error::Unsupported(s) => write!(f, "unsupported encryption: {s}"),
            Error::Damaged(s) => write!(f, "damaged encrypted file: {s}"),
        }
    }
}

/// What tells the bytes of a file from any others: their SHA-256, in hexadecimal.
pub fn fingerprint(b: &[u8]) -> String {
    primitives::Hash::Sha256.digest(&[b]).iter().map(|b| format!("{b:02x}")).collect()
}

pub type Result<T> = std::result::Result<T, Error>;

/// Largest plain package accepted (like `binario::MAX_ARCHIVO`).
pub const MAX_SIZE: usize = 512 << 20;

/// A password kept while its document is open: wiped from memory when dropped.
#[derive(Clone)]
pub struct Password(zeroize::Zeroizing<String>);

impl Password {
    /// Takes the string and wipes the original buffer.
    pub fn take(s: &mut String) -> Password {
        let p = Password(zeroize::Zeroizing::new(s.clone()));
        wipe(s);
        p
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        // Never printed, not even in a debug log.
        f.write_str("Password(…)")
    }
}

/// Overwrites a string with zeros and empties it (for the fields a password was typed in).
pub fn wipe(s: &mut String) {
    use zeroize::Zeroize;
    s.zeroize();
}

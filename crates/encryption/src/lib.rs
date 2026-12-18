//! Password-protected documents: encrypted OOXML ([MS-OFFCRYPTO], a compound file around the
//! ZIP) and OpenDocument package encryption (per-entry or whole-package). Both decrypt to the
//! plain package the readers already know, and encrypt it back when saving.
//!
//! Passwords are taken as `&str` and never kept; derived keys live in buffers that are zeroed
//! when dropped. Inputs are untrusted: sizes and work factors are bounded, nothing panics.
mod cfb_writer;
pub mod odf;
pub mod office;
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

pub type Result<T> = std::result::Result<T, Error>;

/// Largest plain package accepted (like `binario::MAX_ARCHIVO`).
pub const MAX_SIZE: usize = 512 << 20;

//! Password-protected files: decrypting them on reading and encrypting them again on saving.
//!
//! Whether a document is protected is kept in its tab (`Tab::password`): set when the file
//! is decrypted or saved with a password, cleared only by «Quitar la contraseña». Saving a
//! protected tab never writes it in the clear: `seal` encrypts it or fails.
//!
//! The readers only get a path, so the passwords typed for files being read are also kept in
//! a small key ring by file, which the tab state refreshes after every save.
//!
//! A password lives only in memory, in buffers wiped when dropped; it is never written to
//! disk, to the settings or to a log. Errors carry a marker, never the password.
use encryption::{legacy, odf, office, Error, Password};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Start of a read failure that asks for the password (none known for the file).
pub const NEEDS: char = '\u{2}';
/// Start of a read failure because the known password was wrong.
pub const WRONG: char = '\u{3}';

pub const NEEDS_TEXT: &str = "Este archivo está protegido con contraseña.";
pub const WRONG_TEXT: &str = "La contraseña no es correcta.";
pub const NO_INTEGRITY: &str = "El archivo cifrado no tiene comprobación de integridad: no se puede saber si alguien lo ha cambiado.";
pub const NO_TEMPLATE: &str = "Un documento con contraseña no se guarda como plantilla: las plantillas no llevan cifrado. Quítale antes la contraseña.";
pub const NO_ENCRYPTION: &str = "Este formato no admite contraseña: guárdalo como .docx, .xlsx, .pptx, .odt, .ods, .odp u .odg.";

/// The password of a protected document and how its file was encrypted.
#[derive(Clone)]
pub struct Protection {
    pub password: Password,
    /// The ODF file was encrypted as a whole package: saved again the same way.
    pub whole: bool,
    /// Keys derived from the password, once: shared by the copies of this protection.
    keys: Arc<Derived>,
}

#[derive(Default)]
struct Derived {
    office: Mutex<Option<Arc<office::Key>>>,
    odf: Mutex<Option<(bool, Arc<odf::Key>)>>,
}

impl Protection {
    pub fn new(password: Password, whole: bool) -> Protection {
        Protection { password, whole, keys: Default::default() }
    }
    /// The lock is held while deriving: whoever comes in the meantime waits for the result.
    fn office_key(&self) -> encryption::Result<Arc<office::Key>> {
        let mut k = self.keys.office.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = &*k {
            return Ok(k.clone());
        }
        Ok(k.insert(Arc::new(office::Key::new(self.password.as_str())?)).clone())
    }
    fn odf_key(&self) -> encryption::Result<Arc<odf::Key>> {
        let mut k = self.keys.odf.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, k)) = k.as_ref().filter(|k| k.0 == self.whole) {
            return Ok(k.clone());
        }
        let scheme = if self.whole { odf::Scheme::WholePackage } else { odf::Scheme::PerEntry };
        Ok(k.insert((self.whole, Arc::new(odf::Key::new(self.password.as_str(), scheme)?))).1.clone())
    }
    /// Whether encrypting a file (OpenDocument or not) needs no key derivation.
    pub fn is_ready(&self, to_odf: bool) -> bool {
        // Being derived right now counts as not ready.
        if to_odf {
            self.keys.odf.try_lock().is_ok_and(|k| k.as_ref().is_some_and(|k| k.0 == self.whole))
        } else {
            self.keys.office.try_lock().is_ok_and(|k| k.is_some())
        }
    }
    /// Derives the key, which takes a while: for another thread.
    pub fn prepare(&self, to_odf: bool) {
        let _ = if to_odf { self.odf_key().map(|_| ()) } else { self.office_key().map(|_| ()) };
    }
}

impl std::fmt::Debug for Protection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Protection(whole: {})", self.whole)
    }
}

struct Key {
    path: PathBuf,
    protection: Protection,
    /// Properties of the ODF package just decrypted (the translation leaves them out), so
    /// saving does not decrypt the file again to read them.
    props: Option<ooxml::properties::Properties>,
}

static KEYS: Mutex<Vec<Key>> = Mutex::new(Vec::new());

/// The same file always gives the same key: the folder resolved (links, `\\?\` on Windows)
/// and the name as it is, so a file that does not exist yet is named as it will be found.
fn normal(p: &Path) -> PathBuf {
    let absolute = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    match (absolute.parent().and_then(|d| d.canonicalize().ok()), absolute.file_name()) {
        (Some(d), Some(n)) => d.join(n),
        _ => absolute,
    }
}

fn keys() -> std::sync::MutexGuard<'static, Vec<Key>> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The password to read `path` with (typed in the prompt, or the tab's after a save).
pub fn remember(path: &Path, protection: Protection) {
    let path = normal(path);
    let mut k = keys();
    k.retain(|x| x.path != path);
    k.push(Key { path, protection, props: None });
}

/// The file is no longer open with its password: it is wiped from the key ring.
pub fn forget(path: &Path) {
    let mut k = keys();
    if k.is_empty() || path.as_os_str().is_empty() {
        return;
    }
    let path = normal(path);
    k.retain(|x| x.path != path);
}

/// Forgets the password of `path` if it is still `tried` (another may have been typed since).
fn forget_if(path: &Path, tried: &Protection) {
    let path = normal(path);
    keys().retain(|x| x.path != path || x.protection.password.as_str() != tried.password.as_str());
}

/// Whether a file has a password in the key ring: typed for it and not found wrong.
pub fn is_known(path: &Path) -> bool {
    lookup(path).is_some()
}

fn lookup(path: &Path) -> Option<Protection> {
    let k = keys();
    if k.is_empty() || path.as_os_str().is_empty() {
        return None;
    }
    let path = normal(path);
    k.iter().find(|x| x.path == path).map(|x| x.protection.clone())
}

/// After reading a tab: its protection (if a password was used for the file) and the
/// properties of the decrypted ODF package, if any.
pub fn opened(path: &Path) -> Option<(Protection, Option<ooxml::properties::Properties>)> {
    let mut k = keys();
    if k.is_empty() || path.as_os_str().is_empty() {
        return None;
    }
    let path = normal(path);
    k.iter_mut().find(|x| x.path == path).map(|x| (x.protection.clone(), x.props.take()))
}

/// After a save: the tab's file is now `new`, protected by `protection` (or not).
pub fn saved(old: &Path, new: &Path, protection: Option<&Protection>) {
    if normal(old) != normal(new) {
        forget(old);
    }
    match protection {
        Some(p) => remember(new, p.clone()),
        None => forget(new),
    }
}

/// Name of the mark left in a cache folder holding a PDF made from a protected document.
const PROTECTED_MARK: &str = "protected";

/// A PDF made from a protected document for the viewer: its folder is marked, so the cache
/// cleaning at the next start removes it at once (if this run ends without removing it).
pub fn mark_protected_copy(f: &Path) -> std::io::Result<()> {
    std::fs::write(f.with_file_name(PROTECTED_MARK), b"")
}

/// Removes such a PDF, with its folder when it is the marked one.
pub fn remove_protected_copy(f: &Path) {
    let _ = std::fs::remove_file(f);
    if let Some(d) = f.parent().filter(|d| is_protected_copy(d)) {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Whether a cache folder holds a copy of a protected document.
pub fn is_protected_copy(dir: &Path) -> bool {
    dir.join(PROTECTED_MARK).is_file()
}

/// Whether a file saved at `path` can carry a password. A name without one of these
/// extensions is either completed with the document's own (one of them) or is text, a web
/// page, CSV, PDF or an image, which cannot.
pub fn can_encrypt(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(
        ext.as_str(),
        "docx" | "docm" | "dotx" | "dotm" | "xlsx" | "xlsm" | "xltx" | "xltm" | "pptx" | "pptm" | "potx" | "potm" | "ppsx" | "ppsm" | "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg"
    )
}

/// Formats that are saved in the clear: what a protected document must not go to silently.
pub fn is_plain_format(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "txt" | "text" | "log" | "csv" | "tsv" | "tab" | "html" | "htm" | "xhtml" | "rtf" | "md" | "markdown" | "mkd" | "pdf" | "png" | "jpg" | "jpeg" | "svg" | "epub")
}

/// The protection a save writes with: the password just chosen (keeping the tab's scheme),
/// or the tab's own. A password chosen for a file that cannot carry one is refused.
pub fn for_save(pending: Option<Password>, tab: Option<&Protection>, dest: &Path) -> Result<Option<Protection>, &'static str> {
    if pending.is_some() && !can_encrypt(dest) {
        return Err(NO_ENCRYPTION);
    }
    Ok(pending.map(|password| Protection::new(password, tab.is_some_and(|t| t.whole))).or_else(|| tab.cloned()))
}

/// A read failed: the message for the tab. A wrong password leaves the key ring at once (the
/// tab that had the right one keeps its protection in `Tab::password`).
fn failure(e: Error, path: &Path, tried: &Protection) -> String {
    match e {
        Error::WrongPassword => {
            forget_if(path, tried);
            format!("{WRONG}{WRONG_TEXT}")
        }
        Error::Unsupported(s) => trf!("Este archivo usa un cifrado que RustyOffice no conoce ({}).", s),
        Error::Damaged(_) => "El archivo cifrado está dañado o se ha modificado.".into(),
    }
}

fn password_for(path: &Path) -> Result<Protection, String> {
    lookup(path).ok_or_else(|| format!("{NEEDS}{NEEDS_TEXT}"))
}

/// An encrypted OOXML compound file: its plain package with the known password. `None` if
/// the compound file is not one (a legacy binary, for `open_legacy`).
pub fn open_office(path: &Path, b: &[u8]) -> Option<Result<(Vec<u8>, Vec<String>), String>> {
    if !office::is_encrypted_package(b) {
        return None;
    }
    // Excel's default password: a workbook that only protects its structure. As in a .xls, it
    // needs no password, and is not a protected document.
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "xlsx" | "xlsm" | "xltx" | "xltm") && lookup(path).is_none() {
        if let Ok((z, integrity)) = office::decrypt_checked(b, legacy::DEFAULT_PASSWORD) {
            return Some(Ok((z, unchecked(integrity))));
        }
    }
    let r = password_for(path).and_then(|k| office::decrypt_checked(b, k.password.as_str()).map_err(|e| failure(e, path, &k)));
    Some(r.map(|(z, integrity)| (z, unchecked(integrity))))
}

/// The protection of a file that is open with its password.
pub fn known(path: &Path) -> Option<Protection> {
    lookup(path)
}

/// The same with the password of its tab, and what to encrypt it with again: that one, or the
/// default one of Excel. Without one, a file that needs it is an error.
pub fn open_office_with(b: &[u8], protection: Option<&Protection>) -> Option<Result<(Vec<u8>, Protection), String>> {
    if !office::is_encrypted_package(b) {
        return None;
    }
    let key = protection.cloned().unwrap_or_else(|| Protection::new(Password::take(&mut legacy::DEFAULT_PASSWORD.to_string()), false));
    Some(match office::decrypt(b, key.password.as_str()) {
        Ok(z) => Ok((z, key)),
        Err(Error::WrongPassword) => Err(crate::lang::tr(WRONG_TEXT).to_string()),
        Err(_) => Err(crate::lang::tr("El archivo cifrado está dañado o se ha modificado.").to_string()),
    })
}

fn unchecked(i: office::Integrity) -> Vec<String> {
    if i == office::Integrity::Missing { vec![NO_INTEGRITY.to_string()] } else { vec![] }
}

/// A recovery copy: opened with the password typed for it. `None` if it is not that one.
pub fn open_copy(b: &[u8], protection: &Protection) -> Result<Option<Vec<u8>>, String> {
    match office::decrypt(b, protection.password.as_str()) {
        Ok(z) => Ok(Some(z)),
        Err(Error::WrongPassword) => Ok(None),
        Err(_) => Err("El archivo cifrado está dañado o se ha modificado.".into()),
    }
}

/// An encrypted .doc, .xls or .ppt without its encryption, with the known password. A workbook
/// with Excel's default password needs none, and is not a protected document.
pub fn open_legacy(path: &Path, b: &[u8]) -> Result<Vec<u8>, String> {
    if let Some(plain) = legacy::decrypt_default(b) {
        forget(path);
        return Ok(plain);
    }
    let k = password_for(path)?;
    legacy::decrypt(b, k.password.as_str()).map_err(|e| failure(e, path, &k))
}

/// An OpenDocument package, decrypted if it is encrypted (only its manifest is read otherwise).
pub fn open_odf(path: &Path, b: Vec<u8>) -> Result<Vec<u8>, String> {
    if !odf::is_encrypted(&b) {
        return Ok(b);
    }
    let k = password_for(path)?;
    let d = odf::decrypt(&b, k.password.as_str()).map_err(|e| failure(e, path, &k))?;
    let props = ooxml::Package::from_bytes(d.bytes.clone()).ok().map(|mut q| ooxml::properties::read(&mut q));
    let path = normal(path);
    if let Some(x) = keys().iter_mut().find(|x| x.path == path) {
        x.protection.whole = d.scheme == odf::Scheme::WholePackage;
        x.props = props;
    }
    Ok(d.bytes)
}

/// A PDF, opened with the password of the key ring if it needs one (an empty user password
/// needs none).
pub fn open_pdf(path: &Path, b: Vec<u8>) -> Result<pdf_import::Document, String> {
    let known = lookup(path);
    match pdf_import::Document::open(b, known.as_ref().map(|k| k.password.as_str())) {
        Ok(d) => {
            if !d.encrypted() {
                forget(path);
            }
            Ok(d)
        }
        Err(pdf_import::Error::Password { wrong: false }) => Err(format!("{NEEDS}{NEEDS_TEXT}")),
        Err(pdf_import::Error::Password { wrong: true }) => {
            if let Some(k) = &known {
                forget_if(path, k);
            }
            Err(format!("{WRONG}{WRONG_TEXT}"))
        }
        Err(e) => Err(format!("{}{e}", crate::formats::FOREIGN)),
    }
}

/// What goes to disk: `b` encrypted with `protection`, or as it is without one. A protected
/// document is never written in the clear: a format without encryption is an error. The result
/// has been checked to open with the key.
pub fn seal(protection: Option<&Protection>, b: Vec<u8>) -> Result<Vec<u8>, String> {
    let Some(k) = protection else { return Ok(b) };
    let fail = |e: Error| trf!("no se ha podido cifrar: {}", e);
    if ::odf::kind(&b).is_some() {
        odf::encrypt_with_key(&b, &*k.odf_key().map_err(fail)?).map_err(fail)
    } else if b.starts_with(b"PK") {
        office::encrypt_with_key(&b, &*k.office_key().map_err(fail)?).map_err(fail)
    } else {
        Err(NO_ENCRYPTION.into())
    }
}

/// The message of a read failure about the password, and whether it was a wrong one.
pub fn prompt(e: &str) -> Option<(&'static str, bool)> {
    match e.chars().next()? {
        NEEDS => Some((NEEDS_TEXT, false)),
        WRONG => Some((WRONG_TEXT, true)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pw(s: &str) -> Protection {
        Protection::new(Password::take(&mut s.to_string()), false)
    }

    #[test]
    fn remembers_by_file_and_forgets() {
        let d = testdir::TempDir::new("encrypted");
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("a.docx");
        std::fs::write(&a, b"x").unwrap();
        assert!(lookup(&a).is_none());
        remember(&a, pw("uno"));
        // The same file by another path.
        assert_eq!(lookup(&d.join(".").join("a.docx")).unwrap().password.as_str(), "uno");
        forget(&a);
        assert!(lookup(&a).is_none());
        // A file that does not exist yet is found once written.
        let b = d.join("b.docx");
        remember(&b, pw("dos"));
        std::fs::write(&b, b"x").unwrap();
        assert_eq!(lookup(&b).unwrap().password.as_str(), "dos");
        // Saved elsewhere: the old name is forgotten, the new one known.
        let c = d.join("c.docx");
        saved(&b, &c, Some(&pw("dos")));
        assert!(lookup(&b).is_none() && lookup(&c).is_some());
        saved(&c, &c, None);
        assert!(lookup(&c).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_key_is_derived_once() {
        let k = pw("clave");
        assert!(!k.is_ready(false) && !k.is_ready(true));
        k.clone().prepare(false);
        assert!(k.is_ready(false) && !k.is_ready(true));
        let a = k.office_key().unwrap();
        let mut q = ooxml::Package::new(&[]);
        q.set("[Content_Types].xml", b"<Types/>".to_vec());
        assert!(seal(Some(&k), q.write().unwrap()).is_ok());
        assert!(Arc::ptr_eq(&a, &k.office_key().unwrap()));
        k.prepare(true);
        assert!(k.is_ready(true));
        assert!(!Protection { whole: true, ..k }.is_ready(true));
    }

    #[test]
    fn sealing_and_opening() {
        let d = testdir::TempDir::new("sealing");
        std::fs::create_dir_all(&d).unwrap();
        let mut q = ooxml::Package::new(&[]);
        q.set("[Content_Types].xml", b"<Types/>".to_vec());
        let plain = q.write().unwrap();
        let sealed = seal(Some(&pw("dos")), plain.clone()).unwrap();
        assert!(sealed.starts_with(&binary::CFB_MAGIC));
        // Without a protection it is written as it is; a protected text file is refused.
        assert_eq!(seal(None, plain.clone()).unwrap(), plain);
        assert_eq!(seal(Some(&pw("dos")), b"plain text".to_vec()).unwrap_err(), NO_ENCRYPTION);
        let b = d.join("b.docx");
        let e = open_office(&b, &sealed).unwrap().unwrap_err();
        assert_eq!(prompt(&e), Some((NEEDS_TEXT, false)));
        remember(&b, pw("tres"));
        let e = open_office(&b, &sealed).unwrap().unwrap_err();
        assert_eq!(prompt(&e), Some((WRONG_TEXT, true)));
        // A wrong password leaves the key ring at once.
        assert!(lookup(&b).is_none());
        remember(&b, pw("dos"));
        assert_eq!(open_office(&b, &sealed).unwrap().unwrap(), (plain, vec![]));
        forget(&b);
        // A workbook with Excel's default password opens without one; nothing else does.
        let default = office::encrypt(&q.write().unwrap(), legacy::DEFAULT_PASSWORD).unwrap();
        let x = d.join("x.xlsx");
        assert_eq!(open_office(&x, &default).unwrap().unwrap().0, q.write().unwrap());
        assert!(!is_known(&x));
        assert!(open_office(&b, &default).unwrap().is_err());
        assert!(open_office(&x, &sealed).unwrap().is_err());
        assert!(can_encrypt(Path::new("x.ODS")) && !can_encrypt(Path::new("x.csv")) && !can_encrypt(Path::new("x")));
        assert!(is_plain_format(Path::new("x.pdf")) && !is_plain_format(Path::new("x.docx")) && !is_plain_format(Path::new("x")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}

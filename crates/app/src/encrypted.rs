//! Password-protected files: the passwords of the open ones and the hooks that decrypt them
//! on reading and encrypt them again on saving.
//!
//! A password lives only in memory, in a buffer wiped when the tab closes; it is never written
//! to disk, to the settings or to a log. Errors carry a marker, never the password.
use encryption::{odf, office, Error, Password};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Start of a read failure that asks for the password (none known for the file).
pub const NEEDS: char = '\u{2}';
/// Start of a read failure because the known password was wrong.
pub const WRONG: char = '\u{3}';

pub const NEEDS_TEXT: &str = "Este archivo está protegido con contraseña.";
pub const WRONG_TEXT: &str = "La contraseña no es correcta.";

struct Key {
    path: PathBuf,
    password: Password,
    /// The ODF file was encrypted as a whole package: saved again the same way.
    whole: bool,
}

static KEYS: Mutex<Vec<Key>> = Mutex::new(Vec::new());

fn normal(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()))
}

fn keys() -> std::sync::MutexGuard<'static, Vec<Key>> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn remember(path: &Path, password: Password) {
    remember_as(path, password, None)
}

fn remember_as(path: &Path, password: Password, whole: Option<bool>) {
    let path = normal(path);
    let mut k = keys();
    let whole = whole.or_else(|| k.iter().find(|x| x.path == path).map(|x| x.whole)).unwrap_or(false);
    k.retain(|x| x.path != path);
    k.push(Key { path, password, whole });
}

/// The tab is closed or the password removed: it is wiped.
pub fn forget(path: &Path) {
    let mut k = keys();
    if k.is_empty() {
        return;
    }
    let path = normal(path);
    k.retain(|x| x.path != path);
}

/// Takes the password out (to save without it); `restore` puts it back if that fails.
pub fn take(path: &Path) -> Option<(Password, bool)> {
    let found = lookup(path)?;
    forget(path);
    Some(found)
}

pub fn restore(path: &Path, (password, whole): (Password, bool)) {
    remember_as(path, password, Some(whole))
}

/// Whether the file on disk is encrypted (an OOXML compound file or an encrypted ODF).
pub fn is_encrypted_file(path: &Path) -> bool {
    let Ok(b) = std::fs::read(path) else { return false };
    office::is_encrypted_package(&b) || odf::is_encrypted(&b)
}

fn lookup(path: &Path) -> Option<(Password, bool)> {
    let k = keys();
    if k.is_empty() || path.as_os_str().is_empty() {
        return None;
    }
    let path = normal(path);
    k.iter().find(|x| x.path == path).map(|x| (x.password.clone(), x.whole))
}

/// Whether the file is saved with a password (then no plain recovery copy is written).
pub fn is_protected(path: &Path) -> bool {
    lookup(path).is_some()
}

fn failure(e: Error, path: &Path) -> String {
    match e {
        Error::WrongPassword => {
            forget(path);
            format!("{WRONG}{WRONG_TEXT}")
        }
        Error::Unsupported(s) => trf!("Este archivo usa un cifrado que RustyOffice no conoce ({}).", s),
        Error::Damaged(_) => "El archivo cifrado está dañado o se ha modificado.".into(),
    }
}

fn password_for(path: &Path) -> Result<(Password, bool), String> {
    lookup(path).ok_or_else(|| format!("{NEEDS}{NEEDS_TEXT}"))
}

/// An encrypted OOXML compound file: its plain package with the known password. `None` if
/// the compound file is not one (a legacy binary with RC4, still unsupported).
pub fn open_office(path: &Path, b: &[u8]) -> Option<Result<(Vec<u8>, Vec<String>), String>> {
    if !office::is_encrypted_package(b) {
        return None;
    }
    Some(password_for(path).and_then(|(pw, _)| office::decrypt(b, pw.as_str()).map(|z| (z, vec![])).map_err(|e| failure(e, path))))
}

/// An OpenDocument package, decrypted if it is encrypted (only its manifest is read otherwise).
pub fn open_odf(path: &Path, b: Vec<u8>) -> Result<Vec<u8>, String> {
    if !odf::is_encrypted(&b) {
        return Ok(b);
    }
    let (pw, _) = password_for(path)?;
    let d = odf::decrypt(&b, pw.as_str()).map_err(|e| failure(e, path))?;
    remember_as(path, pw, Some(d.scheme == odf::Scheme::WholePackage));
    Ok(d.bytes)
}

/// The plain package of an encrypted OpenDocument file whose password is known, to read what
/// the translation leaves out (its properties). Other files cost nothing here.
pub fn plain_odf(path: &Path) -> Option<ooxml::Paquete> {
    let (pw, _) = lookup(path)?;
    let b = std::fs::read(path).ok()?;
    if !odf::is_encrypted(&b) {
        return None;
    }
    ooxml::Paquete::de_bytes(odf::decrypt(&b, pw.as_str()).ok()?.bytes).ok()
}

/// What goes to disk: `b` encrypted if the destination, the tab's own file or the Save As
/// with password (`pending`) has a password; then the destination keeps it. Before writing,
/// the result is decrypted again: a file that would not open is never written.
pub fn seal(dest: &Path, own: &Path, pending: Option<Password>, b: Vec<u8>) -> Result<Vec<u8>, String> {
    let found = pending.map(|p| (p, None)).or_else(|| lookup(dest).or_else(|| lookup(own)).map(|(p, w)| (p, Some(w))));
    let Some((pw, whole)) = found else { return Ok(b) };
    let fail = |e: Error| trf!("no se ha podido cifrar: {}", e);
    let out = if ::odf::tipo(&b).is_some() {
        let scheme = if whole == Some(true) { odf::Scheme::WholePackage } else { odf::Scheme::PerEntry };
        let out = odf::encrypt(&b, pw.as_str(), scheme).map_err(fail)?;
        odf::decrypt(&out, pw.as_str()).map_err(fail)?;
        out
    } else if b.starts_with(b"PK") {
        let out = office::encrypt(&b, pw.as_str()).map_err(fail)?;
        if office::decrypt(&out, pw.as_str()).map_err(fail)? != b {
            return Err(fail(Error::Damaged("check".into())));
        }
        out
    } else {
        // Plain text formats (CSV, HTML...) have no encryption.
        return Ok(b);
    };
    remember_as(dest, pw, whole);
    Ok(out)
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

    fn pw(s: &str) -> Password {
        Password::take(&mut s.to_string())
    }

    #[test]
    fn remembers_by_file_and_forgets() {
        let d = std::env::temp_dir().join(format!("rustyoffice-encrypted-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("a.docx");
        std::fs::write(&a, b"x").unwrap();
        assert!(!is_protected(&a));
        remember(&a, pw("uno"));
        // The same file by another path.
        assert!(is_protected(&d.join(".").join("a.docx")));
        assert_eq!(lookup(&a).unwrap().0.as_str(), "uno");
        forget(&a);
        assert!(!is_protected(&a));
        // Saving with a pending password encrypts and remembers it for the destination.
        let mut q = ooxml::Paquete::nuevo(&[]);
        q.poner("[Content_Types].xml", b"<Types/>".to_vec());
        let plain = q.escribir().unwrap();
        let b = d.join("b.docx");
        let sealed = seal(&b, Path::new(""), Some(pw("dos")), plain.clone()).unwrap();
        assert!(sealed.starts_with(&binario::FIRMA));
        assert!(is_protected(&b));
        assert_eq!(open_office(&b, &sealed).unwrap().unwrap().0, plain);
        // A file without a password is written as it is.
        assert_eq!(seal(&d.join("c.docx"), Path::new(""), None, plain.clone()).unwrap(), plain);
        forget(&b);
        let e = open_office(&b, &sealed).unwrap().unwrap_err();
        assert_eq!(prompt(&e), Some((NEEDS_TEXT, false)));
        remember(&b, pw("tres"));
        let e = open_office(&b, &sealed).unwrap().unwrap_err();
        assert_eq!(prompt(&e), Some((WRONG_TEXT, true)));
        // A wrong password is not kept.
        assert!(!is_protected(&b));
        std::fs::remove_dir_all(&d).unwrap();
    }
}

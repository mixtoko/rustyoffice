//! What Linux, the BSDs and macOS share: paths are bytes, processes have groups,
//! files have permission bits and the single instance talks over a Unix socket.
use std::borrow::Cow;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// A path as it is written in our own files and messages.
pub fn bytes_de_ruta(p: &Path) -> Option<Cow<'_, [u8]>> {
    Some(Cow::Borrowed(p.as_os_str().as_bytes()))
}
pub fn ruta_de_bytes(b: &[u8]) -> Option<PathBuf> {
    (!b.contains(&0)).then(|| PathBuf::from(OsStr::from_bytes(b)))
}

/// Folder only the user can read.
pub fn carpeta_privada(p: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p)
}
/// File only the user can read.
pub fn privado(p: &Path) {
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
}
pub fn ejecutable(p: &Path) -> bool {
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `file://` address of an absolute path.
pub fn url_archivo(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.as_os_str().as_bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => s.push(*b as char),
            _ => s += &format!("%{b:02X}"),
        }
    }
    s
}

/// The child gets its own process group, so it can be killed with everything it started.
pub fn grupo_propio(c: &mut Command) -> &mut Command {
    c.process_group(0)
}
pub fn matar_grupo(h: &mut Child) {
    // SAFETY: we created the group and the child has not been reaped yet.
    unsafe { libc::kill(-(h.id() as i32), libc::SIGKILL) };
}

/// Single instance: a Unix socket in a folder that only the user can enter.
pub type Escucha = UnixListener;
pub type Flujo = UnixStream;
pub fn conectar(s: &Path) -> std::io::Result<Flujo> {
    UnixStream::connect(s)
}
pub fn ligar(s: &Path) -> std::io::Result<Escucha> {
    UnixListener::bind(s)
}
pub fn aceptar(l: &Escucha) -> std::io::Result<Flujo> {
    l.accept().map(|c| c.0)
}

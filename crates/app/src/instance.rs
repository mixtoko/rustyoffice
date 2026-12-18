//! A single window per component: the second run hands its files to the first one.
//! The channel depends on the system (Unix socket, or local TCP with a token on Windows): see `platform`.
use crate::platform::{self, Listener, Stream};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(2);
const MAX: u64 = 1 << 20;

pub enum Paper {
    /// Another window has taken over.
    Client,
    Main(Listener),
    /// Without a socket: it works, but without a single window.
    Standalone,
}

/// Each component has its own: RustyWriter does not receive spreadsheets.
pub fn path(c: crate::component::Component) -> Option<PathBuf> {
    platform::instance_path(c.id())
}

pub fn send(s: &Path, files: &[PathBuf]) -> std::io::Result<()> {
    let mut c = platform::connect(s)?;
    c.set_read_timeout(Some(WAIT))?;
    c.set_write_timeout(Some(WAIT))?;
    let mut v = b"oficina1".to_vec();
    for a in files {
        v.push(0);
        v.extend(platform::path_to_bytes(a).ok_or(std::io::ErrorKind::InvalidInput)?.iter());
    }
    // With the token of whoever asked for it, the window can come to the front.
    let token = |v| std::env::var_os(v).filter(|t| !t.is_empty() && !t.as_encoded_bytes().contains(&0));
    // On X11 it is the startup notification id, which carries the time of the click.
    let x11 = || token("WAYLAND_DISPLAY").is_none().then(|| token("DESKTOP_STARTUP_ID")).flatten();
    if let Some(t) = token("XDG_ACTIVATION_TOKEN").or_else(x11) {
        v.push(0);
        v.extend(crate::activation::PREFIX.as_bytes());
        v.extend(t.as_encoded_bytes());
    }
    c.write_all(&v)?;
    c.shutdown(std::net::Shutdown::Write)?;
    let mut r = [0; 2];
    c.read_exact(&mut r)
}

pub fn paper(s: &Path, files: &[PathBuf]) -> Paper {
    for _ in 0..2 {
        if send(s, files).is_ok() {
            return Paper::Client;
        }
        match platform::bind(s) {
            Ok(l) => return Paper::Main(l),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                // It is only removed if nobody answers it.
                match platform::connect(s) {
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                        let _ = std::fs::remove_file(s);
                    }
                    _ => return Paper::Standalone,
                }
            }
            Err(_) => return Paper::Standalone,
        }
    }
    Paper::Standalone
}

fn read(mut c: Stream) -> Option<Vec<PathBuf>> {
    c.set_read_timeout(Some(WAIT)).ok()?;
    let mut v = vec![];
    (&mut c).take(MAX).read_to_end(&mut v).ok()?;
    let mut p = v.split(|b| *b == 0);
    if p.next() != Some(b"oficina1") {
        return None;
    }
    let r = p.filter(|x| !x.is_empty()).filter_map(platform::path_from_bytes).collect();
    c.write_all(b"ok").ok()?;
    Some(r)
}

pub fn serve(l: Listener, f: impl Fn(Vec<PathBuf>) + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            match platform::accept(&l) {
                Ok(c) => {
                    if let Some(v) = read(c) {
                        f(v)
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forwards_the_path() {
        let s = std::env::temp_dir().join(format!("oficina-prueba-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&s);
        let Paper::Main(l) = paper(&s, &[]) else { panic!("debía ser la principal") };
        let (tx, rx) = std::sync::mpsc::channel();
        serve(l, move |v| tx.send(v).unwrap());
        let v = vec![PathBuf::from("/a b/ñ.docx"), PathBuf::from("/c.xlsx")];
        assert!(matches!(paper(&s, &v), Paper::Client));
        // A launch token inherited from the environment travels too; it is not a path.
        assert_eq!(crate::activation::split_apart(rx.recv_timeout(WAIT).unwrap()).1, v);
        std::fs::remove_file(&s).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn stale_socket() {
        use std::os::unix::net::UnixListener;
        let s = std::env::temp_dir().join(format!("oficina-viejo-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&s);
        drop(UnixListener::bind(&s).unwrap());
        assert!(matches!(paper(&s, &[]), Paper::Main(_)));
        std::fs::remove_file(&s).unwrap();
    }
}

//! A single window per component: the second run hands its files to the first one.
//! The channel depends on the system (Unix socket, or local TCP with a token on Windows): see `plataforma`.
use crate::plataforma::{self, Escucha, Flujo};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ESPERA: Duration = Duration::from_secs(2);
const MAXIMO: u64 = 1 << 20;

pub enum Papel {
    /// Another window has taken over.
    Enviado,
    Principal(Escucha),
    /// Without a socket: it works, but without a single window.
    Suelta,
}

/// Each component has its own: RustyWriter does not receive spreadsheets.
pub fn ruta(c: crate::componente::Componente) -> Option<PathBuf> {
    plataforma::ruta_instancia(c.id())
}

pub fn enviar(s: &Path, archivos: &[PathBuf]) -> std::io::Result<()> {
    let mut c = plataforma::conectar(s)?;
    c.set_read_timeout(Some(ESPERA))?;
    c.set_write_timeout(Some(ESPERA))?;
    let mut v = b"oficina1".to_vec();
    for a in archivos {
        v.push(0);
        v.extend(plataforma::bytes_de_ruta(a).ok_or(std::io::ErrorKind::InvalidInput)?.iter());
    }
    // With the token of whoever asked for it, the window can come to the front.
    let token = |v| std::env::var_os(v).filter(|t| !t.is_empty() && !t.as_encoded_bytes().contains(&0));
    // On X11 it is the startup notification id, which carries the time of the click.
    let x11 = || token("WAYLAND_DISPLAY").is_none().then(|| token("DESKTOP_STARTUP_ID")).flatten();
    if let Some(t) = token("XDG_ACTIVATION_TOKEN").or_else(x11) {
        v.push(0);
        v.extend(crate::activar::PREFIJO.as_bytes());
        v.extend(t.as_encoded_bytes());
    }
    c.write_all(&v)?;
    c.shutdown(std::net::Shutdown::Write)?;
    let mut r = [0; 2];
    c.read_exact(&mut r)
}

pub fn papel(s: &Path, archivos: &[PathBuf]) -> Papel {
    for _ in 0..2 {
        if enviar(s, archivos).is_ok() {
            return Papel::Enviado;
        }
        match plataforma::ligar(s) {
            Ok(l) => return Papel::Principal(l),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                // It is only removed if nobody answers it.
                match plataforma::conectar(s) {
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                        let _ = std::fs::remove_file(s);
                    }
                    _ => return Papel::Suelta,
                }
            }
            Err(_) => return Papel::Suelta,
        }
    }
    Papel::Suelta
}

fn leer(mut c: Flujo) -> Option<Vec<PathBuf>> {
    c.set_read_timeout(Some(ESPERA)).ok()?;
    let mut v = vec![];
    (&mut c).take(MAXIMO).read_to_end(&mut v).ok()?;
    let mut p = v.split(|b| *b == 0);
    if p.next() != Some(b"oficina1") {
        return None;
    }
    let r = p.filter(|x| !x.is_empty()).filter_map(plataforma::ruta_de_bytes).collect();
    c.write_all(b"ok").ok()?;
    Some(r)
}

pub fn atender(l: Escucha, f: impl Fn(Vec<PathBuf>) + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            match plataforma::aceptar(&l) {
                Ok(c) => {
                    if let Some(v) = leer(c) {
                        f(v)
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn reenvia_la_ruta() {
        let s = std::env::temp_dir().join(format!("oficina-prueba-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&s);
        let Papel::Principal(l) = papel(&s, &[]) else { panic!("debía ser la principal") };
        let (tx, rx) = std::sync::mpsc::channel();
        atender(l, move |v| tx.send(v).unwrap());
        let v = vec![PathBuf::from("/a b/ñ.docx"), PathBuf::from("/c.xlsx")];
        assert!(matches!(papel(&s, &v), Papel::Enviado));
        // A launch token inherited from the environment travels too; it is not a path.
        assert_eq!(crate::activar::separar(rx.recv_timeout(ESPERA).unwrap()).1, v);
        std::fs::remove_file(&s).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn socket_abandonado() {
        use std::os::unix::net::UnixListener;
        let s = std::env::temp_dir().join(format!("oficina-viejo-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&s);
        drop(UnixListener::bind(&s).unwrap());
        assert!(matches!(papel(&s, &[]), Papel::Principal(_)));
        std::fs::remove_file(&s).unwrap();
    }
}

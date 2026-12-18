//! Una sola ventana por componente: la segunda ejecución le pasa sus archivos a la primera.
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ESPERA: Duration = Duration::from_secs(2);
const MAXIMO: u64 = 1 << 20;

pub enum Papel {
    /// Otra ventana se ha hecho cargo.
    Enviado,
    Principal(UnixListener),
    /// Sin socket: funciona, pero sin ventana única.
    Suelta,
}

/// Cada componente tiene la suya: Folio no recibe hojas de cálculo.
pub fn ruta(c: crate::componente::Componente) -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| Path::new(&d).join(format!("{}.sock", c.id())))
}

pub fn enviar(s: &Path, archivos: &[PathBuf]) -> std::io::Result<()> {
    let mut c = UnixStream::connect(s)?;
    c.set_read_timeout(Some(ESPERA))?;
    c.set_write_timeout(Some(ESPERA))?;
    let mut v = b"oficina1".to_vec();
    for a in archivos {
        v.push(0);
        v.extend(a.as_os_str().as_bytes());
    }
    // Con el testigo de quien lo pidió, la ventana puede ponerse delante.
    if let Some(t) = std::env::var_os("XDG_ACTIVATION_TOKEN").filter(|t| !t.is_empty() && !t.as_bytes().contains(&0)) {
        v.push(0);
        v.extend(crate::activar::PREFIJO.as_bytes());
        v.extend(t.as_bytes());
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
        match UnixListener::bind(s) {
            Ok(l) => return Papel::Principal(l),
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                // Solo se quita si nadie lo atiende.
                match UnixStream::connect(s) {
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

fn leer(mut c: UnixStream) -> Option<Vec<PathBuf>> {
    c.set_read_timeout(Some(ESPERA)).ok()?;
    let mut v = vec![];
    (&mut c).take(MAXIMO).read_to_end(&mut v).ok()?;
    let mut p = v.split(|b| *b == 0);
    if p.next() != Some(b"oficina1") {
        return None;
    }
    let r = p.filter(|x| !x.is_empty()).map(|x| PathBuf::from(OsStr::from_bytes(x))).collect();
    c.write_all(b"ok").ok()?;
    Some(r)
}

pub fn atender(l: UnixListener, f: impl Fn(Vec<PathBuf>) + Send + 'static) {
    std::thread::spawn(move || {
        for c in l.incoming() {
            match c {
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
        assert_eq!(rx.recv_timeout(ESPERA).unwrap(), v);
        std::fs::remove_file(&s).unwrap();
    }
    #[test]
    fn socket_abandonado() {
        let s = std::env::temp_dir().join(format!("oficina-viejo-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&s);
        drop(UnixListener::bind(&s).unwrap());
        assert!(matches!(papel(&s, &[]), Papel::Principal(_)));
        std::fs::remove_file(&s).unwrap();
    }
}

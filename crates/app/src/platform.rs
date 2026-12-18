//! Everything that differs between Linux, Windows and macOS lives here, so the rest of the app
//! never asks which system it runs on: folders, memory, processes, the single-instance channel,
//! the dark theme, opening things outside, where LibreOffice is, the clipboard and window details.
//! Every system module offers the same functions with the same signatures.

// Linux and the BSDs: Wayland or X11, XDG folders, fontconfig.
#[cfg(all(unix, not(target_os = "macos")))]
#[path = "plataforma/libre.rs"]
mod sistema;
#[cfg(target_os = "macos")]
#[path = "plataforma/macos.rs"]
mod sistema;
#[cfg(windows)]
#[path = "plataforma/windows.rs"]
mod sistema;
#[cfg(unix)]
#[path = "plataforma/unix.rs"]
mod unix;

pub use sistema::*;
#[cfg(unix)]
pub use unix::*;

/// Arguments the system adds on its own and that are not files (old macOS adds `-psn_…`).
pub fn ajeno(s: &std::ffi::OsStr) -> bool {
    cfg!(target_os = "macos") && s.to_str().is_some_and(|s| s.starts_with("-psn_"))
}

/// Name the program was called by, without the folder or `.exe`: it says which component to open.
pub fn nombre_programa(argv0: &std::ffi::OsStr) -> String {
    let p = std::path::Path::new(argv0);
    let n = if cfg!(windows) { p.file_stem() } else { p.file_name() };
    n.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Random enough to tell our own windows apart from anybody else on the same machine.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn testigo_nuevo() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    for i in 0..2u64 {
        // RandomState carries keys taken from the system's random source.
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.write_u32(std::process::id());
        s += &format!("{:016x}", h.finish());
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::{Path, PathBuf};
    #[test]
    fn nombre_del_programa() {
        assert_eq!(nombre_programa("rustywriter".as_ref()), "rustywriter");
        let lejos = if cfg!(windows) { "C:\\Program Files\\RustyOffice\\rustycalc.exe" } else { "/usr/bin/rustycalc" };
        assert_eq!(nombre_programa(lejos.as_ref()), "rustycalc");
        assert!(!ajeno("--nuevo".as_ref()));
    }
    #[test]
    fn testigos_distintos() {
        let (a, b) = (testigo_nuevo(), testigo_nuevo());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
    #[test]
    fn rutas_en_bytes() {
        for r in ["/a b/ñ.docx", "relativa.xlsx"] {
            let p = PathBuf::from(r);
            assert_eq!(ruta_de_bytes(&bytes_de_ruta(&p).unwrap()), Some(p));
        }
        assert_eq!(ruta_de_bytes(b"/a\0b"), None, "a NUL is never a path");
    }
    #[test]
    fn carpetas_del_sistema() {
        for d in [base_config(), base_estado(), base_cache()].into_iter().flatten() {
            assert!(d.is_absolute(), "{d:?}");
        }
        assert!(casa().is_none_or(|c| c.is_absolute() && c != Path::new("/")));
    }
    #[test]
    fn direccion_de_archivo() {
        let p = std::env::temp_dir().join("a b%ñ");
        let u = url_archivo(&p);
        assert!(u.starts_with("file:///"), "{u}");
        assert!(u.ends_with("/a%20b%25%C3%B1"), "{u}");
        assert!(!u.contains('\\'));
    }
    #[test]
    fn instancia_ida_y_vuelta() {
        use std::io::{Read, Write};
        let s = std::env::temp_dir().join(format!("rustyoffice-plataforma-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&s);
        let l = ligar(&s).unwrap();
        let h = std::thread::spawn(move || {
            let mut c = aceptar(&l).unwrap();
            let mut v = String::new();
            c.read_to_string(&mut v).unwrap();
            c.write_all(b"ok").unwrap();
            v
        });
        let mut c = conectar(&s).unwrap();
        c.write_all(b"hola").unwrap();
        c.shutdown(std::net::Shutdown::Write).unwrap();
        let mut r = [0; 2];
        c.read_exact(&mut r).unwrap();
        assert_eq!((h.join().unwrap().as_str(), &r), ("hola", b"ok"));
        std::fs::remove_file(&s).unwrap();
    }
}

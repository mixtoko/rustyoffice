//! Everything that differs between Linux, Windows and macOS lives here, so the rest of the app
//! never asks which system it runs on: folders, memory, processes, the single-instance channel,
//! the dark theme, opening things outside, where LibreOffice is, the clipboard and window details.
//! Every system module offers the same functions with the same signatures.

// Linux and the BSDs: Wayland or X11, XDG folders, fontconfig.
#[cfg(all(unix, not(target_os = "macos")))]
#[path = "platform/freedesktop.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "platform/macos.rs"]
mod system;
#[cfg(windows)]
#[path = "platform/windows.rs"]
mod system;
#[cfg(unix)]
#[path = "platform/unix.rs"]
mod unix;
// The Windows and macOS clipboards; `--cfg clip_check` type-checks them on Linux too.
#[cfg(any(windows, clip_check))]
#[path = "platform/clip_win.rs"]
mod clip_win;
#[cfg(any(windows, clip_check))]
#[cfg_attr(not(windows), allow(dead_code))]
#[path = "platform/mail_win.rs"]
mod mail_win;
#[cfg(any(target_os = "macos", clip_check))]
#[path = "platform/clip_mac.rs"]
mod clip_mac;

// The rest of what needs raw calls, checked the same way.
#[cfg(any(windows, clip_check))]
#[path = "platform/print_win.rs"]
mod print_win;
#[cfg(any(windows, clip_check))]
#[path = "platform/shell_win.rs"]
mod shell_win;
#[cfg(any(windows, clip_check))]
#[path = "platform/end_win.rs"]
mod end_win;
#[cfg(any(windows, clip_check))]
#[path = "platform/typed_win.rs"]
mod typed_win;
#[cfg(any(windows, clip_check, test))]
#[path = "platform/sound_win.rs"]
pub mod sound_win;
#[cfg(any(target_os = "macos", clip_check))]
#[path = "platform/app_mac.rs"]
mod app_mac;
#[cfg(any(target_os = "macos", clip_check))]
#[path = "platform/typed_mac.rs"]
mod typed_mac;
#[cfg(any(target_os = "macos", clip_check))]
#[path = "platform/objc.rs"]
pub mod objc;
pub mod awake;
pub mod rules;

/// When there is no mail program that takes the file.
const NO_MAIL: &str = "No se ha podido abrir un programa de correo: comprueba que hay uno instalado y elegido como predeterminado";

pub use system::*;
#[cfg(unix)]
pub use unix::*;

/// Arguments the system adds on its own and that are not files (old macOS adds `-psn_…`).
pub fn is_system_arg(s: &std::ffi::OsStr) -> bool {
    cfg!(target_os = "macos") && s.to_str().is_some_and(|s| s.starts_with("-psn_"))
}

/// Name the program was called by, without the folder or `.exe`: it says which component to open.
pub fn program_name(argv0: &std::ffi::OsStr) -> String {
    let p = std::path::Path::new(argv0);
    let n = if cfg!(windows) { p.file_stem() } else { p.file_name() };
    n.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Random enough to tell our own windows apart from anybody else on the same machine.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub fn new_token() -> String {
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
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    #[test]
    fn program_name_test() {
        assert_eq!(program_name("rustywriter".as_ref()), "rustywriter");
        let far = if cfg!(windows) { "C:\\Program Files\\RustyOffice\\rustycalc.exe" } else { "/usr/bin/rustycalc" };
        assert_eq!(program_name(far.as_ref()), "rustycalc");
        assert!(!is_system_arg("--new".as_ref()));
    }
    #[test]
    fn distinct_sentinels() {
        let (a, b) = (new_token(), new_token());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
    #[test]
    fn paths_as_bytes() {
        for r in ["/a b/ñ.docx", "relativa.xlsx"] {
            let p = PathBuf::from(r);
            assert_eq!(path_from_bytes(&path_to_bytes(&p).unwrap()), Some(p));
        }
        assert_eq!(path_from_bytes(b"/a\0b"), None, "a NUL is never a path");
    }
    #[test]
    fn system_folders() {
        for d in [base_config(), state_base_dir(), base_cache()].into_iter().flatten() {
            assert!(d.is_absolute(), "{d:?}");
        }
        assert!(home_dir().is_none_or(|c| c.is_absolute() && c != Path::new("/")));
    }
    #[test]
    fn file_address() {
        let p = std::env::temp_dir().join("a b%ñ");
        let u = file_url(&p);
        assert!(u.starts_with("file:///"), "{u}");
        assert!(u.ends_with("/a%20b%25%C3%B1"), "{u}");
        assert!(!u.contains('\\'));
    }
    #[test]
    fn instance_round_trip() {
        use std::io::{Read, Write};
        let tmp = testdir::TempDir::new("platform");
        let s = tmp.join("test.sock");
        let _ = std::fs::remove_file(&s);
        let l = bind(&s).unwrap();
        let h = std::thread::spawn(move || {
            let mut c = accept(&l).unwrap();
            let mut v = String::new();
            c.read_to_string(&mut v).unwrap();
            c.write_all(b"ok").unwrap();
            v
        });
        let mut c = connect(&s).unwrap();
        c.write_all(b"hola").unwrap();
        c.shutdown(std::net::Shutdown::Write).unwrap();
        let mut r = [0; 2];
        c.read_exact(&mut r).unwrap();
        assert_eq!((h.join().unwrap().as_str(), &r), ("hola", b"ok"));
        std::fs::remove_file(&s).unwrap();
    }
}

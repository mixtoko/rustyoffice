//! The fonts Windows has registered: what it calls those of each file, to know which to open, and
//! the files outside its own folders, as some programs, and font managers, install them where they
//! are. What asks the system also builds (unlinked) on others with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use std::collections::HashMap;
#[cfg(any(windows, clip_check))]
use std::ffi::c_void;
use std::path::{Path, PathBuf};

/// `plain` leaves none.
pub const UNSURE: char = '?';
#[derive(Default)]
pub struct Registered {
    /// The files with a whole path; the rest are in the usual folder. Machine first, then user.
    pub loose: Vec<PathBuf>,
    /// Each name, and the file it is in.
    pub names: Vec<(String, PathBuf)>,
}
impl Registered {
    /// `file` is what is registered with that name: a whole path, or a file of the folder `usual`.
    fn add(&mut self, usual: &Path, name: String, file: &[u16]) {
        let own = path(file);
        self.names.push((name, own.clone().unwrap_or_else(|| usual.join(text(file)))));
        self.loose.extend(own);
    }
    /// By path, in lowercase: what `plain` leaves of the names. With `UNSURE`, there may be others.
    pub fn called(&self) -> HashMap<String, String> {
        let mut called = HashMap::<_, String>::new();
        for (name, path) in &self.names {
            let Some(p) = path.to_str() else { continue };
            let c = called.entry(p.to_lowercase()).or_default();
            // In the language of the system it may not be the name the file gives in English.
            c.push(if name.is_ascii() { '&' } else { UNSURE });
            c.push_str(&plain(name));
        }
        called
    }
}
/// The letters and digits of a name, in lowercase.
pub fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(any(windows, clip_check))]
type Key = *mut c_void;
#[cfg(any(windows, clip_check))]
#[cfg_attr(windows, link(name = "advapi32"))]
extern "system" {
    fn RegOpenKeyExW(key: Key, subkey: *const u16, options: u32, access: u32, out: *mut Key) -> u32;
    fn RegEnumValueW(key: Key, index: u32, name: *mut u16, name_len: *mut u32, reserved: *const u32, kind: *mut u32, data: *mut u8, data_len: *mut u32) -> u32;
    fn RegCloseKey(key: Key) -> u32;
}

#[cfg(any(windows, clip_check))]
pub fn registered(usual: &Path) -> Registered {
    const NO_MORE_ITEMS: u32 = 259;
    const REG_SZ: u32 = 1;
    let sub: Vec<u16> = r"Software\Microsoft\Windows NT\CurrentVersion\Fonts".encode_utf16().chain([0]).collect();
    let mut v = Registered::default();
    // HKEY_LOCAL_MACHINE and HKEY_CURRENT_USER, predefined handles (sign-extended on 64 bits).
    for root in [0x8000_0002u32, 0x8000_0001] {
        let mut k: Key = std::ptr::null_mut();
        // SAFETY: NUL-terminated name. 0x20019 = KEY_READ. The key is used only if it opened.
        if unsafe { RegOpenKeyExW(root as i32 as isize as Key, sub.as_ptr(), 0, 0x20019, &mut k) } != 0 {
            continue;
        }
        for i in 0..20_000 {
            let (mut name, mut data) = ([0u16; 512], [0u16; 1024]);
            let (mut n, mut m, mut kind) = (name.len() as u32, 2 * data.len() as u32, 0u32);
            // SAFETY: both buffers have the length given (in characters and in bytes).
            let r = unsafe { RegEnumValueW(k, i, name.as_mut_ptr(), &mut n, std::ptr::null(), &mut kind, data.as_mut_ptr().cast(), &mut m) };
            if r == NO_MORE_ITEMS {
                break;
            }
            // One that does not fit is no font.
            if r == 0 && kind == REG_SZ {
                let name = String::from_utf16_lossy(&name[..(n as usize).min(name.len())]);
                v.add(usual, name, &data[..(m as usize / 2).min(data.len())]);
            }
        }
        // SAFETY: opened above and closed once.
        unsafe { RegCloseKey(k) };
    }
    v
}
/// A registered value, if it is a whole path (`C:\…`). Not on a server (`\\server\…`), which
/// could take a long time to answer, or never do it.
fn path(d: &[u16]) -> Option<PathBuf> {
    let s = text(d);
    (s.get(1..3) == Some(":\\")).then(|| s.into())
}

fn text(d: &[u16]) -> String {
    String::from_utf16_lossy(&d[..d.iter().position(|c| *c == 0).unwrap_or(d.len())])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_whole_paths() {
        let p = |s: &str| path(&s.encode_utf16().chain([0, 7]).collect::<Vec<_>>());
        assert_eq!(p("arial.ttf"), None);
        assert_eq!(p("D:\\Fonts\\ñ.otf"), Some("D:\\Fonts\\ñ.otf".into()));
        assert_eq!(p("é"), None);
        assert_eq!(p("\\\\server\\a.ttf"), None);
        assert_eq!(path(&[]), None);
    }
    #[test]
    fn what_each_file_has() {
        let usual = Path::new("fonts");
        let mut r = Registered::default();
        let mut add = |name: &str, file: &str| r.add(usual, name.into(), &file.encode_utf16().chain([0]).collect::<Vec<_>>());
        add("Cambria & Cambria Math (TrueType)", "Cambria.ttc");
        add("Año Nuevo", "x.ttf");
        add("Foo-Bar 2", "D:\\f\\Foo.otf");
        assert_eq!(r.loose, [PathBuf::from("D:\\f\\Foo.otf")]);
        let called = r.called();
        let of = |p: PathBuf| called[&p.to_str().unwrap().to_lowercase()].as_str();
        assert_eq!(of(usual.join("cambria.ttc")), "&cambriacambriamathtruetype");
        assert_eq!(of(usual.join("x.ttf")), "?añonuevo");
        assert_eq!(of("D:\\f\\Foo.otf".into()), "&foobar2");
    }
    #[cfg(windows)]
    #[test]
    fn the_registry_answers() {
        let r = registered(Path::new("C:\\Windows\\Fonts"));
        for f in &r.loose {
            assert!(f.has_root(), "{f:?}");
        }
        assert!(r.names.iter().any(|(n, f)| n.starts_with("Arial") && f.is_file()), "{:?}", r.names);
    }
}

//! How this program was installed, which decides who can put another version in its place. Each installer
//! leaves something that says so (`MARK`, or what the system knows); without it, nothing is supposed.
use std::path::{Path, PathBuf};

/// What `install.sh` of the .tar.gz and the Windows installers leave beside the program, with one word.
const MARK: &str = "installed-from.txt";

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// The file that is run.
    AppImage(PathBuf),
    /// The .tar.gz, with its `install.sh`: the folder that has `bin` and `share`.
    Archive(PathBuf),
    /// The .exe installer: its folder.
    Setup(PathBuf),
    /// The .msi package: its folder, and whether it is for the whole machine.
    Msi(PathBuf, bool),
    /// The folder `RustyOffice.app`.
    Bundle(PathBuf),
    Flatpak,
    Snap,
    Deb,
    Dnf,
    Zypper,
    Pacman,
    Apk,
    /// The system put it there, and it is not known how.
    System,
    /// Unpacked by hand, compiled, copied…
    Unknown,
}
impl Kind {
    pub fn name(&self) -> &'static str {
        match self {
            Kind::AppImage(_) => "appimage",
            Kind::Archive(_) => "tar.gz",
            Kind::Setup(_) => "exe",
            Kind::Msi(..) => "msi",
            Kind::Bundle(_) => "app",
            Kind::Flatpak => "flatpak",
            Kind::Snap => "snap",
            Kind::Deb => "deb",
            Kind::Dnf => "dnf",
            Kind::Zypper => "zypper",
            Kind::Pacman => "pacman",
            Kind::Apk => "apk",
            Kind::System => "system",
            Kind::Unknown => "unknown",
        }
    }
    /// The system takes care of the versions: nobody is asked whether to look for them.
    pub fn of_the_system(&self) -> bool {
        self.order().is_some() || *self == Kind::System
    }
    /// What is written in a terminal, with the package that was downloaded, to put it over this one.
    pub fn order(&self) -> Option<&'static str> {
        Some(match self {
            Kind::Flatpak => "flatpak install --user ./rustyoffice-*.flatpak",
            Kind::Snap => "sudo snap install --dangerous ./rustyoffice-*.snap",
            Kind::Deb => "sudo apt install ./rustyoffice_*.deb",
            Kind::Dnf => "sudo dnf install ./rustyoffice-*.rpm",
            Kind::Zypper => "sudo zypper install ./rustyoffice-*.rpm",
            Kind::Pacman => "sudo pacman -U ./rustyoffice-bin-*.pkg.tar.zst",
            Kind::Apk => "sudo apk add --allow-untrusted ./rustyoffice-*.apk",
            _ => return None,
        })
    }
}

/// How the one that is running was installed. It looks at the disk.
pub fn kind() -> Kind {
    let Ok(exe) = std::env::current_exe().and_then(std::fs::canonicalize) else { return Kind::Unknown };
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let system = if cfg!(windows) { System::Windows } else if cfg!(target_os = "macos") { System::Mac } else { System::Linux };
    // The disk image, wherever it is mounted.
    if system == System::Mac && read_only(&exe) {
        return Kind::Unknown;
    }
    of(system, &exe, &var, &registered, Path::new("/"))
}
/// Whether nothing can be written in the disk where it is.
fn read_only(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
        // SAFETY: a text that ends in zero, and a structure of numbers that the system fills in.
        unsafe {
            let mut s: libc::statvfs = std::mem::zeroed();
            libc::statvfs(c.as_ptr(), &mut s) == 0 && s.f_flag & libc::ST_RDONLY != 0
        }
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}
/// The version that the .msi package says that it put, for the whole machine or for this person.
fn registered(machine: bool) -> Option<String> {
    #[cfg(windows)]
    return crate::platform::registry_text(machine, r"Software\RustyOffice\Installer", "Msi");
    #[cfg(not(windows))]
    {
        let _ = machine;
        None
    }
}
/// The .msi that is in this folder. Another one is put where the package says, for whoever it is told: only
/// if this one is there, and it is the one that Windows knows, is it changed for another. If not, there
/// would be two.
fn msi(d: &Path, var: &dyn Fn(&str) -> Option<PathBuf>, registered: &dyn Fn(bool) -> Option<String>) -> Kind {
    let is = |k: &str, more: &str| var(k).filter(|p| p.is_absolute()).and_then(|p| p.join(more).canonicalize().ok()).is_some_and(|p| p == d);
    let here = |machine| registered(machine).is_some_and(|v| v == crate::support::VERSION);
    if ["ProgramW6432", "ProgramFiles"].iter().any(|k| is(k, "RustyOffice")) && here(true) {
        Kind::Msi(d.into(), true)
    } else if is("LOCALAPPDATA", "Programs/RustyOffice") && here(false) {
        Kind::Msi(d.into(), false)
    } else {
        Kind::Unknown
    }
}

#[derive(Clone, Copy, PartialEq)]
enum System {
    Linux,
    Windows,
    Mac,
}
fn of(system: System, exe: &Path, var: &dyn Fn(&str) -> Option<PathBuf>, registered: &dyn Fn(bool) -> Option<String>, root: &Path) -> Kind {
    match system {
        System::Windows => {
            let Some(d) = exe.parent() else { return Kind::Unknown };
            match mark(d).as_deref() {
                // Its uninstaller is there too, or it is a copy of the folder.
                Some("exe") if d.join("unins000.exe").is_file() => Kind::Setup(d.into()),
                Some("msi") => msi(d, var, registered),
                _ => Kind::Unknown,
            }
        }
        System::Mac => {
            let app = exe.ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app") && exe.strip_prefix(a).is_ok_and(|r| r.starts_with("Contents/MacOS")));
            // From the disk image, or from the copy that macOS runs of one that was only downloaded.
            let passing = |a: &Path| a.starts_with("/Volumes") || a.components().any(|c| c.as_os_str() == "AppTranslocation");
            app.filter(|a| !passing(a)).map_or(Kind::Unknown, |a| Kind::Bundle(a.into()))
        }
        System::Linux => linux(exe, var, root),
    }
}
fn linux(exe: &Path, var: &dyn Fn(&str) -> Option<PathBuf>, root: &Path) -> Kind {
    if root.join(".flatpak-info").is_file() {
        return Kind::Flatpak;
    }
    // The variables pass to the programs that one starts: they count if this one is in what they say.
    let inside = |k: &str| var(k).filter(|d| d.is_absolute() && d.parent().is_some()).and_then(|d| d.canonicalize().ok()).is_some_and(|d| exe.starts_with(d));
    if inside("SNAP") {
        return Kind::Snap;
    }
    if inside("APPDIR") {
        return var("APPIMAGE").filter(|f| f.is_absolute() && f.is_file()).map_or(Kind::Unknown, Kind::AppImage);
    }
    let Some(prefix) = exe.parent().filter(|d| d.ends_with("bin")).and_then(Path::parent) else { return Kind::Unknown };
    if prefix == root.join("usr") {
        return package(root);
    }
    if mark(&prefix.join("share/doc/rustyoffice")).as_deref() == Some("tar.gz") {
        return Kind::Archive(prefix.into());
    }
    let system = ["nix", "gnu", "opt", "usr"].iter().any(|d| prefix.starts_with(root.join(d))) && !prefix.starts_with(root.join("usr/local"));
    if system { Kind::System } else { Kind::Unknown }
}
/// What put a program in `/usr/bin`.
fn package(root: &Path) -> Kind {
    let there = |p: &str| root.join(p).exists();
    if there("var/lib/dpkg/info/rustyoffice.list") {
        Kind::Deb
    } else if there("var/lib/pacman/local") {
        Kind::Pacman
    } else if there("lib/apk/db/installed") || there("usr/lib/apk/db/installed") {
        Kind::Apk
    } else if there("usr/bin/zypper") {
        Kind::Zypper
    } else if there("usr/bin/dnf") {
        Kind::Dnf
    } else {
        Kind::System
    }
}
fn mark(d: &Path) -> Option<String> {
    use std::io::Read;
    let mut s = String::new();
    std::fs::File::open(d.join(MARK)).ok()?.take(40).read_to_string(&mut s).ok()?;
    Some(s.trim().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(testdir::TempDir, Vec<(&'static str, PathBuf)>);
    impl Root {
        fn new(name: &str) -> Root {
            let d = testdir::TempDir::new(name);
            std::fs::create_dir_all(&*d).unwrap();
            Root(d, vec![])
        }
        fn path(&self) -> PathBuf {
            self.0.canonicalize().unwrap()
        }
        fn with(self, p: &str, text: &str) -> Root {
            let f = self.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
            self
        }
        fn var(mut self, k: &'static str, p: &str) -> Root {
            self.1.push((k, self.path().join(p)));
            self
        }
        fn kind(&self, s: System, exe: &str) -> Kind {
            let var = |k: &str| self.1.iter().find(|x| x.0 == k).map(|x| x.1.clone());
            of(s, &self.path().join(exe), &var, &|_| None, &self.path())
        }
    }

    #[test]
    fn a_disk_that_can_be_written_is_not_the_image() {
        let d = testdir::TempDir::new("disk");
        assert!(!read_only(d.path()) && !read_only(&d.path().join("not there")));
        // The system's own, where there is one.
        #[cfg(target_os = "macos")]
        assert!(read_only(Path::new("/System/Library")));
    }
    #[test]
    fn packages_of_the_system() {
        use System::Linux;
        for (n, leaves, want) in [("deb", "var/lib/dpkg/info/rustyoffice.list", Kind::Deb), ("arch", "var/lib/pacman/local/ALPM_DB_VERSION", Kind::Pacman), ("apk", "lib/apk/db/installed", Kind::Apk), ("zypper", "usr/bin/zypper", Kind::Zypper), ("dnf", "usr/bin/dnf", Kind::Dnf), ("other", "x", Kind::System), ("flatpak", ".flatpak-info", Kind::Flatpak)] {
            let r = Root::new(&format!("kind-{n}")).with(leaves, "");
            let k = r.kind(Linux, "usr/bin/rustyoffice");
            assert_eq!(k, want, "{n}");
            assert!(k.of_the_system());
            // Another copy in the same system is not of the package.
            if want != Kind::Flatpak {
                assert_eq!(r.kind(Linux, "home/ana/bin/rustyoffice"), Kind::Unknown);
            }
        }
        let r = Root::new("kind-snap").with("snap/rustyoffice/3/bin/rustyoffice", "").var("SNAP", "snap/rustyoffice/3");
        assert_eq!(r.kind(Linux, "snap/rustyoffice/3/bin/rustyoffice"), Kind::Snap);
        assert_eq!(r.kind(Linux, "home/ana/bin/rustyoffice"), Kind::Unknown, "started by a program of a snap");
        assert_eq!(r.kind(Linux, "nix/store/x-rustyoffice/bin/rustyoffice"), Kind::System);
    }
    #[test]
    fn of_the_person() {
        use System::Linux;
        let r = Root::new("kind-appimage").with("mount/usr/bin/rustyoffice", "").with("home/RustyOffice.AppImage", "").var("APPDIR", "mount").var("APPIMAGE", "home/RustyOffice.AppImage");
        let image = Kind::AppImage(r.path().join("home/RustyOffice.AppImage"));
        assert_eq!(r.kind(Linux, "mount/usr/bin/rustyoffice"), image);
        assert!(!image.of_the_system());
        assert_eq!(r.kind(Linux, "usr/bin/rustyoffice"), Kind::System, "started from the terminal of an AppImage");
        std::fs::remove_file(r.path().join("home/RustyOffice.AppImage")).unwrap();
        assert_eq!(r.kind(Linux, "mount/usr/bin/rustyoffice"), Kind::Unknown);

        let r = Root::new("kind-archive").with("home/.local/share/doc/rustyoffice/installed-from.txt", "tar.gz\n");
        assert_eq!(r.kind(Linux, "home/.local/bin/rustyoffice"), Kind::Archive(r.path().join("home/.local")));
        assert_eq!(r.kind(Linux, "home/.local/other/rustyoffice"), Kind::Unknown);
        assert_eq!(r.kind(Linux, "home/unpacked/bin/rustyoffice"), Kind::Unknown);
    }
    #[test]
    fn the_msi_that_windows_knows() {
        let mut r = Root::new("kind-msi");
        for d in ["Program Files/RustyOffice", "Local/Programs/RustyOffice", "Other/RustyOffice"] {
            r = r.with(&format!("{d}/installed-from.txt"), "msi");
        }
        let r = r.var("ProgramFiles", "Program Files").var("LOCALAPPDATA", "Local");
        let own = crate::support::VERSION;
        let kind = |d: &str, machine: &str, person: &str| {
            let var = |k: &str| r.1.iter().find(|x| x.0 == k).map(|x| x.1.clone());
            let registered = |m: bool| Some(if m { machine } else { person }.to_string()).filter(|s| !s.is_empty());
            of(System::Windows, &r.path().join(d).join("rustyoffice.exe"), &var, &registered, Path::new("/"))
        };
        let (all, mine) = ("Program Files/RustyOffice", "Local/Programs/RustyOffice");
        assert_eq!(kind(all, own, ""), Kind::Msi(r.path().join(all), true));
        assert_eq!(kind(mine, "", own), Kind::Msi(r.path().join(mine), false));
        // In another folder, of another version, for somebody else or without anything that says so.
        for (d, machine, person) in [("Other/RustyOffice", own, own), (all, "0.0.1", ""), (all, "", own), (mine, own, ""), (mine, "", "0.0.1"), (all, "", ""), (mine, "", "")] {
            assert_eq!(kind(d, machine, person), Kind::Unknown, "{d} {machine} {person}");
        }
    }
    #[test]
    fn on_windows_and_macos() {
        let r = Root::new("kind-windows").with("a/installed-from.txt", "exe\r\n").with("a/unins000.exe", "").with("c/installed-from.txt", "exe").with("d/README.txt", "");
        assert_eq!(r.kind(System::Windows, "a/rustyoffice.exe"), Kind::Setup(r.path().join("a")));
        for d in ["c", "d"] {
            assert_eq!(r.kind(System::Windows, &format!("{d}/rustyoffice.exe")), Kind::Unknown, "{d}");
        }
        let app = |s: &str| of(System::Mac, Path::new(s), &|_| None, &|_| None, Path::new("/"));
        assert_eq!(app("/Applications/RustyOffice.app/Contents/MacOS/rustyoffice"), Kind::Bundle("/Applications/RustyOffice.app".into()));
        for s in ["/Volumes/RustyOffice 1/RustyOffice.app/Contents/MacOS/rustyoffice", "/private/var/folders/x/AppTranslocation/1/d/RustyOffice.app/Contents/MacOS/rustyoffice", "/usr/local/bin/rustyoffice", "/a.app/x/y/rustyoffice"] {
            assert_eq!(app(s), Kind::Unknown, "{s}");
        }
    }
}

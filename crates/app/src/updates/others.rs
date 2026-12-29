//! Windows and macOS. There, what is put is what people would run: the installer, once this program has
//! ended, and the application of the disk image. None of the questions of the system is avoided.
use super::install::{alone, ended, same, settle, spawn, step, swap, version_of, why, write, Private, Step, DAMAGED, DOES_NOT_START};
use super::installed::Kind;
use super::version::Version;
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

/// An installer that was checked, waiting for this program to end. If it is not wanted, it goes away.
#[derive(Debug)]
pub struct Installer {
    /// It is open while this is here. On Windows nobody can write in it nor remove it meanwhile.
    held: File,
    file: PathBuf,
    /// Of a .msi: whether it is for the whole machine.
    msi: Option<bool>,
    _folder: Private,
}
impl PartialEq for Installer {
    fn eq(&self, o: &Installer) -> bool {
        self.file == o.file
    }
}
impl Installer {
    pub(super) fn new(folder: Private, kind: &Kind, name: &str, b: &[u8]) -> Result<Installer, String> {
        let file = folder.path().join(name);
        write(&file, b, true)?;
        let mut o = fs::OpenOptions::new();
        o.read(true);
        #[cfg(windows)]
        // FILE_SHARE_READ, and neither to write nor to remove.
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 1);
        let mut held = o.open(&file).map_err(|e| why(&e))?;
        // From here on it cannot change: now it is seen that it is what was checked.
        let mut there = vec![];
        std::io::Read::read_to_end(&mut held, &mut there).map_err(|e| why(&e))?;
        if there != b {
            return Err(DAMAGED.into());
        }
        let msi = if let Kind::Msi(_, machine) = kind { Some(*machine) } else { None };
        Ok(Installer { held, file, msi, _folder: folder })
    }
    fn order(&self, system: Option<PathBuf>) -> Option<(PathBuf, Vec<OsString>)> {
        let program = if self.msi.is_some() { system.filter(|p| p.is_absolute())?.join("System32").join("msiexec.exe") } else { self.file.clone() };
        Some((program, arguments(self.msi, &self.file)))
    }
    /// It keeps the file open as its input until it ends: nobody can change it before it reads it.
    pub fn run(&self) -> Result<(), String> {
        let (p, a) = self.order(std::env::var_os("SystemRoot").map(PathBuf::from)).ok_or("No se encuentra el programa instalado")?;
        crate::outside::run_installer(&p, &a, &self.held)
    }
}
/// What an installer is told: of a .msi, whether it is for the whole machine. They show how it goes, and ask
/// what they have to ask; no program is closed by them.
pub fn arguments(msi: Option<bool>, file: &Path) -> Vec<OsString> {
    let Some(machine) = msi else { return ["/SP-", "/SILENT", "/NORESTART", "/NOCLOSEAPPLICATIONS", "/REOPEN=1"].map(Into::into).into() };
    let mut a: Vec<OsString> = vec!["/i".into(), file.into(), "/qb".into(), "/norestart".into(), "MSIRESTARTMANAGERCONTROL=Disable".into()];
    if machine {
        a.push("ALLUSERS=1".into());
    }
    a
}

/// The programs of macOS that are used.
pub struct Tools {
    pub hdiutil: PathBuf,
    pub ditto: PathBuf,
    pub codesign: PathBuf,
}
impl Default for Tools {
    fn default() -> Tools {
        Tools { hdiutil: "/usr/bin/hdiutil".into(), ditto: "/usr/bin/ditto".into(), codesign: "/usr/bin/codesign".into() }
    }
}
fn does(p: &Path, args: &[&std::ffi::OsStr]) -> bool {
    let mut c = Command::new(p);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    alone(&mut c);
    spawn(&mut c).is_ok_and(|mut c| ended(&mut c, Duration::from_secs(300)))
}
/// A disk image while it is mounted.
struct Mounted<'a>(&'a Tools, PathBuf);
impl Drop for Mounted<'_> {
    fn drop(&mut self) {
        for how in ["-quiet", "-force"] {
            if does(&self.0.hdiutil, &["detach".as_ref(), self.1.as_os_str(), how.as_ref()]) {
                return;
            }
        }
    }
}
const APP: &str = "RustyOffice.app";
/// The application there was, until the new one has started.
pub(super) fn previous(app: &Path) -> PathBuf {
    app.with_file_name(".RustyOffice.previous.app")
}

/// Changes `app` for the one of a disk image. `None` if it cannot be written there: nothing has changed.
pub(super) fn bundle(folder: &Private, app: &Path, b: &[u8], v: &Version, t: &Tools) -> Result<Option<PathBuf>, String> {
    let (image, m, new) = (folder.path().join("new.dmg"), folder.path().join("image"), folder.path().join("new.app"));
    write(&image, b, false)?;
    step();
    fs::create_dir(&m).map_err(|e| why(&e))?;
    if !same(&image, b) || !does(&t.hdiutil, &["attach".as_ref(), "-nobrowse".as_ref(), "-noautoopen".as_ref(), "-readonly".as_ref(), "-mountpoint".as_ref(), m.as_os_str(), image.as_os_str()]) {
        return Err(DAMAGED.into());
    }
    let mounted = Mounted(t, m.clone());
    step();
    let from = m.join(APP);
    // A folder, and not a link to another place.
    let copied = fs::symlink_metadata(&from).is_ok_and(|x| x.is_dir()) && does(&t.ditto, &[from.as_os_str(), new.as_os_str()]);
    drop(mounted);
    step();
    if !copied || !does(&t.codesign, &["--verify".as_ref(), "--strict".as_ref(), new.as_os_str()]) {
        return Err(DAMAGED.into());
    }
    if version_of(&new.join("Contents/MacOS/rustyoffice"), folder).as_ref() != Some(v) {
        return Err(DOES_NOT_START.into());
    }
    // If the power goes afterwards, all of it is there.
    to_disk(&new).map_err(|e| why(&e))?;
    step();
    // The system may not let one application change another.
    if !swap(&new, app) {
        return Ok(None);
    }
    settle(app);
    step();
    // The old one goes when the new one starts by itself; if it cannot be left there, it is not missed.
    let old = previous(app);
    let _ = fs::remove_dir_all(&old);
    let _ = fs::rename(&new, &old);
    step();
    Ok(Some(app.join("Contents/MacOS/rustyoffice")))
}
fn to_disk(d: &Path) -> std::io::Result<()> {
    for e in fs::read_dir(d)? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            to_disk(&e.path())?;
        } else if t.is_file() {
            File::open(e.path())?.sync_all()?;
        }
    }
    File::open(d)?.sync_all()
}
/// Leaves the disk image where it can be opened, and opens it: the person drags the application.
pub(super) fn by_hand(state: &Path, name: &str, b: &[u8], open: &dyn Fn(&Path) -> Result<(), String>) -> Result<Step, String> {
    let folder = Private::new(state)?;
    let f = folder.path().join(name);
    write(&f, b, false)?;
    open(&f)?;
    // It is being used: `tidy` removes it another day.
    folder.leave();
    Ok(Step::Opened)
}

/// The new version has started: what the installation left goes.
pub fn tidy(kind: &Kind, state: &Path) {
    if let Kind::Bundle(app) = kind {
        let _ = fs::remove_dir_all(previous(app));
        if let Some(d) = app.parent() {
            Private::tidy(d);
        }
    }
    Private::tidy(state);
}

/// What waits for this program to end.
pub type Waiting = Arc<Installer>;
#[cfg(test)]
pub fn sample(d: &Path) -> Waiting {
    fs::create_dir_all(d).unwrap();
    Installer::new(Private::new(d).unwrap(), &Kind::Setup(d.into()), "a-setup.exe", b"MZ").unwrap().into()
}
#[cfg(test)]
impl Installer {
    pub fn folder(&self) -> &Path {
        self._folder.path()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn args(i: &Installer) -> Vec<String> {
        i.order(Some("/windows".into())).unwrap().1.iter().map(|a| a.to_str().unwrap().to_string()).collect()
    }
    #[test]
    fn what_windows_runs() {
        let d = testdir::TempDir::new("installer");
        fs::create_dir_all(&*d).unwrap();
        let new = |k: Kind, n: &str| Installer::new(Private::new(&d).unwrap(), &k, n, b"MZ").unwrap();
        let i = new(Kind::Setup("/x".into()), "a-setup.exe");
        let f = i.file.clone();
        assert_eq!(i.order(None).unwrap().0, f);
        assert!(args(&i).contains(&"/NOCLOSEAPPLICATIONS".to_string()) && !args(&i).iter().any(|a| a.contains("SUPPRESS")), "it does not close anything, nor is it silent about what goes wrong");
        assert_eq!(fs::read(&f).unwrap(), b"MZ");
        assert_eq!(i.run(), Err(crate::outside::SHUT.into()), "nothing is run in the tests");
        drop(i);
        assert!(!f.exists() && !f.parent().unwrap().exists());
        let i = new(Kind::Msi("/x".into(), false), "a.msi");
        assert_eq!(i.order(Some("/windows".into())).unwrap().0, Path::new("/windows/System32/msiexec.exe"));
        assert!(i.order(Some("windows".into())).is_none() && i.order(None).is_none(), "never one of another folder");
        assert!(!args(&i).contains(&"ALLUSERS=1".to_string()));
        assert!(args(&Installer { msi: Some(true), ..i }).contains(&"ALLUSERS=1".to_string()));
    }
    /// With the programs of the system: an image like those that are published, over another application.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_real_tools() {
        use std::os::unix::fs::PermissionsExt;
        let d = testdir::TempDir::new("mac-real");
        let make = |at: &Path, v: &str| {
            let m = at.join("Contents/MacOS");
            fs::create_dir_all(&m).unwrap();
            fs::write(at.join("Contents/Info.plist"), "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>rustyoffice</string><key>CFBundleIdentifier</key><string>example.test</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>").unwrap();
            fs::write(m.join("rustyoffice"), format!("#!/bin/sh\necho 'RustyOffice {v}'\n")).unwrap();
            fs::set_permissions(m.join("rustyoffice"), fs::Permissions::from_mode(0o755)).unwrap();
            let o = Command::new("/usr/bin/codesign").args(["--force", "--sign", "-", "--timestamp=none"]).arg(at).output().unwrap();
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        };
        let (app, dmg) = (d.join("Applications").join(APP), d.join("a.dmg"));
        make(&app, "1.0.0");
        make(&d.join("image").join(APP), "2.0.0");
        // It is sometimes busy, on the machines that build.
        let made = (0..5).any(|_| Command::new("/usr/bin/hdiutil").args(["create", "-quiet", "-ov", "-volname", "x", "-format", "UDZO", "-fs", "HFS+", "-srcfolder"]).arg(d.join("image")).arg(&dmg).status().is_ok_and(|s| s.success()));
        assert!(made);
        let v = Version::read("2.0.0").unwrap();
        let folder = Private::new(app.parent().unwrap()).unwrap();
        let exe = app.join("Contents/MacOS/rustyoffice");
        assert_eq!(bundle(&folder, &app, &fs::read(&dmg).unwrap(), &v, &Tools::default()), Ok(Some(exe.clone())));
        assert_eq!(version_of(&exe, &folder), Some(v));
        assert_eq!(version_of(&previous(&app).join("Contents/MacOS/rustyoffice"), &folder), Version::read("1.0.0"));
        drop(folder);
        tidy(&Kind::Bundle(app.clone()), &d.join("state"));
        assert_eq!(fs::read_dir(app.parent().unwrap()).unwrap().count(), 1);
    }
}

#[cfg(all(test, windows))]
mod held {
    use super::*;
    /// This program ends when the installer starts, and it has not read anything yet.
    #[test]
    fn nobody_changes_it_while_it_is_installed() {
        let d = testdir::TempDir::new("held");
        fs::create_dir_all(&*d).unwrap();
        let i = Installer::new(Private::new(&d).unwrap(), &Kind::Setup("x".into()), "a-setup.exe", b"MZ").unwrap();
        let f = i.file.clone();
        let mut c = crate::outside::order_to_install(Path::new("ping"), &["-n".into(), "60".into(), "127.0.0.1".into()], &i.held).unwrap().spawn().unwrap();
        let Installer { held, _folder: folder, .. } = i;
        drop(held);
        assert!(c.try_wait().unwrap().is_none(), "it goes on");
        let other = d.join("other.exe");
        fs::write(&other, b"XX").unwrap();
        assert!(fs::rename(&f, f.with_file_name("b.exe")).is_err());
        assert!(fs::rename(&other, &f).is_err());
        assert!(fs::remove_file(&f).is_err());
        assert!(fs::write(&f, b"XX").is_err());
        assert!(fs::OpenOptions::new().append(true).open(&f).is_err());
        assert!(fs::rename(folder.path(), d.join("moved")).is_err());
        assert_eq!(fs::read(&f).unwrap(), b"MZ", "and it can be read");
        c.kill().unwrap();
        c.wait().unwrap();
        // And when it ends it is free.
        assert!((0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            fs::remove_file(&f).is_ok()
        }));
    }
}

//! Conversion to PDF with LibreOffice, isolated and without macros.
use crate::platform;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const TIMEOUT: Duration = Duration::from_secs(60);
static TURN: Mutex<()> = Mutex::new(());

pub fn cache() -> Option<PathBuf> {
    // Tests make copies to print and open elsewhere: never in the user's cache.
    #[cfg(test)]
    let d = Some(testdir::shared().join("cache"));
    #[cfg(not(test))]
    let d = platform::base_cache().map(|d| crate::component::folder(&d));
    d
}

fn folder(p: &Path) -> std::io::Result<()> {
    platform::private_dir(p)
}

/// Own private folder for a temporary file. It is deleted after a day.
pub fn new_dir() -> std::io::Result<PathBuf> {
    static N: AtomicU32 = AtomicU32::new(0);
    let base = cache().ok_or_else(|| std::io::Error::other("no hay carpeta de caché"))?;
    let d = base.join("pdf").join(format!("copy-{}-{}", ooxml::own_number(), N.fetch_add(1, Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    folder(&d)?;
    Ok(d)
}

/// Deletes conversions older than a day.
pub fn clear(base: &Path) {
    let Ok(d) = std::fs::read_dir(base.join("pdf")) else { return };
    for e in d.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|t| t > Duration::from_secs(86_400));
        // A copy of a protected document goes at once.
        if (old || crate::encrypted::is_protected_copy(&e.path())) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn settings(macros: bool) -> String {
    let p = |path: &str, n: &str, v: &str| {
        format!("<item oor:path=\"/org.openoffice.{path}\"><prop oor:name=\"{n}\" oor:op=\"fuse\"><value>{v}</value></prop></item>\n")
    };
    let s = "Office.Common/Security/Scripting";
    let mut t = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<oor:items xmlns:oor=\"http://openoffice.org/2001/registry\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n");
    t += &p(s, "MacroSecurityLevel", if macros { "0" } else { "3" });
    t += &p(s, "DisableMacrosExecution", if macros { "false" } else { "true" });
    t += &p(s, "BlockUntrustedRefererLinks", "true");
    t += &p(s, "DisableActiveContent", if macros { "false" } else { "true" });
    t += &p("Office.Writer/Content/Update", "Link", "0");
    t += &p("Office.Calc/Content/Update", "Link", "1");
    t += "</oor:items>\n";
    t
}

pub fn program() -> Option<PathBuf> {
    platform::soffice()
}

pub fn convert(file: &Path, base: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let p = program().ok_or("LibreOffice no está instalado")?;
    if !crate::outside::is_open() {
        return Err(crate::outside::SHUT.into());
    }
    convert_with(&p, file, base, cancel, TIMEOUT, false)
}

fn convert_with(program: &Path, file: &Path, base: &Path, cancel: &AtomicBool, timeout: Duration, macros: bool) -> Result<PathBuf, String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let e = |x: std::io::Error| trf!("no se pudo preparar la conversión: {}", x);
    // A profile only allows one conversion at a time.
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    if cancel.load(Relaxed) {
        return Err("cancelado".into());
    }
    let profile = crate::component::renamed(base, "perfil", "profile");
    folder(&profile.join("user")).map_err(e)?;
    // Always rewritten: nothing can have turned macros back on.
    std::fs::write(profile.join("user/registrymodifications.xcu"), settings(macros)).map_err(e)?;
    let dir = base.join("pdf").join(format!("{}-{}", ooxml::own_number(), N.fetch_add(1, Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    folder(&dir).map_err(e)?;
    // A name of our own: the original could be mistaken for an option or a filter.
    let ext: String = file.extension().map(|x| x.to_string_lossy().chars().filter(char::is_ascii_alphanumeric).take(8).collect()).unwrap_or_default();
    let copy = dir.join(format!("documento.{ext}"));
    std::fs::copy(file, &copy).map_err(e)?;
    platform::make_private(&copy);
    let profile_uri = format!("-env:UserInstallation={}", platform::file_url(&profile));
    let mut h = platform::own_process_group(
        Command::new(program)
            .arg(profile_uri)
            .args(["--headless", "--norestore", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
            .arg(&dir)
            .arg(&copy)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )
    .spawn()
        .map_err(|e| trf!("no se pudo iniciar LibreOffice: {}", e))?;
    let t = Instant::now();
    let end = loop {
        match h.try_wait() {
            Ok(Some(_)) => break Ok(()),
            Ok(None) if cancel.load(Relaxed) => break Err("cancelado".to_string()),
            Ok(None) if t.elapsed() > timeout => break Err("LibreOffice ha tardado demasiado".to_string()),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => break Err(e.to_string()),
        }
    };
    if end.is_err() {
        platform::kill_group(&mut h);
        let _ = h.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }
    end?;
    let _ = std::fs::remove_file(&copy);
    let pdf = dir.join("documento.pdf");
    if !pdf.is_file() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("LibreOffice no pudo convertir el archivo".into());
    }
    let name: String = file.file_stem().map(|s| s.to_string_lossy().replace('/', "_")).unwrap_or("documento".into());
    let end = dir.join(format!("{name}.pdf"));
    Ok(if std::fs::rename(&pdf, &end).is_ok() { end } else { pdf })
}

// A shell script, process groups and /proc: Linux only.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    fn base(n: &str) -> PathBuf {
        let d = testdir::shared_file(&format!("libreoffice-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn cancels_and_leaves_no_processes() {
        use std::os::unix::fs::PermissionsExt;
        let d = base("cancela");
        let fake = d.join("soffice");
        std::fs::write(&fake, format!("#!/bin/sh\nsleep 30 &\necho $! > {}/pid\nwait\n", d.display())).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(d.join("a.odt"), "x").unwrap();
        let c = AtomicBool::new(false);
        let t = Instant::now();
        let r = std::thread::scope(|s| {
            let h = s.spawn(|| convert_with(&fake, &d.join("a.odt"), &d, &c, TIMEOUT, false));
            while !std::fs::read_to_string(d.join("pid")).is_ok_and(|s| s.ends_with('\n')) {
                std::thread::sleep(Duration::from_millis(20));
            }
            c.store(true, Relaxed);
            h.join().unwrap()
        });
        assert_eq!(r, Err("cancelado".into()));
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(100));
        let pid = std::fs::read_to_string(d.join("pid")).unwrap();
        let alive = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).is_ok_and(|s| !s.contains(") Z"));
        assert!(!alive, "el nieto debe morir también");
        let r = convert_with(&fake, &d.join("a.odt"), &d, &AtomicBool::new(false), Duration::from_millis(200), false);
        assert_eq!(r, Err("LibreOffice ha tardado demasiado".into()));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// The state and the processor time of each process of a group.
    fn processes(group: u32) -> Vec<(char, Duration)> {
        // SAFETY: only asks for a number.
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let one = |e: std::fs::DirEntry| {
            let s = std::fs::read_to_string(e.path().join("stat")).ok()?;
            // After the name, that may have anything: state, parent, group.
            let v: Vec<&str> = s.rsplit_once(") ")?.1.split(' ').collect();
            let n = |k: usize| v.get(k)?.parse::<u64>().ok();
            (n(2)? == group as u64).then_some((v[0].chars().next()?, Duration::from_secs_f64((n(11)? + n(12)?) as f64 / ticks)))
        };
        std::fs::read_dir("/proc").unwrap().flatten().filter_map(one).collect()
    }
    fn processor(group: u32) -> Duration {
        processes(group).iter().map(|p| p.1).sum()
    }
    /// Whether it has nothing to do: asleep for a while, and not waiting for its turn or the disk.
    fn resting(group: u32) -> bool {
        let before = processor(group);
        (0..20).all(|_| {
            std::thread::sleep(Duration::from_millis(50));
            processes(group).iter().all(|p| p.0 == 'S')
        }) && processor(group) <= before + Duration::from_millis(50)
    }
    #[test]
    fn macros_disabled() {
        use std::os::unix::process::CommandExt;
        let Some(p) = program() else { return };
        let d = base("macros");
        let token = d.join("testigo");
        // When opened, its macro creates the file named by RUSTYOFFICE_SENTINEL.
        std::fs::write(d.join("m.odt"), include_bytes!("../tests/fixtures/macro.odt")).unwrap();
        let no = AtomicBool::new(false);
        // They never run when converting. The profile is also checked by opening the document,
        // with a control that proves the macro works if it is allowed.
        let profile = d.join("perfil/user");
        folder(&profile).unwrap();
        // LibreOffice locks the document while it has it open: that says it got that far.
        let lock = d.join(".~lock.m.odt#");
        let open = |macros: bool| {
            // One that was killed leaves it there, and then the document is not opened again.
            let _ = std::fs::remove_file(&lock);
            std::fs::write(profile.join("registrymodifications.xcu"), settings(macros)).unwrap();
            let mut h = Command::new(&p)
                .arg(format!("-env:UserInstallation={}", platform::file_url(&d.join("perfil"))))
                .args(["--headless", "--norestore"])
                .arg(d.join("m.odt"))
                .env("RUSTYOFFICE_SENTINEL", &token)
                // Killed below, LibreOffice leaves its lu*.tmp folders behind: keep them in `d`.
                .env("TMPDIR", &d)
                .process_group(0)
                .spawn()
                .unwrap();
            // How long it takes to start depends on what else the machine is doing: what is
            // counted is the processor it has had, and the clock only for one that hangs.
            let group = h.id();
            let (t, mut opened) = (Instant::now(), None);
            while !token.exists() && t.elapsed() < Duration::from_secs(600) {
                let spent = processor(group);
                if opened.is_none() && lock.exists() {
                    opened = Some((spent, Instant::now()));
                }
                // With the document open, the macro is among the first things it does.
                if opened.is_some_and(|(s, t)| t.elapsed() > Duration::from_secs(4) && (spent > s + Duration::from_secs(2) || resting(group))) || spent > Duration::from_secs(60) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            unsafe { libc::kill(-(group as i32), libc::SIGKILL) };
            h.wait().unwrap();
            assert!(opened.is_some() || token.exists(), "LibreOffice did not open the document");
            token.exists()
        };
        assert!(open(true), "la prueba debe ser capaz de detectar la macro");
        std::fs::remove_file(&token).unwrap();
        assert!(!open(false));
        // Not the limit of the program, that is for whoever waits for it.
        let pdf = convert_with(&p, &d.join("m.odt"), &d, &no, Duration::from_secs(600), false).unwrap();
        assert!(std::fs::read(pdf).unwrap().starts_with(b"%PDF") && !token.exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}

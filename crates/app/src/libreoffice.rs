//! Conversión a PDF con LibreOffice, aislada y sin macros.
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const TIEMPO: Duration = Duration::from_secs(60);
static TURNO: Mutex<()> = Mutex::new(());

pub fn cache() -> Option<PathBuf> {
    let d = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    d.or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".cache"))).map(|d| crate::componente::carpeta(&d))
}

fn carpeta(p: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p)
}

/// Carpeta propia y privada para un archivo temporal. Se borra al cabo de un día.
pub fn carpeta_nueva() -> std::io::Result<PathBuf> {
    static N: AtomicU32 = AtomicU32::new(0);
    let base = cache().ok_or_else(|| std::io::Error::other("no hay carpeta de caché"))?;
    let d = base.join("pdf").join(format!("copia-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    carpeta(&d)?;
    Ok(d)
}

/// Borra conversiones de hace más de un día.
pub fn limpiar(base: &Path) {
    let Ok(d) = std::fs::read_dir(base.join("pdf")) else { return };
    for e in d.flatten() {
        let viejo = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|t| t > Duration::from_secs(86_400));
        if viejo && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn ajustes(macros: bool) -> String {
    let p = |ruta: &str, n: &str, v: &str| {
        format!("<item oor:path=\"/org.openoffice.{ruta}\"><prop oor:name=\"{n}\" oor:op=\"fuse\"><value>{v}</value></prop></item>\n")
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

pub fn programa() -> Option<PathBuf> {
    let p = std::env::var_os("PATH")?;
    std::env::split_paths(&p).map(|d| d.join("soffice")).find(|f| {
        f.is_absolute() && f.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

pub fn convertir(archivo: &Path, base: &Path, cancelar: &AtomicBool) -> Result<PathBuf, String> {
    let p = programa().ok_or("LibreOffice no está instalado")?;
    convertir_con(&p, archivo, base, cancelar, TIEMPO, false)
}

fn convertir_con(programa: &Path, archivo: &Path, base: &Path, cancelar: &AtomicBool, tiempo: Duration, macros: bool) -> Result<PathBuf, String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let e = |x: std::io::Error| format!("no se pudo preparar la conversión: {x}");
    // Un perfil solo admite una conversión a la vez.
    let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
    if cancelar.load(Relaxed) {
        return Err("cancelado".into());
    }
    let perfil = base.join("perfil");
    carpeta(&perfil.join("user")).map_err(e)?;
    // Se reescribe siempre: nada puede haber reactivado las macros.
    std::fs::write(perfil.join("user/registrymodifications.xcu"), ajustes(macros)).map_err(e)?;
    let dir = base.join("pdf").join(format!("{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    carpeta(&dir).map_err(e)?;
    // Nombre propio: el original podría confundirse con una opción o con un filtro.
    let ext: String = archivo.extension().map(|x| x.to_string_lossy().chars().filter(char::is_ascii_alphanumeric).take(8).collect()).unwrap_or_default();
    let copia = dir.join(format!("documento.{ext}"));
    std::fs::copy(archivo, &copia).map_err(e)?;
    let _ = std::fs::set_permissions(&copia, std::fs::Permissions::from_mode(0o600));
    let mut perfil_uri = "-env:UserInstallation=file://".to_string();
    perfil_uri += &uri(&perfil);
    let mut h = Command::new(programa)
        .arg(perfil_uri)
        .args(["--headless", "--norestore", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
        .arg(&dir)
        .arg(&copia)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("no se pudo iniciar LibreOffice: {e}"))?;
    let t = Instant::now();
    let fin = loop {
        match h.try_wait() {
            Ok(Some(_)) => break Ok(()),
            Ok(None) if cancelar.load(Relaxed) => break Err("cancelado".to_string()),
            Ok(None) if t.elapsed() > tiempo => break Err("LibreOffice ha tardado demasiado".to_string()),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => break Err(e.to_string()),
        }
    };
    if fin.is_err() {
        // SAFETY: el grupo lo hemos creado nosotros y el hijo aún no se ha recogido.
        unsafe { libc::kill(-(h.id() as i32), libc::SIGKILL) };
        let _ = h.wait();
        let _ = std::fs::remove_dir_all(&dir);
    }
    fin?;
    let _ = std::fs::remove_file(&copia);
    let pdf = dir.join("documento.pdf");
    if !pdf.is_file() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("LibreOffice no pudo convertir el archivo".into());
    }
    let nombre: String = archivo.file_stem().map(|s| s.to_string_lossy().replace('/', "_")).unwrap_or("documento".into());
    let fin = dir.join(format!("{nombre}.pdf"));
    Ok(if std::fs::rename(&pdf, &fin).is_ok() { fin } else { pdf })
}

fn uri(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut s = String::new();
    for b in p.as_os_str().as_bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => s.push(*b as char),
            _ => s += &format!("%{b:02X}"),
        }
    }
    s
}

/// Abre con el programa predeterminado, sin esperar.
pub fn abrir_fuera(que: &std::ffi::OsStr) -> Result<(), String> {
    let mut h = Command::new("xdg-open")
        .arg(que)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("no se pudo abrir: {e}"))?;
    std::thread::spawn(move || h.wait());
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn base(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-lo-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    #[test]
    fn se_cancela_y_no_deja_procesos() {
        let d = base("cancela");
        let falso = d.join("soffice");
        std::fs::write(&falso, format!("#!/bin/sh\nsleep 30 &\necho $! > {}/pid\nwait\n", d.display())).unwrap();
        std::fs::set_permissions(&falso, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(d.join("a.odt"), "x").unwrap();
        let c = AtomicBool::new(false);
        let t = Instant::now();
        let r = std::thread::scope(|s| {
            let h = s.spawn(|| convertir_con(&falso, &d.join("a.odt"), &d, &c, TIEMPO, false));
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
        let vivo = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).is_ok_and(|s| !s.contains(") Z"));
        assert!(!vivo, "el nieto debe morir también");
        let r = convertir_con(&falso, &d.join("a.odt"), &d, &AtomicBool::new(false), Duration::from_millis(200), false);
        assert_eq!(r, Err("LibreOffice ha tardado demasiado".into()));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn macros_desactivadas() {
        let Some(p) = programa() else { return };
        let d = base("macros");
        let testigo = d.join("testigo");
        // Al abrirse, su macro crea el archivo que diga OFICINA_TESTIGO.
        std::fs::write(d.join("m.odt"), include_bytes!("../pruebas/macro.odt")).unwrap();
        let no = AtomicBool::new(false);
        // Al convertir no se ejecutan nunca. Se comprueba además el perfil abriendo el documento,
        // con un control que demuestra que la macro funciona si se permite.
        let perfil = d.join("perfil/user");
        carpeta(&perfil).unwrap();
        let abrir = |macros, segundos| {
            std::fs::write(perfil.join("registrymodifications.xcu"), ajustes(macros)).unwrap();
            let mut h = Command::new(&p)
                .arg(format!("-env:UserInstallation=file://{}", uri(&d.join("perfil"))))
                .args(["--headless", "--norestore"])
                .arg(d.join("m.odt"))
                .env("OFICINA_TESTIGO", &testigo)
                .process_group(0)
                .spawn()
                .unwrap();
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(segundos) && !testigo.exists() {
                std::thread::sleep(Duration::from_millis(50));
            }
            unsafe { libc::kill(-(h.id() as i32), libc::SIGKILL) };
            h.wait().unwrap();
            testigo.exists()
        };
        assert!(abrir(true, 30), "la prueba debe ser capaz de detectar la macro");
        std::fs::remove_file(&testigo).unwrap();
        assert!(!abrir(false, 6));
        let pdf = convertir_con(&p, &d.join("m.odt"), &d, &no, TIEMPO, false).unwrap();
        assert!(std::fs::read(pdf).unwrap().starts_with(b"%PDF") && !testigo.exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}

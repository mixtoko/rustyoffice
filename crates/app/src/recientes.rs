//! Recent documents, shared by all components.
//! One line per document, newest first: seconds, tab and path.
use crate::plataforma;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAXIMO: usize = 50;
/// Anything larger than this is not a recent-files list.
const TOPE: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Reciente {
    pub ruta: PathBuf,
    /// Seconds since 1970.
    pub cuando: u64,
}

pub fn archivo() -> Option<PathBuf> {
    plataforma::base_estado().map(|d| crate::componente::carpeta(&d).join("recientes"))
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn analizar(b: &[u8]) -> Vec<Reciente> {
    let mut v: Vec<Reciente> = vec![];
    for l in b.split(|c| *c == b'\n') {
        let Some(i) = l.iter().position(|c| *c == b'\t') else { continue };
        let Some(cuando) = std::str::from_utf8(&l[..i]).ok().and_then(|s| s.parse().ok()) else { continue };
        let Some(ruta) = plataforma::ruta_de_bytes(&l[i + 1..]) else { continue };
        if ruta.is_absolute() && !v.iter().any(|r| r.ruta == ruta) {
            v.push(Reciente { ruta, cuando });
        }
        if v.len() == MAXIMO {
            break;
        }
    }
    v
}
fn componer(v: &[Reciente]) -> Vec<u8> {
    let mut b = vec![];
    for r in v.iter().take(MAXIMO) {
        let Some(ruta) = plataforma::bytes_de_ruta(&r.ruta) else { continue };
        b.extend(r.cuando.to_string().bytes());
        b.push(b'\t');
        b.extend(ruta.iter());
        b.push(b'\n');
    }
    b
}

fn leer_de(p: &Path) -> Vec<Reciente> {
    use std::io::Read;
    let mut b = vec![];
    match std::fs::File::open(p).map(|f| f.take(TOPE).read_to_end(&mut b)) {
        Ok(Ok(_)) => analizar(&b),
        _ => vec![],
    }
}
pub fn leer() -> Vec<Reciente> {
    archivo().map(|p| leer_de(&p)).unwrap_or_default()
}

/// Changes the list with the lock held, so two windows do not step on each other.
fn cambiar(p: &Path, f: impl FnOnce(&mut Vec<Reciente>)) -> std::io::Result<()> {
    let dir = p.parent().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let c = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".cerrojo"))?;
    // Without waiting forever: if someone else holds it, carry on without it.
    for _ in 0..50 {
        // flock(LOCK_EX | LOCK_NB) on Unix, LockFileEx on Windows.
        if c.try_lock().is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut v = leer_de(p);
    let antes = v.clone();
    f(&mut v);
    v.truncate(MAXIMO);
    if v != antes {
        ooxml::guardar_atomico(p, &componer(&v)).map_err(|e| std::io::Error::other(e.to_string()))?;
    }
    Ok(())
}
fn poner(v: &mut Vec<Reciente>, ruta: &Path, cuando: u64) {
    v.retain(|r| r.ruta != ruta);
    v.insert(0, Reciente { ruta: ruta.to_path_buf(), cuando });
}

/// Puts the document first. In another thread: it never delays anything.
pub fn apuntar(ruta: &Path) {
    // A line break would break the list; relative paths do not say where the file is.
    // Only with a real window: not for screenshots, PDF export or tests.
    if !crate::EN_ESCRITORIO.load(Relaxed) || !ruta.is_absolute() || ruta.as_os_str().as_encoded_bytes().contains(&b'\n') {
        return;
    }
    let (Some(p), ruta) = (archivo(), ruta.to_path_buf()) else { return };
    std::thread::spawn(move || {
        let _ = cambiar(&p, |v| poner(v, &ruta, ahora()));
    });
}
/// Removes one from the list.
pub fn quitar(ruta: &Path) {
    if let Some(p) = archivo() {
        let _ = cambiar(&p, |v| v.retain(|r| r.ruta != ruta));
    }
}

const MESES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];
/// Civil date (year, month 1-12, day) for a number of days since 1970.
fn civil(dias: i64) -> (i64, u32, u32) {
    // Howard Hinnant's algorithm.
    let z = dias + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
/// «hoy, 14:05», «ayer, 9:30», «3 dic» or «3 dic 2025», in local time.
pub fn fecha(cuando: u64, ahora: u64, desfase: impl Fn(i64) -> i64) -> String {
    let (c, a) = (cuando as i64, ahora as i64);
    let (lc, la) = (c + desfase(c), a + desfase(a));
    let (dc, da) = (lc.div_euclid(86400), la.div_euclid(86400));
    let s = lc.rem_euclid(86400);
    let hora = format!("{}:{:02}", s / 3600, s % 3600 / 60);
    let (y, m, d) = civil(dc);
    match da - dc {
        0 => trf!("hoy, {}", hora),
        1 => trf!("ayer, {}", hora),
        _ if civil(da).0 == y => format!("{d} {}", crate::idioma::tr(MESES[m as usize - 1])),
        _ => format!("{d} {} {y}", crate::idioma::tr(MESES[m as usize - 1])),
    }
}
pub fn fecha_local(cuando: u64) -> String {
    fecha(cuando, ahora(), ooxml::desfase_local)
}
/// Folder to show, with `~` instead of the home folder.
pub fn carpeta(ruta: &Path) -> String {
    let d = ruta.parent().unwrap_or(Path::new("/"));
    if let Some(c) = plataforma::casa() {
        if let Ok(r) = d.strip_prefix(&c) {
            return if r.as_os_str().is_empty() { "~".into() } else { Path::new("~").join(r).display().to_string() };
        }
    }
    d.display().to_string()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// An absolute path on any system (on Windows it needs a drive).
    fn abs(s: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(format!("C:{s}")) } else { s.into() }
    }
    fn temporal(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-recientes-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("oficina/recientes")
    }
    #[test]
    fn lista_sin_repetidos_y_con_tope() {
        let p = temporal("tope");
        for i in 0..60 {
            cambiar(&p, |v| poner(v, &abs(&format!("/d/{}.docx", i % 55)), i)).unwrap();
        }
        cambiar(&p, |v| poner(v, &abs("/d/3.docx"), 99)).unwrap();
        let v = leer_de(&p);
        assert_eq!(v.len(), MAXIMO);
        assert_eq!(v[0], Reciente { ruta: abs("/d/3.docx"), cuando: 99 });
        assert_eq!(v[1].ruta, abs("/d/4.docx"));
        assert_eq!(v.iter().filter(|r| r.ruta == abs("/d/3.docx")).count(), 1);
        cambiar(&p, |v| v.retain(|r| r.ruta != abs("/d/3.docx"))).unwrap();
        assert_eq!(leer_de(&p).len(), MAXIMO - 1);
        std::fs::remove_dir_all(p.parent().unwrap().parent().unwrap()).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn rutas_raras_y_basura() {
        use std::os::unix::ffi::OsStrExt;
        let raro = PathBuf::from(std::ffi::OsStr::from_bytes(b"/a b/\xff\tx.xlsx"));
        let b = componer(&[Reciente { ruta: raro.clone(), cuando: 5 }]);
        assert_eq!(analizar(&b), vec![Reciente { ruta: raro, cuando: 5 }]);
        // Broken, relative or undated lines are skipped.
        assert_eq!(analizar(b"basura\nx\t/a.docx\n7\trelativa.docx\n\xff\xfe\n8\t/b.docx").len(), 1);
        assert!(analizar(&[0xFF; 3000]).is_empty());
        assert!(leer_de(Path::new("/no/existe")).is_empty());
    }
    #[test]
    fn varios_a_la_vez() {
        let p = temporal("hilos");
        let h: Vec<_> = (0..8)
            .map(|i| {
                let p = p.clone();
                std::thread::spawn(move || cambiar(&p, |v| poner(v, &abs(&format!("/h/{i}.xlsx")), i)).unwrap())
            })
            .collect();
        h.into_iter().for_each(|h| h.join().unwrap());
        assert_eq!(leer_de(&p).len(), 8, "el cerrojo evita perder ninguno");
        std::fs::remove_dir_all(p.parent().unwrap().parent().unwrap()).unwrap();
    }
    #[test]
    fn fechas() {
        let utc = |_: i64| 0;
        // 18-12-2026 12:00 UTC.
        let hoy: u64 = 1797595200;
        assert_eq!(civil((hoy / 86400) as i64), (2026, 12, 18));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(fecha(hoy - 3600, hoy, utc), "hoy, 11:00");
        assert_eq!(fecha(hoy - 86400 + 65, hoy, utc), "ayer, 12:01");
        assert_eq!(fecha(hoy - 86400 * 5, hoy, utc), "13 dic");
        assert_eq!(fecha(hoy - 86400 * 365, hoy, utc), "18 dic 2025");
        // The offset changes the day: at 23:30 UTC it is already tomorrow in Madrid.
        assert_eq!(fecha(hoy + 41400, hoy + 41400, |_| 3600), "hoy, 0:30");
        assert_eq!(fecha(hoy, hoy + 41400, |_| 3600), "ayer, 13:00");
    }
    #[test]
    fn carpeta_con_casa() {
        let casa = plataforma::casa().unwrap();
        assert_eq!(carpeta(&casa.join("Documentos").join("a.docx")), Path::new("~").join("Documentos").display().to_string());
        assert_eq!(carpeta(&casa.join("a.docx")), "~");
        assert_eq!(carpeta(&abs("/srv/x/a.docx")), abs("/srv/x").display().to_string());
    }
}

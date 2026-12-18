//! Recovery copies: what has not been saved is copied every few minutes to
//! `$XDG_STATE_HOME/oficina/recuperacion/` so it is not lost if the application closes badly.
//!
//! Each process writes only its own files: `sesion-PID` (with the process start time, so it is not
//! mistaken for another one that reuses the PID), and per document `PID-ID.ext` (the copy) and `PID-ID.info`
//! (where it comes from). A clean exit leaves nothing behind. Whatever is left from a process that no
//! longer exists belongs to a session that closed badly, and is offered on startup.
//!
//! Everything that touches the disk goes through a thread of its own, in order: writing, flushing and
//! renaming do not slow down the interface, and a deletion never overtakes an earlier write.
use crate::ajustes::{escribir_atomico, Ajustes};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A larger copy is not offered: it is not ours or it is broken.
const MAX_COPIA: u64 = 512 << 20;
const MAX_ENTRADAS: usize = 2000;

/// Where a copy comes from.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Info {
    /// Original file; empty if the document had no name.
    pub ruta: PathBuf,
    pub titulo: String,
    /// Extension of the copy, which says how to read it.
    pub ext: String,
    /// Seconds since 1970 when the copy was made.
    pub fecha: u64,
    /// Date and size of the original when it was read, so changes from another program are not overwritten.
    pub sello: Option<(SystemTime, u64)>,
}
impl Info {
    fn texto(&self) -> String {
        let mut a = Ajustes::default();
        let r = crate::plataforma::bytes_de_ruta(&self.ruta).unwrap_or_default();
        let r = &r[..];
        match std::str::from_utf8(r) {
            Ok(s) if !s.chars().any(char::is_control) => a.poner("ruta", s),
            _ => a.poner("ruta_hex", r.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        }
        a.poner("titulo", &self.titulo);
        a.poner("ext", &self.ext);
        a.poner("fecha", self.fecha.to_string());
        if let Some((t, n)) = self.sello {
            let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
            a.poner("sello", format!("{} {} {n}", d.as_secs(), d.subsec_nanos()));
        }
        a.texto()
    }
    fn analizar(s: &str) -> Option<Info> {
        let a = Ajustes::analizar(s);
        let ruta = match (a.valor("ruta"), a.valor("ruta_hex")) {
            (Some(r), _) => PathBuf::from(r),
            (None, Some(h)) if h.len() % 2 == 0 && h.is_ascii() => {
                let b: Option<Vec<u8>> = (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok()).collect();
                b.and_then(|b| crate::plataforma::ruta_de_bytes(&b)).unwrap_or_default()
            }
            _ => PathBuf::new(),
        };
        let ext = a.valor("ext")?.to_ascii_lowercase();
        if ext.is_empty() || ext.len() > 5 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let sello = a.valor("sello").and_then(|s| {
            let mut v = s.split(' ').map(|x| x.parse::<u64>().ok());
            let (s, ns, n) = (v.next()??, v.next()??, v.next()??);
            Some((UNIX_EPOCH + Duration::new(s, ns.min(999_999_999) as u32), n))
        });
        Some(Info { ruta, titulo: a.valor("titulo").unwrap_or("Sin título").to_string(), ext, fecha: a.valor("fecha").and_then(|f| f.parse().ok()).unwrap_or(0), sello })
    }
}

/// Copy from another session, which closed badly.
#[derive(Clone, Debug, PartialEq)]
pub struct Huerfana {
    pub copia: PathBuf,
    pub info: Info,
    pid: u32,
}
impl Huerfana {
    fn ficha(&self) -> PathBuf {
        self.copia.with_extension("info")
    }
}

type Trabajo = Box<dyn FnOnce() + Send>;

pub struct Almacen {
    pub dir: PathBuf,
    pid: u32,
    inicio: u64,
    /// Documents with a copy, by their tab number.
    vivas: HashSet<u64>,
    sesion: bool,
    obrero: Option<Sender<Trabajo>>,
    /// Set on a normal exit: copies still queued are not written any more.
    cerrado: Arc<AtomicBool>,
}

/// Start time of the process (in ticks since the system booted).
fn arranque(pid: u32) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name is in parentheses and may contain spaces: count from the last one.
    s[s.rfind(')')? + 1..].split_whitespace().nth(19)?.parse().ok()
}
pub fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Almacen {
    pub fn nuevo(dir: PathBuf) -> Almacen {
        let pid = std::process::id();
        Self::con_pid(dir, pid, arranque(pid).unwrap_or(0))
    }
    /// With another process, to simulate in tests a session that closed badly.
    pub fn con_pid(dir: PathBuf, pid: u32, inicio: u64) -> Almacen {
        Almacen { dir, pid, inicio, vivas: HashSet::new(), sesion: false, obrero: None, cerrado: Default::default() }
    }
    pub fn por_defecto() -> Option<Almacen> {
        Some(Self::nuevo(crate::ajustes::dir_estado()?.join("recuperacion")))
    }
    fn mandar(&mut self, t: Trabajo) {
        if self.obrero.is_none() {
            let (tx, rx) = channel::<Trabajo>();
            // If the thread cannot be created, it is done right here.
            let h = std::thread::Builder::new().name("recuperacion".into()).stack_size(256 << 10).spawn(move || rx.into_iter().for_each(|t| t()));
            if h.is_err() {
                return t();
            }
            self.obrero = Some(tx);
        }
        if let Some(Err(e)) = self.obrero.as_ref().map(|o| o.send(t)) {
            (e.0)();
        }
    }
    /// Waits for the disk to be up to date, at most `max`.
    pub fn esperar(&mut self, max: Duration) {
        let (tx, rx) = channel();
        self.mandar(Box::new(move || {
            let _ = tx.send(());
        }));
        let _ = rx.recv_timeout(max);
    }
    fn nombre(&self, id: u64, ext: &str) -> PathBuf {
        self.dir.join(format!("{}-{id}.{ext}", self.pid))
    }
    fn ficha_sesion(&self) -> PathBuf {
        self.dir.join(format!("sesion-{}", self.pid))
    }
    pub fn tiene(&self, id: u64) -> bool {
        self.vivas.contains(&id)
    }
    /// Copy of a document. It replaces the previous one of the same document.
    pub fn guardar(&mut self, id: u64, info: Info, b: Vec<u8>) {
        let sesion = (!self.sesion).then(|| (self.ficha_sesion(), format!("pid={}\ninicio={}\n", self.pid, self.inicio)));
        self.sesion = true;
        self.vivas.insert(id);
        let (copia, ficha) = (self.nombre(id, &info.ext), self.nombre(id, "info"));
        let texto = info.texto();
        let cerrado = self.cerrado.clone();
        self.mandar(Box::new(move || {
            if cerrado.load(Relaxed) {
                return;
            }
            if let Some((r, s)) = sesion {
                let _ = escribir_atomico(&r, s.as_bytes());
            }
            // The info file goes afterwards: a copy without an info file is not offered.
            if escribir_atomico(&copia, &b).is_ok() {
                let _ = escribir_atomico(&ficha, texto.as_bytes());
            }
        }));
    }
    /// Removes the copy of a document that was saved or closed without saving.
    pub fn borrar(&mut self, id: u64) {
        if !self.vivas.remove(&id) {
            return;
        }
        let (ficha, pre) = (self.nombre(id, "info"), format!("{}-{id}.", self.pid));
        let dir = self.dir.clone();
        let sesion = self.vivas.is_empty().then(|| self.ficha_sesion());
        self.sesion &= sesion.is_none();
        self.mandar(Box::new(move || {
            // The info file first: if something is cut off halfway, what is left is no longer offered.
            let _ = std::fs::remove_file(ficha);
            borrar_con(&dir, &pre);
            if let Some(s) = sesion {
                let _ = std::fs::remove_file(s);
            }
        }));
    }
    /// Normal exit: nothing of this session is left. Waits until it is done.
    pub fn terminar(&mut self) {
        if !self.sesion && self.vivas.is_empty() {
            // Deletions may still be queued (the last copy was just removed): they must reach the
            // disk before the process ends, or a stale session file is left behind.
            if self.obrero.is_some() {
                self.esperar(Duration::from_secs(3));
            }
            return;
        }
        // Done here and not in the worker, which may be stuck behind a slow disk: nothing of this
        // session may be left to be offered back. Queued copies are dropped.
        self.cerrado.store(true, Relaxed);
        let pre = format!("{}-", self.pid);
        let barrer = |a: &Almacen| {
            for id in &a.vivas {
                let _ = std::fs::remove_file(a.nombre(*id, "info"));
            }
            borrar_con(&a.dir, &pre);
            let _ = std::fs::remove_file(a.ficha_sesion());
        };
        barrer(self);
        // A copy being written right now lands after the sweep: wait for it and sweep again.
        self.esperar(Duration::from_secs(3));
        barrer(self);
        self.vivas.clear();
        self.sesion = false;
        self.cerrado = Default::default();
    }

    /// Copies from sessions that are no longer running. Without copies, only an empty directory is read.
    pub fn huerfanas(&self) -> Vec<Huerfana> {
        let Ok(d) = std::fs::read_dir(&self.dir) else { return vec![] };
        let nombres: Vec<String> = d.flatten().take(MAX_ENTRADAS).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        if nombres.is_empty() {
            return vec![];
        }
        let mut vivos: std::collections::HashMap<u32, bool> = Default::default();
        let mut vivo = |pid: u32| *vivos.entry(pid).or_insert_with(|| self.sesion_viva(pid));
        let mut v = vec![];
        for n in &nombres {
            let Some(base) = n.strip_suffix(".info") else { continue };
            let Some(pid) = base.split_once('-').and_then(|(p, id)| id.parse::<u64>().ok().and(p.parse::<u32>().ok())) else { continue };
            if pid == self.pid || vivo(pid) {
                continue;
            }
            let ficha = self.dir.join(n);
            let Some(info) = std::fs::read_to_string(&ficha).ok().and_then(|s| Info::analizar(&s)) else { continue };
            let copia = self.dir.join(format!("{base}.{}", info.ext));
            match std::fs::metadata(&copia) {
                Ok(m) if m.is_file() && m.len() <= MAX_COPIA => v.push(Huerfana { copia, info, pid }),
                _ => {}
            }
        }
        v.sort_by(|a, b| b.info.fecha.cmp(&a.info.fecha).then(a.copia.cmp(&b.copia)));
        v
    }
    fn sesion_viva(&self, pid: u32) -> bool {
        let Ok(s) = std::fs::read_to_string(self.dir.join(format!("sesion-{pid}"))) else { return false };
        let inicio = Ajustes::analizar(&s).valor("inicio").and_then(|v| v.parse::<u64>().ok());
        match (arranque(pid), inicio) {
            (Some(a), Some(i)) => a == i,
            // Without /proc it cannot be known: check whether the process exists.
            (None, _) if Path::new("/proc/self").exists() => false,
            _ => crate::plataforma::proceso_vivo(pid),
        }
    }
    /// Takes over the copy from another session: nobody else will offer it. Returns its content.
    pub fn adoptar(&mut self, h: &Huerfana, id: u64) -> Result<Vec<u8>, String> {
        let mia = self.nombre(id, &h.info.ext);
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        // Renaming is atomic: if another window took it first, it fails.
        std::fs::rename(&h.copia, &mia).map_err(|_| "otra ventana ya la ha recuperado".to_string())?;
        let _ = std::fs::remove_file(h.ficha());
        self.limpiar_sesion(h.pid);
        let b = std::fs::read(&mia).map_err(|e| e.to_string())?;
        // It stays protected until saved, like any other.
        let sesion = (!self.sesion).then(|| (self.ficha_sesion(), format!("pid={}\ninicio={}\n", self.pid, self.inicio)));
        self.sesion = true;
        self.vivas.insert(id);
        let (ficha, texto) = (self.nombre(id, "info"), h.info.texto());
        self.mandar(Box::new(move || {
            if let Some((r, s)) = sesion {
                let _ = escribir_atomico(&r, s.as_bytes());
            }
            let _ = escribir_atomico(&ficha, texto.as_bytes());
        }));
        Ok(b)
    }
    /// Reads a copy without taking it over (to save it elsewhere).
    pub fn leer(h: &Huerfana) -> Result<Vec<u8>, String> {
        std::fs::read(&h.copia).map_err(|e| e.to_string())
    }
    pub fn descartar(&self, h: &Huerfana) {
        let _ = std::fs::remove_file(h.ficha());
        let _ = std::fs::remove_file(&h.copia);
        self.limpiar_sesion(h.pid);
    }
    /// Removes what is left of a dead session if it has no more copies to offer.
    fn limpiar_sesion(&self, pid: u32) {
        let pre = format!("{pid}-");
        let quedan = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().any(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            n.starts_with(&pre) && n.ends_with(".info")
        });
        if !quedan {
            borrar_con(&self.dir, &pre);
            let _ = std::fs::remove_file(self.dir.join(format!("sesion-{pid}")));
        }
    }
}

/// Deletes the files in the folder that start like this (copies and half-written temporaries).
fn borrar_con(dir: &Path, pre: &str) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name();
        let n = n.to_string_lossy();
        let tmp = n.strip_prefix('.').is_some_and(|r| r.starts_with(pre) && r.ends_with(".tmp"));
        if n.starts_with(pre) || tmp {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-recup-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    /// PID of a process that has already ended.
    #[cfg(target_os = "linux")]
    fn pid_muerto() -> u32 {
        let mut h = std::process::Command::new("true").spawn().unwrap();
        let pid = h.id();
        h.wait().unwrap();
        pid
    }
    fn info(ruta: &str, ext: &str) -> Info {
        Info { ruta: ruta.into(), titulo: "Carta.docx".into(), ext: ext.into(), fecha: ahora(), sello: Some((UNIX_EPOCH + Duration::new(1_700_000_000, 5), 42)) }
    }

    #[test]
    fn ficha_de_ida_y_vuelta() {
        let i = info("/home/x/Documentos/carta=1.docx", "docx");
        assert_eq!(Info::analizar(&i.texto()), Some(i));
        // A name with line breaks or bytes that are not UTF-8.
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let raro = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/a\nb\xff.docx".to_vec()));
            let i = Info { ruta: raro, ..info("", "xlsx") };
            assert_eq!(Info::analizar(&i.texto()), Some(i));
        }
        assert_eq!(Info::analizar("ext=../../x\n"), None);
        assert_eq!(Info::analizar("ruta_hex=zz\next=docx\n").map(|i| i.ruta), Some(PathBuf::new()));
    }

    #[test]
    fn sin_copias_no_hay_nada() {
        let d = carpeta("vacia");
        let a = Almacen::nuevo(d.clone());
        assert!(a.huerfanas().is_empty());
        assert!(!d.exists(), "mirar no crea la carpeta");
    }

    #[test]
    fn salir_con_el_disco_lento() {
        let d = carpeta("lento");
        let mut a = Almacen::con_pid(d.clone(), 4_000_000, 1);
        a.guardar(1, info("", "docx"), b"uno".to_vec());
        a.esperar(Duration::from_secs(5));
        // The worker is stuck (a slow disk) with another copy queued behind.
        let (suelta, espera) = channel::<()>();
        a.mandar(Box::new(move || {
            let _ = espera.recv_timeout(Duration::from_secs(10));
        }));
        a.guardar(2, info("", "xlsx"), b"dos".to_vec());
        let t = std::time::Instant::now();
        a.esperar(Duration::from_millis(10));
        let cerrar = std::thread::spawn(move || {
            a.terminar();
            a
        });
        std::thread::sleep(Duration::from_millis(50));
        let _ = suelta.send(());
        let mut a = cerrar.join().unwrap();
        assert!(t.elapsed() < Duration::from_secs(5));
        a.esperar(Duration::from_secs(5));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "{:?}", std::fs::read_dir(&d).unwrap().collect::<Vec<_>>());
        // It still works afterwards.
        a.guardar(3, info("", "docx"), b"tres".to_vec());
        a.esperar(Duration::from_secs(5));
        assert!(d.join("4000000-3.docx").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn cierre_normal_no_deja_nada() {
        let d = carpeta("normal");
        let mut a = Almacen::nuevo(d.clone());
        a.guardar(1, info("/x/a.docx", "docx"), b"uno".to_vec());
        a.guardar(2, info("", "xlsx"), b"dos".to_vec());
        a.guardar(1, info("/x/a.docx", "docx"), b"uno bis".to_vec());
        a.esperar(Duration::from_secs(5));
        let pid = std::process::id();
        assert_eq!(std::fs::read(d.join(format!("{pid}-1.docx"))).unwrap(), b"uno bis");
        assert!(d.join(format!("sesion-{pid}")).exists());
        // Our own are not orphans: this session is still alive.
        assert!(Almacen::nuevo(d.clone()).huerfanas().is_empty());
        a.borrar(1);
        a.esperar(Duration::from_secs(5));
        assert!(!d.join(format!("{pid}-1.docx")).exists());
        assert!(d.join(format!("sesion-{pid}")).exists());
        a.terminar();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "{:?}", std::fs::read_dir(&d).unwrap().collect::<Vec<_>>());
        std::fs::remove_dir_all(d).unwrap();
    }

    // Needs /proc and `true`.
    #[cfg(target_os = "linux")]
    #[test]
    fn cierre_inesperado() {
        let d = carpeta("cierre");
        // A session cut off without finishing: its process no longer exists.
        let muerto = pid_muerto();
        let mut vieja = Almacen::con_pid(d.clone(), muerto, 1);
        vieja.guardar(7, info("/x/carta.docx", "docx"), b"contenido".to_vec());
        vieja.guardar(8, info("", "xlsx"), b"libro".to_vec());
        vieja.esperar(Duration::from_secs(5));
        drop(vieja);
        // Half-written leftovers from the interrupted write: they are not offered.
        std::fs::write(d.join(format!("{muerto}-9.docx")), b"sin ficha").unwrap();
        std::fs::write(d.join(format!(".{muerto}-9.docx.{muerto}.tmp")), b"a medias").unwrap();
        // A live session of another window: not offered either.
        let mut viva = Almacen::con_pid(d.clone(), std::process::id(), arranque(std::process::id()).unwrap());
        viva.pid = 1; // init always exists...
        viva.inicio = arranque(1).unwrap_or(0);
        viva.guardar(1, info("/x/otra.docx", "docx"), b"viva".to_vec());
        viva.esperar(Duration::from_secs(5));

        let mut nueva = Almacen::nuevo(d.clone());
        let h = nueva.huerfanas();
        assert_eq!(h.len(), 2, "{h:?}");
        let carta = h.iter().find(|h| h.info.ext == "docx").unwrap();
        assert_eq!(carta.info.ruta, PathBuf::from("/x/carta.docx"));
        assert_eq!(carta.info.sello, info("", "docx").sello);
        // Recover: this session takes it over, protected the same way.
        assert_eq!(nueva.adoptar(carta, 3).unwrap(), b"contenido");
        assert!(nueva.adoptar(carta, 4).is_err(), "solo una vez");
        let libro = nueva.huerfanas();
        assert_eq!(libro.len(), 1);
        nueva.descartar(&libro[0]);
        assert!(nueva.huerfanas().is_empty());
        nueva.esperar(Duration::from_secs(5));
        let pid = std::process::id();
        assert!(d.join(format!("{pid}-3.docx")).exists() && d.join(format!("{pid}-3.info")).exists());
        // Nothing is left of the dead session.
        let restos: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(&muerto.to_string())).collect();
        assert!(restos.is_empty(), "{restos:?}");
        nueva.terminar();
        viva.terminar();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn pid_reutilizado() {
        let d = carpeta("reuso");
        // The PID exists, but it is another process: it started at another time.
        let mut a = Almacen::con_pid(d.clone(), 1, 12345);
        a.guardar(1, info("/x/a.docx", "docx"), b"x".to_vec());
        a.esperar(Duration::from_secs(5));
        // Without /proc (macOS, Windows) only whether PID 1 exists can be told.
        let otro = arranque(1).is_some() || !crate::plataforma::proceso_vivo(1);
        assert_eq!(Almacen::nuevo(d.clone()).huerfanas().len(), if otro { 1 } else { 0 });
        std::fs::remove_dir_all(d).unwrap();
    }
}

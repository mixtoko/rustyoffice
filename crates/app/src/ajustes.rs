//! Preferences shared by RustyWriter, RustyCalc and RustyImpress.
//!
//! Stored as `key=value` lines in `$XDG_CONFIG_HOME/rustyoffice/ajustes` (or `~/.config/…`), read
//! lazily the first time something asks (not at startup) and written atomically. The theme keeps its
//! own file (`rustyoffice/tema`) and the spell checker its switches (`rustyoffice/ortografia`), so
//! nothing changes for existing users.
//!
//! To read a setting from any module: `crate::ajustes::nombre_usuario()`, `idioma()`, `unidades()`,
//! `fuente()`, `tam()`, `minutos_recuperacion()`, `guardar_automatico()`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// Más que esto no es un archivo de ajustes.
const MAX_ARCHIVO: u64 = 64 << 10;
pub const MINUTOS_DEFECTO: u32 = 10;
pub const FUENTE_DEFECTO: &str = "Calibri";
pub const TAM_DEFECTO: f32 = 11.;

pub(crate) fn xdg(var: &str, resto: &str) -> Option<PathBuf> {
    // The spec asks for absolute paths: a relative one is ignored.
    let d = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
    d.or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(resto)))
}
/// The suite's configuration folder (migrated from the old name by `componente::carpeta`).
pub fn dir_config() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config").map(|d| crate::componente::carpeta(&d))
}
/// State that must survive a crash (recovery copies).
pub fn dir_estado() -> Option<PathBuf> {
    xdg("XDG_STATE_HOME", ".local/state").map(|d| crate::componente::carpeta(&d))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unidades {
    Cm,
    Pulgadas,
}
#[allow(dead_code)] // API for rulers and page setup.
impl Unidades {
    /// Puntos tipográficos por unidad.
    pub fn puntos(self) -> f32 {
        match self {
            Unidades::Cm => 72. / 2.54,
            Unidades::Pulgadas => 72.,
        }
    }
    pub fn simbolo(self) -> &'static str {
        match self {
            Unidades::Cm => "cm",
            Unidades::Pulgadas => "\"",
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Ajustes {
    mapa: BTreeMap<String, String>,
}
impl Ajustes {
    pub fn analizar(s: &str) -> Ajustes {
        let mut mapa = BTreeMap::new();
        for l in s.lines().take(1000) {
            let l = l.trim();
            if l.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = l.split_once('=') {
                let k = k.trim();
                if !k.is_empty() && k.len() < 64 {
                    mapa.insert(k.to_string(), v.trim().chars().take(500).collect());
                }
            }
        }
        Ajustes { mapa }
    }
    /// Lo que haya en el archivo; si no existe o no se entiende, lo de fábrica.
    pub fn leer(ruta: &Path) -> Ajustes {
        use std::io::Read;
        let mut s = String::new();
        let ok = std::fs::File::open(ruta).and_then(|f| f.take(MAX_ARCHIVO).read_to_string(&mut s));
        if ok.is_err() {
            return Ajustes::default();
        }
        Ajustes::analizar(&s)
    }
    pub fn texto(&self) -> String {
        let mut s = String::from("# Preferencias de Oficina (Folio, Ábaco y Proyector)\n");
        for (k, v) in &self.mapa {
            s.push_str(&format!("{k}={v}\n"));
        }
        s
    }
    /// Escribe en un temporal de la misma carpeta y lo cambia de una vez: nunca queda a medias.
    pub fn guardar(&self, ruta: &Path) -> std::io::Result<()> {
        escribir_atomico(ruta, self.texto().as_bytes())
    }
    pub fn valor(&self, k: &str) -> Option<&str> {
        self.mapa.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
    pub fn poner(&mut self, k: &str, v: impl Into<String>) {
        // Una línea por ajuste: un salto lo partiría.
        let v: String = v.into().chars().filter(|c| !c.is_control()).collect();
        self.mapa.insert(k.into(), v);
    }
    pub fn quitar(&mut self, k: &str) {
        self.mapa.remove(k);
    }

    pub fn nombre(&self) -> String {
        self.valor("nombre").map(str::to_string).unwrap_or_else(nombre_del_sistema)
    }
    /// Cada cuántos minutos se hace la copia de recuperación; 0 es nunca.
    pub fn minutos(&self) -> u32 {
        self.valor("recuperacion_minutos").and_then(|v| v.parse().ok()).map_or(MINUTOS_DEFECTO, |m: u32| m.min(240))
    }
    pub fn guardar_auto(&self) -> bool {
        matches!(self.valor("guardar_automaticamente"), Some("si" | "sí" | "1" | "true"))
    }
    pub fn idioma(&self) -> String {
        self.valor("idioma").map(str::to_string).unwrap_or_else(idioma_del_sistema)
    }
    pub fn unidades(&self) -> Unidades {
        match self.valor("unidades") {
            Some("pulgadas" | "in") => Unidades::Pulgadas,
            Some(_) => Unidades::Cm,
            None if idioma_del_sistema() == "en-US" => Unidades::Pulgadas,
            None => Unidades::Cm,
        }
    }
    pub fn fuente(&self) -> String {
        self.valor("fuente").map_or(FUENTE_DEFECTO.into(), str::to_string)
    }
    pub fn tam(&self) -> f32 {
        self.valor("tam").and_then(|v| v.replace(',', ".").parse().ok()).filter(|t: &f32| (1. ..=400.).contains(t)).unwrap_or(TAM_DEFECTO)
    }
}

/// Escritura atómica: temporal en la misma carpeta, a disco, y cambio de nombre.
pub fn escribir_atomico(ruta: &Path, b: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = ruta.parent().ok_or_else(|| std::io::Error::other("ruta sin carpeta"))?;
    std::fs::create_dir_all(dir)?;
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{nombre}.{}.tmp", std::process::id()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(b)?;
        f.sync_all()?;
        std::fs::rename(&tmp, ruta)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn ruta() -> Option<PathBuf> {
    // Tests never read or write the user's settings.
    if cfg!(test) {
        return None;
    }
    dir_config().map(|d| d.join("ajustes"))
}
fn global() -> &'static RwLock<Ajustes> {
    static A: OnceLock<RwLock<Ajustes>> = OnceLock::new();
    A.get_or_init(|| RwLock::new(ruta().map(|r| Ajustes::leer(&r)).unwrap_or_default()))
}
/// Copia de los ajustes de este proceso.
pub fn actuales() -> Ajustes {
    global().read().unwrap_or_else(|e| e.into_inner()).clone()
}
/// Relee el archivo: otra ventana de la suite puede haberlo cambiado.
pub fn releer() -> Ajustes {
    let a = ruta().map(|r| Ajustes::leer(&r)).unwrap_or_default();
    *global().write().unwrap_or_else(|e| e.into_inner()) = a.clone();
    a
}
/// Cambia los ajustes partiendo de lo que hay en disco, y los guarda.
pub fn cambiar(f: impl FnOnce(&mut Ajustes)) -> Result<(), String> {
    let mut a = releer();
    f(&mut a);
    if cfg!(test) {
        // Parallel tests share this process: they must not see each other's settings.
        return Ok(());
    }
    let r = ruta().ok_or("no se sabe dónde guardar las preferencias")?;
    a.guardar(&r).map_err(|e| format!("no se han guardado las preferencias: {e}"))?;
    *global().write().unwrap_or_else(|e| e.into_inner()) = a;
    Ok(())
}

/// Nombre para comentarios y control de cambios.
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn nombre_usuario() -> String {
    actuales().nombre()
}
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn minutos_recuperacion() -> u32 {
    actuales().minutos()
}
pub fn guardar_automatico() -> bool {
    actuales().guardar_auto()
}
/// Idioma por defecto del corrector, como `es-ES`.
pub fn idioma() -> String {
    actuales().idioma()
}
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn unidades() -> Unidades {
    actuales().unidades()
}
/// Fuente y tamaño (en puntos) de los documentos nuevos.
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn fuente() -> String {
    actuales().fuente()
}
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn tam() -> f32 {
    actuales().tam()
}
/// Saved theme: `Some(true)` dark, `Some(false)` light, `None` the desktop's. Read here without
/// touching what the startup read decided (the donate banner); never the user's file in tests.
pub fn tema() -> Option<bool> {
    if cfg!(test) {
        return None;
    }
    let t = crate::ajuste_tema().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.lines().find_map(|l| match l.trim() {
        "oscuro" => Some(true),
        "claro" => Some(false),
        _ => None,
    })
}
pub fn poner_tema(t: Option<bool>) {
    if cfg!(test) {
        return;
    }
    match t {
        Some(o) => crate::guardar_tema(o),
        None => {
            // The file keeps other lines (the donate banner): only the theme goes.
            if let Some(p) = crate::ajuste_tema() {
                if let Ok(viejo) = std::fs::read_to_string(&p) {
                    let s: String = viejo.lines().filter(|l| !matches!(l.trim(), "oscuro" | "claro" | "")).map(|l| format!("{l}\n")).collect();
                    let _ = if s.is_empty() { std::fs::remove_file(&p) } else { escribir_atomico(&p, s.as_bytes()) };
                }
            }
        }
    }
}

/// Nombre real de la cuenta (el campo GECOS), o el de usuario.
pub fn nombre_del_sistema() -> String {
    // SAFETY: getpwuid_r escribe en el búfer que le damos y deja `r` a nulo si no encuentra nada.
    let de_passwd = unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut b = vec![0 as libc::c_char; 4096];
        let mut r: *mut libc::passwd = std::ptr::null_mut();
        if libc::getpwuid_r(libc::getuid(), &mut pw, b.as_mut_ptr(), b.len(), &mut r) == 0 && !r.is_null() {
            let s = |p: *const libc::c_char| if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() };
            let real = s(pw.pw_gecos).split(',').next().unwrap_or("").trim().to_string();
            Some(if real.is_empty() { s(pw.pw_name) } else { real })
        } else {
            None
        }
    };
    de_passwd.filter(|s| !s.is_empty()).or_else(|| std::env::var("USER").ok()).unwrap_or_default()
}
/// `es_ES.UTF-8` → `es-ES`. Without a clear locale (and in tests), Spanish.
pub fn idioma_del_sistema() -> String {
    if cfg!(test) {
        return crate::vista_word::ortografia::IDIOMA_DEFECTO.into();
    }
    let l = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()).unwrap_or_default();
    codigo(&l).unwrap_or_else(|| crate::vista_word::ortografia::IDIOMA_DEFECTO.into())
}
fn codigo(l: &str) -> Option<String> {
    let l = l.split(['.', '@']).next()?;
    let (a, b) = l.split_once(['_', '-']).unwrap_or((l, ""));
    if a.len() < 2 || a.len() > 3 || !a.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(if b.is_empty() { a.to_lowercase() } else { format!("{}-{}", a.to_lowercase(), b.to_uppercase()) })
}
#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn leer_y_escribir() {
        let d = std::env::temp_dir().join(format!("oficina-ajustes-{}", std::process::id()));
        let r = d.join("sub/ajustes");
        // Sin archivo, lo de fábrica.
        let a = Ajustes::leer(&r);
        assert_eq!(a.minutos(), MINUTOS_DEFECTO);
        assert!(!a.guardar_auto());
        assert_eq!(a.fuente(), FUENTE_DEFECTO);
        assert_eq!(a.tam(), TAM_DEFECTO);
        assert!(!a.nombre().is_empty());
        let mut a = a;
        a.poner("nombre", "Ana\nPérez");
        a.poner("recuperacion_minutos", "5");
        a.poner("guardar_automaticamente", "si");
        a.poner("unidades", "pulgadas");
        a.poner("tam", "12,5");
        a.guardar(&r).unwrap();
        let b = Ajustes::leer(&r);
        assert_eq!(a, b);
        assert_eq!(b.nombre(), "AnaPérez");
        assert_eq!(b.minutos(), 5);
        assert!(b.guardar_auto());
        assert_eq!(b.unidades(), Unidades::Pulgadas);
        assert_eq!(b.tam(), 12.5);
        // Ningún temporal suelto.
        assert_eq!(std::fs::read_dir(r.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn entradas_raras() {
        let a = Ajustes::analizar("# c\n=x\nsin igual\n tam = 900 \nrecuperacion_minutos=-3\nidioma=\n");
        assert_eq!(a.tam(), TAM_DEFECTO);
        assert_eq!(a.minutos(), MINUTOS_DEFECTO);
        assert!(!a.idioma().is_empty());
        let a = Ajustes::analizar(&"x=1\n".repeat(5000));
        assert_eq!(a.valor("x"), Some("1"));
    }
    #[test]
    fn codigos_de_idioma() {
        assert_eq!(codigo("es_ES.UTF-8").as_deref(), Some("es-ES"));
        assert_eq!(codigo("ca_ES@valencia").as_deref(), Some("ca-ES"));
        assert_eq!(codigo("en").as_deref(), Some("en"));
        assert_eq!(codigo("C"), None);
        assert_eq!(codigo("POSIX"), None);
    }
}

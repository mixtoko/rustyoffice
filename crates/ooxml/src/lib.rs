//! Base común: paquete ZIP de OOXML, relaciones, XML, tema, formatos de número y gráficos.
pub mod clave;
pub mod arbol;
pub mod partes;
pub mod formato;
pub mod grafico;
pub mod tema;
pub mod papel;
pub mod propiedades;
pub mod regional;
pub mod xml;

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xml::{Lector, Nodo};

const MAX_PARTE: u64 = 512 << 20;
const MAX_TOTAL: u64 = 1 << 30;

#[derive(Debug, Clone)]
pub enum Error {
    Danado(String),
    Protegido,
    Grande,
    Io(String),
}

impl Error {
    pub(crate) fn de_io(e: std::io::Error) -> Error {
        if e.to_string() == MARCA_GRANDE {
            Error::Grande
        } else {
            Error::Danado(format!("no se pudo descomprimir ({e})"))
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Danado(d) => write!(f, "El archivo está dañado o no es válido: {d}."),
            Error::Protegido => write!(
                f,
                "El archivo tiene contraseña o usa un formato antiguo con otra extensión."
            ),
            Error::Grande => write!(f, "El archivo es demasiado grande para abrirlo con seguridad."),
            Error::Io(e) => write!(f, "No se pudo leer el archivo: {e}."),
        }
    }
}
impl std::error::Error for Error {}

const MARCA_GRANDE: &str = "oficina: parte demasiado grande";

struct Limitado<'a, R> {
    r: R,
    queda: u64,
    /// Lo que queda para todo el archivo.
    total: &'a mut u64,
}
impl<R: Read> Read for Limitado<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(b)?;
        self.queda = self
            .queda
            .checked_sub(n as u64)
            .ok_or_else(|| std::io::Error::other(MARCA_GRANDE))?;
        *self.total = self.total.checked_sub(n as u64).ok_or_else(|| std::io::Error::other(MARCA_GRANDE))?;
        Ok(n)
    }
}

#[derive(Debug, Clone)]
pub struct Relacion {
    /// Último tramo del tipo: `image`, `worksheet`, `hyperlink`...
    pub tipo: String,
    /// Ruta dentro del paquete, o la dirección si es externa.
    pub destino: String,
    pub externa: bool,
}
pub type Relaciones = HashMap<String, Relacion>;

trait Fuente: Read + Seek + Send {}
impl<T: Read + Seek + Send> Fuente for T {}

/// Partes cambiadas o nuevas: nombre tal como se escribe y contenido; sin contenido, borrada.
pub type Cambios = std::collections::BTreeMap<String, (String, Option<Arc<Vec<u8>>>)>;

pub struct Paquete {
    zip: Option<zip::ZipArchive<Box<dyn Fuente>>>,
    indice: HashMap<String, usize>,
    max_parte: u64,
    queda: u64,
    pub cambios: Cambios,
}

impl Paquete {
    pub fn abrir(p: &Path) -> Result<Paquete, Error> {
        let f = File::open(p).map_err(|e| {
            Error::Io(match e.kind() {
                std::io::ErrorKind::NotFound => "no existe".into(),
                std::io::ErrorKind::PermissionDenied => "no tienes permiso".into(),
                _ => e.to_string(),
            })
        })?;
        Self::de(Box::new(BufReader::new(f)))
    }
    /// Sobre una copia en memoria: no depende de lo que le pase después al archivo.
    pub fn de_bytes(b: Vec<u8>) -> Result<Paquete, Error> {
        Self::de(Box::new(Cursor::new(b)))
    }
    pub fn de_compartido(b: Arc<Vec<u8>>) -> Result<Paquete, Error> {
        struct B(Arc<Vec<u8>>);
        impl AsRef<[u8]> for B {
            fn as_ref(&self) -> &[u8] {
                &self.0
            }
        }
        Self::de(Box::new(Cursor::new(B(b))))
    }
    /// Documento nuevo, hecho solo de partes en memoria.
    pub fn nuevo(partes: &[(&str, &str)]) -> Paquete {
        let mut q = Paquete { zip: None, indice: HashMap::new(), max_parte: MAX_PARTE, queda: u64::MAX, cambios: Default::default() };
        partes.iter().for_each(|(n, b)| q.poner(n, b.as_bytes().to_vec()));
        q
    }
    fn de(mut f: Box<dyn Fuente>) -> Result<Paquete, Error> {
        let mut m = [0u8; 8];
        let n = f.read(&mut m).map_err(|e| Error::Io(e.to_string()))?;
        if n == 8 && m == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
            return Err(Error::Protegido);
        }
        f.rewind().map_err(|e| Error::Io(e.to_string()))?;
        let mut zip = zip::ZipArchive::new(f)
            .map_err(|_| Error::Danado("no es un documento de Office".into()))?;
        let mut indice = HashMap::new();
        let mut total = 0u64;
        for i in 0..zip.len() {
            let e = zip.by_index_raw(i).map_err(|e| Error::Danado(e.to_string()))?;
            if e.encrypted() {
                return Err(Error::Protegido);
            }
            total = total.saturating_add(e.size());
            if let Ok(n) = e.name() {
                indice.insert(normal(&n), i);
            }
        }
        if total > MAX_TOTAL {
            return Err(Error::Grande);
        }
        // Cada parte se lee una vez, o alguna más: muchas hojas sobre la misma parte no valen.
        Ok(Paquete { zip: Some(zip), indice, max_parte: MAX_PARTE, queda: total * 2 + (16 << 20), cambios: Default::default() })
    }

    pub fn existe(&self, n: &str) -> bool {
        match self.cambios.get(&normal(n)) {
            Some(c) => c.1.is_some(),
            None => self.indice.contains_key(&normal(n)),
        }
    }
    pub fn poner(&mut self, n: &str, b: Vec<u8>) {
        self.cambios.insert(normal(n), (n.trim_start_matches('/').into(), Some(Arc::new(b))));
    }
    pub fn borrar(&mut self, n: &str) {
        self.cambios.insert(normal(n), (n.into(), None));
    }
    /// Vuelve a permitir leer todo el paquete: cada edición relee partes.
    pub fn renovar(&mut self) {
        self.queda = MAX_TOTAL * 2;
    }
    /// Escribe el paquete: lo no cambiado se copia tal cual, sin recomprimir.
    pub fn escribir(&mut self) -> Result<Vec<u8>, Error> {
        let mal = |e: &dyn fmt::Display| Error::Io(e.to_string());
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(false);
        let mut escritas = std::collections::HashSet::new();
        if let Some(a) = &mut self.zip {
            for i in 0..a.len() {
                let e = a.by_index_raw(i).map_err(|e| mal(&e))?;
                let k = e.name().map(|n| normal(&n)).unwrap_or_default();
                match self.cambios.get(&k) {
                    None => z.raw_copy_file(e).map_err(|e| mal(&e))?,
                    Some((_, None)) => {}
                    Some((_, Some(b))) => {
                        let n = e.name().map(|n| n.to_string()).unwrap_or_default();
                        drop(e);
                        // Un nombre repetido en el ZIP se escribe una sola vez.
                        if escritas.insert(k) {
                            z.start_file(n, op).map_err(|e| mal(&e))?;
                            z.write_all(b).map_err(|e| mal(&e))?;
                        }
                    }
                }
            }
        }
        // `[Content_Types].xml` empieza por un carácter que ordena antes que las letras.
        for (k, (n, b)) in &self.cambios {
            if let Some(b) = b.as_ref().filter(|_| !escritas.contains(k) && !self.indice.contains_key(k)) {
                z.start_file(n.as_str(), op).map_err(|e| mal(&e))?;
                z.write_all(b).map_err(|e| mal(&e))?;
            }
        }
        Ok(z.finish().map_err(|e| mal(&e))?.into_inner())
    }

    pub fn nombres(&self) -> impl Iterator<Item = &str> {
        let quitada = |k: &String| self.cambios.get(k).is_some_and(|c| c.1.is_none());
        let nuevas = self.cambios.iter().filter(|(k, c)| c.1.is_some() && !self.indice.contains_key(*k)).map(|(k, _)| k);
        self.indice.keys().filter(move |k| !quitada(k)).chain(nuevas).map(|s| s.as_str())
    }

    pub fn con_parte<T>(
        &mut self,
        n: &str,
        f: impl FnOnce(&mut dyn Read) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if let Some((_, b)) = self.cambios.get(&normal(n)) {
            let b = b.clone().ok_or_else(|| Error::Danado(format!("falta {n}")))?;
            return f(&mut &b[..]);
        }
        let i = *self
            .indice
            .get(&normal(n))
            .ok_or_else(|| Error::Danado(format!("falta {n}")))?;
        let zip = self.zip.as_mut().ok_or_else(|| Error::Danado(format!("falta {n}")))?;
        let e = zip.by_index(i).map_err(|e| Error::Danado(e.to_string()))?;
        if e.size() > self.max_parte {
            return Err(Error::Grande);
        }
        f(&mut Limitado { r: e, queda: self.max_parte, total: &mut self.queda })
    }

    pub fn parte(&mut self, n: &str) -> Result<Vec<u8>, Error> {
        self.con_parte(n, |r| {
            let mut v = Vec::new();
            r.read_to_end(&mut v).map_err(Error::de_io)?;
            Ok(v)
        })
    }

    pub fn xml(&mut self, n: &str) -> Result<Nodo, Error> {
        self.con_parte(n, |r| {
            let mut l = Lector::nuevo(r)?;
            loop {
                match l.sig()? {
                    xml::Ev::Abre => return l.nodo(),
                    xml::Ev::Fin => return Err(Error::Danado("XML vacío".into())),
                    _ => {}
                }
            }
        })
    }

    /// Relaciones de una parte; vacío si no tiene. `""` da las del paquete.
    pub fn relaciones(&mut self, parte: &str) -> Relaciones {
        let (dir, base) = parte.rsplit_once('/').unwrap_or(("", parte));
        let r = if dir.is_empty() { format!("_rels/{base}.rels") } else { format!("{dir}/_rels/{base}.rels") };
        let Ok(n) = self.xml(&r) else { return HashMap::new() };
        n.todos("Relationship")
            .filter_map(|x| {
                let externa = x.atr("TargetMode") == Some("External");
                let d = x.atr("Target")?;
                Some((
                    x.atr("Id")?.to_string(),
                    Relacion {
                        tipo: x.atr("Type")?.rsplit('/').next()?.to_string(),
                        destino: if externa { d.into() } else { resolver(dir, d) },
                        externa,
                    },
                ))
            })
            .collect()
    }

    /// Parte principal (`officeDocument`).
    pub fn principal(&mut self) -> Result<String, Error> {
        self.relaciones("")
            .into_values()
            .find(|r| r.tipo == "officeDocument")
            .map(|r| r.destino)
            .ok_or_else(|| Error::Danado("falta el documento principal".into()))
    }

    pub fn tema(&mut self, rels: &Relaciones) -> tema::Tema {
        rels.values()
            .find(|r| r.tipo == "theme")
            .and_then(|r| self.xml(&r.destino).ok())
            .map(|n| tema::Tema::leer(&n))
            .unwrap_or_default()
    }
}

/// Segundos que hay que sumar a la hora universal para tener la local.
#[cfg(unix)]
pub fn desfase_local(s: i64) -> i64 {
    // SAFETY: `tm` es una estructura simple que `localtime_r` rellena.
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&s, &mut t).is_null() { 0 } else { t.tm_gmtoff as i64 }
    }
}
/// Windows no da el desfase: se calcula con la hora local de ese instante.
#[cfg(windows)]
pub fn desfase_local(s: i64) -> i64 {
    // SAFETY: `tm` es una estructura simple que `localtime_s` rellena.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        if libc::localtime_s(&mut t, &s) != 0 {
            return 0;
        }
        t
    };
    let dias = dias_desde_1970(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64);
    dias * 86400 + t.tm_hour as i64 * 3600 + t.tm_min as i64 * 60 + t.tm_sec as i64 - s
}
/// Días desde el 1-1-1970 de una fecha (mes de 1 a 12). Algoritmo de Howard Hinnant.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn dias_desde_1970(a: i64, m: i64, d: i64) -> i64 {
    let a = a - i64::from(m <= 2);
    let era = a.div_euclid(400);
    let ya = a - era * 400;
    let dia = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + ya * 365 + ya / 4 - ya / 100 + dia - 719468
}

/// Cambia el archivo de una vez: o queda entero el nuevo, o sigue el que había.
pub fn guardar_atomico(destino: &Path, b: &[u8]) -> Result<(), Error> {
    let io = |e: std::io::Error| {
        Error::Io(match e.kind() {
            std::io::ErrorKind::PermissionDenied => "no tienes permiso para escribir en esa carpeta".into(),
            std::io::ErrorKind::StorageFull => "no queda espacio en el disco".into(),
            _ => e.to_string(),
        })
    };
    // Un enlace simbólico se sigue, no se sustituye.
    let destino: PathBuf = destino.canonicalize().unwrap_or_else(|_| destino.to_path_buf());
    let previo = std::fs::metadata(&destino).ok();
    if previo.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(Error::Io("el archivo es de solo lectura".into()));
    }
    let nombre = destino.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Process and call number: two threads saving the same file must not share the temporary one.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = destino.with_file_name(format!(".{}.oficina-{}-{n}", nombre.chars().take(60).collect::<String>(), std::process::id()));
    let r = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(b)?;
        if let Some(m) = &previo {
            // En discos de red puede no estar permitido.
            let _ = f.set_permissions(m.permissions());
        }
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, &destino)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(io)
}

fn normal(n: &str) -> String {
    n.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}

pub fn resolver(dir: &str, destino: &str) -> String {
    let d = destino.split('#').next().unwrap_or("").replace('\\', "/");
    let mut v: Vec<&str> = if d.starts_with('/') { vec![] } else { dir.split('/').collect() };
    for t in d.split('/') {
        match t {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            t => v.push(t),
        }
    }
    v.retain(|t| !t.is_empty());
    v.join("/")
}

/// Solo se abren direcciones web y de correo, y siempre a petición del usuario.
pub fn enlace_seguro(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|p| l.starts_with(p))
        && !u.chars().any(|c| c.is_control())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Write;
    #[test]
    fn dias_de_una_fecha() {
        assert_eq!(dias_desde_1970(1970, 1, 1), 0);
        assert_eq!(dias_desde_1970(2000, 3, 1), 11017);
        assert_eq!(dias_desde_1970(2026, 12, 18), 20805);
        assert_eq!(dias_desde_1970(1969, 12, 31), -1);
        // El desfase de la hora local nunca pasa de un día.
        assert!(desfase_local(1_766_000_000).abs() <= 14 * 3600);
    }

    fn tmp(n: &str, b: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("oficina-ooxml-{}-{n}", std::process::id()));
        std::fs::write(&p, b).unwrap();
        p
    }
    fn zip1() -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file("xl/A.xml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&vec![b' '; 100_000]).unwrap();
        z.finish().unwrap().into_inner()
    }
    #[test]
    fn cambia_y_guarda() {
        let mut q = Paquete::de_bytes(zip1()).unwrap();
        let antes: Vec<String> = { let mut v: Vec<_> = q.nombres().map(String::from).collect(); v.sort(); v };
        q.poner("nueva/Parte.xml", b"<a/>".to_vec());
        let b = q.escribir().unwrap();
        let p = tmp("guardado", b"viejo");
        guardar_atomico(&p, &b).unwrap();
        let mut r = Paquete::abrir(&p).unwrap();
        assert_eq!(r.parte("nueva/parte.xml").unwrap(), b"<a/>");
        for n in &antes {
            assert_eq!(r.parte(n).unwrap(), q.parte(n).unwrap());
        }
        q.borrar(&antes[0]);
        assert!(!q.existe(&antes[0]) && q.parte(&antes[0]).is_err());
        let r = Paquete::de_bytes(q.escribir().unwrap()).unwrap();
        assert!(!r.existe(&antes[0]) && r.existe("nueva/parte.xml"));
        std::fs::remove_file(p).unwrap();
        let mut n = Paquete::nuevo(&[("[Content_Types].xml", "<T/>"), ("a.xml", "<a/>")]);
        assert_eq!(Paquete::de_bytes(n.escribir().unwrap()).unwrap().parte("a.xml").unwrap(), b"<a/>");
        assert!(guardar_atomico(Path::new("/no/existe/x"), b"").is_err());
    }
    #[test]
    fn resuelve_rutas_relativas_y_absolutas() {
        assert_eq!(resolver("xl/worksheets", "../media/a.png"), "xl/media/a.png");
        assert_eq!(resolver("xl", "/xl/worksheets/h.xml"), "xl/worksheets/h.xml");
        assert_eq!(resolver("", "word/document.xml"), "word/document.xml");
        assert_eq!(resolver("a", "../../../b"), "b");
    }
    #[test]
    fn archivo_truncado_da_danado() {
        let z = zip1();
        let p = tmp("t", &z[..z.len() / 2]);
        assert!(matches!(Paquete::abrir(&p), Err(Error::Danado(_))));
    }
    #[test]
    fn ole_da_protegido() {
        let p = tmp("o", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]);
        assert!(matches!(Paquete::abrir(&p), Err(Error::Protegido)));
    }
    #[test]
    fn parte_enorme_da_grande() {
        let p = tmp("g", &zip1());
        let mut q = Paquete::abrir(&p).unwrap();
        assert_eq!(q.parte("/XL/a.xml").unwrap().len(), 100_000);
        q.max_parte = 1000;
        assert!(matches!(q.parte("xl/a.xml"), Err(Error::Grande)));
    }
    #[test]
    fn enlaces() {
        assert!(enlace_seguro("https://a.es") && enlace_seguro("mailto:a@b.es"));
        assert!(!enlace_seguro("file:///etc/passwd") && !enlace_seguro("javascript:x") && !enlace_seguro("-x"));
    }
}

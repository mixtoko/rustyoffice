//! Base común: paquete ZIP de OOXML, relaciones, XML, tema, formatos de número y gráficos.
pub mod formato;
pub mod grafico;
pub mod tema;
pub mod xml;

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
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

pub struct Paquete {
    zip: zip::ZipArchive<BufReader<File>>,
    indice: HashMap<String, usize>,
    max_parte: u64,
    queda: u64,
}

impl Paquete {
    pub fn abrir(p: &Path) -> Result<Paquete, Error> {
        let mut f = File::open(p).map_err(|e| {
            Error::Io(match e.kind() {
                std::io::ErrorKind::NotFound => "no existe".into(),
                std::io::ErrorKind::PermissionDenied => "no tienes permiso".into(),
                _ => e.to_string(),
            })
        })?;
        let mut m = [0u8; 8];
        let n = f.read(&mut m).map_err(|e| Error::Io(e.to_string()))?;
        if n == 8 && m == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
            return Err(Error::Protegido);
        }
        f.seek(SeekFrom::Start(0)).map_err(|e| Error::Io(e.to_string()))?;
        let mut zip = zip::ZipArchive::new(BufReader::new(f))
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
        Ok(Paquete { zip, indice, max_parte: MAX_PARTE, queda: total * 2 + (16 << 20) })
    }

    pub fn existe(&self, n: &str) -> bool {
        self.indice.contains_key(&normal(n))
    }

    pub fn nombres(&self) -> impl Iterator<Item = &str> {
        self.indice.keys().map(|s| s.as_str())
    }

    pub fn con_parte<T>(
        &mut self,
        n: &str,
        f: impl FnOnce(&mut dyn Read) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let i = *self
            .indice
            .get(&normal(n))
            .ok_or_else(|| Error::Danado(format!("falta {n}")))?;
        let e = self.zip.by_index(i).map_err(|e| Error::Danado(e.to_string()))?;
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

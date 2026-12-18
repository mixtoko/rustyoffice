//! Combinar correspondencia: campos `MERGEFIELD`, la tabla de datos y una copia del documento por registro.
//!
//! La generación trabaja sobre el XML: la plantilla se escribe una vez con marcas en el sitio de
//! cada campo y luego cada registro solo pega trozos de texto. Así 500 cartas tardan lo que tarda
//! escribirlas, sin volver a analizar nada.
use crate::*;
use ooxml::arbol::{escapar, insertar, Arbol, Elem, Hijo};
use ooxml::Paquete;
use std::path::{Path, PathBuf};

pub const MAX_REGISTROS: usize = 100_000;
pub const MAX_CAMPOS: usize = 256;
/// Tamaño máximo de los textos de una tabla de datos.
const MAX_TEXTO: usize = 256 << 20;
/// Tamaño máximo del documento generado.
const MAX_SALIDA: usize = 1 << 30;
/// Marcas en el XML de la plantilla: caracteres de uso privado que no salen en un documento normal.
const CAMPO: char = '\u{E000}';
const FIN_CAMPO: char = '\u{E001}';
const ID: char = '\u{E002}';
const CUERPO: char = '\u{E003}';
const RESERVADOS: [char; 4] = [CAMPO, FIN_CAMPO, ID, CUERPO];
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

// ---------- Datos ----------

/// Tabla de datos: nombres de los campos y un texto por celda.
#[derive(Clone, Debug, Default)]
pub struct Datos {
    pub campos: Vec<String>,
    /// Todas las celdas seguidas, fila a fila: una sola reserva aunque haya miles.
    texto: String,
    fin: Vec<u32>,
    /// No cabía todo y se ha cortado.
    pub cortado: bool,
}
/// Nombre para comparar: Word cambia los espacios de las cabeceras por rayas bajas.
pub fn clave(s: &str) -> String {
    s.trim().chars().map(|c| if c.is_whitespace() { '_' } else { c }).flat_map(char::to_lowercase).collect()
}
impl Datos {
    /// La primera fila con algo da los nombres; las filas vacías no cuentan.
    pub fn nuevos(filas: impl IntoIterator<Item = Vec<String>>) -> Datos {
        let mut d = Datos::default();
        let mut filas = filas.into_iter().filter(|f| f.iter().any(|c| !c.trim().is_empty()));
        let Some(cab) = filas.next() else { return d };
        let n = cab.iter().rposition(|c| !c.trim().is_empty()).map_or(0, |i| i + 1).min(MAX_CAMPOS);
        d.cortado = cab.len() > MAX_CAMPOS && cab[MAX_CAMPOS..].iter().any(|c| !c.trim().is_empty());
        for (i, c) in cab.into_iter().take(n).enumerate() {
            let c: String = c.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(100).collect();
            let mut nombre = if c.is_empty() { format!("Campo{}", i + 1) } else { c };
            let base = nombre.clone();
            let mut k = 2;
            while d.campos.iter().any(|x| clave(x) == clave(&nombre)) {
                nombre = format!("{base} {k}");
                k += 1;
            }
            d.campos.push(nombre);
        }
        for f in filas {
            if d.filas() >= MAX_REGISTROS || d.texto.len() > MAX_TEXTO {
                d.cortado = true;
                break;
            }
            let mut f = f.into_iter();
            for _ in 0..n {
                let c = f.next().unwrap_or_default();
                d.texto.push_str(&c);
                d.fin.push(d.texto.len() as u32);
            }
        }
        d
    }
    pub fn filas(&self) -> usize {
        if self.campos.is_empty() { 0 } else { self.fin.len() / self.campos.len() }
    }
    pub fn celda(&self, f: usize, c: usize) -> &str {
        let i = f * self.campos.len() + c;
        if c >= self.campos.len() {
            return "";
        }
        let a = if i == 0 { 0 } else { self.fin.get(i - 1).copied().unwrap_or(0) as usize };
        self.fin.get(i).and_then(|b| self.texto.get(a..*b as usize)).unwrap_or("")
    }
    /// Columna de un campo por su nombre, sin distinguir mayúsculas ni espacios de rayas bajas.
    pub fn columna(&self, nombre: &str) -> Option<usize> {
        let k = clave(nombre);
        self.campos.iter().position(|c| clave(c) == k)
    }
}

// ---------- Campos ----------

/// Campo de combinación, leído de sus instrucciones.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Campo {
    pub nombre: String,
    /// Texto antes y después del valor si no está vacío (`\b` y `\f`).
    pub antes: String,
    pub despues: String,
    /// `\* Upper`, `Lower`, `FirstCap` o `Caps`.
    pub mayus: Mayus,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Mayus {
    #[default]
    Igual,
    Mayusculas,
    Minusculas,
    Primera,
    Palabras,
}
/// Palabras de unas instrucciones de campo: las comillas agrupan y `\"` es una comilla.
fn palabras(s: &str) -> Vec<String> {
    let mut v = vec![];
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        if x.is_whitespace() {
            continue;
        }
        let mut p = String::new();
        if x == '"' {
            while let Some(y) = c.next() {
                match y {
                    '\\' if matches!(c.peek(), Some('"' | '\\')) => p.extend(c.next()),
                    '"' => break,
                    y => p.push(y),
                }
            }
        } else {
            p.push(x);
            while let Some(y) = c.peek().copied().filter(|y| !y.is_whitespace() && *y != '"') {
                p.push(y);
                c.next();
            }
        }
        v.push(p);
        if v.len() > 40 {
            break;
        }
    }
    v
}
/// Lee `MERGEFIELD Nombre \b "Sr. " \* Upper`. `None` si es otro campo.
pub fn leer_campo(instr: &str) -> Option<Campo> {
    let v = palabras(instr);
    if !v.first()?.eq_ignore_ascii_case("MERGEFIELD") {
        return None;
    }
    let nombre = v.get(1).filter(|n| !n.starts_with('\\'))?.trim().to_string();
    if nombre.is_empty() {
        return None;
    }
    let mut c = Campo { nombre, ..Default::default() };
    let mut i = 2;
    while i < v.len() {
        let sig = v.get(i + 1).cloned().unwrap_or_default();
        match v[i].to_ascii_lowercase().as_str() {
            "\\b" => c.antes = sig,
            "\\f" => c.despues = sig,
            "\\*" => {
                c.mayus = match sig.to_ascii_lowercase().as_str() {
                    "upper" => Mayus::Mayusculas,
                    "lower" => Mayus::Minusculas,
                    "firstcap" => Mayus::Primera,
                    "caps" => Mayus::Palabras,
                    _ => c.mayus,
                }
            }
            "\\@" | "\\#" => {}
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    Some(c)
}
/// Instrucciones para un campo nuevo, como las escribe Word.
pub fn instruccion(nombre: &str) -> String {
    if nombre.chars().any(|c| c.is_whitespace() || c == '"' || c == '\\') {
        format!(" MERGEFIELD \"{}\" ", nombre.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!(" MERGEFIELD {nombre} ")
    }
}
/// Lo que enseña un campo sin datos.
pub fn rotulo(nombre: &str) -> String {
    format!("«{nombre}»")
}
impl Campo {
    /// Texto que sale con el valor de la celda.
    pub fn valor(&self, v: &str) -> String {
        if v.is_empty() {
            return String::new();
        }
        let v = match self.mayus {
            Mayus::Igual => v.to_string(),
            Mayus::Mayusculas => v.to_uppercase(),
            Mayus::Minusculas => v.to_lowercase(),
            Mayus::Primera => {
                let mut c = v.chars();
                c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
            }
            Mayus::Palabras => {
                let mut o = String::with_capacity(v.len());
                let mut nueva = true;
                for c in v.chars() {
                    if nueva && c.is_alphabetic() {
                        o.extend(c.to_uppercase());
                    } else {
                        o.push(c);
                    }
                    nueva = c.is_whitespace() || c == '-';
                }
                o
            }
        };
        format!("{}{v}{}", self.antes, self.despues)
    }
    /// Valor del registro `fila`; vacío si los datos no tienen ese campo.
    pub fn de(&self, d: &Datos, fila: usize) -> String {
        d.columna(&self.nombre).map(|c| self.valor(d.celda(fila, c))).unwrap_or_default()
    }
}

/// Campo de combinación tal como se ve: párrafo y trozo de su texto (`Parrafo::logico`) que ocupa.
#[derive(Clone, Debug, PartialEq)]
pub struct CampoVisto {
    pub p: u32,
    pub a: u32,
    pub b: u32,
    pub campo: Campo,
}

/// Un campo en el XML de un párrafo.
pub(crate) struct CampoXml {
    pub campo: Campo,
    /// Elemento que lo empieza: el `fldSimple` o la tirada con la marca de principio.
    pub primero: u32,
    /// Lo que hay que quitar para cambiarlo por su valor, además del primero.
    pub resto: Vec<u32>,
    /// Textos de su resultado, lo que se ve.
    pub textos: Vec<u32>,
    /// Formato del resultado.
    pub rpr: Option<Elem>,
}
/// Campos de combinación de un párrafo, en orden. Los que van dentro de otros campos no cuentan.
pub(crate) fn campos_xml(p: &Elem) -> Vec<CampoXml> {
    struct Abierto {
        instr: String,
        resultado: bool,
        /// Solo el de fuera, si es de combinación.
        xml: Option<CampoXml>,
    }
    struct Est {
        v: Vec<CampoXml>,
        pila: Vec<Abierto>,
    }
    fn tirada(r: &Elem, z: &mut Est) {
        let rpr = r.hijo("rPr");
        if let Some(c) = z.pila.first_mut().and_then(|a| a.xml.as_mut()) {
            if c.primero != r.id && !c.resto.contains(&r.id) {
                c.resto.push(r.id);
            }
        }
        for y in r.elems() {
            match y.local() {
                "fldChar" => match y.atr("fldCharType").as_deref() {
                    Some("begin") if z.pila.len() < 20 => {
                        let xml = z.pila.is_empty().then(|| CampoXml { campo: Campo::default(), primero: r.id, resto: vec![], textos: vec![], rpr: rpr.cloned() });
                        z.pila.push(Abierto { instr: String::new(), resultado: false, xml });
                    }
                    Some("separate") => {
                        if let Some(a) = z.pila.last_mut() {
                            a.resultado = true;
                        }
                    }
                    Some("end") => {
                        if let Some(a) = z.pila.pop() {
                            if let (Some(mut x), Some(c)) = (a.xml, leer_campo(&a.instr)) {
                                x.campo = c;
                                z.v.push(x);
                            }
                        }
                    }
                    _ => {}
                },
                "instrText" => {
                    if let Some(a) = z.pila.last_mut().filter(|a| !a.resultado && a.instr.len() < 10_000) {
                        a.instr.push_str(&y.texto());
                    }
                }
                "t" if z.pila.len() == 1 && z.pila[0].resultado => {
                    if let Some(c) = z.pila[0].xml.as_mut() {
                        if c.textos.is_empty() {
                            c.rpr = rpr.cloned();
                        }
                        c.textos.push(y.id);
                    }
                }
                _ => {}
            }
        }
    }
    fn mirar(e: &Elem, z: &mut Est) {
        for x in e.elems() {
            match x.local() {
                "pPr" | "rPr" | "txbxContent" | "drawing" | "pict" | "object" | "del" | "moveFrom" => {}
                "fldSimple" if z.pila.is_empty() => {
                    let Some(c) = x.atr("instr").and_then(|i| leer_campo(&i)) else {
                        mirar(x, z);
                        continue;
                    };
                    let mut k = CampoXml { campo: c, primero: x.id, resto: vec![], textos: vec![], rpr: None };
                    x.recorrer(&mut |y| {
                        if y.es("t") {
                            k.textos.push(y.id)
                        }
                        if y.es("rPr") && k.rpr.is_none() {
                            k.rpr = Some(y.clone())
                        }
                    });
                    z.v.push(k);
                }
                "r" => tirada(x, z),
                _ => mirar(x, z),
            }
        }
    }
    let mut z = Est { v: vec![], pila: vec![] };
    mirar(p, &mut z);
    z.v
}

/// Cambia trozos del texto de un párrafo, en bytes de `logico`, por otros. Ordenados y sin solaparse.
/// Sirve para la vista previa: el párrafo que sale no se edita.
pub fn sustituir(p: &Parrafo, cambios: &[(u32, u32, String)]) -> Parrafo {
    let mut v: Vec<Trozo> = Vec::with_capacity(p.trozos.len() + cambios.len());
    let (mut pos, mut k) = (0u32, 0usize);
    for t in &p.trozos {
        let (a, b) = (pos, pos + t.cont.largo() as u32);
        pos = b;
        let mut i = a;
        while i < b {
            while k < cambios.len() && cambios[k].1 <= i {
                k += 1;
            }
            let hasta = match cambios.get(k) {
                Some(c) if c.0 <= i => {
                    // Dentro de un campo: su valor va una vez, con el formato de su principio.
                    if c.0 == i {
                        valor(&mut v, &t.prop, &c.2);
                    }
                    i = c.1.min(b);
                    continue;
                }
                Some(c) => c.0.min(b),
                None => b,
            };
            match &t.cont {
                Cont::Texto(s) => {
                    if let Some(x) = s.get((i - a) as usize..(hasta - a) as usize).filter(|x| !x.is_empty()) {
                        v.push(Trozo { prop: t.prop.clone(), cont: Cont::Texto(x.to_string()) });
                    }
                }
                _ => v.push(t.clone()),
            }
            i = hasta;
        }
    }
    Parrafo { trozos: v, fuentes: vec![], ..p.clone() }
}

/// A value as runs: line breaks and tabs inside a cell show too.
fn valor(v: &mut Vec<Trozo>, prop: &Arc<PropC>, s: &str) {
    for (i, l) in s.split('\n').enumerate() {
        if i > 0 {
            v.push(Trozo { prop: prop.clone(), cont: Cont::SaltoLinea });
        }
        for (j, x) in l.split('\t').enumerate() {
            if j > 0 {
                v.push(Trozo { prop: prop.clone(), cont: Cont::Tab });
            }
            if !x.is_empty() {
                v.push(Trozo { prop: prop.clone(), cont: Cont::Texto(x.replace('\r', "")) });
            }
        }
    }
}
/// Replaces the fields in the paragraphs of some blocks, tables and text boxes included.
/// `cambios` is keyed by paragraph id, as in `sustituir`.
pub fn sustituir_bloques(b: &mut [Bloque], cambios: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>) {
    fn dibujo(d: &mut Dibujo, c: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>) {
        match d {
            Dibujo::Caja { bloques, .. } => sustituir_bloques(bloques, c),
            Dibujo::Grupo(v) => v.iter_mut().for_each(|x| dibujo(&mut x.1, c)),
            _ => {}
        }
    }
    for x in b {
        match x {
            Bloque::Parrafo(p) => {
                if let Some(v) = c_de(cambios, p.id) {
                    *p = sustituir(p, v);
                }
                for t in &mut p.trozos {
                    if let Cont::Objeto(o) = &mut t.cont {
                        if matches!(o.dibujo, Dibujo::Caja { .. } | Dibujo::Grupo(_)) {
                            dibujo(&mut Arc::make_mut(o).dibujo, cambios);
                        }
                    }
                }
            }
            Bloque::Tabla(t) => t.filas.iter_mut().flat_map(|f| &mut f.celdas).for_each(|c| sustituir_bloques(&mut c.bloques, cambios)),
        }
    }
}
fn c_de(c: &std::collections::HashMap<u32, Vec<(u32, u32, String)>>, id: u32) -> Option<&[(u32, u32, String)]> {
    c.get(&id).map(|v| v.as_slice()).filter(|_| id != 0)
}

// ---------- Origen de datos en los ajustes ----------

/// Archivo de datos enlazado al documento, guardado como lo guarda Word.
#[derive(Clone, Debug, PartialEq)]
pub struct Origen {
    pub ruta: PathBuf,
    /// Hoja, en un libro.
    pub hoja: Option<String>,
}
fn ajustes(q: &mut Paquete, parte: &str) -> Option<String> {
    q.relaciones(parte).into_values().find(|r| r.tipo == "settings" && !r.externa).map(|r| r.destino)
}
fn a_url(p: &Path) -> String {
    let mut o = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o += &format!("%{b:02X}");
        }
    }
    o
}
fn de_url(u: &str) -> Option<PathBuf> {
    let s = u.strip_prefix("file://").unwrap_or(u);
    let s = s.strip_prefix("localhost").unwrap_or(s);
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(x), Some(y)) => {
                o.push((x * 16 + y) as u8);
                i += 3;
            }
            (c, _, _) => {
                o.push(c);
                i += 1;
            }
        }
    }
    let s = String::from_utf8(o).ok()?;
    (!s.is_empty()).then(|| PathBuf::from(s))
}
/// El origen de datos que tiene guardado el documento, si es un documento principal de combinación.
pub fn leer_origen(q: &mut Paquete, parte: &str) -> Option<Origen> {
    let s = ajustes(q, parte)?;
    let n = q.xml(&s).ok()?;
    let m = n.hijo("mailMerge")?;
    let val = |k: &str| m.hijo(k).and_then(|x| x.atr("val")).map(str::to_string);
    let rel = m.hijo("dataSource").and_then(|d| d.rel("id")).and_then(|i| q.relaciones(&s).remove(i)).map(|r| r.destino);
    let consulta = val("query").unwrap_or_default();
    let conexion = val("connectString").unwrap_or_default();
    let ruta = rel
        .and_then(|r| de_url(&r))
        .or_else(|| conexion.split(';').find_map(|x| x.trim().strip_prefix("Data Source=")).and_then(de_url))
        .or_else(|| consulta.split_once(" FROM ").map(|x| x.1.trim().trim_matches('`')).filter(|x| !x.ends_with('$')).and_then(de_url))?;
    // SELECT * FROM `Hoja1$`
    let hoja = consulta.split_once('`').and_then(|x| x.1.split_once('`')).map(|x| x.0.trim_end_matches('$').to_string()).filter(|h| !h.is_empty());
    Some(Origen { ruta, hoja })
}
/// Orden de los ajustes que pueden ir antes de `mailMerge`.
const ANTES_MAILMERGE: &[&str] = &[
    "writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText",
    "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges",
    "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge",
];
/// Guarda o quita el origen de datos en los ajustes del documento.
pub fn poner_origen(q: &mut Paquete, parte: &str, o: Option<&Origen>) -> Result<(), Error> {
    let s = match ajustes(q, parte) {
        Some(s) => s,
        None if o.is_none() => return Ok(()),
        None => {
            let dir = parte.rsplit_once('/').map_or("word", |d| d.0);
            let s = format!("{dir}/settings.xml");
            let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\" xmlns:r=\"{R}\"/>");
            ooxml::partes::anadir_parte(q, parte, &s, x.into_bytes(), "settings", "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml")?;
            s
        }
    };
    let rels = ooxml::partes::rels_de(&s);
    let mut id = None;
    if q.existe(&rels) || o.is_some() {
        if !q.existe(&rels) {
            q.poner(&rels, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        id = ooxml::partes::editar(q, &rels, |a| {
            a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("Type").is_some_and(|t| t.ends_with("/mailMergeSource"))));
            let Some(o) = o else { return Ok(None) };
            let usados: Vec<String> = a.raiz.elems().filter_map(|e| e.atr("Id")).collect();
            let id = (1..).map(|i| format!("rId{i}")).find(|i| !usados.contains(i)).unwrap_or_default();
            let pre = a.raiz.prefijo().to_string();
            let mut e = a.nuevo(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
            e.poner_atr("Id", &id);
            e.poner_atr("Type", &format!("{R}/mailMergeSource"));
            e.poner_atr("Target", &a_url(&o.ruta));
            e.poner_atr("TargetMode", "External");
            a.raiz.hijos.push(Hijo::E(e));
            Ok(Some(id))
        })?;
    }
    ooxml::partes::editar(q, &s, |a| {
        a.raiz.quitar("mailMerge");
        let (Some(o), Some(id)) = (o, &id) else { return Ok(()) };
        let csv = o.ruta.extension().is_some_and(|e| matches!(e.to_ascii_lowercase().to_str(), Some("csv" | "tsv" | "txt")));
        let ruta = o.ruta.to_string_lossy();
        let consulta = match (&o.hoja, csv) {
            (Some(h), false) => format!("SELECT * FROM `{h}$`"),
            _ => format!("SELECT * FROM {ruta}"),
        };
        let conexion = if csv { String::new() } else { format!("<w:connectString w:val=\"{}\"/>", escapar(&format!("Provider=Microsoft.ACE.OLEDB.12.0;User ID=Admin;Data Source={ruta};Mode=Read;Extended Properties=\"HDR=YES;IMEX=1;\";"))) };
        let x = format!(
            "<w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/><w:linkToQuery/><w:dataType w:val=\"{}\"/>{conexion}<w:query w:val=\"{}\"/><w:dataSource xmlns:r=\"{R}\" r:id=\"{id}\"/></w:mailMerge>",
            if csv { "textFile" } else { "native" },
            escapar(&consulta)
        );
        let pre = a.raiz.prefijo().to_string();
        let x = if pre == "w" || pre.is_empty() { x } else { x.replace("<w:", &format!("<{pre}:")).replace(" w:", &format!(" {pre}:")) };
        let e = a.de_texto(&x);
        insertar(&mut a.raiz, e, ANTES_MAILMERGE);
        Ok(())
    })
}

// ---------- Generar ----------

#[derive(Clone, Debug)]
enum Pieza {
    Xml(String),
    Campo(usize),
    /// Identificador único de un dibujo.
    Id,
}
/// Párrafo que solo tiene campos: si todos salen vacíos, se quita (como hace Word con las direcciones).
#[derive(Clone, Debug)]
struct Bloque2 {
    piezas: Vec<Pieza>,
    opcional: Option<Vec<usize>>,
}
/// Documento principal preparado para generar copias.
#[derive(Clone, Debug)]
pub struct Plantilla {
    paquete: Arc<Vec<u8>>,
    parte: String,
    pre: String,
    /// Campos que salen en el cuerpo, en el orden de las marcas.
    pub campos: Vec<Campo>,
    antes: String,
    cuerpo: Vec<Bloque2>,
    /// El último párrafo tal cual, y con el salto de sección que separa una copia de la siguiente.
    fin: Vec<Bloque2>,
    fin_salto: Vec<Bloque2>,
    despues: String,
}
/// Quita lo que no puede repetirse en cada copia y pone marcas en los identificadores de dibujos.
fn limpiar(e: &mut Elem) {
    e.hijos.retain(|h| {
        !matches!(h, Hijo::E(x) if matches!(x.local(), "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "permStart" | "permEnd")
            || x.es("r") && x.hijo("commentReference").is_some())
    });
    e.quitar_atr("paraId");
    e.quitar_atr("textId");
    if e.es("docPr") {
        e.poner_atr("id", &ID.to_string());
    }
    e.elems_mut().for_each(limpiar);
}
/// Cambia el elemento `id` por `nuevo`, o lo quita.
fn cambiar(e: &mut Elem, id: u32, nuevo: &mut Option<Elem>) -> bool {
    for i in 0..e.hijos.len() {
        let Hijo::E(x) = &mut e.hijos[i] else { continue };
        if x.id == id {
            match nuevo.take() {
                Some(n) => e.hijos[i] = Hijo::E(n),
                None => {
                    e.hijos.remove(i);
                }
            }
            return true;
        }
        if cambiar(x, id, nuevo) {
            return true;
        }
    }
    false
}
/// Pone una marca en el sitio de cada campo de combinación de los párrafos de `e`.
fn marcar(e: &mut Elem, pre: &str, campos: &mut Vec<Campo>) {
    if e.es("p") {
        for c in campos_xml(e) {
            let rpr = c.rpr.as_ref().map(|r| {
                let mut s = String::new();
                r.escribir(&mut s);
                s
            });
            let x = format!("<{pre}:r>{}<{pre}:t xml:space=\"preserve\">{CAMPO}{}{FIN_CAMPO}</{pre}:t></{pre}:r>", rpr.unwrap_or_default(), campos.len());
            let Ok(a) = Arbol::leer(x.as_bytes()) else { continue };
            campos.push(c.campo);
            cambiar(e, c.primero, &mut Some(a.raiz));
            for r in c.resto {
                cambiar(e, r, &mut None);
            }
        }
    }
    e.elems_mut().for_each(|x| marcar(x, pre, campos));
}
/// Trozos de XML con sus marcas.
fn piezas(s: &str) -> Vec<Pieza> {
    let mut v = vec![];
    let mut r = s;
    while let Some(i) = r.find([CAMPO, ID]) {
        v.push(Pieza::Xml(r[..i].to_string()));
        if r[i..].starts_with(ID) {
            v.push(Pieza::Id);
            r = &r[i + ID.len_utf8()..];
            continue;
        }
        let resto = &r[i + CAMPO.len_utf8()..];
        let f = resto.find(FIN_CAMPO).unwrap_or(resto.len());
        v.push(Pieza::Campo(resto[..f].parse().unwrap_or(usize::MAX)));
        r = resto.get(f + FIN_CAMPO.len_utf8()..).unwrap_or("");
    }
    v.push(Pieza::Xml(r.to_string()));
    v.retain(|p| !matches!(p, Pieza::Xml(s) if s.is_empty()));
    v
}
/// Párrafo con solo campos y espacios, y los campos que tiene.
fn solo_campos(p: &Elem) -> Option<Vec<usize>> {
    if !p.es("p") {
        return None;
    }
    let mut t = String::new();
    let mut otro = false;
    p.recorrer(&mut |x| match x.local() {
        "t" => t.push_str(&x.texto()),
        "drawing" | "pict" | "object" | "tab" | "br" | "sym" | "fldChar" | "fldSimple" => otro = true,
        _ => {}
    });
    let v: Vec<usize> = piezas(&t).iter().filter_map(|x| if let Pieza::Campo(k) = x { Some(*k) } else { None }).collect();
    let resto: String = piezas(&t).iter().filter_map(|x| if let Pieza::Xml(s) = x { Some(s.as_str()) } else { None }).collect();
    (!otro && !v.is_empty() && resto.trim().is_empty()).then_some(v)
}
fn bloque(e: &Elem, opcional: bool) -> Bloque2 {
    let mut s = String::new();
    e.escribir(&mut s);
    Bloque2 { piezas: piezas(&s), opcional: if opcional { solo_campos(e) } else { None } }
}

impl Plantilla {
    /// Desde un documento entero.
    pub fn de_docx(b: Vec<u8>) -> Result<Plantilla, String> {
        let e = |e: Error| e.to_string();
        let mut q = Paquete::de_bytes(b.clone()).map_err(e)?;
        let parte = q.principal().map_err(e)?;
        let a = Arbol::leer(&q.parte(&parte).map_err(e)?).map_err(e)?;
        Self::nueva(b, &parte, &a)
    }
    /// `paquete` es el documento entero; `arbol`, su parte principal tal como está ahora.
    pub fn nueva(paquete: Vec<u8>, parte: &str, arbol: &Arbol) -> Result<Plantilla, String> {
        let mut a = arbol.clone();
        let pre = a.raiz.prefijo().to_string();
        if pre.is_empty() || !a.raiz.es("document") {
            return Err("este documento usa una variante de formato que aquí no se puede combinar".into());
        }
        let mut reservado = false;
        a.raiz.recorrer(&mut |x| {
            reservado |= x.hijos.iter().any(|h| matches!(h, Hijo::T(t) if t.contains(RESERVADOS)));
        });
        if reservado {
            return Err("el documento tiene caracteres de uso privado que no se pueden combinar".into());
        }
        let cuerpo = a.raiz.hijo_mut("body").ok_or("el documento no tiene cuerpo")?;
        limpiar(cuerpo);
        let mut campos = vec![];
        marcar(cuerpo, &pre, &mut campos);
        let mut v: Vec<Elem> = std::mem::take(&mut cuerpo.hijos).into_iter().filter_map(|h| if let Hijo::E(e) = h { Some(e) } else { None }).collect();
        let mut seccion = match v.last() {
            Some(e) if e.es("sectPr") => v.pop(),
            _ => None,
        }
        .unwrap_or_else(|| Arbol::leer(format!("<{pre}:sectPr/>").as_bytes()).map(|a| a.raiz).expect("XML propio"));
        // Cada copia empieza en página nueva aunque el documento diga otra cosa.
        let mut quitado = false;
        for e in v.iter_mut() {
            e.recorrer_mut(&mut |x| {
                if !quitado && x.es("sectPr") {
                    x.quitar("type");
                    quitado = true;
                }
            });
        }
        if !quitado {
            seccion.quitar("type");
        }
        let ultimo = match v.last() {
            Some(e) if e.es("p") && e.hijo("pPr").is_none_or(|p| p.hijo("sectPr").is_none()) => v.pop(),
            _ => None,
        };
        let cuerpo: Vec<Bloque2> = v.iter().map(|e| bloque(e, true)).collect();
        let (fin, fin_salto) = match ultimo {
            Some(p) => {
                let mut s = p.clone();
                let mut pp = match s.hijo("pPr") {
                    Some(x) => x.clone(),
                    None => Arbol::leer(format!("<{pre}:pPr/>").as_bytes()).map(|a| a.raiz).expect("XML propio"),
                };
                let k = pp.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("pPrChange"))).unwrap_or(pp.hijos.len());
                pp.hijos.insert(k, Hijo::E(seccion.clone()));
                s.quitar("pPr");
                s.hijos.insert(0, Hijo::E(pp));
                (vec![bloque(&p, true)], vec![bloque(&s, true)])
            }
            None => {
                let mut x = format!("<{pre}:p><{pre}:pPr>");
                seccion.escribir(&mut x);
                x += &format!("</{pre}:pPr></{pre}:p>");
                (vec![], vec![Bloque2 { piezas: vec![Pieza::Xml(x)], opcional: None }])
            }
        };
        let cuerpo_elem = a.raiz.hijo_mut("body").ok_or("el documento no tiene cuerpo")?;
        cuerpo_elem.hijos = vec![Hijo::T(CUERPO.to_string().into()), Hijo::E(seccion)];
        let todo = String::from_utf8(a.escribir()).map_err(|e| e.to_string())?;
        let (antes, despues) = todo.split_once(CUERPO).ok_or("el documento no tiene cuerpo")?;
        Ok(Plantilla { paquete: Arc::new(paquete), parte: parte.to_string(), pre, campos, antes: antes.into(), cuerpo, fin, fin_salto, despues: despues.into() })
    }
    /// Nombres de los campos que usa, sin repetir.
    pub fn nombres(&self) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for c in &self.campos {
            if !v.iter().any(|x| clave(x) == clave(&c.nombre)) {
                v.push(c.nombre.clone());
            }
        }
        v
    }
    fn valor_xml(&self, s: &str, o: &mut String) {
        let p = &self.pre;
        for (i, l) in s.split('\n').enumerate() {
            if i > 0 {
                *o += &format!("</{p}:t><{p}:br/><{p}:t xml:space=\"preserve\">");
            }
            for (j, x) in l.split('\t').enumerate() {
                if j > 0 {
                    *o += &format!("</{p}:t><{p}:tab/><{p}:t xml:space=\"preserve\">");
                }
                o.push_str(&escapar(&x.replace('\r', "")));
            }
        }
    }
    fn escribir(&self, v: &[Bloque2], valores: &[String], id: &mut u32, o: &mut String) {
        for b in v {
            if b.opcional.as_ref().is_some_and(|k| k.iter().all(|k| valores.get(*k).is_none_or(|s| s.is_empty()))) {
                continue;
            }
            for p in &b.piezas {
                match p {
                    Pieza::Xml(s) => o.push_str(s),
                    Pieza::Campo(k) => self.valor_xml(valores.get(*k).map_or("", String::as_str), o),
                    Pieza::Id => {
                        *o += &id.to_string();
                        *id += 1;
                    }
                }
            }
        }
    }
    /// XML del cuerpo de las copias de unos registros.
    fn documento(&self, d: &Datos, filas: &[usize], avance: &mut dyn FnMut(usize) -> bool) -> Result<String, String> {
        if filas.is_empty() {
            return Err("no hay registros elegidos".into());
        }
        let cols: Vec<Option<usize>> = self.campos.iter().map(|c| d.columna(&c.nombre)).collect();
        let mut o = String::with_capacity(self.antes.len() + self.despues.len() + 4096 * filas.len().min(10_000));
        o.push_str(&self.antes);
        let mut id = 100_000u32;
        for (i, f) in filas.iter().enumerate() {
            if !avance(i) {
                return Err("cancelado".into());
            }
            let valores: Vec<String> = self.campos.iter().zip(&cols).map(|(c, k)| k.map(|k| c.valor(d.celda(*f, k))).unwrap_or_default()).collect();
            self.escribir(&self.cuerpo, &valores, &mut id, &mut o);
            self.escribir(if i + 1 < filas.len() { &self.fin_salto } else { &self.fin }, &valores, &mut id, &mut o);
            if o.len() > MAX_SALIDA {
                return Err("el resultado sería demasiado grande: elige menos registros".into());
            }
        }
        o.push_str(&self.despues);
        Ok(o)
    }
    /// Un documento con una copia por registro, en el orden dado, separadas por saltos de página.
    /// `avance` recibe cuántos van y devuelve `false` para cancelar.
    pub fn generar(&self, d: &Datos, filas: &[usize], avance: &mut dyn FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
        let x = self.documento(d, filas, avance)?;
        let e = |e: Error| e.to_string();
        let mut q = Paquete::de_compartido(self.paquete.clone()).map_err(e)?;
        q.poner(&self.parte, x.into_bytes());
        // El resultado ya no es un documento principal de combinación.
        poner_origen(&mut q, &self.parte, None).map_err(e)?;
        let b = q.escribir().map_err(e)?;
        avance(filas.len());
        Ok(b)
    }
}

#[cfg(test)]
#[path = "combinar_pruebas.rs"]
mod pruebas;

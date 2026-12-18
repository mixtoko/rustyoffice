//! ODS to XLSX.
//!
//! `content.xml` is read as a stream and each sheet is written directly as `sheetData`; only the small
//! parts (styles, settings, validations, comments) are read as a tree.
use super::{celda, col_letras, color_hex, corto, dias, esc, escapado, formulas, numeros, push_num, puntos};
use crate::{Convertido, Resultado};
use ooxml::xml::{desescapar, local, Ev, Lector, Nodo};
use ooxml::Error;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::{Cursor, Read, Write};

mod cell_styles;

const MAX_COLS: u32 = 16_384;
const MAX_FILAS: u32 = 1_048_576;
/// Cells written in the whole workbook: a small file cannot ask for a billion.
const MAX_CELDAS: u64 = 40_000_000;
/// Empty formatted rows that are written one by one before we stop doing so.
const MAX_FILAS_FORMATO: u64 = 200_000;
const MAX_AVISOS: usize = 40;

/// FNV-1a: much faster than SipHash for short keys, and no risk here (it is only a cache).
#[derive(Default)]
struct Fnv(u64);
impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        let mut h = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for x in b {
            h = (h ^ *x as u64).wrapping_mul(0x100_0000_01b3);
        }
        self.0 = h;
    }
}
type Mapa<V> = HashMap<String, V, BuildHasherDefault<Fnv>>;

fn danado(s: &str) -> Error {
    Error::Danado(s.into())
}

pub fn convertir(b: &[u8]) -> Resultado {
    let mut x = Ods::default();
    if b.starts_with(b"PK") {
        let mut q = ooxml::Paquete::de_bytes(b.to_vec()).map_err(|e| e.to_string())?;
        if q.existe("settings.xml") && q.con_parte("settings.xml", |r| x.documento(r, Parte::Ajustes)).is_err() {
            x.aviso("No se pudieron leer los ajustes de la vista.");
        }
        if q.existe("styles.xml") && q.con_parte("styles.xml", |r| x.documento(r, Parte::Estilos)).is_err() {
            x.aviso("Los estilos estaban dañados: se usan los de por defecto.");
        }
        q.con_parte("content.xml", |r| x.documento(r, Parte::Contenido)).map_err(|e| e.to_string())?;
        x.leer_imagenes(&mut q);
    } else {
        let ini = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(0);
        if !b[ini..].starts_with(b"<") && !b.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return Err("No es una hoja de cálculo de OpenDocument.".into());
        }
        x.documento(b, Parte::Plano).map_err(|e| e.to_string())?;
    }
    if x.no_es_hoja {
        return Err("El archivo no es una hoja de cálculo.".into());
    }
    x.terminar()
}

#[derive(Clone, Copy, PartialEq)]
enum Parte {
    Ajustes,
    Estilos,
    Contenido,
    /// FODS: everything in one file.
    Plano,
}

#[derive(Default, Clone)]
struct Vista {
    fijas: (u32, u32),
    /// Split window in pixels: height of the top panes and width of the left ones.
    division: (u32, u32),
    origen: (u32, u32),
    cursor: (u32, u32),
    zoom: Option<u32>,
    cuadricula: Option<bool>,
}

#[derive(Default)]
struct Ods {
    /// Named styles (`office:styles`), by `family/name`.
    comunes: HashMap<String, Nodo>,
    /// Automatic styles of `content.xml`.
    auto: HashMap<String, Nodo>,
    /// Automatic styles of `styles.xml`: page layouts.
    auto_estilos: HashMap<String, Nodo>,
    maestras: HashMap<String, Nodo>,
    /// Data styles by name.
    datos: HashMap<String, Nodo>,
    defecto: Option<Nodo>,
    fuentes: HashMap<String, String>,
    vistas: HashMap<String, Vista>,
    activa: Option<String>,
    cuadricula: Option<bool>,
    nulo_1904: bool,
    validaciones: HashMap<String, Nodo>,
    bases: Vec<Nodo>,
    no_es_hoja: bool,
    /// `workbookProtection`, when the structure is protected.
    estructura: Option<String>,

    hojas: Vec<Hoja>,
    sst: Sst,
    x: EstilosX,
    xf_cache: Mapa<u32>,
    dxf_cache: HashMap<String, u32>,
    /// (name, local sheet, Excel formula)
    nombres: Vec<(String, Option<usize>, String)>,
    celdas: u64,
    filas_formato: u64,
    avisos: Vec<String>,
    /// Package images that must be copied: path in the ODS → name in the XLSX.
    medios: Vec<(String, String)>,
    imagenes_leidas: Vec<(String, Vec<u8>)>,
    tamano_defecto: f64,
    /// Common cell styles that become named styles.
    named: cell_styles::NamedStyles,
}

#[derive(Default)]
struct Sst {
    mapa: Mapa<u32>,
    xml: String,
    usos: u64,
}
impl Sst {
    fn indice(&mut self, clave: &str, xml: impl FnOnce(&mut String)) -> u32 {
        self.usos += 1;
        if let Some(i) = self.mapa.get(clave) {
            return *i;
        }
        let i = self.mapa.len() as u32;
        self.mapa.insert(clave.to_string(), i);
        xml(&mut self.xml);
        i
    }
}

/// Parts of `styles.xml`, without duplicates.
struct EstilosX {
    fuentes: Vec<String>,
    rellenos: Vec<String>,
    bordes: Vec<String>,
    formatos: Vec<(u32, String)>,
    xfs: Vec<String>,
    dxfs: Vec<String>,
    idx: HashMap<String, u32>,
}
impl Default for EstilosX {
    fn default() -> Self {
        EstilosX {
            fuentes: vec![],
            rellenos: vec!["<fill><patternFill patternType=\"none\"/></fill>".into(), "<fill><patternFill patternType=\"gray125\"/></fill>".into()],
            bordes: vec!["<border><left/><right/><top/><bottom/><diagonal/></border>".into()],
            formatos: vec![],
            xfs: vec![],
            dxfs: vec![],
            idx: HashMap::new(),
        }
    }
}
impl EstilosX {
    fn en(&mut self, tipo: u8, s: String) -> u32 {
        let k = format!("{}{s}", tipo as char);
        if let Some(i) = self.idx.get(&k) {
            return *i;
        }
        let v = match tipo {
            b'f' => &mut self.fuentes,
            b'r' => &mut self.rellenos,
            b'b' => &mut self.bordes,
            _ => &mut self.xfs,
        };
        // The default fills and borders are already there.
        if let Some(i) = v.iter().position(|x| *x == s) {
            self.idx.insert(k, i as u32);
            return i as u32;
        }
        v.push(s);
        let i = v.len() as u32 - 1;
        self.idx.insert(k, i);
        i
    }
    fn formato(&mut self, c: &str) -> u32 {
        if let Some(f) = self.formatos.iter().find(|f| f.1 == c) {
            return f.0;
        }
        let id = 164 + self.formatos.len() as u32;
        self.formatos.push((id, c.into()));
        id
    }
}

#[derive(Default)]
struct Col {
    ini: u32,
    fin: u32,
    ancho: Option<f64>,
    oculta: bool,
    xf: u32,
}

#[derive(Default)]
struct Hoja {
    nombre: String,
    oculta: bool,
    color: Option<String>,
    rtl: bool,
    maestra: Option<String>,
    zonas: Vec<String>,
    protegida: bool,
    /// XLSX attributes for the password hashes, and `loext:table-protection`.
    claves: String,
    permisos: Option<Nodo>,
    cols: Vec<Col>,
    datos: String,
    usada: Option<(u32, u32)>,
    combinadas: Vec<(u32, u32, u32, u32)>,
    enlaces: Vec<(u32, u32, String)>,
    /// (row, column, author, text, visible)
    comentarios: Vec<(u32, u32, String, String, bool)>,
    validaciones: Vec<(String, Vec<(u32, u32, u32, u32)>)>,
    condicional: Option<Nodo>,
    /// (anchor as DrawingML XML, image path in the XLSX, name)
    imagenes: Vec<(String, String)>,
    cabecera: (Option<(u32, u32)>, Option<(u32, u32)>),
    alto_defecto: Option<f64>,
    filtro: Option<(u32, u32, u32, u32, String)>,
    filtradas: bool,
    /// Vertical position (in points) of the start of each run of rows, to anchor images.
    alturas: Vec<(u32, f64)>,
    /// Rows and columns that start a page by hand (`fo:break-before="page"`).
    saltos: (Vec<u32>, Vec<u32>),
}

/// Attributes of a cell, with strings that are reused.
#[derive(Default)]
struct Atr {
    estilo: String,
    tipo: String,
    valor: String,
    fecha: String,
    hora: String,
    logico: String,
    cadena: Option<String>,
    formula: String,
    calc: String,
    validacion: String,
    rep: u32,
    cspan: u32,
    rspan: u32,
    mcols: u32,
    mfilas: u32,
}
impl Atr {
    fn leer<R: Read>(&mut self, l: &Lector<R>) {
        self.estilo.clear();
        self.tipo.clear();
        self.valor.clear();
        self.fecha.clear();
        self.hora.clear();
        self.logico.clear();
        self.cadena = None;
        self.formula.clear();
        self.calc.clear();
        self.validacion.clear();
        (self.rep, self.cspan, self.rspan, self.mcols, self.mfilas) = (1, 1, 1, 0, 0);
        let num = |v: &[u8]| std::str::from_utf8(v).ok().and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(1).max(1);
        for (k, v) in l.atributos() {
            match local(k) {
                b"style-name" => self.estilo.push_str(&desescapar(v)),
                b"value-type" if k.starts_with(b"office") => self.tipo.push_str(&desescapar(v)),
                b"value-type" => self.calc.push_str(&desescapar(v)),
                b"value" => self.valor.push_str(&desescapar(v)),
                b"date-value" => self.fecha.push_str(&desescapar(v)),
                b"time-value" => self.hora.push_str(&desescapar(v)),
                b"boolean-value" => self.logico.push_str(&desescapar(v)),
                b"string-value" => self.cadena = Some(desescapar(v).into_owned()),
                b"formula" => self.formula.push_str(&desescapar(v)),
                b"content-validation-name" => self.validacion.push_str(&desescapar(v)),
                b"number-columns-repeated" => self.rep = num(v),
                b"number-columns-spanned" => self.cspan = num(v),
                b"number-rows-spanned" => self.rspan = num(v),
                b"number-matrix-columns-spanned" => self.mcols = num(v),
                b"number-matrix-rows-spanned" => self.mfilas = num(v),
                _ => {}
            }
        }
    }
}

/// What is inside a cell.
#[derive(Default)]
struct Contenido {
    texto: String,
    parrafos: u32,
    /// (start, end, text style)
    tramos: Vec<(usize, usize, String)>,
    enlace: Option<String>,
    comentario: Option<Nodo>,
    marcos: Vec<Nodo>,
}
impl Contenido {
    fn limpiar(&mut self) {
        self.texto.clear();
        self.parrafos = 0;
        self.tramos.clear();
        self.enlace = None;
        self.comentario = None;
        self.marcos.clear();
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Tipo {
    #[default]
    Vacia,
    Num,
    Texto,
    Cadena,
    Logico,
    Error,
}

/// A cell ready to be written.
#[derive(Default)]
struct CeldaX {
    col: u32,
    s: u32,
    tipo: Tipo,
    v: String,
    f: String,
    matriz: Option<(u32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct FormatoFila {
    alto: Option<f64>,
    fijo: bool,
    oculta: bool,
    xf: Option<u32>,
}

/// State while a sheet is being read.
#[derive(Default)]
struct Lectura {
    fila: u32,
    celdas: Vec<CeldaX>,
    n: usize,
    /// Empty formatted cells waiting to know whether something comes after them.
    huecos: Vec<(u32, u32, u32)>,
    /// Empty formatted rows waiting.
    pendientes: Vec<(u32, u32, FormatoFila)>,
    /// Validation per cell already written: (name, row, c0, c1).
    val: Vec<(String, u32, u32, u32)>,
    y: f64,
    atr: Atr,
    cont: Contenido,
}

fn saltar<R: Read>(l: &mut Lector<R>) -> Result<(), Error> {
    let mut p = 1;
    while p > 0 {
        match l.sig()? {
            Ev::Abre => p += 1,
            Ev::Cierra => p -= 1,
            Ev::Fin => return Err(danado("XML incompleto")),
            Ev::Texto => {}
        }
    }
    Ok(())
}

/// Like `Lector::nodo`, but each piece of text is a child called `#`, so its order relative to
/// the elements is not lost (`Hola <text:s/>mundo`).
fn nodo_mixto<R: Read>(l: &mut Lector<R>) -> Result<Nodo, Error> {
    let mut cuenta = 0usize;
    nodo_mixto_dentro(l, &mut cuenta, 0)
}
/// Empty element with the attributes of the one open in the reader (`Nodo` does not allow setting them by hand).
fn nodo_vacio<R: Read>(l: &Lector<R>) -> Result<Nodo, Error> {
    let mut x = Vec::with_capacity(64);
    x.push(b'<');
    x.extend_from_slice(l.nombre());
    for (k, v) in l.atributos() {
        x.push(b' ');
        x.extend_from_slice(k);
        x.extend_from_slice(b"=\"");
        for &b in v {
            if b == b'"' {
                x.extend_from_slice(b"&quot;");
            } else {
                x.push(b);
            }
        }
        x.push(b'"');
    }
    x.extend_from_slice(b"/>");
    Nodo::leer(&x)
}
fn nodo_mixto_dentro<R: Read>(l: &mut Lector<R>, cuenta: &mut usize, prof: usize) -> Result<Nodo, Error> {
    let mut n = nodo_vacio(l)?;
    loop {
        match l.sig()? {
            Ev::Abre => {
                *cuenta += 1;
                if *cuenta > 200_000 || prof > 64 {
                    return Err(Error::Grande);
                }
                n.hijos.push(nodo_mixto_dentro(l, cuenta, prof + 1)?);
            }
            Ev::Texto => {
                let t = l.texto();
                n.texto.push_str(&t);
                let mut h = Nodo::default();
                h.nombre = "#".into();
                h.texto = t.into_owned();
                n.hijos.push(h);
            }
            Ev::Cierra => return Ok(n),
            Ev::Fin => return Err(danado("XML incompleto")),
        }
    }
}

/// Text of a paragraph from a tree (`text:p`), with spaces, tabs and line breaks.
fn texto_nodo(n: &Nodo, o: &mut String) {
    let mixto = n.hijos.iter().any(|h| h.es("#"));
    for h in &n.hijos {
        match &*h.nombre {
            "#" => o.push_str(&h.texto),
            "s" => o.extend(std::iter::repeat_n(' ', h.num::<usize>("c").unwrap_or(1).min(1000))),
            "tab" => o.push('\t'),
            "line-break" => o.push('\n'),
            "annotation" | "note" => {}
            _ => texto_nodo(h, o),
        }
    }
    // Normal tree: the node's own text goes together, without the exact order relative to the children.
    if !mixto && (n.hijos.is_empty() || !n.texto.trim().is_empty() && !matches!(&*n.nombre, "s" | "tab")) {
        o.push_str(&n.texto);
    }
}
fn parrafos(n: &Nodo) -> String {
    let mut o = String::new();
    for (i, p) in n.hijos.iter().filter(|h| h.es("p") || h.es("h")).enumerate() {
        if i > 0 {
            o.push('\n');
        }
        texto_nodo(p, &mut o);
    }
    o
}

/// Excel error code for the text of a LibreOffice error in several languages.
fn codigo_error(t: &str) -> Option<&'static str> {
    let t: String = t.trim().chars().filter(|c| !matches!(c, '¡' | '¿')).collect::<String>().to_uppercase();
    Some(match t.as_str() {
        "#NULL!" | "#NULO!" | "#NUL!" => "#NULL!",
        "#DIV/0!" => "#DIV/0!",
        "#VALUE!" | "#VALOR!" | "#VALEUR!" | "#WERT!" | "#VALORE!" => "#VALUE!",
        "#REF!" | "#BEZUG!" | "#RIF!" => "#REF!",
        "#NAME?" | "#NOMBRE?" | "#NOM?" | "#NOME?" => "#NAME?",
        "#NUM!" | "#NOMBRE!" | "#ZAHL!" => "#NUM!",
        "#N/A" | "#N/D" | "#NV" => "#N/A",
        // LibreOffice's own errors, as it passes them to Excel.
        "ERR:502" | "ERR:503" => "#NUM!",
        _ if t.starts_with("ERR:") => "#N/A",
        _ => return None,
    })
}

/// Excel serial number of an ISO date (`2024-03-15` or `2024-03-15T10:30:00`).
fn serie_fecha(s: &str, f1904: bool) -> Option<f64> {
    let s = s.trim();
    let (d, t) = s.split_once('T').unwrap_or((s, ""));
    let neg = d.starts_with('-');
    let d = d.trim_start_matches('-');
    let mut it = d.splitn(3, '-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok().filter(|m| (1..=12).contains(m))?;
    let dd: u32 = it.next()?.get(..2)?.parse().ok().filter(|d| (1..=31).contains(d))?;
    let y = if neg { -y } else { y };
    let base = if f1904 { dias(1904, 1, 1) } else { dias(1899, 12, 30) };
    let mut v = (dias(y, m, dd) - base) as f64;
    if !t.is_empty() {
        let t = t.trim_end_matches('Z');
        let t = t.split(['+']).next().unwrap_or(t);
        let mut p = t.splitn(3, ':');
        let h: f64 = p.next()?.parse().ok()?;
        let mi: f64 = p.next().unwrap_or("0").parse().ok()?;
        let se: f64 = p.next().unwrap_or("0").parse().ok()?;
        v += (h * 3600. + mi * 60. + se) / 86400.;
    }
    Some(v)
}

/// ISO 8601 duration (`PT10H30M00S`, `-P1DT2H`) in days.
fn serie_hora(s: &str) -> Option<f64> {
    let s = s.trim();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let s = s.strip_prefix('P')?;
    let (mut v, mut n, mut hora) = (0f64, String::new(), false);
    for c in s.chars() {
        match c {
            'T' => hora = true,
            '0'..='9' | '.' | ',' => n.push(if c == ',' { '.' } else { c }),
            _ => {
                let x: f64 = n.parse().ok()?;
                n.clear();
                v += x * match (c, hora) {
                    ('Y', false) => 365.,
                    ('M', false) => 30.,
                    ('W', _) => 7.,
                    ('D', _) => 1.,
                    ('H', true) => 1. / 24.,
                    ('M', true) => 1. / 1440.,
                    ('S', true) => 1. / 86400.,
                    _ => return None,
                };
            }
        }
    }
    v.is_finite().then_some(if neg { -v } else { v })
}

fn num_texto(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

const CLAVES: &[(&str, &[&str])] = &[
    (
        "table-cell-properties",
        &[
            "background-color", "border", "border-left", "border-right", "border-top", "border-bottom", "diagonal-tl-br", "diagonal-bl-tr",
            "wrap-option", "vertical-align", "rotation-angle", "direction", "shrink-to-fit", "cell-protect", "text-align-source",
        ],
    ),
    ("paragraph-properties", &["text-align", "margin-left"]),
    (
        "text-properties",
        &["font-name", "font-family", "font-size", "font-weight", "font-style", "color", "text-underline-style", "text-underline-type", "text-line-through-style", "text-position"],
    ),
];

#[derive(Default, Debug)]
struct Props {
    p: HashMap<&'static str, String>,
    datos: Option<String>,
}
impl Props {
    fn aplicar(&mut self, n: &Nodo) {
        for (e, ks) in CLAVES {
            if let Some(x) = n.hijo(e) {
                for k in *ks {
                    if let Some(v) = x.atr(k) {
                        self.p.insert(k, v.to_string());
                    }
                }
            }
        }
        if let Some(d) = n.atr("data-style-name") {
            self.datos = Some(d.into());
        }
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.p.get(k).map(|s| s.as_str())
    }
}

/// `0.06pt solid #000000` to an Excel border style and colour.
fn borde(s: &str) -> Option<(&'static str, Option<String>)> {
    let mut ancho = 0.75;
    let mut estilo = "solid";
    let mut color = None;
    for p in s.split_whitespace() {
        if let Some(c) = color_hex(p) {
            color = Some(c);
        } else if let Some(w) = puntos(p) {
            ancho = w;
        } else {
            estilo = match p {
                "none" | "hidden" => return None,
                "dashed" | "dotted" | "double" | "solid" | "dash-dot" | "dash-dot-dot" | "fine-dashed" => p,
                _ => estilo,
            };
        }
    }
    let grueso = if ancho < 1.25 { 0 } else if ancho < 2.25 { 1 } else { 2 };
    let e = match (estilo, grueso) {
        ("double", _) => "double",
        ("dotted", 0) => "dotted",
        ("dashed" | "fine-dashed", 0) => "dashed",
        ("dashed" | "fine-dashed" | "dotted", _) => "mediumDashed",
        ("dash-dot", 0) => "dashDot",
        ("dash-dot", _) => "mediumDashDot",
        ("dash-dot-dot", 0) => "dashDotDot",
        ("dash-dot-dot", _) => "mediumDashDotDot",
        (_, 0) if ancho < 0.3 => "thin",
        (_, 0) => "thin",
        (_, 1) => "medium",
        _ => "thick",
    };
    Some((e, color))
}

impl Ods {
    fn aviso(&mut self, s: &str) {
        if self.avisos.len() < MAX_AVISOS && !self.avisos.iter().any(|a| a == s) {
            self.avisos.push(s.into());
        }
    }

    fn documento<R: Read>(&mut self, r: R, parte: Parte) -> Result<(), Error> {
        let mut l = Lector::nuevo(r)?;
        loop {
            match l.sig()? {
                Ev::Abre => break,
                Ev::Fin => return Err(danado("XML vacío")),
                _ => {}
            }
        }
        loop {
            match l.sig()? {
                Ev::Abre => {
                    let n = l.nombre().to_vec();
                    match &n[..] {
                        b"font-face-decls" => {
                            let t = l.nodo()?;
                            for f in t.todos("font-face") {
                                if let (Some(n), Some(fam)) = (f.atr("name"), f.atr("font-family")) {
                                    self.fuentes.insert(n.into(), fam.trim_matches(['\'', '"']).into());
                                }
                            }
                        }
                        b"styles" => {
                            let t = l.nodo()?;
                            self.indexar(t, 0);
                        }
                        b"automatic-styles" => {
                            let t = l.nodo()?;
                            self.indexar(t, if parte == Parte::Estilos { 2 } else { 1 });
                        }
                        b"master-styles" => {
                            let t = nodo_mixto(&mut l)?;
                            for m in t.hijos {
                                if let Some(n) = m.atr("name").map(String::from) {
                                    self.maestras.insert(n, m);
                                }
                            }
                        }
                        b"settings" => {
                            let t = l.nodo()?;
                            self.ajustes(&t);
                        }
                        b"body" if parte != Parte::Ajustes => self.cuerpo(&mut l)?,
                        _ => saltar(&mut l)?,
                    }
                }
                Ev::Cierra | Ev::Fin => break,
                Ev::Texto => {}
            }
        }
        Ok(())
    }

    /// Stores the styles of an `office:styles` or `office:automatic-styles`. `donde`: 0 common,
    /// 1 automatic styles of the content, 2 automatic styles of `styles.xml`.
    fn indexar(&mut self, t: Nodo, donde: u8) {
        for h in t.hijos {
            let nombre = h.atr("name").unwrap_or("").to_string();
            let n = &*h.nombre;
            if n.ends_with("-style") && n != "default-style" {
                if donde != 2 {
                    self.datos.insert(nombre, h);
                }
                continue;
            }
            if n == "default-style" {
                if h.atr("family") == Some("table-cell") {
                    self.defecto = Some(h);
                }
                continue;
            }
            let fam = if n == "page-layout" { "page-layout" } else { h.atr("family").unwrap_or("") };
            let k = format!("{fam}/{nombre}");
            match donde {
                0 => self.comunes.insert(k, h),
                1 => self.auto.insert(k, h),
                _ => self.auto_estilos.insert(k, h),
            };
        }
    }

    fn estilo(&self, fam: &str, n: &str) -> Option<&Nodo> {
        let k = format!("{fam}/{n}");
        self.auto.get(&k).or_else(|| self.comunes.get(&k))
    }

    fn ajustes(&mut self, t: &Nodo) {
        let Some(v) = t.todos("config-item-set").find(|s| s.atr("name") == Some("ooo:view-settings")) else { return };
        let Some(vista) = v.hijos.iter().find(|h| h.atr("name") == Some("Views")).and_then(|v| v.hijos.first()) else { return };
        let item = |n: &Nodo, k: &str| n.todos("config-item").find(|i| i.atr("name") == Some(k)).map(|i| i.texto.trim().to_string());
        self.activa = item(vista, "ActiveTable");
        self.cuadricula = item(vista, "ShowGrid").map(|s| s == "true");
        let Some(tablas) = vista.hijos.iter().find(|h| h.atr("name") == Some("Tables")) else { return };
        for e in &tablas.hijos {
            let Some(nombre) = e.atr("name") else { continue };
            let n = |k: &str| item(e, k).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0).clamp(0, MAX_FILAS as i64 - 1) as u32;
            let mut x = Vista { cursor: (n("CursorPositionY"), n("CursorPositionX").min(MAX_COLS - 1)), ..Default::default() };
            let (hm, vm) = (n("HorizontalSplitMode"), n("VerticalSplitMode"));
            let cols = if hm == 2 { n("HorizontalSplitPosition").min(1000) } else { 0 };
            let filas = if vm == 2 { n("VerticalSplitPosition").min(1000) } else { 0 };
            x.fijas = (filas, cols);
            // Mode 1 is a split window at a position in pixels.
            x.division = (if vm == 1 { n("VerticalSplitPosition").min(20_000) } else { 0 }, if hm == 1 { n("HorizontalSplitPosition").min(20_000) } else { 0 });
            let (izq, der) = (n("PositionLeft"), n("PositionRight"));
            let (arr, aba) = (n("PositionTop"), n("PositionBottom"));
            x.origen = (if filas > 0 { aba.max(filas) } else { arr }, if cols > 0 { der.max(cols) } else { izq }.min(MAX_COLS - 1));
            x.zoom = item(e, "ZoomValue").and_then(|s| s.parse().ok()).filter(|z| (10..=400).contains(z));
            x.cuadricula = item(e, "ShowGrid").map(|s| s == "true");
            self.vistas.insert(nombre.into(), x);
        }
    }

    fn cuerpo<R: Read>(&mut self, l: &mut Lector<R>) -> Result<(), Error> {
        loop {
            match l.sig()? {
                Ev::Abre if l.nombre() == b"spreadsheet" => self.libro(l)?,
                Ev::Abre => {
                    self.no_es_hoja = true;
                    saltar(l)?;
                }
                Ev::Cierra => return Ok(()),
                Ev::Fin => return Err(danado("XML incompleto")),
                Ev::Texto => {}
            }
        }
    }

    fn libro<R: Read>(&mut self, l: &mut Lector<R>) -> Result<(), Error> {
        if l.atr("table:structure-protected").as_deref() == Some("true") {
            let k = |n: &str| l.atr(n).map(|x| x.into_owned());
            let c = super::proteccion::claves_xlsx(k("table:protection-key").as_deref(), k("table:protection-key-digest-algorithm").as_deref(), k("loext:protection-key-digest-algorithm-2").as_deref(), true);
            self.estructura = Some(format!("<workbookProtection{c} lockStructure=\"1\"/>"));
        }
        // Excel's style 0 is Calc's "Default".
        if self.x.xfs.is_empty() {
            self.xf("Default");
        }
        loop {
            match l.sig()? {
                Ev::Abre => match l.nombre() {
                    b"table" => self.tabla(l)?,
                    b"named-expressions" => {
                        let t = l.nodo()?;
                        self.nombres(&t, None);
                    }
                    b"database-ranges" => {
                        let t = l.nodo()?;
                        self.bases.extend(t.hijos);
                    }
                    b"content-validations" => {
                        let t = l.nodo()?;
                        for v in t.hijos {
                            if let Some(n) = v.atr("name").map(String::from) {
                                self.validaciones.insert(n, v);
                            }
                        }
                    }
                    b"calculation-settings" => {
                        let t = l.nodo()?;
                        if let Some(d) = t.hijo("null-date").and_then(|n| n.atr("date-value")) {
                            self.nulo_1904 = d.starts_with("1904");
                        }
                    }
                    b"data-pilot-tables" => {
                        self.aviso("Las tablas dinámicas se ven como datos normales y no se conservan al guardar.");
                        saltar(l)?;
                    }
                    _ => saltar(l)?,
                },
                Ev::Cierra => return Ok(()),
                Ev::Fin => return Err(danado("XML incompleto")),
                Ev::Texto => {}
            }
        }
    }

    // ---------- Styles ----------

    fn props(&self, nombre: &str, con_defecto: bool) -> Props {
        let mut cadena = vec![];
        let mut n = self.estilo("table-cell", nombre);
        while let Some(x) = n {
            if cadena.len() > 20 || !con_defecto && x.atr("name") == Some("Default") {
                break;
            }
            cadena.push(x);
            n = x.atr("parent-style-name").and_then(|p| self.estilo("table-cell", p));
        }
        let mut p = Props::default();
        if con_defecto {
            if let Some(d) = &self.defecto {
                p.aplicar(d);
                // LibreOffice does not wrap text because of what the default style says (it sets it when
                // importing from Excel and then does not apply it): we do the same.
                p.p.remove("wrap-option");
            }
        }
        for x in cadena.iter().rev() {
            p.aplicar(x);
        }
        p
    }

    fn fuente_xml(&self, p: &Props, dxf: bool) -> String {
        let mut o = String::from("<font>");
        if p.get("font-weight").is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600)) {
            o.push_str("<b/>");
        } else if dxf && p.get("font-weight").is_some() {
            o.push_str("<b val=\"0\"/>");
        }
        if p.get("font-style").is_some_and(|s| s == "italic" || s == "oblique") {
            o.push_str("<i/>");
        }
        if p.get("text-line-through-style").is_some_and(|s| s != "none") {
            o.push_str("<strike/>");
        }
        if p.get("text-underline-style").is_some_and(|s| s != "none") {
            o.push_str(if p.get("text-underline-type") == Some("double") { "<u val=\"double\"/>" } else { "<u/>" });
        }
        match p.get("text-position") {
            Some(t) if t.starts_with("super") || t.trim_start().starts_with(|c: char| c.is_ascii_digit()) && !t.starts_with('0') => {
                o.push_str("<vertAlign val=\"superscript\"/>")
            }
            Some(t) if t.starts_with("sub") || t.starts_with('-') => o.push_str("<vertAlign val=\"subscript\"/>"),
            _ => {}
        }
        if !dxf {
            let sz = p.get("font-size").and_then(puntos).filter(|s| *s > 0. && *s < 410.).unwrap_or(10.);
            o.push_str(&format!("<sz val=\"{}\"/>", corto(sz)));
        }
        if let Some(c) = p.get("color").and_then(color_hex) {
            o.push_str(&format!("<color rgb=\"FF{c}\"/>"));
        }
        if !dxf {
            let nombre = p
                .get("font-name")
                .and_then(|n| self.fuentes.get(n).cloned().or_else(|| Some(n.to_string())))
                .or_else(|| p.get("font-family").map(|f| f.trim_matches(['\'', '"']).to_string()))
                .unwrap_or_else(|| "Liberation Sans".into());
            o.push_str("<name val=\"");
            esc(&mut o, &nombre);
            o.push_str("\"/>");
        }
        o.push_str("</font>");
        o
    }

    fn relleno_xml(p: &Props, dxf: bool) -> Option<String> {
        let c = p.get("background-color").and_then(color_hex)?;
        Some(if dxf {
            format!("<fill><patternFill patternType=\"solid\"><bgColor rgb=\"FF{c}\"/></patternFill></fill>")
        } else {
            format!("<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF{c}\"/><bgColor indexed=\"64\"/></patternFill></fill>")
        })
    }

    fn borde_xml(p: &Props) -> Option<String> {
        let todo = p.get("border");
        let lado = |k: &str| p.get(k).or(todo).and_then(borde);
        let (l, r, t, b) = (lado("border-left"), lado("border-right"), lado("border-top"), lado("border-bottom"));
        let (d1, d2) = (p.get("diagonal-tl-br").and_then(borde), p.get("diagonal-bl-tr").and_then(borde));
        if [&l, &r, &t, &b, &d1, &d2].iter().all(|x| x.is_none()) {
            return None;
        }
        let mut o = String::from("<border");
        if d1.is_some() {
            o.push_str(" diagonalDown=\"1\"");
        }
        if d2.is_some() {
            o.push_str(" diagonalUp=\"1\"");
        }
        o.push('>');
        let d = d1.or(d2);
        for (n, x) in [("left", l), ("right", r), ("top", t), ("bottom", b), ("diagonal", d)] {
            match x {
                Some((e, c)) => {
                    o.push_str(&format!("<{n} style=\"{e}\">"));
                    o.push_str(&format!("<color rgb=\"FF{}\"/>", c.unwrap_or_else(|| "000000".into())));
                    o.push_str(&format!("</{n}>"));
                }
                None => o.push_str(&format!("<{n}/>")),
            }
        }
        o.push_str("</border>");
        Some(o)
    }

    fn alineacion(p: &Props) -> String {
        let mut a = String::new();
        if p.get("text-align-source") != Some("value-type") {
            match p.get("text-align") {
                Some("center") => a.push_str(" horizontal=\"center\""),
                Some("end" | "right") => a.push_str(" horizontal=\"right\""),
                Some("start" | "left") if p.get("text-align-source") == Some("fix") => a.push_str(" horizontal=\"left\""),
                Some("justify") => a.push_str(" horizontal=\"justify\""),
                _ => {}
            }
        }
        match p.get("vertical-align") {
            Some("top") => a.push_str(" vertical=\"top\""),
            Some("middle") => a.push_str(" vertical=\"center\""),
            Some("justify") => a.push_str(" vertical=\"justify\""),
            _ => {}
        }
        if p.get("wrap-option") == Some("wrap") {
            a.push_str(" wrapText=\"1\"");
        }
        if p.get("shrink-to-fit") == Some("true") {
            a.push_str(" shrinkToFit=\"1\"");
        }
        if p.get("direction") == Some("ttb") {
            a.push_str(" textRotation=\"255\"");
        } else if let Some(g) = p.get("rotation-angle").and_then(|g| g.trim_end_matches("deg").trim().parse::<f64>().ok()) {
            let g = g.rem_euclid(360.).round() as i32;
            let r = match g {
                0 => 0,
                1..=90 => g,
                270..=359 => 90 + (360 - g),
                91..=180 => 90,
                _ => 180,
            };
            if r != 0 {
                a.push_str(&format!(" textRotation=\"{r}\""));
            }
        }
        if let Some(m) = p.get("margin-left").and_then(puntos).filter(|m| *m > 1.) {
            a.push_str(&format!(" indent=\"{}\"", ((m / 10.).round() as u32).clamp(1, 15)));
        }
        a
    }

    /// `cellXfs` index for an ODF cell style.
    fn xf(&mut self, nombre: &str) -> u32 {
        if let Some(i) = self.xf_cache.get(nombre) {
            return *i;
        }
        let p = self.props(nombre, true);
        if self.x.xfs.is_empty() {
            self.tamano_defecto = p.get("font-size").and_then(puntos).filter(|s| *s > 0. && *s < 410.).unwrap_or(10.);
        }
        let style_id = self.style_id(nombre);
        let fuente = self.fuente_xml(&p, false);
        let f = self.x.en(b'f', fuente);
        let r = Self::relleno_xml(&p, false).map_or(0, |s| self.x.en(b'r', s));
        let b = Self::borde_xml(&p).map_or(0, |s| self.x.en(b'b', s));
        let codigo = p.datos.as_deref().and_then(|d| numeros::a_excel(d, &self.datos));
        let nf = codigo.map_or(0, |c| self.x.formato(&c));
        let al = Self::alineacion(&p);
        let mut xf = format!("<xf numFmtId=\"{nf}\" fontId=\"{f}\" fillId=\"{r}\" borderId=\"{b}\" xfId=\"{style_id}\"");
        if nf > 0 {
            xf.push_str(" applyNumberFormat=\"1\"");
        }
        if f > 0 {
            xf.push_str(" applyFont=\"1\"");
        }
        if r > 0 {
            xf.push_str(" applyFill=\"1\"");
        }
        if b > 0 {
            xf.push_str(" applyBorder=\"1\"");
        }
        let prot = match p.get("cell-protect") {
            Some("none") => Some("<protection locked=\"0\"/>"),
            Some("hidden-and-protected" | "formula-hidden") => Some("<protection hidden=\"1\"/>"),
            Some(s) if s.contains("formula-hidden") && s.contains("protected") => Some("<protection hidden=\"1\"/>"),
            _ => None,
        };
        if !al.is_empty() {
            xf.push_str(" applyAlignment=\"1\"");
        }
        if prot.is_some() {
            xf.push_str(" applyProtection=\"1\"");
        }
        if al.is_empty() && prot.is_none() {
            xf.push_str("/>");
        } else {
            xf.push('>');
            if !al.is_empty() {
                xf.push_str(&format!("<alignment{al}/>"));
            }
            xf.push_str(prot.unwrap_or(""));
            xf.push_str("</xf>");
        }
        let i = self.x.en(b'x', xf);
        self.xf_cache.insert(nombre.to_string(), i);
        i
    }

    /// `dxfs` index (conditional formatting) for a named style.
    fn dxf(&mut self, nombre: &str) -> u32 {
        if let Some(i) = self.dxf_cache.get(nombre) {
            return *i;
        }
        let p = self.props(nombre, false);
        let mut o = String::from("<dxf>");
        let f = self.fuente_xml(&p, true);
        if f != "<font></font>" {
            o.push_str(&f);
        }
        if let Some(c) = p.datos.as_deref().and_then(|d| numeros::a_excel(d, &self.datos)) {
            let id = self.x.formato(&c);
            o.push_str(&format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", escapado(&c)));
        }
        if let Some(r) = Self::relleno_xml(&p, true) {
            o.push_str(&r);
        }
        if let Some(b) = Self::borde_xml(&p) {
            o.push_str(&b);
        }
        o.push_str("</dxf>");
        self.x.dxfs.push(o);
        let i = self.x.dxfs.len() as u32 - 1;
        self.dxf_cache.insert(nombre.into(), i);
        i
    }

    /// Font formatting of a text run (`text:span`) as `rPr`.
    fn rpr(&self, estilo: &str) -> Option<String> {
        let n = self.estilo("text", estilo)?;
        let mut p = Props::default();
        p.aplicar(n);
        if p.p.is_empty() {
            return None;
        }
        let f = self.fuente_xml(&p, true);
        let mut o = f.replace("<font>", "<rPr>").replace("</font>", "</rPr>");
        if let Some(s) = p.get("font-size").and_then(puntos) {
            o = o.replace("</rPr>", &format!("<sz val=\"{}\"/></rPr>", corto(s)));
        }
        if let Some(n) = p.get("font-name").map(|n| self.fuentes.get(n).cloned().unwrap_or_else(|| n.to_string())) {
            o = o.replace("</rPr>", &format!("<rFont val=\"{}\"/></rPr>", escapado(&n)));
        }
        Some(o)
    }

    // ---------- Sheets ----------

    fn tabla<R: Read>(&mut self, l: &mut Lector<R>) -> Result<(), Error> {
        let mut h = Hoja { nombre: l.atr("table:name").map(|s| s.into_owned()).unwrap_or_default(), ..Default::default() };
        if h.nombre.is_empty() {
            h.nombre = format!("Hoja{}", self.hojas.len() + 1);
        }
        // Excel does not allow more than 31 characters or some symbols.
        let limpio: String = h.nombre.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
        if limpio != h.nombre {
            self.aviso("Algunos nombres de hoja se acortaron o perdieron signos que Excel no admite.");
            h.nombre = limpio;
        }
        let mut k = 2;
        let base = h.nombre.clone();
        while self.hojas.iter().any(|x| x.nombre.eq_ignore_ascii_case(&h.nombre)) {
            h.nombre = format!("{}_{k}", base.chars().take(28).collect::<String>());
            k += 1;
        }
        h.protegida = l.atr("table:protected").as_deref() == Some("true");
        if h.protegida {
            let k = |n: &str| l.atr(n).map(|x| x.into_owned());
            h.claves = super::proteccion::claves_xlsx(k("table:protection-key").as_deref(), k("table:protection-key-digest-algorithm").as_deref(), k("loext:protection-key-digest-algorithm-2").as_deref(), false);
        }
        if let Some(z) = l.atr("table:print-ranges") {
            h.zonas = formulas::direcciones(&z).into_iter().map(String::from).collect();
        }
        if let Some(e) = l.atr("table:style-name").map(|s| s.into_owned()) {
            if let Some(n) = self.estilo("table", &e) {
                h.maestra = n.atr("master-page-name").map(String::from);
                if let Some(p) = n.hijo("table-properties") {
                    h.oculta = p.atr("display") == Some("false");
                    h.color = p.atr("tab-color").and_then(color_hex);
                    h.rtl = p.atr("writing-mode") == Some("rl-tb");
                }
            }
        }
        let indice = self.hojas.len();
        let mut st = Lectura::default();
        h.datos.reserve(1 << 12);
        // Open containers: loose column (c), row header (F) or column header (C), others (g).
        let mut pila: Vec<(u8, u32)> = vec![];
        loop {
            match l.sig()? {
                Ev::Abre => match l.nombre() {
                    b"table-column" => {
                        self.columna(l, &mut h);
                        pila.push((b'c', 0));
                    }
                    b"table-row" => self.fila(l, &mut h, &mut st)?,
                    b"table-header-rows" => pila.push((b'F', st.fila)),
                    b"table-header-columns" => pila.push((b'C', h.cols.last().map_or(0, |c| c.fin))),
                    b"table-column-group" | b"table-columns" | b"table-row-group" | b"table-rows" => pila.push((b'g', 0)),
                    b"shapes" => {
                        let t = l.nodo()?;
                        for m in &t.hijos {
                            self.marco(&mut h, m, None);
                        }
                    }
                    b"named-expressions" => {
                        let t = l.nodo()?;
                        self.nombres(&t, Some(indice));
                    }
                    b"conditional-formats" => h.condicional = Some(l.nodo()?),
                    b"table-protection" => h.permisos = Some(l.nodo()?),
                    _ => saltar(l)?,
                },
                Ev::Cierra => match pila.pop() {
                    None => break,
                    Some((b'F', ini)) if st.fila > ini => h.cabecera.0 = Some((ini, st.fila - 1)),
                    Some((b'C', ini)) => {
                        let fin = h.cols.last().map_or(0, |c| c.fin);
                        if fin > ini {
                            h.cabecera.1 = Some((ini, fin - 1));
                        }
                    }
                    _ => {}
                },
                Ev::Fin => return Err(danado("XML incompleto")),
                Ev::Texto => {}
            }
        }
        self.cerrar_pendientes(&mut h, &mut st, true);
        if !st.val.is_empty() {
            let mut por: Vec<(String, Vec<(u32, u32, u32, u32)>)> = vec![];
            for (n, f, c0, c1) in st.val.drain(..) {
                let i = match por.iter().position(|x| x.0 == n) {
                    Some(i) => i,
                    None => {
                        por.push((n, vec![]));
                        por.len() - 1
                    }
                };
                let v = &mut por[i].1;
                // Merges consecutive rows with the same columns into rectangles.
                match v.iter_mut().rev().find(|r| r.1 == c0 && r.3 == c1 && r.2 + 1 == f) {
                    Some(r) => r.2 = f,
                    None => v.push((f, c0, f, c1)),
                }
            }
            h.validaciones = por;
        }
        if h.usada.is_some_and(|u| u.0 >= MAX_FILAS - 1) {
            self.aviso("Alguna hoja llega a la última fila.");
        }
        self.hojas.push(h);
        Ok(())
    }

    fn columna<R: Read>(&mut self, l: &Lector<R>, h: &mut Hoja) {
        let (mut estilo, mut rep, mut oculta, mut defecto) = (None, 1u32, false, None);
        for (k, v) in l.atributos() {
            match local(k) {
                b"style-name" => estilo = Some(desescapar(v).into_owned()),
                b"number-columns-repeated" => rep = std::str::from_utf8(v).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(1u32).max(1),
                b"visibility" => oculta = v != b"visible",
                b"default-cell-style-name" => defecto = Some(desescapar(v).into_owned()),
                _ => {}
            }
        }
        let ini = h.cols.last().map_or(0, |c| c.fin);
        if ini >= MAX_COLS {
            return;
        }
        let fin = ini.saturating_add(rep).min(MAX_COLS);
        let props = estilo.as_ref().and_then(|e| self.estilo("table-column", e)).and_then(|n| n.hijo("table-column-properties"));
        if props.is_some_and(|p| p.atr("break-before") == Some("page")) && h.saltos.1.len() < 2000 {
            h.saltos.1.extend((ini.max(1)..fin).take(2000));
        }
        let ancho = props.and_then(|p| p.atr("column-width")).and_then(puntos);
        let xf = defecto.map_or(0, |d| self.xf(&d));
        h.cols.push(Col { ini, fin, ancho, oculta, xf });
    }

    fn xf_columna(h: &Hoja, c: u32) -> u32 {
        let i = h.cols.partition_point(|x| x.fin <= c);
        h.cols.get(i).filter(|x| x.ini <= c).map_or(0, |x| x.xf)
    }

    fn fila<R: Read>(&mut self, l: &mut Lector<R>, h: &mut Hoja, st: &mut Lectura) -> Result<(), Error> {
        let (mut estilo, mut rep, mut vis, mut defecto) = (None, 1u32, None, None);
        for (k, v) in l.atributos() {
            match local(k) {
                b"style-name" => estilo = Some(desescapar(v).into_owned()),
                b"number-rows-repeated" => rep = std::str::from_utf8(v).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(1u32).max(1),
                b"visibility" => vis = Some(v.to_vec()),
                b"default-cell-style-name" => defecto = Some(desescapar(v).into_owned()),
                _ => {}
            }
        }
        let mut fmt = FormatoFila::default();
        if let Some(p) = estilo.and_then(|e| self.estilo("table-row", &e)).and_then(|n| n.hijo("table-row-properties")) {
            fmt.alto = p.atr("row-height").and_then(puntos).filter(|a| *a >= 0. && *a < 1600.);
            fmt.fijo = p.atr("use-optimal-row-height") == Some("false");
            if p.atr("break-before") == Some("page") && h.saltos.0.len() < 2000 {
                let rep = rep.min(MAX_FILAS.saturating_sub(st.fila));
                h.saltos.0.extend((st.fila.max(1)..st.fila + rep).take(2000));
            }
        }
        let defecto_alto = self.tamano_defecto.max(1.) * 1.28;
        if !fmt.fijo && fmt.alto.is_some_and(|a| (a - defecto_alto).abs() < 0.6) {
            fmt.alto = None;
        }
        if vis.as_deref().is_some_and(|v| v != b"visible") {
            fmt.oculta = true;
            if vis.as_deref() == Some(b"filter") {
                h.filtradas = true;
            }
        }
        let xf_fila = defecto.map(|d| self.xf(&d));
        fmt.xf = xf_fila.filter(|x| *x != 0);
        st.n = 0;
        st.huecos.clear();
        let mut col = 0u32;
        let mut extremo = 0u32;
        let mut val_fila: Vec<(String, u32, u32)> = vec![];
        loop {
            match l.sig()? {
                Ev::Abre => {
                    let cubierta = l.nombre() == b"covered-table-cell";
                    if !cubierta && l.nombre() != b"table-cell" {
                        saltar(l)?;
                        continue;
                    }
                    st.atr.leer(l);
                    st.cont.limpiar();
                    self.contenido(l, &mut st.cont)?;
                    let a = &st.atr;
                    let n = a.rep.min(MAX_COLS.saturating_sub(col));
                    if n == 0 || cubierta {
                        col = col.saturating_add(a.rep).min(MAX_COLS);
                        continue;
                    }
                    let fila = st.fila;
                    // Style: the cell's, otherwise the row's, otherwise the column's.
                    let xf_propio = if !a.estilo.is_empty() {
                        let e = a.estilo.clone();
                        Some(self.xf(&e))
                    } else {
                        xf_fila
                    };
                    let mut celda = CeldaX::default();
                    let hay = self.valor(&st.atr, &st.cont, &mut celda, fila, col);
                    let a = &st.atr;
                    if a.cspan > 1 || a.rspan > 1 {
                        let f1 = fila.saturating_add(a.rspan - 1).min(MAX_FILAS - 1);
                        let c1 = col.saturating_add(a.cspan - 1).min(MAX_COLS - 1);
                        h.combinadas.push((fila, col, f1, c1));
                    }
                    if !a.validacion.is_empty() {
                        match val_fila.last_mut() {
                            Some(v) if v.0 == a.validacion && v.2 + 1 == col => v.2 = col + n - 1,
                            _ => val_fila.push((a.validacion.clone(), col, col + n - 1)),
                        }
                    }
                    if let Some(c) = st.cont.comentario.take() {
                        let autor = c.hijo("creator").map(|x| x.texto.trim().to_string()).unwrap_or_default();
                        let visible = c.atr("display") == Some("true");
                        h.comentarios.push((fila, col, autor, parrafos(&c), visible));
                    }
                    if let Some(e) = st.cont.enlace.take() {
                        h.enlaces.push((fila, col, e));
                    }
                    for m in std::mem::take(&mut st.cont.marcos) {
                        self.marco(h, &m, Some((fila, col)));
                    }
                    let combinada = a.cspan > 1 || a.rspan > 1;
                    let destacada = hay || combinada || !a.validacion.is_empty();
                    let xf = xf_propio.unwrap_or_else(|| Self::xf_columna(h, col));
                    if destacada {
                        // The earlier empty formatted cells now have something after them: they are written.
                        for (c0, k, x) in std::mem::take(&mut st.huecos) {
                            for j in 0..k {
                                Self::poner(st, CeldaX { col: c0 + j, s: x, ..Default::default() });
                            }
                        }
                        celda.s = xf;
                        for j in 0..n {
                            let mut c = CeldaX { col: col + j, s: xf, tipo: celda.tipo, matriz: celda.matriz, ..Default::default() };
                            c.v.push_str(&celda.v);
                            c.f.push_str(&celda.f);
                            Self::poner(st, c);
                        }
                        extremo = col + n;
                    } else if xf_propio.is_some_and(|x| x != Self::xf_columna(h, col)) {
                        st.huecos.push((col, n, xf));
                    }
                    col += n;
                }
                Ev::Cierra => break,
                Ev::Fin => return Err(danado("XML incompleto")),
                Ev::Texto => {}
            }
        }
        // Empty formatted cells at the end of the row: if they reach the end, they are the row's format.
        let huecos = std::mem::take(&mut st.huecos);
        let mut sueltas = 0;
        for (c0, k, x) in huecos {
            if c0 + k >= 1024 && k >= 256 {
                if fmt.xf.is_none() {
                    fmt.xf = Some(x);
                }
            } else if sueltas + k <= 1024 {
                sueltas += k;
                for j in 0..k {
                    Self::poner(st, CeldaX { col: c0 + j, s: x, ..Default::default() });
                }
            } else {
                self.aviso("Se omitió el formato de algunas celdas vacías.");
            }
        }
        let _ = extremo;
        let rep = rep.min(MAX_FILAS.saturating_sub(st.fila));
        if rep == 0 {
            return Ok(());
        }
        for (n, c0, c1) in val_fila {
            for k in 0..rep.min(100_000) {
                st.val.push((n.clone(), st.fila + k, c0, c1));
            }
        }
        let alto = fmt.alto.unwrap_or(defecto_alto);
        if st.n == 0 {
            if fmt != FormatoFila::default() {
                st.pendientes.push((st.fila, rep, fmt));
            }
        } else {
            self.cerrar_pendientes(h, st, false);
            for k in 0..rep {
                self.celdas += st.n as u64;
                if self.celdas > MAX_CELDAS {
                    self.aviso("La hoja es demasiado grande: faltan filas.");
                    break;
                }
                self.escribir_fila(h, st, st.fila + k, fmt);
            }
        }
        h.alturas.push((st.fila, st.y));
        st.y += alto * rep as f64;
        st.fila += rep;
        Ok(())
    }

    fn poner(st: &mut Lectura, c: CeldaX) {
        if st.n < st.celdas.len() {
            st.celdas[st.n] = c;
        } else {
            st.celdas.push(c);
        }
        st.n += 1;
    }

    /// Writes the empty formatted rows that were left waiting. At the end of the sheet, a huge block
    /// is not written row by row: if it only carries a height, it becomes the default height.
    fn cerrar_pendientes(&mut self, h: &mut Hoja, st: &mut Lectura, fin: bool) {
        let v = std::mem::take(&mut st.pendientes);
        let ultimo = v.len().saturating_sub(1);
        for (i, (f, n, fmt)) in v.into_iter().enumerate() {
            let enorme = n as u64 > 4096 || self.filas_formato + n as u64 > MAX_FILAS_FORMATO;
            if enorme {
                if fin && i == ultimo && !fmt.oculta && fmt.xf.is_none() {
                    h.alto_defecto = fmt.alto;
                } else if fmt.oculta {
                    self.aviso("No se conservan algunas filas ocultas vacías.");
                } else {
                    self.aviso("Se omitió el formato de algunas filas vacías.");
                }
                continue;
            }
            self.filas_formato += n as u64;
            let guarda = st.n;
            st.n = 0;
            for k in 0..n {
                self.escribir_fila(h, st, f + k, fmt);
            }
            st.n = guarda;
        }
    }

    fn escribir_fila(&mut self, h: &mut Hoja, st: &Lectura, f: u32, fmt: FormatoFila) {
        let o = &mut h.datos;
        o.push_str("<row r=\"");
        push_num(o, f + 1);
        o.push('"');
        if let Some(x) = fmt.xf {
            o.push_str(" s=\"");
            push_num(o, x);
            o.push_str("\" customFormat=\"1\"");
        }
        if let Some(a) = fmt.alto {
            o.push_str(" ht=\"");
            o.push_str(&corto(a));
            o.push('"');
            if fmt.fijo {
                o.push_str(" customHeight=\"1\"");
            }
        }
        if fmt.oculta {
            o.push_str(" hidden=\"1\"");
        }
        if st.n == 0 {
            o.push_str("/>");
            return;
        }
        o.push('>');
        for c in &st.celdas[..st.n] {
            o.push_str("<c r=\"");
            celda(o, f, c.col);
            o.push('"');
            if c.s != 0 {
                o.push_str(" s=\"");
                push_num(o, c.s);
                o.push('"');
            }
            match c.tipo {
                Tipo::Texto => o.push_str(" t=\"s\""),
                Tipo::Cadena => o.push_str(" t=\"str\""),
                Tipo::Logico => o.push_str(" t=\"b\""),
                Tipo::Error => o.push_str(" t=\"e\""),
                _ => {}
            }
            if c.tipo == Tipo::Vacia && c.f.is_empty() {
                o.push_str("/>");
                continue;
            }
            o.push('>');
            if !c.f.is_empty() {
                match c.matriz {
                    Some((fs, cs)) => {
                        o.push_str("<f t=\"array\" ref=\"");
                        celda(o, f, c.col);
                        o.push(':');
                        celda(o, (f + fs - 1).min(MAX_FILAS - 1), (c.col + cs - 1).min(MAX_COLS - 1));
                        o.push_str("\">");
                    }
                    None => o.push_str("<f>"),
                }
                esc(o, &c.f);
                o.push_str("</f>");
            }
            if c.tipo != Tipo::Vacia {
                o.push_str("<v>");
                if c.tipo == Tipo::Cadena {
                    esc(o, &c.v);
                } else {
                    o.push_str(&c.v);
                }
                o.push_str("</v>");
            }
            o.push_str("</c>");
            let u = h.usada.get_or_insert((f, c.col));
            *u = (u.0.max(f), u.1.max(c.col));
        }
        o.push_str("</row>");
    }

    /// Walks what is inside a cell.
    fn contenido<R: Read>(&mut self, l: &mut Lector<R>, c: &mut Contenido) -> Result<(), Error> {
        let mut prof = 1u32;
        // Open runs: (depth, start, style).
        let mut abiertos: Vec<(u32, usize, String)> = vec![];
        loop {
            match l.sig()? {
                Ev::Abre => {
                    prof += 1;
                    match l.nombre() {
                        b"p" | b"h" => {
                            if c.parrafos > 0 {
                                c.texto.push('\n');
                            }
                            c.parrafos += 1;
                        }
                        b"span" => {
                            if let Some(e) = l.atr("text:style-name") {
                                abiertos.push((prof, c.texto.len(), e.into_owned()));
                            }
                        }
                        b"s" => {
                            let n = l.atr_num::<usize>("text:c").unwrap_or(1).min(1000);
                            c.texto.extend(std::iter::repeat_n(' ', n));
                        }
                        b"tab" => c.texto.push('\t'),
                        b"line-break" => c.texto.push('\n'),
                        b"a" => c.enlace = l.atr("xlink:href").map(|s| s.into_owned()),
                        b"annotation" => {
                            c.comentario = Some(nodo_mixto(l)?);
                            prof -= 1;
                        }
                        b"frame" => {
                            c.marcos.push(l.nodo()?);
                            prof -= 1;
                        }
                        b"custom-shape" | b"rect" | b"line" | b"ellipse" | b"g" | b"connector" | b"path" | b"polygon" => {
                            self.aviso("Las formas y dibujos de LibreOffice no se ven.");
                            saltar(l)?;
                            prof -= 1;
                        }
                        _ => {}
                    }
                }
                Ev::Texto => {
                    if prof >= 2 && c.texto.len() < 1 << 20 {
                        c.texto.push_str(&l.texto());
                    }
                }
                Ev::Cierra => {
                    if abiertos.last().is_some_and(|a| a.0 == prof) {
                        let (_, ini, e) = abiertos.pop().unwrap_or_default();
                        if c.texto.len() > ini && c.tramos.len() < 1000 {
                            c.tramos.push((ini, c.texto.len(), e));
                        }
                    }
                    prof -= 1;
                    if prof == 0 {
                        return Ok(());
                    }
                }
                Ev::Fin => return Err(danado("XML incompleto")),
            }
        }
    }

    /// Value of a cell into `celda`; returns whether it has anything (value or formula).
    fn valor(&mut self, a: &Atr, c: &Contenido, x: &mut CeldaX, fila: u32, col: u32) -> bool {
        if !a.formula.is_empty() {
            match formulas::a_excel(&a.formula) {
                Ok(f) => {
                    x.f = f;
                    if a.mcols > 0 || a.mfilas > 0 {
                        x.matriz = Some((a.mfilas.max(1), a.mcols.max(1)));
                    }
                }
                Err(e) => self.aviso(&format!("Hay fórmulas que no se pueden traducir ({e}): se queda su último valor.")),
            }
        }
        let formula = !x.f.is_empty();
        if a.calc == "error" {
            x.tipo = Tipo::Error;
            // The text comes in the language of whoever saved it; if the formula is the error itself, better.
            let f = x.f.trim();
            x.v = codigo_error(f).or_else(|| codigo_error(&c.texto)).unwrap_or("#VALUE!").to_string();
            return true;
        }
        match a.tipo.as_str() {
            "float" | "percentage" | "currency" => {
                if a.valor.trim().parse::<f64>().is_ok_and(|v| v.is_finite()) {
                    x.tipo = Tipo::Num;
                    x.v.push_str(a.valor.trim());
                }
            }
            "date" => {
                if let Some(v) = serie_fecha(&a.fecha, self.nulo_1904) {
                    x.tipo = Tipo::Num;
                    x.v = num_texto(v);
                }
            }
            "time" => {
                if let Some(v) = serie_hora(&a.hora) {
                    x.tipo = Tipo::Num;
                    x.v = num_texto(v);
                }
            }
            "boolean" => {
                x.tipo = Tipo::Logico;
                x.v.push(if matches!(a.logico.as_str(), "true" | "1") { '1' } else { '0' });
            }
            "string" | "" => {
                let t = a.cadena.as_deref().unwrap_or(&c.texto);
                if formula {
                    x.tipo = Tipo::Cadena;
                    x.v.push_str(t);
                } else if !t.is_empty() || a.tipo == "string" && a.cadena.is_some() {
                    if a.tipo.is_empty() && t.is_empty() {
                        return false;
                    }
                    x.tipo = Tipo::Texto;
                    let i = self.cadena(t, if a.cadena.is_none() { &c.tramos } else { &[] });
                    push_num(&mut x.v, i);
                }
            }
            _ => {}
        }
        let _ = (fila, col);
        formula || x.tipo != Tipo::Vacia || !c.texto.is_empty()
    }

    fn cadena(&mut self, t: &str, tramos: &[(usize, usize, String)]) -> u32 {
        let runs: Vec<(usize, usize, String)> = tramos.iter().filter_map(|(a, b, e)| Some((*a, *b, self.rpr(e)?))).collect();
        if runs.is_empty() {
            return self.sst.indice(t, |o| {
                o.push_str("<si><t xml:space=\"preserve\">");
                esc(o, t);
                o.push_str("</t></si>");
            });
        }
        let mut xml = String::from("<si>");
        let mut pos = 0;
        let run = |xml: &mut String, a: usize, b: usize, rpr: Option<&str>| {
            if let Some(s) = t.get(a..b).filter(|s| !s.is_empty()) {
                xml.push_str("<r>");
                xml.push_str(rpr.unwrap_or(""));
                xml.push_str("<t xml:space=\"preserve\">");
                esc(xml, s);
                xml.push_str("</t></r>");
            }
        };
        for (a, b, r) in &runs {
            if *a < pos {
                continue;
            }
            run(&mut xml, pos, *a, None);
            run(&mut xml, *a, *b, Some(r));
            pos = *b;
        }
        run(&mut xml, pos, t.len(), None);
        xml.push_str("</si>");
        let clave = format!("\0{xml}");
        self.sst.indice(&clave, |o| o.push_str(&xml))
    }

    /// Image or chart (`draw:frame`). `celda`: where it is anchored, if it sits in a cell.
    fn marco(&mut self, h: &mut Hoja, m: &Nodo, celda: Option<(u32, u32)>) {
        if !m.es("frame") {
            if !m.es("annotation") {
                self.aviso("Las formas y dibujos de LibreOffice no se ven.");
            }
            return;
        }
        if m.hijo("object").is_some() || m.hijo("object-ole").is_some() {
            self.aviso("Los gráficos de LibreOffice no se ven todavía.");
            return;
        }
        let Some(ruta) = m.hijo("image").and_then(|i| i.atr("href")).map(|s| s.trim_start_matches("./").to_string()) else {
            if m.hijo("image").is_some() {
                self.aviso("Las imágenes incrustadas en un ODS plano no se ven.");
            }
            return;
        };
        if ruta.contains("://") || h.imagenes.len() > 500 {
            return;
        }
        let emu = |k: &str| (m.atr(k).and_then(puntos).unwrap_or(0.).max(0.) * 12700.) as i64;
        let (x, y, w, alto) = (emu("x"), emu("y"), emu("width"), emu("height"));
        let ext = ruta.rsplit('.').next().unwrap_or("png").to_ascii_lowercase();
        let n = self.medios.len() + 1;
        let destino = format!("xl/media/imagen{n}.{ext}");
        self.medios.push((ruta, destino.clone()));
        let id = h.imagenes.len() + 1;
        let pic = format!(
            "<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{}\" name=\"Imagen {id}\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"rId{id}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{alto}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/>",
            id + 1
        );
        let fin = m.atr("end-cell-address").and_then(|d| formulas::leer_ref_odf(d).ok());
        let ancla = match (celda, fin) {
            (Some((f, c)), Some(r)) if r.a.col.is_some() && r.a.fila.is_some() => {
                let (fc, ff) = (r.a.col.unwrap_or_default().0, r.a.fila.unwrap_or_default().0);
                let ex = (m.atr("end-x").and_then(puntos).unwrap_or(0.).max(0.) * 12700.) as i64;
                let ey = (m.atr("end-y").and_then(puntos).unwrap_or(0.).max(0.) * 12700.) as i64;
                let cx = (x - (Self::x_columna(h, c) * 12700.) as i64).max(0);
                let cy = (y - (Self::y_fila(h, f) * 12700.) as i64).max(0);
                format!(
                    "<xdr:twoCellAnchor editAs=\"oneCell\"><xdr:from><xdr:col>{c}</xdr:col><xdr:colOff>{cx}</xdr:colOff><xdr:row>{f}</xdr:row><xdr:rowOff>{cy}</xdr:rowOff></xdr:from><xdr:to><xdr:col>{fc}</xdr:col><xdr:colOff>{ex}</xdr:colOff><xdr:row>{ff}</xdr:row><xdr:rowOff>{ey}</xdr:rowOff></xdr:to>{pic}</xdr:twoCellAnchor>"
                )
            }
            _ => format!("<xdr:absoluteAnchor><xdr:pos x=\"{x}\" y=\"{y}\"/><xdr:ext cx=\"{w}\" cy=\"{alto}\"/>{pic}</xdr:absoluteAnchor>"),
        };
        h.imagenes.push((ancla, destino));
    }

    fn x_columna(h: &Hoja, c: u32) -> f64 {
        let def = 2.258 * 72. / 2.54;
        let mut x = 0.;
        let mut hecho = 0;
        for col in &h.cols {
            if col.ini >= c {
                break;
            }
            let fin = col.fin.min(c);
            let w = if col.oculta { 0. } else { col.ancho.unwrap_or(def) };
            x += (fin - col.ini) as f64 * w;
            hecho = fin;
        }
        x + (c - hecho.min(c)) as f64 * def
    }
    fn y_fila(h: &Hoja, f: u32) -> f64 {
        let i = h.alturas.partition_point(|a| a.0 <= f);
        h.alturas.get(i.wrapping_sub(1)).map_or(0., |a| a.1)
    }

    fn nombres(&mut self, t: &Nodo, hoja: Option<usize>) {
        for n in &t.hijos {
            let Some(nombre) = n.atr("name") else { continue };
            if nombre.starts_with("Excel_BuiltIn_") || nombre.starts_with("__Anonymous") {
                continue;
            }
            let f = match &*n.nombre {
                "named-range" => n.atr("cell-range-address").map(|d| {
                    let v: Result<Vec<String>, String> = formulas::direcciones(d).into_iter().map(formulas::direccion_a_excel).collect();
                    v.map(|v| v.join(","))
                }),
                "named-expression" => n.atr("expression").map(|e| {
                    let e = if e.contains(":=") || e.starts_with('=') { e.to_string() } else { format!("of:={e}") };
                    formulas::a_excel(&e)
                }),
                _ => None,
            };
            match f {
                Some(Ok(f)) => self.nombres.push((nombre.into(), hoja, f)),
                _ => self.aviso("Algún rango con nombre no se pudo traducir."),
            }
        }
    }

    fn leer_imagenes(&mut self, q: &mut ooxml::Paquete) {
        let medios = std::mem::take(&mut self.medios);
        for (desde, a) in &medios {
            match q.parte(desde) {
                Ok(b) => self.imagenes_leidas.push((a.clone(), b)),
                Err(_) => self.aviso("Falta alguna imagen dentro del archivo."),
            }
        }
        self.medios = medios;
    }
}

// Images already read go separately so the earlier fields are not touched.
impl Ods {
    #[allow(clippy::too_many_lines)]
    fn terminar(mut self) -> Resultado {
        if self.hojas.is_empty() {
            return Err("La hoja de cálculo no tiene ninguna hoja.".into());
        }
        if self.x.xfs.is_empty() {
            self.xf("Default");
        }
        // Autofilters of the database ranges.
        for b in std::mem::take(&mut self.bases) {
            let Some(r) = b.atr("target-range-address").and_then(|d| formulas::leer_ref_odf(d).ok()) else { continue };
            let botones = b.atr("display-filter-buttons") == Some("true");
            if !botones {
                continue;
            }
            let Some(h) = r.hoja.as_ref().and_then(|n| self.hojas.iter().position(|h| &h.nombre == n)) else { continue };
            let (Some((c0, _)), Some((f0, _))) = (r.a.col, r.a.fila) else { continue };
            let p = r.b.unwrap_or(r.a);
            let (Some((c1, _)), Some((f1, _))) = (p.col, p.fila) else { continue };
            if self.hojas[h].filtro.is_some() {
                continue;
            }
            let criterios = b.hijo("filter").map(|f| filtro_xml(f, c0)).unwrap_or_default();
            self.hojas[h].filtro = Some((f0, c0, f1, c1, criterios));
        }
        let activa = self.activa.as_ref().and_then(|a| self.hojas.iter().position(|h| &h.nombre == a)).unwrap_or(0);
        let activa = if self.hojas[activa].oculta { self.hojas.iter().position(|h| !h.oculta).unwrap_or(0) } else { activa };
        if self.hojas.iter().all(|h| h.oculta) {
            self.hojas[0].oculta = false;
        }
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(self.hojas.iter().map(|h| h.datos.len() / 4).sum::<usize>() + (1 << 16))));
        let rapido = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1));
        let guardado = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mal = |e: &dyn std::fmt::Display| format!("No se pudo crear el libro: {e}");
        let poner = |z: &mut zip::ZipWriter<Cursor<Vec<u8>>>, n: &str, b: &[u8], comprimir: bool| -> Result<(), String> {
            z.start_file(n, if comprimir { rapido } else { guardado }).map_err(|e| mal(&e))?;
            z.write_all(b).map_err(|e| mal(&e))
        };
        const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
        const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        const P: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
        const T: &str = "application/vnd.openxmlformats-officedocument";

        let mut tipos = format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"vml\" ContentType=\"{T}.vmlDrawing\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"svg\" ContentType=\"image/svg+xml\"/><Default Extension=\"bmp\" ContentType=\"image/bmp\"/><Default Extension=\"wmf\" ContentType=\"image/x-wmf\"/><Default Extension=\"emf\" ContentType=\"image/x-emf\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{T}.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{T}.spreadsheetml.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"{T}.spreadsheetml.sharedStrings+xml\"/>");
        let mut libro_rels = format!("{X}<Relationships xmlns=\"{P}\">");
        let mut hojas_xml = String::new();
        let mut nombres_xml = String::new();
        let mut dibujos = 0;
        let mut notas = 0;
        let hojas = std::mem::take(&mut self.hojas);
        let nombres_hojas: Vec<String> = hojas.iter().map(|h| h.nombre.clone()).collect();
        for (i, h) in hojas.into_iter().enumerate() {
            let k = i + 1;
            tipos.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"{T}.spreadsheetml.worksheet+xml\"/>"));
            libro_rels.push_str(&format!("<Relationship Id=\"rId{k}\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>"));
            hojas_xml.push_str(&format!("<sheet name=\"{}\" sheetId=\"{k}\"{} r:id=\"rId{k}\"/>", escapado(&h.nombre), if h.oculta { " state=\"hidden\"" } else { "" }));
            let ref_hoja = |r: &str| format!("{}!{r}", formulas::Ref { hoja: Some(h.nombre.clone()), hoja2: None, a: formulas::Punto { col: None, fila: None }, b: None }.excel().trim_end_matches('!'));
            // Print range and print titles.
            let zonas: Vec<String> = h
                .zonas
                .iter()
                .filter_map(|z| formulas::leer_ref_odf(z).ok())
                .map(|mut r| {
                    r.hoja = Some(h.nombre.clone());
                    r.hoja2 = None;
                    let fija = |p: &mut formulas::Punto| {
                        p.col = p.col.map(|c| (c.0, true));
                        p.fila = p.fila.map(|f| (f.0, true));
                    };
                    fija(&mut r.a);
                    if let Some(b) = &mut r.b {
                        fija(b);
                    }
                    r.excel()
                })
                .collect();
            if !zonas.is_empty() {
                nombres_xml.push_str(&format!("<definedName name=\"_xlnm.Print_Area\" localSheetId=\"{i}\">{}</definedName>", escapado(&zonas.join(","))));
            }
            let mut titulos = vec![];
            if let Some((a, b)) = h.cabecera.0 {
                titulos.push(ref_hoja(&format!("${}:${}", a + 1, b + 1)));
            }
            if let Some((a, b)) = h.cabecera.1 {
                titulos.push(ref_hoja(&format!("${}:${}", col_letras(a), col_letras(b))));
            }
            if !titulos.is_empty() {
                nombres_xml.push_str(&format!("<definedName name=\"_xlnm.Print_Titles\" localSheetId=\"{i}\">{}</definedName>", escapado(&titulos.join(","))));
            }
            if let Some((f0, c0, f1, c1, _)) = &h.filtro {
                let mut r = String::new();
                celda(&mut r, *f0, *c0);
                r.push(':');
                celda(&mut r, *f1, *c1);
                let abs = r.split(':').map(|x| {
                    let l = x.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
                    format!("${}${}", &x[..l], &x[l..])
                });
                let abs: Vec<String> = abs.collect();
                nombres_xml.push_str(&format!("<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{i}\" hidden=\"1\">{}</definedName>", escapado(&ref_hoja(&abs.join(":")))));
            }
            let mut rels = String::new();
            let mut nrel = 0;
            let mut xml = self.cabeza_hoja(&h, i == activa);
            let cola = self.cola_hoja(&h, &mut rels, &mut nrel);
            let mut extra = String::new();
            if !h.imagenes.is_empty() {
                dibujos += 1;
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/drawing\" Target=\"../drawings/drawing{dibujos}.xml\"/>"));
                extra.push_str(&format!("<drawing r:id=\"rId{nrel}\"/>"));
                tipos.push_str(&format!("<Override PartName=\"/xl/drawings/drawing{dibujos}.xml\" ContentType=\"{T}.drawing+xml\"/>"));
                let mut d = format!("{X}<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{R}\">");
                let mut dr = format!("{X}<Relationships xmlns=\"{P}\">");
                for (j, (ancla, ruta)) in h.imagenes.iter().enumerate() {
                    d.push_str(ancla);
                    dr.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{R}/image\" Target=\"../media/{}\"/>", j + 1, ruta.rsplit('/').next().unwrap_or("")));
                }
                d.push_str("</xdr:wsDr>");
                dr.push_str("</Relationships>");
                poner(&mut z, &format!("xl/drawings/drawing{dibujos}.xml"), d.as_bytes(), true)?;
                poner(&mut z, &format!("xl/drawings/_rels/drawing{dibujos}.xml.rels"), dr.as_bytes(), true)?;
            }
            if !h.comentarios.is_empty() {
                notas += 1;
                let (c, v) = comentarios_xml(&h.comentarios);
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/comments\" Target=\"../comments{notas}.xml\"/>"));
                nrel += 1;
                rels.push_str(&format!("<Relationship Id=\"rId{nrel}\" Type=\"{R}/vmlDrawing\" Target=\"../drawings/vmlDrawing{notas}.vml\"/>"));
                extra.push_str(&format!("<legacyDrawing r:id=\"rId{nrel}\"/>"));
                tipos.push_str(&format!("<Override PartName=\"/xl/comments{notas}.xml\" ContentType=\"{T}.spreadsheetml.comments+xml\"/>"));
                poner(&mut z, &format!("xl/comments{notas}.xml"), c.as_bytes(), true)?;
                poner(&mut z, &format!("xl/drawings/vmlDrawing{notas}.vml"), v.as_bytes(), true)?;
            }
            // `sheetData` in the middle, without copying it.
            xml.push_str("<sheetData>");
            z.start_file(format!("xl/worksheets/sheet{k}.xml"), rapido).map_err(|e| mal(&e))?;
            z.write_all(xml.as_bytes()).map_err(|e| mal(&e))?;
            z.write_all(h.datos.as_bytes()).map_err(|e| mal(&e))?;
            z.write_all(format!("</sheetData>{cola}{extra}</worksheet>").as_bytes()).map_err(|e| mal(&e))?;
            if !rels.is_empty() {
                poner(&mut z, &format!("xl/worksheets/_rels/sheet{k}.xml.rels"), format!("{X}<Relationships xmlns=\"{P}\">{rels}</Relationships>").as_bytes(), true)?;
            }
        }
        for (n, hoja, f) in std::mem::take(&mut self.nombres) {
            let local = hoja.map(|h| format!(" localSheetId=\"{h}\"")).unwrap_or_default();
            nombres_xml.push_str(&format!("<definedName name=\"{}\"{local}>{}</definedName>", escapado(&n), escapado(&f)));
        }
        let _ = nombres_hojas;
        let n = self.x.xfs.len();
        libro_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{}\" Type=\"{R}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>", 100_000 + 1, 100_000 + 2));
        let _ = n;
        tipos.push_str("</Types>");
        let libro = format!(
            "{X}<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"{}><workbookPr{}/>{}<bookViews><workbookView xWindow=\"0\" yWindow=\"0\" windowWidth=\"24000\" windowHeight=\"12000\" activeTab=\"{activa}\"/></bookViews><sheets>{hojas_xml}</sheets>{}<calcPr calcId=\"191029\"/></workbook>",
            super::proteccion::NS_XLSX,
            if self.nulo_1904 { " date1904=\"1\"" } else { "" },
            self.estructura.as_deref().unwrap_or(""),
            if nombres_xml.is_empty() { String::new() } else { format!("<definedNames>{nombres_xml}</definedNames>") }
        );
        poner(&mut z, "[Content_Types].xml", tipos.as_bytes(), true)?;
        poner(&mut z, "_rels/.rels", format!("{X}<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>").as_bytes(), true)?;
        poner(&mut z, "xl/workbook.xml", libro.as_bytes(), true)?;
        poner(&mut z, "xl/_rels/workbook.xml.rels", libro_rels.as_bytes(), true)?;
        self.import_named_styles();
        poner(&mut z, "xl/styles.xml", self.estilos_xml().as_bytes(), true)?;
        let sst = format!("{X}<sst xmlns=\"{M}\" count=\"{}\" uniqueCount=\"{}\">", self.sst.usos, self.sst.mapa.len());
        z.start_file("xl/sharedStrings.xml", rapido).map_err(|e| mal(&e))?;
        z.write_all(sst.as_bytes()).map_err(|e| mal(&e))?;
        z.write_all(self.sst.xml.as_bytes()).map_err(|e| mal(&e))?;
        z.write_all(b"</sst>").map_err(|e| mal(&e))?;
        for (n, b) in std::mem::take(&mut self.imagenes_leidas) {
            // Images are already compressed.
            poner(&mut z, &n, &b, false)?;
        }
        let _ = notas;
        let bytes = z.finish().map_err(|e| mal(&e))?.into_inner();
        Ok(Convertido { bytes, avisos: self.avisos })
    }

    fn cabeza_hoja(&self, h: &Hoja, activa: bool) -> String {
        let mut o = String::with_capacity(1024);
        o.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"");
        o.push_str(super::proteccion::NS_XLSX);
        o.push('>');
        let pagina = self.pagina(h);
        let ajustar = pagina.as_ref().is_some_and(|p| p.ajustar.is_some());
        if h.color.is_some() || ajustar || h.filtradas {
            o.push_str("<sheetPr");
            if h.filtradas {
                o.push_str(" filterMode=\"1\"");
            }
            o.push('>');
            if let Some(c) = &h.color {
                o.push_str(&format!("<tabColor rgb=\"FF{c}\"/>"));
            }
            if ajustar {
                o.push_str("<pageSetUpPr fitToPage=\"1\"/>");
            }
            o.push_str("</sheetPr>");
        }
        let (f1, c1) = h.usada.unwrap_or((0, 0));
        o.push_str("<dimension ref=\"A1");
        if (f1, c1) != (0, 0) {
            o.push(':');
            celda(&mut o, f1, c1);
        }
        o.push_str("\"/>");
        let v = self.vistas.get(&h.nombre).cloned().unwrap_or_default();
        o.push_str("<sheetViews><sheetView");
        if activa {
            o.push_str(" tabSelected=\"1\"");
        }
        if v.cuadricula.or(self.cuadricula) == Some(false) {
            o.push_str(" showGridLines=\"0\"");
        }
        if h.rtl {
            o.push_str(" rightToLeft=\"1\"");
        }
        if let Some(z) = v.zoom.filter(|z| *z != 100) {
            o.push_str(&format!(" zoomScale=\"{z}\" zoomScaleNormal=\"{z}\""));
        }
        if v.fijas == (0, 0) && v.origen != (0, 0) {
            o.push_str(" topLeftCell=\"");
            celda(&mut o, v.origen.0, v.origen.1);
            o.push('"');
        }
        o.push_str(" workbookViewId=\"0\">");
        let mut panel = "";
        if v.fijas != (0, 0) {
            let (f, c) = v.fijas;
            panel = match (f > 0, c > 0) {
                (true, true) => "bottomRight",
                (true, false) => "bottomLeft",
                _ => "topRight",
            };
            o.push_str("<pane");
            if c > 0 {
                o.push_str(&format!(" xSplit=\"{c}\""));
            }
            if f > 0 {
                o.push_str(&format!(" ySplit=\"{f}\""));
            }
            o.push_str(" topLeftCell=\"");
            celda(&mut o, v.origen.0.max(f), v.origen.1.max(c));
            o.push_str(&format!("\" activePane=\"{panel}\" state=\"frozen\"/>"));
        }
        if v.fijas == (0, 0) && v.division != (0, 0) {
            let (f, c) = v.division;
            panel = match (f > 0, c > 0) {
                (true, true) => "bottomRight",
                (true, false) => "bottomLeft",
                _ => "topRight",
            };
            o.push_str("<pane");
            if c > 0 {
                o.push_str(&format!(" xSplit=\"{}\"", c * 15));
            }
            if f > 0 {
                o.push_str(&format!(" ySplit=\"{}\"", f * 15));
            }
            o.push_str(&format!(" activePane=\"{panel}\" state=\"split\"/>"));
        }
        let mut cur = String::new();
        celda(&mut cur, v.cursor.0, v.cursor.1);
        if panel.is_empty() {
            o.push_str(&format!("<selection activeCell=\"{cur}\" sqref=\"{cur}\"/>"));
        } else {
            o.push_str(&format!("<selection pane=\"{panel}\" activeCell=\"{cur}\" sqref=\"{cur}\"/>"));
        }
        o.push_str("</sheetView></sheetViews>");
        let alto = h.alto_defecto.unwrap_or(self.tamano_defecto.max(1.) * 1.28);
        o.push_str(&format!("<sheetFormatPr defaultRowHeight=\"{}\"", corto(alto)));
        if h.alto_defecto.is_some() {
            o.push_str(" customHeight=\"1\"");
        }
        o.push_str(&format!(" defaultColWidth=\"{}\"/>", corto(ancho_excel(2.258 * 72. / 2.54))));
        // Columns: consecutive runs with the same width, style and visibility are merged.
        let mut cols = String::new();
        let mut i = 0;
        while i < h.cols.len() {
            let a = &h.cols[i];
            let mut j = i;
            while j + 1 < h.cols.len() && h.cols[j + 1].ancho == a.ancho && h.cols[j + 1].oculta == a.oculta && h.cols[j + 1].xf == a.xf {
                j += 1;
            }
            let fin = h.cols[j].fin;
            if a.ancho.is_some() || a.oculta || a.xf != 0 {
                cols.push_str(&format!("<col min=\"{}\" max=\"{}\"", a.ini + 1, fin));
                let w = a.ancho.unwrap_or(2.258 * 72. / 2.54);
                cols.push_str(&format!(" width=\"{}\" customWidth=\"1\"", corto(ancho_excel(w))));
                if a.xf != 0 {
                    cols.push_str(&format!(" style=\"{}\"", a.xf));
                }
                if a.oculta {
                    cols.push_str(" hidden=\"1\"");
                }
                cols.push_str("/>");
            }
            i = j + 1;
        }
        if !cols.is_empty() {
            o.push_str("<cols>");
            o.push_str(&cols);
            o.push_str("</cols>");
        }
        o
    }

    fn cola_hoja(&mut self, h: &Hoja, rels: &mut String, nrel: &mut usize) -> String {
        let mut o = String::new();
        if h.protegida {
            o.push_str(&super::proteccion::hoja_xlsx(&h.claves, h.permisos.as_ref()));
        }
        if let Some((f0, c0, f1, c1, crit)) = &h.filtro {
            o.push_str("<autoFilter ref=\"");
            celda(&mut o, *f0, *c0);
            o.push(':');
            celda(&mut o, *f1, *c1);
            o.push('"');
            if crit.is_empty() {
                o.push_str("/>");
            } else {
                o.push('>');
                o.push_str(crit);
                o.push_str("</autoFilter>");
            }
        }
        if !h.combinadas.is_empty() {
            o.push_str(&format!("<mergeCells count=\"{}\">", h.combinadas.len()));
            for (f0, c0, f1, c1) in &h.combinadas {
                o.push_str("<mergeCell ref=\"");
                celda(&mut o, *f0, *c0);
                o.push(':');
                celda(&mut o, *f1, *c1);
                o.push_str("\"/>");
            }
            o.push_str("</mergeCells>");
        }
        if let Some(c) = &h.condicional {
            o.push_str(&self.condicional(c));
        }
        if !h.validaciones.is_empty() {
            let mut v = String::new();
            let mut n = 0;
            for (nombre, rangos) in &h.validaciones {
                let Some(x) = self.validaciones.get(nombre) else { continue };
                let mut sqref = String::new();
                for (f0, c0, f1, c1) in rangos.iter().take(5000) {
                    if !sqref.is_empty() {
                        sqref.push(' ');
                    }
                    celda(&mut sqref, *f0, *c0);
                    if (f0, c0) != (f1, c1) {
                        sqref.push(':');
                        celda(&mut sqref, *f1, *c1);
                    }
                }
                match validacion_xml(x, &sqref) {
                    Some(s) => {
                        v.push_str(&s);
                        n += 1;
                    }
                    None => self.aviso("Alguna validación de datos no se pudo traducir."),
                }
            }
            if n > 0 {
                o.push_str(&format!("<dataValidations count=\"{n}\">{v}</dataValidations>"));
            }
        }
        if !h.enlaces.is_empty() {
            o.push_str("<hyperlinks>");
            for (f, c, e) in h.enlaces.iter().take(10_000) {
                o.push_str("<hyperlink ref=\"");
                celda(&mut o, *f, *c);
                o.push('"');
                if let Some(d) = e.strip_prefix('#') {
                    // `#Hoja2.A1` or `#Hoja2!A1`.
                    let loc = formulas::direccion_a_excel(d).unwrap_or_else(|_| d.to_string());
                    o.push_str(&format!(" location=\"{}\"/>", escapado(&loc)));
                } else {
                    *nrel += 1;
                    rels.push_str(&format!(
                        "<Relationship Id=\"rId{nrel}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                        escapado(e)
                    ));
                    o.push_str(&format!(" r:id=\"rId{nrel}\"/>"));
                }
            }
            o.push_str("</hyperlinks>");
        }
        let p = self.pagina(h).unwrap_or_default();
        if p.cuadricula || p.cabeceras || p.centrar.0 || p.centrar.1 {
            o.push_str("<printOptions");
            for (si, k) in [(p.centrar.0, "horizontalCentered"), (p.centrar.1, "verticalCentered"), (p.cabeceras, "headings"), (p.cuadricula, "gridLines")] {
                if si {
                    o.push_str(&format!(" {k}=\"1\""));
                }
            }
            o.push_str("/>");
        }
        let m = p.margenes;
        o.push_str(&format!(
            "<pageMargins left=\"{}\" right=\"{}\" top=\"{}\" bottom=\"{}\" header=\"{}\" footer=\"{}\"/>",
            corto(m[0] / 72.),
            corto(m[1] / 72.),
            corto(m[2] / 72.),
            corto(m[3] / 72.),
            corto(m[4] / 72.),
            corto(m[5] / 72.)
        ));
        o.push_str("<pageSetup");
        if let Some(t) = p.papel {
            o.push_str(&format!(" paperSize=\"{t}\""));
        }
        if let Some(e) = p.escala {
            o.push_str(&format!(" scale=\"{e}\""));
        }
        if let Some((a, b)) = p.ajustar {
            o.push_str(&format!(" fitToWidth=\"{a}\" fitToHeight=\"{b}\""));
        }
        if p.orden_filas {
            o.push_str(" pageOrder=\"overThenDown\"");
        }
        o.push_str(if p.apaisado { " orientation=\"landscape\"" } else { " orientation=\"portrait\"" });
        if let Some(n) = p.primera {
            o.push_str(&format!(" firstPageNumber=\"{n}\" useFirstPageNumber=\"1\""));
        }
        o.push_str("/>");
        if !p.cabecera.is_empty() || !p.pie.is_empty() {
            o.push_str("<headerFooter>");
            if !p.cabecera.is_empty() {
                o.push_str(&format!("<oddHeader>{}</oddHeader>", escapado(&p.cabecera)));
            }
            if !p.pie.is_empty() {
                o.push_str(&format!("<oddFooter>{}</oddFooter>", escapado(&p.pie)));
            }
            o.push_str("</headerFooter>");
        }
        for (n, v, max) in [("rowBreaks", &h.saltos.0, MAX_COLS - 1), ("colBreaks", &h.saltos.1, MAX_FILAS - 1)] {
            if !v.is_empty() {
                let v = &v[..v.len().min(1026)];
                o.push_str(&format!("<{n} count=\"{0}\" manualBreakCount=\"{0}\">", v.len()));
                for i in v {
                    o.push_str(&format!("<brk id=\"{i}\" max=\"{max}\" man=\"1\"/>"));
                }
                o.push_str(&format!("</{n}>"));
            }
        }
        o
    }

    fn pagina(&self, h: &Hoja) -> Option<Pagina> {
        let maestra = self.maestras.get(h.maestra.as_deref().unwrap_or("Default"))?;
        let mut p = Pagina::default();
        let disposicion = maestra.atr("page-layout-name").and_then(|n| {
            let k = format!("page-layout/{n}");
            self.auto_estilos.get(&k).or_else(|| self.comunes.get(&k)).or_else(|| self.auto.get(&k))
        });
        let mut alto_cab = (0., 0.);
        if let Some(d) = disposicion {
            if let Some(x) = d.hijo("page-layout-properties") {
                let pt = |k: &str| x.atr(k).and_then(puntos);
                for (i, k) in ["margin-left", "margin-right", "margin-top", "margin-bottom"].iter().enumerate() {
                    if let Some(v) = pt(k).filter(|v| *v >= 0. && *v < 720.) {
                        p.margenes[i] = v;
                    }
                }
                if let (Some(w), Some(a)) = (pt("page-width"), pt("page-height")) {
                    let (w, a) = (w.min(a) / 72. * 25.4, w.max(a) / 72. * 25.4);
                    let cerca = |x: f64, y: f64| (w - x).abs() < 3. && (a - y).abs() < 3.;
                    p.papel = [(210., 297., 9), (215.9, 279.4, 1), (215.9, 355.6, 5), (297., 420., 8), (148., 210., 11), (182., 257., 13), (176., 250., 70)]
                        .iter()
                        .find(|t| cerca(t.0, t.1))
                        .map(|t| t.2);
                }
                p.apaisado = x.atr("print-orientation") == Some("landscape");
                if let Some(e) = x.atr("scale-to").and_then(|s| s.trim_end_matches('%').parse::<f64>().ok()) {
                    p.escala = Some((e.round() as u32).clamp(10, 400));
                }
                let n = |k: &str| x.num::<u32>(k);
                if n("scale-to-X").is_some() || n("scale-to-Y").is_some() {
                    p.ajustar = Some((n("scale-to-X").unwrap_or(0), n("scale-to-Y").unwrap_or(0)));
                } else if let Some(k) = n("scale-to-pages") {
                    p.ajustar = Some((k, k));
                }
                let imprimir = x.atr("print").unwrap_or("");
                p.cuadricula = imprimir.split_whitespace().any(|s| s == "grid");
                p.cabeceras = imprimir.split_whitespace().any(|s| s == "headers");
                p.centrar = match x.atr("table-centering") {
                    Some("horizontal") => (true, false),
                    Some("vertical") => (false, true),
                    Some("both") => (true, true),
                    _ => (false, false),
                };
                p.orden_filas = x.atr("print-page-order") == Some("ltr");
                p.primera = x.num::<u32>("first-page-number");
            }
            let altura = |k: &str| {
                d.hijo(k).and_then(|s| s.hijo("header-footer-properties")).map(|x| {
                    x.atr("min-height").and_then(puntos).unwrap_or(0.) + x.atr("margin-bottom").or(x.atr("margin-top")).and_then(puntos).unwrap_or(0.)
                })
            };
            alto_cab = (altura("header-style").unwrap_or(0.), altura("footer-style").unwrap_or(0.));
        }
        let visible = |k: &str| maestra.hijo(k).filter(|c| c.atr("display") != Some("false"));
        if let Some(c) = visible("header") {
            p.cabecera = cabecera(c);
        }
        if let Some(c) = visible("footer") {
            p.pie = cabecera(c);
        }
        // In Excel the top margin reaches the body; in ODF, the header.
        p.margenes[4] = p.margenes[2];
        p.margenes[5] = p.margenes[3];
        if !p.cabecera.is_empty() {
            p.margenes[2] += alto_cab.0;
        }
        if !p.pie.is_empty() {
            p.margenes[3] += alto_cab.1;
        }
        Some(p)
    }

    fn condicional(&mut self, n: &Nodo) -> String {
        let mut o = String::new();
        let mut prioridad = 1;
        for f in n.todos("conditional-format") {
            let Some(rangos) = f.atr("target-range-address") else { continue };
            let sqref: Vec<String> = formulas::direcciones(rangos)
                .into_iter()
                .filter_map(|r| formulas::leer_ref_odf(r).ok())
                .map(|mut r| {
                    r.hoja = None;
                    r.hoja2 = None;
                    r.excel().replace('$', "")
                })
                .collect();
            if sqref.is_empty() {
                continue;
            }
            let primera = sqref[0].split(':').next().unwrap_or("A1").to_string();
            let mut reglas = String::new();
            for c in &f.hijos {
                let mut r = String::new();
                match &*c.nombre {
                    "condition" => {
                        let Some(v) = c.atr("value") else { continue };
                        let dxf = c.atr("apply-style-name").map(|s| self.dxf(s));
                        let dxf = dxf.map(|d| format!(" dxfId=\"{d}\"")).unwrap_or_default();
                        match condicion_xml(v, &primera) {
                            Some((atr, dentro)) => r = format!("<cfRule{atr}{dxf} priority=\"{prioridad}\">{dentro}</cfRule>"),
                            None => self.aviso("Algún formato condicional no se pudo traducir."),
                        }
                    }
                    "date-is" => {
                        let dxf = c.atr("style").map(|s| self.dxf(s)).map(|d| format!(" dxfId=\"{d}\"")).unwrap_or_default();
                        let p = match c.atr("date") {
                            Some("today") => "today",
                            Some("yesterday") => "yesterday",
                            Some("tomorrow") => "tomorrow",
                            Some("last-7-days") => "last7Days",
                            Some("this-week") => "thisWeek",
                            Some("last-week") => "lastWeek",
                            Some("next-week") => "nextWeek",
                            Some("this-month") => "thisMonth",
                            Some("last-month") => "lastMonth",
                            Some("next-month") => "nextMonth",
                            _ => {
                                self.aviso("Algún formato condicional por fechas no se pudo traducir.");
                                continue;
                            }
                        };
                        r = format!("<cfRule type=\"timePeriod\"{dxf} priority=\"{prioridad}\" timePeriod=\"{p}\"/>");
                    }
                    "color-scale" => {
                        let (mut cfvo, mut colores) = (String::new(), String::new());
                        for e in c.todos("color-scale-entry") {
                            cfvo.push_str(&umbral(e));
                            colores.push_str(&format!("<color rgb=\"FF{}\"/>", e.atr("color").and_then(color_hex).unwrap_or_else(|| "000000".into())));
                        }
                        r = format!("<cfRule type=\"colorScale\" priority=\"{prioridad}\"><colorScale>{cfvo}{colores}</colorScale></cfRule>");
                    }
                    "data-bar" => {
                        let cfvo: String = c.todos("formatting-entry").map(umbral).collect();
                        let col = c.atr("positive-color").and_then(color_hex).unwrap_or_else(|| "638EC6".into());
                        r = format!("<cfRule type=\"dataBar\" priority=\"{prioridad}\"><dataBar>{cfvo}<color rgb=\"FF{col}\"/></dataBar></cfRule>");
                    }
                    "icon-set" => {
                        let tipo = c.atr("icon-set-type").unwrap_or("3Arrows");
                        let cfvo: String = c.todos("formatting-entry").map(umbral).collect();
                        r = format!("<cfRule type=\"iconSet\" priority=\"{prioridad}\"><iconSet iconSet=\"{}\">{cfvo}</iconSet></cfRule>", escapado(tipo));
                    }
                    _ => {}
                }
                if !r.is_empty() {
                    reglas.push_str(&r);
                    prioridad += 1;
                }
            }
            if !reglas.is_empty() {
                o.push_str(&format!("<conditionalFormatting sqref=\"{}\">{reglas}</conditionalFormatting>", sqref.join(" ")));
            }
        }
        o
    }

    fn estilos_xml(&self) -> String {
        let x = &self.x;
        let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
        if !x.formatos.is_empty() {
            o.push_str(&format!("<numFmts count=\"{}\">", x.formatos.len()));
            for (id, c) in &x.formatos {
                o.push_str(&format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", escapado(c)));
            }
            o.push_str("</numFmts>");
        }
        let lista = |o: &mut String, n: &str, v: &[String]| {
            o.push_str(&format!("<{n} count=\"{}\">", v.len()));
            v.iter().for_each(|s| o.push_str(s));
            o.push_str(&format!("</{n}>"));
        };
        lista(&mut o, "fonts", &x.fuentes);
        lista(&mut o, "fills", &x.rellenos);
        lista(&mut o, "borders", &x.bordes);
        o.push_str(&self.cell_style_xfs_xml());
        lista(&mut o, "cellXfs", &x.xfs);
        o.push_str(&self.cell_styles_xml());
        lista(&mut o, "dxfs", &x.dxfs);
        o.push_str("</styleSheet>");
        o
    }
}

struct Pagina {
    /// left, right, top, bottom, header, footer; in points.
    margenes: [f64; 6],
    papel: Option<u32>,
    apaisado: bool,
    escala: Option<u32>,
    ajustar: Option<(u32, u32)>,
    cuadricula: bool,
    cabeceras: bool,
    centrar: (bool, bool),
    orden_filas: bool,
    primera: Option<u32>,
    cabecera: String,
    pie: String,
}
impl Default for Pagina {
    /// LibreOffice's margins when the document has no page layout.
    fn default() -> Self {
        Pagina {
            margenes: [56.7, 56.7, 56.7, 56.7, 21.3, 21.3],
            papel: None,
            apaisado: false,
            escala: None,
            ajustar: None,
            cuadricula: false,
            cabeceras: false,
            centrar: (false, false),
            orden_filas: false,
            primera: None,
            cabecera: String::new(),
            pie: String::new(),
        }
    }
}

/// Excel column width (in 7 px characters) for a width in points.
fn ancho_excel(pt: f64) -> f64 {
    (pt * 96. / 72. / 7.).clamp(0., 255.)
}

/// ODF header or footer to Excel codes (`&L…&C…&R…`).
fn cabecera(c: &Nodo) -> String {
    let region = |n: &Nodo| {
        let mut o = String::new();
        for (i, p) in n.todos("p").enumerate() {
            if i > 0 {
                o.push('\n');
            }
            campos(p, &mut o);
        }
        o
    };
    let (izq, cen, der) = (c.hijo("region-left"), c.hijo("region-center"), c.hijo("region-right"));
    let mut o = String::new();
    if izq.is_none() && cen.is_none() && der.is_none() {
        let t = region(c);
        if !t.is_empty() {
            o.push_str("&C");
            o.push_str(&t);
        }
        return o;
    }
    for (k, r) in [("&L", izq), ("&C", cen), ("&R", der)] {
        if let Some(t) = r.map(region).filter(|t| !t.is_empty()) {
            o.push_str(k);
            o.push_str(&t);
        }
    }
    o
}
fn campos(n: &Nodo, o: &mut String) {
    for h in &n.hijos {
        match &*h.nombre {
            "#" => o.push_str(&h.texto.replace('&', "&&")),
            "sheet-name" => o.push_str("&A"),
            "page-number" => o.push_str("&P"),
            "page-count" => o.push_str("&N"),
            "date" => o.push_str("&D"),
            "time" => o.push_str("&T"),
            "title" | "file-name" => o.push_str("&F"),
            "s" => o.extend(std::iter::repeat_n(' ', h.num::<usize>("c").unwrap_or(1).min(100))),
            "tab" => o.push(' '),
            _ => campos(h, o),
        }
    }
}

fn umbral(e: &Nodo) -> String {
    let v = e.atr("value").unwrap_or("0");
    let t = match e.atr("type") {
        Some("minimum" | "auto-minimum") => return "<cfvo type=\"min\"/>".into(),
        Some("maximum" | "auto-maximum") => return "<cfvo type=\"max\"/>".into(),
        Some("percentile") => "percentile",
        Some("percent") => "percent",
        Some("formula") => "formula",
        _ => "num",
    };
    let v = if t == "formula" { formulas::a_excel(&format!("of:={v}")).unwrap_or_else(|_| "0".into()) } else { v.to_string() };
    format!("<cfvo type=\"{t}\" val=\"{}\"/>", escapado(&v))
}

/// Splits on top-level commas (outside parentheses, quotes and brackets).
fn argumentos(s: &str) -> Vec<String> {
    let mut v = vec![];
    let (mut p, mut q, mut c, mut a) = (0i32, false, false, String::new());
    for ch in s.chars() {
        match ch {
            '"' => q = !q,
            '[' if !q => c = true,
            ']' if !q => c = false,
            '(' if !q && !c => p += 1,
            ')' if !q && !c => p -= 1,
            ',' if !q && !c && p == 0 => {
                v.push(std::mem::take(&mut a));
                continue;
            }
            _ => {}
        }
        a.push(ch);
    }
    v.push(a);
    v
}

fn fx(s: &str) -> Option<String> {
    formulas::a_excel(&format!("of:={}", s.trim())).ok()
}

/// `calcext:condition` condition to `cfRule` attributes and content.
fn condicion_xml(v: &str, primera: &str) -> Option<(String, String)> {
    let v = v.trim();
    let f = |x: &str| fx(x).map(|f| format!("<formula>{}</formula>", escapado(&f)));
    let dentro = |n: &str| v.strip_prefix(n).and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')'));
    for (op, nombre) in [("<=", "lessThanOrEqual"), (">=", "greaterThanOrEqual"), ("!=", "notEqual"), ("<", "lessThan"), (">", "greaterThan"), ("=", "equal")] {
        if let Some(r) = v.strip_prefix(op) {
            return Some((format!(" type=\"cellIs\" operator=\"{nombre}\""), f(r)?));
        }
    }
    for (n, op) in [("between", "between"), ("not-between", "notBetween")] {
        if let Some(r) = dentro(n) {
            let a = argumentos(r);
            if a.len() == 2 {
                return Some((format!(" type=\"cellIs\" operator=\"{op}\""), format!("{}{}", f(&a[0])?, f(&a[1])?)));
            }
        }
    }
    if let Some(r) = dentro("formula-is") {
        return Some((" type=\"expression\"".into(), f(r)?));
    }
    let texto = |n: &str, tipo: &str, op: &str, plantilla: &str| -> Option<(String, String)> {
        let r = dentro(n)?;
        let t = r.trim().trim_matches('"').replace("\"\"", "\"");
        let lit = format!("\"{}\"", t.replace('"', "\"\""));
        let formula = plantilla.replace("{t}", &lit).replace("{c}", primera).replace("{n}", &t.chars().count().to_string());
        Some((format!(" type=\"{tipo}\" operator=\"{op}\" text=\"{}\"", escapado(&t)), format!("<formula>{}</formula>", escapado(&formula))))
    };
    if let Some(x) = texto("contains-text", "containsText", "containsText", "NOT(ISERROR(SEARCH({t},{c})))")
        .or_else(|| texto("not-contains-text", "notContainsText", "notContains", "ISERROR(SEARCH({t},{c}))"))
        .or_else(|| texto("begins-with", "beginsWith", "beginsWith", "LEFT({c},{n})={t}"))
        .or_else(|| texto("ends-with", "endsWith", "endsWith", "RIGHT({c},{n})={t}"))
    {
        return Some(x);
    }
    let simple = |t: &str, extra: &str| Some((format!(" type=\"{t}\"{extra}"), String::new()));
    match v {
        "duplicate" => return simple("duplicateValues", ""),
        "unique" => return simple("uniqueValues", ""),
        "above-average" => return simple("aboveAverage", ""),
        "below-average" => return simple("aboveAverage", " aboveAverage=\"0\""),
        "above-equal-average" => return simple("aboveAverage", " equalAverage=\"1\""),
        "below-equal-average" => return simple("aboveAverage", " aboveAverage=\"0\" equalAverage=\"1\""),
        "error" => return Some((" type=\"containsErrors\"".into(), format!("<formula>ISERROR({primera})</formula>"))),
        "no-error" => return Some((" type=\"notContainsErrors\"".into(), format!("<formula>NOT(ISERROR({primera}))</formula>"))),
        _ => {}
    }
    for (n, extra) in [("top-elements", ""), ("bottom-elements", " bottom=\"1\""), ("top-percent", " percent=\"1\""), ("bottom-percent", " bottom=\"1\" percent=\"1\"")] {
        if let Some(r) = dentro(n) {
            let k: u32 = r.trim().parse().ok()?;
            return simple("top10", &format!("{extra} rank=\"{k}\""));
        }
    }
    None
}

/// `table:filter` of a database range to `autoFilter` columns.
///
/// The filter is a tree of `filter-and` and `filter-or`; Excel has AND across columns and, in
/// one column, a list of values, two conditions joined by AND or OR, or the top N. The tree
/// is flattened to OR of ANDs: what every branch has is ANDed, and if the branches differ by
/// one condition each on the same column, that column is an OR.
fn filtro_xml(f: &Nodo, c0: u32) -> String {
    let _ = c0;
    let ramas = ramas(f, 0);
    let clave = |c: &Nodo| ["operator", "value", "data-type"].iter().map(|k| c.atr(k).unwrap_or("")).collect::<Vec<_>>().join("\u{1}") + &c.todos("filter-set-item").filter_map(|i| i.atr("value")).collect::<Vec<_>>().join("\u{1}");
    // What each branch has of each column, and the different ones per column.
    let mut cols: Vec<u32> = ramas.iter().flatten().filter_map(|c| c.num::<u32>("field-number")).collect();
    cols.sort_unstable();
    cols.dedup();
    let partes: Vec<Vec<(Vec<String>, Vec<&Nodo>)>> = cols
        .iter()
        .map(|k| {
            let mut v: Vec<(Vec<String>, Vec<&Nodo>)> = vec![];
            for r in &ramas {
                let cs: Vec<&Nodo> = r.iter().copied().filter(|c| c.num::<u32>("field-number") == Some(*k)).collect();
                let mut ks: Vec<String> = cs.iter().map(|c| clave(c)).collect();
                ks.sort();
                if !v.iter().any(|x| x.0 == ks) {
                    v.push((ks, cs));
                }
            }
            v
        })
        .collect();
    // The tree is AND across columns when the branches are every combination of them.
    let producto = partes.iter().try_fold(1usize, |n, p| n.checked_mul(p.len()));
    let mut por_col: Vec<(u32, bool, Vec<&Nodo>)> = vec![];
    for (k, p) in cols.iter().zip(&partes) {
        match p.as_slice() {
            [una] => por_col.push((*k, true, una.1.clone())),
            v if producto == Some(ramas.len()) && v.iter().all(|x| x.1.len() == 1) => por_col.push((*k, false, v.iter().map(|x| x.1[0]).collect())),
            // Not something Excel can say: all its conditions ANDed, as before.
            v => {
                let mut todas: Vec<&Nodo> = vec![];
                for c in v.iter().flat_map(|x| x.1.iter().copied()) {
                    if !todas.iter().any(|x| clave(x) == clave(c)) {
                        todas.push(c);
                    }
                }
                por_col.push((*k, true, todas));
            }
        }
    }
    let mut o = String::new();
    for (k, y, cs) in por_col {
        let op = cs[0].atr("operator").unwrap_or("=");
        let conjunto: Vec<&str> = cs[0].todos("filter-set-item").filter_map(|i| i.atr("value")).collect();
        let vacio = |c: &&Nodo| c.atr("operator") == Some("empty");
        // A list of values: a set, or equal conditions joined by OR.
        let lista = !conjunto.is_empty() || (cs.len() > 1 && !y && cs.iter().all(|c| matches!(c.atr("operator").unwrap_or("="), "=" | "empty") && !c.atr("value").unwrap_or("").contains(['*', '?'])));
        if op == "=" && lista || (cs.len() > 1 && !y && cs.iter().any(vacio) && lista) {
            let mut vals: Vec<&str> = conjunto;
            if vals.is_empty() {
                vals = cs.iter().filter(|c| !vacio(c)).filter_map(|c| c.atr("value")).collect();
            }
            let blanco = if cs.iter().any(vacio) || vals.contains(&"") { " blank=\"1\"" } else { "" };
            o.push_str(&format!("<filterColumn colId=\"{k}\"><filters{blanco}>"));
            for v in vals {
                if v.is_empty() {
                    continue;
                }
                o.push_str(&format!("<filter val=\"{}\"/>", escapado(v)));
            }
            o.push_str("</filters></filterColumn>");
            continue;
        }
        if cs.len() == 1 {
            let n = cs[0].atr("value").and_then(|v| v.trim().parse::<f64>().ok()).filter(|n| *n > 0.);
            let top = match op.to_ascii_lowercase().as_str() {
                "top values" => Some(""),
                "bottom values" => Some(" top=\"0\""),
                "top percent" => Some(" percent=\"1\""),
                "bottom percent" => Some(" top=\"0\" percent=\"1\""),
                _ => None,
            };
            if let (Some(t), Some(n)) = (top, n) {
                o.push_str(&format!("<filterColumn colId=\"{k}\"><top10{t} val=\"{n}\"/></filterColumn>"));
                continue;
            }
        }
        let mut cf = String::new();
        for c in cs.iter().take(2) {
            let v = c.atr("value").unwrap_or("");
            let (op, val) = match c.atr("operator").unwrap_or("=") {
                "=" => ("equal", v.to_string()),
                "!=" => ("notEqual", v.to_string()),
                "<" => ("lessThan", v.to_string()),
                ">" => ("greaterThan", v.to_string()),
                "<=" => ("lessThanOrEqual", v.to_string()),
                ">=" => ("greaterThanOrEqual", v.to_string()),
                // ODF's names, and the short ones older versions of this program wrote.
                "contains" => ("equal", format!("*{v}*")),
                "does-not-contain" | "!contains" => ("notEqual", format!("*{v}*")),
                "begins-with" | "begins" => ("equal", format!("{v}*")),
                "does-not-begin-with" | "!begins" => ("notEqual", format!("{v}*")),
                "ends-with" | "ends" => ("equal", format!("*{v}")),
                "does-not-end-with" | "!ends" => ("notEqual", format!("*{v}")),
                "empty" => ("equal", String::new()),
                "!empty" => ("notEqual", String::new()),
                _ => continue,
            };
            cf.push_str(&format!("<customFilter operator=\"{op}\" val=\"{}\"/>", escapado(&val)));
        }
        if !cf.is_empty() {
            let y = if cs.len() > 1 && y { " and=\"1\"" } else { "" };
            o.push_str(&format!("<filterColumn colId=\"{k}\"><customFilters{y}>{cf}</customFilters></filterColumn>"));
        }
    }
    o
}

/// A filter tree as OR of ANDs of conditions. Bounded: past 64 branches, it stops expanding.
fn ramas(n: &Nodo, prof: u32) -> Vec<Vec<&Nodo>> {
    const MAX: usize = 64;
    if n.es("filter-condition") {
        return vec![vec![n]];
    }
    if prof > 16 {
        return vec![];
    }
    let hijos = n.hijos.iter().filter(|h| h.es("filter-condition") || h.es("filter-and") || h.es("filter-or"));
    if n.es("filter-or") {
        let mut v: Vec<Vec<&Nodo>> = hijos.flat_map(|h| ramas(h, prof + 1)).collect();
        v.truncate(MAX);
        return v;
    }
    // `filter` and `filter-and`.
    let mut v: Vec<Vec<&Nodo>> = vec![vec![]];
    for h in hijos {
        let r = ramas(h, prof + 1);
        if r.is_empty() {
            continue;
        }
        v = v.iter().flat_map(|a| r.iter().map(move |b| a.iter().chain(b).copied().collect())).take(MAX).collect();
    }
    v
}

/// ODF validation to `dataValidation`.
fn validacion_xml(v: &Nodo, sqref: &str) -> Option<String> {
    let cond = v.atr("condition")?;
    let cond = cond.split_once(':').filter(|(p, _)| !p.contains('(')).map_or(cond, |x| x.1);
    let partes: Vec<&str> = cond.split(" and ").map(|s| s.trim()).collect();
    let (mut tipo, mut op, mut f1, mut f2) = ("", "", None, None);
    let dentro = |s: &str, n: &str| s.strip_prefix(n).and_then(|r| r.strip_prefix('(')).and_then(|r| r.strip_suffix(')')).map(String::from);
    for p in &partes {
        if let Some(l) = dentro(p, "cell-content-is-in-list") {
            tipo = "list";
            let args = argumentos(&l.replace(';', ","));
            let todas_cadenas = args.iter().all(|a| a.trim().starts_with('"') && a.trim().ends_with('"'));
            if todas_cadenas {
                let v: Vec<String> = args.iter().map(|a| a.trim().trim_matches('"').replace("\"\"", "\"")).collect();
                f1 = Some(format!("\"{}\"", v.join(",")));
            } else {
                f1 = Some(fx(&l)?);
            }
        } else if p.starts_with("cell-content-is-whole-number") {
            tipo = "whole";
        } else if p.starts_with("cell-content-is-decimal-number") {
            tipo = "decimal";
        } else if p.starts_with("cell-content-is-date") {
            tipo = "date";
        } else if p.starts_with("cell-content-is-time") {
            tipo = "time";
        } else if let Some(r) = dentro(p, "is-true-formula") {
            tipo = "custom";
            f1 = Some(fx(&r)?);
        } else {
            let (base, largo) = match p.strip_prefix("cell-content-text-length") {
                Some(r) => (r, true),
                None => (p.strip_prefix("cell-content").unwrap_or(p), false),
            };
            if largo {
                tipo = "textLength";
            }
            let base = base.trim_start_matches("()");
            if let Some(r) = dentro(base, "-is-between").or_else(|| dentro(base, "-is-not-between")) {
                op = if base.starts_with("-is-not") { "notBetween" } else { "between" };
                let a = argumentos(&r.replace(';', ","));
                f1 = Some(fx(a.first()?)?);
                f2 = Some(fx(a.get(1)?)?);
            } else {
                for (s, n) in [("<=", "lessThanOrEqual"), (">=", "greaterThanOrEqual"), ("!=", "notEqual"), ("<", "lessThan"), (">", "greaterThan"), ("=", "equal")] {
                    if let Some(r) = base.strip_prefix(s) {
                        op = n;
                        f1 = Some(fx(r)?);
                        break;
                    }
                }
            }
        }
    }
    if tipo.is_empty() {
        return None;
    }
    let mut o = format!("<dataValidation type=\"{tipo}\"");
    if !op.is_empty() && tipo != "list" && tipo != "custom" {
        o.push_str(&format!(" operator=\"{op}\""));
    }
    if v.atr("allow-empty-cell") != Some("false") {
        o.push_str(" allowBlank=\"1\"");
    }
    if v.atr("display-list") == Some("none") {
        o.push_str(" showDropDown=\"1\"");
    }
    if let Some(a) = v.hijo("help-message") {
        if a.atr("display") == Some("true") {
            o.push_str(" showInputMessage=\"1\"");
        }
        if let Some(t) = a.atr("title") {
            o.push_str(&format!(" promptTitle=\"{}\"", escapado(t)));
        }
        let t = parrafos(a);
        if !t.is_empty() {
            o.push_str(&format!(" prompt=\"{}\"", escapado(&t)));
        }
    }
    if let Some(e) = v.hijo("error-message") {
        if e.atr("display") == Some("true") {
            o.push_str(" showErrorMessage=\"1\"");
        }
        match e.atr("message-type") {
            Some("warning") => o.push_str(" errorStyle=\"warning\""),
            Some("information") => o.push_str(" errorStyle=\"information\""),
            _ => {}
        }
        if let Some(t) = e.atr("title") {
            o.push_str(&format!(" errorTitle=\"{}\"", escapado(t)));
        }
        let t = parrafos(e);
        if !t.is_empty() {
            o.push_str(&format!(" error=\"{}\"", escapado(&t)));
        }
    }
    o.push_str(&format!(" sqref=\"{sqref}\">"));
    if let Some(f) = f1 {
        o.push_str(&format!("<formula1>{}</formula1>", escapado(&f)));
    }
    if let Some(f) = f2 {
        o.push_str(&format!("<formula2>{}</formula2>", escapado(&f)));
    }
    o.push_str("</dataValidation>");
    Some(o)
}

/// Comments and their VML drawing (Excel does not show comments without it).
fn comentarios_xml(v: &[(u32, u32, String, String, bool)]) -> (String, String) {
    let mut autores: Vec<&str> = vec![];
    let mut lista = String::new();
    let mut vml = String::from("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>");
    for (i, (f, c, autor, texto, visible)) in v.iter().enumerate() {
        let a = match autores.iter().position(|x| x == autor) {
            Some(a) => a,
            None => {
                autores.push(autor);
                autores.len() - 1
            }
        };
        let mut r = String::new();
        celda(&mut r, *f, *c);
        lista.push_str(&format!("<comment ref=\"{r}\" authorId=\"{a}\"><text><t xml:space=\"preserve\">{}</t></text></comment>", escapado(texto)));
        vml.push_str(&format!(
            "<v:shape id=\"_x0000_s{}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:108pt;height:59.25pt;z-index:{};visibility:{}\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:AutoFill>False</x:AutoFill><x:Row>{f}</x:Row><x:Column>{c}</x:Column>{}</x:ClientData></v:shape>",
            1025 + i,
            i + 1,
            if *visible { "visible" } else { "hidden" },
            if *visible { "<x:Visible/>" } else { "" }
        ));
    }
    vml.push_str("</xml>");
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors>");
    for a in autores {
        o.push_str(&format!("<author>{}</author>", escapado(a)));
    }
    o.push_str(&format!("</authors><commentList>{lista}</commentList></comments>"));
    (o, vml)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn fechas_y_horas() {
        assert_eq!(serie_fecha("2024-03-15", false), Some(45366.));
        assert_eq!(serie_fecha("1899-12-30T12:00:00", false), Some(0.5));
        assert_eq!(serie_fecha("1904-01-02", true), Some(1.));
        assert_eq!(serie_hora("PT12H00M00S"), Some(0.5));
        assert_eq!(serie_hora("PT36H"), Some(1.5));
        assert_eq!(serie_hora("-PT6H"), Some(-0.25));
        assert!(serie_hora("12:00").is_none());
    }
    #[test]
    fn bordes() {
        assert_eq!(borde("0.06pt solid #000000"), Some(("thin", Some("000000".into()))));
        assert_eq!(borde("2.5pt dashed #ff0000").map(|b| b.0), Some("mediumDashed"));
        assert_eq!(borde("none"), None);
    }
}

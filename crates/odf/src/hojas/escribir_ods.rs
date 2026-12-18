//! XLSX to ODS.
//!
//! Each sheet is read as a stream; what comes after `sheetData` (merged cells, links, conditional
//! formatting, validations…) is read first as a small tree, because in ODF it goes inside the cells.
use super::numeros::Clase;
use super::{civil, col_letras, corto, esc, escapado, formulas, numeros, push_num};
use crate::{Convertido, Resultado};
use ooxml::formato::Formato;
use ooxml::tema::{tintar, Color, Tema};
use ooxml::xml::{Ev, Lector, Nodo};
use ooxml::Paquete;
use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Write};

mod cell_styles;

const MAX_COLS: u32 = 16_384;
const MAX_FILAS: u32 = 1_048_576;
const MAX_AVISOS: usize = 40;

const PALETA: [Color; 64] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF,
    0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366,
    0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00, 0x00FFFF, 0x800080, 0x800000, 0x008080,
    0x0000FF, 0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99, 0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00,
    0xFF9900, 0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366, 0x333399, 0x333333,
];

pub fn convertir(b: &[u8]) -> Resultado {
    let mut q = Paquete::de_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let mut x = Xlsx::default();
    x.leer(&mut q).map_err(|e| e.to_string())?;
    x.escribir()
}

#[derive(Default, Clone)]
struct Fuente {
    nombre: Option<String>,
    tam: Option<f64>,
    negrita: bool,
    cursiva: bool,
    subrayado: Option<&'static str>,
    tachado: bool,
    color: Option<Color>,
    posicion: Option<&'static str>,
}

/// What is needed from each `xf`.
#[derive(Default, Clone)]
struct Xf {
    formato: u32,
    fuente: usize,
    relleno: usize,
    borde: usize,
    alin: Option<Nodo>,
    prot: Option<Nodo>,
    /// Its named style (`xfId`).
    estilo: u32,
}

#[derive(Default)]
struct Xlsx {
    /// Attributes of `office:spreadsheet` when the structure is protected.
    estructura: Option<String>,
    /// Named cell styles.
    named: cell_styles::NamedStyles,
    tema: Tema,
    paleta: Vec<Color>,
    f1904: bool,
    formatos: HashMap<u32, String>,
    fuentes: Vec<Fuente>,
    rellenos: Vec<Option<Color>>,
    bordes: Vec<Nodo>,
    xfs: Vec<Xf>,
    dxfs: Vec<Nodo>,
    /// Cell styles already written: `xf` index → whether it was used.
    usados: Vec<bool>,
    /// Kind and format of each `xf`, computed when it is used.
    clases: Vec<Option<(Clase, Option<Formato>, String)>>,
    textos: Vec<String>,
    /// Rich texts: index → runs (text, text style).
    ricos: HashMap<u32, Vec<(String, Option<String>)>>,
    estilos_texto: HashMap<String, String>,
    auto: String,
    estilos_col: HashMap<String, String>,
    estilos_fila: HashMap<String, String>,
    /// Height and whether it is fixed, of each row style written.
    filas_def: HashMap<String, (Option<f64>, bool)>,
    estilos_tabla: HashMap<String, String>,
    datos_escritos: HashMap<u32, String>,
    paginas: Vec<(String, String)>,
    tablas: String,
    validaciones: String,
    nval: usize,
    nombres: String,
    bases: String,
    vistas: String,
    activa: String,
    hojas: Vec<String>,
    imagenes: Vec<(String, Vec<u8>)>,
    avisos: Vec<String>,
    dxf_usados: Vec<usize>,
}

fn color_de(n: &Nodo, tema: &Tema, paleta: &[Color]) -> Option<Color> {
    let t = n.num::<f64>("tint").unwrap_or(0.);
    if let Some(h) = n.atr("rgb").and_then(ooxml::tema::hex) {
        return Some(tintar(h, t));
    }
    if let Some(i) = n.num::<usize>("theme") {
        return tema.por_indice(i, t);
    }
    match n.num::<usize>("indexed") {
        Some(64) | None => None,
        Some(i) => paleta.get(i).copied(),
    }
}

fn hex(c: Color) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}

fn cm(pt: f64) -> String {
    format!("{}cm", corto(pt / 72. * 2.54))
}

/// Text of a cell as ODF paragraphs, with consecutive spaces and tabs.
fn parrafos(o: &mut String, t: &str, enlace: Option<&str>) {
    for linea in t.split('\n') {
        o.push_str("<text:p>");
        if let Some(e) = enlace {
            o.push_str("<text:a xlink:href=\"");
            esc(o, e);
            o.push_str("\" xlink:type=\"simple\">");
        }
        texto_odf(o, linea.trim_end_matches('\r'));
        if enlace.is_some() {
            o.push_str("</text:a>");
        }
        o.push_str("</text:p>");
    }
}
fn texto_odf(o: &mut String, t: &str) {
    let mut espacios = 0;
    let mut previo_espacio = true;
    let vaciar = |o: &mut String, n: &mut usize| {
        if *n > 0 {
            if *n == 1 {
                o.push_str("<text:s/>");
            } else {
                o.push_str(&format!("<text:s text:c=\"{n}\"/>"));
            }
            *n = 0;
        }
    };
    for ch in t.chars() {
        match ch {
            ' ' if previo_espacio => espacios += 1,
            ' ' => {
                o.push(' ');
                previo_espacio = true;
            }
            '\t' => {
                vaciar(o, &mut espacios);
                o.push_str("<text:tab/>");
                previo_espacio = true;
            }
            _ => {
                vaciar(o, &mut espacios);
                let mut b = [0u8; 4];
                esc(o, ch.encode_utf8(&mut b));
                previo_espacio = false;
            }
        }
    }
    vaciar(o, &mut espacios);
}

/// ODF sheet name quoted if needed, for addresses such as `Hoja.A1`.
fn hoja_dir(h: &str) -> String {
    if h.chars().all(|c| c.is_alphanumeric() || c == '_') && !h.starts_with(|c: char| c.is_ascii_digit()) {
        h.into()
    } else {
        format!("'{}'", h.replace('\'', "''"))
    }
}
fn dir(h: &str, f: u32, c: u32) -> String {
    format!("{}.{}{}", hoja_dir(h), col_letras(c), f + 1)
}
fn dir_rango(h: &str, r: &(u32, u32, u32, u32)) -> String {
    let a = dir(h, r.0, r.1);
    if (r.0, r.1) == (r.2, r.3) {
        a
    } else {
        format!("{a}:{}", dir(h, r.2, r.3))
    }
}

fn rango(s: &str) -> Option<(u32, u32, u32, u32)> {
    let s = s.rsplit('!').next()?.replace('$', "");
    let (a, b) = s.split_once(':').unwrap_or((&s, &s));
    let p = |x: &str| -> Option<(u32, u32)> {
        let l = x.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
        let c = super::col_numero(&x[..l]);
        let f = x[l..].parse::<u32>().ok().filter(|f| *f >= 1 && *f <= MAX_FILAS).map(|f| f - 1);
        match (c, f) {
            (Some(c), Some(f)) => Some((f, c)),
            (Some(c), None) if l == x.len() => Some((u32::MAX, c)),
            (None, Some(f)) if l == 0 => Some((f, u32::MAX)),
            _ => None,
        }
    };
    let (a, b) = (p(a)?, p(b)?);
    // Whole columns or rows.
    let f0 = if a.0 == u32::MAX { 0 } else { a.0 };
    let f1 = if b.0 == u32::MAX { MAX_FILAS - 1 } else { b.0 };
    let c0 = if a.1 == u32::MAX { 0 } else { a.1 };
    let c1 = if b.1 == u32::MAX { MAX_COLS - 1 } else { b.1 };
    Some((f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1)))
}

/// Column of an `A1` reference without building strings (it is the `r` attribute of each cell).
fn col_de_ref(b: &[u8]) -> Option<u32> {
    let mut c = 0u32;
    let mut n = 0;
    for &x in b {
        match x {
            b'A'..=b'Z' => c = c * 26 + (x - b'A' + 1) as u32,
            b'a'..=b'z' => c = c * 26 + (x - b'a' + 1) as u32,
            b'$' => continue,
            _ => break,
        }
        n += 1;
        if n > 3 {
            return None;
        }
    }
    (n > 0 && c <= MAX_COLS).then(|| c - 1)
}

/// Position of an `A1` reference (without `$`).
fn pos(s: &str) -> Option<(u32, u32)> {
    let r = rango(s)?;
    Some((r.0, r.1))
}

/// Decorations of a sheet that in ODF go inside the cells.
#[derive(Default)]
struct Deco {
    combinadas: Vec<(u32, u32, u32, u32)>,
    /// (range, validation name)
    validaciones: Vec<((u32, u32, u32, u32), String)>,
    comentarios: BTreeMap<(u32, u32), (String, String)>,
    enlaces: HashMap<(u32, u32), String>,
    titulos: Option<(u32, u32)>,
    /// Rows and columns that start a page by hand.
    saltos: (std::collections::BTreeSet<u32>, std::collections::BTreeSet<u32>),
}

/// State while a sheet is being written.
struct Escritura<'a> {
    d: &'a Deco,
    /// Merged ranges and validations active in the current row (indices).
    comb: Vec<usize>,
    vals: Vec<usize>,
    sig_comb: usize,
    sig_val: usize,
    orden_comb: Vec<usize>,
    orden_val: Vec<usize>,
    /// Row style (custom format) for the gaps.
    estilo_fila: Option<usize>,
    titulos_abiertos: bool,
    filtro: Option<(u32, u32)>,
    /// Columns with their own style: (start, end excluded).
    cols_estilo: Vec<(u32, u32)>,
}

/// A cell read from Excel's XML.
#[derive(Default)]
struct C {
    col: u32,
    s: usize,
    /// Type: `s` shared, `i` inline, `r` text result, `b`, `e`, `d` or `n` number.
    t: u8,
    v: String,
    f: Option<String>,
    matriz: Option<(u32, u32)>,
    rico: Option<Nodo>,
}

impl Xlsx {
    fn aviso(&mut self, s: &str) {
        if self.avisos.len() < MAX_AVISOS && !self.avisos.iter().any(|a| a == s) {
            self.avisos.push(s.into());
        }
    }

    fn color(&self, n: &Nodo) -> Option<Color> {
        color_de(n, &self.tema, &self.paleta)
    }

    fn leer(&mut self, q: &mut Paquete) -> Result<(), ooxml::Error> {
        let parte = q.principal()?;
        let w = q.xml(&parte)?;
        if !w.es("workbook") {
            return Err(ooxml::Error::Danado("no es un libro de Excel".into()));
        }
        let rels = q.relaciones(&parte);
        self.tema = q.tema(&rels);
        self.paleta = PALETA.to_vec();
        self.f1904 = w.hijo("workbookPr").is_some_and(|p| matches!(p.atr("date1904"), Some("1" | "true")));
        if let Some(p) = w.hijo("workbookProtection").filter(|p| matches!(p.atr("lockStructure"), Some("1" | "true"))) {
            let (k, perdida) = super::proteccion::claves_odf(p, true);
            if perdida {
                self.aviso("Una contraseña de protección de Excel no se puede guardar en ODS: la estructura del libro queda protegida sin contraseña.");
            }
            self.estructura = Some(format!(" table:structure-protected=\"true\"{k}"));
        }
        if let Some(r) = rels.values().find(|r| r.tipo == "styles") {
            if let Ok(n) = q.xml(&r.destino) {
                self.estilos(&n);
            }
        }
        if self.xfs.is_empty() {
            self.xfs.push(Xf::default());
        }
        if self.fuentes.is_empty() {
            self.fuentes.push(Fuente { nombre: Some("Calibri".into()), tam: Some(11.), ..Default::default() });
        }
        self.usados = vec![false; self.xfs.len()];
        self.clases = vec![None; self.xfs.len()];
        if let Some(r) = rels.values().find(|r| r.tipo == "sharedStrings") {
            let d = r.destino.clone();
            q.con_parte(&d, |r| self.textos_compartidos(r))?;
        }
        let hojas: Vec<(String, bool, Option<String>)> = w
            .hijo("sheets")
            .iter()
            .flat_map(|s| s.todos("sheet"))
            .map(|s| (s.atr("name").unwrap_or("Hoja").to_string(), s.atr("state").is_some_and(|e| e != "visible"), s.rel("id").and_then(|i| rels.get(i)).map(|r| r.destino.clone())))
            .collect();
        if hojas.is_empty() {
            return Err(ooxml::Error::Danado("el libro no tiene hojas".into()));
        }
        self.hojas = hojas.iter().map(|h| h.0.clone()).collect();
        let activa = w.ruta(&["bookViews", "workbookView"]).and_then(|v| v.num::<usize>("activeTab")).unwrap_or(0);
        self.activa = self.hojas.get(activa).cloned().unwrap_or_else(|| self.hojas[0].clone());
        // Names: print ranges and print titles per sheet, the rest to `named-expressions`.
        let mut zonas: HashMap<usize, String> = HashMap::new();
        let mut titulos: HashMap<usize, String> = HashMap::new();
        let mut locales: HashMap<usize, String> = HashMap::new();
        for d in w.hijo("definedNames").iter().flat_map(|d| d.todos("definedName")) {
            let (Some(n), f) = (d.atr("name"), d.texto.trim()) else { continue };
            let local = d.num::<usize>("localSheetId").filter(|i| *i < self.hojas.len());
            match n {
                "_xlnm.Print_Area" => {
                    if let Some(i) = local {
                        zonas.insert(i, f.to_string());
                    }
                    continue;
                }
                "_xlnm.Print_Titles" => {
                    if let Some(i) = local {
                        titulos.insert(i, f.to_string());
                    }
                    continue;
                }
                _ if n.starts_with("_xlnm.") || n.starts_with("_xlfn.") => continue,
                _ => {}
            }
            let base = format!("${}.$A$1", hoja_dir(&self.hojas[local.unwrap_or(0)]));
            let x = match formulas::direccion_a_odf(f) {
                Some(r) => format!("<table:named-range table:name=\"{}\" table:base-cell-address=\"{}\" table:cell-range-address=\"{}\"/>", escapado(n), escapado(&base), escapado(&r)),
                None => match formulas::a_odf(f, 0, 0) {
                    Ok(e) => format!("<table:named-expression table:name=\"{}\" table:base-cell-address=\"{}\" table:expression=\"{}\"/>", escapado(n), escapado(&base), escapado(&e)),
                    Err(_) => {
                        self.aviso("Algún nombre definido no se pudo traducir.");
                        continue;
                    }
                },
            };
            match local {
                Some(i) => locales.entry(i).or_default().push_str(&x),
                None => self.nombres.push_str(&x),
            }
        }
        let rels_dir = |p: &str| p.rsplit_once('/').map_or(String::new(), |x| x.0.to_string());
        for (i, (nombre, oculta, ruta)) in hojas.iter().enumerate() {
            let Some(ruta) = ruta else {
                self.aviso("Las hojas de gráfico y de macros no se guardan en ODS.");
                continue;
            };
            let _ = rels_dir;
            let b = q.parte(ruta)?;
            let rels_h = q.relaciones(ruta);
            self.hoja(q, i, nombre, *oculta, &b, &rels_h, zonas.get(&i), titulos.get(&i), locales.get(&i).map(|s| s.as_str()).unwrap_or(""))?;
        }
        Ok(())
    }

    fn estilos(&mut self, n: &Nodo) {
        if let Some(c) = n.ruta(&["colors", "indexedColors"]) {
            let v: Vec<Color> = c.todos("rgbColor").filter_map(|x| x.atr("rgb").and_then(ooxml::tema::hex)).collect();
            if !v.is_empty() {
                self.paleta = v;
            }
        }
        for f in n.hijo("numFmts").iter().flat_map(|x| x.todos("numFmt")) {
            if let (Some(i), Some(c)) = (f.num::<u32>("numFmtId"), f.atr("formatCode")) {
                self.formatos.insert(i, c.to_string());
            }
        }
        for f in n.hijo("fonts").iter().flat_map(|x| x.todos("font")) {
            self.fuentes.push(self.fuente(f));
        }
        for f in n.hijo("fills").iter().flat_map(|x| x.todos("fill")) {
            let c = f.hijo("patternFill").and_then(|p| {
                if matches!(p.atr("patternType"), None | Some("none")) {
                    return None;
                }
                p.hijo("fgColor").and_then(|c| self.color(c)).or_else(|| p.hijo("bgColor").and_then(|c| self.color(c)))
            });
            let c = c.or_else(|| f.hijo("gradientFill").and_then(|g| g.buscar("color")).and_then(|c| self.color(c)));
            self.rellenos.push(c);
        }
        for b in n.hijo("borders").iter().flat_map(|x| x.todos("border")) {
            self.bordes.push(b.clone());
        }
        for x in n.hijo("cellXfs").iter().flat_map(|x| x.todos("xf")) {
            self.xfs.push(Xf {
                formato: x.num("numFmtId").unwrap_or(0),
                fuente: x.num("fontId").unwrap_or(0),
                relleno: x.num("fillId").unwrap_or(0),
                borde: x.num("borderId").unwrap_or(0),
                alin: x.hijo("alignment").cloned(),
                prot: x.hijo("protection").cloned(),
                estilo: x.num("xfId").unwrap_or(0),
            });
        }
        self.read_cell_styles(n);
        self.dxfs = n.hijo("dxfs").iter().flat_map(|x| x.todos("dxf")).cloned().collect();
    }

    fn fuente(&self, f: &Nodo) -> Fuente {
        let on = |k: &str| f.hijo(k).is_some_and(|x| x.activo());
        Fuente {
            nombre: f.hijo("name").or(f.hijo("rFont")).and_then(|x| x.atr("val")).map(String::from),
            tam: f.hijo("sz").and_then(|x| x.num("val")),
            negrita: on("b"),
            cursiva: on("i"),
            subrayado: f.hijo("u").filter(|u| u.atr("val") != Some("none")).map(|u| if u.atr("val").is_some_and(|v| v.starts_with("double")) { "double" } else { "single" }),
            tachado: on("strike"),
            color: f.hijo("color").and_then(|c| self.color(c)),
            posicion: f.hijo("vertAlign").and_then(|v| v.atr("val")).and_then(|v| match v {
                "superscript" => Some("super 58%"),
                "subscript" => Some("sub 58%"),
                _ => None,
            }),
        }
    }

    fn texto_props(f: &Fuente, base: Option<&Fuente>) -> String {
        let mut o = String::new();
        let distinto = |a: bool, b: Option<bool>| b != Some(a);
        if let Some(n) = &f.nombre {
            if base.and_then(|b| b.nombre.as_ref()) != Some(n) {
                o.push_str(&format!(" style:font-name=\"{}\" fo:font-family=\"{}\"", escapado(n), escapado(&format!("'{n}'"))));
            }
        }
        if let Some(t) = f.tam {
            if base.and_then(|b| b.tam) != Some(t) {
                o.push_str(&format!(" fo:font-size=\"{}pt\"", corto(t)));
            }
        }
        if distinto(f.negrita, base.map(|b| b.negrita)) {
            let v = if f.negrita { "bold" } else { "normal" };
            o.push_str(&format!(" fo:font-weight=\"{v}\" style:font-weight-asian=\"{v}\" style:font-weight-complex=\"{v}\""));
        }
        if distinto(f.cursiva, base.map(|b| b.cursiva)) {
            let v = if f.cursiva { "italic" } else { "normal" };
            o.push_str(&format!(" fo:font-style=\"{v}\" style:font-style-asian=\"{v}\" style:font-style-complex=\"{v}\""));
        }
        if f.subrayado != base.and_then(|b| b.subrayado) || base.is_none() && f.subrayado.is_some() {
            match f.subrayado {
                Some(t) => o.push_str(&format!(
                    " style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"{}",
                    if t == "double" { " style:text-underline-type=\"double\"" } else { "" }
                )),
                None => o.push_str(" style:text-underline-style=\"none\""),
            }
        }
        if distinto(f.tachado, base.map(|b| b.tachado)) {
            o.push_str(if f.tachado { " style:text-line-through-style=\"solid\" style:text-line-through-type=\"single\"" } else { " style:text-line-through-style=\"none\"" });
        }
        if let Some(c) = f.color {
            if base.and_then(|b| b.color) != Some(c) {
                o.push_str(&format!(" fo:color=\"{}\"", hex(c)));
            }
        }
        if let Some(p) = f.posicion {
            o.push_str(&format!(" style:text-position=\"{p}\""));
        }
        o
    }

    fn textos_compartidos(&mut self, r: &mut dyn std::io::Read) -> Result<(), ooxml::Error> {
        let mut l = Lector::nuevo(r)?;
        loop {
            match l.sig()? {
                Ev::Abre if l.nombre() == b"si" => {
                    let n = l.nodo()?;
                    let i = self.textos.len() as u32;
                    let (t, rico) = self.si(&n);
                    self.textos.push(t);
                    if let Some(r) = rico {
                        self.ricos.insert(i, r);
                    }
                    if self.textos.len() > 20_000_000 {
                        return Err(ooxml::Error::Grande);
                    }
                }
                Ev::Fin => return Ok(()),
                _ => {}
            }
        }
    }

    /// Text of an `si` or `is`, and its formatted runs if it has any.
    fn si(&mut self, n: &Nodo) -> (String, Option<Vec<(String, Option<String>)>>) {
        let mut t = String::new();
        let mut tramos = vec![];
        let mut formato = false;
        for h in &n.hijos {
            match &*h.nombre {
                "t" => {
                    t.push_str(&h.texto);
                    tramos.push((h.texto.clone(), None));
                }
                "r" => {
                    let x = h.hijo("t").map(|x| x.texto.clone()).unwrap_or_default();
                    t.push_str(&x);
                    let estilo = h.hijo("rPr").map(|p| {
                        formato = true;
                        let f = self.fuente(p);
                        self.estilo_texto(&f)
                    });
                    tramos.push((x, estilo.flatten()));
                }
                _ => {}
            }
        }
        (t, formato.then_some(tramos))
    }

    fn estilo_texto(&mut self, f: &Fuente) -> Option<String> {
        let p = Self::texto_props(f, None);
        if p.is_empty() {
            return None;
        }
        let n = self.estilos_texto.len() + 1;
        let nombre = self.estilos_texto.entry(p.clone()).or_insert_with(|| format!("T{n}")).clone();
        if self.estilos_texto.len() == n {
            self.auto.push_str(&format!("<style:style style:name=\"{nombre}\" style:family=\"text\"><style:text-properties{p}/></style:style>"));
        }
        Some(nombre)
    }

    /// Format code of an `xf`.
    fn codigo(&self, id: u32) -> Option<String> {
        self.formatos.get(&id).cloned().or_else(|| ooxml::formato::integrado(id).map(String::from)).filter(|c| !c.eq_ignore_ascii_case("general"))
    }

    fn clase(&mut self, s: usize) -> (Clase, bool) {
        let s = s.min(self.xfs.len() - 1);
        if self.clases[s].is_none() {
            let codigo = self.codigo(self.xfs[s].formato);
            let c = codigo.as_deref().map_or(Clase::Numero, numeros::clase);
            let f = codigo.as_deref().map(Formato::analizar);
            self.clases[s] = Some((c, f, codigo.unwrap_or_default()));
        }
        let x = self.clases[s].as_ref().map(|x| (x.0, x.1.is_some())).unwrap_or((Clase::Numero, false));
        x
    }

    fn mostrar(&self, s: usize, v: f64) -> String {
        match self.clases.get(s).and_then(|x| x.as_ref()).and_then(|x| x.1.as_ref()) {
            Some(f) => f.numero(v, self.f1904).texto,
            None => ooxml::formato::general(v, 11),
        }
    }

    /// Automatic style of a cell (`ce{s}`); `None` for style 0, which is the "Default".
    fn estilo_celda(&mut self, s: usize) -> Option<usize> {
        if s == 0 || s >= self.xfs.len() {
            return None;
        }
        self.usados[s] = true;
        Some(s)
    }

    /// Cell properties of an `xf` (or of a `dxf`), as ODF XML.
    fn props_celda(&self, relleno: Option<Color>, borde: Option<&Nodo>, alin: Option<&Nodo>, prot: Option<&Nodo>) -> (String, String) {
        let mut c = String::new();
        if let Some(col) = relleno {
            c.push_str(&format!(" fo:background-color=\"{}\"", hex(col)));
        }
        if let Some(b) = borde {
            let lado = |k: &str| -> Option<String> {
                let x = b.hijo(k)?;
                let e = x.atr("style")?;
                let color = x.hijo("color").and_then(|c| self.color(c)).unwrap_or(0);
                let (w, estilo) = match e {
                    "hair" => ("0.26pt", "solid"),
                    "thin" => ("0.74pt", "solid"),
                    "medium" => ("1.75pt", "solid"),
                    "thick" => ("2.5pt", "solid"),
                    "double" => ("2.5pt", "double"),
                    "dotted" => ("0.74pt", "dotted"),
                    "dashed" => ("0.74pt", "dashed"),
                    "dashDot" | "slantDashDot" => ("0.74pt", "dash-dot"),
                    "dashDotDot" => ("0.74pt", "dash-dot-dot"),
                    "mediumDashed" => ("1.75pt", "dashed"),
                    "mediumDashDot" => ("1.75pt", "dash-dot"),
                    "mediumDashDotDot" => ("1.75pt", "dash-dot-dot"),
                    _ => return None,
                };
                Some(format!("{w} {estilo} {}", hex(color)))
            };
            let (l, r, t, bb) = (lado("left"), lado("right"), lado("top"), lado("bottom"));
            if l.is_some() && l == r && l == t && l == bb {
                c.push_str(&format!(" fo:border=\"{}\"", l.unwrap_or_default()));
            } else {
                for (k, v) in [("left", l), ("right", r), ("top", t), ("bottom", bb)] {
                    if let Some(v) = v {
                        c.push_str(&format!(" fo:border-{k}=\"{v}\""));
                    }
                }
            }
            if let Some(d) = lado("diagonal") {
                if b.atr("diagonalDown").is_some_and(|v| v == "1" || v == "true") {
                    c.push_str(&format!(" style:diagonal-tl-br=\"{d}\""));
                }
                if b.atr("diagonalUp").is_some_and(|v| v == "1" || v == "true") {
                    c.push_str(&format!(" style:diagonal-bl-tr=\"{d}\""));
                }
            }
        }
        let mut p = String::new();
        if let Some(a) = alin {
            let h = a.atr("horizontal").unwrap_or("general");
            let al = match h {
                "left" => Some("start"),
                "center" | "centerContinuous" => Some("center"),
                "right" => Some("end"),
                "justify" | "distributed" | "fill" => Some("justify"),
                _ => None,
            };
            if let Some(x) = al {
                c.push_str(" style:text-align-source=\"fix\" style:repeat-content=\"false\"");
                p.push_str(&format!(" fo:text-align=\"{x}\""));
            }
            if let Some(i) = a.num::<f64>("indent").filter(|i| *i > 0.) {
                p.push_str(&format!(" fo:margin-left=\"{}pt\"", corto(i * 10.)));
            }
            match a.atr("vertical") {
                Some("top") => c.push_str(" style:vertical-align=\"top\""),
                Some("center") => c.push_str(" style:vertical-align=\"middle\""),
                Some("bottom") => c.push_str(" style:vertical-align=\"bottom\""),
                Some("justify" | "distributed") => c.push_str(" style:vertical-align=\"justify\""),
                _ => {}
            }
            if a.atr("wrapText").is_some_and(|v| v == "1" || v == "true") {
                c.push_str(" fo:wrap-option=\"wrap\"");
            }
            if a.atr("shrinkToFit").is_some_and(|v| v == "1" || v == "true") {
                c.push_str(" style:shrink-to-fit=\"true\"");
            }
            match a.num::<u32>("textRotation") {
                Some(255) => c.push_str(" style:direction=\"ttb\""),
                Some(r @ 1..=90) => c.push_str(&format!(" style:rotation-angle=\"{r}\"")),
                Some(r @ 91..=180) => c.push_str(&format!(" style:rotation-angle=\"{}\"", 360 - (r - 90))),
                _ => {}
            }
        }
        if let Some(x) = prot {
            let bloq = !matches!(x.atr("locked"), Some("0" | "false"));
            let oculta = matches!(x.atr("hidden"), Some("1" | "true"));
            match (bloq, oculta) {
                (false, false) => c.push_str(" style:cell-protect=\"none\""),
                (true, true) => c.push_str(" style:cell-protect=\"protected formula-hidden\""),
                (false, true) => c.push_str(" style:cell-protect=\"formula-hidden\""),
                _ => {}
            }
        }
        (c, p)
    }

    /// Data style for an Excel code; returns its name.
    fn estilo_datos(&mut self, id: u32) -> Option<String> {
        if let Some(n) = self.datos_escritos.get(&id) {
            return Some(n.clone());
        }
        let c = self.codigo(id)?;
        let n = format!("N{id}");
        let x = numeros::a_odf(&n, &c)?;
        self.auto.push_str(&x);
        self.datos_escritos.insert(id, n.clone());
        Some(n)
    }

    fn estilos_celda_xml(&mut self) -> String {
        let mut o = String::new();
        let base = self.fuentes.first().cloned();
        for i in 1..self.xfs.len() {
            if !self.usados[i] {
                continue;
            }
            let x = self.xfs[i].clone();
            let datos = self.estilo_datos(x.formato);
            o.push_str(&format!("<style:style style:name=\"ce{i}\" style:family=\"table-cell\" style:parent-style-name=\"{}\"", self.parent_style(&x)));
            if let Some(d) = datos {
                o.push_str(&format!(" style:data-style-name=\"{d}\""));
            }
            o.push('>');
            let relleno = self.rellenos.get(x.relleno).copied().flatten();
            let (c, p) = self.props_celda(relleno, self.bordes.get(x.borde), x.alin.as_ref(), x.prot.as_ref());
            if !c.is_empty() {
                o.push_str(&format!("<style:table-cell-properties{c}/>"));
            }
            if !p.is_empty() {
                o.push_str(&format!("<style:paragraph-properties{p}/>"));
            }
            let f = self.fuentes.get(x.fuente).cloned().unwrap_or_default();
            let t = Self::texto_props(&f, base.as_ref());
            if !t.is_empty() {
                o.push_str(&format!("<style:text-properties{t}/>"));
            }
            o.push_str("</style:style>");
        }
        o
    }

    fn estilo_col(&mut self, ancho_pt: f64, salto: bool) -> String {
        let k = cm(ancho_pt);
        let n = self.estilos_col.len() + 1;
        let e = self.estilos_col.entry(format!("{k}{salto}")).or_insert_with(|| format!("co{n}")).clone();
        if self.estilos_col.len() == n {
            let b = if salto { "page" } else { "auto" };
            self.auto.push_str(&format!("<style:style style:name=\"{e}\" style:family=\"table-column\"><style:table-column-properties fo:break-before=\"{b}\" style:column-width=\"{k}\"/></style:style>"));
        }
        e
    }

    fn estilo_fila(&mut self, alto_pt: f64, fijo: bool) -> String {
        self.estilo_fila_con(Some(alto_pt), fijo, false)
    }
    /// Without a height, the row keeps the default one: only the page break is said.
    fn estilo_fila_con(&mut self, alto_pt: Option<f64>, fijo: bool, salto: bool) -> String {
        let k = format!("{}{}{}", alto_pt.map(cm).unwrap_or_default(), fijo, salto);
        let n = self.estilos_fila.len() + 1;
        let e = self.estilos_fila.entry(k).or_insert_with(|| format!("ro{n}")).clone();
        if self.estilos_fila.len() == n {
            let alto = alto_pt.map(|a| format!(" style:row-height=\"{}\"", cm(a))).unwrap_or_default();
            self.auto.push_str(&format!(
                "<style:style style:name=\"{e}\" style:family=\"table-row\"><style:table-row-properties{alto} fo:break-before=\"{}\" style:use-optimal-row-height=\"{}\"/></style:style>",
                if salto { "page" } else { "auto" },
                !fijo
            ));
            self.filas_def.insert(e.clone(), (alto_pt, fijo));
        }
        e
    }
    /// The same row style, starting a page.
    fn estilo_salto(&mut self, base: Option<&str>) -> String {
        let (alto, fijo) = base.and_then(|b| self.filas_def.get(b).copied()).unwrap_or((None, false));
        self.estilo_fila_con(alto, fijo, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn hoja(&mut self, q: &mut Paquete, indice: usize, nombre: &str, oculta: bool, b: &[u8], rels: &ooxml::Relaciones, zona: Option<&String>, titulos: Option<&String>, locales: &str) -> Result<(), ooxml::Error> {
        // `sheetData` separately; the rest, as a tree.
        let (ini, fin) = buscar_datos(b);
        let mut resto = Vec::with_capacity(b.len() - (fin - ini));
        resto.extend_from_slice(&b[..ini]);
        resto.extend_from_slice(&b[fin..]);
        let w = Nodo::leer(&resto)?;
        drop(resto);
        let mut d = Deco::default();
        for m in w.hijo("mergeCells").iter().flat_map(|m| m.todos("mergeCell")).take(100_000) {
            if let Some(r) = m.atr("ref").and_then(rango) {
                if (r.0, r.1) != (r.2, r.3) {
                    d.combinadas.push(r);
                }
            }
        }
        for h in w.hijo("hyperlinks").iter().flat_map(|m| m.todos("hyperlink")).take(10_000) {
            let Some(p) = h.atr("ref").and_then(pos) else { continue };
            let fuera = h.rel("id").and_then(|i| rels.get(i)).map(|r| r.destino.clone());
            let destino = match (fuera, h.atr("location")) {
                (Some(u), _) => u,
                (None, Some(l)) => format!("#{}", formulas::direccion_a_odf(l).map(|x| x.trim_start_matches('$').replace(":.", ":")).unwrap_or_else(|| l.to_string())),
                _ => continue,
            };
            d.enlaces.insert(p, destino);
        }
        // Comments.
        for r in rels.values().filter(|r| r.tipo == "comments") {
            let Ok(n) = q.xml(&r.destino) else { continue };
            let autores: Vec<String> = n.hijo("authors").iter().flat_map(|a| a.todos("author")).map(|a| a.texto.clone()).collect();
            for c in n.hijo("commentList").iter().flat_map(|l| l.todos("comment")).take(100_000) {
                let Some(p) = c.atr("ref").and_then(pos) else { continue };
                let mut t = String::new();
                c.recorrer(&mut |x| {
                    if x.es("t") {
                        t.push_str(&x.texto);
                    }
                });
                let autor = c.num::<usize>("authorId").and_then(|i| autores.get(i)).cloned().unwrap_or_default();
                d.comentarios.insert(p, (autor, t));
            }
        }
        if rels.values().any(|r| r.tipo == "threadedComment") {
            self.aviso("Los hilos de comentarios se guardan como notas simples.");
        }
        if rels.values().any(|r| r.tipo == "pivotTable") {
            self.aviso("Las tablas dinámicas se guardan como datos normales.");
        }
        if rels.values().any(|r| r.tipo == "table") {
            self.aviso("Las tablas de Excel se guardan como rangos normales.");
        }
        // Validations (including those in `extLst`, which Excel uses for lists from another sheet).
        let mut vals: Vec<(Nodo, String, Option<String>, Option<String>)> = vec![];
        for v in w.hijo("dataValidations").iter().flat_map(|x| x.todos("dataValidation")) {
            let f1 = v.hijo("formula1").map(|f| f.texto.clone());
            let f2 = v.hijo("formula2").map(|f| f.texto.clone());
            vals.push((v.clone(), v.atr("sqref").unwrap_or("").to_string(), f1, f2));
        }
        if let Some(e) = w.hijo("extLst") {
            e.recorrer(&mut |x| {
                if x.es("dataValidation") {
                    let f = |k: &str| x.hijo(k).and_then(|f| f.hijo("f")).map(|f| f.texto.clone());
                    let sq = x.hijo("sqref").map(|s| s.texto.clone()).unwrap_or_default();
                    vals.push((x.clone(), sq, f("formula1"), f("formula2")));
                }
            });
        }
        for (v, sq, f1, f2) in vals {
            let rangos: Vec<_> = sq.split_whitespace().filter_map(rango).collect();
            if rangos.is_empty() {
                continue;
            }
            match self.validacion(&v, nombre, rangos[0], f1.as_deref(), f2.as_deref()) {
                Some(n) => {
                    for r in rangos {
                        d.validaciones.push((r, n.clone()));
                    }
                }
                None => self.aviso("Alguna validación de datos no se pudo traducir."),
            }
        }
        if let Some(t) = titulos {
            for p in t.split(',') {
                if let Some(r) = rango(p) {
                    if r.1 == 0 && r.3 == MAX_COLS - 1 {
                        d.titulos = Some((r.0, r.2));
                    }
                }
            }
        }
        for (n, v) in [("rowBreaks", &mut d.saltos.0), ("colBreaks", &mut d.saltos.1)] {
            let tope = if n == "rowBreaks" { MAX_FILAS } else { MAX_COLS };
            v.extend(w.hijo(n).iter().flat_map(|b| b.todos("brk")).filter(|b| matches!(b.atr("man"), Some("1" | "true"))).filter_map(|b| b.num::<u32>("id")).filter(|i| *i > 0 && *i < tope).take(2000));
        }
        let filtro = w.hijo("autoFilter").and_then(|a| Some((a, a.atr("ref").and_then(rango)?)));
        if let Some((a, r)) = &filtro {
            self.bases.push_str(&base_datos(indice, nombre, *r, a));
        }

        // Table header: style, print range, columns.
        let pr = w.hijo("sheetPr");
        let color = pr.and_then(|p| p.hijo("tabColor")).and_then(|c| self.color(c));
        let vista = w.ruta(&["sheetViews", "sheetView"]);
        let rtl = vista.is_some_and(|v| v.atr("rightToLeft").is_some_and(|x| x == "1" || x == "true"));
        let maestra = self.pagina(&w, nombre);
        let kt = format!("{oculta}{color:?}{rtl}{maestra}");
        let n = self.estilos_tabla.len() + 1;
        let ta = self.estilos_tabla.entry(kt).or_insert_with(|| format!("ta{n}")).clone();
        if self.estilos_tabla.len() == n {
            self.auto.push_str(&format!(
                "<style:style style:name=\"{ta}\" style:family=\"table\" style:master-page-name=\"{maestra}\"><style:table-properties table:display=\"{}\" style:writing-mode=\"{}\"{}/></style:style>",
                !oculta,
                if rtl { "rl-tb" } else { "lr-tb" },
                color.map(|c| format!(" tableooo:tab-color=\"{}\"", hex(c))).unwrap_or_default()
            ));
        }
        self.vista(nombre, vista);
        let mut t = String::with_capacity(b.len() / 2);
        t.push_str(&format!("<table:table table:name=\"{}\" table:style-name=\"{ta}\"", escapado(nombre)));
        let proteccion = w.hijo("sheetProtection").filter(|p| matches!(p.atr("sheet"), Some("1" | "true")));
        if let Some(p) = proteccion {
            t.push_str(" table:protected=\"true\"");
            let (k, perdida) = super::proteccion::claves_odf(p, false);
            t.push_str(&k);
            if perdida {
                self.aviso("Una contraseña de protección de Excel no se puede guardar en ODS: la hoja queda protegida sin contraseña.");
            }
        }
        if let Some(z) = zona {
            let v: Vec<String> = z.split(',').filter_map(rango).map(|r| dir_rango(nombre, &r)).collect();
            if !v.is_empty() {
                t.push_str(&format!(" table:print-ranges=\"{}\"", escapado(&v.join(" "))));
            }
        }
        t.push('>');
        if let Some(p) = proteccion {
            t.push_str(&super::proteccion::permisos_odf(p));
        }
        // Images.
        let formato = w.hijo("sheetFormatPr");
        let alto_def = formato.and_then(|f| f.num::<f64>("defaultRowHeight")).filter(|h| *h > 0. && *h < 410.).unwrap_or(15.);
        let ancho_def = formato
            .and_then(|f| f.num::<f64>("defaultColWidth"))
            .map(|w| w * 7.)
            .or_else(|| formato.and_then(|f| f.num::<f64>("baseColWidth")).map(|b| ((b * 7. + 5.) / 8.).ceil() * 8.))
            .unwrap_or(64.)
            * 0.75;
        let mut cols: Vec<(u32, u32, f64, bool, usize)> = vec![];
        for c in w.hijo("cols").iter().flat_map(|c| c.todos("col")) {
            let (Some(a), Some(z)) = (c.num::<u32>("min"), c.num::<u32>("max")) else { continue };
            if a == 0 || z < a || a > MAX_COLS {
                continue;
            }
            let ancho = c.num::<f64>("width").filter(|w| w.is_finite() && *w >= 0.).map_or(ancho_def, |w| w * 7. * 0.75);
            cols.push((a - 1, z.min(MAX_COLS), ancho, c.atr("hidden").is_some_and(|h| h == "1" || h == "true"), c.num("style").unwrap_or(0)));
        }
        cols.sort_by_key(|c| c.0);
        if let Some(dib) = w.hijo("drawing").and_then(|x| x.rel("id")).and_then(|i| rels.get(i)) {
            let ruta = dib.destino.clone();
            let shapes = self.dibujo(q, &ruta, &cols, ancho_def, alto_def);
            if !shapes.is_empty() {
                t.push_str(&format!("<table:shapes>{shapes}</table:shapes>"));
            }
        }
        // Columns, with the column header if it is a print-titles range.
        let mut col = 0;
        let def = ancho_def;
        let titulos_c = titulos.and_then(|t| t.split(',').filter_map(rango).find(|r| r.0 == 0 && r.2 == MAX_FILAS - 1).map(|r| (r.1, r.3)));
        let mut piezas: Vec<(u32, u32, f64, bool, usize)> = vec![];
        for (a, z, w, o, s) in cols {
            if a < col {
                continue;
            }
            if a > col {
                piezas.push((col, a, def, false, 0));
            }
            piezas.push((a, z, w, o, s));
            col = z;
        }
        if col < MAX_COLS {
            piezas.push((col, MAX_COLS, def, false, 0));
        }
        // Split at the print-titles range and at the page breaks.
        let mut puntos: Vec<u32> = titulos_c.map(|(a, z)| vec![a, z + 1]).unwrap_or_default();
        puntos.extend(d.saltos.1.iter().flat_map(|k| [*k, k + 1]));
        if !puntos.is_empty() {
            let mut v = vec![];
            for p in piezas {
                let mut cortes = vec![p.0, p.1];
                cortes.extend(puntos.iter().copied().filter(|k| *k > p.0 && *k < p.1));
                cortes.sort();
                cortes.dedup();
                for w in cortes.windows(2) {
                    v.push((w[0], w[1], p.2, p.3, p.4));
                }
            }
            piezas = v;
        }
        for (a, z, w, o, s) in piezas {
            let e = self.estilo_col(w, d.saltos.1.contains(&a));
            if titulos_c.is_some_and(|tc| tc.0 == a) {
                t.push_str("<table:table-header-columns>");
            }
            t.push_str(&format!("<table:table-column table:style-name=\"{e}\""));
            if z - a > 1 {
                t.push_str(&format!(" table:number-columns-repeated=\"{}\"", z - a));
            }
            if o {
                t.push_str(" table:visibility=\"collapse\"");
            }
            let st = self.estilo_celda(s).map_or_else(|| "Default".into(), |i| format!("ce{i}"));
            t.push_str(&format!(" table:default-cell-style-name=\"{st}\"/>"));
            if titulos_c.is_some_and(|tc| tc.1 + 1 == z) {
                t.push_str("</table:table-header-columns>");
            }
        }
        // Rows.
        let mut orden_comb: Vec<usize> = (0..d.combinadas.len()).collect();
        orden_comb.sort_by_key(|i| d.combinadas[*i].0);
        let mut orden_val: Vec<usize> = (0..d.validaciones.len()).collect();
        orden_val.sort_by_key(|i| d.validaciones[*i].0 .0);
        let mut e = Escritura {
            d: &d,
            comb: vec![],
            vals: vec![],
            sig_comb: 0,
            sig_val: 0,
            orden_comb,
            orden_val,
            estilo_fila: None,
            titulos_abiertos: false,
            filtro: filtro.as_ref().map(|f| (f.1 .0, f.1 .2)),
            cols_estilo: vec![],
        };
        let cols_estilo: Vec<(u32, u32, usize)> =
            w.hijo("cols").iter().flat_map(|c| c.todos("col")).filter_map(|c| Some((c.num::<u32>("min")?.checked_sub(1)?, c.num::<u32>("max")?, c.num::<usize>("style").filter(|s| *s > 0)?))).collect();
        e.cols_estilo = cols_estilo.iter().map(|c| (c.0, c.1)).collect();
        let datos = &b[ini..fin];
        let mut siguiente = 0u32;
        if !datos.is_empty() {
            self.filas(datos, &mut t, &mut e, &mut siguiente, alto_def, &cols_estilo)?;
        }
        // What is left of merged ranges, validations and comments after the last row.
        let fin_deco = d
            .combinadas
            .iter()
            .map(|r| r.2 + 1)
            .chain(d.validaciones.iter().map(|v| (v.0 .2 + 1).min(siguiente.max(v.0 .0) + 65_536)))
            .chain(d.comentarios.keys().map(|k| k.0 + 1))
            .chain(d.titulos.map(|t| t.1 + 1))
            .chain(d.saltos.0.iter().next_back().map(|k| k + 1))
            .max()
            .unwrap_or(0)
            .min(MAX_FILAS);
        if fin_deco > siguiente {
            self.huecos(&mut t, &mut e, siguiente, fin_deco, &cols_estilo);
        }
        if e.titulos_abiertos {
            t.push_str("</table:table-header-rows>");
        }
        if !locales.is_empty() {
            t.push_str(&format!("<table:named-expressions>{locales}</table:named-expressions>"));
        }
        let cf = self.condicional(&w, nombre);
        if !cf.is_empty() {
            t.push_str(&format!("<calcext:conditional-formats>{cf}</calcext:conditional-formats>"));
        }
        t.push_str("</table:table>");
        if self.tablas.is_empty() {
            self.tablas = t;
        } else {
            self.tablas.push_str(&t);
        }
        Ok(())
    }

    fn vista(&mut self, nombre: &str, v: Option<&Nodo>) {
        let mut o = format!("<config:config-item-map-entry config:name=\"{}\">", escapado(nombre));
        let item = |o: &mut String, k: &str, t: &str, v: &str| o.push_str(&format!("<config:config-item config:name=\"{k}\" config:type=\"{t}\">{v}</config:config-item>"));
        let mut cursor = (0, 0);
        let (mut fijas, mut origen) = ((0u32, 0u32), (0u32, 0u32));
        let mut zoom = 100;
        let mut rejilla = true;
        // Split window, in pixels (the pane keeps twips).
        let mut division = (0u32, 0u32);
        if let Some(v) = v {
            if let Some(c) = v.hijo("selection").and_then(|s| s.atr("activeCell")).and_then(pos) {
                cursor = c;
            }
            zoom = v.num::<u32>("zoomScale").filter(|z| (10..=400).contains(z)).unwrap_or(100);
            rejilla = v.atr("showGridLines") != Some("0") && v.atr("showGridLines") != Some("false");
            if let Some(o) = v.atr("topLeftCell").and_then(pos) {
                origen = o;
            }
            if let Some(p) = v.hijo("pane").filter(|p| p.atr("state").is_some_and(|s| s.starts_with("frozen"))) {
                let k = |a: &str| p.num::<f64>(a).unwrap_or(0.).clamp(0., 1000.) as u32;
                fijas = (k("ySplit"), k("xSplit"));
                if let Some(o) = p.atr("topLeftCell").and_then(pos) {
                    origen = o;
                }
            }
            if let Some(p) = v.hijo("pane").filter(|p| p.atr("state").is_none_or(|s| s == "split")) {
                let k = |a: &str| (p.num::<f64>(a).unwrap_or(0.) / 15.).clamp(0., 20_000.).round() as u32;
                division = (k("ySplit"), k("xSplit"));
            }
        }
        item(&mut o, "CursorPositionX", "int", &cursor.1.to_string());
        item(&mut o, "CursorPositionY", "int", &cursor.0.to_string());
        let (hm, vm) = (if fijas.1 > 0 { 2 } else if division.1 > 0 { 1 } else { 0 }, if fijas.0 > 0 { 2 } else if division.0 > 0 { 1 } else { 0 });
        item(&mut o, "HorizontalSplitMode", "short", &hm.to_string());
        item(&mut o, "VerticalSplitMode", "short", &vm.to_string());
        item(&mut o, "HorizontalSplitPosition", "int", &if hm == 1 { division.1 } else { fijas.1 }.to_string());
        item(&mut o, "VerticalSplitPosition", "int", &if vm == 1 { division.0 } else { fijas.0 }.to_string());
        let activa = match (fijas.0 > 0, fijas.1 > 0) {
            (true, true) => 3,
            (true, false) => 2,
            (false, true) => 1,
            _ => 2,
        };
        item(&mut o, "ActiveSplitRange", "short", &activa.to_string());
        item(&mut o, "PositionLeft", "int", if fijas.1 > 0 { "0".into() } else { origen.1.to_string() }.as_str());
        item(&mut o, "PositionRight", "int", &if fijas.1 > 0 { origen.1.max(fijas.1) } else { 0 }.to_string());
        item(&mut o, "PositionTop", "int", if fijas.0 > 0 { "0".into() } else { origen.0.to_string() }.as_str());
        item(&mut o, "PositionBottom", "int", &if fijas.0 > 0 { origen.0.max(fijas.0) } else { 0 }.to_string());
        item(&mut o, "ZoomType", "short", "0");
        item(&mut o, "ZoomValue", "int", &zoom.to_string());
        item(&mut o, "PageViewZoomValue", "int", "60");
        item(&mut o, "ShowGrid", "boolean", if rejilla { "true" } else { "false" });
        o.push_str("</config:config-item-map-entry>");
        self.vistas.push_str(&o);
    }

    fn filas(&mut self, datos: &[u8], t: &mut String, e: &mut Escritura, siguiente: &mut u32, alto_def: f64, cols_estilo: &[(u32, u32, usize)]) -> Result<(), ooxml::Error> {
        let mut l = Lector::nuevo(datos)?;
        // Shared formulas: index → (row, column, text).
        let mut compartidas: HashMap<u32, (u32, u32, String)> = HashMap::new();
        let mut celdas: Vec<C> = vec![];
        let mut fila_auto = 0u32;
        loop {
            match l.sig()? {
                Ev::Abre if l.nombre() == b"row" => {
                    let f = l.atr_num::<u32>("r").filter(|r| *r >= 1 && *r <= MAX_FILAS).map_or(fila_auto, |r| r - 1);
                    if f < *siguiente {
                        // Unordered or repeated rows: skipped.
                        ooxml_saltar(&mut l)?;
                        continue;
                    }
                    fila_auto = f + 1;
                    let si = |b: Option<&[u8]>| matches!(b, Some(b"1" | b"true"));
                    let oculta = si(l.atr_b(b"hidden"));
                    let fijo = si(l.atr_b(b"customHeight"));
                    let alto = l.atr_num::<f64>("ht").filter(|h| *h >= 0. && *h < 410.);
                    let estilo = if si(l.atr_b(b"customFormat")) { l.atr_num::<usize>("s") } else { None };
                    celdas.clear();
                    let mut col_auto = 0u32;
                    let mut prof = 1;
                    while prof > 0 {
                        match l.sig()? {
                            Ev::Abre if l.nombre() == b"c" && prof == 1 => {
                                let mut c = C { col: col_auto, ..Default::default() };
                                if let Some(k) = l.atr_b(b"r").and_then(col_de_ref) {
                                    c.col = k;
                                }
                                col_auto = c.col + 1;
                                c.s = l.atr_num::<usize>("s").unwrap_or(0);
                                c.t = match l.atr_b(b"t") {
                                    Some(b"s") => b's',
                                    Some(b"inlineStr") => b'i',
                                    Some(b"str") => b'r',
                                    Some(b"b") => b'b',
                                    Some(b"e") => b'e',
                                    Some(b"d") => b'd',
                                    _ => b'n',
                                };
                                let mut p2 = 1;
                                while p2 > 0 {
                                    match l.sig()? {
                                        Ev::Abre => match l.nombre() {
                                            b"v" => c.v = l.texto_hasta_cierre()?,
                                            b"f" => {
                                                let tipo = l.atr_b(b"t").map(|t| t.to_vec());
                                                let si = l.atr_num::<u32>("si");
                                                let r = l.atr("ref").and_then(|r| rango(&r));
                                                let texto = l.texto_hasta_cierre()?;
                                                match tipo.as_deref() {
                                                    Some(b"shared") => {
                                                        let Some(si) = si else { continue };
                                                        if !texto.trim().is_empty() {
                                                            compartidas.insert(si, (f, c.col, texto.clone()));
                                                            c.f = Some(texto);
                                                        } else if let Some((bf, bc, tx)) = compartidas.get(&si) {
                                                            c.f = Some(format!("\u{0}{}\u{0}{}\u{0}{tx}", f as i64 - *bf as i64, c.col as i64 - *bc as i64));
                                                        }
                                                    }
                                                    Some(b"array") => {
                                                        if let Some(r) = r {
                                                            c.matriz = Some((r.2 - r.0 + 1, r.3 - r.1 + 1));
                                                        }
                                                        c.f = Some(texto);
                                                    }
                                                    Some(b"dataTable") => self.aviso("Las tablas de datos de Excel se guardan como valores."),
                                                    _ => c.f = Some(texto),
                                                }
                                            }
                                            b"is" => {
                                                let n = l.nodo()?;
                                                c.rico = Some(n);
                                            }
                                            _ => {
                                                ooxml_saltar(&mut l)?;
                                            }
                                        },
                                        Ev::Cierra => p2 -= 1,
                                        Ev::Fin => return Err(ooxml::Error::Danado("XML incompleto".into())),
                                        Ev::Texto => {}
                                    }
                                }
                                if c.col < MAX_COLS && celdas.last().is_none_or(|u: &C| u.col < c.col) {
                                    celdas.push(c);
                                }
                            }
                            Ev::Abre => {
                                ooxml_saltar(&mut l)?;
                            }
                            Ev::Cierra => prof -= 1,
                            Ev::Fin => return Err(ooxml::Error::Danado("XML incompleto".into())),
                            Ev::Texto => {}
                        }
                    }
                    if f > *siguiente {
                        self.huecos(t, e, *siguiente, f, cols_estilo);
                    }
                    let estilo_alto = match (alto, fijo) {
                        (Some(a), true) => Some(self.estilo_fila(a, true)),
                        (Some(a), false) if (a - alto_def).abs() > 0.3 => Some(self.estilo_fila(a, false)),
                        _ if (alto_def - 15.).abs() > 0.3 => Some(self.estilo_fila(alto_def, true)),
                        _ => None,
                    };
                    e.estilo_fila = estilo.and_then(|s| self.estilo_celda(s));
                    self.fila(t, e, f, 1, estilo_alto.as_deref(), oculta, &mut celdas);
                    e.estilo_fila = None;
                    *siguiente = f + 1;
                }
                Ev::Fin => break,
                _ => {}
            }
        }
        Ok(())
    }

    /// Advances the active merged ranges and validations up to row `f`.
    fn activar(e: &mut Escritura, f: u32) {
        let d = e.d;
        while e.sig_comb < e.orden_comb.len() && d.combinadas[e.orden_comb[e.sig_comb]].0 <= f {
            e.comb.push(e.orden_comb[e.sig_comb]);
            e.sig_comb += 1;
        }
        e.comb.retain(|i| d.combinadas[*i].2 >= f);
        while e.sig_val < e.orden_val.len() && d.validaciones[e.orden_val[e.sig_val]].0 .0 <= f {
            e.vals.push(e.orden_val[e.sig_val]);
            e.sig_val += 1;
        }
        e.vals.retain(|i| d.validaciones[*i].0 .2 >= f);
    }

    /// Rows without cells from `desde` to `hasta` (excluded), in repeated blocks when possible.
    fn huecos(&mut self, t: &mut String, e: &mut Escritura, desde: u32, hasta: u32, cols_estilo: &[(u32, u32, usize)]) {
        let _ = cols_estilo;
        let mut f = desde;
        while f < hasta {
            Self::activar(e, f);
            let d = e.d;
            // How far everything stays the same.
            let mut fin = hasta;
            if let Some(i) = e.orden_comb.get(e.sig_comb) {
                fin = fin.min(d.combinadas[*i].0);
            }
            if let Some(i) = e.orden_val.get(e.sig_val) {
                fin = fin.min(d.validaciones[*i].0 .0);
            }
            for i in &e.vals {
                fin = fin.min(d.validaciones[*i].0 .2 + 1);
            }
            if let Some(((cf, _), _)) = d.comentarios.range((f, 0)..).next() {
                fin = fin.min(*cf);
            }
            if let Some((a, b)) = d.titulos {
                for k in [a, b + 1] {
                    if k > f {
                        fin = fin.min(k);
                    }
                }
            }
            if let Some(k) = d.saltos.0.range(f + 1..).next() {
                fin = fin.min(*k);
            }
            let fin = fin.max(f + 1);
            let unica = !e.comb.is_empty() || d.comentarios.range((f, 0)..(f + 1, 0)).next().is_some() || d.saltos.0.contains(&f);
            let n = if unica { 1 } else { fin - f };
            let mut vacias = vec![];
            self.fila(t, e, f, n, None, false, &mut vacias);
            f += n;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fila(&mut self, t: &mut String, e: &mut Escritura, f: u32, rep: u32, estilo: Option<&str>, oculta: bool, celdas: &mut [C]) {
        Self::activar(e, f);
        let d = e.d;
        if let Some((a, _)) = d.titulos {
            if a == f && !e.titulos_abiertos {
                t.push_str("<table:table-header-rows>");
                e.titulos_abiertos = true;
            }
        }
        t.push_str("<table:table-row");
        let salto = d.saltos.0.contains(&f).then(|| self.estilo_salto(estilo));
        if let Some(s) = salto.as_deref().or(estilo) {
            t.push_str(&format!(" table:style-name=\"{s}\""));
        }
        if rep > 1 {
            t.push_str(" table:number-rows-repeated=\"");
            push_num(t, rep);
            t.push('"');
        }
        if oculta {
            let filtrada = e.filtro.is_some_and(|(a, b)| f > a && f <= b);
            t.push_str(if filtrada { " table:visibility=\"filter\"" } else { " table:visibility=\"collapse\"" });
        }
        t.push('>');
        let mut col = 0u32;
        let mut k = 0;
        let mut escrito = false;
        loop {
            let sig_celda = celdas.get(k).map_or(u32::MAX, |c| c.col);
            if col == sig_celda {
                let c = std::mem::take(&mut celdas[k]);
                self.celda(t, e, f, &c);
                escrito = true;
                col += 1;
                k += 1;
                continue;
            }
            // Gap up to the next cell or the next change of decoration.
            let mut fin = sig_celda;
            let mut corte = |a: u32, b: u32| {
                if a > col {
                    fin = fin.min(a);
                } else if b + 1 > col {
                    fin = fin.min(b + 1);
                }
            };
            for i in &e.comb {
                let r = d.combinadas[*i];
                corte(r.1, r.1);
                corte(r.1, r.3);
            }
            for i in &e.vals {
                let r = d.validaciones[*i].0;
                corte(r.1, r.3);
            }
            for ((_, cc), _) in d.comentarios.range((f, col)..(f + 1, 0)) {
                corte(*cc, *cc);
            }
            if e.estilo_fila.is_some() {
                fin = fin.min(MAX_COLS);
            }
            if fin == u32::MAX || col >= MAX_COLS {
                break;
            }
            let n = fin.min(MAX_COLS) - col;
            if n == 0 {
                break;
            }
            let vacia = C { col, ..Default::default() };
            self.celda_rep(t, e, f, &vacia, n);
            escrito = true;
            col += n;
        }
        if !escrito {
            t.push_str("<table:table-cell/>");
        }
        t.push_str("</table:table-row>");
        if let Some((_, b)) = d.titulos {
            if b < f + rep && e.titulos_abiertos {
                t.push_str("</table:table-header-rows>");
                e.titulos_abiertos = false;
            }
        }
    }

    fn celda(&mut self, t: &mut String, e: &mut Escritura, f: u32, c: &C) {
        self.celda_rep(t, e, f, c, 1);
    }

    /// Writes a cell (or `n` identical empty ones) with whatever applies: merge, validation, comment.
    fn celda_rep(&mut self, t: &mut String, e: &mut Escritura, f: u32, c: &C, n: u32) {
        let d = e.d;
        let col = c.col;
        let comb = e.comb.iter().map(|i| d.combinadas[*i]).find(|r| col >= r.1 && col <= r.3);
        let cubierta = comb.is_some_and(|r| (r.0, r.1) != (f, col));
        t.push_str(if cubierta { "<table:covered-table-cell" } else { "<table:table-cell" });
        let vacia = c.v.is_empty() && c.f.is_none() && c.rico.is_none();
        let estilo = if vacia && c.s == 0 { e.estilo_fila } else { self.estilo_celda(c.s) };
        // An Excel cell with style 0 does not inherit its column's style, as it would in ODF.
        let estilo = estilo.or_else(|| (!vacia && e.cols_estilo.iter().any(|x| col >= x.0 && col < x.1)).then_some(0));
        match estilo {
            Some(0) => t.push_str(" table:style-name=\"Default\""),
            Some(s) => {
                t.push_str(" table:style-name=\"ce");
                push_num(t, s as u32);
                t.push('"');
            }
            None => {}
        }
        if n > 1 {
            t.push_str(" table:number-columns-repeated=\"");
            push_num(t, n);
            t.push('"');
        }
        if let Some(r) = comb.filter(|r| (r.0, r.1) == (f, col)) {
            t.push_str(&format!(" table:number-columns-spanned=\"{}\" table:number-rows-spanned=\"{}\"", r.3 - r.1 + 1, r.2 - r.0 + 1));
        }
        if let Some(v) = e.vals.iter().map(|i| &d.validaciones[*i]).find(|v| col >= v.0 .1 && col <= v.0 .3) {
            t.push_str(&format!(" table:content-validation-name=\"{}\"", v.1));
        }
        let comentario = d.comentarios.get(&(f, col));
        if vacia && comentario.is_none() {
            t.push_str("/>");
            return;
        }
        // Formula.
        if let Some(fx) = &c.f {
            let r = if let Some(resto) = fx.strip_prefix('\u{0}') {
                let mut p = resto.splitn(3, '\u{0}');
                let df: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let dc: i64 = p.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                formulas::a_odf(p.next().unwrap_or(""), df, dc)
            } else {
                formulas::a_odf(fx, 0, 0)
            };
            match r {
                Ok(x) => {
                    t.push_str(" table:formula=\"");
                    esc(t, &x);
                    t.push('"');
                    if let Some((fs, cs)) = c.matriz {
                        t.push_str(&format!(" table:number-matrix-columns-spanned=\"{cs}\" table:number-matrix-rows-spanned=\"{fs}\""));
                    }
                }
                Err(m) => self.aviso(&format!("Hay fórmulas que no se pueden guardar en ODS ({m}): se guarda su valor.")),
            }
        }
        // Value. Numbers go without `text:p`: it is optional and LibreOffice formats it again.
        let enlace = d.enlaces.get(&(f, col)).map(|s| s.as_str());
        let mut texto: Option<std::borrow::Cow<str>> = None;
        let mut rico: Option<Vec<(String, Option<String>)>> = None;
        let mut numero = None;
        match c.t {
            b's' => {
                if let Ok(i) = c.v.trim().parse::<u32>() {
                    rico = self.ricos.get(&i).cloned();
                    texto = self.textos.get(i as usize).map(|s| s.as_str().into());
                }
                t.push_str(" office:value-type=\"string\"");
            }
            b'i' => {
                if let Some(n) = &c.rico {
                    let (x, r) = self.si(n);
                    texto = Some(x.into());
                    rico = r;
                }
                t.push_str(" office:value-type=\"string\"");
            }
            b'r' => {
                texto = Some(c.v.as_str().into());
                t.push_str(" office:value-type=\"string\"");
            }
            b'b' => {
                let v = matches!(c.v.trim(), "1" | "true" | "TRUE");
                t.push_str(if v { " office:value-type=\"boolean\" office:boolean-value=\"true\"" } else { " office:value-type=\"boolean\" office:boolean-value=\"false\"" });
                if enlace.is_some() {
                    texto = Some(if v { "VERDADERO" } else { "FALSO" }.into());
                }
            }
            b'e' => {
                let v = c.v.trim().to_string();
                if c.f.is_none() {
                    // An error typed by hand: in ODF it can only be a formula.
                    t.push_str(" table:formula=\"");
                    esc(t, &format!("of:={}", if v == "#N/A" { "NA()".into() } else { v.clone() }));
                    t.push('"');
                }
                t.push_str(" office:value-type=\"float\" office:value=\"0\" calcext:value-type=\"error\"");
                texto = Some(v.into());
            }
            b'd' => {
                t.push_str(" office:value-type=\"date\" office:date-value=\"");
                esc(t, c.v.trim());
                t.push('"');
                if enlace.is_some() {
                    texto = Some(c.v.trim().into());
                }
            }
            _ => {
                if let Ok(v) = c.v.trim().parse::<f64>() {
                    let (clase, _) = self.clase(c.s);
                    match clase {
                        Clase::Fecha if v >= 0. => {
                            t.push_str(" office:value-type=\"date\" office:date-value=\"");
                            t.push_str(&fecha_iso(v, self.f1904));
                        }
                        Clase::Hora => {
                            t.push_str(" office:value-type=\"time\" office:time-value=\"");
                            t.push_str(&duracion(v));
                        }
                        Clase::Porcentaje => {
                            t.push_str(" office:value-type=\"percentage\" office:value=\"");
                            t.push_str(c.v.trim());
                        }
                        Clase::Moneda => {
                            t.push_str(" office:value-type=\"currency\" office:value=\"");
                            t.push_str(c.v.trim());
                        }
                        _ => {
                            t.push_str(" office:value-type=\"float\" office:value=\"");
                            t.push_str(c.v.trim());
                        }
                    }
                    t.push('"');
                    numero = Some(v);
                }
            }
        }
        if let (None, Some(v), Some(_)) = (&texto, numero, enlace) {
            texto = Some(self.mostrar(c.s, v).into());
        }
        if texto.is_none() && rico.is_none() && comentario.is_none() {
            t.push_str("/>");
            return;
        }
        t.push('>');
        if let Some((autor, x)) = comentario {
            t.push_str("<office:annotation>");
            if !autor.is_empty() {
                t.push_str("<dc:creator>");
                esc(t, autor);
                t.push_str("</dc:creator>");
            }
            parrafos(t, x, None);
            t.push_str("</office:annotation>");
        }
        match (rico, texto) {
            (Some(r), _) => {
                // Rich text runs: one paragraph per line.
                t.push_str("<text:p>");
                for (x, s) in r {
                    let partes: Vec<&str> = x.split('\n').collect();
                    for (i, p) in partes.iter().enumerate() {
                        if i > 0 {
                            t.push_str("</text:p><text:p>");
                        }
                        if p.is_empty() {
                            continue;
                        }
                        match &s {
                            Some(s) => {
                                t.push_str(&format!("<text:span text:style-name=\"{s}\">"));
                                texto_odf(t, p);
                                t.push_str("</text:span>");
                            }
                            None => texto_odf(t, p),
                        }
                    }
                }
                t.push_str("</text:p>");
            }
            (None, Some(x)) => parrafos(t, &x, enlace),
            _ => {}
        }
        t.push_str(if cubierta { "</table:covered-table-cell>" } else { "</table:table-cell>" });
    }

    fn validacion(&mut self, v: &Nodo, hoja: &str, r: (u32, u32, u32, u32), f1: Option<&str>, f2: Option<&str>) -> Option<String> {
        let odf = |f: &str| formulas::a_odf(f, 0, 0).ok().map(|x| x.trim_start_matches("of:=").to_string());
        let tipo = v.atr("type").unwrap_or("none");
        let op = v.atr("operator").unwrap_or("between");
        let comparar = |base: &str, f1: Option<&str>, f2: Option<&str>| -> Option<String> {
            let a = odf(f1?)?;
            Some(match op {
                "between" => format!("{base}-is-between({a},{})", odf(f2?)?),
                "notBetween" => format!("{base}-is-not-between({a},{})", odf(f2?)?),
                "equal" => format!("{base}()={a}"),
                "notEqual" => format!("{base}()!={a}"),
                "lessThan" => format!("{base}()<{a}"),
                "lessThanOrEqual" => format!("{base}()<={a}"),
                "greaterThan" => format!("{base}()>{a}"),
                "greaterThanOrEqual" => format!("{base}()>={a}"),
                _ => return None,
            })
        };
        let cond = match tipo {
            "list" => {
                let f = f1?.trim();
                if let Some(l) = f.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
                    let v: Vec<String> = l.split(',').map(|x| format!("\"{}\"", x.trim().replace('"', "\"\""))).collect();
                    format!("cell-content-is-in-list({})", v.join(";"))
                } else {
                    format!("cell-content-is-in-list({})", odf(f)?)
                }
            }
            "whole" | "decimal" | "date" | "time" => {
                let t = match tipo {
                    "whole" => "cell-content-is-whole-number()",
                    "decimal" => "cell-content-is-decimal-number()",
                    "date" => "cell-content-is-date()",
                    _ => "cell-content-is-time()",
                };
                format!("{t} and {}", comparar("cell-content", f1, f2)?)
            }
            "textLength" => comparar("cell-content-text-length", f1, f2)?,
            "custom" => format!("is-true-formula({})", odf(f1?)?),
            _ => return None,
        };
        self.nval += 1;
        let n = format!("val{}", self.nval);
        let si = |k: &str| v.atr(k).is_some_and(|x| x == "1" || x == "true");
        let mut o = format!(
            "<table:content-validation table:name=\"{n}\" table:condition=\"{}\" table:allow-empty-cell=\"{}\"",
            escapado(&format!("of:{cond}")),
            si("allowBlank")
        );
        if tipo == "list" {
            o.push_str(if si("showDropDown") { " table:display-list=\"none\"" } else { " table:display-list=\"unsorted\"" });
        }
        o.push_str(&format!(" table:base-cell-address=\"{}\">", escapado(&dir(hoja, r.0, r.1))));
        if v.atr("prompt").is_some() || v.atr("promptTitle").is_some() {
            o.push_str(&format!("<table:help-message table:title=\"{}\" table:display=\"{}\">", escapado(v.atr("promptTitle").unwrap_or("")), si("showInputMessage")));
            parrafos(&mut o, v.atr("prompt").unwrap_or(""), None);
            o.push_str("</table:help-message>");
        }
        let tipo_error = match v.atr("errorStyle") {
            Some("warning") => "warning",
            Some("information") => "information",
            _ => "stop",
        };
        o.push_str(&format!("<table:error-message table:message-type=\"{tipo_error}\" table:title=\"{}\" table:display=\"{}\">", escapado(v.atr("errorTitle").unwrap_or("")), si("showErrorMessage")));
        if let Some(x) = v.atr("error") {
            parrafos(&mut o, x, None);
        }
        o.push_str("</table:error-message></table:content-validation>");
        self.validaciones.push_str(&o);
        Some(n)
    }

    fn condicional(&mut self, w: &Nodo, hoja: &str) -> String {
        let mut o = String::new();
        let odf = |f: &str| formulas::a_odf(f, 0, 0).ok().map(|x| x.trim_start_matches("of:=").to_string());
        for cf in w.todos("conditionalFormatting") {
            let rangos: Vec<_> = cf.atr("sqref").unwrap_or("").split_whitespace().filter_map(rango).collect();
            if rangos.is_empty() {
                continue;
            }
            let base = dir(hoja, rangos[0].0, rangos[0].1);
            let destino: Vec<String> = rangos.iter().map(|r| dir_rango(hoja, r)).collect();
            let mut reglas: Vec<&Nodo> = cf.todos("cfRule").collect();
            reglas.sort_by_key(|r| r.num::<i64>("priority").unwrap_or(0));
            let mut dentro = String::new();
            for r in reglas {
                let fs: Vec<String> = r.todos("formula").map(|f| f.texto.clone()).collect();
                let estilo = r.num::<usize>("dxfId").filter(|i| *i < self.dxfs.len()).map(|i| {
                    if !self.dxf_usados.contains(&i) {
                        self.dxf_usados.push(i);
                    }
                    format!("Excel_Condicional_{i}")
                });
                let estilo = estilo.unwrap_or_else(|| "Default".into());
                let cond = |v: String| format!("<calcext:condition calcext:apply-style-name=\"{estilo}\" calcext:value=\"{}\" calcext:base-cell-address=\"{}\"/>", escapado(&v), escapado(&base));
                let x = match r.atr("type").unwrap_or("") {
                    "cellIs" => {
                        let a = fs.first().and_then(|f| odf(f));
                        let b = fs.get(1).and_then(|f| odf(f));
                        let v = match (r.atr("operator").unwrap_or(""), a, b) {
                            ("between", Some(a), Some(b)) => Some(format!("between({a},{b})")),
                            ("notBetween", Some(a), Some(b)) => Some(format!("not-between({a},{b})")),
                            ("equal", Some(a), _) => Some(format!("={a}")),
                            ("notEqual", Some(a), _) => Some(format!("!={a}")),
                            ("lessThan", Some(a), _) => Some(format!("<{a}")),
                            ("lessThanOrEqual", Some(a), _) => Some(format!("<={a}")),
                            ("greaterThan", Some(a), _) => Some(format!(">{a}")),
                            ("greaterThanOrEqual", Some(a), _) => Some(format!(">={a}")),
                            _ => None,
                        };
                        v.map(cond)
                    }
                    "expression" => fs.first().and_then(|f| odf(f)).map(|f| cond(format!("formula-is({f})"))),
                    t @ ("containsText" | "notContainsText" | "beginsWith" | "endsWith") => r.atr("text").map(|x| {
                        let n = match t {
                            "containsText" => "contains-text",
                            "notContainsText" => "not-contains-text",
                            "beginsWith" => "begins-with",
                            _ => "ends-with",
                        };
                        cond(format!("{n}(\"{}\")", x.replace('"', "\"\"")))
                    }),
                    "duplicateValues" => Some(cond("duplicate".into())),
                    "uniqueValues" => Some(cond("unique".into())),
                    "containsErrors" => Some(cond("error".into())),
                    "notContainsErrors" => Some(cond("no-error".into())),
                    "containsBlanks" => Some(cond(format!("formula-is(LEN(TRIM([.{}{}]))=0)", col_letras(rangos[0].1), rangos[0].0 + 1))),
                    "notContainsBlanks" => Some(cond(format!("formula-is(LEN(TRIM([.{}{}]))>0)", col_letras(rangos[0].1), rangos[0].0 + 1))),
                    "top10" => {
                        let k = r.num::<u32>("rank").unwrap_or(10);
                        let abajo = r.atr("bottom").is_some_and(|x| x == "1" || x == "true");
                        let pct = r.atr("percent").is_some_and(|x| x == "1" || x == "true");
                        let n = match (abajo, pct) {
                            (false, false) => "top-elements",
                            (true, false) => "bottom-elements",
                            (false, true) => "top-percent",
                            (true, true) => "bottom-percent",
                        };
                        Some(cond(format!("{n}({k})")))
                    }
                    "aboveAverage" => {
                        let arriba = !r.atr("aboveAverage").is_some_and(|x| x == "0" || x == "false");
                        let igual = r.atr("equalAverage").is_some_and(|x| x == "1" || x == "true");
                        Some(cond(match (arriba, igual) {
                            (true, false) => "above-average",
                            (false, false) => "below-average",
                            (true, true) => "above-equal-average",
                            (false, true) => "below-equal-average",
                        }
                        .into()))
                    }
                    "timePeriod" => {
                        let p = match r.atr("timePeriod").unwrap_or("") {
                            "today" => "today",
                            "yesterday" => "yesterday",
                            "tomorrow" => "tomorrow",
                            "last7Days" => "last-7-days",
                            "thisWeek" => "this-week",
                            "lastWeek" => "last-week",
                            "nextWeek" => "next-week",
                            "thisMonth" => "this-month",
                            "lastMonth" => "last-month",
                            "nextMonth" => "next-month",
                            _ => "",
                        };
                        (!p.is_empty()).then(|| format!("<calcext:date-is calcext:style=\"{estilo}\" calcext:date=\"{p}\"/>"))
                    }
                    "colorScale" => r.hijo("colorScale").map(|s| {
                        let mut x = String::from("<calcext:color-scale>");
                        let colores: Vec<Color> = s.todos("color").filter_map(|c| self.color(c)).collect();
                        for (i, v) in s.todos("cfvo").enumerate() {
                            let (val, tipo) = umbral(v);
                            x.push_str(&format!("<calcext:color-scale-entry calcext:value=\"{}\" calcext:type=\"{tipo}\" calcext:color=\"{}\"/>", escapado(&val), hex(colores.get(i).copied().unwrap_or(0))));
                        }
                        x.push_str("</calcext:color-scale>");
                        x
                    }),
                    "dataBar" => r.hijo("dataBar").map(|b| {
                        let c = b.hijo("color").and_then(|c| self.color(c)).unwrap_or(0x638EC6);
                        let mut x = format!("<calcext:data-bar calcext:positive-color=\"{}\" calcext:negative-color=\"#ff0000\" calcext:axis-color=\"#000000\">", hex(c));
                        for v in b.todos("cfvo") {
                            let (val, tipo) = umbral(v);
                            x.push_str(&format!("<calcext:formatting-entry calcext:value=\"{}\" calcext:type=\"{tipo}\"/>", escapado(&val)));
                        }
                        x.push_str("</calcext:data-bar>");
                        x
                    }),
                    "iconSet" => r.hijo("iconSet").map(|b| {
                        let mut x = format!("<calcext:icon-set calcext:icon-set-type=\"{}\">", escapado(b.atr("iconSet").unwrap_or("3TrafficLights1")));
                        for v in b.todos("cfvo") {
                            let (val, tipo) = umbral(v);
                            x.push_str(&format!("<calcext:formatting-entry calcext:value=\"{}\" calcext:type=\"{tipo}\"/>", escapado(&val)));
                        }
                        x.push_str("</calcext:icon-set>");
                        x
                    }),
                    _ => None,
                };
                match x {
                    Some(x) => dentro.push_str(&x),
                    None => self.aviso("Algún formato condicional no se pudo guardar en ODS."),
                }
            }
            if !dentro.is_empty() {
                o.push_str(&format!("<calcext:conditional-format calcext:target-range-address=\"{}\">{dentro}</calcext:conditional-format>", escapado(&destino.join(" "))));
            }
        }
        o
    }

    /// Images of an Excel drawing as ODF frames with absolute position.
    fn dibujo(&mut self, q: &mut Paquete, ruta: &str, cols: &[(u32, u32, f64, bool, usize)], ancho_def: f64, alto_def: f64) -> String {
        let Ok(n) = q.xml(ruta) else { return String::new() };
        let rels = q.relaciones(ruta);
        let x_col = |c: u32| -> f64 {
            let mut x = 0.;
            let mut hecho = 0;
            for (a, z, w, o, _) in cols {
                if *a >= c {
                    break;
                }
                x += (*a - hecho) as f64 * ancho_def;
                let fin = (*z).min(c);
                x += (fin - a) as f64 * if *o { 0. } else { *w };
                hecho = fin;
            }
            x + (c.saturating_sub(hecho)) as f64 * ancho_def
        };
        let mut o = String::new();
        let mut graficos = false;
        for a in &n.hijos {
            let emu = |n: Option<&Nodo>, k: &str| n.and_then(|n| n.hijo(k)).and_then(|x| x.texto.trim().parse::<f64>().ok()).unwrap_or(0.) / 12700.;
            let punto = |p: Option<&Nodo>| {
                let c = p.and_then(|p| p.hijo("col")).and_then(|x| x.texto.trim().parse::<u32>().ok()).unwrap_or(0).min(MAX_COLS);
                let f = p.and_then(|p| p.hijo("row")).and_then(|x| x.texto.trim().parse::<u32>().ok()).unwrap_or(0).min(MAX_FILAS);
                (x_col(c) + emu(p, "colOff"), f as f64 * alto_def + emu(p, "rowOff"))
            };
            let (x, y, w, h) = match &*a.nombre {
                "twoCellAnchor" => {
                    let (x0, y0) = punto(a.hijo("from"));
                    let (x1, y1) = punto(a.hijo("to"));
                    (x0, y0, (x1 - x0).max(1.), (y1 - y0).max(1.))
                }
                "oneCellAnchor" => {
                    let (x0, y0) = punto(a.hijo("from"));
                    let e = a.hijo("ext");
                    let k = |s: &str| e.and_then(|e| e.num::<f64>(s)).unwrap_or(0.) / 12700.;
                    (x0, y0, k("cx"), k("cy"))
                }
                "absoluteAnchor" => {
                    let p = a.hijo("pos");
                    let e = a.hijo("ext");
                    let k = |n: Option<&Nodo>, s: &str| n.and_then(|e| e.num::<f64>(s)).unwrap_or(0.) / 12700.;
                    (k(p, "x"), k(p, "y"), k(e, "cx"), k(e, "cy"))
                }
                _ => continue,
            };
            if a.buscar("graphicFrame").is_some() {
                graficos = true;
                continue;
            }
            let Some(pic) = a.buscar("pic") else {
                if a.buscar("sp").is_some() {
                    self.aviso("Las formas de Excel no se guardan en ODS.");
                }
                continue;
            };
            let Some(img) = pic.buscar("blip").and_then(|b| b.rel("embed")).and_then(|i| rels.get(i)) else { continue };
            if img.externa {
                continue;
            }
            let Ok(bytes) = q.parte(&img.destino) else { continue };
            let ext = img.destino.rsplit('.').next().unwrap_or("png").to_ascii_lowercase();
            let nombre = format!("Pictures/imagen{}.{ext}", self.imagenes.len() + 1);
            self.imagenes.push((nombre.clone(), bytes));
            o.push_str(&format!(
                "<draw:frame draw:z-index=\"{}\" draw:name=\"Imagen {}\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\"><draw:image xlink:href=\"{nombre}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"><text:p/></draw:image></draw:frame>",
                self.imagenes.len(),
                self.imagenes.len(),
                cm(w),
                cm(h),
                cm(x),
                cm(y)
            ));
        }
        if graficos {
            self.aviso("Los gráficos todavía no se guardan en ODS.");
        }
        o
    }

    /// Page setup of a sheet: creates (or reuses) its master page and returns its name.
    fn pagina(&mut self, w: &Nodo, hoja: &str) -> String {
        let _ = hoja;
        let m = w.hijo("pageMargins");
        let pulg = |k: &str, d: f64| m.and_then(|m| m.num::<f64>(k)).filter(|v| (0.0..10.).contains(v)).unwrap_or(d) * 72.;
        let (izq, der, arr, aba, cab, pie) = (pulg("left", 0.7), pulg("right", 0.7), pulg("top", 0.75), pulg("bottom", 0.75), pulg("header", 0.3), pulg("footer", 0.3));
        let p = w.hijo("pageSetup");
        let (an, al) = match p.and_then(|p| p.num::<u32>("paperSize")) {
            Some(1 | 2) => (612., 792.),
            Some(5) => (612., 1008.),
            Some(8) => (841.9, 1190.6),
            Some(11) => (419.5, 595.3),
            Some(13) => (515.9, 728.5),
            _ => (595.3, 841.9),
        };
        let apaisado = p.and_then(|p| p.atr("orientation")) == Some("landscape");
        let (an, al) = if apaisado { (al, an) } else { (an, al) };
        let mut props = format!(
            "fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\"",
            cm(an),
            cm(al),
            if apaisado { "landscape" } else { "portrait" },
            cm(cab),
            cm(pie),
            cm(izq),
            cm(der)
        );
        let ajustar = w.ruta(&["sheetPr", "pageSetUpPr"]).and_then(|x| x.atr("fitToPage")).is_some_and(|f| f == "1" || f == "true");
        if ajustar {
            let k = |s: &str| p.and_then(|p| p.num::<u32>(s)).unwrap_or(1);
            props.push_str(&format!(" style:scale-to-X=\"{}\" style:scale-to-Y=\"{}\"", k("fitToWidth"), k("fitToHeight")));
        } else if let Some(e) = p.and_then(|p| p.num::<u32>("scale")).filter(|e| *e != 100) {
            props.push_str(&format!(" style:scale-to=\"{}%\"", e.clamp(10, 400)));
        }
        if p.and_then(|p| p.atr("pageOrder")) == Some("overThenDown") {
            props.push_str(" style:print-page-order=\"ltr\"");
        }
        if let Some(n) = p.filter(|p| p.atr("useFirstPageNumber").is_some_and(|x| x == "1" || x == "true")).and_then(|p| p.num::<u32>("firstPageNumber")) {
            props.push_str(&format!(" style:first-page-number=\"{n}\""));
        }
        let po = w.hijo("printOptions");
        let si = |k: &str| po.and_then(|p| p.atr(k)).is_some_and(|x| x == "1" || x == "true");
        let mut imprimir = vec!["charts", "drawings", "objects", "zero-values"];
        if si("gridLines") {
            imprimir.push("grid");
        }
        if si("headings") {
            imprimir.push("headers");
        }
        props.push_str(&format!(" style:print=\"{}\"", imprimir.join(" ")));
        match (si("horizontalCentered"), si("verticalCentered")) {
            (true, true) => props.push_str(" style:table-centering=\"both\""),
            (true, false) => props.push_str(" style:table-centering=\"horizontal\""),
            (false, true) => props.push_str(" style:table-centering=\"vertical\""),
            _ => {}
        }
        let hf = w.hijo("headerFooter");
        let texto = |k: &str| hf.and_then(|h| h.hijo(k)).map(|x| x.texto.clone()).unwrap_or_default();
        let (tc, tp) = (texto("oddHeader"), texto("oddFooter"));
        // Header height: the distance from the header margin to the body margin.
        let alto_cab = (arr - cab).max(0.);
        let alto_pie = (aba - pie).max(0.);
        let estilo_hf = |alto: f64, arriba: bool| {
            let sep = (alto * 0.25).min(18.);
            format!(
                "<style:header-footer-properties fo:min-height=\"{}\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" {}=\"{}\"/>",
                cm((alto - sep).max(0.)),
                if arriba { "fo:margin-bottom" } else { "fo:margin-top" },
                cm(sep)
            )
        };
        let diseno = format!(
            "<style:page-layout-properties {props} style:writing-mode=\"lr-tb\"/><style:header-style>{}</style:header-style><style:footer-style>{}</style:footer-style>",
            if tc.is_empty() { String::new() } else { estilo_hf(alto_cab, true) },
            if tp.is_empty() { String::new() } else { estilo_hf(alto_pie, false) }
        );
        let mut maestra = String::new();
        maestra.push_str(&if tc.is_empty() { "<style:header style:display=\"false\"/>".into() } else { format!("<style:header>{}</style:header>", cabecera_odf(&tc)) });
        maestra.push_str("<style:header-left style:display=\"false\"/>");
        maestra.push_str(&if tp.is_empty() { "<style:footer style:display=\"false\"/>".into() } else { format!("<style:footer>{}</style:footer>", cabecera_odf(&tp)) });
        maestra.push_str("<style:footer-left style:display=\"false\"/>");
        let clave = format!("{diseno}{maestra}");
        if let Some(i) = self.paginas.iter().position(|p| p.0 == clave) {
            return if i == 0 { "Default".into() } else { format!("Pagina{}", i + 1) };
        }
        self.paginas.push((clave, String::new()));
        let i = self.paginas.len() - 1;
        let nombre = if i == 0 { "Default".to_string() } else { format!("Pagina{}", i + 1) };
        self.paginas[i].1 = format!("{diseno}\u{0}{maestra}");
        nombre
    }

    fn escribir(mut self) -> Resultado {
        const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\" xmlns:tableooo=\"http://openoffice.org/2009/table\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"";
        const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
        let celdas = self.estilos_celda_xml();
        let fuente0 = self.fuentes.first().cloned().unwrap_or_default();
        let mut fuentes: Vec<String> = self.fuentes.iter().filter_map(|f| f.nombre.clone()).collect();
        fuentes.sort();
        fuentes.dedup();
        let decl: String = fuentes.iter().map(|f| format!("<style:font-face style:name=\"{0}\" svg:font-family=\"{1}\"/>", escapado(f), escapado(&format!("'{f}'")))).collect();
        let mut contenido = String::with_capacity(self.tablas.len() + self.auto.len() + 4096);
        contenido.push_str(X);
        contenido.push_str(&format!("<office:document-content {NS} office:version=\"1.3\"><office:scripts/><office:font-face-decls>{decl}</office:font-face-decls><office:automatic-styles>"));
        contenido.push_str(&self.auto);
        contenido.push_str(&celdas);
        contenido.push_str("</office:automatic-styles><office:body><office:spreadsheet");
        contenido.push_str(self.estructura.as_deref().unwrap_or(""));
        contenido.push('>');
        if self.f1904 {
            contenido.push_str("<table:calculation-settings><table:null-date table:date-value=\"1904-01-01\"/></table:calculation-settings>");
        }
        if !self.validaciones.is_empty() {
            contenido.push_str(&format!("<table:content-validations>{}</table:content-validations>", self.validaciones));
        }
        let tablas = std::mem::take(&mut self.tablas);
        let fin = format!(
            "{}{}</office:spreadsheet></office:body></office:document-content>",
            if self.nombres.is_empty() { String::new() } else { format!("<table:named-expressions>{}</table:named-expressions>", self.nombres) },
            if self.bases.is_empty() { String::new() } else { format!("<table:database-ranges>{}</table:database-ranges>", self.bases) }
        );
        // Styles: the "Default" one carries the font of Excel's style 0.
        let x0 = self.xfs.first().cloned().unwrap_or_default();
        let f0 = self.fuentes.get(x0.fuente).cloned().unwrap_or(fuente0);
        let texto0 = Self::texto_props(&f0, None);
        let relleno0 = self.rellenos.get(x0.relleno).copied().flatten();
        let (c0, p0) = self.props_celda(relleno0, self.bordes.get(x0.borde), x0.alin.as_ref(), x0.prot.as_ref());
        let mut comunes = String::new();
        let datos0 = self.codigo(x0.formato).and_then(|c| numeros::a_odf("N0Defecto", &c)).map(|x| {
            comunes.push_str(&x);
            "N0Defecto".to_string()
        });
        let mut auto_est = String::new();
        let mut maestras = String::new();
        for (i, (_, p)) in self.paginas.iter().enumerate() {
            let (diseno, maestra) = p.split_once('\u{0}').unwrap_or((p, ""));
            let nombre = if i == 0 { "Default".to_string() } else { format!("Pagina{}", i + 1) };
            auto_est.push_str(&format!("<style:page-layout style:name=\"Mpm{}\">{diseno}</style:page-layout>", i + 1));
            maestras.push_str(&format!("<style:master-page style:name=\"{nombre}\" style:page-layout-name=\"Mpm{}\">{maestra}</style:master-page>", i + 1));
        }
        if self.paginas.is_empty() {
            auto_est.push_str("<style:page-layout style:name=\"Mpm1\"/>");
            maestras.push_str("<style:master-page style:name=\"Default\" style:page-layout-name=\"Mpm1\"><style:header style:display=\"false\"/><style:footer style:display=\"false\"/></style:master-page>");
        }
        // Conditional formatting styles.
        let base = Some(&f0);
        for i in std::mem::take(&mut self.dxf_usados) {
            let d = self.dxfs[i].clone();
            let f = d.hijo("font").map(|f| self.fuente(f));
            let relleno = d.hijo("fill").and_then(|f| f.hijo("patternFill")).and_then(|p| p.hijo("bgColor").and_then(|c| self.color(c)).or_else(|| p.hijo("fgColor").and_then(|c| self.color(c))));
            let (c, _) = self.props_celda(relleno, d.hijo("border"), None, None);
            let datos = d.hijo("numFmt").and_then(|n| {
                let id = n.num::<u32>("numFmtId")?;
                if let Some(c) = n.atr("formatCode") {
                    self.formatos.entry(id).or_insert_with(|| c.to_string());
                }
                let nombre = format!("N{id}");
                let x = numeros::a_odf(&nombre, &self.codigo(id)?)?;
                comunes.push_str(&x);
                Some(nombre)
            });
            comunes.push_str(&format!("<style:style style:name=\"Excel_Condicional_{i}\" style:family=\"table-cell\" style:parent-style-name=\"Default\""));
            if let Some(dn) = datos {
                comunes.push_str(&format!(" style:data-style-name=\"{dn}\""));
            }
            comunes.push('>');
            if !c.is_empty() {
                comunes.push_str(&format!("<style:table-cell-properties{c}/>"));
            }
            if let Some(f) = f {
                let mut t = String::new();
                // In a conditional format only what changes counts.
                if f.negrita {
                    t.push_str(" fo:font-weight=\"bold\"");
                }
                if f.cursiva {
                    t.push_str(" fo:font-style=\"italic\"");
                }
                if f.subrayado.is_some() {
                    t.push_str(" style:text-underline-style=\"solid\"");
                }
                if f.tachado {
                    t.push_str(" style:text-line-through-style=\"solid\"");
                }
                if let Some(c) = f.color {
                    t.push_str(&format!(" fo:color=\"{}\"", hex(c)));
                }
                let _ = base;
                if !t.is_empty() {
                    comunes.push_str(&format!("<style:text-properties{t}/>"));
                }
            }
            comunes.push_str("</style:style>");
        }
        comunes.push_str(&self.named_styles_xml());
        let estilos = format!(
            "{X}<office:document-styles {NS} office:version=\"1.3\"><office:font-face-decls>{decl}</office:font-face-decls><office:styles><style:default-style style:family=\"table-cell\"><style:paragraph-properties style:tab-stop-distance=\"1.25cm\"/><style:text-properties{texto0}/></style:default-style><style:style style:name=\"Default\" style:family=\"table-cell\"{}>{}{}<style:text-properties{texto0}/></style:style>{comunes}</office:styles><office:automatic-styles>{auto_est}</office:automatic-styles><office:master-styles>{maestras}</office:master-styles></office:document-styles>",
            datos0.as_ref().map(|d| format!(" style:data-style-name=\"{d}\"")).unwrap_or_default(),
            if c0.is_empty() { String::new() } else { format!("<style:table-cell-properties{c0}/>") },
            if p0.is_empty() { String::new() } else { format!("<style:paragraph-properties{p0}/>") },
        );
        let ajustes = format!(
            "{X}<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.3\"><office:settings><config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item config:name=\"ViewId\" config:type=\"string\">view1</config:config-item><config:config-item-map-named config:name=\"Tables\">{}</config:config-item-map-named><config:config-item config:name=\"ActiveTable\" config:type=\"string\">{}</config:config-item><config:config-item config:name=\"ShowGrid\" config:type=\"boolean\">true</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>",
            self.vistas,
            escapado(&self.activa)
        );
        let mut manifiesto = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>");
        for (n, _) in &self.imagenes {
            let tipo = match n.rsplit('.').next().unwrap_or("") {
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "svg" => "image/svg+xml",
                "bmp" => "image/bmp",
                "emf" => "image/x-emf",
                "wmf" => "image/x-wmf",
                _ => "image/png",
            };
            manifiesto.push_str(&format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{tipo}\"/>", escapado(n)));
        }
        manifiesto.push_str("</manifest:manifest>");
        let meta = format!("{X}<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" office:version=\"1.3\"><office:meta><meta:generator>Oficina</meta:generator></office:meta></office:document-meta>");

        let mut z = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(tablas.len() / 6 + (1 << 16))));
        let mal = |e: &dyn std::fmt::Display| format!("No se pudo crear el ODS: {e}");
        let guardado = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let comprimido = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(1));
        // `mimetype` first and uncompressed, as the standard requires.
        z.start_file("mimetype", guardado).map_err(|e| mal(&e))?;
        z.write_all(b"application/vnd.oasis.opendocument.spreadsheet").map_err(|e| mal(&e))?;
        z.start_file("content.xml", comprimido).map_err(|e| mal(&e))?;
        z.write_all(contenido.as_bytes()).map_err(|e| mal(&e))?;
        z.write_all(tablas.as_bytes()).map_err(|e| mal(&e))?;
        z.write_all(fin.as_bytes()).map_err(|e| mal(&e))?;
        for (n, b) in [("styles.xml", estilos.as_bytes()), ("settings.xml", ajustes.as_bytes()), ("meta.xml", meta.as_bytes()), ("META-INF/manifest.xml", manifiesto.as_bytes())] {
            z.start_file(n, comprimido).map_err(|e| mal(&e))?;
            z.write_all(b).map_err(|e| mal(&e))?;
        }
        for (n, b) in &self.imagenes {
            z.start_file(n.as_str(), guardado).map_err(|e| mal(&e))?;
            z.write_all(b).map_err(|e| mal(&e))?;
        }
        let bytes = z.finish().map_err(|e| mal(&e))?.into_inner();
        Ok(Convertido { bytes, avisos: self.avisos })
    }
}

fn ooxml_saltar(l: &mut Lector<&[u8]>) -> Result<(), ooxml::Error> {
    let mut p = 1;
    while p > 0 {
        match l.sig()? {
            Ev::Abre => p += 1,
            Ev::Cierra => p -= 1,
            Ev::Fin => return Err(ooxml::Error::Danado("XML incompleto".into())),
            Ev::Texto => {}
        }
    }
    Ok(())
}

/// Position of the `sheetData` element in a sheet's XML: (start of its tag, end of its closing tag).
fn buscar_datos(b: &[u8]) -> (usize, usize) {
    let mut desde = 0;
    while let Some(i) = memchr::memmem::find(&b[desde..], b"sheetData").map(|i| i + desde) {
        // Backwards up to the `<` (with an optional namespace prefix).
        let mut a = i;
        while a > 0 && (b[a - 1].is_ascii_alphanumeric() || b[a - 1] == b':' || b[a - 1] == b'_') {
            a -= 1;
        }
        let siguiente = b.get(i + 9).copied();
        if a > 0 && b[a - 1] == b'<' && matches!(siguiente, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')) {
            let ini = a - 1;
            let nombre = &b[a..i + 9];
            let cierre_tag = match memchr::memchr(b'>', &b[i..]) {
                Some(k) => i + k,
                None => return (b.len(), b.len()),
            };
            if b[cierre_tag - 1] == b'/' {
                return (ini, cierre_tag + 1);
            }
            let mut cierre = Vec::with_capacity(nombre.len() + 3);
            cierre.extend_from_slice(b"</");
            cierre.extend_from_slice(nombre);
            let fin = memchr::memmem::rfind(&b[cierre_tag..], &cierre).map(|k| cierre_tag + k);
            return match fin.and_then(|f| memchr::memchr(b'>', &b[f..]).map(|k| f + k + 1)) {
                Some(f) => (ini, f),
                None => (ini, b.len()),
            };
        }
        desde = i + 9;
    }
    (b.len(), b.len())
}

fn umbral(v: &Nodo) -> (String, &'static str) {
    let val = v.atr("val").unwrap_or("0").to_string();
    let t = match v.atr("type").unwrap_or("num") {
        "min" => "minimum",
        "max" => "maximum",
        "percentile" => "percentile",
        "percent" => "percent",
        "formula" => "formula",
        _ => "number",
    };
    let val = if t == "formula" { formulas::a_odf(&val, 0, 0).map(|f| f.trim_start_matches("of:=").to_string()).unwrap_or(val) } else { val };
    (val, t)
}

fn base_datos(i: usize, hoja: &str, r: (u32, u32, u32, u32), a: &Nodo) -> String {
    let mut o = format!(
        "<table:database-range table:name=\"__Anonymous_Sheet_DB__{i}\" table:target-range-address=\"{}\" table:display-filter-buttons=\"true\"",
        escapado(&dir_rango(hoja, &r))
    );
    // Each column is a list of alternatives (OR), each a list of conditions (AND).
    let mut columnas: Vec<Vec<Vec<String>>> = vec![];
    let cond = |k: u32, op: &str, v: &str, extra: &str| {
        let numero = v.parse::<f64>().is_ok();
        format!(
            "<table:filter-condition table:field-number=\"{k}\" table:value=\"{}\" table:operator=\"{}\"{}{extra}",
            escapado(v),
            escapado(op),
            if numero { " table:data-type=\"number\"" } else { "" }
        )
    };
    for c in a.todos("filterColumn") {
        let Some(k) = c.num::<u32>("colId") else { continue };
        if let Some(f) = c.hijo("filters") {
            let vals: Vec<&str> = f.todos("filter").filter_map(|x| x.atr("val")).collect();
            let blanco = matches!(f.atr("blank"), Some("1" | "true"));
            // Blank cells go in the set as an empty value, as LibreOffice does.
            if vals.is_empty() && blanco {
                columnas.push(vec![vec![cond(k, "empty", "", "/>")]]);
            } else if !vals.is_empty() {
                let mut x = cond(k, "=", vals[0], ">");
                for v in vals.iter().chain(blanco.then_some(&"")) {
                    x.push_str(&format!("<table:filter-set-item table:value=\"{}\"/>", escapado(v)));
                }
                x.push_str("</table:filter-condition>");
                columnas.push(vec![vec![x]]);
            }
        } else if let Some(cf) = c.hijo("customFilters") {
            let mut v = vec![];
            for x in cf.todos("customFilter") {
                let t = x.atr("val").unwrap_or("");
                let (op, val) = match x.atr("operator").unwrap_or("equal") {
                    "notEqual" if t.is_empty() => ("!empty", String::new()),
                    "equal" if t.is_empty() => ("empty", String::new()),
                    "notEqual" if t.starts_with('*') && t.ends_with('*') && t.len() > 1 => ("does-not-contain", t.trim_matches('*').to_string()),
                    "equal" if t.starts_with('*') && t.ends_with('*') && t.len() > 1 => ("contains", t.trim_matches('*').to_string()),
                    "notEqual" if t.ends_with('*') && !t[..t.len() - 1].contains(['*', '?']) => ("does-not-begin-with", t.trim_end_matches('*').to_string()),
                    "notEqual" if t.starts_with('*') && !t[1..].contains(['*', '?']) => ("does-not-end-with", t.trim_start_matches('*').to_string()),
                    "equal" if t.ends_with('*') => ("begins-with", t.trim_end_matches('*').to_string()),
                    "equal" if t.starts_with('*') => ("ends-with", t.trim_start_matches('*').to_string()),
                    "equal" => ("=", t.to_string()),
                    "notEqual" => ("!=", t.to_string()),
                    "lessThan" => ("<", t.to_string()),
                    "lessThanOrEqual" => ("<=", t.to_string()),
                    "greaterThan" => (">", t.to_string()),
                    "greaterThanOrEqual" => (">=", t.to_string()),
                    _ => continue,
                };
                v.push(cond(k, op, &val, "/>"));
            }
            match (v.len(), matches!(cf.atr("and"), Some("1" | "true"))) {
                (0, _) => {}
                (_, true) | (1, _) => columnas.push(vec![v]),
                _ => columnas.push(v.into_iter().map(|x| vec![x]).collect()),
            }
        } else if let Some(t) = c.hijo("top10") {
            let op = match (matches!(t.atr("top"), Some("0" | "false")), matches!(t.atr("percent"), Some("1" | "true"))) {
                (false, false) => "top values",
                (true, false) => "bottom values",
                (false, true) => "top percent",
                (true, true) => "bottom percent",
            };
            if let Some(n) = t.atr("val") {
                columnas.push(vec![vec![cond(k, op, n, "/>")]]);
            }
        }
    }
    if columnas.is_empty() {
        o.push_str("/>");
        return o;
    }
    // AND across columns, as OR of ANDs (ODF has no other way to put an OR inside).
    let mut ramas: Vec<Vec<String>> = vec![vec![]];
    for c in &columnas {
        ramas = ramas.iter().flat_map(|r| c.iter().map(move |a| r.iter().chain(a).cloned().collect())).take(64).collect();
    }
    let y = |r: &[String]| if r.len() > 1 { format!("<table:filter-and>{}</table:filter-and>", r.concat()) } else { r.concat() };
    let f = match ramas.as_slice() {
        [una] => y(una),
        _ => format!("<table:filter-or>{}</table:filter-or>", ramas.iter().map(|r| y(r)).collect::<String>()),
    };
    o.push_str(&format!("><table:filter>{f}</table:filter></table:database-range>"));
    o
}

/// Excel header or footer (`&L…&C…&R…`) to ODF regions.
fn cabecera_odf(s: &str) -> String {
    let mut regiones: [String; 3] = Default::default();
    let mut r = 1;
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '&' && i + 1 < c.len() {
            let k = c[i + 1];
            i += 2;
            match k {
                'L' => r = 0,
                'C' => r = 1,
                'R' => r = 2,
                'P' => regiones[r].push_str("<text:page-number>1</text:page-number>"),
                'N' => regiones[r].push_str("<text:page-count>1</text:page-count>"),
                'A' => regiones[r].push_str("<text:sheet-name>???</text:sheet-name>"),
                'D' => regiones[r].push_str("<text:date>00/00/0000</text:date>"),
                'T' => regiones[r].push_str("<text:time>00:00:00</text:time>"),
                'F' => regiones[r].push_str("<text:title>???</text:title>"),
                '&' => regiones[r].push_str("&amp;"),
                '"' => {
                    // Font: up to the closing quote.
                    while i < c.len() && c[i] != '"' {
                        i += 1;
                    }
                    i += 1;
                }
                '0'..='9' => {
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                _ => {}
            }
            continue;
        }
        let mut b = [0u8; 4];
        esc(&mut regiones[r], c[i].encode_utf8(&mut b));
        i += 1;
    }
    let p = |t: &str| t.split("&#10;").map(|l| format!("<text:p>{l}</text:p>")).collect::<String>();
    if regiones[0].is_empty() && regiones[2].is_empty() {
        return format!("<style:region-center>{}</style:region-center>", p(&regiones[1]));
    }
    format!("<style:region-left>{}</style:region-left><style:region-center>{}</style:region-center><style:region-right>{}</style:region-right>", p(&regiones[0]), p(&regiones[1]), p(&regiones[2]))
}

/// Excel serial number to ODF ISO date.
fn fecha_iso(v: f64, f1904: bool) -> String {
    let base = if f1904 { super::dias(1904, 1, 1) } else { super::dias(1899, 12, 30) };
    let d = v.floor();
    let (y, m, dd) = civil(base + d as i64);
    let s = ((v - d) * 86400.).round() as i64;
    if s == 0 {
        format!("{y:04}-{m:02}-{dd:02}")
    } else {
        let s = s.min(86399);
        format!("{y:04}-{m:02}-{dd:02}T{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}

/// Days to an ISO 8601 duration (`PT36H00M00S`).
fn duracion(v: f64) -> String {
    let neg = v < 0.;
    let s = (v.abs() * 86400.).round() as i64;
    format!("{}PT{:02}H{:02}M{:02}S", if neg { "-" } else { "" }, s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn fechas() {
        assert_eq!(fecha_iso(45366., false), "2024-03-15");
        assert_eq!(fecha_iso(45366.5, false), "2024-03-15T12:00:00");
        assert_eq!(duracion(1.5), "PT36H00M00S");
        assert_eq!(duracion(-0.25), "-PT06H00M00S");
    }
    #[test]
    fn cabeceras() {
        assert_eq!(cabecera_odf("&CPágina &P"), "<style:region-center><text:p>Página <text:page-number>1</text:page-number></text:p></style:region-center>");
        assert!(cabecera_odf("&L&A&R&D").contains("<style:region-left><text:p><text:sheet-name>"));
    }
    #[test]
    fn busca_sheetdata() {
        let b = b"<worksheet><cols/><sheetData><row/></sheetData><mergeCells/></worksheet>";
        let (a, f) = buscar_datos(b);
        assert_eq!(&b[a..f], b"<sheetData><row/></sheetData>");
        let b = b"<x:worksheet><x:sheetData/><x:pageMargins/></x:worksheet>";
        let (a, f) = buscar_datos(b);
        assert_eq!(&b[a..f], b"<x:sheetData/>");
    }
    #[test]
    fn rangos() {
        assert_eq!(rango("A1:B3"), Some((0, 0, 2, 1)));
        assert_eq!(rango("$C:$C"), Some((0, 2, MAX_FILAS - 1, 2)));
        assert_eq!(rango("Hoja!$2:$3"), Some((1, 0, 2, MAX_COLS - 1)));
    }
}

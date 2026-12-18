//! Plantillas: las integradas, hechas aquí en código (nada de binarios en el repositorio), y las del
//! usuario, en su carpeta de plantillas (`xdg-user-dir TEMPLATES`, o `~/Plantillas`).
//!
//! Abrir una plantilla (`.dotx`, `.xltx`, `.potx`, `.ott`, `.ots`, `.otp`…) crea un documento nuevo sin
//! título basado en ella: guardar nunca la sobrescribe.
use crate::ajustes::Ajustes;
use ooxml::arbol::escapar as esc;
use ooxml::Paquete;
use std::path::{Path, PathBuf};

/// Más que esto no es una plantilla.
pub const MAX_PLANTILLA: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Folio,
    Abaco,
    Proyector,
}
impl Tipo {
    pub const TODOS: [Tipo; 3] = [Tipo::Folio, Tipo::Abaco, Tipo::Proyector];
    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Folio => "Folio (textos)",
            Tipo::Abaco => "Ábaco (hojas de cálculo)",
            Tipo::Proyector => "Proyector (presentaciones)",
        }
    }
    /// Extensión del documento que sale de una plantilla integrada.
    pub fn ext(self) -> &'static str {
        match self {
            Tipo::Folio => "docx",
            Tipo::Abaco => "xlsx",
            Tipo::Proyector => "pptx",
        }
    }
    pub fn de_ext(e: &str) -> Option<Tipo> {
        Some(match e.to_ascii_lowercase().as_str() {
            "docx" | "docm" | "dotx" | "dotm" | "odt" | "ott" => Tipo::Folio,
            "xlsx" | "xlsm" | "xltx" | "xltm" | "ods" | "ots" => Tipo::Abaco,
            "pptx" | "pptm" | "potx" | "potm" | "odp" | "otp" => Tipo::Proyector,
            _ => return None,
        })
    }
}

/// Cómo se dibuja la miniatura de una integrada.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Boceto {
    Carta,
    Curriculum,
    Informe,
    Fax,
    Factura,
    Presupuesto,
    Gastos,
    Horario,
    Clara,
    Oscura,
}
pub struct Integrada {
    pub nombre: &'static str,
    pub tipo: Tipo,
    pub boceto: Boceto,
}
pub const INTEGRADAS: [Integrada; 10] = [
    Integrada { nombre: "Carta formal", tipo: Tipo::Folio, boceto: Boceto::Carta },
    Integrada { nombre: "Currículum", tipo: Tipo::Folio, boceto: Boceto::Curriculum },
    Integrada { nombre: "Informe", tipo: Tipo::Folio, boceto: Boceto::Informe },
    Integrada { nombre: "Fax o nota", tipo: Tipo::Folio, boceto: Boceto::Fax },
    Integrada { nombre: "Factura", tipo: Tipo::Abaco, boceto: Boceto::Factura },
    Integrada { nombre: "Presupuesto", tipo: Tipo::Abaco, boceto: Boceto::Presupuesto },
    Integrada { nombre: "Gastos mensuales", tipo: Tipo::Abaco, boceto: Boceto::Gastos },
    Integrada { nombre: "Horario semanal", tipo: Tipo::Abaco, boceto: Boceto::Horario },
    Integrada { nombre: "Presentación clara", tipo: Tipo::Proyector, boceto: Boceto::Clara },
    Integrada { nombre: "Presentación oscura", tipo: Tipo::Proyector, boceto: Boceto::Oscura },
];

/// El documento de una plantilla integrada, con la letra y el nombre de las preferencias.
pub fn integrada(b: Boceto, a: &Ajustes) -> Vec<u8> {
    let (f, t, n) = (a.fuente(), a.tam(), a.nombre());
    let mut q = match b {
        Boceto::Carta => docx(&carta(&n), &f, t),
        Boceto::Curriculum => docx(&curriculum(&n), &f, t),
        Boceto::Informe => docx(&informe(&n), &f, t),
        Boceto::Fax => docx(&fax(&n), &f, t),
        Boceto::Factura => xlsx("Factura", &factura(&n, false), &f, t),
        Boceto::Presupuesto => xlsx("Presupuesto", &factura(&n, true), &f, t),
        Boceto::Gastos => xlsx("Gastos", &gastos(), &f, t),
        Boceto::Horario => xlsx("Horario", &horario(), &f, t),
        Boceto::Clara => pptx(false, &f, &n),
        Boceto::Oscura => pptx(true, &f, &n),
    };
    q.escribir().unwrap_or_default()
}
/// Blank RustyWriter document with the preferred font. With the default one, the usual blank.
pub fn documento_en_blanco(a: &Ajustes) -> Paquete {
    let mut q = documento::nuevo::plantilla();
    let (f, t) = (a.fuente(), a.tam());
    if f != crate::ajustes::FUENTE_DEFECTO || t != crate::ajustes::TAM_DEFECTO {
        if let Ok(s) = q.parte("word/styles.xml").map(|s| String::from_utf8_lossy(&s).into_owned()) {
            let f = esc(&f);
            let sz = (t * 2.).round().clamp(2., 800.) as u32;
            let s = s.replace("\"Calibri\"", &format!("\"{f}\"")).replace("<w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>", &format!("<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/>"));
            q.poner("word/styles.xml", s.into_bytes());
        }
    }
    q
}
/// Blank RustyCalc workbook with the preferred font.
pub fn libro_en_blanco(a: &Ajustes) -> Paquete {
    let mut q = hoja::nuevo::plantilla("Hoja1");
    let (f, t) = (a.fuente(), a.tam());
    if f != crate::ajustes::FUENTE_DEFECTO || t != crate::ajustes::TAM_DEFECTO {
        if let Ok(s) = q.parte("xl/styles.xml").map(|s| String::from_utf8_lossy(&s).into_owned()) {
            let s = s.replace("<sz val=\"11\"/>", &format!("<sz val=\"{}\"/>", (t * 2.).round() / 2.)).replace("<name val=\"Calibri\"/>", &format!("<name val=\"{}\"/>", esc(&f)));
            q.poner("xl/styles.xml", s.into_bytes());
        }
    }
    q
}

// ---------- Plantillas del usuario ----------

/// Carpeta de plantillas del usuario. No hace falta que exista.
pub fn carpeta() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)?;
    let d = std::env::var_os("XDG_TEMPLATES_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| {
        let conf = crate::ajustes::dir_config()?.parent()?.join("user-dirs.dirs");
        let s = std::fs::read_to_string(conf).ok()?;
        let l = s.lines().find_map(|l| l.trim().strip_prefix("XDG_TEMPLATES_DIR="))?;
        let v = l.trim().trim_matches('"');
        let v = v.strip_prefix("$HOME").map_or(PathBuf::from(v), |r| home.join(r.trim_start_matches('/')));
        v.is_absolute().then_some(v)
    });
    // Apuntar a la carpeta personal es la forma de desactivarla: entonces, la de siempre.
    Some(d.filter(|d| d != &home).unwrap_or_else(|| home.join("Plantillas")))
}
pub fn es_plantilla(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(e.as_str(), "dotx" | "dotm" | "xltx" | "xltm" | "potx" | "potm" | "ott" | "ots" | "otp")
}
pub struct Propia {
    pub ruta: PathBuf,
    pub nombre: String,
    pub tipo: Tipo,
}
/// Lo que hay en la carpeta de plantillas: plantillas y documentos que sirven de base.
pub fn del_usuario() -> Vec<Propia> {
    carpeta().map(|d| en(&d)).unwrap_or_default()
}
pub fn en(d: &Path) -> Vec<Propia> {
    let Ok(l) = std::fs::read_dir(d) else { return vec![] };
    let mut v: Vec<Propia> = l
        .flatten()
        .take(500)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()))
        .filter_map(|e| {
            let ruta = e.path();
            let tipo = Tipo::de_ext(&ruta.extension()?.to_string_lossy())?;
            let nombre = ruta.file_stem()?.to_string_lossy().into_owned();
            (!nombre.starts_with('.')).then_some(Propia { ruta, nombre, tipo })
        })
        .collect();
    v.sort_by(|a, b| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()));
    v.truncate(200);
    v
}

// ---------- Convertir entre plantilla y documento ----------

const CAMBIOS: [(&str, &str, &str, &str); 6] = [
    ("dotx", "docx", "wordprocessingml.template.main+xml", "wordprocessingml.document.main+xml"),
    ("dotm", "docm", "ms-word.template.macroEnabledTemplate.main+xml", "ms-word.document.macroEnabled.main+xml"),
    ("xltx", "xlsx", "spreadsheetml.template.main+xml", "spreadsheetml.sheet.main+xml"),
    ("xltm", "xlsm", "ms-excel.template.macroEnabled.main+xml", "ms-excel.sheet.macroEnabled.main+xml"),
    ("potx", "pptx", "presentationml.template.main+xml", "presentationml.presentation.main+xml"),
    ("potm", "pptm", "ms-powerpoint.template.macroEnabled.main+xml", "ms-powerpoint.presentation.macroEnabled.main+xml"),
];
fn tipos(b: Vec<u8>, de: &str, a: &str) -> Result<Vec<u8>, String> {
    let mut q = Paquete::de_bytes(b).map_err(|e| e.to_string())?;
    let t = q.parte("[Content_Types].xml").map_err(|e| e.to_string())?;
    let t = String::from_utf8(t).map_err(|_| "el archivo está dañado")?;
    if t.contains(de) {
        q.poner("[Content_Types].xml", t.replace(de, a).into_bytes());
    }
    q.escribir().map_err(|e| e.to_string())
}
/// Documento nuevo a partir de una plantilla: su contenido y la extensión que le toca.
pub fn a_documento(b: Vec<u8>, ext: &str) -> Result<(Vec<u8>, &'static str), String> {
    let ext = ext.to_ascii_lowercase();
    if let Some(c) = CAMBIOS.iter().find(|c| c.0 == ext || c.1 == ext) {
        return Ok((tipos(b, c.2, c.3)?, c.1));
    }
    let r = match ext.as_str() {
        "ott" | "odt" => odf::texto::a_docx(&b).map(|c| (c.bytes, "docx")),
        "ots" | "ods" => odf::hojas::a_xlsx(&b).map(|c| (c.bytes, "xlsx")),
        "otp" | "odp" => odf::laminas::a_pptx(&b).map(|c| (c.bytes, "pptx")),
        _ => return Err("no es una plantilla que se sepa abrir".into()),
    };
    r.map_err(|e| format!("no se puede leer la plantilla: {e}"))
}
/// Plantilla a partir de un documento: su contenido y su extensión.
pub fn a_plantilla(b: Vec<u8>, ext: &str) -> Result<(Vec<u8>, &'static str), String> {
    let ext = ext.to_ascii_lowercase();
    let c = CAMBIOS.iter().find(|c| c.1 == ext || c.0 == ext).ok_or("este documento no se puede guardar como plantilla")?;
    Ok((tipos(b, c.3, c.2)?, c.0))
}

// ---------- Fechas ----------

/// Año, mes y día de hoy, en hora local.
pub fn hoy() -> (i64, u32, u32) {
    let s = crate::recuperacion::ahora() as i64;
    civil((s + ooxml::desfase_local(s)).div_euclid(86_400))
}
/// Días desde 1970 a fecha (algoritmo de Howard Hinnant).
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
const MESES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
pub fn fecha_larga() -> String {
    let (a, m, d) = hoy();
    format!("{d} de {} de {a}", MESES[(m - 1) as usize % 12])
}
/// Número de serie de hoy en una hoja de cálculo (días desde el 30-12-1899).
fn serie_hoy() -> f64 {
    let s = crate::recuperacion::ahora() as i64;
    ((s + ooxml::desfase_local(s)).div_euclid(86_400) + 25_569) as f64
}

// ---------- Folio ----------

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const P: &str = "http://schemas.openxmlformats.org/package/2006";
const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn docx(cuerpo: &str, fuente: &str, tam: f32) -> Paquete {
    let t = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let f = esc(fuente);
    let sz = (tam * 2.).round().clamp(2., 800.) as u32;
    // Los tamaños de los títulos van en proporción a la letra normal.
    let x = |k: f32| ((sz as f32 * k).round() as u32).max(2);
    let estilo = |id: &str, nombre: &str, ppr: &str, rpr: &str| {
        format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{nombre}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>")
    };
    let estilos = [
        estilo("Title", "Title", "<w:spacing w:after=\"80\"/><w:contextualSpacing/>", &format!("<w:color w:val=\"1F3864\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(2.5))),
        estilo("Subtitle", "Subtitle", "<w:spacing w:after=\"160\"/>", &format!("<w:color w:val=\"595959\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(1.27))),
        estilo("Heading1", "heading 1", "<w:keepNext/><w:keepLines/><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"8EAADB\"/></w:pBdr><w:spacing w:before=\"320\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/>", &format!("<w:b/><w:bCs/><w:color w:val=\"1F3864\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(1.45))),
        estilo("Heading2", "heading 2", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"1\"/>", &format!("<w:b/><w:bCs/><w:color w:val=\"2F5496\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(1.18))),
    ]
    .concat();
    let numeracion = format!("{X}<w:numbering xmlns:w=\"{W}\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"•\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>");
    Paquete::nuevo(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{t}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{t}.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"{t}.numbering+xml\"/></Types>")),
        ("_rels/.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/></Relationships>")),
        ("word/document.xml", &format!("{X}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{cuerpo}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
        ("word/styles.xml", &format!("{X}<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/><w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/><w:lang w:val=\"es-ES\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{estilos}</w:styles>")),
        ("word/numbering.xml", &numeracion),
    ])
}

/// Párrafo con estilo (o sin él), propiedades y un texto con sus propiedades de letra.
fn par(estilo: &str, ppr: &str, rpr: &str, t: &str) -> String {
    let e = if estilo.is_empty() { String::new() } else { format!("<w:pStyle w:val=\"{estilo}\"/>") };
    let ppr = if e.is_empty() && ppr.is_empty() { String::new() } else { format!("<w:pPr>{e}{ppr}</w:pPr>") };
    if t.is_empty() {
        return format!("<w:p>{ppr}</w:p>");
    }
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    format!("<w:p>{ppr}<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", esc(t))
}
fn p(t: &str) -> String {
    par("", "", "", t)
}
fn derecha(t: &str) -> String {
    par("", "<w:spacing w:after=\"0\"/><w:jc w:val=\"right\"/>", "", t)
}
fn junto(t: &str) -> String {
    par("", "<w:spacing w:after=\"0\"/>", "", t)
}
fn just(t: &str) -> String {
    par("", "<w:jc w:val=\"both\"/>", "", t)
}
fn vineta(t: &str) -> String {
    par("", "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr><w:spacing w:after=\"60\"/>", "", t)
}
/// Tabla con bordes finos; la primera fila, en negrita y con fondo si `cabecera`.
fn tabla(anchos: &[u32], filas: &[&[&str]], cabecera: bool) -> String {
    let b = |n: &str| format!("<w:{n} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"A6A6A6\"/>");
    let bordes = ["top", "left", "bottom", "right", "insideH", "insideV"].map(b).concat();
    let total: u32 = anchos.iter().sum();
    let mut s = format!("<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/><w:tblBorders>{bordes}</w:tblBorders><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"108\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>");
    anchos.iter().for_each(|w| s.push_str(&format!("<w:gridCol w:w=\"{w}\"/>")));
    s.push_str("</w:tblGrid>");
    for (i, f) in filas.iter().enumerate() {
        s.push_str("<w:tr>");
        for (k, t) in f.iter().enumerate() {
            let w = anchos.get(k).copied().unwrap_or(1000);
            let cab = cabecera && i == 0;
            let fondo = if cab { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"D9E2F3\"/>" } else { "" };
            let rpr = if cab || !cabecera && k == 0 { "<w:b/><w:bCs/>" } else { "" };
            s.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{fondo}</w:tcPr>{}</w:tc>", par("", "<w:spacing w:before=\"40\" w:after=\"40\"/>", rpr, t)));
        }
        s.push_str("</w:tr>");
    }
    s + "</w:tbl>"
}

fn carta(nombre: &str) -> String {
    [
        derecha(nombre),
        derecha("[Dirección]"),
        derecha("[Código postal y ciudad]"),
        derecha("[Teléfono] · [Correo electrónico]"),
        p(""),
        junto("[Nombre del destinatario]"),
        junto("[Cargo]"),
        junto("[Empresa o institución]"),
        junto("[Dirección]"),
        junto("[Código postal y ciudad]"),
        p(""),
        par("", "<w:jc w:val=\"right\"/>", "", &format!("[Ciudad], a {}", fecha_larga())),
        p(""),
        par("", "", "<w:b/><w:bCs/>", "Asunto: [motivo de la carta]"),
        p("Estimado/a Sr./Sra. [apellido]:"),
        just("[Primer párrafo: preséntese y explique en pocas líneas el motivo por el que escribe.]"),
        just("[Segundo párrafo: desarrolle la información, la petición o la propuesta con los datos necesarios.]"),
        just("[Párrafo final: agradezca la atención e indique cómo puede ponerse en contacto con usted.]"),
        p("Atentamente,"),
        p(""),
        p(""),
        p(nombre),
    ]
    .concat()
}
fn curriculum(nombre: &str) -> String {
    let puesto = |a: &str, b: &str| [par("Heading2", "", "", a), par("", "<w:spacing w:after=\"60\"/>", "<w:i/><w:iCs/><w:color w:val=\"595959\"/>", b)].concat();
    [
        par("Title", "", "", nombre),
        par("Subtitle", "<w:spacing w:after=\"60\"/>", "", "[Profesión o puesto al que optas]"),
        p("[Teléfono] · [Correo electrónico] · [Ciudad] · [Web o perfil profesional]"),
        par("Heading1", "", "", "Perfil"),
        just("[Dos o tres líneas sobre quién eres, qué sabes hacer bien y qué buscas.]"),
        par("Heading1", "", "", "Experiencia"),
        puesto("[Puesto], [Empresa]", "[Mes y año de inicio] - [Mes y año de fin o «actualidad»] · [Ciudad]"),
        vineta("[Logro o responsabilidad, mejor con cifras]"),
        vineta("[Otro logro o responsabilidad]"),
        puesto("[Puesto anterior], [Empresa]", "[Fechas] · [Ciudad]"),
        vineta("[Logro o responsabilidad]"),
        par("Heading1", "", "", "Formación"),
        puesto("[Título]", "[Centro] · [Año]"),
        par("Heading1", "", "", "Idiomas"),
        vineta("Castellano: nativo"),
        vineta("[Idioma]: [nivel, por ejemplo B2]"),
        par("Heading1", "", "", "Habilidades"),
        vineta("[Herramientas, programas o conocimientos técnicos]"),
        vineta("[Habilidades personales]"),
    ]
    .concat()
}
fn informe(nombre: &str) -> String {
    [
        par("Title", "", "", "[Título del informe]"),
        par("Subtitle", "", "", "[Subtítulo, departamento o proyecto]"),
        p(&format!("{nombre} · {}", fecha_larga())),
        par("Heading1", "", "", "1. Resumen"),
        just("[Resume en un párrafo el objetivo, lo encontrado y lo que se recomienda.]"),
        par("Heading1", "", "", "2. Introducción"),
        just("[Contexto: por qué se hace este informe y qué abarca.]"),
        par("Heading1", "", "", "3. Desarrollo"),
        par("Heading2", "", "", "3.1. [Apartado]"),
        just("[Datos, análisis y explicaciones.]"),
        tabla(&[3000, 2000, 4072], &[&["Concepto", "Valor", "Comentario"], &["[Concepto]", "[Valor]", "[Comentario]"], &["[Concepto]", "[Valor]", "[Comentario]"], &["[Concepto]", "[Valor]", "[Comentario]"]], true),
        p(""),
        par("Heading2", "", "", "3.2. [Apartado]"),
        just("[Datos, análisis y explicaciones.]"),
        par("Heading1", "", "", "4. Conclusiones"),
        just("[Lo que se concluye del análisis.]"),
        par("Heading1", "", "", "5. Recomendaciones"),
        vineta("[Primera recomendación]"),
        vineta("[Segunda recomendación]"),
    ]
    .concat()
}
fn fax(nombre: &str) -> String {
    let fecha = fecha_larga();
    [
        par("Title", "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"12\" w:space=\"4\" w:color=\"1F3864\"/></w:pBdr><w:spacing w:after=\"240\"/>", "<w:b/><w:bCs/>", "Fax o nota"),
        tabla(&[2200, 6872], &[&["Para:", "[Nombre y empresa]"], &["De:", nombre], &["Fax o teléfono:", "[Número]"], &["Fecha:", &fecha], &["Asunto:", "[Asunto]"], &["Páginas:", "[Número, incluida esta]"]], false),
        p(""),
        p("☐ Urgente     ☐ Para revisar     ☐ Responder     ☐ Para su información"),
        par("Heading1", "", "", "Mensaje"),
        just("[Escriba aquí el mensaje.]"),
    ]
    .concat()
}

// ---------- Ábaco ----------

/// Contenido de una celda: texto, número, o fórmula con su resultado ya calculado.
enum V {
    T(String),
    N(f64),
    F(String, Res),
}
/// Resultado guardado de una fórmula: así se ve bien en cualquier programa sin recalcular.
enum Res {
    N(f64),
    Vacio,
}
#[derive(Default)]
struct Hoja {
    celdas: Vec<(u32, u32, V, u32)>,
    anchos: Vec<(u32, f32)>,
    combinadas: Vec<&'static str>,
    /// Filas y columnas inmovilizadas.
    fijas: Option<(u32, u32)>,
    sin_cuadricula: bool,
    horizontal: bool,
}
impl Hoja {
    fn t(&mut self, f: u32, c: u32, s: &str, e: u32) {
        self.celdas.push((f, c, V::T(s.into()), e));
    }
    fn n(&mut self, f: u32, c: u32, v: f64, e: u32) {
        self.celdas.push((f, c, V::N(v), e));
    }
    fn f(&mut self, f: u32, c: u32, s: impl Into<String>, r: Res, e: u32) {
        self.celdas.push((f, c, V::F(s.into(), r), e));
    }
    /// Celda vacía, pero con formato (bordes, moneda…).
    fn v(&mut self, f: u32, c: u32, e: u32) {
        self.celdas.push((f, c, V::T(String::new()), e));
    }
    fn xml(&self) -> String {
        let mut c: Vec<&(u32, u32, V, u32)> = self.celdas.iter().collect();
        c.sort_by_key(|x| (x.0, x.1));
        let mut s = String::from("<sheetData>");
        let mut fila = None;
        for (f, k, v, e) in c {
            if fila != Some(*f) {
                if fila.is_some() {
                    s.push_str("</row>");
                }
                s.push_str(&format!("<row r=\"{}\">", f + 1));
                fila = Some(*f);
            }
            let r = format!("{}{}", hoja::letras(*k), f + 1);
            let st = if *e > 0 { format!(" s=\"{e}\"") } else { String::new() };
            s.push_str(&match v {
                V::T(t) if t.is_empty() => format!("<c r=\"{r}\"{st}/>"),
                V::T(t) => format!("<c r=\"{r}\"{st} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(t)),
                V::N(n) => format!("<c r=\"{r}\"{st}><v>{n}</v></c>"),
                V::F(x, Res::N(n)) => format!("<c r=\"{r}\"{st}><f>{}</f><v>{n}</v></c>", esc(x)),
                V::F(x, Res::Vacio) => format!("<c r=\"{r}\"{st} t=\"str\"><f>{}</f><v></v></c>", esc(x)),
            });
        }
        if fila.is_some() {
            s.push_str("</row>");
        }
        s.push_str("</sheetData>");
        let cols: String = self.anchos.iter().map(|(c, w)| format!("<col min=\"{0}\" max=\"{0}\" width=\"{w}\" customWidth=\"1\"/>", c + 1)).collect();
        let cols = if cols.is_empty() { cols } else { format!("<cols>{cols}</cols>") };
        let comb = if self.combinadas.is_empty() {
            String::new()
        } else {
            format!("<mergeCells count=\"{}\">{}</mergeCells>", self.combinadas.len(), self.combinadas.iter().map(|m| format!("<mergeCell ref=\"{m}\"/>")).collect::<String>())
        };
        let cuad = if self.sin_cuadricula { " showGridLines=\"0\"" } else { "" };
        let panel = match self.fijas {
            Some((f, c)) => {
                let tl = format!("{}{}", hoja::letras(c), f + 1);
                let xs = if c > 0 { format!(" xSplit=\"{c}\"") } else { String::new() };
                format!("<pane{xs} ySplit=\"{f}\" topLeftCell=\"{tl}\" activePane=\"bottomRight\" state=\"frozen\"/><selection pane=\"bottomRight\" activeCell=\"{tl}\" sqref=\"{tl}\"/>")
            }
            None => String::new(),
        };
        let pagina = if self.horizontal { "<pageSetup paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/>" } else { "<pageSetup paperSize=\"9\" orientation=\"portrait\"/>" };
        let ajuste = if self.horizontal { "<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>" } else { "" };
        format!("{X}<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\">{ajuste}<sheetViews><sheetView{cuad} workbookViewId=\"0\">{panel}</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>{cols}{s}{comb}<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>{pagina}</worksheet>")
    }
}
const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
// Estilos de celda de las plantillas (índices de `cellXfs`).
const NEGRITA: u32 = 1;
const TITULO: u32 = 2;
const CABECERA: u32 = 3;
const CAJA: u32 = 4;
const EUROS: u32 = 5;
const TOTAL: u32 = 6;
const FECHA: u32 = 7;
const HORA: u32 = 8;
const PORCIENTO: u32 = 9;
const ETIQUETA: u32 = 10;
const NOTA: u32 = 11;
const SUAVE: u32 = 12;

fn xlsx(nombre: &str, h: &Hoja, fuente: &str, tam: f32) -> Paquete {
    let f = esc(fuente);
    let tam = (tam * 2.).round() / 2.;
    let letra = |extra: &str, k: f32| format!("<font>{extra}<sz val=\"{}\"/><name val=\"{f}\"/><family val=\"2\"/></font>", (tam * k).round().max(1.));
    let fuentes = [
        letra("<color rgb=\"FF000000\"/>", 1.),
        letra("<b/><color rgb=\"FF000000\"/>", 1.),
        letra("<b/><color rgb=\"FF1F3864\"/>", 1.6),
        letra("<b/><color rgb=\"FFFFFFFF\"/>", 1.),
        letra("<i/><color rgb=\"FF595959\"/>", 0.9),
    ]
    .concat();
    let fino = "<left style=\"thin\"><color rgb=\"FFBFBFBF\"/></left><right style=\"thin\"><color rgb=\"FFBFBFBF\"/></right><top style=\"thin\"><color rgb=\"FFBFBFBF\"/></top><bottom style=\"thin\"><color rgb=\"FFBFBFBF\"/></bottom><diagonal/>";
    let xf = |num: u32, font: u32, fill: u32, border: u32, alin: &str| {
        let a = if alin.is_empty() { String::new() } else { format!("<alignment {alin}/>") };
        let ap = if a.is_empty() { "" } else { " applyAlignment=\"1\"" };
        format!("<xf numFmtId=\"{num}\" fontId=\"{font}\" fillId=\"{fill}\" borderId=\"{border}\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"{ap}>{a}</xf>")
    };
    let xfs = [
        xf(0, 0, 0, 0, ""),
        xf(0, 1, 0, 0, ""),
        xf(0, 2, 0, 0, ""),
        xf(0, 3, 2, 1, "horizontal=\"center\" vertical=\"center\""),
        xf(0, 0, 0, 1, ""),
        xf(164, 0, 0, 1, ""),
        xf(164, 1, 3, 1, ""),
        xf(165, 0, 0, 1, "horizontal=\"left\""),
        xf(166, 1, 3, 1, "horizontal=\"center\""),
        xf(9, 0, 0, 1, ""),
        xf(0, 1, 0, 0, "horizontal=\"right\""),
        xf(0, 4, 0, 0, ""),
        xf(0, 1, 3, 1, ""),
    ];
    let estilos = format!(
        "{X}<styleSheet xmlns=\"{M}\"><numFmts count=\"3\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\\ &quot;€&quot;\"/><numFmt numFmtId=\"165\" formatCode=\"dd/mm/yyyy\"/><numFmt numFmtId=\"166\" formatCode=\"hh:mm\"/></numFmts><fonts count=\"5\">{fuentes}</fonts><fills count=\"4\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF1F3864\"/><bgColor indexed=\"64\"/></patternFill></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFDDEBF7\"/><bgColor indexed=\"64\"/></patternFill></fill></fills><borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border>{fino}</border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
        xfs.len(),
        xfs.concat()
    );
    let mut q = hoja::nuevo::plantilla(nombre);
    q.poner("xl/styles.xml", estilos.into_bytes());
    q.poner("xl/worksheets/sheet1.xml", h.xml().into_bytes());
    // Que Excel y LibreOffice recalculen al abrir, por si acaso.
    if let Ok(w) = q.parte("xl/workbook.xml").map(|w| String::from_utf8_lossy(&w).into_owned()) {
        q.poner("xl/workbook.xml", w.replace("</workbook>", "<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>").into_bytes());
    }
    q
}
fn celda(f: u32, c: u32) -> String {
    format!("{}{}", hoja::letras(c), f + 1)
}

/// Factura, o presupuesto con descuento por línea.
fn factura(nombre: &str, presupuesto: bool) -> Hoja {
    let mut h = Hoja { sin_cuadricula: true, ..Default::default() };
    // Columnas: concepto, cantidad, precio, [descuento], importe.
    let imp = if presupuesto { 4 } else { 3 };
    h.anchos = if presupuesto { vec![(0, 40.), (1, 10.), (2, 15.), (3, 11.), (4, 16.)] } else { vec![(0, 46.), (1, 10.), (2, 16.), (3, 17.)] };
    h.t(0, 0, if presupuesto { "PRESUPUESTO" } else { "FACTURA" }, TITULO);
    h.t(0, imp - 1, if presupuesto { "Número" } else { "Nº de factura" }, ETIQUETA);
    h.t(0, imp, if presupuesto { "[P-2026-001]" } else { "[2026-001]" }, CAJA);
    h.t(1, imp - 1, "Fecha", ETIQUETA);
    let hoy = serie_hoy();
    h.n(1, imp, hoy, FECHA);
    if presupuesto {
        h.t(2, imp - 1, "Válido hasta", ETIQUETA);
        h.f(2, imp, format!("{}+30", celda(1, imp)), Res::N(hoy + 30.), FECHA);
    }
    h.t(3, 0, nombre, NEGRITA);
    for (i, s) in ["[NIF]", "[Dirección]", "[Código postal y ciudad]", "[Teléfono] · [Correo electrónico]"].iter().enumerate() {
        h.t(4 + i as u32, 0, s, 0);
    }
    h.t(9, 0, "Cliente", NEGRITA);
    for (i, s) in ["[Nombre o razón social]", "[NIF]", "[Dirección]", "[Código postal y ciudad]"].iter().enumerate() {
        h.t(10 + i as u32, 0, s, 0);
    }
    let cab = 15;
    let mut titulos = vec!["Concepto", "Cantidad", "Precio unitario"];
    if presupuesto {
        titulos.push("Dto.");
    }
    titulos.push("Importe");
    for (k, s) in titulos.iter().enumerate() {
        h.t(cab, k as u32, s, CABECERA);
    }
    let (a, z) = (cab + 1, cab + 12);
    for f in a..=z {
        h.v(f, 0, CAJA);
        h.v(f, 1, CAJA);
        h.v(f, 2, EUROS);
        let (b, c) = (celda(f, 1), celda(f, 2));
        let formula = if presupuesto {
            h.v(f, 3, PORCIENTO);
            format!("IF({b}=\"\",\"\",{b}*{c}*(1-{}))", celda(f, 3))
        } else {
            format!("IF({b}=\"\",\"\",{b}*{c})")
        };
        h.f(f, imp, formula, Res::Vacio, EUROS);
    }
    let base = z + 2;
    let col = |f| celda(f, imp);
    h.t(base, imp - 1, "Base imponible", ETIQUETA);
    h.f(base, imp, format!("SUM({}:{})", col(a), col(z)), Res::N(0.), EUROS);
    h.t(base + 1, imp - 2, "IVA", ETIQUETA);
    h.n(base + 1, imp - 1, 0.21, PORCIENTO);
    h.f(base + 1, imp, format!("{}*{}", col(base), celda(base + 1, imp - 1)), Res::N(0.), EUROS);
    let mut fin = base + 2;
    if !presupuesto {
        h.t(fin, imp - 2, "Retención IRPF", ETIQUETA);
        h.n(fin, imp - 1, 0., PORCIENTO);
        h.f(fin, imp, format!("-{}*{}", col(base), celda(fin, imp - 1)), Res::N(0.), EUROS);
        fin += 1;
    }
    h.t(fin, imp - 1, "TOTAL", ETIQUETA);
    h.f(fin, imp, format!("SUM({}:{})", col(base), col(fin - 1)), Res::N(0.), TOTAL);
    let notas: &[&str] = if presupuesto {
        &["Condiciones: [plazo de entrega, forma de pago, garantía…]", "Aceptado por el cliente (firma y fecha):"]
    } else {
        &["Forma de pago: [transferencia a la cuenta ES00 0000 0000 0000 0000 0000]", "Vencimiento: [30 días desde la fecha de la factura]"]
    };
    for (i, s) in notas.iter().enumerate() {
        h.t(fin + 2 + i as u32, 0, s, NOTA);
    }
    h
}
fn gastos() -> Hoja {
    let mut h = Hoja { fijas: Some((3, 1)), horizontal: true, ..Default::default() };
    const MES: [&str; 12] = ["Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic"];
    h.t(0, 0, &format!("Gastos mensuales {}", hoy().0), TITULO);
    h.t(1, 0, "Escribe ingresos y gastos de cada mes: los totales, la media y el ahorro se calculan solos.", NOTA);
    h.anchos = vec![(0, 28.)];
    h.anchos.extend((1..=12).map(|c| (c, 10.5)));
    h.anchos.extend([(13, 12.), (14, 11.)]);
    h.t(2, 0, "Categoría", CABECERA);
    for (i, m) in MES.iter().enumerate() {
        h.t(2, 1 + i as u32, m, CABECERA);
    }
    h.t(2, 13, "Total", CABECERA);
    h.t(2, 14, "Media", CABECERA);
    let fila = |h: &mut Hoja, f: u32, nombre: &str, e: u32| {
        h.t(f, 0, nombre, e);
        (1..=12).for_each(|c| h.v(f, c, EUROS));
        h.f(f, 13, format!("SUM({}:{})", celda(f, 1), celda(f, 12)), Res::N(0.), TOTAL);
        h.f(f, 14, format!("{}/12", celda(f, 13)), Res::N(0.), EUROS);
    };
    fila(&mut h, 3, "Ingresos", SUAVE);
    h.t(5, 0, "Gastos", NEGRITA);
    let cats = ["Vivienda (alquiler o hipoteca)", "Luz", "Agua", "Gas", "Internet y teléfono", "Comida", "Transporte", "Seguros", "Salud", "Educación", "Ocio", "Otros"];
    let (a, z) = (6, 6 + cats.len() as u32 - 1);
    for (i, c) in cats.iter().enumerate() {
        fila(&mut h, a + i as u32, c, CAJA);
    }
    let (tg, ah, pc) = (z + 1, z + 2, z + 3);
    h.t(tg, 0, "Total gastos", SUAVE);
    h.t(ah, 0, "Ahorro", SUAVE);
    h.t(pc, 0, "% de ahorro", SUAVE);
    for c in 1..=13 {
        h.f(tg, c, format!("SUM({}:{})", celda(a, c), celda(z, c)), Res::N(0.), TOTAL);
        h.f(ah, c, format!("{}-{}", celda(3, c), celda(tg, c)), Res::N(0.), TOTAL);
        h.f(pc, c, format!("IF({0}=0,\"\",{1}/{0})", celda(3, c), celda(ah, c)), Res::Vacio, PORCIENTO);
    }
    h.f(tg, 14, format!("{}/12", celda(tg, 13)), Res::N(0.), EUROS);
    h.f(ah, 14, format!("{}/12", celda(ah, 13)), Res::N(0.), EUROS);
    h
}
fn horario() -> Hoja {
    let mut h = Hoja { fijas: Some((3, 1)), horizontal: true, ..Default::default() };
    h.t(0, 0, "Horario semanal", TITULO);
    h.t(1, 0, "Semana del [fecha]", NOTA);
    h.anchos = vec![(0, 9.)];
    h.anchos.extend((1..=7).map(|c| (c, 17.)));
    h.t(2, 0, "Hora", CABECERA);
    for (i, d) in ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo"].iter().enumerate() {
        h.t(2, 1 + i as u32, d, CABECERA);
    }
    // Cambiar la primera hora mueve todas las demás.
    let (a, n) = (3, 14);
    h.n(a, 0, 8. / 24., HORA);
    for i in 1..n {
        h.f(a + i, 0, format!("{}+1/24", celda(a + i - 1, 0)), Res::N((8 + i) as f64 / 24.), HORA);
    }
    for f in a..a + n {
        (1..=7).for_each(|c| h.v(f, c, CAJA));
    }
    let tot = a + n + 1;
    h.t(tot, 0, "Ocupadas", ETIQUETA);
    for c in 1..=7 {
        h.f(tot, c, format!("COUNTA({}:{})", celda(a, c), celda(a + n - 1, c)), Res::N(0.), SUAVE);
    }
    h
}

// ---------- Proyector ----------

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PP: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

fn pptx(oscura: bool, fuente: &str, nombre: &str) -> Paquete {
    let t = "application/vnd.openxmlformats-officedocument";
    let f = esc(fuente);
    let ns = format!("xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{PP}\"");
    let grupo = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
    let ph = |id: u32, nombre: &str, tipo: &str, caja: Option<(u64, u64, u64, u64)>, cuerpo: &str, lst: &str, ancla: &str| {
        let xfrm = caja.map_or(String::new(), |(x, y, w, h)| format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>"));
        let ancla = if ancla.is_empty() { String::new() } else { format!(" anchor=\"{ancla}\"") };
        format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{nombre}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {tipo}/></p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr{ancla}/><a:lstStyle>{lst}</a:lstStyle>{cuerpo}</p:txBody></p:sp>")
    };
    let texto = |s: &str| format!("<a:p><a:r><a:rPr lang=\"es-ES\" dirty=\"0\"/><a:t>{}</a:t></a:r></a:p>", esc(s));
    let (fondo, acento, mapa) = if oscura {
        ("1E2430", "4FA3E0", "bg1=\"dk1\" tx1=\"lt1\" bg2=\"dk2\" tx2=\"lt2\"")
    } else {
        ("FFFFFF", "1F6FD4", "bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\"")
    };
    let barra = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"10\" name=\"Franja\"/><p:cNvSpPr/><p:nvPr userDrawn=\"1\"/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"6705600\"/><a:ext cx=\"12192000\" cy=\"152400\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"{acento}\"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>");
    let maestro = format!(
        "{X}<p:sldMaster {ns}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{fondo}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{grupo}{}{}{barra}</p:spTree></p:cSld><p:clrMap {mapa} accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/><p:sldLayoutId id=\"2147483650\" r:id=\"rId2\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\"><a:spcBef><a:spcPct val=\"0\"/></a:spcBef><a:buNone/><a:defRPr sz=\"4000\" b=\"1\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mj-lt\"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr marL=\"228600\" indent=\"-228600\" algn=\"l\"><a:spcBef><a:spcPts val=\"1000\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/><a:defRPr sz=\"2400\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr><a:lvl2pPr marL=\"685800\" indent=\"-228600\" algn=\"l\"><a:spcBef><a:spcPts val=\"500\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"–\"/><a:defRPr sz=\"2000\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl2pPr></p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz=\"1800\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>",
        ph(2, "Título", "type=\"title\"", Some((838200, 365125, 10515600, 1325563)), &texto("Haz clic para escribir el título"), "", "ctr"),
        ph(3, "Texto", "type=\"body\" idx=\"1\"", Some((838200, 1825625, 10515600, 4351338)), &texto("Haz clic para escribir el texto"), "", ""),
    );
    let centrado = |sz: u32, b: bool| format!("<a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"ctr\"><a:buNone/><a:defRPr sz=\"{sz}\"{}/></a:lvl1pPr>", if b { " b=\"1\"" } else { "" });
    let portada = |titulo: &str, sub: &str| {
        [
            ph(2, "Título", "type=\"ctrTitle\"", Some((1524000, 1600200, 9144000, 1905000)), &texto(titulo), &centrado(5400, true), "b"),
            ph(3, "Subtítulo", "type=\"subTitle\" idx=\"1\"", Some((1524000, 3657600, 9144000, 1295400)), &texto(sub), &centrado(2400, false), "t"),
        ]
        .concat()
    };
    let diseno = |tipo: &str, nombre: &str, formas: &str| format!("{X}<p:sldLayout {ns} type=\"{tipo}\" preserve=\"1\"><p:cSld name=\"{nombre}\"><p:spTree>{grupo}{formas}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>");
    let d1 = diseno("title", "Diapositiva de título", &portada("Haz clic para escribir el título", "Haz clic para escribir el subtítulo"));
    let d2 = diseno("obj", "Título y contenido", &[ph(2, "Título", "type=\"title\"", None, &texto("Haz clic para escribir el título"), "", ""), ph(3, "Contenido", "idx=\"1\"", None, &texto("Haz clic para escribir el texto"), "", "")].concat());
    let diapo = format!("{X}<p:sld {ns}><p:cSld><p:spTree>{grupo}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", portada("Título de la presentación", &format!("{nombre} · {}", fecha_larga())));
    let color = |n: &str, v: &str| format!("<a:{n}><a:srgbClr val=\"{v}\"/></a:{n}>");
    let colores = [
        color("dk1", "000000"),
        color("lt1", "FFFFFF"),
        color("dk2", "1F3864"),
        color("lt2", "E7E6E6"),
        color("accent1", acento),
        color("accent2", "ED7D31"),
        color("accent3", "A5A5A5"),
        color("accent4", "FFC000"),
        color("accent5", "5B9BD5"),
        color("accent6", "70AD47"),
        color("hlink", "0563C1"),
        color("folHlink", "954F72"),
    ]
    .concat();
    let relleno = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let linea = |w: u32| format!("<a:ln w=\"{w}\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>");
    let tema = format!(
        "{X}<a:theme xmlns:a=\"{A}\" name=\"Oficina\"><a:themeElements><a:clrScheme name=\"Oficina\">{colores}</a:clrScheme><a:fontScheme name=\"Oficina\"><a:majorFont><a:latin typeface=\"{f}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"{f}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Oficina\"><a:fillStyleLst>{relleno}{relleno}{relleno}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{relleno}{relleno}{relleno}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        linea(6350),
        linea(12700),
        linea(19050)
    );
    let rel = |id: u32, tipo: &str, destino: &str| format!("<Relationship Id=\"rId{id}\" Type=\"{R}/{tipo}\" Target=\"{destino}\"/>");
    let rels = |v: &[String]| format!("{X}<Relationships xmlns=\"{P}/relationships\">{}</Relationships>", v.concat());
    let pml = format!("{t}.presentationml");
    Paquete::nuevo(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"{pml}.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"{pml}.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"{pml}.slideLayout+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout2.xml\" ContentType=\"{pml}.slideLayout+xml\"/><Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"{pml}.slide+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"{t}.theme+xml\"/></Types>")),
        ("_rels/.rels", &rels(&[rel(1, "officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", &format!("{X}<p:presentation {ns} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle><a:lvl1pPr><a:defRPr lang=\"es-ES\"/></a:lvl1pPr></p:defaultTextStyle></p:presentation>")),
        ("ppt/_rels/presentation.xml.rels", &rels(&[rel(1, "slideMaster", "slideMasters/slideMaster1.xml"), rel(2, "slide", "slides/slide1.xml"), rel(3, "theme", "theme/theme1.xml")])),
        ("ppt/slideMasters/slideMaster1.xml", &maestro),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", &rels(&[rel(1, "slideLayout", "../slideLayouts/slideLayout1.xml"), rel(2, "slideLayout", "../slideLayouts/slideLayout2.xml"), rel(3, "theme", "../theme/theme1.xml")])),
        ("ppt/slideLayouts/slideLayout1.xml", &d1),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", &rels(&[rel(1, "slideMaster", "../slideMasters/slideMaster1.xml")])),
        ("ppt/slideLayouts/slideLayout2.xml", &d2),
        ("ppt/slideLayouts/_rels/slideLayout2.xml.rels", &rels(&[rel(1, "slideMaster", "../slideMasters/slideMaster1.xml")])),
        ("ppt/slides/slide1.xml", &diapo),
        ("ppt/slides/_rels/slide1.xml.rels", &rels(&[rel(1, "slideLayout", "../slideLayouts/slideLayout1.xml")])),
        ("ppt/theme/theme1.xml", &tema),
    ])
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    fn temporal(nombre: &str, b: &[u8]) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("oficina-plantilla-{}-{}-{nombre}", std::process::id(), N.fetch_add(1, Relaxed)));
        std::fs::write(&p, b).unwrap();
        p
    }
    fn ajustes() -> Ajustes {
        let mut a = Ajustes::default();
        a.poner("nombre", "Ana <Pérez> & Cía");
        a.poner("fuente", "Carlito");
        a.poner("tam", "12");
        a
    }

    #[test]
    fn las_de_folio_se_abren_y_se_editan() {
        let a = ajustes();
        for b in [Boceto::Carta, Boceto::Curriculum, Boceto::Informe, Boceto::Fax] {
            let x = integrada(b, &a);
            let mut e = documento::edicion::Editor::nuevo(x.clone()).unwrap_or_else(|e| panic!("{b:?}: {e}"));
            assert!(e.doc.avisos.is_empty(), "{b:?}: {:?}", e.doc.avisos);
            assert!(!e.cambiado());
            // Se puede guardar tal cual (y se comprueba al releerlo).
            e.bytes().unwrap();
            let p = temporal("a.docx", &x);
            let d = documento::Documento::abrir(&p).unwrap();
            std::fs::remove_file(p).unwrap();
            let mut f = dibujo::Fuentes::default();
            let paginas = maquetacion::maquetar_con(&d, &mut f, &mut |_| {});
            assert_eq!(paginas.len(), 1, "{b:?} cabe en una página");
        }
        let x = String::from_utf8_lossy(&Paquete::de_bytes(integrada(Boceto::Carta, &a)).unwrap().parte("word/document.xml").unwrap()).into_owned();
        assert!(x.contains("Ana &lt;Pérez&gt; &amp; Cía"));
        assert!(x.contains(&fecha_larga()));
        let s = String::from_utf8_lossy(&Paquete::de_bytes(integrada(Boceto::Carta, &a)).unwrap().parte("word/styles.xml").unwrap()).into_owned();
        assert!(s.contains("w:ascii=\"Carlito\"") && s.contains("<w:sz w:val=\"24\"/>"));
    }

    #[test]
    fn las_de_abaco_calculan() {
        let a = ajustes();
        for b in [Boceto::Factura, Boceto::Presupuesto, Boceto::Gastos, Boceto::Horario] {
            let x = integrada(b, &a);
            let mut q = Paquete::de_bytes(x.clone()).unwrap();
            let l = hoja::Libro::de_paquete(&mut q, &mut |_| {}).unwrap_or_else(|e| panic!("{b:?}: {e}"));
            let h = &l.hojas[0];
            assert!(h.avisos.is_empty(), "{b:?}: {:?}", h.avisos);
            assert!(l.avisos.is_empty(), "{b:?}: {:?}", l.avisos);
        }
        // Factura: dos líneas y el total con IVA.
        let x = integrada(Boceto::Factura, &a);
        let mut q = Paquete::de_bytes(x.clone()).unwrap();
        let mut l = hoja::Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = hoja::edicion::Editor::nuevo(x, false).unwrap();
        e.escribir(&mut l, 0, vec![(16, 1, "2".into()), (16, 2, "10".into()), (17, 1, "1".into()), (17, 2, "5,5".into())]).unwrap();
        let valor = |l: &hoja::Libro, f: u32, c: u32| hoja::evaluar::valor_celda(l, &l.hojas[0], f, c);
        assert_eq!(valor(&l, 16, 3), hoja::evaluar::Valor::Num(20.));
        assert_eq!(valor(&l, 18, 3), hoja::evaluar::Valor::Txt(String::new()));
        // Base 25,5; IVA 5,355; IRPF 0; total 30,855.
        let total = match valor(&l, 32, 3) {
            hoja::evaluar::Valor::Num(n) => n,
            v => panic!("{v:?}"),
        };
        assert!((total - 30.855).abs() < 1e-9, "{total}");
        e.bytes(&l).unwrap();
        // Horario: cambiar la primera hora mueve las demás.
        let x = integrada(Boceto::Horario, &a);
        let mut q = Paquete::de_bytes(x.clone()).unwrap();
        let mut l = hoja::Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = hoja::edicion::Editor::nuevo(x, false).unwrap();
        e.escribir(&mut l, 0, vec![(3, 0, "9:00".into()), (3, 1, "Inglés".into())]).unwrap();
        assert_eq!(valor(&l, 4, 0), hoja::evaluar::Valor::Num(10. / 24.));
        assert_eq!(valor(&l, 18, 1), hoja::evaluar::Valor::Num(1.));
    }

    #[test]
    fn las_de_proyector_se_ven() {
        let a = ajustes();
        for b in [Boceto::Clara, Boceto::Oscura] {
            let p = temporal("p.pptx", &integrada(b, &a));
            let mut f = dibujo::Fuentes::default();
            let r = presentacion::abrir(&p, &mut f, &mut |_| {});
            std::fs::remove_file(p).unwrap();
            let r = r.unwrap_or_else(|e| panic!("{b:?}: {e}"));
            assert_eq!(r.paginas.len(), 1);
            assert!(r.avisos.is_empty(), "{b:?}: {:?}", r.avisos);
        }
    }

    #[test]
    fn plantilla_y_documento() {
        let a = ajustes();
        let doc = integrada(Boceto::Informe, &a);
        let (pl, ext) = a_plantilla(doc.clone(), "docx").unwrap();
        assert_eq!(ext, "dotx");
        let ct = |b: &[u8]| String::from_utf8(Paquete::de_bytes(b.to_vec()).unwrap().parte("[Content_Types].xml").unwrap()).unwrap();
        assert!(ct(&pl).contains("wordprocessingml.template.main+xml"));
        let (d, ext) = a_documento(pl, "DOTX").unwrap();
        assert_eq!(ext, "docx");
        assert!(ct(&d).contains("wordprocessingml.document.main+xml"));
        documento::edicion::Editor::nuevo(d).unwrap();
        let (pl, ext) = a_plantilla(integrada(Boceto::Gastos, &a), "xlsx").unwrap();
        assert_eq!(ext, "xltx");
        assert_eq!(a_documento(pl, "xltx").unwrap().1, "xlsx");
        assert_eq!(a_plantilla(integrada(Boceto::Clara, &a), "pptx").unwrap().1, "potx");
        assert!(a_plantilla(b"x".to_vec(), "csv").is_err());
        assert!(a_documento(b"no es un zip".to_vec(), "dotx").is_err());
        assert!(a_documento(b"no es un zip".to_vec(), "ott").is_err());
    }

    #[test]
    fn carpeta_del_usuario() {
        let d = std::env::temp_dir().join(format!("oficina-plantillas-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub.dotx")).unwrap();
        for n in ["b.dotx", "A.xltx", "c.ott", "nota.txt", ".oculta.dotx", "vacio.odt"] {
            std::fs::write(d.join(n), b"").unwrap();
        }
        let v: Vec<(String, Tipo)> = en(&d).into_iter().map(|p| (p.nombre, p.tipo)).collect();
        assert_eq!(v, [("A".into(), Tipo::Abaco), ("b".into(), Tipo::Folio), ("c".into(), Tipo::Folio), ("vacio".into(), Tipo::Folio)]);
        assert!(en(&d.join("no-existe")).is_empty());
        std::fs::remove_dir_all(d).unwrap();
        assert!(es_plantilla(Path::new("/x/A.XLTX")) && !es_plantilla(Path::new("/x/a.xlsx")));
    }

    #[test]
    fn fechas() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_805), (2026, 12, 18));
        assert_eq!(civil(-1), (1969, 12, 31));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }
}

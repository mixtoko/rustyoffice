//! Templates: the built-in ones, made here in code (no binaries in the repository), and the user's,
//! in their templates folder (`xdg-user-dir TEMPLATES`, or `~/Plantillas`).
//!
//! Opening a template (`.dotx`, `.xltx`, `.potx`, `.ott`, `.ots`, `.otp`…) creates a new untitled
//! document based on it: saving never overwrites it.
use ooxml::light_sort::LightSort as _;
use crate::settings::Settings;
use ooxml::tree::escape as xml_escape;
use ooxml::Package;
use std::path::{Path, PathBuf};

/// Anything larger than this is not a template.
pub const MAX_TEMPLATE: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Writer,
    Calc,
    Impress,
}
impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Writer, Kind::Calc, Kind::Impress];
    pub fn name(self) -> &'static str {
        match self {
            Kind::Writer => "Textos",
            Kind::Calc => "Hojas de cálculo",
            Kind::Impress => "Presentaciones",
        }
    }
    /// Extension of the document that comes out of a built-in template.
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Writer => "docx",
            Kind::Calc => "xlsx",
            Kind::Impress => "pptx",
        }
    }
    pub fn from_ext(e: &str) -> Option<Kind> {
        Some(match e.to_ascii_lowercase().as_str() {
            "docx" | "docm" | "dotx" | "dotm" | "odt" | "ott" => Kind::Writer,
            "xlsx" | "xlsm" | "xltx" | "xltm" | "ods" | "ots" => Kind::Calc,
            "pptx" | "pptm" | "potx" | "potm" | "odp" | "otp" => Kind::Impress,
            _ => return None,
        })
    }
}

/// How the thumbnail of a built-in template is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sketch {
    Letter,
    Curriculum,
    Report,
    Fax,
    Invoice,
    Quote,
    Expenses,
    Timetable,
    Light,
    Dark,
}
pub struct Builtin {
    pub name: &'static str,
    pub kind: Kind,
    pub sketch: Sketch,
}
pub const BUILTIN: [Builtin; 10] = [
    Builtin { name: "Carta formal", kind: Kind::Writer, sketch: Sketch::Letter },
    Builtin { name: "Currículum", kind: Kind::Writer, sketch: Sketch::Curriculum },
    Builtin { name: "Informe", kind: Kind::Writer, sketch: Sketch::Report },
    Builtin { name: "Fax o nota", kind: Kind::Writer, sketch: Sketch::Fax },
    Builtin { name: "Factura", kind: Kind::Calc, sketch: Sketch::Invoice },
    Builtin { name: "Presupuesto", kind: Kind::Calc, sketch: Sketch::Quote },
    Builtin { name: "Gastos mensuales", kind: Kind::Calc, sketch: Sketch::Expenses },
    Builtin { name: "Horario semanal", kind: Kind::Calc, sketch: Sketch::Timetable },
    Builtin { name: "Presentación clara", kind: Kind::Impress, sketch: Sketch::Light },
    Builtin { name: "Presentación oscura", kind: Kind::Impress, sketch: Sketch::Dark },
];

/// The document of a built-in template, with the font and the name from the preferences.
pub fn builtin(b: Sketch, a: &Settings) -> Vec<u8> {
    let (f, t, n) = (a.font(), a.size(), a.name());
    let mut q = match b {
        Sketch::Letter => docx(&letter_doc(&n), &f, t),
        Sketch::Curriculum => docx(&curriculum(&n), &f, t),
        Sketch::Report => docx(&report(&n), &f, t),
        Sketch::Fax => docx(&fax(&n), &f, t),
        Sketch::Invoice => xlsx("Factura", &invoice(&n, false), &f, t),
        Sketch::Quote => xlsx("Presupuesto", &invoice(&n, true), &f, t),
        Sketch::Expenses => xlsx("Gastos", &expenses(), &f, t),
        Sketch::Timetable => xlsx("Horario", &timetable(), &f, t),
        Sketch::Light => pptx(false, &f, &n),
        Sketch::Dark => pptx(true, &f, &n),
    };
    q.write().unwrap_or_default()
}
/// Blank RustyWriter document with the preferred font. With the default one, the usual blank.
pub fn blank_document(a: &Settings) -> Package {
    let mut q = document::blank::template();
    let (f, t) = (a.font(), a.size());
    if f != crate::settings::DEFAULT_FONT || t != crate::settings::DEFAULT_SIZE {
        if let Ok(s) = q.part("word/styles.xml").map(|s| String::from_utf8_lossy(&s).into_owned()) {
            let f = xml_escape(&f);
            let sz = (t * 2.).round().clamp(2., 800.) as u32;
            let s = s.replace("\"Calibri\"", &format!("\"{f}\"")).replace("<w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>", &format!("<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/>"));
            q.set("word/styles.xml", s.into_bytes());
        }
    }
    q
}
/// Blank RustyCalc workbook with the preferred font.
pub fn blank_workbook(a: &Settings) -> Package {
    let mut q = spreadsheet::blank::template(crate::lang::tr("Hoja1"));
    let (f, t) = (a.font(), a.size());
    if f != crate::settings::DEFAULT_FONT || t != crate::settings::DEFAULT_SIZE {
        if let Ok(s) = q.part("xl/styles.xml").map(|s| String::from_utf8_lossy(&s).into_owned()) {
            let s = s.replace("<sz val=\"11\"/>", &format!("<sz val=\"{}\"/>", (t * 2.).round() / 2.)).replace("<name val=\"Calibri\"/>", &format!("<name val=\"{}\"/>", xml_escape(&f)));
            q.set("xl/styles.xml", s.into_bytes());
        }
    }
    q
}

// ---------- User templates ----------

/// The user's templates folder. It does not need to exist.
pub fn folder() -> Option<PathBuf> {
    let home = crate::platform::home_dir()?;
    let d = std::env::var_os("XDG_TEMPLATES_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| {
        let conf = crate::settings::config_dir()?.parent()?.join("user-dirs.dirs");
        let s = std::fs::read_to_string(conf).ok()?;
        let l = s.lines().find_map(|l| l.trim().strip_prefix("XDG_TEMPLATES_DIR="))?;
        let v = l.trim().trim_matches('"');
        let v = v.strip_prefix("$HOME").map_or(PathBuf::from(v), |r| home.join(r.trim_start_matches('/')));
        v.is_absolute().then_some(v)
    });
    // Pointing it at the home folder is the way to disable it: then, the usual one.
    Some(d.filter(|d| d != &home).unwrap_or_else(|| home.join("Plantillas")))
}
pub fn is_template(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(e.as_str(), "dotx" | "dotm" | "xltx" | "xltm" | "potx" | "potm" | "ott" | "ots" | "otp")
}
pub struct Own {
    pub path: PathBuf,
    pub name: String,
    pub kind: Kind,
}
/// What is in the templates folder: templates and documents that serve as a base.
pub fn user_templates() -> Vec<Own> {
    folder().map(|d| list_in(&d)).unwrap_or_default()
}
pub fn list_in(d: &Path) -> Vec<Own> {
    let Ok(l) = std::fs::read_dir(d) else { return vec![] };
    let mut v: Vec<Own> = l
        .flatten()
        .take(500)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file() || t.is_symlink()))
        .filter_map(|e| {
            let path = e.path();
            let kind = Kind::from_ext(&path.extension()?.to_string_lossy())?;
            let name = path.file_stem()?.to_string_lossy().into_owned();
            (!name.starts_with('.')).then_some(Own { path, name, kind })
        })
        .collect();
    v.light_sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v.truncate(200);
    v
}

// ---------- Converting between template and document ----------

const TEMPLATE_TYPES: [(&str, &str, &str, &str); 6] = [
    ("dotx", "docx", "wordprocessingml.template.main+xml", "wordprocessingml.document.main+xml"),
    ("dotm", "docm", "ms-word.template.macroEnabledTemplate.main+xml", "ms-word.document.macroEnabled.main+xml"),
    ("xltx", "xlsx", "spreadsheetml.template.main+xml", "spreadsheetml.sheet.main+xml"),
    ("xltm", "xlsm", "ms-excel.template.macroEnabled.main+xml", "ms-excel.sheet.macroEnabled.main+xml"),
    ("potx", "pptx", "presentationml.template.main+xml", "presentationml.presentation.main+xml"),
    ("potm", "pptm", "ms-powerpoint.template.macroEnabled.main+xml", "ms-powerpoint.presentation.macroEnabled.main+xml"),
];
fn kinds(b: Vec<u8>, de: &str, a: &str) -> Result<Vec<u8>, String> {
    let mut q = Package::from_bytes(b).map_err(|e| e.to_string())?;
    let t = q.part("[Content_Types].xml").map_err(|e| e.to_string())?;
    let t = String::from_utf8(t).map_err(|_| "el archivo está dañado")?;
    if t.contains(de) {
        q.set("[Content_Types].xml", t.replace(de, a).into_bytes());
    }
    q.write().map_err(|e| e.to_string())
}
/// New document from a template: its content and the extension it should have.
pub fn to_document(b: Vec<u8>, ext: &str) -> Result<(Vec<u8>, &'static str), String> {
    let ext = ext.to_ascii_lowercase();
    if let Some(c) = TEMPLATE_TYPES.iter().find(|c| c.0 == ext || c.1 == ext) {
        return Ok((crate::modify::strip(kinds(b, c.2, c.3)?), c.1));
    }
    let r = match ext.as_str() {
        "ott" | "odt" => odf::text::to_docx(&b).map(|c| (c.bytes, "docx")),
        "ots" | "ods" => odf::sheets::to_xlsx(&b).map(|c| (c.bytes, "xlsx")),
        "otp" | "odp" => odf::slides::to_pptx(&b).map(|c| (c.bytes, "pptx")),
        _ => return Err("no es una plantilla que se sepa abrir".into()),
    };
    r.map_err(|e| format!("no se puede leer la plantilla: {e}"))
}
/// Template from a document: its content and its extension.
pub fn to_template(b: Vec<u8>, ext: &str) -> Result<(Vec<u8>, &'static str), String> {
    let ext = ext.to_ascii_lowercase();
    let c = TEMPLATE_TYPES.iter().find(|c| c.1 == ext || c.0 == ext).ok_or("este documento no se puede guardar como plantilla")?;
    Ok((crate::modify::strip(kinds(b, c.3, c.2)?), c.0))
}

// ---------- Dates ----------

/// Today's year, month and day, in local time.
pub fn today() -> (i64, u32, u32) {
    let s = crate::recovery::now() as i64;
    civil((s + ooxml::local_utc_offset(s)).div_euclid(86_400))
}
/// Days since 1970 to a date (Howard Hinnant's algorithm).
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
const MONTHS_ES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
pub fn long_date() -> String {
    let (a, m, d) = today();
    format!("{d} de {} de {a}", MONTHS_ES[(m - 1) as usize % 12])
}
/// Today's serial number in a spreadsheet (days since 30-12-1899).
fn today_serial() -> f64 {
    let s = crate::recovery::now() as i64;
    ((s + ooxml::local_utc_offset(s)).div_euclid(86_400) + 25_569) as f64
}

// ---------- RustyWriter ----------

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const P: &str = "http://schemas.openxmlformats.org/package/2006";
const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn docx(body: &str, font: &str, size: f32) -> Package {
    let t = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let f = xml_escape(font);
    let sz = (size * 2.).round().clamp(2., 800.) as u32;
    // Heading sizes are proportional to the normal font size.
    let x = |k: f32| ((sz as f32 * k).round() as u32).max(2);
    let style = |id: &str, name: &str, ppr: &str, rpr: &str| {
        format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>")
    };
    let styles = [
        style("Title", "Title", "<w:spacing w:after=\"80\"/><w:contextualSpacing/>", &format!("<w:color w:val=\"1F3864\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(2.5))),
        style("Subtitle", "Subtitle", "<w:spacing w:after=\"160\"/>", &format!("<w:color w:val=\"595959\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(1.27))),
        style("Heading1", "heading 1", "<w:keepNext/><w:keepLines/><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"8EAADB\"/></w:pBdr><w:spacing w:before=\"320\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/>", &format!("<w:b/><w:bCs/><w:color w:val=\"1F3864\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(1.45))),
        style("Heading2", "heading 2", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"1\"/>", &format!("<w:b/><w:bCs/><w:color w:val=\"2F5496\"/><w:sz w:val=\"{0}\"/><w:szCs w:val=\"{0}\"/>", x(1.18))),
    ]
    .concat();
    let numbering = format!("{X}<w:numbering xmlns:w=\"{W}\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"•\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>");
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{t}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{t}.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"{t}.numbering+xml\"/></Types>")),
        ("_rels/.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/></Relationships>")),
        ("word/document.xml", &format!("{X}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
        ("word/styles.xml", &ooxml::in_text_language(format!("{X}<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/><w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/><w:lang w:val=\"es-ES\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{styles}</w:styles>"))),
        ("word/numbering.xml", &numbering),
    ])
}

/// Paragraph with a style (or without one), properties and a text with its run properties.
fn para(style: &str, ppr: &str, rpr: &str, t: &str) -> String {
    let e = if style.is_empty() { String::new() } else { format!("<w:pStyle w:val=\"{style}\"/>") };
    let ppr = if e.is_empty() && ppr.is_empty() { String::new() } else { format!("<w:pPr>{e}{ppr}</w:pPr>") };
    if t.is_empty() {
        return format!("<w:p>{ppr}</w:p>");
    }
    let rpr = if rpr.is_empty() { String::new() } else { format!("<w:rPr>{rpr}</w:rPr>") };
    format!("<w:p>{ppr}<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", xml_escape(t))
}
fn p(t: &str) -> String {
    para("", "", "", t)
}
fn right_side(t: &str) -> String {
    para("", "<w:spacing w:after=\"0\"/><w:jc w:val=\"right\"/>", "", t)
}
fn together(t: &str) -> String {
    para("", "<w:spacing w:after=\"0\"/>", "", t)
}
fn just(t: &str) -> String {
    para("", "<w:jc w:val=\"both\"/>", "", t)
}
fn bullet(t: &str) -> String {
    para("", "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr><w:spacing w:after=\"60\"/>", "", t)
}
/// Table with thin borders; the first row bold and shaded if `with_header`.
fn table(widths: &[u32], rows: &[&[&str]], with_header: bool) -> String {
    let b = |n: &str| format!("<w:{n} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"A6A6A6\"/>");
    let borders = ["top", "left", "bottom", "right", "insideH", "insideV"].map(b).concat();
    let total: u32 = widths.iter().sum();
    let mut s = format!("<w:tbl><w:tblPr><w:tblW w:w=\"{total}\" w:type=\"dxa\"/><w:tblBorders>{borders}</w:tblBorders><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"108\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>");
    widths.iter().for_each(|w| s.push_str(&format!("<w:gridCol w:w=\"{w}\"/>")));
    s.push_str("</w:tblGrid>");
    for (i, f) in rows.iter().enumerate() {
        s.push_str("<w:tr>");
        for (k, t) in f.iter().enumerate() {
            let w = widths.get(k).copied().unwrap_or(1000);
            let header = with_header && i == 0;
            let background = if header { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"D9E2F3\"/>" } else { "" };
            let rpr = if header || !with_header && k == 0 { "<w:b/><w:bCs/>" } else { "" };
            s.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{background}</w:tcPr>{}</w:tc>", para("", "<w:spacing w:before=\"40\" w:after=\"40\"/>", rpr, t)));
        }
        s.push_str("</w:tr>");
    }
    s + "</w:tbl>"
}

fn letter_doc(name: &str) -> String {
    [
        right_side(name),
        right_side("[Dirección]"),
        right_side("[Código postal y ciudad]"),
        right_side("[Teléfono] · [Correo electrónico]"),
        p(""),
        together("[Nombre del destinatario]"),
        together("[Cargo]"),
        together("[Empresa o institución]"),
        together("[Dirección]"),
        together("[Código postal y ciudad]"),
        p(""),
        para("", "<w:jc w:val=\"right\"/>", "", &format!("[Ciudad], a {}", long_date())),
        p(""),
        para("", "", "<w:b/><w:bCs/>", "Asunto: [motivo de la carta]"),
        p("Estimado/a Sr./Sra. [apellido]:"),
        just("[Primer párrafo: preséntese y explique en pocas líneas el motivo por el que escribe.]"),
        just("[Segundo párrafo: desarrolle la información, la petición o la propuesta con los datos necesarios.]"),
        just("[Párrafo final: agradezca la atención e indique cómo puede ponerse en contacto con usted.]"),
        p("Atentamente,"),
        p(""),
        p(""),
        p(name),
    ]
    .concat()
}
fn curriculum(name: &str) -> String {
    let placed = |a: &str, b: &str| [para("Heading2", "", "", a), para("", "<w:spacing w:after=\"60\"/>", "<w:i/><w:iCs/><w:color w:val=\"595959\"/>", b)].concat();
    [
        para("Title", "", "", name),
        para("Subtitle", "<w:spacing w:after=\"60\"/>", "", "[Profesión o puesto al que optas]"),
        p("[Teléfono] · [Correo electrónico] · [Ciudad] · [Web o perfil profesional]"),
        para("Heading1", "", "", "Perfil"),
        just("[Dos o tres líneas sobre quién eres, qué sabes hacer bien y qué buscas.]"),
        para("Heading1", "", "", "Experiencia"),
        placed("[Puesto], [Empresa]", "[Mes y año de inicio] - [Mes y año de fin o «actualidad»] · [Ciudad]"),
        bullet("[Logro o responsabilidad, mejor con cifras]"),
        bullet("[Otro logro o responsabilidad]"),
        placed("[Puesto anterior], [Empresa]", "[Fechas] · [Ciudad]"),
        bullet("[Logro o responsabilidad]"),
        para("Heading1", "", "", "Formación"),
        placed("[Título]", "[Centro] · [Año]"),
        para("Heading1", "", "", "Idiomas"),
        bullet("Castellano: nativo"),
        bullet("[Idioma]: [nivel, por ejemplo B2]"),
        para("Heading1", "", "", "Habilidades"),
        bullet("[Herramientas, programas o conocimientos técnicos]"),
        bullet("[Habilidades personales]"),
    ]
    .concat()
}
fn report(name: &str) -> String {
    [
        para("Title", "", "", "[Título del informe]"),
        para("Subtitle", "", "", "[Subtítulo, departamento o proyecto]"),
        p(&format!("{name} · {}", long_date())),
        para("Heading1", "", "", "1. Resumen"),
        just("[Resume en un párrafo el objetivo, lo encontrado y lo que se recomienda.]"),
        para("Heading1", "", "", "2. Introducción"),
        just("[Contexto: por qué se hace este informe y qué abarca.]"),
        para("Heading1", "", "", "3. Desarrollo"),
        para("Heading2", "", "", "3.1. [Apartado]"),
        just("[Datos, análisis y explicaciones.]"),
        table(&[3000, 2000, 4072], &[&["Concepto", "Valor", "Comentario"], &["[Concepto]", "[Valor]", "[Comentario]"], &["[Concepto]", "[Valor]", "[Comentario]"], &["[Concepto]", "[Valor]", "[Comentario]"]], true),
        p(""),
        para("Heading2", "", "", "3.2. [Apartado]"),
        just("[Datos, análisis y explicaciones.]"),
        para("Heading1", "", "", "4. Conclusiones"),
        just("[Lo que se concluye del análisis.]"),
        para("Heading1", "", "", "5. Recomendaciones"),
        bullet("[Primera recomendación]"),
        bullet("[Segunda recomendación]"),
    ]
    .concat()
}
fn fax(name: &str) -> String {
    let date = long_date();
    [
        para("Title", "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"12\" w:space=\"4\" w:color=\"1F3864\"/></w:pBdr><w:spacing w:after=\"240\"/>", "<w:b/><w:bCs/>", "Fax o nota"),
        table(&[2200, 6872], &[&["Para:", "[Nombre y empresa]"], &["De:", name], &["Fax o teléfono:", "[Número]"], &["Fecha:", &date], &["Asunto:", "[Asunto]"], &["Páginas:", "[Número, incluida esta]"]], false),
        p(""),
        p("☐ Urgente     ☐ Para revisar     ☐ Responder     ☐ Para su información"),
        para("Heading1", "", "", "Mensaje"),
        just("[Escriba aquí el mensaje.]"),
    ]
    .concat()
}

// ---------- RustyCalc ----------

/// Content of a cell: text, number, or formula with its result already computed.
enum V {
    T(String),
    N(f64),
    F(String, CachedValue),
}
/// Saved result of a formula: this way it shows correctly in any program without recalculating.
enum CachedValue {
    N(f64),
    Empty,
}
#[derive(Default)]
struct Sheet {
    cells: Vec<(u32, u32, V, u32)>,
    widths: Vec<(u32, f32)>,
    merged: Vec<&'static str>,
    /// Frozen rows and columns.
    frozen: Option<(u32, u32)>,
    hide_gridlines: bool,
    horizontal: bool,
}
impl Sheet {
    fn t(&mut self, f: u32, c: u32, s: &str, e: u32) {
        self.cells.push((f, c, V::T(s.into()), e));
    }
    fn n(&mut self, f: u32, c: u32, v: f64, e: u32) {
        self.cells.push((f, c, V::N(v), e));
    }
    fn f(&mut self, f: u32, c: u32, s: impl Into<String>, r: CachedValue, e: u32) {
        self.cells.push((f, c, V::F(s.into(), r), e));
    }
    /// Empty cell, but with formatting (borders, currency…).
    fn v(&mut self, f: u32, c: u32, e: u32) {
        self.cells.push((f, c, V::T(String::new()), e));
    }
    fn xml(&self) -> String {
        let mut c: Vec<&(u32, u32, V, u32)> = self.cells.iter().collect();
        c.light_sort_by_key(|x| (x.0, x.1));
        let mut s = String::from("<sheetData>");
        let mut row = None;
        for (f, k, v, e) in c {
            if row != Some(*f) {
                if row.is_some() {
                    s.push_str("</row>");
                }
                s.push_str(&format!("<row r=\"{}\">", f + 1));
                row = Some(*f);
            }
            let r = format!("{}{}", spreadsheet::letters(*k), f + 1);
            let st = if *e > 0 { format!(" s=\"{e}\"") } else { String::new() };
            s.push_str(&match v {
                V::T(t) if t.is_empty() => format!("<c r=\"{r}\"{st}/>"),
                V::T(t) => format!("<c r=\"{r}\"{st} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", xml_escape(t)),
                V::N(n) => format!("<c r=\"{r}\"{st}><v>{n}</v></c>"),
                V::F(x, CachedValue::N(n)) => format!("<c r=\"{r}\"{st}><f>{}</f><v>{n}</v></c>", xml_escape(x)),
                V::F(x, CachedValue::Empty) => format!("<c r=\"{r}\"{st} t=\"str\"><f>{}</f><v></v></c>", xml_escape(x)),
            });
        }
        if row.is_some() {
            s.push_str("</row>");
        }
        s.push_str("</sheetData>");
        let cols: String = self.widths.iter().map(|(c, w)| format!("<col min=\"{0}\" max=\"{0}\" width=\"{w}\" customWidth=\"1\"/>", c + 1)).collect();
        let cols = if cols.is_empty() { cols } else { format!("<cols>{cols}</cols>") };
        let comb = if self.merged.is_empty() {
            String::new()
        } else {
            format!("<mergeCells count=\"{}\">{}</mergeCells>", self.merged.len(), self.merged.iter().map(|m| format!("<mergeCell ref=\"{m}\"/>")).collect::<String>())
        };
        let grid_attr = if self.hide_gridlines { " showGridLines=\"0\"" } else { "" };
        let panel = match self.frozen {
            Some((f, c)) => {
                let tl = format!("{}{}", spreadsheet::letters(c), f + 1);
                let xs = if c > 0 { format!(" xSplit=\"{c}\"") } else { String::new() };
                format!("<pane{xs} ySplit=\"{f}\" topLeftCell=\"{tl}\" activePane=\"bottomRight\" state=\"frozen\"/><selection pane=\"bottomRight\" activeCell=\"{tl}\" sqref=\"{tl}\"/>")
            }
            None => String::new(),
        };
        let page = if self.horizontal { "<pageSetup paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/>" } else { "<pageSetup paperSize=\"9\" orientation=\"portrait\"/>" };
        let fitting = if self.horizontal { "<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>" } else { "" };
        format!("{X}<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\">{fitting}<sheetViews><sheetView{grid_attr} workbookViewId=\"0\">{panel}</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>{cols}{s}{comb}<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>{page}</worksheet>")
    }
}
const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
// Cell styles of the templates (indices into `cellXfs`).
const BOLD: u32 = 1;
const TITLE: u32 = 2;
const HEADER: u32 = 3;
const BOXED: u32 = 4;
const EURO_FORMATS: u32 = 5;
const TOTAL: u32 = 6;
const DATE: u32 = 7;
const TIME: u32 = 8;
const PERCENT: u32 = 9;
const LABEL_W: u32 = 10;
const NOTE: u32 = 11;
const SOFT: u32 = 12;

fn xlsx(name: &str, h: &Sheet, font: &str, size: f32) -> Package {
    let f = xml_escape(font);
    let size = (size * 2.).round() / 2.;
    let letter = |extra: &str, k: f32| format!("<font>{extra}<sz val=\"{}\"/><name val=\"{f}\"/><family val=\"2\"/></font>", (size * k).round().max(1.));
    let fonts = [
        letter("<color rgb=\"FF000000\"/>", 1.),
        letter("<b/><color rgb=\"FF000000\"/>", 1.),
        letter("<b/><color rgb=\"FF1F3864\"/>", 1.6),
        letter("<b/><color rgb=\"FFFFFFFF\"/>", 1.),
        letter("<i/><color rgb=\"FF595959\"/>", 0.9),
    ]
    .concat();
    let thin = "<left style=\"thin\"><color rgb=\"FFBFBFBF\"/></left><right style=\"thin\"><color rgb=\"FFBFBFBF\"/></right><top style=\"thin\"><color rgb=\"FFBFBFBF\"/></top><bottom style=\"thin\"><color rgb=\"FFBFBFBF\"/></bottom><diagonal/>";
    let xf = |num: u32, font: u32, fill: u32, border: u32, align: &str| {
        let a = if align.is_empty() { String::new() } else { format!("<alignment {align}/>") };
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
    let styles = format!(
        "{X}<styleSheet xmlns=\"{M}\"><numFmts count=\"3\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\\ &quot;€&quot;\"/><numFmt numFmtId=\"165\" formatCode=\"dd/mm/yyyy\"/><numFmt numFmtId=\"166\" formatCode=\"hh:mm\"/></numFmts><fonts count=\"5\">{fonts}</fonts><fills count=\"4\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FF1F3864\"/><bgColor indexed=\"64\"/></patternFill></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFDDEBF7\"/><bgColor indexed=\"64\"/></patternFill></fill></fills><borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border>{thin}</border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
        xfs.len(),
        xfs.concat()
    );
    let mut q = spreadsheet::blank::template(name);
    q.set("xl/styles.xml", styles.into_bytes());
    q.set("xl/worksheets/sheet1.xml", h.xml().into_bytes());
    // Make Excel and LibreOffice recalculate on opening, just in case.
    if let Ok(w) = q.part("xl/workbook.xml").map(|w| String::from_utf8_lossy(&w).into_owned()) {
        q.set("xl/workbook.xml", w.replace("</workbook>", "<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>").into_bytes());
    }
    q
}
fn cell(f: u32, c: u32) -> String {
    format!("{}{}", spreadsheet::letters(c), f + 1)
}

/// Invoice, or quote with a per-line discount.
fn invoice(name: &str, quote: bool) -> Sheet {
    let mut h = Sheet { hide_gridlines: true, ..Default::default() };
    // Columns: item, quantity, price, [discount], amount.
    let imp = if quote { 4 } else { 3 };
    h.widths = if quote { vec![(0, 40.), (1, 10.), (2, 15.), (3, 11.), (4, 16.)] } else { vec![(0, 46.), (1, 10.), (2, 16.), (3, 17.)] };
    h.t(0, 0, if quote { "PRESUPUESTO" } else { "FACTURA" }, TITLE);
    h.t(0, imp - 1, if quote { "Número" } else { "Nº de factura" }, LABEL_W);
    h.t(0, imp, if quote { "[P-2026-001]" } else { "[2026-001]" }, BOXED);
    h.t(1, imp - 1, "Fecha", LABEL_W);
    let today = today_serial();
    h.n(1, imp, today, DATE);
    if quote {
        h.t(2, imp - 1, "Válido hasta", LABEL_W);
        h.f(2, imp, format!("{}+30", cell(1, imp)), CachedValue::N(today + 30.), DATE);
    }
    h.t(3, 0, name, BOLD);
    for (i, s) in ["[NIF]", "[Dirección]", "[Código postal y ciudad]", "[Teléfono] · [Correo electrónico]"].iter().enumerate() {
        h.t(4 + i as u32, 0, s, 0);
    }
    h.t(9, 0, "Cliente", BOLD);
    for (i, s) in ["[Nombre o razón social]", "[NIF]", "[Dirección]", "[Código postal y ciudad]"].iter().enumerate() {
        h.t(10 + i as u32, 0, s, 0);
    }
    let header = 15;
    let mut titles = vec!["Concepto", "Cantidad", "Precio unitario"];
    if quote {
        titles.push("Dto.");
    }
    titles.push("Importe");
    for (k, s) in titles.iter().enumerate() {
        h.t(header, k as u32, s, HEADER);
    }
    let (a, z) = (header + 1, header + 12);
    for f in a..=z {
        h.v(f, 0, BOXED);
        h.v(f, 1, BOXED);
        h.v(f, 2, EURO_FORMATS);
        let (b, c) = (cell(f, 1), cell(f, 2));
        let formula = if quote {
            h.v(f, 3, PERCENT);
            format!("IF({b}=\"\",\"\",{b}*{c}*(1-{}))", cell(f, 3))
        } else {
            format!("IF({b}=\"\",\"\",{b}*{c})")
        };
        h.f(f, imp, formula, CachedValue::Empty, EURO_FORMATS);
    }
    let base = z + 2;
    let col = |f| cell(f, imp);
    h.t(base, imp - 1, "Base imponible", LABEL_W);
    h.f(base, imp, format!("SUM({}:{})", col(a), col(z)), CachedValue::N(0.), EURO_FORMATS);
    h.t(base + 1, imp - 2, "IVA", LABEL_W);
    h.n(base + 1, imp - 1, 0.21, PERCENT);
    h.f(base + 1, imp, format!("{}*{}", col(base), cell(base + 1, imp - 1)), CachedValue::N(0.), EURO_FORMATS);
    let mut end = base + 2;
    if !quote {
        h.t(end, imp - 2, "Retención IRPF", LABEL_W);
        h.n(end, imp - 1, 0., PERCENT);
        h.f(end, imp, format!("-{}*{}", col(base), cell(end, imp - 1)), CachedValue::N(0.), EURO_FORMATS);
        end += 1;
    }
    h.t(end, imp - 1, "TOTAL", LABEL_W);
    h.f(end, imp, format!("SUM({}:{})", col(base), col(end - 1)), CachedValue::N(0.), TOTAL);
    let notes: &[&str] = if quote {
        &["Condiciones: [plazo de entrega, forma de pago, garantía…]", "Aceptado por el cliente (firma y fecha):"]
    } else {
        &["Forma de pago: [transferencia a la cuenta ES00 0000 0000 0000 0000 0000]", "Vencimiento: [30 días desde la fecha de la factura]"]
    };
    for (i, s) in notes.iter().enumerate() {
        h.t(end + 2 + i as u32, 0, s, NOTE);
    }
    h
}
fn expenses() -> Sheet {
    let mut h = Sheet { frozen: Some((3, 1)), horizontal: true, ..Default::default() };
    const MONTH: [&str; 12] = ["Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic"];
    h.t(0, 0, &format!("Gastos mensuales {}", today().0), TITLE);
    h.t(1, 0, "Escribe ingresos y gastos de cada mes: los totales, la media y el ahorro se calculan solos.", NOTE);
    h.widths = vec![(0, 28.)];
    h.widths.extend((1..=12).map(|c| (c, 10.5)));
    h.widths.extend([(13, 12.), (14, 11.)]);
    h.t(2, 0, "Categoría", HEADER);
    for (i, m) in MONTH.iter().enumerate() {
        h.t(2, 1 + i as u32, m, HEADER);
    }
    h.t(2, 13, "Total", HEADER);
    h.t(2, 14, "Media", HEADER);
    let row = |h: &mut Sheet, f: u32, name: &str, e: u32| {
        h.t(f, 0, name, e);
        (1..=12).for_each(|c| h.v(f, c, EURO_FORMATS));
        h.f(f, 13, format!("SUM({}:{})", cell(f, 1), cell(f, 12)), CachedValue::N(0.), TOTAL);
        h.f(f, 14, format!("{}/12", cell(f, 13)), CachedValue::N(0.), EURO_FORMATS);
    };
    row(&mut h, 3, "Ingresos", SOFT);
    h.t(5, 0, "Gastos", BOLD);
    let cats = ["Vivienda (alquiler o hipoteca)", "Luz", "Agua", "Gas", "Internet y teléfono", "Comida", "Transporte", "Seguros", "Salud", "Educación", "Ocio", "Otros"];
    let (a, z) = (6, 6 + cats.len() as u32 - 1);
    for (i, c) in cats.iter().enumerate() {
        row(&mut h, a + i as u32, c, BOXED);
    }
    let (tg, ah, pc) = (z + 1, z + 2, z + 3);
    h.t(tg, 0, "Total gastos", SOFT);
    h.t(ah, 0, "Ahorro", SOFT);
    h.t(pc, 0, "% de ahorro", SOFT);
    for c in 1..=13 {
        h.f(tg, c, format!("SUM({}:{})", cell(a, c), cell(z, c)), CachedValue::N(0.), TOTAL);
        h.f(ah, c, format!("{}-{}", cell(3, c), cell(tg, c)), CachedValue::N(0.), TOTAL);
        h.f(pc, c, format!("IF({0}=0,\"\",{1}/{0})", cell(3, c), cell(ah, c)), CachedValue::Empty, PERCENT);
    }
    h.f(tg, 14, format!("{}/12", cell(tg, 13)), CachedValue::N(0.), EURO_FORMATS);
    h.f(ah, 14, format!("{}/12", cell(ah, 13)), CachedValue::N(0.), EURO_FORMATS);
    h
}
fn timetable() -> Sheet {
    let mut h = Sheet { frozen: Some((3, 1)), horizontal: true, ..Default::default() };
    h.t(0, 0, "Horario semanal", TITLE);
    h.t(1, 0, "Semana del [fecha]", NOTE);
    h.widths = vec![(0, 9.)];
    h.widths.extend((1..=7).map(|c| (c, 17.)));
    h.t(2, 0, "Hora", HEADER);
    for (i, d) in ["Lunes", "Martes", "Miércoles", "Jueves", "Viernes", "Sábado", "Domingo"].iter().enumerate() {
        h.t(2, 1 + i as u32, d, HEADER);
    }
    // Changing the first time moves all the others.
    let (a, n) = (3, 14);
    h.n(a, 0, 8. / 24., TIME);
    for i in 1..n {
        h.f(a + i, 0, format!("{}+1/24", cell(a + i - 1, 0)), CachedValue::N((8 + i) as f64 / 24.), TIME);
    }
    for f in a..a + n {
        (1..=7).for_each(|c| h.v(f, c, BOXED));
    }
    let tot = a + n + 1;
    h.t(tot, 0, "Ocupadas", LABEL_W);
    for c in 1..=7 {
        h.f(tot, c, format!("COUNTA({}:{})", cell(a, c), cell(a + n - 1, c)), CachedValue::N(0.), SOFT);
    }
    h
}

// ---------- RustyImpress ----------

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PP: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

fn pptx(dark: bool, font: &str, name: &str) -> Package {
    let t = "application/vnd.openxmlformats-officedocument";
    let f = xml_escape(font);
    let ns = format!("xmlns:a=\"{A}\" xmlns:r=\"{R}\" xmlns:p=\"{PP}\"");
    let group = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
    let ph = |id: u32, name: &str, kind: &str, bbox: Option<(u64, u64, u64, u64)>, body: &str, lst: &str, anchor: &str| {
        let xfrm = bbox.map_or(String::new(), |(x, y, w, h)| format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>"));
        let anchor = if anchor.is_empty() { String::new() } else { format!(" anchor=\"{anchor}\"") };
        format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph {kind}/></p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr{anchor}/><a:lstStyle>{lst}</a:lstStyle>{body}</p:txBody></p:sp>")
    };
    let lang = ooxml::text_language();
    let text = |s: &str| format!("<a:p><a:r><a:rPr lang=\"{lang}\" dirty=\"0\"/><a:t>{}</a:t></a:r></a:p>", xml_escape(s));
    let (background, accent, mapping) = if dark {
        ("1E2430", "4FA3E0", "bg1=\"dk1\" tx1=\"lt1\" bg2=\"dk2\" tx2=\"lt2\"")
    } else {
        ("FFFFFF", "1F6FD4", "bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\"")
    };
    let bar = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"10\" name=\"Franja\"/><p:cNvSpPr/><p:nvPr userDrawn=\"1\"/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"6705600\"/><a:ext cx=\"12192000\" cy=\"152400\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"{accent}\"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>");
    let master_xml = format!(
        "{X}<p:sldMaster {ns}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{background}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{group}{}{}{bar}</p:spTree></p:cSld><p:clrMap {mapping} accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/><p:sldLayoutId id=\"2147483650\" r:id=\"rId2\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\"><a:spcBef><a:spcPct val=\"0\"/></a:spcBef><a:buNone/><a:defRPr sz=\"4000\" b=\"1\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mj-lt\"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr marL=\"228600\" indent=\"-228600\" algn=\"l\"><a:spcBef><a:spcPts val=\"1000\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/><a:defRPr sz=\"2400\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr><a:lvl2pPr marL=\"685800\" indent=\"-228600\" algn=\"l\"><a:spcBef><a:spcPts val=\"500\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"–\"/><a:defRPr sz=\"2000\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl2pPr></p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz=\"1800\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>",
        ph(2, "Título", "type=\"title\"", Some((838200, 365125, 10515600, 1325563)), &text("Haz clic para escribir el título"), "", "ctr"),
        ph(3, "Texto", "type=\"body\" idx=\"1\"", Some((838200, 1825625, 10515600, 4351338)), &text("Haz clic para escribir el texto"), "", ""),
    );
    let centered = |sz: u32, b: bool| format!("<a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"ctr\"><a:buNone/><a:defRPr sz=\"{sz}\"{}/></a:lvl1pPr>", if b { " b=\"1\"" } else { "" });
    let title_slide = |title: &str, sub: &str| {
        [
            ph(2, "Título", "type=\"ctrTitle\"", Some((1524000, 1600200, 9144000, 1905000)), &text(title), &centered(5400, true), "b"),
            ph(3, "Subtítulo", "type=\"subTitle\" idx=\"1\"", Some((1524000, 3657600, 9144000, 1295400)), &text(sub), &centered(2400, false), "t"),
        ]
        .concat()
    };
    let layout = |kind: &str, name: &str, shapes: &str| format!("{X}<p:sldLayout {ns} type=\"{kind}\" preserve=\"1\"><p:cSld name=\"{name}\"><p:spTree>{group}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>");
    let d1 = layout("title", "Diapositiva de título", &title_slide("Haz clic para escribir el título", "Haz clic para escribir el subtítulo"));
    let d2 = layout("obj", "Título y contenido", &[ph(2, "Título", "type=\"title\"", None, &text("Haz clic para escribir el título"), "", ""), ph(3, "Contenido", "idx=\"1\"", None, &text("Haz clic para escribir el texto"), "", "")].concat());
    let slide = format!("{X}<p:sld {ns}><p:cSld><p:spTree>{group}{}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", title_slide("Título de la presentación", &format!("{name} · {}", long_date())));
    let color = |n: &str, v: &str| format!("<a:{n}><a:srgbClr val=\"{v}\"/></a:{n}>");
    let colors = [
        color("dk1", "000000"),
        color("lt1", "FFFFFF"),
        color("dk2", "1F3864"),
        color("lt2", "E7E6E6"),
        color("accent1", accent),
        color("accent2", "ED7D31"),
        color("accent3", "A5A5A5"),
        color("accent4", "FFC000"),
        color("accent5", "5B9BD5"),
        color("accent6", "70AD47"),
        color("hlink", "0563C1"),
        color("folHlink", "954F72"),
    ]
    .concat();
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let line = |w: u32| format!("<a:ln w=\"{w}\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>");
    let theme = format!(
        "{X}<a:theme xmlns:a=\"{A}\" name=\"Oficina\"><a:themeElements><a:clrScheme name=\"Oficina\">{colors}</a:clrScheme><a:fontScheme name=\"Oficina\"><a:majorFont><a:latin typeface=\"{f}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"{f}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Oficina\"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        line(6350),
        line(12700),
        line(19050)
    );
    let rel = |id: u32, kind: &str, target: &str| format!("<Relationship Id=\"rId{id}\" Type=\"{R}/{kind}\" Target=\"{target}\"/>");
    let rels = |v: &[String]| format!("{X}<Relationships xmlns=\"{P}/relationships\">{}</Relationships>", v.concat());
    let pml = format!("{t}.presentationml");
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"{pml}.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"{pml}.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"{pml}.slideLayout+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout2.xml\" ContentType=\"{pml}.slideLayout+xml\"/><Override PartName=\"/ppt/slides/slide1.xml\" ContentType=\"{pml}.slide+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"{t}.theme+xml\"/></Types>")),
        ("_rels/.rels", &rels(&[rel(1, "officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", &ooxml::in_text_language(format!("{X}<p:presentation {ns} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle><a:lvl1pPr><a:defRPr lang=\"es-ES\"/></a:lvl1pPr></p:defaultTextStyle></p:presentation>"))),
        ("ppt/_rels/presentation.xml.rels", &rels(&[rel(1, "slideMaster", "slideMasters/slideMaster1.xml"), rel(2, "slide", "slides/slide1.xml"), rel(3, "theme", "theme/theme1.xml")])),
        ("ppt/slideMasters/slideMaster1.xml", &master_xml),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", &rels(&[rel(1, "slideLayout", "../slideLayouts/slideLayout1.xml"), rel(2, "slideLayout", "../slideLayouts/slideLayout2.xml"), rel(3, "theme", "../theme/theme1.xml")])),
        ("ppt/slideLayouts/slideLayout1.xml", &d1),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", &rels(&[rel(1, "slideMaster", "../slideMasters/slideMaster1.xml")])),
        ("ppt/slideLayouts/slideLayout2.xml", &d2),
        ("ppt/slideLayouts/_rels/slideLayout2.xml.rels", &rels(&[rel(1, "slideMaster", "../slideMasters/slideMaster1.xml")])),
        ("ppt/slides/slide1.xml", &slide),
        ("ppt/slides/_rels/slide1.xml.rels", &rels(&[rel(1, "slideLayout", "../slideLayouts/slideLayout1.xml")])),
        ("ppt/theme/theme1.xml", &theme),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

    fn temporal(name: &str, b: &[u8]) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = testdir::shared_file(&format!("template-{}-{name}", N.fetch_add(1, Relaxed)));
        std::fs::write(&p, b).unwrap();
        p
    }
    fn settings() -> Settings {
        let mut a = Settings::default();
        a.set("nombre", "Ana <Pérez> & Cía");
        a.set("fuente", "Carlito");
        a.set("tam", "12");
        a
    }

    #[test]
    fn writer_ones_open_and_edit() {
        let a = settings();
        for b in [Sketch::Letter, Sketch::Curriculum, Sketch::Report, Sketch::Fax] {
            let x = builtin(b, &a);
            let mut e = document::edit::Editor::new(x.clone()).unwrap_or_else(|e| panic!("{b:?}: {e}"));
            assert!(e.doc.warnings.is_empty(), "{b:?}: {:?}", e.doc.warnings);
            assert!(!e.is_modified());
            // It can be saved as is (and this is checked by reading it back).
            e.bytes().unwrap();
            let p = temporal("a.docx", &x);
            let d = document::Document::open(&p).unwrap();
            std::fs::remove_file(p).unwrap();
            let mut f = render::Fonts::default();
            let pages = layout::layout_with(&d, &mut f, &mut |_| {});
            assert_eq!(pages.len(), 1, "{b:?} cabe en una página");
        }
        let x = String::from_utf8_lossy(&Package::from_bytes(builtin(Sketch::Letter, &a)).unwrap().part("word/document.xml").unwrap()).into_owned();
        assert!(x.contains("Ana &lt;Pérez&gt; &amp; Cía"));
        assert!(x.contains(&long_date()));
        let s = String::from_utf8_lossy(&Package::from_bytes(builtin(Sketch::Letter, &a)).unwrap().part("word/styles.xml").unwrap()).into_owned();
        assert!(s.contains("w:ascii=\"Carlito\"") && s.contains("<w:sz w:val=\"24\"/>"));
    }

    #[test]
    fn calc_ones_calculate() {
        let a = settings();
        for b in [Sketch::Invoice, Sketch::Quote, Sketch::Expenses, Sketch::Timetable] {
            let x = builtin(b, &a);
            let mut q = Package::from_bytes(x.clone()).unwrap();
            let l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap_or_else(|e| panic!("{b:?}: {e}"));
            let h = &l.sheets[0];
            assert!(h.warnings.is_empty(), "{b:?}: {:?}", h.warnings);
            assert!(l.warnings.is_empty(), "{b:?}: {:?}", l.warnings);
        }
        // Invoice: two lines and the total with VAT.
        let x = builtin(Sketch::Invoice, &a);
        let mut q = Package::from_bytes(x.clone()).unwrap();
        let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::new(x, false).unwrap();
        e.write(&mut l, 0, vec![(16, 1, "2".into()), (16, 2, "10".into()), (17, 1, "1".into()), (17, 2, "5,5".into())]).unwrap();
        let value = |l: &spreadsheet::Workbook, f: u32, c: u32| spreadsheet::eval::cell_value(l, &l.sheets[0], f, c);
        assert_eq!(value(&l, 16, 3), spreadsheet::eval::Value::Num(20.));
        assert_eq!(value(&l, 18, 3), spreadsheet::eval::Value::Txt(String::new()));
        // Base 25.5; VAT 5.355; IRPF 0; total 30.855.
        let total = match value(&l, 32, 3) {
            spreadsheet::eval::Value::Num(n) => n,
            v => panic!("{v:?}"),
        };
        assert!((total - 30.855).abs() < 1e-9, "{total}");
        e.bytes(&l).unwrap();
        // Timetable: changing the first time moves the rest.
        let x = builtin(Sketch::Timetable, &a);
        let mut q = Package::from_bytes(x.clone()).unwrap();
        let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::new(x, false).unwrap();
        e.write(&mut l, 0, vec![(3, 0, "9:00".into()), (3, 1, "Inglés".into())]).unwrap();
        assert_eq!(value(&l, 4, 0), spreadsheet::eval::Value::Num(10. / 24.));
        assert_eq!(value(&l, 18, 1), spreadsheet::eval::Value::Num(1.));
    }

    #[test]
    fn impress_ones_render() {
        let a = settings();
        for b in [Sketch::Light, Sketch::Dark] {
            let p = temporal("p.pptx", &builtin(b, &a));
            let mut f = render::Fonts::default();
            let r = presentation::open(&p, &mut f, &mut |_| {});
            std::fs::remove_file(p).unwrap();
            let r = r.unwrap_or_else(|e| panic!("{b:?}: {e}"));
            assert_eq!(r.pages.len(), 1);
            assert!(r.warnings.is_empty(), "{b:?}: {:?}", r.warnings);
        }
    }

    #[test]
    fn template_and_document() {
        let a = settings();
        let doc = builtin(Sketch::Report, &a);
        let (pl, ext) = to_template(doc.clone(), "docx").unwrap();
        assert_eq!(ext, "dotx");
        let ct = |b: &[u8]| String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("[Content_Types].xml").unwrap()).unwrap();
        assert!(ct(&pl).contains("wordprocessingml.template.main+xml"));
        let (d, ext) = to_document(pl, "DOTX").unwrap();
        assert_eq!(ext, "docx");
        assert!(ct(&d).contains("wordprocessingml.document.main+xml"));
        document::edit::Editor::new(d).unwrap();
        let (pl, ext) = to_template(builtin(Sketch::Expenses, &a), "xlsx").unwrap();
        assert_eq!(ext, "xltx");
        assert_eq!(to_document(pl, "xltx").unwrap().1, "xlsx");
        assert_eq!(to_template(builtin(Sketch::Light, &a), "pptx").unwrap().1, "potx");
        assert!(to_template(b"x".to_vec(), "csv").is_err());
        assert!(to_document(b"no es un zip".to_vec(), "dotx").is_err());
        assert!(to_document(b"no es un zip".to_vec(), "ott").is_err());
    }

    #[test]
    fn user_folder() {
        let d = testdir::TempDir::new("templates");
        std::fs::create_dir_all(d.join("sub.dotx")).unwrap();
        for n in ["b.dotx", "A.xltx", "c.ott", "nota.txt", ".oculta.dotx", "vacio.odt"] {
            std::fs::write(d.join(n), b"").unwrap();
        }
        let v: Vec<(String, Kind)> = list_in(&d).into_iter().map(|p| (p.name, p.kind)).collect();
        assert_eq!(v, [("A".into(), Kind::Calc), ("b".into(), Kind::Writer), ("c".into(), Kind::Writer), ("vacio".into(), Kind::Writer)]);
        assert!(list_in(&d.join("no-existe")).is_empty());
        std::fs::remove_dir_all(d).unwrap();
        assert!(is_template(Path::new("/x/A.XLTX")) && !is_template(Path::new("/x/a.xlsx")));
    }

    #[test]
    fn dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_805), (2026, 12, 18));
        assert_eq!(civil(-1), (1969, 12, 31));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }
}

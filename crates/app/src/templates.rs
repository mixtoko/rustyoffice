//! Templates: the built-in ones, made here in code (no binaries in the repository), and the user's,
//! in their templates folder (`xdg-user-dir TEMPLATES`, or `~/Templates`, `~/Plantillas`).
//!
//! Opening a template (`.dotx`, `.xltx`, `.potx`, `.ott`, `.ots`, `.otp`…) creates a new untitled
//! document based on it: saving never overwrites it.
use ooxml::light_sort::LightSort as _;
use crate::settings::Settings;
use ooxml::tree::escape as xml_escape;
use ooxml::Package;
use presentation::designs::DESIGNS;
use std::path::{Path, PathBuf};
pub use texts::language;
use texts::Texts;

pub(crate) mod texts;
#[cfg(test)]
mod tests_languages;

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
    /// One of the designs of `presentation::designs`.
    Slides(u8),
}
pub struct Builtin {
    pub name: &'static str,
    pub kind: Kind,
    pub sketch: Sketch,
}
const fn design(k: usize) -> Builtin {
    Builtin { name: DESIGNS[k].name, kind: Kind::Impress, sketch: Sketch::Slides(k as u8) }
}
pub const BUILTIN: [Builtin; 8 + DESIGNS.len()] = [
    Builtin { name: "Carta formal", kind: Kind::Writer, sketch: Sketch::Letter },
    Builtin { name: "Currículum", kind: Kind::Writer, sketch: Sketch::Curriculum },
    Builtin { name: "Informe", kind: Kind::Writer, sketch: Sketch::Report },
    Builtin { name: "Fax o nota", kind: Kind::Writer, sketch: Sketch::Fax },
    Builtin { name: "Factura", kind: Kind::Calc, sketch: Sketch::Invoice },
    Builtin { name: "Presupuesto", kind: Kind::Calc, sketch: Sketch::Quote },
    Builtin { name: "Gastos mensuales", kind: Kind::Calc, sketch: Sketch::Expenses },
    Builtin { name: "Horario semanal", kind: Kind::Calc, sketch: Sketch::Timetable },
    design(0),
    design(1),
    design(2),
    design(3),
    design(4),
    design(5),
    design(6),
    design(7),
];

/// The document of a built-in template, in the language of the interface and with the font and
/// the name from the preferences.
pub fn builtin(b: Sketch, a: &Settings) -> Vec<u8> {
    let (f, size, t) = (a.font(), a.size(), Texts::new(a.name()));
    let written = |section: &str| docx(&written(&t, section), &f, size, &t.language);
    let mut q = match b {
        Sketch::Letter => written("letter"),
        Sketch::Curriculum => written("curriculum"),
        Sketch::Report => written("report"),
        Sketch::Fax => written("fax"),
        Sketch::Invoice => xlsx(&invoice(&t, false), &f, size),
        Sketch::Quote => xlsx(&invoice(&t, true), &f, size),
        Sketch::Expenses => xlsx(&expenses(&t), &f, size),
        Sketch::Timetable => xlsx(&timetable(&t), &f, size),
        Sketch::Slides(k) => slides(k as usize, &f, &t),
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
    let first = crate::lang::tr("Hoja1");
    let mut q = match a.new_sheets() {
        1 => spreadsheet::blank::template(first),
        n => spreadsheet::blank::with_sheets(first, n),
    };
    let (f, t) = (a.font(), a.size());
    if f != crate::settings::DEFAULT_FONT || t != crate::settings::DEFAULT_SIZE {
        if let Ok(s) = q.part("xl/styles.xml").map(|s| String::from_utf8_lossy(&s).into_owned()) {
            let s = s.replace("<sz val=\"11\"/>", &format!("<sz val=\"{}\"/>", (t * 2.).round() / 2.)).replace("<name val=\"Calibri\"/>", &format!("<name val=\"{}\"/>", xml_escape(&f)));
            q.set("xl/styles.xml", s.into_bytes());
            q.set("xl/theme/theme1.xml", spreadsheet::theme_edit::new_theme(&f).into_bytes());
        }
    }
    q
}

// ---------- User templates ----------

/// In a test, only what it has put in its folder.
#[cfg(test)]
pub fn folder() -> Option<PathBuf> {
    crate::settings::here("Templates")
}
/// The user's templates folder. It does not need to exist.
#[cfg(not(test))]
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
    Some(d.filter(|d| d != &home).unwrap_or_else(|| {
        let mut names = ["Templates", "Plantillas"];
        if !crate::lang::english() {
            names.reverse();
        }
        // The one there is, also when the language is another one now.
        home.join(names.into_iter().find(|n| home.join(n).is_dir()).unwrap_or(names[0]))
    }))
}
pub fn is_template(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(e.as_str(), "dotx" | "dotm" | "xltx" | "xltm" | "potx" | "potm" | "ott" | "ots" | "otp" | "otg")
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

/// A template or a document used as a base, as the document to start with and its extension.
pub fn read(path: &Path) -> Result<(Vec<u8>, &'static str), String> {
    use std::io::Read;
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    // Opening a pipe would wait for ever.
    if std::fs::metadata(path).is_ok_and(|m| !m.is_file()) {
        return Err("No es un archivo.".into());
    }
    let f = std::fs::File::open(path).map_err(|e| trf!("No se puede leer la plantilla: {}", e))?;
    let mut b = vec![];
    f.take(MAX_TEMPLATE + 1).read_to_end(&mut b).map_err(|e| e.to_string())?;
    if b.len() as u64 > MAX_TEMPLATE {
        return Err("La plantilla es demasiado grande.".to_string());
    }
    to_document(b, &ext)
}

// ---------- What new documents start with ----------

/// The template new documents of a kind start with, if it is not a blank one.
#[derive(Clone, PartialEq, Debug)]
pub enum Start {
    /// Its place in `BUILTIN`.
    Builtin(usize),
    Own(PathBuf),
}
/// In the settings, a built-in one goes by its name; the user's, by their path.
const BUILTIN_MARK: &str = "integrada:";
fn start_key(k: Kind) -> &'static str {
    match k {
        Kind::Writer => "plantilla_textos",
        Kind::Calc => "plantilla_hojas",
        Kind::Impress => "plantilla_presentaciones",
    }
}
pub fn start(a: &Settings, k: Kind) -> Option<Start> {
    let v = a.value(start_key(k))?;
    match v.strip_prefix(BUILTIN_MARK) {
        Some(n) => BUILTIN.iter().position(|b| b.kind == k && b.name == n).map(Start::Builtin),
        None => Some(PathBuf::from(v)).filter(|p| p.is_absolute()).map(Start::Own),
    }
}
/// `None` goes back to the blank one. A path the settings cannot keep as it is is refused.
pub fn set_start(a: &mut Settings, k: Kind, s: Option<&Start>) -> Result<(), String> {
    let v = match s {
        None => {
            a.remove(start_key(k));
            return Ok(());
        }
        Some(Start::Builtin(i)) => format!("{BUILTIN_MARK}{}", BUILTIN[*i].name),
        Some(Start::Own(p)) => p.to_str().unwrap_or_default().to_string(),
    };
    let mut next = a.clone();
    next.set(start_key(k), v);
    if start(&Settings::parse(&next.text()), k).as_ref() != s {
        return Err("el nombre de esa plantilla no se puede guardar".into());
    }
    *a = next;
    Ok(())
}
/// The document to start with.
pub fn start_bytes(s: &Start, a: &Settings) -> Result<(Vec<u8>, &'static str), String> {
    match s {
        Start::Builtin(i) => Ok((builtin(BUILTIN[*i].sketch, a), BUILTIN[*i].kind.ext())),
        Start::Own(p) => read(p),
    }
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
        // A drawing goes with the name of what it is.
        "otg" => odf::slides::to_pptx(&b).map(|c| (c.bytes, "odg")),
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

fn docx(body: &str, font: &str, size: f32, language: &str) -> Package {
    let t = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let f = xml_escape(font);
    let language = xml_escape(language);
    let (page_w, page_h) = page();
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
    let levels: String = (0..9).map(|l| format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\"/></w:rPr></w:lvl>", ["•", "–"][l % 2], 720 + 360 * l)).collect();
    let numbering = format!("{X}<w:numbering xmlns:w=\"{W}\"><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{levels}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>");
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"{t}.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{t}.styles+xml\"/><Override PartName=\"/word/settings.xml\" ContentType=\"{t}.settings+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"{t}.numbering+xml\"/></Types>")),
        ("_rels/.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/></Relationships>")),
        ("word/_rels/document.xml.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/><Relationship Id=\"rId3\" Type=\"{R}/settings\" Target=\"settings.xml\"/></Relationships>")),
        ("word/document.xml", &format!("{X}<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"{page_w}\" w:h=\"{page_h}\"/><w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>")),
        ("word/styles.xml", &format!("{X}<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/><w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/><w:lang w:val=\"{language}\" w:eastAsia=\"en-US\" w:bidi=\"ar-SA\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{styles}</w:styles>")),
        ("word/numbering.xml", &numbering),
        ("word/settings.xml", &document::blank::settings()),
    ])
}

/// Width and height of the paper of the country, in twentieths of a point.
fn page() -> (u32, u32) {
    ooxml::paper::usual_twips()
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
fn bullet_at(level: u8, t: &str) -> String {
    para("", &format!("<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"1\"/></w:numPr><w:spacing w:after=\"60\"/>", level.min(8)), "", t)
}
/// A document with an outline: titles, and bullets with their level.
pub fn outline_document(v: &[(String, Vec<(u8, String)>)], a: &Settings) -> Package {
    let body: String = v.iter().flat_map(|(t, l)| std::iter::once(para("Heading1", "", "", t)).chain(l.iter().map(|(n, s)| bullet_at(*n, s)))).collect();
    docx(&body, &a.font(), a.size(), &ooxml::text_language())
}
/// A document with the styles of the others and only that body.
pub fn headed_document(a: &Settings, body: &str) -> Package {
    docx(body, &a.font(), a.size(), &ooxml::text_language())
}
pub fn heading(t: &str) -> String {
    para("Heading1", "", "", t)
}
/// The width of the text of these documents, in twentieths of a point.
pub fn text_width() -> f32 {
    page().0.saturating_sub(2 * 1417).max(1000) as f32
}
/// Table with thin borders; the first row bold and shaded if `with_header`.
fn table(widths: &[u32], rows: &[Vec<String>], with_header: bool) -> String {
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

/// A document from the lines of its section, each with the letter of what it is (`es.txt` says them).
fn written(t: &Texts, section: &str) -> String {
    const GREY: &str = "<w:i/><w:iCs/><w:color w:val=\"595959\"/>";
    const BOLD: &str = "<w:b/><w:bCs/>";
    const RULE: &str = "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"12\" w:space=\"4\" w:color=\"1F3864\"/></w:pBdr><w:spacing w:after=\"240\"/>";
    let lines = t.section(section).unwrap_or_default();
    let mut lines = lines.iter().map(|l| (l.as_bytes().first().copied().unwrap_or(b'P'), l.get(2..).unwrap_or_default())).peekable();
    let mut o = String::new();
    while let Some((kind, text)) = lines.next() {
        if matches!(kind, b'H' | b'W') {
            let cells = |s: &str| s.split('|').map(|c| t.fill(c)).collect::<Vec<_>>();
            let mut rows = vec![cells(text)];
            while let Some((_, s)) = lines.next_if(|l| l.0 == b'W') {
                rows.push(cells(s));
            }
            // Across the text, whose margins are always the same.
            let across = page().0 - 2 * 1417;
            let widths = if rows[0].len() == 3 { vec![3000, 2000, across - 5000] } else { vec![2200, across - 2200] };
            o += &table(&widths, &rows, kind == b'H');
            continue;
        }
        let text = &t.fill(text);
        o += &match kind {
            b'T' => para("Title", "", "", text),
            b'S' => para("Subtitle", "", "", text),
            b'C' => para("Subtitle", "<w:spacing w:after=\"60\"/>", "", text),
            b'F' => para("Title", RULE, BOLD, text),
            b'1' => para("Heading1", "", "", text),
            b'2' => para("Heading2", "", "", text),
            b'R' => para("", "<w:spacing w:after=\"0\"/><w:jc w:val=\"right\"/>", "", text),
            b'D' => para("", "<w:jc w:val=\"right\"/>", "", text),
            b'L' => para("", "<w:spacing w:after=\"0\"/>", "", text),
            b'J' => para("", "<w:jc w:val=\"both\"/>", "", text),
            b'B' => para("", "", BOLD, text),
            b'I' => para("", "<w:spacing w:after=\"60\"/>", GREY, text),
            b'*' => bullet_at(0, text),
            _ => para("", "", "", text),
        };
    }
    o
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
    name: String,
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
        let cols: String = self.widths.iter().map(|(c, w)| format!("<col min=\"{0}\" max=\"{0}\" width=\"{w}\" customWidth=\"1\" bestFit=\"1\"/>", c + 1)).collect();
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
        // As wide as the paper, whatever fonts there are: the column of the amounts went to a page of its own.
        let page = format!("<pageSetup paperSize=\"{}\" orientation=\"{}\" fitToWidth=\"1\" fitToHeight=\"0\"/>", if ooxml::paper::is_letter() { 1 } else { 9 }, if self.horizontal { "landscape" } else { "portrait" });
        let fitting = "<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>";
        format!("{X}<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\">{fitting}<sheetViews><sheetView{grid_attr} workbookViewId=\"0\">{panel}</sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>{cols}{s}{comb}<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>{page}</worksheet>")
    }
}
const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
// Cell styles of the templates (indices into `cellXfs`).
const BOLD: u32 = 1;
const TITLE: u32 = 2;
const HEADER: u32 = 3;
const BOXED: u32 = 4;
const MONEY: u32 = 5;
const TOTAL: u32 = 6;
const DATE: u32 = 7;
const TIME: u32 = 8;
const PERCENT: u32 = 9;
const LABEL_W: u32 = 10;
const NOTE: u32 = 11;
const SOFT: u32 = 12;
/// As `PERCENT`, but the rates of some countries have decimals.
const RATE: u32 = 13;

fn xlsx(h: &Sheet, font: &str, size: f32) -> Package {
    let f = xml_escape(font);
    let size = (size * 2.).round() / 2.;
    let letter = |extra: &str, k: f32| format!("<font>{extra}<sz val=\"{}\"/><name val=\"{f}\"/><family val=\"2\"/><scheme val=\"minor\"/></font>", (size * k).round().max(1.));
    // By their name, so that they follow the colours of the workbook.
    let theme = ooxml::theme::Theme::default();
    let of_theme = |slot, tone| ooxml::theme::picked::sml_text(theme.picked(slot, tone));
    let (dark, light, grey) = (of_theme(4, -50), of_theme(8, 80), of_theme(1, -25));
    let fonts = [
        letter("<color theme=\"1\"/>", 1.),
        letter("<b/><color theme=\"1\"/>", 1.),
        letter(&format!("<b/><color{dark}/>"), 1.6),
        letter("<b/><color theme=\"0\"/>", 1.),
        letter(&format!("<i/><color{}/>", of_theme(0, 35)), 0.9),
    ]
    .concat();
    let thin = ["left", "right", "top", "bottom"].map(|k| format!("<{k} style=\"thin\"><color{grey}/></{k}>")).concat() + "<diagonal/>";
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
        xf(if ooxml::paper::is_letter() { 10 } else { 9 }, 0, 0, 1, ""),
    ];
    let code = |n: u32, c: &str| format!("<numFmt numFmtId=\"{n}\" formatCode=\"{}\"/>", xml_escape(c));
    let formats = [code(164, texts::currency()), code(165, ooxml::regional::current().short_date), code(166, texts::time())].concat();
    let styles = format!(
        "{X}<styleSheet xmlns=\"{M}\"><numFmts count=\"3\">{formats}</numFmts><fonts count=\"5\">{fonts}</fonts><fills count=\"4\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor{dark}/><bgColor indexed=\"64\"/></patternFill></fill><fill><patternFill patternType=\"solid\"><fgColor{light}/><bgColor indexed=\"64\"/></patternFill></fill></fills><borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border>{thin}</border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
        xfs.len(),
        xfs.concat()
    );
    let mut q = spreadsheet::blank::template(&h.name);
    q.set("xl/styles.xml", styles.into_bytes());
    q.set("xl/theme/theme1.xml", spreadsheet::theme_edit::new_theme(font).into_bytes());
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
fn invoice(t: &Texts, quote: bool) -> Sheet {
    let [tax_id, address, city, phone, client, client_name, date, item, quantity, price, amount, net, tax, total] = &t.sheet("bill");
    // The quote has two more: until when it is valid, and the discount.
    let ([sheet, title, number, sample, note, note_2], [valid, discount]) = if quote {
        let [sheet, title, number, sample, valid, discount, terms, accepted] = t.sheet("quote");
        ([sheet, title, number, sample, terms, accepted], [valid, discount])
    } else {
        (t.sheet("invoice"), Default::default())
    };
    let mut h = Sheet { name: sheet, hide_gridlines: true, ..Default::default() };
    // Columns: item, quantity, price, [discount], amount.
    let imp = if quote { 4 } else { 3 };
    h.widths = if quote { vec![(0, 40.), (1, 10.), (2, 15.), (3, 11.), (4, 16.)] } else { vec![(0, 46.), (1, 10.), (2, 16.), (3, 17.)] };
    h.t(0, 0, &title, TITLE);
    h.t(0, imp - 1, &number, LABEL_W);
    h.t(0, imp, &sample, BOXED);
    h.t(1, imp - 1, date, LABEL_W);
    let today = today_serial();
    h.n(1, imp, today, DATE);
    if quote {
        h.t(2, imp - 1, &valid, LABEL_W);
        h.f(2, imp, format!("{}+30", cell(1, imp)), CachedValue::N(today + 30.), DATE);
    }
    h.t(3, 0, &t.name, BOLD);
    for (i, s) in [tax_id, address, city, phone].iter().enumerate() {
        h.t(4 + i as u32, 0, s, 0);
    }
    h.t(9, 0, client, BOLD);
    for (i, s) in [client_name, tax_id, address, city].iter().enumerate() {
        h.t(10 + i as u32, 0, s, 0);
    }
    let header = 15;
    let mut titles = vec![item, quantity, price];
    if quote {
        titles.push(&discount);
    }
    titles.push(amount);
    for (k, s) in titles.iter().enumerate() {
        h.t(header, k as u32, s, HEADER);
    }
    let (a, z) = (header + 1, header + 12);
    for f in a..=z {
        h.v(f, 0, BOXED);
        h.v(f, 1, BOXED);
        h.v(f, 2, MONEY);
        let (b, c) = (cell(f, 1), cell(f, 2));
        let formula = if quote {
            h.v(f, 3, PERCENT);
            format!("IF({b}=\"\",\"\",{b}*{c}*(1-{}))", cell(f, 3))
        } else {
            format!("IF({b}=\"\",\"\",{b}*{c})")
        };
        h.f(f, imp, formula, CachedValue::Empty, MONEY);
    }
    let base = z + 2;
    let col = |f| cell(f, imp);
    h.t(base, imp - 1, net, LABEL_W);
    h.f(base, imp, format!("SUM({}:{})", col(a), col(z)), CachedValue::N(0.), MONEY);
    let (rate, name) = texts::sales_tax();
    h.t(base + 1, imp - 2, name.unwrap_or(tax), LABEL_W);
    h.n(base + 1, imp - 1, rate, RATE);
    h.f(base + 1, imp, format!("{}*{}", col(base), cell(base + 1, imp - 1)), CachedValue::N(0.), MONEY);
    let mut end = base + 2;
    if let Some(l) = t.section("withholding").filter(|_| !quote && texts::withholding()) {
        h.t(end, imp - 2, &l.concat(), LABEL_W);
        h.n(end, imp - 1, 0., PERCENT);
        h.f(end, imp, format!("-{}*{}", col(base), cell(end, imp - 1)), CachedValue::N(0.), MONEY);
        end += 1;
    }
    h.t(end, imp - 1, total, LABEL_W);
    h.f(end, imp, format!("SUM({}:{})", col(base), col(end - 1)), CachedValue::N(0.), TOTAL);
    for (i, s) in [note, note_2].iter().enumerate() {
        h.t(end + 2 + i as u32, 0, s, NOTE);
    }
    h
}
fn expenses(t: &Texts) -> Sheet {
    let all: [String; 23] = t.sheet("expenses");
    let ([sheet, title, help, category, total, average, income, spent], cats, [all_spent, saved, saved_percent]) = (all.first_chunk::<8>().unwrap(), &all[8..20], all.last_chunk::<3>().unwrap());
    let mut h = Sheet { name: sheet.clone(), frozen: Some((3, 1)), horizontal: true, ..Default::default() };
    h.t(0, 0, title, TITLE);
    h.t(1, 0, help, NOTE);
    h.widths = vec![(0, 28.)];
    h.widths.extend((1..=12).map(|c| (c, 10.5)));
    h.widths.extend([(13, 12.), (14, 11.)]);
    h.t(2, 0, category, HEADER);
    for (i, m) in t.words().months_short.iter().enumerate() {
        h.t(2, 1 + i as u32, &capital(m), HEADER);
    }
    h.t(2, 13, total, HEADER);
    h.t(2, 14, average, HEADER);
    let row = |h: &mut Sheet, f: u32, name: &str, e: u32| {
        h.t(f, 0, name, e);
        (1..=12).for_each(|c| h.v(f, c, MONEY));
        h.f(f, 13, format!("SUM({}:{})", cell(f, 1), cell(f, 12)), CachedValue::N(0.), TOTAL);
        h.f(f, 14, format!("{}/12", cell(f, 13)), CachedValue::N(0.), MONEY);
    };
    row(&mut h, 3, income, SOFT);
    h.t(5, 0, spent, BOLD);
    let (a, z) = (6, 6 + cats.len() as u32 - 1);
    for (i, c) in cats.iter().enumerate() {
        row(&mut h, a + i as u32, c, BOXED);
    }
    let (tg, ah, pc) = (z + 1, z + 2, z + 3);
    h.t(tg, 0, all_spent, SOFT);
    h.t(ah, 0, saved, SOFT);
    h.t(pc, 0, saved_percent, SOFT);
    for c in 1..=13 {
        h.f(tg, c, format!("SUM({}:{})", cell(a, c), cell(z, c)), CachedValue::N(0.), TOTAL);
        h.f(ah, c, format!("{}-{}", cell(3, c), cell(tg, c)), CachedValue::N(0.), TOTAL);
        h.f(pc, c, format!("IF({0}=0,\"\",{1}/{0})", cell(3, c), cell(ah, c)), CachedValue::Empty, PERCENT);
    }
    h.f(tg, 14, format!("{}/12", cell(tg, 13)), CachedValue::N(0.), MONEY);
    h.f(ah, 14, format!("{}/12", cell(ah, 13)), CachedValue::N(0.), MONEY);
    h
}
/// The first letter as a capital one: days and months are headings here.
fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
fn timetable(t: &Texts) -> Sheet {
    let [sheet, title, week, time, busy] = t.sheet("timetable");
    let mut h = Sheet { name: sheet, frozen: Some((3, 1)), horizontal: true, ..Default::default() };
    h.t(0, 0, &title, TITLE);
    h.t(1, 0, &week, NOTE);
    h.widths = vec![(0, 9.)];
    h.widths.extend((1..=7).map(|c| (c, 17.)));
    h.t(2, 0, &time, HEADER);
    for (i, d) in t.words().days.iter().cycle().skip(1).take(7).enumerate() {
        h.t(2, 1 + i as u32, &capital(d), HEADER);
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
    h.t(tot, 0, &busy, LABEL_W);
    for c in 1..=7 {
        h.f(tot, c, format!("COUNTA({}:{})", cell(a, c), cell(a + n - 1, c)), CachedValue::N(0.), SOFT);
    }
    h
}

// ---------- RustyImpress ----------

/// A design with its cover ready: the title to be written, and who and when.
fn slides(k: usize, font: &str, t: &Texts) -> Package {
    const COVER: &str = "ppt/slides/slide1.xml";
    let mut q = presentation::designs::designed(k, font);
    if let Some(mut s) = q.part(COVER).ok().and_then(|b| String::from_utf8(b).ok()) {
        if let Some(at) = s.rfind("<a:endParaRPr") {
            let who = if t.name.trim().is_empty() { t.date.clone() } else { format!("{} · {}", t.name, t.date) };
            s.insert_str(at, &format!("<a:r><a:rPr lang=\"{}\"/><a:t>{}</a:t></a:r>", xml_escape(&t.language), xml_escape(&who)));
            q.set(COVER, s.into_bytes());
        }
    }
    q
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
        assert!(x.contains(&texts::long_date("es-ES")));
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
            // The total is printed beside what it adds up.
            assert_eq!(h.print.fit, Some((1, 0)), "{b:?}");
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
        for b in (0..DESIGNS.len() as u8).map(Sketch::Slides) {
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
        assert_eq!(to_template(builtin(Sketch::Slides(0), &a), "pptx").unwrap().1, "potx");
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

    /// What the templates have changes with the language: names of sheets, formulas, dates.
    #[test]
    fn office_opens_them_in_every_language() {
        let mut bad = vec![];
        for l in crate::lang::Lang::ALL {
            crate::lang::set_global(l);
            for a in [Settings::default(), settings()] {
                let blank = [("a blank document", blank_document(&a)), ("a blank workbook", blank_workbook(&a))].map(|(n, mut q)| (n, q.write().unwrap()));
                for (n, b) in blank.into_iter().chain(BUILTIN.iter().map(|b| (b.name, builtin(b.sketch, &a)))) {
                    bad.extend(interop::strict::problems(&b).into_iter().map(|e| format!("{n} in {l:?}: {e}")));
                    // Without it Word opens them in compatibility mode.
                    let mut q = Package::from_bytes(b).unwrap();
                    if q.exists("word/document.xml") && !q.part("word/settings.xml").is_ok_and(|x| String::from_utf8_lossy(&x).contains("compatibilityMode")) {
                        bad.push(format!("{n} in {l:?}: of no version of Word"));
                    }
                }
            }
        }
        crate::lang::set_global(crate::lang::Lang::Es);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}

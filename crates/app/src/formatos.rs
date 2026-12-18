//! File formats: what each file is by its content, and translation of OpenDocument and of the
//! legacy binary Office formats.
//!
//! The engines only understand OOXML. ODT, ODS and ODP are translated in memory when opened and
//! when editing starts, and back when saving to an OpenDocument file. Legacy .doc, .xls and .ppt
//! are only read: saving one offers the modern format instead.
use ooxml::Paquete;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Marker at the start of a read failure: it is not an error, the file has to be viewed outside.
pub const AJENA: char = '\u{1}';
pub fn ajena(e: &str) -> Option<String> {
    e.strip_prefix(AJENA).map(String::from)
}

const ODF_PLANO: &[&str] = &["fodt", "fods", "fodp", "fodg"];

/// Legacy binary formats: read, never written.
const ANTIGUAS: &[&str] = &["doc", "dot", "xls", "xlt", "ppt", "pps", "pot"];
pub fn antigua(p: &Path) -> bool {
    ANTIGUAS.contains(&extension(p).as_str())
}

const CIFRADO: &str = "El archivo tiene contraseña: todavía no se pueden abrir .doc, .xls ni .ppt cifrados.";

fn extension(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// OpenDocument type by content (or flat ODF, by its root), or `None` if it is not one.
pub fn odf(p: &Path) -> Option<odf::Tipo> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut ini = vec![0u8; 512];
    let n = f.read(&mut ini).ok()?;
    ini.truncate(n);
    if let Some(t) = odf::tipo(&ini) {
        return Some(t);
    }
    let ext = extension(p);
    if ini.starts_with(b"PK") && matches!(ext.as_str(), "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg") {
        // `mimetype` compressed, or not first: the ZIP has to be opened.
        let m = Paquete::abrir(p).ok()?.parte("mimetype").ok()?;
        let m = String::from_utf8_lossy(&m);
        return [("text", odf::Tipo::Texto), ("spreadsheet", odf::Tipo::Hoja), ("presentation", odf::Tipo::Presentacion), ("graphics", odf::Tipo::Dibujo)]
            .into_iter()
            .find(|(k, _)| m.trim().starts_with(&format!("application/vnd.oasis.opendocument.{k}")))
            .map(|x| x.1);
    }
    if ODF_PLANO.contains(&ext.as_str()) {
        let s = String::from_utf8_lossy(&ini);
        if s.contains("office:document") {
            return Some(match ext.as_str() {
                "fodt" => odf::Tipo::Texto,
                "fods" => odf::Tipo::Hoja,
                "fodg" => odf::Tipo::Dibujo,
                _ => odf::Tipo::Presentacion,
            });
        }
    }
    None
}

/// Whether the file is an OLE compound file (legacy Office, or encrypted OOXML).
fn compuesto(p: &Path) -> bool {
    let mut ini = [0u8; 8];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut ini)).is_ok() && ini == binario::FIRMA
}

/// Kind of document by content, for files that are not plain OOXML: OpenDocument or legacy
/// binary. An encrypted file goes by its extension, so that it opens in the right place and
/// says it has a password.
pub fn tipo(p: &Path) -> Option<odf::Tipo> {
    if compuesto(p) {
        let b = std::fs::read(p).ok().filter(|b| b.len() <= binario::MAX_ARCHIVO)?;
        return match binario::tipo(&b)? {
            binario::Tipo::Texto => Some(odf::Tipo::Texto),
            binario::Tipo::Hoja => Some(odf::Tipo::Hoja),
            binario::Tipo::Presentacion => Some(odf::Tipo::Presentacion),
            binario::Tipo::Cifrado => Some(match extension(p).as_str() {
                "xls" | "xlt" | "xlsx" | "xlsm" | "xltx" | "xltm" => odf::Tipo::Hoja,
                "ppt" | "pps" | "pot" | "pptx" | "pptm" | "ppsx" | "potx" => odf::Tipo::Presentacion,
                _ => odf::Tipo::Texto,
            }),
        };
    }
    odf(p)
}

/// Reads a file as OOXML: the file itself, or its translation if it is OpenDocument; with its warnings.
pub fn leer(p: &Path) -> Result<(Vec<u8>, Vec<String>), String> {
    let b = std::fs::read(p).map_err(|e| e.to_string())?;
    if b.starts_with(&binario::FIRMA) {
        let c = match binario::tipo(&b) {
            Some(binario::Tipo::Cifrado) => return crate::encrypted::open_office(p, &b).unwrap_or_else(|| Err(CIFRADO.into())),
            Some(binario::Tipo::Texto) => binario::doc::a_docx(&b),
            Some(binario::Tipo::Hoja) => binario::xls::a_xlsx(&b),
            Some(binario::Tipo::Presentacion) => binario::ppt::a_pptx(&b),
            None => Err("No se reconoce el contenido de este archivo.".into()),
        }
        // If the translation fails, LibreOffice may still show it.
        .map_err(|e| format!("{AJENA}{e}"))?;
        return Ok((c.bytes, c.avisos));
    }
    match odf(p) {
        None => Ok((b, vec![])),
        Some(t) => {
            let b = crate::encrypted::open_odf(p, b)?;
            let c = match t {
                odf::Tipo::Texto => odf::texto::a_docx(&b),
                odf::Tipo::Hoja => odf::hojas::a_xlsx(&b),
                odf::Tipo::Presentacion | odf::Tipo::Dibujo => odf::laminas::a_pptx(&b),
            }
            .map_err(|e| format!("{AJENA}{e}"))?;
            Ok((c.bytes, c.avisos))
        }
    }
}

/// OOXML package for the readers: the file as is, or its in-memory translation.
pub fn paquete(p: &Path) -> Result<(Paquete, Vec<String>), String> {
    if !traducido(p) {
        return Paquete::abrir(p).map(|q| (q, vec![])).map_err(|e| e.to_string());
    }
    let (b, avisos) = leer(p)?;
    Paquete::de_bytes(b).map(|q| (q, avisos)).map_err(|e| e.to_string())
}

/// Whether what the tab holds is a translation and not the file itself.
fn traducido(p: &Path) -> bool {
    compuesto(p) || odf(p).is_some()
}

/// Whether writing to `destino` means writing OpenDocument: by the extension or, if it is the tab's
/// own file, by what it was.
fn tipo_destino(destino: &Path, propio: &Path) -> Option<odf::Tipo> {
    match extension(destino).as_str() {
        "odt" | "ott" => Some(odf::Tipo::Texto),
        "ods" | "ots" => Some(odf::Tipo::Hoja),
        "odp" | "otp" => Some(odf::Tipo::Presentacion),
        "odg" | "otg" => Some(odf::Tipo::Dibujo),
        _ if destino == propio => odf(propio),
        _ => None,
    }
}

/// What has to be written to `destino` from the tab's OOXML, and what is lost.
pub fn para_guardar(destino: &Path, propio: &Path, ooxml: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    if antigua(destino) {
        return Err("los formatos antiguos de Office no se escriben: usa Guardar como".into());
    }
    if ODF_PLANO.contains(&extension(destino).as_str()) {
        return Err("no se escribe OpenDocument plano: usa Guardar como para elegir .odt, .ods, .odp u .odg".into());
    }
    match tipo_destino(destino, propio) {
        Some(t) => {
            let c = match t {
                odf::Tipo::Texto => odf::texto::de_docx(&ooxml),
                odf::Tipo::Hoja => odf::hojas::de_xlsx(&ooxml),
                odf::Tipo::Presentacion => odf::laminas::de_pptx(&ooxml),
                odf::Tipo::Dibujo => odf::laminas::de_pptx_dibujo(&ooxml),
            }?;
            let mut avisos = c.avisos;
            // Whatever was not translated on opening does not reach the new file either.
            if odf(propio).is_some() {
                if let Ok((_, mut antes)) = leer(propio) {
                    antes.retain(|a| !avisos.contains(a));
                    avisos.splice(0..0, antes);
                }
            }
            Ok((c.bytes, avisos))
        }
        // What was translated on opening is stored uncompressed, to open fast; on disk, compressed.
        None if traducido(propio) => Ok((recomprimir(&ooxml)?, vec![])),
        None => Ok((ooxml, vec![])),
    }
}

fn recomprimir(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut q = Paquete::de_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let nombres: Vec<String> = q.nombres().map(String::from).collect();
    for n in nombres {
        // Marked as changed, they are written again compressed.
        let v = q.parte(&n).map_err(|e| e.to_string())?;
        q.poner(&n, v);
    }
    q.escribir().map_err(|e| e.to_string())
}

/// The name with the OOXML extension that matches an OpenDocument or legacy binary one.
pub fn en_ooxml(nombre: &str) -> String {
    let (base, ext) = nombre.rsplit_once('.').unwrap_or((nombre, ""));
    match ext.to_lowercase().as_str() {
        "odt" | "ott" | "fodt" | "doc" | "dot" => format!("{base}.docx"),
        "ods" | "ots" | "fods" | "xls" | "xlt" => format!("{base}.xlsx"),
        "odp" | "otp" | "fodp" | "ppt" | "pps" | "pot" => format!("{base}.pptx"),
        _ => nombre.to_string(),
    }
}

/// Losses from saving in a format are reported once per file and session.
pub fn avisar_una_vez(destino: &Path, avisos: &[String]) -> Option<String> {
    static VISTOS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    if avisos.is_empty() {
        return None;
    }
    let mut v = VISTOS.lock().ok()?;
    if v.iter().any(|x| x == destino) {
        return None;
    }
    v.push(destino.to_path_buf());
    Some(avisos.join("; "))
}

/// Formats each kind of tab can be saved in with Save As.
pub const DE_TEXTO: &[&str] = &["docx", "odt", "txt", "html", "htm", "rtf"];
pub const DE_HOJA: &[&str] = &["xlsx", "ods", "csv"];
pub const DE_LAMINAS: &[&str] = &["pptx", "odp"];
/// Drawings only save as ODG; PDF, PNG and SVG go through export.
pub const DE_DIBUJO: &[&str] = &["odg"];

#[cfg(test)]
mod pruebas {
    use super::*;

    fn odt_minimo() -> Vec<u8> {
        let mut e = documento::edicion::Editor::en_blanco();
        let s = e.inicio();
        e.escribir((s, s), "Hola desde ODT", &[]).unwrap();
        odf::texto::de_docx(&e.bytes().unwrap()).unwrap().bytes
    }

    #[test]
    fn por_contenido_y_de_vuelta() {
        let d = std::env::temp_dir().join(format!("oficina-formatos-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let odt = d.join("a.odt");
        std::fs::write(&odt, odt_minimo()).unwrap();
        assert_eq!(odf(&odt), Some(odf::Tipo::Texto));
        // With another extension, the content decides.
        let raro = d.join("a.bin");
        std::fs::write(&raro, odt_minimo()).unwrap();
        assert_eq!(odf(&raro), Some(odf::Tipo::Texto));
        let (docx, _) = leer(&odt).unwrap();
        assert!(Paquete::de_bytes(docx.clone()).unwrap().existe("word/document.xml"));
        // Saving to the same .odt writes ODT; as .docx, a compressed DOCX.
        let (b, _) = para_guardar(&odt, &odt, docx.clone()).unwrap();
        assert_eq!(odf::tipo(&b), Some(odf::Tipo::Texto));
        let (b, _) = para_guardar(&d.join("b.docx"), &odt, docx.clone()).unwrap();
        assert!(odf::tipo(&b).is_none() && b.len() < docx.len());
        assert!(para_guardar(&d.join("c.fodt"), &odt, docx).is_err());
        // An ODS spreadsheet still without a translator: it is viewed outside.
        let mut q = Paquete::nuevo(&[]);
        q.poner("mimetype", b"application/vnd.oasis.opendocument.spreadsheet".to_vec());
        let ods = d.join("h.ods");
        std::fs::write(&ods, q.escribir().unwrap()).unwrap();
        assert_eq!(odf(&ods), Some(odf::Tipo::Hoja));
        let _ = leer(&ods).map_err(|e| assert!(ajena(&e).is_some()));
        assert_eq!(en_ooxml("a.b.ODT"), "a.b.docx");
        assert_eq!(avisar_una_vez(&odt, &["x".into()]), Some("x".into()));
        assert_eq!(avisar_una_vez(&odt, &["x".into()]), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}

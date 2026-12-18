//! Sheet and workbook protection between ODS and XLSX.
//!
//! ODS keeps one digest of the password (`table:protection-key`); XLSX keeps its own hashes.
//! The ODS key travels inside the XLSX in RustyOffice's `ro:` attributes, so it comes back
//! unchanged; an Excel 16-bit hash becomes the double hash LibreOffice writes, and back.
use super::escapado;
use ooxml::clave::Claves;
use ooxml::xml::Nodo;

/// Namespaces every translated workbook and sheet declares: `ro` marks a document from ODS.
pub(super) const NS_XLSX: &str = " xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:ro=\"urn:rustyoffice:odf\" mc:Ignorable=\"ro\"";

/// What `loext:table-protection` says and its XLSX attribute; in XLSX, "1" means not allowed.
const PERMISOS: [(&str, &str); 6] = [
    ("select-protected-cells", "selectLockedCells"),
    ("select-unprotected-cells", "selectUnlockedCells"),
    ("insert-columns", "insertColumns"),
    ("insert-rows", "insertRows"),
    ("delete-columns", "deleteColumns"),
    ("delete-rows", "deleteRows"),
];

fn xml(v: Vec<(String, String)>) -> String {
    v.into_iter().map(|(k, x)| format!(" {k}=\"{}\"", escapado(&x))).collect()
}

/// XLSX attributes for an ODS key: `password` when it is Excel's hash, plus the key itself.
pub(super) fn claves_xlsx(clave: Option<&str>, alg: Option<&str>, alg2: Option<&str>, libro: bool) -> String {
    let Some(k) = clave.filter(|k| !k.trim().is_empty()) else { return String::new() };
    // ODF 1.2: SHA-1 when nothing is said.
    let a = alg.unwrap_or(ooxml::clave::ODF_SHA1);
    xml(Claves::de_odf(k.trim(), a, alg2).atributos(libro))
}

/// `sheetProtection` from the table and its `loext:table-protection`, if it is protected.
pub(super) fn hoja_xlsx(claves: &str, permisos: Option<&Nodo>) -> String {
    let mut o = format!("<sheetProtection{claves} sheet=\"1\" objects=\"1\" scenarios=\"1\"");
    for (odf, xlsx) in PERMISOS {
        // Without the element, selecting is allowed and nothing else; inside it, what is missing is false.
        let si = match permisos {
            Some(p) => p.atr(odf) == Some("true"),
            None => odf.starts_with("select"),
        };
        match (xlsx.starts_with("select"), si) {
            (true, false) => o.push_str(&format!(" {xlsx}=\"1\"")),
            (false, true) => o.push_str(&format!(" {xlsx}=\"0\"")),
            _ => {}
        }
    }
    o.push_str("/>");
    o
}

/// Key attributes for the ODS table or spreadsheet; `None` in the flag when a password is lost.
pub(super) fn claves_odf(p: &Nodo, libro: bool) -> (String, bool) {
    let c = Claves::leer(&|k: &str| p.atr(k).map(String::from), libro);
    match c.para_odf() {
        Some((k, a, a2)) => {
            let mut o = format!(" table:protection-key=\"{}\" table:protection-key-digest-algorithm=\"{}\"", escapado(&k), escapado(&a));
            if let Some(a2) = a2 {
                o.push_str(&format!(" loext:protection-key-digest-algorithm-2=\"{}\"", escapado(&a2)));
            }
            (o, false)
        }
        None => (String::new(), c.hay()),
    }
}

/// `loext:table-protection` for the permissions of `sheetProtection`.
pub(super) fn permisos_odf(p: &Nodo) -> String {
    let mut o = String::from("<loext:table-protection");
    for (odf, xlsx) in PERMISOS {
        let protegido = match p.atr(xlsx) {
            Some("1" | "true") => true,
            Some("0" | "false") => false,
            _ => !xlsx.starts_with("select"),
        };
        if !protegido {
            o.push_str(&format!(" loext:{odf}=\"true\""));
        }
    }
    o.push_str("/>");
    o
}

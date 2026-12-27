//! Sheet and workbook protection between ODS and XLSX.
//!
//! ODS keeps one digest of the password (`table:protection-key`); XLSX keeps its own hashes.
//! The ODS key travels inside the XLSX in RustyOffice's `ro:` attributes, so it comes back
//! unchanged; an Excel 16-bit hash becomes the double hash LibreOffice writes, and back. The salted
//! one of Excel has no place in ODF: it goes in `ro:excel-key`, which other programs pass over.
use super::escaped;
use ooxml::key::Keys;
use ooxml::xml::Node;

/// Those that ODF does not have, kept with their name of XLSX in `ro:allowed`.
const MORE: [&str; 5] = ["formatCells", "formatColumns", "formatRows", "insertHyperlinks", "sort"];

/// Namespaces every translated workbook and sheet declares: `ro` marks a document from ODS.
pub(super) const NS_XLSX: &str = " xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:ro=\"urn:rustyoffice:odf\" mc:Ignorable=\"ro\"";

/// What `loext:table-protection` says and its XLSX attribute; in XLSX, "1" means not allowed.
const PERMISSIONS: [(&str, &str); 8] = [
    ("select-protected-cells", "selectLockedCells"),
    ("select-unprotected-cells", "selectUnlockedCells"),
    ("insert-columns", "insertColumns"),
    ("insert-rows", "insertRows"),
    ("delete-columns", "deleteColumns"),
    ("delete-rows", "deleteRows"),
    ("use-autofilter", "autoFilter"),
    ("use-pivot", "pivotTables"),
];

fn xml(v: Vec<(String, String)>) -> String {
    v.into_iter().map(|(k, x)| format!(" {k}=\"{}\"", escaped(&x))).collect()
}

/// The salted hash of Excel as it goes in `ro:excel-key`: algorithm, spins, salt and hash.
fn kept((a, h, s, n): &(String, String, String, u32)) -> String {
    [a, &n.to_string(), s, h].map(|x| x.replace(char::is_whitespace, "")).join(" ")
}
/// And back, if it is one.
fn from_kept(s: &str) -> Option<(String, String, String, u32)> {
    let mut v = s.split(' ');
    let (a, n, s, h) = (v.next()?, v.next()?.parse().ok()?, v.next()?, v.next()?);
    (v.next().is_none() && !a.is_empty() && !h.is_empty()).then(|| (a.into(), h.into(), s.into(), n))
}

/// XLSX attributes for an ODS key: `password` when it is Excel's hash, plus the key itself.
pub(super) fn xlsx_keys(attr: &dyn Fn(&str) -> Option<String>, workbook: bool) -> String {
    let mut c = match attr("table:protection-key").filter(|k| !k.trim().is_empty()) {
        // ODF 1.2: SHA-1 when nothing is said.
        Some(k) => Keys::from_odf(k.trim(), attr("table:protection-key-digest-algorithm").as_deref().unwrap_or(ooxml::key::ODF_SHA1), attr("loext:protection-key-digest-algorithm-2").as_deref()),
        None => Keys::default(),
    };
    c.xlsx = attr("ro:excel-key").and_then(|s| from_kept(&s));
    xml(c.attributes(workbook))
}

/// `sheetProtection` from the table and its `loext:table-protection`, if it is protected.
pub(super) fn sheet_xlsx(keys: &str, permissions: Option<&Node>) -> String {
    let mut o = format!("<sheetProtection{keys} sheet=\"1\" objects=\"1\" scenarios=\"1\"");
    for (odf, xlsx) in PERMISSIONS {
        // Without the element, selecting is allowed and nothing else; inside it, what is missing is false.
        let on = match permissions {
            Some(p) => p.attr(odf) == Some("true"),
            None => odf.starts_with("select"),
        };
        match (xlsx.starts_with("select"), on) {
            (true, false) => o.push_str(&format!(" {xlsx}=\"1\"")),
            (false, true) => o.push_str(&format!(" {xlsx}=\"0\"")),
            _ => {}
        }
    }
    for k in permissions.and_then(|p| p.attr("allowed")).unwrap_or("").split(' ') {
        if let Some(k) = MORE.iter().find(|m| **m == k) {
            // Once each: a repeated attribute is not XML.
            if !o.contains(&format!(" {k}=")) {
                o.push_str(&format!(" {k}=\"0\""));
            }
        }
    }
    o.push_str("/>");
    o
}

/// Key attributes for the ODS table or spreadsheet; the flag, when only this program will ask for it.
pub(super) fn odf_keys(p: &Node, workbook: bool) -> (String, bool) {
    let c = Keys::read(&|k: &str| p.attr(k).map(String::from), workbook);
    match c.for_odf() {
        Some((k, a, a2)) => {
            let mut o = format!(" table:protection-key=\"{}\" table:protection-key-digest-algorithm=\"{}\"", escaped(&k), escaped(&a));
            if let Some(a2) = a2 {
                o.push_str(&format!(" loext:protection-key-digest-algorithm-2=\"{}\"", escaped(&a2)));
            }
            (o, false)
        }
        None => (c.xlsx.as_ref().map_or(String::new(), |x| format!(" ro:excel-key=\"{}\"", escaped(&kept(x)))), c.any()),
    }
}

/// `loext:table-protection` for the permissions of `sheetProtection`.
pub(super) fn odf_permissions(p: &Node) -> String {
    let mut o = String::from("<loext:table-protection");
    for (odf, xlsx) in PERMISSIONS {
        let is_protected = match p.attr(xlsx) {
            Some("1" | "true") => true,
            Some("0" | "false") => false,
            _ => !xlsx.starts_with("select"),
        };
        if !is_protected {
            o.push_str(&format!(" loext:{odf}=\"true\""));
        }
    }
    let more: Vec<&str> = MORE.iter().copied().filter(|k| matches!(p.attr(k), Some("0" | "false"))).collect();
    if !more.is_empty() {
        o.push_str(&format!(" ro:allowed=\"{}\"", more.join(" ")));
    }
    o.push_str("/>");
    o
}

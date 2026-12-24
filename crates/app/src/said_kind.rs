//! What a file says inside that it is, by the extension it is saved with: a document, a template or a show, with macros or
//! without. An Office program refuses a file whose name and content do not agree.
use ooxml::Package;
use std::path::Path;
use std::sync::Arc;

/// Said when what is saved has macros and the format asked for has no place for them.
pub const NO_MACROS: &str = "las macros no van en este formato: para conservarlas, guárdalo con el suyo (.docm, .xlsm o .pptm)";
/// The sheets of macros of Excel 4 are sheets of the workbook, that its formulas may use: they are not taken out.
pub const OLD_MACROS: &str = "las hojas de macros de Excel 4 no son de este formato, y puede que Excel no abra el archivo: guárdalo como .xlsm";
pub const OLD_MACROS_ODF: &str = "las hojas de macros de Excel 4 se guardan como hojas normales";

const OOXML: &str = "application/vnd.openxmlformats-officedocument.";
/// Extension, type of its main part and whether it can have macros.
const TYPES: [(&str, &str, bool); 14] = [
    ("docx", "wordprocessingml.document.main+xml", false),
    ("dotx", "wordprocessingml.template.main+xml", false),
    ("docm", "ms-word.document.macroEnabled.main+xml", true),
    ("dotm", "ms-word.template.macroEnabledTemplate.main+xml", true),
    ("xlsx", "spreadsheetml.sheet.main+xml", false),
    ("xltx", "spreadsheetml.template.main+xml", false),
    ("xlsm", "ms-excel.sheet.macroEnabled.main+xml", true),
    ("xltm", "ms-excel.template.macroEnabled.main+xml", true),
    ("pptx", "presentationml.presentation.main+xml", false),
    ("potx", "presentationml.template.main+xml", false),
    ("ppsx", "presentationml.slideshow.main+xml", false),
    ("pptm", "ms-powerpoint.presentation.macroEnabled.main+xml", true),
    ("potm", "ms-powerpoint.template.macroEnabled.main+xml", true),
    ("ppsm", "ms-powerpoint.slideshow.macroEnabled.main+xml", true),
];
fn whole(t: &(&str, &str, bool)) -> String {
    format!("{}{}", if t.2 { "application/vnd." } else { OOXML }, t.1)
}
/// The part of the macros, and what goes with it.
fn is_macro(part: &str) -> bool {
    let n = part.rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    n.starts_with("vbaproject") || n.starts_with("vbadata")
}
fn is_macro_sheet(part: &str) -> bool {
    part.to_ascii_lowercase().starts_with("xl/macrosheets/")
}
/// What is said of the macros of a document of Office that goes to OpenDocument.
pub fn macros_in_odf(b: &[u8]) -> Vec<String> {
    let Ok(q) = Package::from_bytes(b.to_vec()) else { return vec![] };
    let said = [(q.names().any(is_macro), NO_MACROS), (q.names().any(is_macro_sheet), OLD_MACROS_ODF)];
    said.into_iter().filter(|x| x.0).map(|x| x.1.to_string()).collect()
}
/// The document that is in `own`, if it is of the format of `target`: what it already was there is not for us to mend.
fn already(own: &Path, target: &Path) -> Option<Package> {
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase());
    if ext(own) != ext(target) {
        return None;
    }
    let q = Package::open(own);
    if q.is_ok() {
        return q.ok();
    }
    // With a password.
    let b = std::fs::read(own).ok()?;
    Package::from_bytes(crate::encrypted::open_office(own, &b)?.ok()?.0).ok()
}

/// `b`, which is about to be written in `target`, saying that it is what its extension says.
/// `own`: the file it comes from.
pub fn as_named(target: &Path, own: &Path, b: Vec<u8>, lost: &mut Vec<String>) -> Result<Vec<u8>, String> {
    let ext = target.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(kind) = [("ott", "text"), ("ots", "spreadsheet"), ("otp", "presentation"), ("otg", "graphics")].iter().find(|x| x.0 == ext) {
        return if odf::kind(&b).is_some() { odf::repack::repack(&b, vec![], Some(&format!("application/vnd.oasis.opendocument.{}-template", kind.1))) } else { Ok(b) };
    }
    let Some(to) = TYPES.iter().find(|x| x.0 == ext) else { return Ok(b) };
    let b = Arc::new(b);
    Ok(match renamed(to, b.clone(), &|| already(own, target), lost)? {
        Some(new) => new,
        None => Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()),
    })
}
/// `None` if there is nothing to change.
fn renamed(to: &(&str, &str, bool), b: Arc<Vec<u8>>, already: &dyn Fn() -> Option<Package>, lost: &mut Vec<String>) -> Result<Option<Vec<u8>>, String> {
    const LIST: &str = "[Content_Types].xml";
    let bad = |e: ooxml::Error| e.to_string();
    let mut q = Package::from_shared(b).map_err(bad)?;
    let Some(types) = q.part(LIST).ok().and_then(|t| String::from_utf8(t).ok()) else { return Ok(None) };
    let is = |w: &str| types.contains(&format!("{w}\"")) || types.contains(&format!("{w}'"));
    // One that says something else, or is of another program, is left as it is.
    let Some((was, said)) = TYPES.iter().filter(|t| kin(t.0) == kin(to.0)).map(|t| (t, whole(t))).find(|(_, w)| is(w)) else { return Ok(None) };
    let macros: Vec<String> = if to.2 { vec![] } else { q.names().filter(|n| is_macro(n)).map(String::from).collect() };
    let old = !to.2 && q.names().any(is_macro_sheet);
    if was.0 == to.0 && macros.is_empty() && !old {
        return Ok(None);
    }
    if let Some(mut before) = already() {
        let said_so = before.part(LIST).is_ok_and(|t| memchr::memmem::find(&t, said.as_bytes()).is_some());
        if said_so && macros.iter().all(|m| before.exists(m)) && (!old || before.names().any(is_macro_sheet)) {
            return Ok(None);
        }
    }
    if old {
        lost.push(OLD_MACROS.into());
    }
    if was.0 == to.0 && macros.is_empty() {
        return Ok(None);
    }
    let mut types = types.replace(&said, &whole(to));
    if !macros.is_empty() {
        lost.push(NO_MACROS.into());
        without(&mut q, &macros, &mut types)?;
    }
    q.set(LIST, types.into_bytes());
    q.write().map(Some).map_err(bad)
}
/// What program an extension is of.
fn kin(ext: &str) -> u8 {
    match ext {
        "docx" | "dotx" | "docm" | "dotm" => 0,
        "xlsx" | "xltx" | "xlsm" | "xltm" => 1,
        _ => 2,
    }
}
/// Takes some parts out, with what the package says of them and what points to them.
fn without(q: &mut Package, parts: &[String], types: &mut String) -> Result<(), String> {
    use ooxml::tree::{Child, Tree};
    let gone = |n: &str| parts.iter().any(|p| p.trim_start_matches('/').eq_ignore_ascii_case(n.trim_start_matches('/')));
    let mut t = Tree::read(types.as_bytes()).map_err(|e| e.to_string())?;
    t.root.children.retain(|c| !matches!(c, Child::E(e) if e.attr("PartName").is_some_and(|n| gone(&n))));
    *types = String::from_utf8(t.write()).map_err(|e| e.to_string())?;
    let rels: Vec<String> = q.names().filter(|n| n.ends_with(".rels") && !gone(n)).map(String::from).collect();
    for n in rels {
        // xl/_rels/workbook.xml.rels: what it says starts at xl/.
        let dir = n.rsplit_once("_rels/").map_or("", |x| x.0.trim_end_matches('/'));
        let b = q.part(&n).map_err(|e| e.to_string())?;
        if !b.windows(3).any(|w| w.eq_ignore_ascii_case(b"vba")) {
            continue;
        }
        let mut t = Tree::read(&b).map_err(|e| e.to_string())?;
        t.root.children.retain(|c| !matches!(c, Child::E(e) if e.attr("TargetMode").as_deref() != Some("External") && e.attr("Target").is_some_and(|x| gone(&ooxml::resolve(dir, &x)))));
        q.set(&n, t.write());
    }
    parts.iter().for_each(|p| q.delete(p));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_macros(b: &[u8]) -> bool {
        macros_in_odf(b).iter().any(|w| w == NO_MACROS)
    }
    fn as_named(target: &Path, b: Vec<u8>, lost: &mut Vec<String>) -> Result<Vec<u8>, String> {
        super::as_named(target, Path::new(""), b, lost)
    }

    fn types(b: &[u8]) -> String {
        String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("[Content_Types].xml").unwrap()).unwrap()
    }
    #[test]
    fn a_template_a_show_and_back() {
        let a = crate::settings::Settings::default();
        for (blank, exts) in [
            (crate::templates::blank_document(&a).write().unwrap(), &["dotx", "docm", "dotm", "docx"][..]),
            (crate::templates::blank_workbook(&a).write().unwrap(), &["xltx", "xlsm", "xltm", "xlsx"]),
            (presentation::template::fresh().write().unwrap(), &["potx", "ppsx", "pptm", "potm", "ppsm", "pptx"]),
        ] {
            let mut b = blank.clone();
            for e in exts {
                let mut lost = vec![];
                b = as_named(Path::new(&format!("a.{e}")), b, &mut lost).unwrap();
                let t = types(&b);
                let said: Vec<_> = TYPES.iter().filter(|t2| t.contains(&format!("{}\"", whole(t2)))).map(|t| t.0).collect();
                assert_eq!(said, [*e]);
                assert!(lost.is_empty());
                // The same again does not touch it.
                assert_eq!(as_named(Path::new(&format!("b.{}", e.to_uppercase())), b.clone(), &mut lost).unwrap(), b);
            }
            assert_eq!(types(&b), types(&blank));
            // What is not of its program stays as it was.
            for e in ["odt", "zip", ""] {
                assert_eq!(as_named(Path::new(&format!("a.{e}")), b.clone(), &mut vec![]).unwrap(), b);
            }
        }
    }
    #[test]
    fn macros_go_only_where_they_can() {
        let mut q = crate::templates::blank_workbook(&crate::settings::Settings::default());
        let t = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        let t = t.replace(&whole(&TYPES[4]), &whole(&TYPES[6])).replace("</Types>", "<Override PartName=\"/xl/vbaProject.bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/></Types>");
        q.set("[Content_Types].xml", t.into_bytes());
        let r = String::from_utf8(q.part("xl/_rels/workbook.xml.rels").unwrap()).unwrap();
        q.set("xl/_rels/workbook.xml.rels", r.replace("</Relationships>", "<Relationship Id=\"rVba\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>").into_bytes());
        q.set("xl/vbaProject.bin", b"macros".to_vec());
        let b = q.write().unwrap();
        assert!(has_macros(&b));
        let mut lost = vec![];
        assert_eq!(as_named(Path::new("a.xlsm"), b.clone(), &mut lost).unwrap(), b);
        assert!(has_macros(&as_named(Path::new("a.xltm"), b.clone(), &mut lost).unwrap()) && lost.is_empty());
        let x = as_named(Path::new("a.xlsx"), b, &mut lost).unwrap();
        assert_eq!(lost, [NO_MACROS]);
        let mut q = Package::from_bytes(x.clone()).unwrap();
        assert!(!has_macros(&x) && !types(&x).contains("vba") && types(&x).contains(&whole(&TYPES[4])));
        assert!(!String::from_utf8(q.part("xl/_rels/workbook.xml.rels").unwrap()).unwrap().contains("vba"));
        assert!(spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).is_ok());
    }
}

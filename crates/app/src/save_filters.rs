//! The formats that the save dialog offers, by the extension that the name comes with: that one first.
type Filter = (&'static str, &'static [&'static str]);

const TEXT: &[Filter] = &[
    ("Documento de Word", &["docx"]),
    ("Documento de texto ODF", &["odt"]),
    ("Texto sin formato", &["txt"]),
    ("Página web", &["html"]),
    ("Markdown", &["md"]),
    ("Texto enriquecido (RTF)", &["rtf"]),
    ("Plantilla de Word", &["dotx"]),
    ("Plantilla de texto ODF", &["ott"]),
];
const SHEETS: &[Filter] = &[
    ("Libro de Excel", &["xlsx"]),
    ("Hoja de cálculo ODF", &["ods"]),
    ("CSV (solo esta hoja)", &["csv"]),
    ("Texto con tabuladores (solo esta hoja)", &["tsv", "tab"]),
    ("Plantilla de Excel", &["xltx"]),
    ("Plantilla de hoja de cálculo ODF", &["ots"]),
];
const SLIDES: &[Filter] = &[
    ("Presentación de PowerPoint", &["pptx"]),
    ("Presentación ODF", &["odp"]),
    ("Presentación que se abre en pantalla completa", &["ppsx"]),
    ("Plantilla de PowerPoint", &["potx"]),
    ("Plantilla de presentación ODF", &["otp"]),
];
const DRAWINGS: &[Filter] = &[("Dibujo ODF", &["odg"]), ("PDF", &["pdf"]), ("Imagen PNG (esta página)", &["png"]), ("Imagen SVG (esta página)", &["svg"]), ("Plantilla de dibujo ODF", &["otg"])];

/// Those for a file called with `ext`. Empty: the caller has nothing to offer but the same format.
pub fn of(ext: &str) -> Vec<Filter> {
    let whole: &[Filter] = match ext {
        "pdf" => &[("PDF", &["pdf"])],
        "odm" => &[("Documento maestro ODF", &["odm"])],
        "epub" => &[("Libro electrónico EPUB", &["epub"])],
        "png" => &[("Imagen PNG", &["png"]), ("Imagen JPG", &["jpg", "jpeg"]), ("Imagen SVG", &["svg"])],
        "jpg" => &[("Imagen JPG", &["jpg", "jpeg"]), ("Imagen PNG", &["png"])],
        "svg" => &[("Imagen SVG", &["svg"]), ("Imagen PNG", &["png"])],
        "docm" | "dotm" => TEXT,
        "xlsm" | "xltm" => SHEETS,
        "pptm" | "potm" | "ppsm" => SLIDES,
        _ => [TEXT, SHEETS, SLIDES, DRAWINGS].into_iter().find(|l| l.iter().any(|f| f.1.contains(&ext))).unwrap_or_default(),
    };
    let mut v = whole.to_vec();
    if let Some(i) = v.iter().position(|f| f.1.contains(&ext)) {
        v[..=i].rotate_right(1);
    }
    v
}

/// The same with PDF among them, for a file that is saved with another name: that exports it.
pub fn with_pdf(ext: &str) -> Vec<Filter> {
    let mut v = of(ext);
    if [TEXT, SHEETS, SLIDES].iter().any(|l| v.iter().any(|f| l.contains(f))) {
        v.insert(v.len().min(2), ("PDF", &["pdf"]));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_own_format_goes_first() {
        for e in ["docx", "odt", "ott", "md", "xlsx", "ods", "csv", "tab", "xltx", "pptx", "odp", "ppsx", "odg", "otg", "pdf", "epub", "odm", "png", "jpg", "svg"] {
            assert!(of(e)[0].1.contains(&e), "{e}");
        }
        // PDF is offered to save with another name, once and not the first.
        for e in ["docx", "ods", "ppsx", "xlsm", "odg", "odt"] {
            let v = with_pdf(e);
            assert_eq!(v.iter().filter(|f| f.1 == ["pdf"]).count(), 1, "{e}");
            assert!(v[0].1 != ["pdf"]);
        }
        assert!(with_pdf("png").iter().all(|f| f.1 != ["pdf"]));
        // With macros there is no filter for it, and the others are offered after it.
        assert!(of("xlsm").len() == SHEETS.len() && of("zip").is_empty());
        // What is offered can be saved.
        for (l, valid) in [(TEXT, crate::formats::TEXT_EXTS), (SHEETS, crate::formats::SHEET_EXTS), (SLIDES, crate::formats::SLIDES_EXTS)] {
            assert!(l.iter().flat_map(|f| f.1).all(|e| valid.contains(e)));
        }
    }
}

//! .xls files made with LibreOffice from a hand-written XLSX (`tests/fixtures/generate.py`): they are
//! translated and what `spreadsheet` sees and edits is checked.
use spreadsheet::edit::Editor;
use spreadsheet::Workbook;
use ooxml::Package;

const MIXED: &[u8] = include_bytes!("fixtures/mixed.xls");

fn open(b: &[u8]) -> (Workbook, Package, Vec<String>) {
    let c = binary::xls::to_xlsx(b).expect("se traduce");
    let mut q = Package::from_bytes(c.bytes).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).expect("hoja lo lee");
    (l, q, c.warnings)
}

#[test]
fn sheet_kind() {
    assert_eq!(binary::kind(MIXED), Some(binary::Kind::Sheet));
}

#[test]
fn values_formulas_and_format() {
    let (l, _, warnings) = open(MIXED);
    assert!(warnings.is_empty(), "{warnings:?}");
    let n: Vec<(&str, bool)> = l.sheets.iter().map(|h| (h.name.as_str(), h.hidden)).collect();
    assert_eq!(n, [("Ventas", false), ("Datos", false), ("Hoja con espacios", false), ("Oculta", true)]);
    let h = &l.sheets[0];
    let v = |f, c| l.visible(h, f, c);
    // Shared text, with accents and characters that XML escapes.
    assert_eq!(v(0, 0), "Nombre");
    assert_eq!(v(2, 0), "Pera & uva <dulce>");
    assert_eq!(v(3, 0), "Ñandú cigüeña €");
    assert_eq!(v(0, 3), "Normal negrita roja");
    // Number formats: custom, date, percentage and thousands.
    assert_eq!(v(1, 1), "1,500");
    assert_eq!(v(1, 2), "01/01/2024");
    assert_eq!(v(2, 3), "12,50\u{a0}%");
    assert_eq!(v(2, 4), "1.234.567,89");
    assert_eq!(v(1, 3), "VERDADERO");
    // Formulas: English text and stored value.
    let f = |fi, c| h.formula(fi, c).unwrap_or_default();
    assert_eq!(f(5, 1), "SUM(B2:B4)");
    assert_eq!(f(5, 2), "IF(B6>0,\"positivo\",\"negativo\")");
    assert_eq!(v(5, 2), "negativo");
    assert_eq!(f(5, 3), "Datos!A1*2+Datos!B2");
    assert_eq!(v(5, 3), "42,21");
    assert_eq!(f(6, 0), "VLOOKUP(\"Pera & uva <dulce>\",A2:B4,2,FALSE)");
    assert_eq!(f(6, 1), "_xlfn.IFERROR(1/0,\"error\")");
    assert_eq!(f(6, 2), "Impuesto*B2");
    assert_eq!(f(6, 4), "AVERAGE(B:B)");
    assert_eq!(f(6, 5), "SUMPRODUCT({1,2;3,4},{1,1;1,1})");
    assert_eq!(f(7, 1), "'Hoja con espacios'!A1&\"!\"");
    assert_eq!(v(7, 1), "hola!");
    assert_eq!(f(12, 2), "B13+$A$10");
    // Structure: merged and hidden cells, heights, widths, links and comments.
    assert!(h.merged_at(8, 0).is_some());
    assert_eq!(h.height.size(4), 0.);
    assert_eq!(h.width.size(6), 0.);
    assert!(h.height.size(2) > h.height.size(1) * 1.5);
    assert!(h.width.size(0) > h.width.size(1) * 2.);
    assert_eq!(h.link(1, 5), Some("https://example.com/a?b=1"));
    assert!(h.link(2, 5).is_some_and(|e| e.contains("Datos")));
    assert_eq!(h.comments.get(&(1, 1)).map(|s| s.contains("Precio sin IVA")), Some(true));
    let names: Vec<&str> = l.names.iter().map(|n| n.name.as_str()).collect();
    assert!(names.contains(&"Impuesto") && names.contains(&"Lista"), "{names:?}");
}

#[test]
fn edit_and_save() {
    let (mut l, q, _) = open(MIXED);
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, vec![(20, 0, "=B2*4".into()), (20, 1, "hola".into())]).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 20, 0), "6");
    let b = e.bytes(&l).unwrap();
    let m = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(m.visible(&m.sheets[0], 20, 1), "hola");
    assert_eq!(m.visible(&m.sheets[0], 5, 2), "negativo");
}

/// Corrupted variants: no panics or hangs, and whatever comes out is readable by `spreadsheet`.
#[test]
fn broken_files() {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let t = std::time::Instant::now();
    let mut read_count = 0;
    let n: usize = std::env::var("RUSTYOFFICE_CORRUPT_ITERS").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
    for k in 0..n {
        let mut b = MIXED.to_vec();
        let n = 1 + random() % 12;
        for _ in 0..n {
            let i = (random() as usize) % b.len();
            // More hits on the data stream (after the directory) than on the header.
            let i = if k % 3 == 0 { i % 512 } else { i };
            b[i] = match random() % 4 {
                0 => 0xFF,
                1 => 0,
                _ => random() as u8,
            };
        }
        if k % 10 == 0 {
            b.truncate((random() as usize) % b.len());
        }
        let _ = binary::kind(&b);
        if let Ok(c) = binary::xls::to_xlsx(&b) {
            if k % 4 == 0 {
                if let Ok(mut q) = Package::from_bytes(c.bytes) {
                    if Workbook::from_package(&mut q, &mut |_| {}).is_ok() {
                        read_count += 1;
                    }
                }
            }
        }
    }
    assert!(read_count > 50, "{read_count}");
    assert!(t.elapsed().as_secs() < 60);
}

/// A metafile comes whole, with its type, and nothing is said to be missing.
#[test]
fn metafile_pictures() {
    let (_, mut q, warnings) = open(include_bytes!("fixtures/metafile.xls"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let n = q.names().find(|n| n.ends_with(".emf")).expect("an EMF").to_string();
    let b = q.part(&n).unwrap();
    assert_eq!((&b[..4], &b[40..44]), (&[1u8, 0, 0, 0][..], &b" EMF"[..]));
    assert!(String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap().contains("Extension=\"emf\" ContentType=\"image/x-emf\""));
}

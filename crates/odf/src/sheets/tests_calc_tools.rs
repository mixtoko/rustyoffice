//! Round trips through ODS of the RustyCalc tools of wave 5: split window and cell styles.
use super::tests::workbook;
use super::{to_xlsx, from_xlsx};
use spreadsheet::edit::Editor;

fn edited(f: impl FnOnce(&mut Editor, &mut spreadsheet::Workbook)) -> Vec<u8> {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    f(&mut e, &mut l);
    e.bytes(&l).unwrap()
}

#[test]
fn split_window_through_ods() {
    let x = edited(|e, l| e.split(l, 0, (90., 150.)).unwrap());
    let o = from_xlsx(&x).unwrap();
    let s = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("settings.xml").unwrap()).unwrap();
    assert!(s.contains("<config:config-item config:name=\"HorizontalSplitMode\" config:type=\"short\">1<"), "{s}");
    assert!(s.contains("<config:config-item config:name=\"VerticalSplitPosition\" config:type=\"int\">90<"), "{s}");
    let back = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!((back.sheets[0].division, back.sheets[0].frozen), ((90., 150.), (0, 0)));
}

#[test]
fn cell_styles_through_ods() {
    let x = edited(|e, l| {
        let r = spreadsheet::Range::read("B2:B3").unwrap();
        e.apply_cell_style(l, 0, r, "Good").unwrap();
        e.apply_cell_style(l, 0, spreadsheet::Range::read("C5").unwrap(), "Heading 1").unwrap();
        e.style(l, 0, spreadsheet::Range::read("D1").unwrap(), &|_, _| vec![spreadsheet::Restyle::Italic(true)]).unwrap();
        e.new_cell_style(l, 0, spreadsheet::Range::read("D1").unwrap(), "My style").unwrap();
        // Unused, but it must not be lost.
        e.apply_cell_style(l, 0, spreadsheet::Range::read("E1").unwrap(), "Bad").unwrap();
        e.apply_cell_style(l, 0, spreadsheet::Range::read("E1").unwrap(), "Normal").unwrap();
    });
    let o = from_xlsx(&x).unwrap();
    let s = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
    assert!(s.contains("style:name=\"Heading_20_1\" style:display-name=\"Heading 1\" style:family=\"table-cell\""), "{s}");
    assert!(s.contains("style:name=\"My_20_style\""), "{s}");
    let c = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(c.contains("style:parent-style-name=\"Good\""), "{c}");
    let back = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    let named = |f: u32, c: u32| back.styles.named_style(back.sheets[0].style(f, c)).map(|s| s.name.clone());
    assert_eq!(named(1, 1).as_deref(), Some("Good"));
    assert_eq!(named(4, 2).as_deref(), Some("Heading 1"));
    assert_eq!(named(0, 3).as_deref(), Some("My style"));
    assert_eq!(back.styles.style(back.sheets[0].style(2, 1)).fill, Some(0xC6EFCE));
    let names: Vec<_> = back.styles.cell_styles.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"Bad") && names.contains(&"Normal"), "{names:?}");
    assert_eq!(back.styles.cell_styles.iter().find(|s| s.name == "Good").unwrap().builtin, Some(26));
}

/// ODF measures the margin up to the header, and up to the body where there is none.
#[test]
fn margin_without_header() {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let with = |tail: &str| {
        let mut p = ooxml::Package::from_bytes(b.clone()).unwrap();
        let name = "xl/worksheets/sheet1.xml";
        let s = String::from_utf8(p.part(name).unwrap()).unwrap();
        let s = s.split("<pageMargins").next().unwrap().trim_end_matches("</worksheet>").to_string();
        p.set(name, format!("{s}<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"1\" header=\"0.3\" footer=\"0.3\"/>{tail}</worksheet>").into_bytes());
        let o = from_xlsx(&p.write().unwrap()).unwrap().bytes;
        String::from_utf8(ooxml::Package::from_bytes(o).unwrap().part("styles.xml").unwrap()).unwrap()
    };
    let s = with("");
    assert!(s.contains("fo:margin-top=\"1.905cm\" fo:margin-bottom=\"2.54cm\""), "{s}");
    let s = with("<headerFooter><oddHeader>&amp;CX</oddHeader></headerFooter>");
    assert!(s.contains("fo:margin-top=\"0.762cm\" fo:margin-bottom=\"2.54cm\""), "{s}");
}

#[test]
fn warns_about_macros() {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut q = ooxml::Package::from_bytes(from_xlsx(&b).unwrap().bytes).unwrap();
    assert!(to_xlsx(&q.write().unwrap()).unwrap().warnings.is_empty());
    q.set("Basic/Standard/M.xml", b"<x/>".to_vec());
    let c = to_xlsx(&q.write().unwrap()).unwrap();
    assert!(c.warnings.iter().any(|a| a.contains("macros")), "{:?}", c.warnings);
}

/// LibreOffice leaves beside a colour given by hand the one of the theme of the style behind it: what is seen counts.
#[test]
fn a_colour_that_is_not_the_one_it_says() {
    let styles = "<style:style style:name=\"ce1\" style:family=\"table-cell\"><style:text-properties fo:color=\"#ffffff\"><loext:char-complex-color loext:theme-type=\"dark1\" loext:color-type=\"theme\"/></style:text-properties></style:style><style:style style:name=\"ce2\" style:family=\"table-cell\"><style:text-properties fo:color=\"#4472c4\"><loext:char-complex-color loext:theme-type=\"accent1\" loext:color-type=\"theme\"/></style:text-properties></style:style>";
    let content = format!("<?xml version=\"1.0\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:spreadsheet><table:table table:name=\"a\"><table:table-row><table:table-cell table:style-name=\"ce1\" office:value-type=\"string\"><text:p>x</text:p></table:table-cell><table:table-cell table:style-name=\"ce2\" office:value-type=\"string\"><text:p>y</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>");
    let mut q = ooxml::Package::from_bytes(from_xlsx(&spreadsheet::blank::template("a").write().unwrap()).unwrap().bytes).unwrap();
    q.set("content.xml", content.into_bytes());
    let back = String::from_utf8(ooxml::Package::from_bytes(to_xlsx(&q.write().unwrap()).unwrap().bytes).unwrap().part("xl/styles.xml").unwrap()).unwrap();
    assert!(back.contains("rgb=\"FFFFFFFF\"") && back.contains("theme=\"4\""), "{back}");
}

/// As Excel writes it: the letters of the workbook itself are of the theme.
#[test]
fn the_usual_letters_of_the_theme() {
    let mut q = spreadsheet::blank::template("a");
    let x = String::from_utf8(q.part("xl/styles.xml").unwrap()).unwrap();
    q.set("xl/styles.xml", x.replacen("<color theme=\"1\"/>", "<color theme=\"4\"/>", 1).into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    let styles = String::from_utf8(ooxml::Package::from_bytes(o.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
    assert!(!styles.contains('\u{1}') && styles.contains("<loext:char-complex-color loext:theme-type=\"accent1\" loext:color-type=\"theme\"/>"), "{styles}");
    let back = String::from_utf8(ooxml::Package::from_bytes(to_xlsx(&o).unwrap().bytes).unwrap().part("xl/styles.xml").unwrap()).unwrap();
    assert!(back.contains("theme=\"4\""), "{back}");
}

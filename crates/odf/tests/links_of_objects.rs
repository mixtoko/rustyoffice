//! Shapes, pictures and groups of a sheet that lead somewhere, saved in ODS and read again.
use spreadsheet::edit::Editor;
use spreadsheet::shapes::Shape;
use spreadsheet::{Sheet, Workbook};
use std::io::{Read, Write};

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn book(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
fn links(h: &Sheet) -> Vec<Option<(String, String)>> {
    h.objects.iter().map(|o| o.content.link().map(|l| (l.target.to_string(), l.tip.clone()))).collect()
}
fn some(to: &str, tip: &str) -> Option<(String, String)> {
    Some((to.into(), tip.into()))
}
/// A shape, a line, a group and another shape, the first three with a link; the group has another one inside.
fn sample() -> Vec<u8> {
    let b = spreadsheet::blank::template("Hoja 1").write().unwrap();
    let mut l = book(&b);
    let mut e = Editor::new(b, false).unwrap();
    for (at, preset) in [([10., 10., 100., 60.], "ellipse"), ([300., 10., 100., 60.], "line"), ([10., 200., 100., 60.], "rect"), ([200., 200., 100., 60.], "rect"), ([10., 400., 100., 60.], "rect")] {
        e.insert_shape(&mut l, 0, at, &Shape::new(preset)).unwrap();
    }
    e.group_items(&mut l, 0, &[2, 3]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let to = ["rId901", "rId902"];
    q.set("xl/drawings/_rels/drawing1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId901\" Type=\"{REL}/hyperlink\" Target=\"https://example.org/a?b=1&amp;c=2\" TargetMode=\"External\"/><Relationship Id=\"rId902\" Type=\"{REL}/hyperlink\" Target=\"#'Hoja 1'!B7\"/></Relationships>").into_bytes());
    let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    // In the order they are written: the shape, the line, the group and the first one inside of it.
    let mut n = 0;
    let x: String = x
        .split_inclusive("/>")
        .map(|t| {
            let Some(i) = t.find("<xdr:cNvPr ") else { return t.to_string() };
            n += 1;
            let (to, tip) = match n {
                1 => (to[0], " tooltip=\"Read &amp; go\""),
                2 | 4 => (to[1], ""),
                3 => (to[0], ""),
                _ => return t.to_string(),
            };
            format!("{}{}><a:hlinkClick xmlns:r=\"{REL}\" r:id=\"{to}\"{tip}/></xdr:cNvPr>", &t[..i], t[i..].trim_end_matches("/>"))
        })
        .collect();
    q.set("xl/drawings/drawing1.xml", x.into_bytes());
    q.write().unwrap()
}
fn content(ods: &[u8]) -> String {
    let mut s = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(ods)).unwrap().by_name("content.xml").unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn they_come_back() {
    let b = sample();
    testdir::package::check("links of objects", &b);
    let was = links(&book(&b).sheets[0]);
    assert_eq!(was.iter().flatten().count(), 3, "{was:?}");
    assert!(was.contains(&some("https://example.org/a?b=1&c=2", "Read & go")) && was.contains(&some("#'Hoja 1'!B7", "")));
    let ods = odf::sheets::from_xlsx(&b).unwrap().bytes;
    testdir::package::check("links of objects in ODS", &ods);
    let x = content(&ods);
    assert_eq!(x.matches("<draw:a ").count(), 4, "{x}");
    assert_eq!(x.matches("<draw:a ").count(), x.matches("</draw:a>").count());
    let back = odf::sheets::to_xlsx(&ods).unwrap().bytes;
    testdir::package::check("links of objects, back", &back);
    let r = book(&back);
    assert_eq!(links(&r.sheets[0]), was);
    // The one inside of the group too, and none of the cells.
    let d = String::from_utf8(ooxml::Package::from_bytes(back).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    assert_eq!(d.matches("<a:hlinkClick").count(), 4, "{d}");
    assert!((0..20).all(|f| (0..9).all(|c| r.sheets[0].link(f, c).is_none())));
}
#[test]
fn as_libreoffice_writes_them_and_odd_ones() {
    let shape = |n: u32| format!(r#"<draw:rect draw:name="R{n}" svg:x="0cm" svg:y="0cm" svg:width="2cm" svg:height="1cm"/>"#);
    let a = |to: &str, inside: &str| format!(r#"<draw:a xlink:href="{to}" xlink:type="simple">{inside}</draw:a>"#);
    let body = [a("#Hoja.A5", &shape(1)), a("javascript:x()", &shape(2)), a("https://example.org/out", &a("https://example.org/in", &shape(3))), a("https://example.org/none", ""), format!("<draw:a>{}</draw:a>", shape(4))].concat();
    let x = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink"><office:body><office:spreadsheet><table:table table:name="Hoja"><table:shapes>{}</table:shapes><table:table-row><table:table-cell office:value-type="string"><text:p><text:a xlink:href="https://example.org/cell">word</text:a></text:p>{body}</table:table-cell><table:table-cell>{}</table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#,
        a("https://example.org/sheet", &shape(5)),
        a("https://example.org/alone", &shape(6)),
    );
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, b) in [("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", &x)] {
        z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b.as_bytes()).unwrap();
    }
    let b = odf::sheets::to_xlsx(&z.finish().unwrap().into_inner()).unwrap().bytes;
    testdir::package::check("links of LibreOffice", &b);
    let l = book(&b);
    let h = &l.sheets[0];
    let mut v = links(h);
    v.sort();
    let web = |t: &str| some(&format!("https://example.org/{t}"), "");
    assert_eq!(v, [None, None, some("#Hoja!A5", ""), web("alone"), web("in"), web("sheet")]);
    // That of a cell is the one of its text.
    assert_eq!((h.link(0, 0), h.link(0, 1)), (Some("https://example.org/cell"), None));
}

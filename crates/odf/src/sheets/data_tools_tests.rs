//! Round trips through ODS of the page headers and of the data tools.
use super::tests::workbook;
use super::{from_xlsx, to_xlsx};
use spreadsheet::edit::Editor;

fn edited(f: impl FnOnce(&mut Editor, &mut spreadsheet::Workbook)) -> Vec<u8> {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    f(&mut e, &mut l);
    e.bytes(&l).unwrap()
}

#[test]
fn headers_of_first_and_even_pages() {
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let x = edited(|e, l| e.headers_and_footers(l, 0, pair("&LUno&R&D", "&CPágina &P de &N"), Some(pair("&C&A", "")), Some(pair("", "&C&F &T"))).unwrap());
    let o = from_xlsx(&x).unwrap().bytes;
    let s = String::from_utf8(ooxml::Package::from_bytes(o.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
    assert!(s.contains("<style:header-left><style:region-center>") && s.contains("<style:header-first>"), "{s}");
    let back = workbook(&to_xlsx(&o).unwrap().bytes);
    let (p, q) = (&back.sheets[0].print, &workbook(&x).sheets[0].print);
    assert_eq!((&p.header, &p.footer, &p.even, &p.first), (&q.header, &q.footer, &q.even, &q.first));
}

/// An attribute twice in the same tag: our reader lets it pass, but LibreOffice does not open the file.
fn repeated_attribute(xml: &str) -> Option<&str> {
    xml.split('<').skip(1).find(|t| {
        // The names are what is outside the quotes, before each `=`.
        let names: Vec<&str> = t.split('>').next().unwrap_or("").split('"').step_by(2).filter_map(|s| s.trim().strip_suffix('=')?.split_whitespace().last()).collect();
        names.iter().enumerate().any(|(i, n)| names[..i].contains(n))
    })
}

#[test]
fn shapes_are_valid_xml() {
    use spreadsheet::shapes::{Outline, Shape};
    assert_eq!(repeated_attribute("<a b=\"1\"><c d=\"b=2 b=\" b=\"3\"/><e x:f=\"\" g=\"\" x:f=\"\"/>"), Some("e x:f=\"\" g=\"\" x:f=\"\"/>"));
    let q = spreadsheet::blank::template("H").write().unwrap();
    let mut l = workbook(&q);
    let mut e = Editor::new(q, false).unwrap();
    for (i, p) in ["rect", "ellipse", "diamond", "rightArrow", "wedgeRoundRectCallout", "line", "straightConnector1", "nothing"].into_iter().enumerate() {
        let mut s = Shape::new(p);
        s.text = "Texto".into();
        e.insert_shape(&mut l, 0, [10., 80. * i as f64, 60., 60.], &s).unwrap();
        s.outline = Outline::Preset(p.into(), vec![("adj".into(), 30_000.)]);
        e.insert_shape(&mut l, 0, [110., 80. * i as f64, 60., 60.], &s).unwrap();
    }
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
    let mut x = String::new();
    std::io::Read::read_to_string(&mut zip::ZipArchive::new(std::io::Cursor::new(o)).unwrap().by_name("content.xml").unwrap(), &mut x).unwrap();
    assert_eq!(x.matches("draw:text-areas=").count(), x.matches("<draw:enhanced-geometry").count());
    assert!(x.matches("<draw:enhanced-geometry").count() >= 12, "{x}");
    assert_eq!(repeated_attribute(&x), None);
}

#[test]
fn shapes_and_sparklines_come_back() {
    use spreadsheet::shapes::{Outline, Shape};
    use spreadsheet::sparklines::{Class, Group};
    let q = spreadsheet::blank::template("Una hoja").write().unwrap();
    let mut l = workbook(&q);
    let mut e = Editor::new(q, false).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "1".into()), (0, 1, "2".into())]).unwrap();
    let r = |s| spreadsheet::Range::read(s).unwrap();
    e.insert_sparklines(&mut l, 0, r("C1"), (0, r("A1:B1")), &Group { class: Class::WinLoss, low: Some(0xFF), max: Some(9.), ..Default::default() }).unwrap();
    let mut s = Shape::new("roundRect");
    s.outline = Outline::Preset("roundRect".into(), vec![("adj".into(), 40_000.)]);
    s.text = "a  b\n\nc".into();
    s.rotation = 30.;
    e.insert_shape(&mut l, 0, [100., 40., 120., 60.], &s).unwrap();
    let mut s = Shape::new("line");
    s.flip = (true, false);
    s.heads.0 = true;
    e.insert_shape(&mut l, 0, [300., 100., 50., 80.], &s).unwrap();
    let b = e.bytes(&l).unwrap();
    let back = workbook(&crate::sheets::to_xlsx(&crate::sheets::from_xlsx(&b).unwrap().bytes).unwrap().bytes);
    let h = &back.sheets[0];
    let m = &h.sparklines[0];
    assert_eq!((m.cell, m.sheet.as_deref(), m.data, m.group.class, m.group.low, m.group.max), ((0, 2), Some("Una hoja"), r("A1:B1"), Class::WinLoss, Some(0xFF), Some(9.)));
    let shape = |k: usize| -> (Box<Shape>, [f64; 4]) { match &h.objects[k].content {
        spreadsheet::Content::Shape(s) => (s.clone(), spreadsheet::objects::bbox(h, &h.objects[k].anchor)),
        x => panic!("{x:?}"),
    } };
    // Rows without a height of their own are a bit lower in ODS.
    let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1. + y * 0.09);
    let (s, b) = shape(0);
    assert!(matches!(&s.outline, Outline::Preset(p, v) if p == "roundRect" && v[..] == [("adj".to_string(), 40_000.)]), "{:?}", s.outline);
    assert_eq!((s.text.as_str(), s.rotation.round()), ("a  b\n\nc", 30.));
    assert!(near(b, [100., 40., 120., 60.]), "{b:?}");
    let (s, b) = shape(1);
    assert!(s.line && s.flip == (true, false) && s.heads == (true, false), "{s:?}");
    assert!(near(b, [300., 100., 50., 80.]), "{b:?}");
}

#[test]
fn shapes_of_libreoffice() {
    let shapes = r##"<table:shapes><draw:g><draw:rect svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="1cm" draw:corner-radius="0.2cm" draw:style-name="a"><text:p>Uno <text:span text:style-name="t">dos</text:span></text:p></draw:rect><draw:ellipse svg:cx="5cm" svg:cy="5cm" svg:rx="2cm" svg:ry="1cm"/></draw:g><draw:polygon svg:x="1cm" svg:y="4cm" svg:width="1cm" svg:height="1cm" svg:viewBox="0 0 1000 1000" draw:points="0,0 1000,0 500,1000"/><draw:frame svg:x="0cm" svg:y="0cm" svg:width="3cm" svg:height="1cm"><draw:text-box><text:p>Caja</text:p></draw:text-box></draw:frame><draw:custom-shape svg:x="0cm" svg:y="0cm" svg:width="3cm" svg:height="1cm"><draw:enhanced-geometry draw:type="basura" draw:enhanced-path="M ?f9 $3 Z" svg:viewBox="x"/></draw:custom-shape></table:shapes>"##;
    let styles = r##"<style:style style:name="a" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#112233" draw:stroke="none"/></style:style><style:style style:name="t" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>"##;
    let x = format!("<?xml version=\"1.0\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:spreadsheet><table:table table:name=\"H\">{shapes}<table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>");
    let mut z = ooxml::Package::from_bytes(crate::sheets::from_xlsx(&spreadsheet::blank::template("H").write().unwrap()).unwrap().bytes).unwrap();
    z.set("content.xml", x.into_bytes());
    let l = workbook(&crate::sheets::to_xlsx(&z.write().unwrap()).unwrap().bytes);
    // The group is one, with its two.
    assert_eq!(l.sheets[0].objects.len(), 4);
    let spreadsheet::Content::Group(g) = &l.sheets[0].objects[0].content else { panic!() };
    let v: Vec<_> = g.iter().map(|x| &x.1).chain(l.sheets[0].objects.iter().map(|o| &o.content)).filter_map(|c| if let spreadsheet::Content::Shape(s) = c { Some(s) } else { None }).collect();
    assert_eq!(v.len(), 5);
    assert_eq!((v[0].text.as_str(), v[0].fill, v[0].border), ("Uno dos", Some(0x112233), None));
    assert!(matches!(&v[2].outline, spreadsheet::shapes::Outline::Custom(_)));
    assert_eq!((v[3].text.as_str(), v[3].fill), ("Caja", None));
}

/// The style of some letters says their font by its name and the default one of the file by its family: the nearest counts.
#[test]
fn the_letters_of_a_shape_keep_the_font_of_their_style() {
    let content = r##"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"><office:font-face-decls><style:font-face style:name="F1" svg:font-family="'Courier Prime'"/></office:font-face-decls><office:automatic-styles><style:style style:name="gr1" style:family="graphic" style:parent-style-name="Default"/><style:style style:name="T1" style:family="text"><style:text-properties style:font-name="F1"/></style:style></office:automatic-styles><office:body><office:spreadsheet><table:table table:name="H"><table:shapes><draw:custom-shape draw:style-name="gr1" svg:width="1cm" svg:height="1cm" svg:x="2cm" svg:y="3cm"><text:p><text:span text:style-name="T1">Go</text:span></text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N"/></draw:custom-shape></table:shapes><table:table-column/><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"##;
    let default = r#"<style:default-style style:family="graphic"><style:text-properties fo:font-family="&apos;Liberation Serif&apos;"/></style:default-style><style:style style:name="Default" style:family="graphic"/>"#;
    let mut z = ooxml::Package::from_bytes(crate::sheets::from_xlsx(&spreadsheet::blank::template("H").write().unwrap()).unwrap().bytes).unwrap();
    let styles = String::from_utf8(z.part("styles.xml").unwrap()).unwrap().replacen("<office:styles>", &format!("<office:styles>{default}"), 1);
    z.set("styles.xml", styles.into_bytes());
    z.set("content.xml", content.into());
    let mut x = ooxml::Package::from_bytes(to_xlsx(&z.write().unwrap()).unwrap().bytes).unwrap();
    let d = String::from_utf8(x.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    assert!(d.contains("<a:latin typeface=\"Courier Prime\"/>"), "{d}");
}

/// What a shape does not say is in the default style of the file, not in what we would choose.
#[test]
fn a_shape_of_libreoffice_keeps_its_letter_and_its_space() {
    let content = r##"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"><office:automatic-styles><style:style style:name="gr1" style:family="graphic" style:parent-style-name="Default"/></office:automatic-styles><office:body><office:spreadsheet><table:table table:name="H"><table:shapes><draw:custom-shape draw:style-name="gr1" svg:width="1cm" svg:height="1cm" svg:x="2cm" svg:y="3cm"><text:p>Go</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 Z N"/></draw:custom-shape></table:shapes><table:table-column/><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"##;
    let default = r#"<style:default-style style:family="graphic"><style:graphic-properties fo:wrap-option="no-wrap"/><style:text-properties fo:font-family="&apos;Liberation Serif&apos;" fo:font-size="12pt"/></style:default-style><style:style style:name="Default" style:family="graphic"/>"#;
    let mut z = ooxml::Package::from_bytes(crate::sheets::from_xlsx(&spreadsheet::blank::template("H").write().unwrap()).unwrap().bytes).unwrap();
    let styles = String::from_utf8(z.part("styles.xml").unwrap()).unwrap().replacen("<office:styles>", &format!("<office:styles>{default}"), 1);
    z.set("styles.xml", styles.into_bytes());
    z.set("content.xml", content.into());
    let mut b = z.write().unwrap();
    for _ in 0..2 {
        b = from_xlsx(&to_xlsx(&b).unwrap().bytes).unwrap().bytes;
        let c = String::from_utf8(ooxml::Package::from_bytes(b.clone()).unwrap().part("content.xml").unwrap()).unwrap();
        for x in ["fo:font-size=\"12pt\"", "fo:font-family=\"Liberation Serif\"", "fo:wrap-option=\"no-wrap\"", "fo:padding-left=\"0cm\"", "fo:padding-top=\"0cm\""] {
            assert!(c.contains(x), "{x}: {c}");
        }
    }
}

#[test]
fn data_tables_and_scenarios_come_back() {
    use spreadsheet::Range;
    let r = |s| Range::read(s).unwrap();
    let x = edited(|e, l| {
        let rows = [("A1", "2"), ("A2", "5"), ("D1", "=A1*10+A2"), ("C2", "1"), ("C3", "2"), ("F1", "=A1*10+A2"), ("G1", "3"), ("H1", "4"), ("F2", "7"), ("C6", "=A2*2"), ("D5", "8"), ("E5", "9")];
        e.write(l, 0, rows.iter().map(|(a, t)| (r(a).f0, r(a).c0, t.to_string())).collect()).unwrap();
        e.insert_data_table(l, 0, r("C1:D3"), None, Some((0, 0))).unwrap();
        e.insert_data_table(l, 0, r("F1:H2"), Some((0, 0)), Some((1, 0))).unwrap();
        e.insert_data_table(l, 0, r("C5:E6"), Some((1, 0)), None).unwrap();
        e.save_scenario(l, 0, "Bajo", "poco", &[r("A1:A2"), r("J3")]).unwrap();
        e.write(l, 0, vec![(0, 0, "7".into()), (1, 0, "mucho & más".into())]).unwrap();
        e.save_scenario(l, 0, "Hoja1", "", &[r("A1:A2")]).unwrap();
        e.write(l, 0, vec![(0, 0, "2".into()), (1, 0, "5".into())]).unwrap();
    });
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let s = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(s.contains("MULTIPLE.OPERATIONS([.D1];[.$A$1];[.C2])") && s.contains("MULTIPLE.OPERATIONS([.$F$1];[.$A$2];[.F2];[.$A$1];[.G1])"), "{s}");
    assert!(s.contains("table:scenario-ranges=\"Hoja1.$A$1:Hoja1.$A$2"), "{s}");
    let b = to_xlsx(&o.bytes).unwrap();
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    let (l, q) = (workbook(&x), workbook(&b.bytes));
    assert_eq!(q.sheets.len(), 1);
    let sorted = |l: &spreadsheet::Workbook| {
        let mut v = l.sheets[0].data_tables.clone();
        v.sort_by_key(|t| (t.range.f0, t.range.c0));
        v
    };
    assert_eq!((sorted(&q).len(), sorted(&q)), (3, sorted(&l)));
    assert_eq!(q.visible(&q.sheets[0], 1, 6), "37");
    let (a, b) = (&l.sheets[0].scenarios, &q.sheets[0].scenarios);
    // The name that a sheet has changes.
    assert_eq!(a[0].cells, b[0].cells);
    assert_eq!((b[0].comment.as_str(), b[1].name.as_str(), &b[1].cells), ("poco", "Hoja1_2", &a[1].cells));
}

#[test]
fn data_bars_keep_their_axis_and_colours() {
    use spreadsheet::conditional::{effect, BarDrawn};
    let bar = |attrs: &str| {
        let rows: String = [-10, 0, 10, 30].map(|v| format!("<table:table-row><table:table-cell office:value-type=\"float\" office:value=\"{v}\"/></table:table-row>")).concat();
        let s = format!(
            r##"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet><table:table table:name="H">{rows}<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="H.A1:H.A4"><calcext:data-bar calcext:positive-color="#0000ff" calcext:negative-color="#00ff00" calcext:axis-color="#123456" {attrs}><calcext:formatting-entry calcext:value="0" calcext:type="auto-minimum"/><calcext:formatting-entry calcext:value="30" calcext:type="number"/></calcext:data-bar></calcext:conditional-format></calcext:conditional-formats></table:table></office:spreadsheet></office:body></office:document>"##
        );
        // As it is read, and after saving it.
        let x = to_xlsx(s.as_bytes()).unwrap().bytes;
        let again = to_xlsx(&from_xlsx(&x).unwrap().bytes).unwrap().bytes;
        let v = [x, again].map(|b| {
            let l = workbook(&b);
            [0, 1, 2, 3].map(|f| effect(&l, &l.sheets[0], f, 0).and_then(|e| e.bar).unwrap())
        });
        assert_eq!(v[0], v[1]);
        v[0]
    };
    let near = |b: BarDrawn, from: f32, to: f32| assert!((b.from - from).abs() < 1e-3 && (b.to - to).abs() < 1e-3, "{b:?} {from} {to}");
    let v = bar("");
    near(v[0], 0.25, 0.);
    near(v[1], 0.25, 0.25);
    near(v[2], 0.25, 0.5);
    near(v[3], 0.25, 1.);
    assert_eq!((v[0].color, v[2].color, v[0].axis, v[0].gradient), (0x00FF00, 0x0000FF, Some(0x123456), true));
    let v = bar(r#"calcext:axis-position="middle" calcext:gradient="false" calcext:max-length="50""#);
    near(v[0], 0.5, 0.5 - 0.25 / 3.);
    near(v[3], 0.5, 0.75);
    assert!(!v[0].gradient);
    // Without an axis, all from the left.
    let v = bar(r#"calcext:axis-position="none" calcext:min-length="10" calcext:max-length="90""#);
    near(v[0], 0., 0.1);
    near(v[3], 0., 0.9);
    assert_eq!((v[0].color, v[0].axis), (0x00FF00, None));
}

/// How each object follows the cells, and the groups, come back from ODS.
#[test]
fn groups_and_how_objects_follow_the_cells() {
    use spreadsheet::objects_many::Hold;
    use spreadsheet::shapes::Shape;
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
    let x = edited(|e, l| {
        for k in 0..6 {
            let k = k as f64;
            e.insert_shape(l, 0, [20. + 60. * k, 10. + 30. * k, 50., 24.], &Shape { text: format!("s{k}"), ..Shape::new("rect") }).unwrap();
        }
        e.insert_picture(l, 0, (2, 1), png, None, "png", (20, 20)).unwrap();
        e.hold_items(l, 0, &[4], Hold::Moves).unwrap();
        e.hold_items(l, 0, &[5], Hold::Nothing).unwrap();
        // Two groups: one that follows the cells with the picture, and one on the sheet.
        assert_eq!(e.group_items(l, 0, &[6, 0]).unwrap(), 5);
        assert_eq!(e.group_items(l, 0, &[0, 1]).unwrap(), 0);
        e.hold_items(l, 0, &[0], Hold::Nothing).unwrap();
        e.hold_items(l, 0, &[4], Hold::Cells).unwrap();
    });
    let before = workbook(&x);
    let o = crate::sheets::from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let after = workbook(&crate::sheets::to_xlsx(&o.bytes).unwrap().bytes);
    let all = |l: &spreadsheet::Workbook| {
        let h = &l.sheets[0];
        let mut v: Vec<_> = h
            .objects
            .iter()
            .map(|o| {
                let (kind, inside) = match &o.content {
                    spreadsheet::Content::Group(v) => (format!("group of {}", v.len()), v.iter().map(|m| m.0.map(|v| (v * 20.).round() as i32)).collect::<Vec<_>>()),
                    spreadsheet::Content::Shape(s) => (s.text.clone(), vec![]),
                    c => panic!("{c:?}"),
                };
                let b = spreadsheet::objects::bbox(h, &o.anchor);
                (kind, o.anchor.hold(), b.map(|v| (v / 10.).round() as i32), inside)
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    };
    assert_eq!(all(&before).iter().filter(|x| x.0.starts_with("group")).count(), 2);
    let (a, b) = (all(&before), all(&after));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!((&a.0, a.1, &a.3), (&b.0, b.1, &b.3));
        assert!(a.2.iter().zip(b.2).all(|(x, y)| (x - y).abs() <= 1), "{a:?} {b:?}");
    }
    assert_eq!(a.len(), b.len());
}

/// A turned group is seen the same after saving it as ODS, also one inside of another.
#[test]
fn turned_groups() {
    use spreadsheet::shapes::Shape;
    let x = edited(|e, l| {
        for k in 0..3 {
            let k = k as f64;
            e.insert_shape(l, 0, [200. + 60. * k, 210. + 30. * k, 50., 24.], &Shape { text: format!("s{k}"), ..Shape::new("rect") }).unwrap();
        }
        let g = e.group_items(l, 0, &[0, 1]).unwrap();
        e.turn_shape(l, 0, g, 30.).unwrap();
        let g = e.group_items(l, 0, &[0, 1]).unwrap();
        e.turn_shape(l, 0, g, 40.).unwrap();
    });
    let o = crate::sheets::from_xlsx(&x).unwrap();
    let seen = |l: &spreadsheet::Workbook| {
        let h = &l.sheets[0];
        let spreadsheet::Content::Group(g) = &h.objects[0].content else { panic!() };
        let mut v: Vec<(String, [f32; 4])> = g
            .placed(spreadsheet::objects::bbox(h, &h.objects[0].anchor).map(|v| v as f32))
            .map(|(b, c)| if let spreadsheet::Content::Shape(s) = &*c { (s.text.clone(), [b[0] + b[2] / 2., b[1] + b[3] / 2., b[2], s.rotation]) } else { panic!() })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let (a, b) = (seen(&workbook(&x)), seen(&workbook(&crate::sheets::to_xlsx(&o.bytes).unwrap().bytes)));
    assert_eq!(a.iter().map(|x| x.1[3].round()).collect::<Vec<_>>(), [70., 70., 40.]);
    for (a, b) in a.iter().zip(&b) {
        assert!(a.0 == b.0 && a.1.iter().zip(b.1).all(|(x, y)| (x - y).abs() < 1.5), "{a:?} {b:?}");
    }
    assert_eq!(a.len(), b.len());
}

/// What is glued inside of a group stays in its place, wherever the group is.
#[test]
fn connectors_in_a_group_far_down() {
    use ooxml::diagram::{from_lines, Diagram, Kind};
    for kind in [Kind::Process, Kind::Cycle, Kind::Hierarchy] {
        let x = edited(|e, l| {
            let d = Diagram { kind, items: from_lines("Plan\n    Think\n    Ask\nDo\nCheck") };
            let drawn = d.lay_out((390., 210.), 16., &mut |s, _| s.chars().count() as f32 * 0.5);
            e.put_diagram(l, 0, None, &d, &drawn, [330., 720., 520., 280.]).unwrap();
        });
        let seen = |x: &[u8]| {
            let l = workbook(x);
            let h = &l.sheets[0];
            let o = h.objects.last().unwrap();
            let spreadsheet::Content::Group(g) = &o.content else { panic!() };
            g.placed(spreadsheet::objects::bbox(h, &o.anchor).map(|v| v as f32)).map(|(b, _)| b).collect::<Vec<_>>()
        };
        let (a, b) = (seen(&x), seen(&crate::sheets::to_xlsx(&crate::sheets::from_xlsx(&x).unwrap().bytes).unwrap().bytes));
        assert!(a.len() == b.len() && a.len() > 5, "{} {}", a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 2.), "{kind:?}: {a:?} {b:?}");
        }
    }
}

/// The shapes in groups count for the most there can be in a sheet, however they are put.
#[test]
fn groups_without_end() {
    let one = "<draw:rect svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"2cm\" svg:height=\"1cm\"/>";
    let group = |inside: &str| format!("<draw:g>{inside}</draw:g>");
    let wide = group(&group(&one.repeat(400)).repeat(3)).repeat(60);
    let deep = (0..60).fold(one.to_string(), |s, _| group(&(s + one)));
    let sheet = format!("<office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:body><office:spreadsheet><table:table table:name=\"H\"><table:shapes>{deep}{wide}</table:shapes><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document>");
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(sheet.as_bytes()).unwrap().bytes;
    let d = String::from_utf8(ooxml::Package::from_bytes(x.clone()).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    println!("{} shapes, {} bytes, {:?}", d.matches("<xdr:sp>").count() + d.matches("<xdr:sp ").count(), d.len(), t.elapsed());
    let n = d.matches("<xdr:nvSpPr>").count();
    assert!((4_900..=5_001).contains(&n), "{n}");
    assert!(!workbook(&x).sheets[0].objects.is_empty());
}

/// What a paragraph says is asked many times: a style with parts without end, or that is its own parent, is not gone over each time.
#[test]
fn styles_of_shapes_without_end() {
    let ns = |v: &[(&str, &str)]| v.iter().map(|(k, n)| format!(" xmlns:{k}=\"urn:oasis:names:tc:opendocument:xmlns:{n}:1.0\"")).collect::<String>();
    let ns = ns(&[("office", "office"), ("table", "table"), ("draw", "drawing"), ("svg", "svg-compatible"), ("text", "text"), ("style", "style"), ("fo", "xsl-fo-compatible")]);
    let levels = "<text:list-level-style-bullet text:level=\"99\" text:bullet-char=\"x\"/>".repeat(20_000);
    let maps = "<style:map/>".repeat(20_000);
    let styles = format!("<office:automatic-styles><text:list-style style:name=\"L\">{levels}</text:list-style><style:style style:name=\"P\" style:family=\"paragraph\" style:parent-style-name=\"P\">{maps}</style:style></office:automatic-styles>");
    let text = format!("<text:list text:style-name=\"L\">{}</text:list>", "<text:list-item><text:p text:style-name=\"P\">a</text:p></text:list-item>".repeat(1_000));
    let sheet = format!("<office:document{ns} office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\">{styles}<office:body><office:spreadsheet><table:table table:name=\"H\"><table:shapes><draw:custom-shape svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"5cm\" svg:height=\"5cm\">{text}<draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape></table:shapes><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document>");
    let t = testdir::CpuTimer::start();
    let l = workbook(&to_xlsx(sheet.as_bytes()).unwrap().bytes);
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    let spreadsheet::Content::Shape(s) = &l.sheets[0].objects[0].content else { panic!() };
    assert_eq!(s.text.lines().count(), 1_000);
}

//! Masters, guides and own glue points go to ODF and back.
use presentation::edit::*;

fn masters(e: &mut Editor) -> Vec<String> {
    e.ensure_masters();
    e.masters().iter().filter(|m| m.class == MasterKind::Master).map(|m| m.name.clone()).collect()
}
pub fn sample() -> (Vec<u8>, u32) {
    let mut e = Editor::blank();
    e.ensure_masters();
    e.rename_master(MASTER, "First").unwrap();
    let second = e.new_master(false).unwrap();
    e.rename_master(second, "Second").unwrap();
    e.set_background(second, Background::Color(0xDDEEFF)).unwrap();
    let third = e.new_master(false).unwrap();
    e.rename_master(third, "Without slides").unwrap();
    // The second slide, with the second master.
    e.new_slide(Some(0), 7).unwrap();
    e.set_guides(vec![Guide { vertical: true, at: 100. }, Guide { vertical: false, at: 300. }]).unwrap();
    let a = e.insert_geometry(1, "a", "rect", [100., 100., 100., 100.]).unwrap();
    let b = e.insert_geometry(1, "b", "ellipse", [400., 300., 100., 100.]).unwrap();
    e.add_glue_point(1, a, (120., 170.)).unwrap();
    let g = e.draw(1, &mut render::Fonts::default()).unwrap().1.iter().find(|f| f.id == a).unwrap().glue[0];
    let ends = [Some(Union { shape: a, position: glue_site(0, g, (false, false)) }), Some(Union { shape: b, position: 1 })];
    let c = e.insertar_conector(1, (120., 170.), (400., 350.), ["none", "triangle"], ends, ConnectorKind::Straight).unwrap();
    (e.bytes().unwrap(), c)
}
/// Only the title slide: its master page stays alone and with its name, and the next slide has contents.
#[test]
fn an_odp_keeps_its_only_master_page() {
    let names = |b: &[u8]| -> Vec<String> {
        let x = String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("styles.xml").unwrap()).unwrap();
        x.split("<style:master-page ").skip(1).map(|m| m.split("style:display-name=\"").nth(1).unwrap().split('"').next().unwrap().to_string()).collect()
    };
    // As others write it: a title and an outline in the master, and a slide with title and subtitle.
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;
    let frame = |c: &str, y: u8, h: u8, t: &str| format!(r#"<draw:frame presentation:class="{c}" svg:x="1cm" svg:y="{y}cm" svg:width="26cm" svg:height="{h}cm"><draw:text-box>{t}</draw:text-box></draw:frame>"#);
    let doc = |y: u8| format!(r#"<office:document {ns} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:master-styles><style:master-page style:name="Blue_20_Sky" style:display-name="Blue Sky">{}{}</style:master-page></office:master-styles><office:body><office:presentation><draw:page draw:master-page-name="Blue_20_Sky">{}{}</draw:page></office:presentation></office:body></office:document>"#, frame("title", y, 3, ""), frame("outline", 5, 9, ""), frame("title", 1, 3, "<text:p>One</text:p>"), frame("subtitle", 5, 9, "<text:p>Two</text:p>"));
    let mut e = Editor::new(super::to_pptx(doc(1).as_bytes()).unwrap().bytes).unwrap();
    let title = e.draw(0, &mut render::Fonts::default()).unwrap().1[0].id;
    e.write(0, title, 0, BodyPos::default(), BodyPos::default(), "x", &[]).unwrap();
    assert_eq!(names(&super::from_pptx(&e.bytes().unwrap()).unwrap().bytes), ["Blue Sky"]);
    e.new_slide(Some(0), 1).unwrap();
    let two = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let n = names(&two);
    assert!(n.len() == 2 && n[0] == "Blue Sky" && n[1].starts_with("Blue Sky - "), "{n:?}");
    // And so they stay.
    let mut e = Editor::new(super::to_pptx(&two).unwrap().bytes).unwrap();
    assert_eq!(names(&super::from_pptx(&e.bytes().unwrap()).unwrap().bytes), n);
    // A master with its title in the middle, as that of a title slide: that of the next one goes over its text.
    let mut e = Editor::new(super::to_pptx(doc(7).as_bytes()).unwrap().bytes).unwrap();
    e.new_slide(Some(0), 1).unwrap();
    let v: Vec<[f32; 4]> = e.draw(1, &mut render::Fonts::default()).unwrap().1.iter().map(|f| f.bbox).collect();
    assert!(v.len() == 2 && v[0][1] >= 0. && v[0][1] + v[0][3] <= v[1][1] + 0.1, "{v:?}");
}
/// A slide without its text has another layout when it is opened again, and the same design.
#[test]
fn a_design_is_written_once_whatever_its_slides_have() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    let odp = |e: &mut Editor| super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let count = |b: &[u8]| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("styles.xml").unwrap()).unwrap().matches("<style:master-page ").count();
    let first = odp(&mut e);
    let mut e = Editor::new(super::to_pptx(&first).unwrap().bytes).unwrap();
    let v = e.draw(2, &mut render::Fonts::default()).unwrap().1;
    let body = v.iter().max_by(|a, b| a.bbox[1].total_cmp(&b.bbox[1])).unwrap().id;
    e.delete_shapes(2, &[body]).unwrap();
    let second = odp(&mut e);
    let mut e = Editor::new(super::to_pptx(&second).unwrap().bytes).unwrap();
    let (a, b) = (e.layout_of(1), e.layout_of(2));
    assert_ne!(a, b);
    assert_eq!((count(&first), count(&second), count(&odp(&mut e))), (2, 2, 2));
}
#[test]
fn masters_guides_and_glue_points() {
    let (b, _) = sample();
    let odp = super::from_pptx(&b).unwrap().bytes;
    let styles = ooxml::Package::from_bytes(odp.clone()).unwrap().part("styles.xml").unwrap();
    assert!(String::from_utf8(styles).unwrap().contains("style:display-name=\"Second-title\""), "LibreOffice looks for this name");
    let back = super::to_pptx(&odp).unwrap().bytes;
    let mut e = Editor::new(back).unwrap();
    assert_eq!(masters(&mut e), ["First", "Second", "Without slides"]);
    let g = e.guides();
    assert!(g.len() == 2 && g[0].vertical && (g[0].at - 100.).abs() < 0.2 && (g[1].at - 300.).abs() < 0.2, "{g:?}");
    let v = e.draw(1, &mut render::Fonts::default()).unwrap().1;
    let a = v.iter().find(|f| !f.glue.is_empty()).unwrap();
    assert!((a.glue[0].0 - 0.2).abs() < 0.01 && (a.glue[0].1 - 0.7).abs() < 0.01);
    let joined: Vec<_> = v.iter().map(|f| e.joins(1, f.id)[0]).collect();
    assert!(joined.contains(&Some(Union { shape: a.id, position: 5 })), "{joined:?}");
    // The names do not grow each time it is saved.
    let odp = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let mut e = Editor::new(super::to_pptx(&odp).unwrap().bytes).unwrap();
    assert_eq!(masters(&mut e), ["First", "Second", "Without slides"]);
}
/// A deck with fields, imported slides, an album and a summary.
fn deck() -> Vec<u8> {
    const PICTURE: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x04\x00\x00\x00\x02\x08\x02\x00\x00\x00\xf0\xca\xea\x34\x00\x00\x00\x10\x49\x44\x41\x54\x78\x9c\x63\x38\x11\x25\x07\x47\x0c\xc8\x1c\x00\x87\x6a\x0a\x01\x18\xa4\xbd\x0e\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";
    let mut from = Editor::new(sample().0).unwrap();
    let mut e = Editor::blank();
    let made = e.import_slides(&mut from, &[1], 1, true).unwrap();
    assert_eq!(made, [1]);
    for (k, (_, f)) in TextField::ALL.into_iter().enumerate() {
        let t = e.insert_text_box(0, [20., 20. + 60. * k as f32, 300., 40.]).unwrap();
        e.insert_field(0, t, 0, BodyPos::default(), BodyPos::default(), f, &[]).unwrap();
    }
    let pictures = (0..3).map(|k| AlbumPicture { bytes: PICTURE.to_vec(), ext: "png".into(), size: (4, 2), name: format!("Picture {k}") }).collect();
    e.photo_album(1, pictures, 2, true).unwrap();
    e.new_slide(Some(3), 1).unwrap();
    let title = e.draw(4, &mut render::Fonts::default()).unwrap().1[0].id;
    e.write(4, title, 0, BodyPos::default(), BodyPos::default(), "Last one", &[]).unwrap();
    e.summary(&[4], "Summary").unwrap();
    e.bytes().unwrap()
}
#[test]
fn fields_albums_and_imported_slides() {
    let kinds = |e: &mut Editor| {
        let b = e.bytes().unwrap();
        let mut p = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(p.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        ["slidenum", "datetime1\"", "datetime10"].map(|k| x.matches(&format!("type=\"{k}")).count())
    };
    let b = deck();
    let mut e = Editor::new(b.clone()).unwrap();
    let before = (kinds(&mut e), e.num());
    let mut e = Editor::new(super::to_pptx(&super::from_pptx(&b).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!((kinds(&mut e), e.num()), before);
    // Each layout in use is a master page of ODF; they do not grow any more after that.
    let n = masters(&mut e).len();
    let again = super::to_pptx(&super::from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
    assert_eq!(masters(&mut Editor::new(again).unwrap()).len(), n);
    let titles: Vec<String> = (0..e.num()).map(|i| e.title(i)).collect();
    assert!(titles.contains(&"Summary".into()) && titles.contains(&"Last one".into()), "{titles:?}");
}
/// Files to look at in LibreOffice, in the folder `DESIGN_SAMPLES`.
#[test]
#[ignore]
fn write_samples() {
    let Ok(d) = std::env::var("DESIGN_SAMPLES") else { return };
    let (b, _) = sample();
    std::fs::write(format!("{d}/designs.odp"), super::from_pptx(&b).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/designs.odg"), super::from_pptx_drawing(&b).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/designs.pptx"), b).unwrap();
    let b = deck();
    std::fs::write(format!("{d}/deck.odp"), super::from_pptx(&b).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/deck.pptx"), b).unwrap();
}

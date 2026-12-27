//! Presentations of other programs, whose slides are not in `ppt/slides`.
use ooxml::Package;
use presentation::edit::Editor;

const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];

/// One slide with a picture, in a folder of another depth.
fn moved() -> Vec<u8> {
    let mut e = Editor::blank();
    e.insert_image(0, PNG.to_vec(), "png", 1, 1).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let read = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let slide = read(&mut q, "ppt/slides/slide1.xml");
    let rels = read(&mut q, "ppt/slides/_rels/slide1.xml.rels").replace("Target=\"../", "Target=\"../../../ppt/");
    q.set("deck/of/pages/one.xml", slide.into_bytes());
    q.set("deck/of/pages/_rels/one.xml.rels", rels.into_bytes());
    for n in ["ppt/slides/slide1.xml", "ppt/slides/_rels/slide1.xml.rels"] {
        q.delete(n);
    }
    let types = read(&mut q, "[Content_Types].xml").replace("/ppt/slides/slide1.xml", "/deck/of/pages/one.xml");
    q.set("[Content_Types].xml", types.into_bytes());
    let pres = read(&mut q, "ppt/_rels/presentation.xml.rels").replace("\"slides/slide1.xml\"", "\"../deck/of/pages/one.xml\"");
    q.set("ppt/_rels/presentation.xml.rels", pres.into_bytes());
    q.write().unwrap()
}
fn pictures(e: &mut Editor, i: usize) -> usize {
    let page = e.draw(i, &mut render::Fonts::default()).unwrap().0;
    page.commands.iter().filter(|c| matches!(c, render::Command::Image { .. })).count()
}

#[test]
fn a_copy_keeps_its_pictures_and_its_layout() {
    let b = moved();
    testdir::package::check("slides in another folder", &b);
    let mut e = Editor::new(b).unwrap();
    assert_eq!(pictures(&mut e, 0), 1);
    e.duplicate(0).unwrap();
    // Between presentations too.
    let mut other = Editor::blank();
    other.import_slides(&mut Editor::new(moved()).unwrap(), &[0], 1, true).unwrap();
    assert_eq!(pictures(&mut other, 1), 1);
    let b = e.bytes().unwrap();
    testdir::package::check("a copy of one in another folder", &b);
    for e in [&mut e, &mut Editor::new(b).unwrap()] {
        assert_eq!((pictures(e, 0), pictures(e, 1)), (1, 1));
        assert!(e.layout_of(1).is_some() && e.layout_of(1) == e.layout_of(0));
    }
}

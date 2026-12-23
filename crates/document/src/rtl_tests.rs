//! Right-to-left paragraphs: reading them and changing their direction.
use crate::edit::*;
use crate::*;
use ooxml::Package;

fn editor_with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
fn xml(e: &mut Editor) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap()
}
fn first(e: &Editor) -> Paragraph {
    let mut v = vec![];
    paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.clone()));
    v.remove(0)
}

#[test]
fn complex_script_formatting_is_read() {
    let e = editor_with("<w:p><w:pPr><w:bidi/><w:jc w:val=\"start\"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"Carlito\" w:cs=\"Noto Naskh Arabic\"/><w:b/><w:bCs w:val=\"0\"/><w:iCs/><w:sz w:val=\"24\"/><w:szCs w:val=\"32\"/><w:rtl/></w:rPr><w:t>مرحبا</w:t></w:r></w:p><w:tbl><w:tblPr><w:bidiVisual/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>א</w:t></w:r></w:p></w:tc></w:tr></w:tbl>");
    let p = first(&e);
    assert!(p.prop.rtl);
    assert_eq!(p.prop.align, Align::Left);
    let c = &p.chunks[0].prop;
    assert!(c.rtl && c.bold);
    assert_eq!((c.cs_font.as_deref(), c.cs_size, c.cs_bold, c.cs_italic), (Some("Noto Naskh Arabic"), Some(16.), Some(false), Some(true)));
    let k = c.complex().unwrap();
    assert_eq!((&*k.font, k.size, k.bold, k.italic), ("Noto Naskh Arabic", 16., false, true));
    assert!(e.doc.sections[0].blocks.iter().any(|b| matches!(b, Block::Table(t) if t.rows[0].rtl)));
}

#[test]
fn direction_changes_and_undoes() {
    let mut e = editor_with("<w:p><w:r><w:t>שלום</w:t></w:r></w:p>");
    let s = (e.start(), e.start());
    let to = |rtl| ParaFormat::Change(Box::new(ParaChange { rtl: Some(rtl), ..Default::default() }));
    e.paragraphs_with(s, &to(true)).unwrap();
    assert!(first(&e).prop.rtl);
    assert!(xml(&mut e).contains("<w:bidi/>"));
    e.undo(false);
    assert!(!first(&e).prop.rtl);
    e.paragraphs_with(s, &to(true)).unwrap();
    e.paragraphs_with(s, &to(false)).unwrap();
    assert!(!first(&e).prop.rtl);
    assert!(xml(&mut e).contains("<w:bidi w:val=\"0\"/>"));
}

/// A table made where one writes from right to left has its first column on the right.
#[test]
fn a_table_follows_the_paragraph() {
    for (ppr, rtl) in [("<w:pPr><w:bidi/></w:pPr>", true), ("", false)] {
        let mut e = editor_with(&format!("<w:p>{ppr}<w:r><w:t>שלום</w:t></w:r></w:p>"));
        let s = (e.start(), e.start());
        let s = e.insert_table(s, 2, 2).unwrap();
        e.write(s, "א", &[]).unwrap();
        let t = e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
        assert_eq!(t.rows[0].rtl, rtl);
        assert_eq!(first(&e).prop.rtl, rtl);
        assert_eq!(xml(&mut e).contains("<w:tblPr><w:bidiVisual/><w:tblW"), rtl);
    }
}

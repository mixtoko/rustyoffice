//! Tests of the editable layout: styles, navigator, objects and tables.
use crate::edit::*;
use crate::*;
use ooxml::Package;
use std::sync::Arc;

pub(crate) const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(crate) fn editor_with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"{W}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
pub(crate) fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| v.push(p.logical()));
    }
    v
}
pub(crate) fn pos_at(e: &Editor, p: usize, i: u32) -> TextPos {
    let mut s = e.start();
    for _ in 0..p {
        s.p = e.neighbor(s.p, 1).unwrap();
    }
    TextPos { i, ..s }
}
pub(crate) fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
/// Saves, opens what was saved again and returns the new editor and a part.
pub(crate) fn reread(e: &mut Editor, part: &str) -> (Editor, String) {
    let b = e.bytes().unwrap();
    let x = String::from_utf8(Package::from_bytes(b.clone()).unwrap().part(part).unwrap().to_vec()).unwrap();
    (Editor::new(b).unwrap(), x)
}
fn prop(e: &Editor, i: usize) -> (PropP, PropC) {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| v.push((p.prop.clone(), p.chunks.first().map_or((*p.end).clone(), |t| (*t.prop).clone()))));
    }
    v.swap_remove(i)
}

#[test]
fn styles_list_and_new_from_selection() {
    let doc = format!("<w:p><w:pPr><w:jc w:val=\"center\"/><w:spacing w:before=\"240\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>Rótulo</w:t></w:r></w:p>{}{}", p("uno"), p("dos"));
    let mut e = editor_with(&doc);
    let l = e.list_styles();
    let normal = l.iter().find(|x| x.default).unwrap();
    assert_eq!((normal.id.as_str(), normal.uses), ("Normal", 3));
    assert!(l.iter().any(|x| x.id == "+heading 1" && x.data.name == "Título 1"));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 3));
    let (_, id) = e.new_style(s, "Mi rótulo", false).unwrap();
    assert!(e.new_style(s, "mi rótulo", false).is_err());
    let (pp, c) = prop(&e, 0);
    assert_eq!((pp.style.as_str(), pp.align, pp.before, c.bold, c.size), (id.as_str(), Align::Center, 12., true, 16.));
    // The new style is applied to another paragraph and changes it completely.
    e.paragraphs_with((pos_at(&e, 2, 0), pos_at(&e, 2, 0)), &ParaFormat::Style(id.clone())).unwrap();
    assert_eq!(prop(&e, 2).1.size, 16.);
    let i = e.list_styles().into_iter().find(|x| x.id == id).unwrap();
    assert_eq!((i.uses, i.own), (2, true));
    // Changing the style changes every paragraph that uses it.
    let mut d = i.data.clone();
    (d.size, d.italic, d.align, d.line_spacing, d.left) = (20., true, Align::Right, LineRule::Multiple(1.5), 36.);
    e.modify_style(s, &id, &d).unwrap();
    for k in [0, 2] {
        let (pp, c) = prop(&e, k);
        assert_eq!((c.size, c.italic, c.bold, pp.align, pp.left, pp.line_spacing), (20., true, true, Align::Right, 36., LineRule::Multiple(1.5)));
    }
    assert_eq!(prop(&e, 1).1.size, 11.);
    // It is saved and read back the same.
    let (r, x) = reread(&mut e, "word/styles.xml");
    assert!(x.contains("Mi rótulo") && x.contains("w:customStyle=\"1\""));
    assert_eq!(prop(&r, 2).1.size, 20.);
    // Undo brings the style back as it was.
    e.undo(false).unwrap();
    assert_eq!(prop(&e, 2).1.size, 16.);
    e.undo(false).unwrap();
    assert_eq!(prop(&e, 2).1.size, 11.);
    e.undo(false).unwrap();
    assert!(e.list_styles().iter().all(|x| x.id != id));
    assert_eq!(prop(&e, 0).1.size, 16.);
}

#[test]
fn char_styles_and_delete() {
    let mut e = editor_with(&format!("{}{}", p("una frase con énfasis"), p("otra")));
    let s = (pos_at(&e, 0, 4), pos_at(&e, 0, 9));
    let (_, id) = e.new_style(s, "Destacado", true).unwrap();
    let d = e.list_styles().into_iter().find(|x| x.id == id).unwrap();
    assert!(d.character && d.uses == 1);
    let mut new = d.data.clone();
    new.bold = true;
    e.modify_style(s, &id, &new).unwrap();
    let q = e.paragraph(s.0.p).unwrap();
    let v: Vec<_> = q.chunks.iter().map(|t| (t.content.len(), t.prop.bold)).collect();
    assert_eq!(v, [(4, false), (5, true), (13, false)]);
    e.char_style((pos_at(&e, 1, 0), pos_at(&e, 1, 4)), Some(&id)).unwrap();
    assert!(e.paragraph(pos_at(&e, 1, 0).p).unwrap().chunks[0].prop.bold);
    // Deleting it leaves the texts without it.
    e.delete_style(s, &id).unwrap();
    assert!(e.list_styles().iter().all(|x| x.id != id));
    assert!(!e.paragraph(pos_at(&e, 1, 0).p).unwrap().chunks[0].prop.bold);
    let (r, x) = reread(&mut e, "word/document.xml");
    assert!(!x.contains("rStyle"));
    assert_eq!(texts(&r), ["una frase con énfasis", "otra"]);
    e.undo(false).unwrap();
    assert!(e.paragraph(pos_at(&e, 1, 0).p).unwrap().chunks[0].prop.bold);
    // Word's own ones are not deleted.
    assert!(e.delete_style(s, "Normal").is_err());
}

#[test]
fn builtin_styles_and_base() {
    let mut e = editor_with(&p("hola"));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
    let t = e.list_styles().into_iter().find(|x| x.id == "+heading 2").unwrap();
    let mut d = t.data.clone();
    d.size = 30.;
    // Changing one that does not exist creates it first.
    e.modify_style(s, "+heading 2", &d).unwrap();
    let h = e.list_styles().into_iter().find(|x| x.data.name == "Título 2" && !x.id.starts_with('+')).unwrap();
    assert_eq!(h.data.size, 30.);
    let mut d = h.data.clone();
    d.based = h.id.clone();
    assert!(e.modify_style(s, &h.id, &d).is_err());
    e.paragraphs_with(s, &ParaFormat::Style(h.id.clone())).unwrap();
    assert_eq!(prop(&e, 0).1.size, 30.);
    assert_eq!(prop(&e, 0).0.outline, Some(1));
}

fn image(name: &str) -> String {
    format!("<w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:docPr id=\"5\" name=\"{name}\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"i\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdNo\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>")
}
fn object(e: &Editor, k: usize) -> Arc<Object> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| {
            for t in &p.chunks {
                if let RunContent::Object(o) = &t.content {
                    v.push(o.clone());
                }
            }
        });
    }
    v.swap_remove(k)
}

#[test]
fn objects_size_wrap_and_position() {
    let mut e = editor_with(&format!("<w:p><w:r><w:t xml:space=\"preserve\">uno </w:t></w:r>{}</w:p>{}", image("Foto"), p("dos")));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
    let id = e.object_at(pos_at(&e, 0, 4)).unwrap();
    assert!(e.object_at(pos_at(&e, 0, 2)).is_none());
    let i = e.object_info(id).unwrap();
    assert_eq!((i.width, i.height, i.wrapper, i.image), (100., 50., Wrapper::Inline, true));
    e.object_size(s, id, 200., 100.).unwrap();
    assert_eq!((object(&e, 0).width, object(&e, 0).height), (200., 100.));
    e.wrap(s, id, Wrapper::Square).unwrap();
    let o = object(&e, 0);
    assert!(o.anchor.as_ref().is_some_and(|a| a.fitting == Wrap::Square && !a.behind));
    e.wrap(s, id, Wrapper::Behind).unwrap();
    assert!(object(&e, 0).anchor.as_ref().is_some_and(|a| a.behind && a.fitting == Wrap::Nothing));
    e.move_object(s, id, 150., 0, 20.).unwrap();
    let a = object(&e, 0).anchor.clone().unwrap();
    assert_eq!((a.h, a.v), ((RelativeTo::Page, Place::Offset(150.)), (RelativeTo::Text, Place::Offset(20.))));
    // To the other paragraph: it goes with it.
    let other = pos_at(&e, 1, 0).p;
    e.move_object(s, id, 50., other, 0.).unwrap();
    assert!(e.paragraph(other).unwrap().chunks.iter().any(|t| matches!(t.content, RunContent::Object(_))));
    assert_eq!(texts(&e)[0], "uno ");
    e.set_alt_text(s, id, "Un gato").unwrap();
    e.object_border(s, id, Some((2., 0xFF0000))).unwrap();
    e.crop_object(s, id, [0.1, 0., 0.1, 0.]).unwrap();
    let i = e.object_info(id).unwrap();
    assert_eq!((i.alt_text.as_str(), i.border, i.width.round()), ("Un gato", Some((2., 0xFF0000)), 160.));
    e.wrap(s, id, Wrapper::Inline).unwrap();
    assert!(object(&e, 0).anchor.is_none());
    let (r, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("descr=\"Un gato\"") && x.contains("srcRect") && !x.contains("wp:anchor"));
    assert_eq!(texts(&r), texts(&e));
    while e.undo(false).is_some() {}
    assert_eq!(e.object_info(e.object_at(pos_at(&e, 0, 4)).unwrap()).unwrap().width, 100.);
}

#[test]
fn new_shapes_and_text_boxes() {
    let mut e = editor_with(&p("texto"));
    let s = (pos_at(&e, 0, 5), pos_at(&e, 0, 5));
    let f = NewShape { kind: ShapeKind::Rounded, fill: Some(0x00FF00), shape_outline: Some((1., 0)), text: "dentro".into(), width: 120., height: 60., x: Some(100.), y: 10. };
    let s = e.insert_shape(s, &f).unwrap();
    let o = object(&e, 0);
    assert!(matches!(&o.drawing, Drawing::Figure { geometry, background: Some(0x00FF00), .. } if &**geometry == "roundRect"));
    assert!(texts(&e).contains(&"dentro".to_string()));
    let c = NewShape { kind: ShapeKind::TextBox, fill: Some(0xFFFFFF), shape_outline: Some((0.75, 0)), text: "a\nb".into(), width: 100., height: 50., x: None, y: 0. };
    e.insert_shape(s, &c).unwrap();
    // A new text box grows with its text, and that is changed with its size.
    assert!(matches!(&object(&e, 1).drawing, Drawing::Grows(_)));
    let bbox = e.object_at(TextPos { p: s.0.p, i: 6 }).unwrap();
    assert_eq!(e.object_info(bbox).unwrap().grows, Some(true));
    let xml = e.bytes().unwrap();
    e.object_grows(s, bbox, true).unwrap();
    assert!(e.bytes().unwrap() == xml, "nothing changed");
    e.object_grows(s, bbox, false).unwrap();
    assert!(matches!(&object(&e, 1).drawing, Drawing::Rect { .. }) && e.object_info(bbox).unwrap().grows == Some(false));
    e.undo(false).unwrap();
    assert_eq!(e.object_info(bbox).unwrap().grows, Some(true));
    // One with other corners, or turned, does not.
    assert_eq!(e.object_info(e.object_at(TextPos { p: s.0.p, i: 5 }).unwrap()).unwrap().grows, None);
    let id = e.object_at(TextPos { p: s.0.p, i: 5 }).unwrap();
    e.object_fill(s, id, None).unwrap();
    assert!(matches!(&object(&e, 0).drawing, Drawing::Figure { background: None, .. }));
    let (r, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("roundRect") && x.contains("wps:txbx"));
    assert_eq!(texts(&r), texts(&e));
}

#[test]
fn outline_and_chapters() {
    let h = |n: u8, t: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let table = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let doc = format!("{}{}{}<w:p><w:bookmarkStart w:id=\"1\" w:name=\"aqui\"/><w:r><w:t>b</w:t></w:r><w:bookmarkEnd w:id=\"1\"/></w:p>{}{}{}{}", h(0, "Uno"), p("a"), h(1, "Uno.1"), table, h(0, "Dos"), p("c"), p("d"));
    let mut e = editor_with(&doc);
    let v = e.outline();
    let t: Vec<_> = v.iter().map(|x| (x.kind, x.text.as_str())).collect();
    assert_eq!(t, [(EntryKind::Title(0), "Uno"), (EntryKind::Title(1), "Uno.1"), (EntryKind::Bookmark, "aqui"), (EntryKind::Table, "Tabla 1 (1×1): celda"), (EntryKind::Title(0), "Dos")]);
    assert!(v.windows(2).all(|w| w[0].order <= w[1].order));
    let s = (e.start(), e.start());
    let two = v[4].position.p;
    e.move_chapter(s, two, -1).unwrap();
    assert_eq!(texts(&e), ["Dos", "c", "d", "Uno", "a", "Uno.1", "b", "celda"]);
    assert!(e.move_chapter(s, two, -1).is_err());
    e.move_chapter(s, two, 1).unwrap();
    assert_eq!(texts(&e)[0], "Uno");
    e.undo(false).unwrap();
    assert_eq!(texts(&e)[0], "Dos");
    let (r, _) = reread(&mut e, "word/document.xml");
    assert_eq!(texts(&r), texts(&e));
}

#[test]
fn objects_delete_move_and_text() {
    let mut e = editor_with(&format!("<w:p><w:r><w:t xml:space=\"preserve\">uno </w:t></w:r>{}<w:r><w:t>dos</w:t></w:r></w:p>{}", image("Foto"), p("tres")));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
    let id = e.object_at(pos_at(&e, 0, 4)).unwrap();
    // To the end of its own paragraph, and then to the other one.
    let s2 = e.move_inline(s, id, pos_at(&e, 0, 8)).unwrap();
    assert_eq!(s2.0.i, 8);
    assert_eq!((e.object_at(pos_at(&e, 0, 7)).is_some(), texts(&e)[0].as_str()), (true, "uno dos\u{1}"));
    e.move_inline(s, id, pos_at(&e, 1, 2)).unwrap();
    let id = e.object_at(pos_at(&e, 1, 2)).unwrap();
    assert!(e.image_data(id).is_none(), "the test image has no data");
    e.delete_object(s, id).unwrap();
    assert!(objects(&e).is_empty());
    e.undo(false).unwrap();
    assert_eq!(objects(&e).len(), 1);
    let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text: "a\nb".into(), width: 50., height: 50., x: None, y: 0. };
    e.insert_shape(s, &f).unwrap();
    let c = e.object_at(pos_at(&e, 0, 0)).unwrap();
    assert_eq!(e.shape_text(c).as_deref(), Some("a\nb"));
    e.set_shape_text(s, c, "hola\nmundo\n!").unwrap();
    assert_eq!(e.shape_text(c).as_deref(), Some("hola\nmundo\n!"));
    let (r, _) = reread(&mut e, "word/document.xml");
    assert_eq!(texts(&r), texts(&e));
}
fn objects(e: &Editor) -> Vec<Arc<Object>> {
    let mut v = vec![];
    for s in &e.doc.sections {
        paragraphs(&s.blocks, &mut |p| {
            for t in &p.chunks {
                if let RunContent::Object(o) = &t.content {
                    v.push(o.clone());
                }
            }
        });
    }
    v
}

fn table_xml(rows: &[&[&str]]) -> String {
    let n = rows[0].len();
    let mut s = format!("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>", "<w:gridCol w:w=\"2000\"/>".repeat(n));
    for f in rows {
        s.push_str("<w:tr>");
        for c in *f {
            s.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>{c}</w:t></w:r></w:p></w:tc>"));
        }
        s.push_str("</w:tr>");
    }
    s + "</w:tbl>"
}
/// Texts of the table, row by row.
fn grid(e: &Editor) -> Vec<Vec<String>> {
    let mut v = vec![];
    for s in &e.doc.sections {
        for b in &s.blocks {
            if let Block::Table(t) = b {
                for f in &t.rows {
                    v.push(f.cells.iter().map(|c| c.blocks.iter().map(|b| if let Block::Paragraph(p) = b { p.text() } else { String::new() }).collect::<Vec<_>>().join("/")).collect());
                }
            }
        }
    }
    v
}

#[test]
fn tables_before_merge_and_split() {
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["a", "b"], &["c", "d"]]), p("fin")));
    let c = pos_at(&e, 3, 0);
    e.table_before(c, false).unwrap();
    assert_eq!(grid(&e), [["a", "b"], ["", ""], ["c", "d"]]);
    let c = pos_at(&e, 0, 0);
    e.table_before(c, true).unwrap();
    assert_eq!(grid(&e)[0], ["", "a", "b"]);
    // a and b in one cell.
    let (a, b) = (pos_at(&e, 1, 0), pos_at(&e, 2, 0));
    e.merge_cells((a, b)).unwrap();
    assert_eq!(grid(&e)[0], ["", "a/b"]);
    assert_eq!(e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.rows[0].cells[1].columns) } else { None }), Some(2));
    let a = pos_at(&e, 1, 0);
    e.split_cell(a).unwrap();
    assert_eq!(grid(&e)[0], ["", "a/b", ""]);
    // Down a column: the empty cell of the middle row and c.
    let (x, y) = (pos_at(&e, 5, 0), pos_at(&e, 8, 0));
    assert_eq!(e.paragraph(y.p).unwrap().text(), "c");
    e.merge_cells((x, y)).unwrap();
    assert_eq!(grid(&e)[1][1], "/c");
    // A block of rows and columns, and back.
    let before = grid(&e);
    e.merge_cells((pos_at(&e, 0, 0), pos_at(&e, 9, 0))).unwrap();
    assert_ne!(grid(&e), before);
    e.undo(false).unwrap();
    assert_eq!(grid(&e), before);
    let c = pos_at(&e, 0, 0);
    e.column_widths(c, &[50., 100., 150.]).unwrap();
    let t = e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.clone()) } else { None }).unwrap();
    assert_eq!(t.grid, [50., 100., 150.]);
    assert_eq!(t.rows[2].cells[0].width, Some(50.));
    let (r, _) = reread(&mut e, "word/document.xml");
    assert_eq!(grid(&r), grid(&e));
    while e.undo(false).is_some() {}
    assert_eq!(grid(&e), [["a", "b"], ["c", "d"]]);
}

#[test]
fn tables_props_sort_and_convert() {
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["Nombre", "Edad"], &["Luis", "30"], &["Ana", "4"], &["Eva", "12"]]), p("fin")));
    let c = pos_at(&e, 1, 0);
    e.sort_table(c, &SortBy { keys: vec![(Some(1), false)], numeric: true, header: true, ..Default::default() }).unwrap();
    assert_eq!(grid(&e).iter().map(|f| f[0].as_str()).collect::<Vec<_>>(), ["Nombre", "Ana", "Eva", "Luis"]);
    e.sort_table(c, &SortBy { keys: vec![(Some(0), true)], header: true, ..Default::default() }).unwrap();
    assert_eq!(grid(&e).iter().map(|f| f[0].as_str()).collect::<Vec<_>>(), ["Nombre", "Luis", "Eva", "Ana"]);
    let (a, b) = (pos_at(&e, 0, 0), pos_at(&e, 1, 0));
    let p = CellProps { shading: Some(Some(0xFFE699)), vertical: Some(Vertical::Center), borders: Some(CellBorders::Exterior), header: Some(true), cant_split: Some(true) };
    e.cell_props((a, b), &p).unwrap();
    let t = e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.clone()) } else { None }).unwrap();
    assert_eq!((t.rows[0].cells[0].background, t.rows[0].cells[1].vertical), (Some(0xFFE699), Vertical::Center));
    assert!(t.rows[0].header);
    let (r, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("w:tblHeader") && x.contains("w:cantSplit") && x.contains("w:vAlign"));
    assert_eq!(grid(&r), grid(&e));
    // Table to text and back.
    let c = pos_at(&e, 0, 0);
    e.table_to_text(c, "\t").unwrap();
    assert_eq!(texts(&e)[..2], ["Nombre\tEdad", "Luis\t30"]);
    let (a, b) = (pos_at(&e, 0, 0), pos_at(&e, 3, 0));
    e.text_to_table((a, b), "\t", false).unwrap();
    assert_eq!(grid(&e), [["Nombre", "Edad"], ["Luis", "30"], ["Eva", "12"], ["Ana", "4"]]);
    let (r, _) = reread(&mut e, "word/document.xml");
    assert_eq!(grid(&r), grid(&e));
    // With another sign between the cells, and the first row as the heading.
    let whole = grid(&e);
    e.table_to_text(pos_at(&e, 0, 0), "; ").unwrap();
    assert_eq!(texts(&e)[..2], ["Nombre; Edad", "Luis; 30"]);
    let (a, b) = (pos_at(&e, 0, 0), pos_at(&e, 3, 0));
    assert!(e.text_to_table((a, b), "", true).is_err());
    e.text_to_table((a, b), ";", true).unwrap();
    assert_eq!(grid(&e), whole);
    let (r, x) = reread(&mut e, "word/document.xml");
    assert_eq!((grid(&r), x.matches("<w:tblHeader").count(), x.contains("cut")), (whole, 1, false));
    // A paragraph for each cell.
    e.table_to_text(pos_at(&e, 0, 0), "\n").unwrap();
    assert_eq!(texts(&e)[..3], ["Nombre", "Edad", "Luis"]);
}

#[test]
fn columns_and_page_color() {
    let mut e = editor_with(&format!("{}{}", p("uno"), p("dos")));
    let c = pos_at(&e, 0, 0);
    e.section_columns((c, c), 2).unwrap();
    assert_eq!(e.doc.sections[0].columns, 2);
    e.page_color((c, c), Some(0xDEEAF6)).unwrap();
    assert_eq!(e.doc.background, Some(0xDEEAF6));
    let (r, x) = reread(&mut e, "word/settings.xml");
    assert!(x.contains("displayBackgroundShape"), "{x}");
    assert_eq!((r.doc.background, r.doc.sections[0].columns), (Some(0xDEEAF6), 2));
    e.page_color((c, c), None).unwrap();
    assert_eq!(e.doc.background, None);
    while e.undo(false).is_some() {}
    assert_eq!((e.doc.background, e.doc.sections[0].columns), (None, 1));
}

#[test]
fn wordart_is_bent_and_painted_by_its_letters() {
    let mut e = editor_with(&p("texto"));
    let s = (pos_at(&e, 0, 5), pos_at(&e, 0, 5));
    let f = NewFontwork { preset: "textWave1".into(), text: "Ola\nmar".into(), fill: (0x729FCF, 0x1C3A5E), outline: Some(0x000000), shadow: true, size: 36., width: 200., height: 80., x: None, y: 0. };
    e.insert_fontwork(s, &f).unwrap();
    let check = |d: &Drawing| {
        let Drawing::Art(a) = d else { panic!("{d:?}") };
        let w = a.warp.as_ref().unwrap();
        assert_eq!(w.preset, "textWave1");
        let lines: Vec<String> = w.lines.iter().map(|l| l.iter().map(|x| x.text.as_str()).collect()).collect();
        assert_eq!(lines, ["Ola", "mar"]);
        assert!(matches!(&a.fill, Some(art::Fill::Gradient { stops, .. }) if stops.len() == 2 && stops[0].1 == 0x729FCF));
        assert_eq!(a.line.as_ref().map(|l| l.color), Some(0));
        assert!(w.shadow.is_some_and(|s| s.dx > 0. && s.dy > 0.));
    };
    check(&object(&e, 0).drawing);
    let (r, x) = reread(&mut e, "word/document.xml");
    assert!(x.contains("prstTxWarp") && x.contains("w14:textFill"));
    let mut found = 0;
    for s in &r.doc.sections {
        paragraphs(&s.blocks, &mut |p| {
            for c in &p.chunks {
                if let RunContent::Object(o) = &c.content {
                    check(&o.drawing);
                    found += 1;
                }
            }
        });
    }
    assert_eq!(found, 1);
    assert!(e.insert_fontwork(s, &NewFontwork { preset: "x\"y".into(), ..f }).is_err());
}

#[test]
fn text_with_too_many_cells_or_fields_becomes_no_table() {
    let many = (0..80).map(|i| format!("p{i}")).collect::<Vec<_>>().join(", ");
    let mut e = editor_with(&p(&many));
    let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
    assert!(e.text_to_table(s, ",", false).is_err());
    assert_eq!(texts(&e), [many]);
    // What is inside a field is not cut; what is around it is.
    let r = |x: &str| format!("<w:r>{x}</w:r>");
    let mark = |k: &str| r(&format!("<w:fldChar w:fldCharType=\"{k}\"/>"));
    let field = [mark("begin"), r("<w:instrText>REF fecha</w:instrText>"), mark("separate"), r("<w:t>martes, 3 enero</w:t><w:tab/><w:t>x</w:t>"), mark("end")].concat();
    let line = format!("<w:p>{}{field}{}</w:p>", r("<w:t>Hoy,</w:t>"), r("<w:t>, sol</w:t>"));
    for (sign, cells) in [(",", 3), ("\t", 1)] {
        let mut e = editor_with(&line);
        let s = (pos_at(&e, 0, 0), pos_at(&e, 0, 0));
        e.text_to_table(s, sign, false).unwrap();
        let g = grid(&e);
        assert_eq!(g[0].len(), cells, "{g:?}");
        assert!(g[0].iter().any(|c| c.contains("martes, 3 enero")), "{g:?}");
        let (_, x) = reread(&mut e, "word/document.xml");
        let cell = x.split("<w:tc>").find(|c| c.contains("\"begin\"")).unwrap();
        assert!(cell.contains("\"end\""), "{x}");
    }
    // One that goes on in the next paragraph would be left in two cells.
    let two = format!("<w:p>{}{}</w:p><w:p>{}{}</w:p>", mark("begin"), r("<w:t>a,b</w:t>"), r("<w:t>c</w:t>"), mark("end"));
    let mut e = editor_with(&two);
    let s = (pos_at(&e, 0, 0), pos_at(&e, 1, 0));
    assert!(e.text_to_table(s, ",", false).is_err());
}
#[test]
fn table_to_text_loses_nothing() {
    let sdt = |x: &str| format!("<w:sdt><w:sdtPr><w:id w:val=\"7\"/></w:sdtPr><w:sdtContent>{x}</w:sdtContent></w:sdt>");
    let tc = |x: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{x}</w:tc>");
    let tr = |x: &str| format!("<w:tr>{x}</w:tr>");
    let inner = table_xml(&[&["dentro"]]);
    let rows = [
        tr(&(tc(&p("uno")) + &tc(&sdt(&p("contenido"))))),
        tr(&(sdt(&tc(&p("celda"))) + &tc(&(inner + &p("dos"))))),
        sdt(&tr(&(tc(&p("fila")) + &tc(&p("tres"))))),
    ];
    let body = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{}</w:tbl>{}", rows.concat(), p("fin"));
    for sign in ["\t", "\n", "; "] {
        let mut e = editor_with(&body);
        e.table_to_text(pos_at(&e, 0, 0), sign).unwrap();
        let (f, x) = reread(&mut e, "word/document.xml");
        for t in ["uno", "contenido", "celda", "dentro", "dos", "fila", "tres", "fin"] {
            assert_eq!(x.matches(&format!(">{t}<")).count(), 1, "{sign:?} {t} {x}");
        }
        assert_eq!(x.matches("<w:tbl>").count(), 1, "{x}");
        assert_eq!(texts(&f).join("|").matches("uno").count(), 1);
        e.undo(false);
        assert_eq!(part_of(&mut e).matches("<w:tr>").count(), 4);
    }
}
fn part_of(e: &mut Editor) -> String {
    reread(e, "word/document.xml").1
}

#[test]
fn link_of_a_picture() {
    let link = |e: &Editor| {
        let mut l = None;
        for b in &e.doc.sections[0].blocks {
            if let Block::Paragraph(p) = b {
                l = l.or(p.chunks.iter().find(|r| matches!(r.content, RunContent::Object(_))).and_then(|r| r.prop.link.clone()));
            }
        }
        l
    };
    let mut e = Editor::blank();
    let s = e.start();
    let s = e.write((s, s), "uno ", &[]).unwrap();
    let png = b"\x89PNG\r\n\x1a\nnada".to_vec();
    e.insert_image(s, png, "png", 100, 50).unwrap();
    let at = (pos_at(&e, 0, 4), pos_at(&e, 0, 4));
    let id = e.object_at(at.0).unwrap();
    assert_eq!(e.object_link(id), None);
    e.set_object_link(at, id, Some("example.com")).unwrap();
    assert_eq!((e.object_link(id).as_deref(), link(&e).as_deref()), (Some("https://example.com"), Some("https://example.com")));
    e.set_object_link(at, id, Some("#capitulo")).unwrap();
    e.wrap(at, id, Wrapper::Square).unwrap();
    let id = e.object_at(at.0).unwrap();
    assert_eq!(e.object_link(id).as_deref(), Some("#capitulo"));
    assert!(e.set_object_link(at, id, Some("javascript:alert(1)")).is_err());
    let (r, x) = reread(&mut e, "word/document.xml");
    assert_eq!((x.matches("hlinkClick").count(), link(&r).as_deref()), (1, Some("#capitulo")));
    e.set_object_link(at, id, None).unwrap();
    assert_eq!(e.object_link(id), None);
    e.undo(false);
    assert_eq!(e.object_link(id).as_deref(), Some("#capitulo"));
    e.undo(true);
    // One that came inside the link of a text: its own wins, and taking it away takes both.
    let after = TextPos { i: at.0.i + 1, ..at.0 };
    e.set_link((at.0, after), "https://a.es", "").unwrap();
    let id = e.object_at(at.0).unwrap();
    assert_eq!(e.object_link(id).as_deref(), Some("https://a.es"));
    e.set_object_link(at, id, Some("https://b.es")).unwrap();
    assert_eq!(e.object_link(id).as_deref(), Some("https://b.es"));
    e.set_object_link(at, id, None).unwrap();
    assert_eq!((e.object_link(id), link(&e)), (None, None));
    assert_eq!(texts(&e)[0], "uno \u{1}");
}

/// Taken to what comes after a page break of a paragraph, it hangs from there, and back.
#[test]
fn an_object_goes_to_the_part_of_a_paragraph_after_a_break() {
    let brk = "<w:r><w:br w:type=\"page\"/></w:r><w:r><w:t>dos</w:t></w:r>";
    let one = format!("<w:p><w:r><w:t xml:space=\"preserve\">uno </w:t></w:r>{}{brk}</w:p>", image("Foto"));
    let two = format!("<w:p>{}</w:p><w:p><w:r><w:t>uno</w:t></w:r>{brk}</w:p>", image("Foto"));
    for (body, k) in [(one, 0), (two, 1)] {
        for tracked in [false, true] {
            let mut e = editor_with(&body);
            let s = (e.start(), e.start());
            let id = (0..9).find_map(|i| e.object_at(TextPos { i, ..s.0 })).unwrap();
            e.wrap(s, id, Wrapper::Square).unwrap();
            e.doc.track_changes = tracked;
            let to = pos_at(&e, k, 0).p;
            let parts = |e: &Editor| {
                let p = e.paragraph(to).unwrap();
                let mut n = 0;
                let mut v = vec![];
                for t in &p.chunks {
                    match &t.content {
                        RunContent::PageBreak => n += 1,
                        RunContent::Object(_) if t.prop.change.as_ref().is_none_or(|c| c.kind != RevisionKind::Deleted) => v.push(n),
                        _ => {}
                    }
                }
                (v, n)
            };
            let end = TextPos { p: to, i: e.len(to) };
            e.move_object_to(s, id, 50., end, 10.).unwrap();
            assert_eq!(parts(&e), (vec![1], 1), "{k} {tracked}");
            e.move_object_to(s, id, 70., TextPos { p: to, i: 0 }, 10.).unwrap();
            assert_eq!(parts(&e), (vec![0], 1), "{k} {tracked}");
        }
    }
}

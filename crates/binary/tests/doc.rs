//! .doc made with LibreOffice from a hand-written DOCX (`tests/fixtures/generate.py`): it is translated
//! and what `document` and `layout` read is checked.
use document::{Block, RunContent, Drawing, Document, Paragraph};
use ooxml::Package;

const MIXED: &[u8] = include_bytes!("fixtures/mixed.doc");

fn open(b: &[u8]) -> (Document, Vec<String>) {
    let c = binary::doc::to_docx(b).expect("se traduce");
    let mut q = Package::from_bytes(c.bytes).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let d = Document::read(&mut q, &part, &n, &mut Default::default()).expect("documento lo lee");
    (d, c.warnings)
}

fn paragraphs(b: &[Block]) -> Vec<&Paragraph> {
    let mut v = vec![];
    document::paragraphs(b, &mut |p| v.push(p));
    v
}

#[test]
fn text_kind() {
    assert_eq!(binary::kind(MIXED), Some(binary::Kind::Text));
}

#[test]
fn text_format_and_structure() {
    let (d, warnings) = open(MIXED);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(d.sections.len(), 2);
    let s = &d.sections[0];
    let ps = paragraphs(&s.blocks);
    let t: Vec<String> = ps.iter().map(|p| p.text()).collect();
    assert_eq!(t[0], "Título del documento");
    assert_eq!(ps[0].prop.style, "Heading1");
    let p1 = ps[1];
    let chunk = |txt: &str| p1.chunks.iter().find(|t| matches!(&t.content, RunContent::Text(s) if s == txt)).unwrap_or_else(|| panic!("{txt}"));
    assert!(chunk("negrita").prop.bold);
    assert!(chunk("cursiva").prop.italic);
    assert!(chunk("subrayado").prop.underline.is_some());
    assert!(chunk("tachado").prop.strike);
    assert_eq!(chunk("rojo grande").prop.size, 16.);
    assert_eq!(&*chunk("Arial").prop.font, "Arial");
    assert!(chunk("estilo propio").prop.italic);
    assert!(p1.chunks.iter().any(|t| matches!(t.content, RunContent::Note(_))));
    // Alignment, indentation and lists.
    let p = |x: &str| *ps.iter().find(|p| p.text().starts_with(x)).unwrap();
    assert_eq!(format!("{:?}", p("Centrado").prop.align), "Center");
    assert!(p("Justificado").prop.left > 30. && p("Justificado").prop.first_line > 20.);
    assert!(p("Primer punto").mark.is_some());
    assert_eq!(p("Dos a").mark.as_ref().map(|m| m.text.as_str()), Some("2.a)"));
    // 3×3 table with a merged cell.
    let table = s.blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("tabla");
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.rows[1].cells[0].columns, 2);
    assert!(table.rows[0].cells[0].background.is_some());
    // Inline image, page break, header and footer with page number.
    assert!(ps.iter().any(|p| p.chunks.iter().any(|t| matches!(&t.content, RunContent::Object(o) if matches!(o.drawing, Drawing::Image { .. })))));
    // LibreOffice stores the break as "page break before" on the next paragraph.
    assert!(p("Página nueva").prop.page_break_before);
    let header = s.headers[0].as_ref().expect("encabezado");
    assert_eq!(paragraphs(header)[0].text(), "Encabezado de prueba");
    let footer = s.footers[0].as_ref().expect("pie");
    assert!(paragraphs(footer)[0].chunks.iter().any(|t| matches!(t.content, RunContent::PageNum)));
    // Footnotes and endnotes.
    assert_eq!(d.notes.len(), 2);
    assert!(d.notes.iter().any(|n| n.final_));
    // Second section in landscape with two columns.
    let s2 = &d.sections[1];
    assert!(s2.width > s2.height);
    assert_eq!(s2.columns, 2);
    let mut f = render::Fonts::default();
    assert_eq!(layout::layout(&d, &mut f).len(), 3);
}

/// Corrupted variants: no panics or hangs, and whatever comes out is readable by `document`.
/// All the text goes with the first style: were it of letters, others would not find the one of the paragraphs.
#[test]
fn normal_is_of_paragraph_whatever_it_says() {
    let mut b = MIXED.to_vec();
    let name: Vec<u8> = "Normal".encode_utf16().flat_map(u16::to_le_bytes).collect();
    // Before the name, its length; and 10 bytes before that begins the style, that says second what kind it is.
    let kind = b.windows(name.len()).position(|w| w == name).unwrap() - 2 - 10 + 2;
    assert_eq!(b[kind] & 0xF, 1);
    for other in [2, 3, 4, 9] {
        b[kind] = b[kind] & 0xF0 | other;
        let q = binary::doc::to_docx(&b).unwrap().bytes;
        let x = String::from_utf8(part(&q, "word/styles.xml")).unwrap();
        assert!(x.contains(r#"<w:style w:type="paragraph" w:styleId="Normal" w:default="1">"#), "{x}");
    }
}

#[test]
fn broken_files() {
    corrupt(MIXED, 1);
    corrupt(FLOATING, 3);
}

fn corrupt(file: &[u8], part: usize) {
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let t = std::time::Instant::now();
    let mut read_count = 0;
    let n: usize = std::env::var("RUSTYOFFICE_CORRUPT_ITERS").ok().and_then(|n| n.parse().ok()).unwrap_or(3000) / part;
    for k in 0..n {
        let mut b = file.to_vec();
        for _ in 0..1 + random() % 12 {
            let i = (random() as usize) % b.len();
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
        if let Ok(c) = binary::doc::to_docx(&b) {
            if k % 4 == 0 {
                let mut q = Package::from_bytes(c.bytes).unwrap();
                let part = q.primary().unwrap();
                let n = q.xml(&part).expect("XML bien formado");
                if Document::read(&mut q, &part, &n, &mut Default::default()).is_ok() {
                    read_count += 1;
                }
            }
        }
    }
    assert!(read_count > 50 / part, "{read_count}");
    assert!(t.elapsed().as_secs() < 60);
}

/// `floating.doc`, made with LibreOffice from `floating.fodt`: comments, text boxes (also in the
/// header), floating pictures and shapes, one behind the text, a group and metafiles.
const FLOATING: &[u8] = include_bytes!("fixtures/floating.doc");

fn part(bytes: &[u8], n: &str) -> Vec<u8> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = vec![];
    z.by_name(n).unwrap().read_to_end(&mut s).unwrap();
    s
}

fn objects(b: &[Block]) -> Vec<document::Object> {
    let mut v = vec![];
    for p in paragraphs(b) {
        v.extend(p.chunks.iter().filter_map(|t| if let RunContent::Object(o) = &t.content { Some((**o).clone()) } else { None }));
    }
    v
}

/// The shapes of a group use the prefix of the shapes, declared on the group: without it
/// LibreOffice refuses the whole file.
#[test]
fn shapes_in_a_group_have_their_namespace() {
    let b = binary::doc::to_docx(FLOATING).unwrap().bytes;
    let x = String::from_utf8(part(&b, "word/document.xml")).unwrap();
    let root = &x[..x.find("<w:body").unwrap()];
    for (i, _) in x.match_indices("<wps:wsp") {
        // Declared on the shape, on the group that holds it or on the root.
        let group = x[..i].rfind("<wpg:wgp").filter(|&g| !x[g..i].contains("</wpg:wgp>"));
        let here = &x[i..i + x[i..].find('>').unwrap()];
        assert!(here.contains("xmlns:wps") || group.is_some_and(|g| x[g..g + x[g..].find('>').unwrap()].contains("xmlns:wps")) || root.contains("xmlns:wps"), "{here}");
    }
}

/// The lists of handles and formulas of a custom shape leave their header out of their size, and
/// what comes after them, such as the name, was read six bytes too soon for each.
#[test]
fn names_of_custom_shapes_are_text() {
    let b = binary::doc::to_docx(FLOATING).unwrap().bytes;
    let x = String::from_utf8(part(&b, "word/document.xml")).unwrap();
    let names: Vec<&str> = x.match_indices("<wp:docPr ").filter_map(|(i, _)| x[i..].split("name=\"").nth(1)?.split('"').next()).collect();
    assert!(names.len() > 5 && names.iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || " -_".contains(c))), "{names:?}");
}

#[test]
fn comments_with_their_range() {
    let (d, warnings) = open(FLOATING);
    assert!(warnings.is_empty(), "{warnings:?}");
    let c: Vec<_> = d.comments.iter().map(|c| (&*c.author, &*c.initials, &*c.date, &*c.text)).collect();
    assert_eq!(c, [("Ana López", "AL", "2024-05-06T07:08:00Z", "Primer comentario\ncon dos párrafos"), ("Berto", "B", "2024-05-07T09:00:00Z", "Segundo, sin rango")]);
    let ps = paragraphs(&d.sections[0].blocks);
    let p = ps.iter().find(|p| p.text().starts_with("Texto comentado")).unwrap();
    assert_eq!(p.text(), "Texto comentado y más. Fin.");
    let marked: String = p.chunks.iter().filter(|t| t.prop.comment.as_deref() == Some("0")).filter_map(|t| if let RunContent::Text(s) = &t.content { Some(&**s) } else { None }).collect();
    assert_eq!(marked, "Texto comentado");
}

#[test]
fn floating_shapes_and_boxes() {
    let (d, _) = open(FLOATING);
    let v = objects(&d.sections[0].blocks);
    let floating: Vec<_> = v.iter().filter(|o| o.anchor.is_some()).collect();
    assert_eq!((v.len(), floating.len()), (7, 6));
    // The one behind the text, at 1 cm and 24 cm from the corner of the page.
    let a = floating[0].anchor.as_ref().unwrap();
    assert!(a.behind);
    assert!(matches!((&a.h, &a.v), ((document::RelativeTo::Page, document::Place::Offset(x)), (document::RelativeTo::Page, document::Place::Offset(y))) if (x - 28.35).abs() < 1. && (y - 680.3).abs() < 1.), "{a:?}");
    let groups: Vec<_> = floating.iter().filter_map(|o| if let Drawing::Group(g) = &o.drawing { Some(g) } else { None }).collect();
    assert_eq!((groups.len(), groups[0].len()), (1, 3));
    assert!(matches!(&groups[0][0].1, Drawing::Rect { blocks, background: Some(0x729FCF), .. } if paragraphs(blocks)[0].text() == "Uno"));
    assert!(floating.iter().any(|o| matches!(o.drawing, Drawing::Image { .. })));
    // The box of the header.
    let h = objects(d.sections[0].headers[0].as_ref().unwrap());
    assert!(matches!(&h[0].drawing, Drawing::Rect { blocks, background: Some(0xFFFFCC), .. } if paragraphs(blocks)[0].text() == "Cuadro en la cabecera"), "{h:?}");
    // Free forms, gradients and turns are in the file for whoever shows them.
    let c = binary::doc::to_docx(FLOATING).unwrap();
    let x = String::from_utf8(part(&c.bytes, "word/document.xml")).unwrap();
    assert_eq!((x.matches("<a:custGeom>").count(), x.matches("<a:gradFill").count(), x.matches("<a:cubicBezTo>").count()), (3, 1, 1));
    assert!(x.contains("<a:xfrm rot=\"") && x.contains("<a:prstDash"));
}

#[test]
fn metafiles_are_kept_whole() {
    let c = binary::doc::to_docx(FLOATING).unwrap();
    let q = Package::from_bytes(c.bytes.clone()).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.ends_with(".emf")).map(String::from).collect();
    assert_eq!(names.len(), 2);
    let mut f = render::Fonts::default();
    for n in names {
        let b = part(&c.bytes, &n);
        assert_eq!(u32::from_le_bytes(b[48..52].try_into().unwrap()) as usize, b.len(), "{n} is not whole");
        assert!(!render::metafile::read(&b, &mut f, 100., 100.).unwrap().is_empty());
    }
}

/// `tests/fixtures/tables.fodt` saved by LibreOffice: a row whose properties are too long for
/// their page, and a table inside another.
#[test]
fn rows_with_long_properties_and_nested_tables() {
    let (d, warnings) = open(include_bytes!("fixtures/tables.doc"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let tables: Vec<_> = d.sections[0].blocks.iter().filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).collect();
    let texts = |b: &[Block]| paragraphs(b).iter().map(|p| p.text()).collect::<Vec<_>>().join(" ");
    assert_eq!(tables.len(), 2);
    let row: Vec<_> = tables[0].rows[0].cells.iter().map(|c| texts(&c.blocks)).collect();
    assert_eq!(row, (0..8).map(|i| format!("wide {i}")).collect::<Vec<_>>());
    let margin = |k: usize| tables[0].rows[0].cells[k].margin[3];
    assert!((margin(0) - 2.8).abs() < 0.3 && (margin(4) - 14.2).abs() < 0.3, "{} {}", margin(0), margin(4));
    let cell = &tables[1].rows[0].cells[0];
    let inside = cell.blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("the inner table");
    assert_eq!(inside.rows.iter().map(|r| r.cells.len()).collect::<Vec<_>>(), [2, 2]);
    assert_eq!(texts(&cell.blocks), "before a b c d after");
    assert_eq!(texts(&tables[1].rows[0].cells[1].blocks), "right");
}

/// `placed.doc`, made with LibreOffice: four tables with the text around, or not.
#[test]
fn tables_with_a_place_of_their_own() {
    use document::{Place, RelativeTo::*};
    let (d, w) = open(include_bytes!("fixtures/placed.doc"));
    assert!(w.is_empty(), "{w:?}");
    let v: Vec<_> = d.sections[0].blocks.iter().filter_map(|b| if let Block::Table(t) = b { Some((t.rows.len(), t.float.as_deref().copied())) } else { None }).collect();
    assert_eq!(v.iter().map(|t| t.0).collect::<Vec<_>>(), [2, 2, 1, 1]);
    let near = |p: Place, v: f32| matches!(p, Place::Offset(x) if (x - v).abs() < 0.3);
    let a = v[0].1.unwrap();
    assert!(a.h.0 == Margin && a.v.0 == Text && near(a.h.1, -15.3) && near(a.v.1, 10.) && !a.overlap, "{a:?}");
    assert!(a.distance.iter().zip([3., 10., 4., 7.05]).all(|(a, b)| (a - b).abs() < 0.11), "{a:?}");
    let b = v[1].1.unwrap();
    assert!(b.h.0 == Page && b.v.0 == Page && near(b.h.1, 299.7) && near(b.v.1, 250.) && b.overlap, "{b:?}");
    let c = v[2].1.unwrap();
    assert_eq!((c.h, c.v), ((Margin, Place::Aligned(1.)), (Margin, Place::Aligned(1.))));
    assert!(v[3].1.is_none());
}

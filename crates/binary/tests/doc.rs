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
#[test]
fn broken_files() {
    let mut s = 0x2545_F491_4F6C_DD1Du64;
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
    assert!(read_count > 50, "{read_count}");
    assert!(t.elapsed().as_secs() < 60);
}

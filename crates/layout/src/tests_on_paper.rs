//! All that is in a table is on some page, once and where it can be read.
use super::*;
use document::edit::Editor;
use document::{Block, RunContent};

const NS: &str = "xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main'";

fn pages(body: &str, notes: &str) -> Vec<Page> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}<w:sectPr><w:pgSz w:w='12000' w:h='12000'/><w:pgMar w:top='1000' w:right='1000' w:bottom='1000' w:left='1000'/></w:sectPr></w:body></w:document>").into_bytes());
    let mut d = Document::from_package(&mut q).unwrap();
    if !notes.is_empty() {
        let blocks = vec![Block::Paragraph(document::Paragraph { chunks: vec![document::Run { prop: Default::default(), content: RunContent::Text(notes.into()) }], ..Default::default() })];
        d.notes.push(document::Note { mark: "1".into(), blocks, final_: false, id: "1".into() });
        // The first word of the first cell refers to it.
        let Block::Table(t) = &mut d.sections[0].blocks[0] else { panic!() };
        let Block::Paragraph(p) = &mut t.rows[0].cells[0].blocks[0] else { panic!() };
        p.chunks.push(document::Run { prop: Default::default(), content: RunContent::Note(0) });
    }
    layout(&d, &mut Fonts::default())
}
fn para(t: &str) -> String {
    format!("<w:p><w:r><w:t xml:space='preserve'>{t}</w:t></w:r></w:p>")
}
fn table(widths: &[u32], rows: &str) -> String {
    let grid: String = widths.iter().map(|w| format!("<w:gridCol w:w='{w}'/>")).collect();
    format!("<w:tbl><w:tblPr><w:tblLayout w:type='fixed'/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{rows}</w:tbl>")
}
fn row(how: &str, cells: &[String]) -> String {
    let cells: String = cells.iter().map(|c| format!("<w:tc>{c}</w:tc>")).collect();
    format!("<w:tr><w:trPr>{how}</w:trPr>{cells}</w:tr>")
}
/// In which pages a word is, inside the paper.
fn seen(p: &[Page], word: &str) -> Vec<usize> {
    p.iter().enumerate().flat_map(|(i, p)| p.texts.iter().filter(|t| t.shape.text.trim() == word && t.y + t.h <= p.height && t.y >= 0.).map(move |_| i)).collect()
}

#[test]
fn a_row_of_an_exact_height_larger_than_the_page_goes_on_in_the_next() {
    // 1000 points in pages with room for 500.
    let lines: String = (0..60).map(|i| para(&format!("line{i}"))).collect();
    let p = pages(&(para("before") + &table(&[3000], &(row("<w:trHeight w:val='20000' w:hRule='exact'/>", &[lines]) + &row("", &[para("after")])))), "");
    for i in 0..60 {
        assert_eq!(seen(&p, &format!("line{i}")).len(), 1, "line{i}");
    }
    assert!(seen(&p, "line59") > seen(&p, "line0") && seen(&p, "after") >= seen(&p, "line59"));
    // It is still as high as it says: one that fits in a page cuts what does not fit.
    let p = pages(&table(&[3000], &(row("<w:trHeight w:val='400' w:hRule='exact'/>", &[para("in") + &para("out")]) + &row("", &[para("after")]))), "");
    let y = |s: &str| p[0].texts.iter().find(|t| t.shape.text.trim() == s).unwrap().y;
    assert!((y("after") - y("in") - 20.).abs() < 0.5);
}

#[test]
fn the_note_of_a_repeated_heading_is_there_once() {
    let rows: String = (0..80).map(|i| row("", &[para(&format!("row{i}"))])).collect();
    let p = pages(&table(&[3000], &(row("<w:tblHeader/>", &[para("heading")]) + &rows)), "thenote");
    assert!(p.len() > 2, "{}", p.len());
    assert_eq!(seen(&p, "heading"), (0..p.len()).collect::<Vec<_>>());
    assert_eq!(seen(&p, "thenote"), [0]);
}

#[test]
fn turned_text_makes_its_row_as_high_as_it_needs() {
    let words = (0..20).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" ");
    let cell = |way: &str| format!("<w:tcPr><w:textDirection w:val='{way}'/></w:tcPr>{}", para(&words));
    let at_least = |h: &str| pages(&table(&[900, 900, 3000], &(row(h, &[cell("btLr"), cell("tbRl"), para("beside")]) + &row("", &[para("a"), para("b"), para("under")]))), "").remove(0);
    for p in [at_least(""), at_least("<w:trHeight w:val='1000' w:hRule='atLeast'/>")] {
        let turned: Vec<&PageText> = p.texts.iter().filter(|t| t.turn != 0).collect();
        assert!(turned.len() >= 40, "{}", turned.len());
        for t in turned {
            // Each one in its cell of 45 points.
            let left = if t.turn < 0 { 50. } else { 95. };
            assert!(t.x >= left - 0.5 && t.x + t.w <= left + 45.5, "{} {} {}", t.shape.text, t.x, t.w);
        }
    }
}

#[test]
fn a_note_that_does_not_fit_in_a_page_is_seen_from_its_beginning() {
    let mut d = Document { default_tab: 36., ..Default::default() };
    let prop = std::sync::Arc::new(document::PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let run = |content| document::Run { prop: prop.clone(), content };
    // A letter larger than the paper, that cannot be cut in two, before the text of the note.
    let image = document::Paragraph { chunks: vec![run(RunContent::Text("top".into()))], ..Default::default() };
    let tall = document::Paragraph { chunks: vec![document::Run { prop: std::sync::Arc::new(document::PropC { font: "Carlito".into(), size: 900., ..Default::default() }), content: RunContent::Text("i".into()) }], ..Default::default() };
    d.notes.push(document::Note { mark: "1".into(), blocks: vec![Block::Paragraph(tall), Block::Paragraph(image)], final_: false, id: "1".into() });
    let text = document::Paragraph { chunks: vec![run(RunContent::Text("body".into())), run(RunContent::Note(0))], ..Default::default() };
    d.sections.push(document::Section { width: 400., height: 500., margin: [40.; 4], blocks: vec![Block::Paragraph(text)], ..Default::default() });
    let p = layout(&d, &mut Fonts::default());
    let tall: Vec<f32> = p.iter().flat_map(|p| &p.texts).filter(|t| t.h > 500.).map(|t| t.y).collect();
    assert!(!tall.is_empty() && tall.iter().all(|y| *y >= 39.), "{tall:?}");
}

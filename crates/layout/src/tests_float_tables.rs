//! Tables with text around them: where they go and what the text does.
use super::tests::{cell, para, table};
use super::*;
use document::typography::TableFloat;
use document::*;

/// `n` rows with a word each, 100 wide.
fn float(n: usize, h: (RelativeTo, f32), v: (RelativeTo, f32)) -> Block {
    let line = |i: usize| Block::Paragraph(Paragraph { id: 1 + i as u32, ..para(&format!("t{i}")) });
    let rows = (0..n).map(|i| Row { cells: vec![cell(vec![line(i)])], ..Default::default() }).collect();
    let mut t = table(rows);
    t.grid = vec![100.];
    t.float = Some(Box::new(TableFloat { h: (h.0, Place::Offset(h.1)), v: (v.0, Place::Offset(v.1)), distance: [0., 5., 0., 5.], overlap: true }));
    Block::Table(t)
}
fn words(from: usize, n: usize) -> Block {
    Block::Paragraph(para(&(from..from + n).map(|i| format!("w{i} ")).collect::<String>()))
}
fn lay(blocks: Vec<Block>) -> Vec<Page> {
    let d = Document { sections: vec![Section { width: 400., height: 400., margin: [40.; 4], blocks, ..Default::default() }], default_tab: 36., ..Default::default() };
    layout_editable(&d, &mut Fonts::default()).0
}
/// The page and the corner of a word.
fn at(p: &[Page], w: &str) -> (usize, f32, f32) {
    p.iter().enumerate().flat_map(|(i, p)| p.texts.iter().map(move |t| (i, t))).find(|(_, t)| t.shape.text.trim() == w).map(|(i, t)| (i, t.x, t.y)).unwrap_or_else(|| panic!("{w}"))
}
/// Rows of the tables on a page.
fn rows(p: &Page) -> usize {
    p.texts.iter().filter(|t| t.shape.text.starts_with('t')).count()
}
/// No text of the paragraphs is over the table, with its distances.
fn clear(p: &Page) {
    for b in &p.tables {
        let [x, y, w, h] = b.bbox;
        for t in p.texts.iter().filter(|t| t.shape.text.starts_with('w')) {
            assert!(t.x + t.w <= x - 4.9 || t.x >= x + w + 4.9 || t.y + t.h <= y + 0.1 || t.y >= y + h - 0.1, "{} {:?} {:?}", t.shape.text, (t.x, t.y), b.bbox);
        }
    }
}
use RelativeTo::{Margin, Page as Paper, Text};

#[test]
fn against_the_text_the_margin_and_the_page() {
    for (h, v, x, y) in [((Text, 10.), (Text, 0.), 50., None), ((Margin, 60.), (Margin, 80.), 100., Some(120.)), ((Paper, 60.), (Paper, 80.), 60., Some(80.))] {
        let p = lay(vec![words(0, 10), float(3, h, v), words(10, 150)]);
        let b = &p[0].tables[0].bbox;
        assert!((b[0] - x).abs() < 0.1 && (b[1] - y.unwrap_or(at(&p, "w10").2)).abs() < 0.6, "{b:?}");
        clear(&p[0]);
    }
}

/// The text before it on the page is laid out again.
#[test]
fn the_text_before_it_goes_round_it_too() {
    let p = lay(vec![words(0, 80), words(80, 80), float(3, (Margin, 0.), (Margin, 20.)), words(160, 20)]);
    let b = p[0].tables[0].bbox;
    assert!((b[1] - 60.).abs() < 0.1);
    clear(&p[0]);
    assert!(p[0].texts.iter().any(|t| t.shape.text.starts_with('w') && t.x > 140. && (60.0..90.).contains(&t.y)));
    // The same when the page is not the first one, and its first paragraph came whole from the one before.
    let mut v: Vec<Block> = (0..30).map(|i| words(i * 10, 10)).collect();
    v.push(float(2, (Margin, 100.), (Margin, 1.)));
    v.push(words(300, 20));
    let p = lay(v);
    assert_eq!(rows(p.last().unwrap()), 2);
    p.iter().for_each(clear);
}

/// Its rows go on in the next page, and the paragraph it hangs from is beside the last part.
#[test]
fn a_tall_one_is_cut() {
    let p = lay(vec![words(0, 200), float(40, (Margin, 0.), (Text, 0.)), words(200, 30)]);
    let parts: Vec<usize> = p.iter().map(rows).collect();
    assert_eq!((parts.iter().sum::<usize>(), p.len()), (40, 3), "{parts:?}");
    assert!(p.iter().flat_map(|p| &p.tables).all(|t| t.bbox[1] >= 39.9 && t.bbox[1] + t.bbox[3] <= 360.1));
    let (page, x, y) = at(&p, "w200");
    assert!(page == 2 && x > 140. && (y - 40.).abs() < 1.);
    p.iter().for_each(clear);
}

#[test]
fn one_that_does_not_overlap_goes_under_the_other() {
    let pair = |overlap: bool| {
        let mut b = float(2, (Margin, 20.), (Text, 0.));
        let Block::Table(t) = &mut b else { panic!() };
        t.float.as_mut().unwrap().overlap = overlap;
        let p = lay(vec![float(2, (Margin, 0.), (Text, 0.)), b, words(0, 60)]);
        clear(&p[0]);
        p[0].texts.iter().filter(|t| t.shape.text.starts_with('t')).map(|t| t.y).collect::<Vec<_>>()
    };
    let (over, apart) = (pair(true), pair(false));
    assert!((over[0] - over[2]).abs() < 0.1 && (apart[2] - apart[1] - (apart[1] - apart[0])).abs() < 0.1, "{over:?} {apart:?}");
}

#[test]
fn too_wide_for_text_beside_it_and_the_spacing_around() {
    let mut wide = float(2, (Margin, 0.), (Text, 0.));
    let Block::Table(t) = &mut wide else { panic!() };
    t.grid = vec![300.];
    let p = lay(vec![wide, words(0, 10)]);
    let b = p[0].tables.last().unwrap().bbox;
    assert!((at(&p, "w0").2 - b[1] - b[3]).abs() < 0.6);
    // The paragraphs at both sides of it are next to one another.
    let gap = |float: Option<Block>| {
        let of = |from| {
            let Block::Paragraph(mut p) = words(from, 3) else { panic!() };
            (p.prop.before, p.prop.after) = (10., 15.);
            Block::Paragraph(p)
        };
        let p = lay([of(0)].into_iter().chain(float).chain([of(3)]).collect());
        at(&p, "w3").2 - at(&p, "w0").2
    };
    assert_eq!(gap(None), gap(Some(float(1, (Margin, 200.), (Text, 0.)))));
}

#[test]
fn inside_a_cell_and_in_a_header() {
    let mut t = table(vec![Row { cells: vec![cell(vec![words(0, 5), float(3, (Text, 150.), (Text, 0.)), words(5, 5)])], ..Default::default() }]);
    t.grid = vec![300.];
    let p = lay(vec![Block::Table(t), words(10, 5)]);
    // The row is as high as what hangs in it.
    let (first, last) = (at(&p, "t0"), at(&p, "t2"));
    assert!((first.1 - 190.).abs() < 1. && (first.2 - at(&p, "w5").2).abs() < 0.6);
    assert!(at(&p, "w10").2 > last.2 + 5.);
    // In a header, the text of the page goes round it.
    let head = vec![words(0, 2), float(4, (Margin, 0.), (Text, 0.)), words(2, 2)];
    let mut d = Document { sections: vec![Section { width: 400., height: 400., margin: [40.; 4], header_dist: 10., blocks: vec![words(10, 150)], ..Default::default() }], default_tab: 36., ..Default::default() };
    d.sections[0].headers[0] = Some(std::sync::Arc::new(head));
    let p = layout(&d, &mut Fonts::default());
    let (low, w) = (at(&p, "t3"), at(&p, "w10"));
    assert!((low.1 - 40.).abs() < 1. && w.1 > 144. && w.2 < low.2, "{low:?} {w:?}");
}

/// At the foot of the page, under the text, it is whole.
#[test]
fn under_the_text_of_the_page() {
    let p = lay(vec![words(0, 10), float(3, (Margin, 0.), (Paper, 355.)), words(10, 150)]);
    let b = p[0].tables[0].bbox;
    assert!(p[0].tables.len() == 1 && rows(&p[0]) == 3 && b[1] + b[3] <= 400. && b[3] > 40., "{b:?}");
    clear(&p[0]);
}

/// Thousands from one paragraph, or over the same text, do not stop it.
#[test]
fn many_on_a_page_end() {
    let mut v: Vec<Block> = (0..3000).map(|i| float(1, (Margin, (i % 7) as f32 * 30.), (Text, 0.))).collect();
    v.push(words(0, 20));
    let p = lay(v);
    assert_eq!(p.iter().map(rows).sum::<usize>(), 3000);
    assert!(p.iter().any(|p| p.texts.iter().any(|t| t.shape.text.trim() == "w19")));
    // Each one over the text before it.
    let v: Vec<Block> = (0..600).flat_map(|i| [words(i * 3, 3), float(1, (Margin, 0.), (Margin, 5.))]).chain([words(0, 1)]).collect();
    assert_eq!(lay(v).iter().map(rows).sum::<usize>(), 600);
}

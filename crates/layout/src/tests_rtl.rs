//! Right-to-left paragraphs and mixed text.
use super::*;
use document::*;

fn para(t: &str, rtl: bool) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), id: 1, ..Default::default() };
    p.prop.rtl = rtl;
    if !t.is_empty() {
        p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    }
    p
}
fn doc(b: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 300., height: 400., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() }
}
fn build(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
/// The words of the page from left to right on each line, by their place.
fn visual_words(p: &Page) -> Vec<String> {
    let mut v: Vec<&PageText> = p.texts.iter().filter(|t| !t.shape.text.trim().is_empty()).collect();
    v.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    v.iter().map(|t| t.shape.text.to_string()).collect()
}

#[test]
fn hebrew_words_run_right_to_left() {
    let p = build(&doc(vec![Block::Paragraph(para("abc אבג דהו xyz", false))]));
    // Inside a left-to-right paragraph the Hebrew words swap places.
    assert_eq!(visual_words(&p[0]), ["abc", "דהו", "אבג", "xyz"]);
    // The text still reads in logical order.
    assert_eq!(p[0].text().trim(), "abc אבג דהו xyz");
    let t = p[0].texts.iter().find(|t| &*t.shape.text == "אבג").unwrap();
    assert!(t.shape.rtl);
    // Its glyphs go from the last letter to the first.
    assert!(t.shape.glyphs.first().unwrap().byte > t.shape.glyphs.last().unwrap().byte);
}

#[test]
fn rtl_paragraph_starts_on_the_right() {
    let p = build(&doc(vec![Block::Paragraph(para("שלום עולם", true))]));
    let words = visual_words(&p[0]);
    assert_eq!(words, ["עולם", "שלום"]);
    let first = p[0].texts.iter().find(|t| &*t.shape.text == "שלום").unwrap();
    // Aligned to the start: the right margin (page 300 wide, margins 20).
    assert!((first.x + first.w - 280.).abs() < 0.5, "{} {}", first.x, first.w);
    // Numbers stay left to right inside it.
    let p = build(&doc(vec![Block::Paragraph(para("מחיר 123 שקל", true))]));
    assert_eq!(visual_words(&p[0]), ["שקל", "123", "מחיר"]);
    let n = p[0].texts.iter().find(|t| &*t.shape.text == "123").unwrap();
    assert!(!n.shape.rtl);
}

#[test]
fn rtl_indents_and_alignment_are_mirrored() {
    let mut q = para("שלום", true);
    q.prop.left = 30.;
    let p = build(&doc(vec![Block::Paragraph(q.clone())]));
    let t = p[0].texts.iter().find(|t| &*t.shape.text == "שלום").unwrap();
    assert!((t.x + t.w - 250.).abs() < 0.5, "start indent is on the right: {}", t.x + t.w);
    // The end (`Align::Right`) of a right-to-left paragraph is the left.
    q.prop.left = 0.;
    q.prop.align = Align::Right;
    let p = build(&doc(vec![Block::Paragraph(q)]));
    let t = p[0].texts.iter().find(|t| &*t.shape.text == "שלום").unwrap();
    assert!((t.x - 20.).abs() < 0.5, "{}", t.x);
    // An empty right-to-left paragraph puts its cursor on the right.
    let p = build(&doc(vec![Block::Paragraph(para("", true))]));
    assert!((p[0].texts[0].x - 280.).abs() < 0.5, "{}", p[0].texts[0].x);
}

#[test]
fn brackets_are_mirrored_and_lines_reorder_after_breaking() {
    let p = build(&doc(vec![Block::Paragraph(para("שלום (עולם)", true))]));
    let t = p[0].texts.iter().find(|t| t.shape.text.contains('(')).unwrap();
    assert!(t.shape.rtl);
    // A long right-to-left paragraph: every line starts at the right margin and the first
    // words of the text are on the first line.
    let words: String = (0..60).map(|i| format!("מילה{i} ")).collect();
    let p = build(&doc(vec![Block::Paragraph(para(&words, true))]));
    let mut ys: Vec<f32> = p[0].texts.iter().map(|t| t.y).collect();
    ys.dedup();
    assert!(ys.len() > 2);
    for y in &ys {
        let right = p[0].texts.iter().filter(|t| t.y == *y && !t.shape.text.trim().is_empty()).map(|t| t.x + t.w).fold(0f32, f32::max);
        assert!((right - 280.).abs() < 0.5, "{right}");
    }
    // "מילה0" is two atoms: the word, and the number at a higher level on its left.
    let first = p[0].texts.iter().find(|t| t.source.begin == 0).unwrap();
    assert_eq!(&*first.shape.text, "מילה");
    assert!((first.x + first.w - 280.).abs() < 0.5 && first.y < 25.);
    let zero = p[0].texts.iter().find(|t| t.source.begin == "מילה".len() as u32).unwrap();
    assert!((zero.x + zero.w - first.x).abs() < 0.01);
    assert_eq!(p[0].text().split_whitespace().next(), Some("מילה0"));
}

#[test]
fn latin_paragraphs_do_not_change() {
    let p = build(&doc(vec![Block::Paragraph(para("one two three", false))]));
    assert_eq!(visual_words(&p[0]), ["one", "two", "three"]);
    assert!(p[0].texts.iter().all(|t| !t.shape.rtl));
}

#[test]
fn rtl_tables_start_on_the_right() {
    let cell = |t: &str| Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(para(t, true))], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, turn: 0, width: None };
    let row = Row { cells: vec![cell("א"), cell("ב")], rtl: true, ..Default::default() };
    let mut t = match document::Block::Table(Table { grid: vec![100., 100.], rows: vec![row], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None }) {
        Block::Table(t) => t,
        _ => unreachable!(),
    };
    t.rows[0].height = 20.;
    let p = build(&doc(vec![Block::Table(t)]));
    let x = |s: &str| p[0].texts.iter().find(|t| &*t.shape.text == s).unwrap().x;
    // The first cell is on the right, against the right margin.
    assert!(x("א") > x("ב") + 50., "{} {}", x("א"), x("ב"));
    assert!(x("א") > 250.);
}

#[test]
fn right_to_left_section_starts_with_the_right_column() {
    let mut d = doc((0..80).map(|i| Block::Paragraph(para(&format!("line{i}"), false))).collect());
    (d.sections[0].columns, d.sections[0].column_gap, d.sections[0].column_line) = (2, 20., true);
    let first = |d: &Document| {
        let p = build(d);
        let x = |w: &str| p[0].texts.iter().find(|t| &*t.shape.text == w).map(|t| t.x).unwrap();
        let line = p[0].commands.iter().find_map(|c| if let render::Command::Line { x0, .. } = c { Some(*x0) } else { None });
        (x("line0"), line)
    };
    assert_eq!(first(&d), (20., Some(150.)));
    d.sections[0].rtl = true;
    assert_eq!(first(&d), (160., Some(150.)));
}

/// About 300 pages of Arabic take about as long as 300 pages of Latin text.
/// `cargo test --release -p layout three_hundred -- --ignored --nocapture`
#[test]
#[ignore]
fn three_hundred_pages_of_arabic_and_of_latin() {
    let words = |w: &[&str], rtl: bool| {
        let blocks: Vec<Block> = (0..3000)
            .map(|i| {
                let t: Vec<&str> = (0..60).map(|k| w[(i * 7 + k) % w.len()]).collect();
                Block::Paragraph(para(&t.join(" "), rtl))
            })
            .collect();
        let mut d = doc(blocks);
        d.sections[0].width = 595.;
        d.sections[0].height = 842.;
        d
    };
    let arabic = words(&["مرحبا", "بالعالم", "هذا", "نص", "تجريبي", "مع", "أرقام", "2026", "وكلمات", "كثيرة", "(بين", "أقواس)"], true);
    let hebrew = words(&["שלום", "עולם", "זהו", "מסמך", "בדיקה", "עם", "מספרים", "2026", "ומילים", "רבות", "(בין", "סוגריים)"], true);
    let latin = words(&["Hello", "world", "this", "is", "sample", "text", "with", "numbers", "2026", "and", "many", "(words)"], false);
    let mut f = Fonts::default();
    // Fonts and shapes warmed up for both.
    layout(&arabic, &mut f);
    layout(&latin, &mut f);
    layout(&hebrew, &mut f);
    let time = |d: &Document, f: &mut Fonts| {
        let t = std::time::Instant::now();
        let n = layout(d, f).len();
        (n, t.elapsed())
    };
    let (na, ta) = time(&arabic, &mut f);
    let (nl, tl) = time(&latin, &mut f);
    let (nh, th) = time(&hebrew, &mut f);
    println!("arabic: {na} pages in {ta:?}; hebrew: {nh} pages in {th:?}; latin: {nl} pages in {tl:?}");
    assert!(na > 200 && nl > 200);
}

//! Notes numbered page by page, and where they go.
use super::*;
use document::*;

/// `n` paragraphs, one of each three with a footnote whose text starts with its mark.
fn doc(n: usize, rules: impl FnOnce(&mut Document)) -> Document {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let para = |t: String| Paragraph { end: prop.clone(), chunks: vec![Run { prop: prop.clone(), content: RunContent::Text(t) }], ..Default::default() };
    let mut d = Document { default_tab: 36., note_rules: [NoteRules { start: 1, ..Default::default() }, NoteRules { start: 1, ..Default::default() }], ..Default::default() };
    let mut blocks = vec![];
    for i in 0..n {
        let mut p = para(format!("parrafo {i}"));
        if i % 3 == 0 {
            let mark = (d.notes.len() + 1).to_string();
            p.chunks.push(Run { prop: prop.clone(), content: RunContent::Note(d.notes.len()) });
            d.notes.push(Note { blocks: vec![Block::Paragraph(para(format!("{mark}) nota {i}")))], mark, final_: false, id: i.to_string() });
        }
        blocks.push(Block::Paragraph(p));
    }
    d.sections.push(Section { width: 300., height: 260., margin: [20.; 4], blocks, ..Default::default() });
    rules(&mut d);
    d
}
/// The marks seen in the notes of each page.
fn marks(p: &[Page]) -> Vec<Vec<String>> {
    p.iter().map(|p| p.text().lines().filter(|l| l.contains(") nota")).map(|l| l.split(')').next().and_then(|s| s.split_whitespace().last()).unwrap_or("").to_string()).collect()).collect()
}

#[test]
fn each_page_starts_again() {
    let mut f = Fonts::default();
    let d = doc(60, |d| d.note_rules[0] = NoteRules { format: "lowerLetter".into(), start: 1, restart: NoteRestart::Page });
    let (mut p, mut h) = layout_editable(&d, &mut f);
    let m = marks(&p);
    assert!(p.len() > 3 && m.iter().map(Vec::len).sum::<usize>() == 20, "{m:?}");
    for v in &m {
        let want: Vec<String> = (0..v.len()).map(|i| ((b'a' + i as u8) as char).to_string()).collect();
        assert_eq!(*v, want, "{m:?}");
    }
    // In the text too.
    assert!(p[1].text().contains("a") && !p[1].text().contains("k\n"));
    // A change that keeps the notes in their pages does not need everything again.
    assert!(relayout(&d, &mut f, 0, 1, &mut p, &mut h));
    assert_eq!(marks(&p), m);
    // One that moves them does.
    let mut e = d.clone();
    let Block::Paragraph(q) = &mut e.sections[0].blocks[1] else { panic!() };
    q.chunks[0].content = RunContent::Text("largo ".repeat(120));
    assert!(!relayout(&e, &mut f, 0, 1, &mut p, &mut h));
    let v = marks(&layout(&e, &mut f));
    assert!(v.iter().filter(|v| !v.is_empty()).all(|v| v[0] == "a"), "{v:?}");
    // Without it they go on.
    let v = marks(&layout(&doc(60, |_| {}), &mut f));
    assert_eq!(v.concat().last().unwrap(), "20");
}

#[test]
fn right_below_the_text_or_at_the_end() {
    let mut f = Fonts::default();
    let y = |p: &Page| p.texts.iter().find(|t| t.shape.text.contains("nota")).map(|t| t.y);
    let foot = layout(&doc(3, |_| {}), &mut f);
    let below = layout(&doc(3, |d| d.note_place = NotePlace::Beneath), &mut f);
    assert!(y(&foot[0]).unwrap() > 200. && y(&below[0]).unwrap() < 110., "{:?} {:?}", y(&foot[0]), y(&below[0]));
    let end = layout(&doc(60, |d| d.note_place = NotePlace::End), &mut f);
    let all: Vec<usize> = marks(&end).iter().map(Vec::len).collect();
    assert_eq!((all[0], all.iter().sum::<usize>()), (0, 20));
    assert_eq!(marks(&end).concat().last().unwrap(), "20");
}

/// Endnotes after the text, or on a page of their own as LibreOffice lays out its own texts.
#[test]
fn endnotes_apart_start_a_page() {
    for apart in [false, true] {
        let d = doc(1, |d| {
            d.notes[0].final_ = true;
            d.endnotes_apart = apart;
        });
        let p = layout(&d, &mut Fonts::default());
        assert_eq!(p.len(), 1 + apart as usize, "{apart}");
        assert!(p.last().unwrap().text().contains(") nota 0"));
    }
}

/// The lines of the text are numbered, not those of the notes after it.
#[test]
fn notes_after_the_text_have_no_line_numbers() {
    let numbers = |notes: usize| {
        let d = doc(3, |d| {
            d.sections[0].line_numbers = Some(Default::default());
            d.notes.truncate(notes);
            d.notes.iter_mut().for_each(|n| n.final_ = true);
        });
        layout(&d, &mut Fonts::default())[0].commands.iter().filter(|c| matches!(c, render::Command::Text { x, .. } if *x < 20.)).count()
    };
    assert!(numbers(0) > 0);
    assert_eq!(numbers(0), numbers(1));
}

/// The line above them as the document says, or none; and signs before a number that changes.
#[test]
fn line_and_signs() {
    let mut f = Fonts::default();
    let mut lines = |l: Option<NoteLine>| -> Vec<(f32, f32, f32, u32)> { layout(&doc(1, |d| d.note_line = l), &mut f)[0].commands.iter().filter_map(|c| if let render::Command::Line { x0, x1, thickness, color, .. } = c { Some((*x0, *x1, *thickness, *color)) } else { None }).collect() };
    assert_eq!(lines(None), [(20., 164., 0.5, 0)]);
    assert_eq!(lines(Some(NoteLine { width: 0.5, thickness: 2., color: 9, side: 0 })), [(85., 215., 2., 9)]);
    assert_eq!(lines(Some(NoteLine { width: 0.5, thickness: 2., color: 9, side: 1 })), [(150., 280., 2., 9)]);
    assert!(lines(Some(NoteLine::NONE)).is_empty());
    let d = doc(60, |d| {
        d.note_rules[0] = NoteRules { format: "decimal".into(), start: 1, restart: NoteRestart::Page };
        for n in &mut d.notes {
            let Block::Paragraph(p) = &mut n.blocks[0] else { panic!() };
            let RunContent::Text(t) = &mut p.chunks[0].content else { panic!() };
            t.insert(0, '(');
        }
    });
    let p = layout(&d, &mut f);
    assert!(p.len() > 3 && p.iter().filter(|p| p.text().contains(") nota")).all(|p| p.text().contains("(1) nota")), "{}", p[1].text());
}

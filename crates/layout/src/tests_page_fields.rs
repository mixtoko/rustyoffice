//! The number of the page written in the text is that of the page where it is seen, wherever it was
//! when it was laid out.
use super::tests_relayout::{para, shown, Dice};
use super::*;
use document::*;

fn field(instr: &str) -> RunContent {
    RunContent::Field(Arc::new(document::fields::Field { kind: document::fields::parse(instr).unwrap(), cached: "77".into(), case: None }))
}
/// Words with the number of the page, between brackets, after every `every`.
pub(super) fn numbered(id: u32, words: usize, every: usize) -> Paragraph {
    let Block::Paragraph(mut p) = para(id * 583 + 1, 0) else { unreachable!() };
    p.prop = PropP { widow_control: true, ..Default::default() };
    let prop = p.end.clone();
    let mut add = |content| p.chunks.push(Run { prop: prop.clone(), content });
    for i in 0..words {
        add(RunContent::Text("palabra ".into()));
        if i % every == 0 {
            add(RunContent::Text("[".into()));
            add(if i % 2 == 0 { RunContent::PageNum } else { field("PAGE \\* Arabic") });
            add(RunContent::Text("] ".into()));
        }
    }
    p
}
fn block(id: u32, words: usize) -> Block {
    Block::Paragraph(numbered(id, words, 3))
}
fn cell(b: Vec<Block>) -> Cell {
    super::tests::cell(b)
}
fn table(rows: Vec<Vec<Cell>>, grid: Vec<f32>) -> Table {
    let mut t = super::tests::table(rows.into_iter().map(|cells| Row { cells, ..Default::default() }).collect());
    t.grid = grid;
    t
}
fn boxed(id: u32, float: bool) -> RunContent {
    let anchor = float.then(|| Anchor { h: (RelativeTo::Text, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None });
    let drawing = Drawing::Rect { blocks: vec![Block::Paragraph(numbered(id, 1, 1))], background: None, border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: None };
    RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing, width: 80., height: 30., anchor }))
}
const KINDS: usize = 12;
/// What has the numbers: 0 the text, 1 one that stays with the next, 2 one that stays whole, 3 with page
/// breaks inside, 4 cells of many rows, 5 long cells, 6 a heading that is repeated and joined cells,
/// 7 a table in a cell, 8 turned cells, 9 boxes in the text and in cells, 10 notes, 11 frames.
fn doc(kind: usize) -> Document {
    let mut d = Document { default_tab: 36., ..Default::default() };
    let mut dice = Dice(kind as u64 + 3);
    let mut b = vec![block(1, 4)];
    let long = |dice: &mut Dice, i: u32| block(i, 1 + dice.throw(45));
    let mut rows = vec![];
    for i in 2..60 {
        let id = i * 10;
        let mut p = numbered(id, 1 + dice.throw(40), 3);
        let prop = p.end.clone();
        match kind {
            1 if i % 3 == 0 => (p.prop.keep_next, p.chunks) = (true, numbered(id, 2, 1).chunks),
            2 => p.prop.keep_lines = true,
            3 if i % 4 == 0 => p.chunks.insert(5, Run { prop, content: RunContent::PageBreak }),
            4 => rows.push(vec![cell(vec![block(id, 2)]), cell(vec![block(id + 1, 1 + dice.throw(9))])]),
            5 => rows.push(vec![cell(vec![long(&mut dice, id)]), cell(vec![long(&mut dice, id + 1), long(&mut dice, id + 2)])]),
            6 => {
                let mut first = cell(if i % 4 == 0 { vec![long(&mut dice, id)] } else { vec![] });
                first.union = if i % 4 == 0 { UnionV::Start } else { UnionV::Continue };
                rows.push(vec![if i > 3 { first } else { cell(vec![block(id, 1)]) }, cell(vec![block(id + 1, 4)])]);
            }
            7 if i % 3 == 0 => {
                let inner = table((0..4).map(|k| vec![cell(vec![block(id + k, 1 + dice.throw(6))]), cell(vec![block(id + k + 5, 2)])]).collect(), vec![70., 70.]);
                rows.push(vec![cell(vec![block(id + 10, 3), Block::Table(inner), block(id + 11, 5)]), cell(vec![block(id + 12, 2)])]);
            }
            8 => {
                let mut turned = cell(vec![block(id, 2)]);
                turned.turn = 1;
                rows.push(vec![turned, cell(vec![block(id + 1, 1 + dice.throw(9))])]);
            }
            9 => {
                p.chunks.insert(1, Run { prop: prop.clone(), content: boxed(id + 1, i % 2 == 0) });
                let mut q = numbered(id + 2, 6, 2);
                q.chunks.insert(0, Run { prop: prop.clone(), content: boxed(id + 3, i % 3 == 0) });
                rows.push(vec![cell(vec![Block::Paragraph(q)]), cell(vec![long(&mut dice, id + 4)])]);
            }
            10 if i % 2 == 0 => {
                d.notes.push(Note { mark: "1".into(), blocks: vec![block(id + 1, [3, 9, 70][dice.throw(3)])], final_: i % 10 == 0, id: i.to_string() });
                p.chunks.push(Run { prop, content: RunContent::Note(d.notes.len() - 1) });
            }
            11 if i % 4 == 0 => {
                p.chunks = numbered(id, 2, 1).chunks;
                p.prop.frame = Some(Arc::new(typography::Frame { h: (RelativeTo::Margin, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(0.)), width: Some(80.), height: 0., exact: false, distance: [2.; 2], fitting: Wrap::Square }));
            }
            _ => {}
        }
        if rows.is_empty() || kind == 9 {
            b.push(Block::Paragraph(p));
        }
    }
    if !rows.is_empty() {
        let mut t = table(rows, vec![150., 150.]);
        t.rows[0].header = kind == 6;
        b.push(Block::Table(t));
        b.push(block(9000, 30));
    }
    d.sections.push(Section { width: 340., height: 200., margin: [20.; 4], blocks: b, ..Default::default() });
    d
}
/// Every number there is between brackets, with that of the page where it is.
fn numbers(p: &[Page]) -> Vec<(String, usize)> {
    p.iter().enumerate().flat_map(|(i, g)| {
        let t: Vec<&str> = g.texts.iter().map(|t| &*t.shape.text).collect();
        t.windows(2).filter(|w| w[0].ends_with('[') && !w[1].is_empty()).map(|w| (w[1].trim_end_matches(']').to_string(), i + 1)).collect::<Vec<_>>()
    }).collect()
}
fn check(p: &[Page], what: &str) -> usize {
    let v = numbers(p);
    let wrong: Vec<_> = v.iter().filter(|(n, i)| *n != i.to_string()).take(9).collect();
    assert!(wrong.is_empty(), "{what}: {wrong:?} of {}", v.len());
    v.len()
}

#[test]
fn the_number_is_that_of_the_page_where_it_is() {
    for kind in 0..KINDS {
        for columns in [1, 2] {
            let mut d = doc(kind);
            if columns == 2 {
                // As high as each other, with more under them.
                let s = &mut d.sections[0];
                (s.columns, s.column_gap) = (2, 10.);
                let below = Section { columns: 1, start: Start::Continuous, blocks: (0..9).map(|i| block(9100 + i, 30)).collect(), ..s.clone() };
                d.sections.push(below);
            }
            let p = layout(&d, &mut Fonts::default());
            let n = check(&p, &format!("{kind}, {columns} columns"));
            assert!(p.len() > 5 && n > 40, "{kind}: {n} in {}", p.len());
        }
    }
}

/// Changes anywhere give the same as laying out everything.
#[test]
fn typing_beside_the_number_of_the_page() {
    let stop = AtomicBool::new(false);
    for kind in 0..KINDS {
        let mut d = doc(kind);
        let mut f = Fonts::default();
        let mut dice = Dice(kind as u64 + 71);
        let (mut p, mut h) = layout_editable(&d, &mut f);
        h.keep_cells();
        for step in 0..40 {
            let b = dice.throw(d.sections[0].blocks.len());
            match &mut d.sections[0].blocks[b] {
                Block::Paragraph(p) if p.prop.frame.is_none() => {
                    let words = RunContent::Text("más ".repeat(dice.throw(30)));
                    p.chunks[0].content = words;
                }
                Block::Table(t) => {
                    let r = dice.throw(t.rows.len());
                    let c = t.rows[r].cells.last_mut().unwrap();
                    let id = 20_000 + step;
                    *c.blocks.last_mut().unwrap() = block(id, 1 + dice.throw(20));
                }
                _ => continue,
            }
            let more = Some(dice.throw(3)).filter(|_| dice.throw(4) > 0);
            let r = relayout_upto(&d, &mut f, (0, b), 0, more, &mut p, &mut h);
            let (q, g) = layout_editable(&d, &mut f);
            let place = format!("{kind}, step {step}, block {b}: {r:?}");
            check(&q, &place);
            match r {
                Relaid::Whole => assert!(shown(&p) == shown(&q), "{place}"),
                Relaid::Cut => {
                    let n = h.stale().unwrap();
                    assert!(shown(&p)[..n] == shown(&q)[..n], "{place}");
                    let rest = h.pending().layout(&d, &mut f, &stop).unwrap();
                    h.complete(&mut p, rest);
                    assert!(shown(&p) == shown(&q), "the rest of {place}");
                }
                Relaid::No => {
                    (p, h) = (q, g);
                    h.keep_cells();
                }
            }
        }
    }
}

/// From 9 to 10 the number takes more room: the text always ends, and nothing goes out of its line.
#[test]
fn a_wider_number_stays_inside() {
    for first in [8, 98] {
        for kind in [0, 5, 7, 10] {
            for height in 0..12 {
                let mut d = doc(kind);
                d.sections[0].page_num_start = Some(first);
                d.sections[0].height += height as f32 * 3.;
                let p = layout(&d, &mut Fonts::default());
                for (i, g) in p.iter().enumerate() {
                    let right = g.texts.iter().filter(|t| !t.shape.text.trim().is_empty()).map(|t| t.x + t.w).fold(0., f32::max);
                    assert!(right < 321., "{kind}, from {first}, page {i}: {right}");
                }
                let v = numbers(&p);
                assert!(v.iter().all(|(n, i)| *n == (first as usize + i - 1).to_string()), "{kind}, from {first}, {height}");
            }
        }
    }
}

/// In the text, `STYLEREF` shows the heading it is under, and not the first one of its page.
#[test]
fn the_heading_a_field_is_under() {
    let title = |id: u32, t: &str| {
        let mut p = numbered(id, 0, 1);
        (p.prop.outline, p.prop.style) = (Some(0), "heading 1".into());
        p.chunks[0].content = RunContent::Text(t.into());
        Block::Paragraph(p)
    };
    let with = |id| {
        let mut p = numbered(id, if id == 3 { 7 } else { 90 }, 3);
        p.chunks.iter_mut().filter(|c| matches!(c.content, RunContent::PageNum | RunContent::Field(_))).for_each(|c| c.content = field("STYLEREF \"heading 1\""));
        Block::Paragraph(p)
    };
    for in_cell in [false, true] {
        let text = if in_cell { Block::Table(table(vec![vec![cell(vec![with(4)])]], vec![300.])) } else { with(4) };
        let blocks = vec![title(1, "Uno"), with(3), title(2, "Dos"), text, block(5, 9)];
        let d = Document { sections: vec![Section { width: 340., height: 200., margin: [20.; 4], blocks, ..Default::default() }], shows_headings: true, ..Default::default() };
        let v = numbers(&layout(&d, &mut Fonts::default()));
        let said: Vec<_> = v.iter().filter(|x| x.0.parse::<u32>().is_err()).collect();
assert!(said.iter().enumerate().all(|(k, x)| x.0 == if k < 3 { "Uno" } else { "Dos" }) && said.last().unwrap().1 > 1, "{in_cell}: {said:?}");
    }
}

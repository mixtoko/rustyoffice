//! Laying out only up to a few pages after a change, and the rest later, gives the same as
//! laying out everything.
use super::*;
use document::*;

pub(super) fn para(id: u32, words: usize) -> Block {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { id, end: prop.clone(), ..Default::default() };
    p.chunks.push(Run { prop, content: RunContent::Text(format!("{id} {}", "palabra ".repeat(words)).into()) });
    p.prop.keep_next = id % 11 == 0;
    p.prop.page_break_before = id % 53 == 0;
    Block::Paragraph(p)
}
fn footer() -> Option<Arc<Vec<Block>>> {
    let Block::Paragraph(mut p) = para(0, 0) else { unreachable!() };
    let prop = p.end.clone();
    p.chunks = [RunContent::PageNum, RunContent::Text(" de ".into()), RunContent::PageCount].map(|content| Run { prop: prop.clone(), content }).into();
    Some(Arc::new(vec![Block::Paragraph(p)]))
}
/// The page and how many its section has.
fn section_footer() -> Option<Arc<Vec<Block>>> {
    let mut b = footer()?.to_vec();
    let Block::Paragraph(p) = &mut b[0] else { unreachable!() };
    p.chunks[2].content = RunContent::Field(Arc::new(document::fields::Field { kind: document::fields::parse("SECTIONPAGES").unwrap(), cached: "77".into(), case: None }));
    Some(Arc::new(b))
}
pub(super) struct Dice(pub u64);
impl Dice {
    pub fn throw(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}
fn float(i: usize) -> Block {
    use RelativeTo::*;
    let rows = (0..1 + i % 4).map(|k| Row { cells: vec![super::tests::cell(vec![para((1000 + i * 10 + k) as u32 * 12 + 1, 0)])], ..Default::default() }).collect();
    let mut t = super::tests::table(rows);
    t.grid = vec![60.];
    let v = [(Text, 5.), (Margin, 20.), (Text, -15.), (Page, 90.)][i / 9 % 4];
    t.float = Some(Box::new(document::typography::TableFloat { h: (Margin, Place::Offset((i % 5) as f32 * 45.)), v: (v.0, Place::Offset(v.1)), distance: [2.; 4], overlap: i % 2 == 0 }));
    Block::Table(t)
}
/// Kinds: 0 plain, 1 with the number of pages in the footer, 2 with two sections and columns,
/// 3 with the number of pages in the text, 4 with a logo in the header that the text goes round,
/// 5 with tables that have text around them, 6 to 8 as 2, 4 and 5 without pages, 9 with the pages of
/// each section in the footer, 10 with them in the text. In these the last one begins in the middle of a page.
/// 11 to 14 have a title and columns under it that end at the same height, with the text going on below:
/// 11 two of them, 12 three of different widths with a line between them, 13 with tables that have text
/// around them, 14 with pictures, column breaks and the number of the page.
const KINDS: usize = 15;
fn balanced(kind: usize) -> Document {
    let mut d = doc(if kind == 13 { 5 } else { 2 });
    let mut s = std::mem::take(&mut d.sections);
    let base = Section { start: Start::Continuous, blocks: vec![], ..s[0].clone() };
    if kind == 14 {
        let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
        for (i, b) in s[1].blocks.iter_mut().enumerate() {
            let content = match i % 7 {
                2 => super::tests_many_notes::anchored(i),
                4 => RunContent::PageNum,
                5 if i % 3 == 0 => RunContent::ColumnBreak,
                _ => continue,
            };
            let Block::Paragraph(p) = b else { unreachable!() };
            p.chunks.insert(i % 2, Run { prop: prop.clone(), content });
        }
    }
    let title = Section { blocks: (700..712).map(|i| para(i, 1)).collect(), ..base.clone() };
    let mut columns = Section { start: Start::Continuous, columns: 2, column_gap: 10., ..s.remove(1) };
    if kind == 12 {
        (columns.columns, columns.column_line, columns.column_widths) = (3, true, vec![(60., 10.), (90., 10.), (90., 0.)]);
    }
    // Short enough for a page, between others.
    let small = Section { blocks: (800..809).map(|i| para(i, i as usize % 9)).collect(), ..columns.clone() };
    let below = Section { blocks: (900..930).map(|i| para(i, 12)).collect(), ..base };
    d.sections = vec![title, columns, below.clone(), small, below];
    d
}
fn doc(kind: usize) -> Document {
    if kind > 10 {
        return balanced(kind);
    }
    if kind > 8 {
        let mut d = doc(2);
        d.sections[1].start = Start::Page;
        d.sections[1].page_num_start = Some(1);
        d.sections[2].start = Start::Continuous;
        for s in &mut d.sections {
            if kind == 9 {
                s.footers[0] = section_footer();
            } else {
                s.blocks.insert(3, section_footer().unwrap()[0].clone());
            }
        }
        return d;
    }
    if kind > 5 {
        let mut d = doc([2, 4, 5][kind - 6]);
        d.as_web(300.);
        return d;
    }
    let blocks = |a: u32, n: u32| (a..a + n).map(|i| para(i, i as usize * 7 % 45)).collect::<Vec<_>>();
    let mut s = Section { width: 300., height: 200., margin: [20., 20., 40., 20.], blocks: blocks(1, 160), ..Default::default() };
    if kind == 1 {
        s.footers[0] = footer();
    }
    if kind == 3 {
        let f = footer().unwrap();
        s.blocks.insert(3, f[0].clone());
    }
    if kind == 4 {
        let Block::Paragraph(mut p) = para(0, 1) else { unreachable!() };
        let anchor = Anchor { h: (RelativeTo::Text, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
        let o = Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 60., height: 45., anchor: Some(anchor) };
        p.chunks.push(Run { prop: p.end.clone(), content: RunContent::Object(Arc::new(o)) });
        (s.header_dist, s.headers[0]) = (5., Some(Arc::new(vec![Block::Paragraph(p)])));
    }
    if kind == 5 {
        for i in (2..150).step_by(9).rev() {
            s.blocks.insert(i, float(i));
        }
    }
    let mut sections = vec![s];
    if kind == 5 {
        let mut b = blocks(200, 90);
        for i in (4..80).step_by(11).rev() {
            b.insert(i, float(i + 200));
        }
        sections.push(Section { columns: 2, column_gap: 10., blocks: b, ..sections[0].clone() });
        sections.push(Section { blocks: blocks(300, 40), ..sections[0].clone() });
    }
    if kind == 2 {
        sections.push(Section { columns: 2, column_gap: 10., ..Section { blocks: blocks(200, 90), ..sections[0].clone() } });
        sections.push(Section { blocks: blocks(300, 40), ..sections[0].clone() });
    }
    Document { sections, default_tab: 36., ..Default::default() }
}
pub(super) fn shown(p: &[Page]) -> Vec<String> {
    p.iter().map(|p| format!("{p:?}")).collect()
}

#[test]
fn stopping_after_some_pages_and_going_on_is_the_same() {
    let stop = AtomicBool::new(false);
    let mut all = [0; 2];
    for kind in 0..KINDS {
        let mut d = doc(kind);
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&d, &mut f);
        let mut dice = Dice(kind as u64 + 5);
        let (mut id, mut cuts, mut whole, mut back, mut kept) = (1000, 0, 0, 0, 0);
        let (mut sec, mut b) = (0, 20);
        for step in 0..70 {
            // Mostly near the last change, as when typing.
            if dice.throw(6) == 0 {
                sec = dice.throw(d.sections.len());
                b = dice.throw(d.sections[sec].blocks.len());
            }
            let before = d.clone();
            let blocks = &mut d.sections[sec].blocks;
            b = b.min(blocks.len() - 2);
            let was = h.stale();
            let how = match dice.throw(5) {
                0 | 1 => {
                    id += 1;
                    blocks[b] = para(id, dice.throw(40));
                    blocks.insert(b + 1, para(id + 5000, dice.throw(40)));
                    1
                }
                2 | 3 if blocks.len() > 60 => {
                    blocks.remove(b + 1);
                    -1
                }
                _ => {
                    id += 1;
                    blocks[b] = para(id, dice.throw(40));
                    0
                }
            };
            // A layout of the rest that was on its way when something changed further back.
            let earlier = was.filter(|_| how == 0).map(|_| h.pending().layout(&before, &mut f, &stop).unwrap());
            let more = Some(dice.throw(3)).filter(|_| dice.throw(8) > 0);
            let r = relayout_upto(&d, &mut f, (sec, b), how, more, &mut p, &mut h);
            let (q, g) = layout_editable(&d, &mut f);
            let (seen, right) = (shown(&p), shown(&q));
            let place = format!("{kind}, step {step}, section {sec}, block {b}, {how}, {more:?}: {r:?} up to {:?} of {}", h.stale(), q.len());
            match r {
                Relaid::Whole => {
                    whole += 1;
                    back += was.is_some() as usize;
                    assert_eq!(h.stale(), None);
                    assert!(seen == right, "{place}");
                }
                Relaid::Cut => {
                    cuts += 1;
                    let n = h.stale().unwrap();
                    assert!(n > 0 && n <= p.len());
                    // Only the number of pages may be the one from before.
                    if ![1, 3, 9, 10].contains(&kind) || p.len() == q.len() && kind == 1 && h.count == q.len() || kind == 9 && h.sections == g.sections {
                        let other = (0..n).find(|i| seen[*i] != right[*i]);
                        assert!(other.is_none(), "{place}: {other:?}, before {was:?}\n{}\n{}", p[other.unwrap()].text(), q[other.unwrap()].text());
                    }
                    let earlier = earlier.filter(|r| h.apart() && !r.whole());
                    kept += earlier.is_some() as usize;
                    if earlier.is_some() || dice.throw(3) == 0 {
                        let r = earlier.map_or_else(|| h.pending().layout(&d, &mut f, &stop).unwrap(), |r| r);
                        h.complete(&mut p, r);
                        assert_eq!(h.stale(), None);
                        assert!(shown(&p) == right, "the rest of {place}");
                        assert_eq!(h.points.iter().map(|h| h.page_list).collect::<Vec<_>>(), g.points.iter().map(|h| h.page_list).collect::<Vec<_>>());
                        assert!(h.points.iter().zip(&g.points).all(|(a, b)| a.same(b)), "{place}");
                    }
                }
                Relaid::No => (p, h) = (q, g),
            }
        }
        assert!(cuts > 12 && whole + back > 5, "{kind}: {cuts} {whole} {back}");
        all = [all[0] + back, all[1] + kept];
    }
    assert!(all[0] > 3 && all[1] > 1, "{all:?}");
}

#[test]
fn the_first_pages_and_then_the_rest() {
    for kind in 0..KINDS {
        let mut d = doc(kind);
        let mut f = Fonts::default();
        let whole = shown(&layout(&d, &mut f));
        for n in [1, 2, 7, 40, 100] {
            let mut p = layout(&d, &mut f);
            let Some(mut h) = layout_first(&d, &mut f, n, &mut p) else {
                assert!(n >= p.len(), "{kind}, {n} of {}", p.len());
                continue;
            };
            assert!(h.stale().unwrap() >= n.min(p.len() - 1) && shown(&p) == whole, "{kind}, {n}");
            let r = h.pending().layout(&d, &mut f, &AtomicBool::new(false)).unwrap();
            assert!(!r.whole());
            h.complete(&mut p, r);
            assert!(shown(&p) == whole, "{kind}, {n}");
            let g = layout_editable(&d, &mut f).1;
            assert!(h.points.len() == g.points.len() && h.points.iter().zip(&g.points).all(|(a, b)| a.same(b)), "{kind}, {n}");
        }
        // Something is typed before the rest arrives.
        let mut p = layout(&d, &mut f);
        let mut h = layout_first(&d, &mut f, 9, &mut p).unwrap();
        d.sections[0].blocks[9] = para(1000, 30);
        assert_ne!(relayout_upto(&d, &mut f, (0, 9), 0, Some(1), &mut p, &mut h), Relaid::No);
        let r = h.pending().layout(&d, &mut f, &AtomicBool::new(false)).unwrap();
        h.complete(&mut p, r);
        assert!(shown(&p) == shown(&layout(&d, &mut f)), "{kind}");
        assert!(layout_first(&d, &mut f, p.len(), &mut p).is_none());
    }
}

#[test]
fn nothing_is_left_of_a_layout_that_was_stopped() {
    let d = doc(0);
    let (_, h) = layout_editable(&d, &mut Fonts::default());
    assert!(h.pending().layout(&d, &mut Fonts::default(), &AtomicBool::new(true)).is_none());
    assert!(Checkpoints::default().pending().layout(&d, &mut Fonts::default(), &AtomicBool::new(true)).is_none());
}

/// Enter and Backspace take the same however many pages come after.
#[test]
fn a_change_does_not_reach_the_end() {
    let mut d = doc(0);
    d.sections[0].blocks = (1..1500).map(|i| para(i * 53 + 1, 25)).collect();
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    assert!(p.len() > 200);
    d.sections[0].blocks.insert(31, para(2, 21));
    assert_eq!(relayout_upto(&d, &mut f, (0, 30), 1, Some(2), &mut p, &mut h), Relaid::Cut);
    assert!(h.stale().unwrap() < 26, "{:?} of {}", h.stale(), p.len());
    // Going back leads to the pages that were left.
    d.sections[0].blocks.remove(31);
    assert_eq!(relayout_upto(&d, &mut f, (0, 30), -1, Some(2), &mut p, &mut h), Relaid::Whole);
    assert!(shown(&p) == shown(&layout(&d, &mut f)));
}

/// With a letterhead too, what is typed only touches its page.
#[test]
fn a_logo_beside_the_text_does_not_lay_out_everything_again() {
    let mut d = doc(4);
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    assert!(p[1].texts.iter().any(|t| t.x > 75.) && h.points.len() + 2 > p.len(), "{} of {}", h.points.len(), p.len());
    d.sections[0].blocks[40] = para(1000, 3);
    // Either it meets the old pages again, or it stops where it was told to.
    match relayout_upto(&d, &mut f, (0, 40), 0, Some(1), &mut p, &mut h) {
        Relaid::Whole => assert!(shown(&p) == shown(&layout(&d, &mut f))),
        r => assert!(r == Relaid::Cut && h.stale().unwrap() < p.len() / 2, "{:?} of {}", h.stale(), p.len()),
    }
}

/// What is typed in a header or a footer is drawn on every page without laying out their text, as
/// long as they do not take more room; and what is drawn is what laying out everything gives.
#[test]
fn a_header_is_drawn_again_alone() {
    let stop = AtomicBool::new(false);
    let mut stayed = 0;
    for kind in 0..KINDS {
        let mut d = doc(kind);
        let line = |id, words| { let Block::Paragraph(p) = para(id, words) else { unreachable!() }; Block::Paragraph(p) };
        for (i, s) in d.sections.iter_mut().enumerate() {
            (s.header_dist, s.footer_dist) = (4., 6.);
            s.title_page = i == 0;
            if kind != 4 {
                s.headers[0] = Some(Arc::new(vec![line(9000 + i as u32, 1)]));
            }
            s.headers[1] = Some(Arc::new(vec![line(9100 + i as u32, 2)]));
        }
        d.even_and_odd_headers = kind == 0;
        d.sections[0].headers[2] = Some(Arc::new(vec![line(9200, 0)]));
        let mut f = Fonts::default();
        let mut dice = Dice(kind as u64 + 77);
        let (mut p, mut h) = layout_editable(&d, &mut f);
        for step in 0..60 {
            let sec = dice.throw(d.sections.len());
            let (footer, slot) = (dice.throw(3) == 0, dice.throw(3));
            let mut wait = None;
            if dice.throw(3) == 0 {
                // With part of the pages still on their way.
                let b = (20 + dice.throw(15)).min(d.sections[sec].blocks.len() - 1);
                d.sections[sec].blocks[b] = para(3000 + step, dice.throw(40));
                if relayout_upto(&d, &mut f, (sec, b), 0, Some(1), &mut p, &mut h) == Relaid::No {
                    (p, h) = layout_editable(&d, &mut f);
                }
                wait = h.stale().map(|_| h.pending().layout(&d, &mut f, &stop).unwrap());
            }
            let before = d.clone();
            let s = &mut d.sections[sec];
            let Some(z) = (if footer { &mut s.footers } else { &mut s.headers })[slot].as_mut() else {
                if let Some(r) = wait {
                    h.complete(&mut p, r);
                }
                continue;
            };
            let Some(Block::Paragraph(q)) = Arc::make_mut(z).last_mut() else { continue };
            let mut run = q.chunks.last().unwrap().clone();
            run.content = RunContent::Text("more ".repeat([1, 1, 2, 30][dice.throw(4)]).into());
            q.chunks.push(run);
            if q.chunks.len() > 5 {
                q.chunks.truncate(3);
            }
            let whole = layout_editable(&d, &mut f);
            let room = |d: &Document, f: &mut Fonts| layout_editable(d, f).0.iter().map(|p| p.texts.iter().filter(|t| t.source.p < 9000 && t.source.p > 0).map(|t| t.y.to_bits()).collect::<Vec<_>>()).collect::<Vec<_>>();
            if !heads_stay(&d, &mut f, &mut h) {
                (p, h) = whole;
                continue;
            }
            stayed += 1;
            if wait.is_none() {
                assert!(room(&before, &mut f) == room(&d, &mut f), "{kind}, step {step}");
            }
            if let Some(r) = wait {
                h.complete(&mut p, r);
            }
            // In two times, as when it is done between other things.
            let half = p.len() / 2;
            redo_heads(&d, &mut f, &mut p[half..], &mut h);
            redo_heads(&d, &mut f, &mut p[..half], &mut h);
            let (seen, right) = (shown(&p), shown(&whole.0));
            let other = (0..right.len()).find(|i| seen.get(*i) != Some(&right[*i]));
            assert!(other.is_none() && seen.len() == right.len(), "{kind}, step {step}, section {sec} {footer} {slot}: page {other:?}");
            assert!(h.points.iter().zip(&whole.1.points).all(|(a, b)| a.same(b)));
        }
    }
    assert!(stayed > 60, "{stayed}");
}

/// Kinds of table: 0 plain, 1 with a heading that is repeated, 2 with cells of several rows, 3 with
/// long cells that are split, 4 with rows that stay together, 5 with a table in some cells, 6 in two
/// columns, 7 with the number of the page in some cells, 8 in two columns that end at the same height.
fn long_table(kind: usize, dice: &mut Dice) -> Table {
    let mut left = 0;
    let rows = (0..150usize).map(|r| {
        let mut cells: Vec<Cell> = (0..3).map(|c| super::tests::cell(vec![para((1000 + r * 10 + c) as u32 * 3 + 1, dice.throw(if kind == 3 { 25 } else { 4 }))])).collect();
        for c in &mut cells {
            c.borders = [Some(Side { thickness: 0.5, color: 0, style: BorderStyle::Simple, space: 0. }); 4];
            c.margin = [1., 2., 1., 2.];
            let Block::Paragraph(p) = &mut c.blocks[0] else { unreachable!() };
            (p.prop.page_break_before, p.prop.keep_next) = (false, kind == 4 && r % 7 < 3);
        }
        if kind == 2 {
            cells[0].union = if left > 0 { UnionV::Continue } else { UnionV::Start };
            left = if left > 0 { left - 1 } else { dice.throw(5) };
            if r % 9 == 0 {
                cells[0].blocks.push(para(9000 + r as u32, 30));
            }
        }
        if kind == 5 && r % 6 == 0 {
            let inner = (0..4).map(|k| Row { cells: vec![super::tests::cell(vec![para(20_000 + (r * 10 + k) as u32, 9)])], ..Default::default() }).collect();
            cells[1].blocks.insert(0, Block::Table(super::tests::table(inner)));
        }
        if kind == 7 && r % 40 == 5 {
            let Block::Paragraph(p) = &mut cells[2].blocks[0] else { unreachable!() };
            p.chunks[0].content = RunContent::PageNum;
        }
        Row { texts: cells.iter().map(|_| TextStamp::default()).collect(), cells, header: kind == 1 && r < 2, ..Default::default() }
    });
    let mut t = super::tests::table(rows.collect());
    t.grid = vec![if matches!(kind, 6 | 8) { 38. } else { 80. }; 3];
    t
}

/// What is typed in a long table is laid out from its page until the rows fall where they were, and
/// gives the same as laying out everything.
#[test]
fn a_change_in_a_table_of_many_pages() {
    let stop = AtomicBool::new(false);
    for kind in 0..9 {
        let mut dice = Dice(kind as u64 + 31);
        let mut d = doc(0);
        d.sections[0].blocks.truncate(30);
        d.sections[0].blocks.insert(12, Block::Table(long_table(kind, &mut dice)));
        if matches!(kind, 6 | 8) {
            d.sections[0].columns = 2;
        }
        if kind == 8 {
            d.sections.push(Section { start: Start::Continuous, columns: 1, blocks: vec![para(800, 9), para(801, 2)], ..d.sections[0].clone() });
        }
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&d, &mut f);
        h.keep_cells();
        let inside = h.points.iter().filter(|h| h.at(0, 12)).count();
        assert!(if kind == 7 { inside < 2 } else { inside > 3 }, "{kind}: {inside} of {}", p.len());
        let (mut counts, mut r, mut id) = ([0; 3], 60, 50_000);
        for step in 0..60 {
            let mut at = 12;
            let before = d.clone();
            let was = h.stale();
            let what = dice.throw(12);
            if what == 0 {
                // Above or under the table.
                at = [10, 11, 13, 15][dice.throw(4)];
                d.sections[0].blocks[at] = para(id, dice.throw(30));
            } else {
                if dice.throw(5) == 0 {
                    r = dice.throw(150);
                }
                let Block::Table(t) = &mut d.sections[0].blocks[12] else { unreachable!() };
                let row = &mut t.rows[r];
                let c = 1 + dice.throw(2);
                let Block::Paragraph(old) = row.cells[c].blocks.last().unwrap().clone() else { unreachable!() };
                let Block::Paragraph(mut q) = para(id, dice.throw(if what < 3 { 30 } else { 3 })) else { unreachable!() };
                (q.prop.page_break_before, q.prop.keep_next) = (false, old.prop.keep_next && what != 4);
                *row.cells[c].blocks.last_mut().unwrap() = Block::Paragraph(q);
                row.texts[c] = TextStamp::default();
                if what == 5 {
                    row.cells[c].background = Some(0xDDEEFF);
                }
            }
            id += 1;
            let earlier = was.map(|_| h.pending().layout(&before, &mut f, &stop).unwrap());
            let more = Some(dice.throw(3)).filter(|_| dice.throw(6) > 0);
            let r = relayout_upto(&d, &mut f, (0, at), 0, more, &mut p, &mut h);
            let (q, g) = layout_editable(&d, &mut f);
            let place = format!("{kind}, step {step}, row {r:?}, block {at}, {more:?}: {r:?} up to {:?} of {}", h.stale(), q.len());
            let (seen, right) = (shown(&p), shown(&q));
            match r {
                Relaid::Whole => {
                    counts[0] += 1;
                    let other = (0..right.len()).find(|i| seen.get(*i) != Some(&right[*i]));
                    assert!(other.is_none(), "{place}: {other:?}\n{}\n{}", p[other.unwrap()].text(), q[other.unwrap()].text());
                }
                Relaid::Cut => {
                    counts[1] += 1;
                    let n = h.stale().unwrap();
                    let other = (0..n).find(|i| seen[*i] != right[*i]);
                    assert!(other.is_none(), "{place}: {other:?}");
                    if h.apart() && dice.throw(2) == 0 {
                        h.complete(&mut p, earlier.unwrap());
                        assert!(shown(&p) == right, "the rest of before {place}");
                    } else if dice.throw(3) == 0 {
                        let rest = h.pending().layout(&d, &mut f, &stop).unwrap();
                        assert!(kind == 7 || !rest.whole());
                        h.complete(&mut p, rest);
                        assert!(shown(&p) == right, "the rest of {place}");
                    }
                }
                Relaid::No => {
                    counts[2] += 1;
                    (p, h) = (q, g);
                    h.keep_cells();
                    continue;
                }
            }
            if h.stale().is_none() {
                assert_eq!(h.points.len(), g.points.len(), "{place}");
                assert!(h.points.iter().zip(&g.points).all(|(a, b)| a.same(b)), "{place}");
            }
            // A look at any page gives nearly what there is.
            let from = dice.throw(q.len());
            let (n, look) = preview(&d, &mut f, from, 1, &h).unwrap();
            if kind != 7 && h.stale().is_none() {
                assert!(n == from && look[0].texts.len() == q[from].texts.len(), "{place}: page {from}");
            }
        }
        assert!(kind == 7 || counts[0] > 10 && counts[1] > 3 && counts[2] < 12, "{kind}: {counts:?}");
    }
}

/// A letter in a cell measures the rows of a few pages, however many the table has.
#[test]
fn a_letter_in_a_long_table_only_measures_its_pages() {
    let measured = |f: &mut dyn FnMut()| {
        crate::table::MEASURED.set(0);
        f();
        crate::table::MEASURED.get()
    };
    let mut d = doc(0);
    let mut t = long_table(0, &mut Dice(3));
    // The same heights with other words, and 1500 rows.
    t.rows = (0..10).flat_map(|k| t.rows.iter().cloned().map(move |mut r| { r.height = 20.; r.cells.truncate(3 - k % 2); r })).collect();
    t.rows.iter_mut().for_each(|r| r.texts = r.cells.iter().map(|_| TextStamp::default()).collect());
    d.sections[0].blocks = vec![para(1, 3), Block::Table(t), para(2, 3)];
    let mut f = Fonts::default();
    let (mut p, mut h) = (vec![], Checkpoints::default());
    let all = measured(&mut || (p, h) = layout_editable(&d, &mut f));
    assert_eq!(all, 1500);
    h.keep_cells();
    for (row, words, relaid) in [(700, 1, Relaid::Whole), (700, 2, Relaid::Whole), (2, 1, Relaid::Whole), (1400, 1, Relaid::Whole), (800, 60, Relaid::Cut)] {
        let Block::Table(t) = &mut d.sections[0].blocks[1] else { unreachable!() };
        t.rows[row].cells[1].blocks[0] = para(70_001, words);
        t.rows[row].texts[1] = TextStamp::default();
        let mut r = Relaid::No;
        let n = measured(&mut || r = relayout_upto(&d, &mut f, (0, 1), 0, Some(2), &mut p, &mut h));
        assert_eq!(r, relaid, "row {row}");
        assert!(n < 250, "row {row}: {n}");
    }
    // The rest, only from there.
    let n = measured(&mut || {
        let r = h.pending().layout(&d, &mut Fonts::default(), &AtomicBool::new(false)).unwrap();
        h.complete(&mut p, r);
    });
    assert!((600..800).contains(&n), "{n}");
    assert!(shown(&p) == shown(&layout(&d, &mut f)));
    // And what is written under it does not measure it.
    d.sections[0].blocks[2] = para(3, 4);
    let n = measured(&mut || assert_eq!(relayout_upto(&d, &mut f, (0, 2), 0, Some(2), &mut p, &mut h), Relaid::Whole));
    assert!(n < 250, "{n}");
}

/// Three sections of 3, 12 and 2 pages: the first page of each one is different, and the second one
/// counts from 1 again.
#[test]
fn each_section_says_how_many_pages_it_has() {
    let pages = |a: u32, n: u32| (a..a + n).map(|i| { let Block::Paragraph(mut p) = para(i, 2) else { unreachable!() }; p.prop.page_break_before = i > a; Block::Paragraph(p) }).collect::<Vec<_>>();
    let mut d = Document { default_tab: 36., ..Default::default() };
    for (i, n) in [3, 12, 2].into_iter().enumerate() {
        let first = Some(Arc::new(vec![{ let Block::Paragraph(mut p) = section_footer().unwrap()[0].clone() else { unreachable!() }; p.chunks.remove(0); p.chunks.remove(0); Block::Paragraph(p) }]));
        d.sections.push(Section { start: Start::Page, width: 300., height: 200., margin: [40., 20., 40., 20.], header_dist: 4., title_page: true, headers: [section_footer(), first, None], page_num_start: Some(1).filter(|_| i == 1), blocks: pages(i as u32 * 100 + 1, n), ..Default::default() });
    }
    let head = |g: &Page| g.texts.iter().filter(|t| t.source.p == 0 || t.source.p > 5000).map(|t| t.shape.text.to_string()).collect::<String>();
    let p = layout(&d, &mut Fonts::default());
    let seen: Vec<String> = p.iter().map(head).collect();
    let own = |n: usize| (2..=n).map(move |i| (i, n));
    let mut right = vec!["3".to_string()];
    right.extend(own(3).map(|(i, n)| format!("{i} de {n}")));
    right.push("12".into());
    right.extend(own(12).map(|(i, n)| format!("{i} de {n}")));
    right.extend(["2".into(), "14 de 2".into()]);
    assert_eq!(seen, right);
    assert_eq!(section_pages(&d, &p), [3, 12, 2]);
}

/// A page with the end of a section and the beginning of the next one is of both.
#[test]
fn a_shared_page_counts_for_each_section() {
    let mut d = doc(0);
    let all = std::mem::take(&mut d.sections[0].blocks);
    let plain = |b: Block| { let Block::Paragraph(p) = b else { unreachable!() }; Block::Paragraph(Paragraph { prop: PropP::default(), ..p }) };
    let said = |i| vec![plain(section_footer().unwrap()[0].clone()), plain(para(i, 1))];
    d.sections[0].blocks = said(1);
    let base = d.sections[0].clone();
    let next = |start, blocks: Vec<Block>| Section { start, blocks, ..base.clone() };
    d.sections.push(next(Start::Continuous, said(11)));
    d.sections.push(next(Start::Continuous, said(21).into_iter().chain(all[..60].iter().cloned()).collect()));
    d.sections.push(next(Start::Page, said(31)));
    let p = layout(&d, &mut Fonts::default());
    let n = p.len() - 1;
    assert!(n > 2);
    assert_eq!(section_pages(&d, &p), [1, 1, n as u32, 1]);
    let said: Vec<String> = p.iter().flat_map(|g| g.text().lines().filter(|l| l.contains(" de ")).map(|l| l.trim().to_string()).collect::<Vec<_>>()).collect();
    assert_eq!(said, ["1 de 1".to_string(), "1 de 1".into(), format!("1 de {n}"), format!("{} de 1", n + 1)]);
}

/// Going from 9 pages to 10 makes the number wider, which may take a word to another page: it is always the
/// same that is seen, and typing with no change in the number does not lay out everything.
#[test]
fn a_wider_count_settles_and_typing_stays_cheap() {
    let mut d = doc(10);
    d.sections[1].blocks.truncate(40);
    d.sections[1].height = 480.;
    d.sections[1].columns = 1;
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    let (mut again, mut cheap) = (0, 0);
    let mut counts = std::collections::HashSet::new();
    for i in 0..90 {
        d.sections[1].blocks.push(para(1000 + i, 4));
        let at = d.sections[1].blocks.len() - 2;
        if relayout_upto(&d, &mut f, (1, at), 1, None, &mut p, &mut h) == Relaid::No {
            (p, h) = layout_editable(&d, &mut f);
            again += 1;
        } else {
            cheap += 1;
        }
        let now = section_pages(&d, &p);
        assert!(shown(&p) == shown(&layout(&d, &mut f)), "{i}");
        let text = p.iter().map(|g| g.text()).collect::<Vec<_>>().join("\n");
        assert!(now.iter().all(|n| text.contains(&format!(" de {n}"))), "{i}: {now:?}");
        counts.insert(now[1]);
    }
    assert!(counts.contains(&9) && counts.contains(&10), "{counts:?}");
    assert!(again <= counts.len() * 2 && cheap > 40, "{again} {cheap} {counts:?}");
}

/// In columns that end at the same height too, what is typed only touches its pages: at the beginning,
/// under a title, in the middle and at the end, where they are made even again.
#[test]
fn typing_in_balanced_columns_does_not_lay_out_everything() {
    for columns in [2, 3] {
        let mut d = doc(11);
        d.sections.truncate(3);
        d.sections[1].columns = columns;
        d.sections[1].blocks = (0..700).map(|i| para(i * 53 + 1, 5 + i as usize % 25)).collect();
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&d, &mut f);
        assert!(p.len() > 60 && h.points.len() + 9 > p.len(), "{} of {}", h.points.len(), p.len());
        for b in [0, 3, 350, 690, 699] {
            for words in 0..4 {
                d.sections[1].blocks[b] = para(b as u32 * 53 + 1, 5 + b % 25 + words);
                let before = pages::PLACED.get();
                let r = relayout_upto(&d, &mut f, (1, b), 0, Some(2), &mut p, &mut h);
                let placed = pages::PLACED.get() - before;
                assert!(r != Relaid::No && placed < if b < 690 { 330 } else { 900 }, "{columns} columns, block {b}: {r:?}, {placed}");
            }
            let (seen, right) = (shown(&p), shown(&layout(&d, &mut f)));
            assert!(seen[..h.stale().unwrap_or(p.len())] == right[..h.stale().unwrap_or(right.len())], "{columns} columns, block {b}");
        }
    }
}

/// The page of the columns that are made even says its own number, and not that of one that was
/// only tried.
#[test]
fn the_number_of_the_page_in_balanced_columns() {
    let mut d = doc(11);
    d.sections.truncate(3);
    d.sections[1].blocks = (0..40).map(|i| { let mut b = para(i * 53 + 1, 6); let Block::Paragraph(p) = &mut b else { unreachable!() }; p.chunks[0].content = RunContent::PageNum; b }).collect();
    d.sections[2].blocks = vec![para(5000, 9)];
    let p = layout(&d, &mut Fonts::default());
    assert!(p.len() > 1);
    for (i, g) in p.iter().enumerate() {
        // The first one was looked at on the page before.
        let said: Vec<&str> = g.texts.iter().skip(1).filter(|t| t.source.p % 53 == 1 && t.source.p < 40 * 53).map(|t| &*t.shape.text).collect();
        assert!(said.iter().all(|t| *t == (i + 1).to_string()), "page {}: {said:?}", i + 1);
    }
}

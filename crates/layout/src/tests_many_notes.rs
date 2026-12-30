//! Changes in a text with many notes, and with pictures beside it: laying out from the closest page
//! gives the same as laying out everything, and what is laid out does not grow with the document.
use super::tests_relayout::{para, shown, Dice};
use super::*;
use document::*;

pub(super) fn anchored(i: usize) -> RunContent {
    let anchor = Anchor {
        h: (RelativeTo::Text, Place::Offset([0., 150., 90.][i % 3])),
        v: (RelativeTo::Text, Place::Offset((i % 4) as f32 * 6.)),
        fitting: [Wrap::Square, Wrap::Square, Wrap::TopAndBottom, Wrap::Nothing][i % 4],
        side: WrapSide::Both,
        behind: i % 8 == 3,
        depth: i as u32 % 5,
        distance: [0.; 4],
        contour: None,
    };
    let o = Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 50., height: 25., anchor: Some(anchor) };
    RunContent::Object(Arc::new(o))
}
/// A paragraph with its note, or its picture.
fn with(id: u32, words: usize, content: Option<RunContent>) -> Block {
    let Block::Paragraph(mut p) = para(id, words) else { unreachable!() };
    if let Some(content) = content {
        let run = Run { prop: p.end.clone(), content };
        p.chunks.insert(id as usize % 2, run);
    }
    Block::Paragraph(p)
}
fn note(id: u32, words: usize, final_: bool) -> Note {
    let blocks = (0..1 + id % 7 / 5).map(|k| para((id * 10 + k) * 583 + 1, words)).collect();
    Note { mark: String::new(), blocks, final_, id: id.to_string() }
}
/// The marks, and the notes in the order of the text.
fn number_all(d: &mut Document) {
    let mut n = [0; 2];
    for x in &mut d.notes {
        n[x.final_ as usize] += 1;
        x.mark = number(n[x.final_ as usize], if x.final_ { "lowerRoman" } else { "decimal" });
        let Block::Paragraph(p) = &mut x.blocks[0] else { continue };
        p.chunks[0].content = RunContent::Text(format!("{}) note ", x.mark));
    }
}
fn notes_in(b: &Block) -> Vec<usize> {
    let mut v = vec![];
    document::paragraphs(std::slice::from_ref(b), &mut |p| v.extend(p.chunks.iter().filter_map(|c| if let RunContent::Note(i) = c.content { Some(i) } else { None })));
    v
}
fn shift(d: &mut Document, from: usize, by: isize) {
    for b in d.sections.iter_mut().flat_map(|s| &mut s.blocks) {
        let Block::Paragraph(p) = b else { continue };
        for c in &mut p.chunks {
            if let RunContent::Note(i) = &mut c.content {
                *i = if *i >= from { i.saturating_add_signed(by) } else { *i };
            }
        }
    }
}
const KINDS: usize = 11;
/// Kinds: 0 footnotes, 1 endnotes, 2 both, 3 footnotes at the end, 4 below the text, 5 pictures beside
/// the text, 6 pictures and footnotes, 7 both in two sections, with the endnotes apart, 8 both without pages,
/// 9 footnotes and 10 both in two columns that end at the same height.
fn doc(kind: usize, n: u32) -> Document {
    let mut d = Document { default_tab: 36., note_rules: [NoteRules { start: 1, ..Default::default() }, NoteRules { start: 1, ..Default::default() }], ..Default::default() };
    let mut blocks = vec![];
    for i in 1..=n {
        let final_ = kind == 1 || matches!(kind, 2 | 7 | 8 | 10) && i % 2 == 0;
        let content = match kind {
            5 => Some(anchored(i as usize)),
            6 if i % 3 == 0 => Some(anchored(i as usize)),
            _ if i % 3 == 0 => None,
            _ => {
                d.notes.push(note(i, i as usize % 9, final_));
                Some(RunContent::Note(d.notes.len() - 1))
            }
        };
        blocks.push(with(i, i as usize * 7 % 30, content));
    }
    let s = Section { width: 300., height: 260., margin: [20., 20., 30., 20.], ..Default::default() };
    if kind > 8 {
        let rest = blocks.split_off(blocks.len() * 3 / 4);
        d.sections.push(Section { blocks, columns: 2, column_gap: 10., ..s.clone() });
        d.sections.push(Section { blocks: rest, start: Start::Continuous, ..s });
    } else if kind == 7 {
        let rest = blocks.split_off(blocks.len() / 2);
        d.sections.push(Section { blocks, ..s.clone() });
        d.sections.push(Section { blocks: rest, start: Start::Continuous, ..s });
        d.endnotes_apart = true;
    } else {
        d.sections.push(Section { blocks, ..s });
    }
    d.note_place = [NotePlace::Foot, NotePlace::Foot, NotePlace::Foot, NotePlace::End, NotePlace::Beneath][if kind < 5 { kind } else { 0 }];
    number_all(&mut d);
    if kind == 8 {
        d.as_web(280.);
    }
    d
}

#[test]
fn changes_among_many_notes_are_the_same_as_everything() {
    let stop = AtomicBool::new(false);
    for kind in 0..KINDS {
        let mut d = doc(kind, 150);
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&d, &mut f);
        assert!(p.len() > 9, "{kind}: {}", p.len());
        let mut dice = Dice(kind as u64 + 31);
        let (mut id, mut whole, mut cuts, mut no) = (1000, 0, 0, 0);
        let (mut sec, mut b) = (0, 20);
        for step in 0..90 {
            if dice.throw(5) == 0 {
                sec = dice.throw(d.sections.len());
                b = dice.throw(d.sections[sec].blocks.len());
            }
            b = b.min(d.sections[sec].blocks.len() - 2);
            id += 1;
            let notes = notes_in(&d.sections[sec].blocks[b]);
            let mut place = (sec, b);
            let mut blocks = 0;
            let what = dice.throw(7);
            match (what, notes.first().copied()) {
                // The text of its note, or a paragraph more in it.
                (0..=2, Some(k)) => {
                    let end = d.goes_at_the_end(&d.notes[k]);
                    let more = what == 2 && end;
                    d.notes[k].blocks[0] = para(id * 583 + 1, dice.throw(30));
                    if end {
                        // One of all their blocks: the footnotes go first.
                        let mine = std::ptr::from_ref(&d.notes[k]);
                        let at: usize = d.notes_at_the_end().take_while(|n| !std::ptr::eq(*n, mine)).map(|n| n.blocks.len()).sum();
                        place = (d.sections.len(), at);
                    }
                    if more {
                        d.notes[k].blocks.insert(1, para((id + 7000) * 583 + 1, dice.throw(9)));
                        blocks = 1;
                    }
                    number_all(&mut d);
                }
                // It goes away with its mark, or there is one more.
                (3, k) if kind != 5 => {
                    let before = |d: &Document| d.sections.iter().enumerate().flat_map(|(s, x)| x.blocks.iter().enumerate().map(move |(i, x)| ((s, i), x))).take_while(|x| x.0 < (sec, b)).map(|x| notes_in(x.1).len()).sum::<usize>();
                    let at = before(&d);
                    let content = if let Some(k) = k {
                        assert_eq!(k, at);
                        d.notes.remove(k);
                        shift(&mut d, k, -1);
                        None
                    } else {
                        shift(&mut d, at, 1);
                        d.notes.insert(at, note(id, 5, kind == 1 || kind != 0 && dice.throw(2) == 0));
                        Some(RunContent::Note(at))
                    };
                    d.sections[sec].blocks[b] = with(id, 20, content);
                    number_all(&mut d);
                    h.renumbered((sec, b));
                }
                (4, _) => {
                    d.sections[sec].blocks.insert(b + 1, para(id, dice.throw(40)));
                    blocks = 1;
                }
                (5, _) if d.sections[sec].blocks.len() > 60 && notes_in(&d.sections[sec].blocks[b + 1]).is_empty() => {
                    d.sections[sec].blocks.remove(b + 1);
                    blocks = -1;
                }
                (_, k) => d.sections[sec].blocks[b] = with(id, dice.throw(40), k.map(RunContent::Note).or((kind == 5).then(|| anchored(step)))),
            }
            let more = Some(dice.throw(3)).filter(|_| dice.throw(6) > 0);
            let r = relayout_upto(&d, &mut f, place, blocks, more, &mut p, &mut h);
            let (q, g) = layout_editable(&d, &mut f);
            let right = shown(&q);
            let place = format!("{kind}, step {step}, {what} at {place:?}, {blocks}, {more:?}: {r:?} up to {:?} of {}", h.stale(), q.len());
            match r {
                Relaid::Whole => {
                    whole += 1;
                    assert!(shown(&p) == right, "{place}");
                }
                Relaid::Cut => {
                    cuts += 1;
                    let (n, seen) = (h.stale().unwrap(), shown(&p));
                    let other = (0..n).find(|i| seen[*i] != right[*i]);
                    assert!(n > 0 && other.is_none(), "{place}: {other:?}\n{}\n{}", p[other.unwrap()].text(), q[other.unwrap()].text());
                    if dice.throw(3) == 0 {
                        let r = h.pending().layout(&d, &mut f, &stop).unwrap();
                        assert!(!r.whole(), "{place}");
                        h.complete(&mut p, r);
                        assert!(h.stale().is_none() && shown(&p) == right, "the rest of {place}");
                        assert!(h.points.len() == g.points.len() && h.points.iter().zip(&g.points).all(|(a, b)| a.same(b)), "{place}");
                    }
                }
                Relaid::No => {
                    no += 1;
                    (p, h) = (q, g);
                }
            }
        }
        // Without pages there may be none that begins with a block.
        assert!(whole > 10 && cuts > 10 && no < 12, "{kind}: {whole} {cuts} {no}");
    }
}

/// The page where the notes at the end are typed in, from the closest one and not from the beginning.
#[test]
fn what_is_laid_out_does_not_grow_with_the_notes() {
    let work = |kind: usize, n: u32| {
        let mut d = doc(kind, n);
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&d, &mut f);
        assert!(h.points.len() * 3 > p.len(), "{kind}: {} of {}", h.points.len(), p.len());
        let place = if kind == 1 {
            let k = d.notes.len() / 2;
            d.notes[k].blocks[0] = para(9_000_001, 8);
            number_all(&mut d);
            (1, d.notes[..k].iter().map(|x| x.blocks.len()).sum())
        } else {
            let b = n as usize / 2;
            let k = notes_in(&d.sections[0].blocks[b]).first().map(|k| RunContent::Note(*k)).or((kind == 5).then(|| anchored(7)));
            d.sections[0].blocks[b] = with(9001, 9, k);
            (0, b)
        };
        let before = pages::PLACED.get();
        let r = relayout_upto(&d, &mut f, place, 0, Some(3), &mut p, &mut h);
        assert_ne!(r, Relaid::No, "{kind}");
        pages::PLACED.get() - before
    };
    for kind in [0, 1, 5, 6] {
        let (a, b) = (work(kind, 300), work(kind, 1500));
        assert!(b < 90 && b < a + 60, "{kind}: {a} {b}");
    }
}

/// The change that the editor says, laid out as the window does.
fn apply_change(e: &document::edit::Editor, c: document::edit::Change, more: Option<usize>, f: &mut Fonts, p: &mut Vec<Page>, h: &mut Checkpoints) -> Relaid {
    use document::edit::Change;
    if let Change::Notes(s, b) = c {
        h.renumbered((s, b));
    }
    let (at, blocks) = match c {
        Change::Paragraph(s, b) | Change::Block(s, b) | Change::Notes(s, b) => ((s, b), 0),
        Change::End { block, more, .. } => ((e.doc.sections.len(), block), more),
        Change::Split(s, b) => ((s, b), 1),
        Change::Join(s, b) => ((s, b), -1),
        Change::Nothing => return Relaid::Whole,
        _ => return Relaid::No,
    };
    relayout_upto(&e.doc, f, at, blocks, more, p, h)
}
/// Writing, notes put, taken away, undone, in the text and in the notes: page by page, what is seen
/// is what comes from reading and laying out everything.
#[test]
fn editing_among_notes_is_the_same_as_opening_it_again() {
    use document::edit::{Change, Editor, TextPos};
    let stop = AtomicBool::new(false);
    for place in [NotePlace::Foot, NotePlace::End] {
        let mut e = Editor::blank();
        let mut s = e.start();
        for i in 0..70 {
            let (_, b) = e.write((s, s), &"Some words of the text. ".repeat(1 + i % 6), &[]).unwrap();
            if i % 3 > 0 {
                let n = e.insert_note((b, b), i % 3 == 1 && i % 2 == 0).unwrap().1;
                e.write((n, n), &format!("What it says {i}"), &[]).unwrap();
            }
            s = e.split((b, b)).unwrap().1;
        }
        let mut dice = Dice(7 + place as u64);
        e.doc.note_place = place;
        let mut f = Fonts::default();
        let (mut p, mut h) = layout_editable(&e.doc, &mut f);
        e.take_change();
        let (mut near, mut all, mut kinds) = (0, 0, [0; 3]);
        let mut steps = 0;
        for step in 0..160 {
            let (body, notes) = (e.doc.sections[0].blocks.len(), e.doc.notes.len());
            let at = |b: &Block| if let Block::Paragraph(p) = b { p.id } else { 0 };
            let in_note = dice.throw(3) == 0 && notes > 0;
            let id = if in_note { at(&e.doc.notes[dice.throw(notes)].blocks[0]) } else { at(&e.doc.sections[0].blocks[dice.throw(body)]) };
            let end = e.logical(id).len() as u32;
            let c = TextPos { p: id, i: if in_note { end } else { [0, 3.min(end), end][dice.throw(3)] } };
            let what = dice.throw(7);
            let r = match what {
                0 | 1 => e.write((c, c), "wrote ", &[]),
                2 if !in_note => e.insert_note((c, c), dice.throw(2) == 0),
                3 if steps > 0 => {
                    e.undo(false);
                    Ok((c, c))
                }
                4 => e.split((c, c)),
                5 => {
                    e.undo(true);
                    Ok((c, c))
                }
                _ => e.delete_forward(TextPos { i: end, ..c }, -1, false),
            };
            steps += r.is_ok() as usize;
            let c = e.take_change();
            kinds[0] += matches!(c, Change::Notes(..)) as usize;
            kinds[1] += matches!(c, Change::End { .. }) as usize;
            kinds[2] += (c == Change::All) as usize;
            let more = Some(dice.throw(3)).filter(|_| dice.throw(4) > 0);
            let r = apply_change(&e, c, more, &mut f, &mut p, &mut h);
            let (q, g) = layout_editable(&e.doc, &mut f);
            let right = shown(&q);
            let said = format!("{place:?} {step}: {what} {c:?} {r:?}");
            match r {
                Relaid::Whole => assert!(shown(&p) == right, "{said}"),
                Relaid::Cut => {
                    let n = h.stale().unwrap();
                    assert!(shown(&p)[..n] == right[..n], "{said}");
                    if dice.throw(2) == 0 {
                        let r = h.pending().layout(&e.doc, &mut f, &stop).unwrap();
                        h.complete(&mut p, r);
                        assert!(shown(&p) == right, "the rest of {said}");
                    }
                }
                Relaid::No => (p, h) = (q, g),
            }
            if r == Relaid::No { all += 1 } else { near += 1 }
        }
        assert!(kinds[0] > 15 && kinds[1] > 5 && kinds[2] < 25 && near > 4 * all, "{kinds:?} {near} {all}");
    }
}

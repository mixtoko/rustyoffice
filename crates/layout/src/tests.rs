use super::*;
use document::*;

pub(crate) fn para(t: &str) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), ..Default::default() };
    if !t.is_empty() {
        p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    }
    p
}
fn push_run(p: &mut Paragraph, c: RunContent) {
    let prop = p.end.clone();
    p.chunks.push(Run { prop, content: c });
}
fn doc(b: Vec<Block>) -> Document {
    Document {
        sections: vec![Section { width: 300., height: 200., margin: [20.; 4], blocks: b, ..Default::default() }],
        default_tab: 36.,
        ..Default::default()
    }
}
fn build(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
fn together(p: &[Page]) -> String {
    p.iter().map(|p| p.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}
pub(crate) fn cell(b: Vec<Block>) -> Cell {
    Cell { columns: 1, union: UnionV::No, blocks: b, background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, turn: 0, width: None }
}
pub(crate) fn table(rows: Vec<Row>) -> Table {
    Table { grid: vec![], rows, align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None }
}

#[test]
fn all_text_appears() {
    let t: String = (0..800).map(|i| format!("palabra{i} ")).collect();
    let p = build(&doc(vec![Block::Paragraph(para(&t)), Block::Paragraph(para("fin"))]));
    assert!(p.len() > 3);
    assert_eq!(together(&p), format!("{t}fin"));
    for g in &p {
        assert!(g.texts.iter().all(|t| t.y + t.h <= 180.5 && t.y >= 19.9 && t.x >= 19.9));
    }
}
#[test]
fn long_word_is_split() {
    let t = "x".repeat(3000);
    let p = build(&doc(vec![Block::Paragraph(para(&t))]));
    assert_eq!(p.iter().map(|p| p.text()).collect::<String>().trim(), t);
    assert!(p.iter().flat_map(|p| &p.texts).all(|t| t.x + t.w <= 281.));
}
/// Found by the fuzzer: every line split off a long word shaped the rest of its 4000-byte
/// piece again; in a narrow column a 13 KB DOCX with a megabyte-long word took 8 s.
#[test]
fn megabyte_word_in_a_narrow_column() {
    let t: String = (0..60_000).map(|i| char::from(b'a' + (i % 26) as u8)).collect();
    let mut d = doc(vec![Block::Paragraph(para(&t))]);
    d.sections[0].margin = [20., 20., 20., 240.];
    let time = testdir::CpuTimer::start();
    let p = build(&d);
    let took = time.elapsed();
    assert_eq!(p.iter().map(|p| p.text()).collect::<String>().split_whitespace().collect::<String>(), t);
    assert!(p.iter().flat_map(|p| &p.texts).all(|t| t.x + t.w <= 281.));
    // 0.05 s now, 2.8 s before.
    assert!(took.as_secs_f64() < 1., "{took:?}");
}
#[test]
fn justified_reaches_margin() {
    let mut q = para(&"una frase cualquiera ".repeat(20));
    q.prop.align = Align::Justified;
    let p = build(&doc(vec![Block::Paragraph(q)]));
    let y0 = p[0].texts[0].y;
    let end = p[0].texts.iter().filter(|t| t.y == y0 && &*t.shape.text != " ").map(|t| t.x + t.w).fold(0., f32::max);
    assert!((end - 280.).abs() < 0.1, "{end}");
}
#[test]
fn page_break_and_number() {
    let mut a = para("uno");
    push_run(&mut a, RunContent::PageBreak);
    let mut d = doc(vec![Block::Paragraph(a), Block::Paragraph(para("dos"))]);
    let mut footer = para("Página ");
    push_run(&mut footer, RunContent::PageNum);
    push_run(&mut footer, RunContent::Text(" de ".into()));
    push_run(&mut footer, RunContent::PageCount);
    d.sections[0].footers[0] = Some(Arc::new(vec![Block::Paragraph(footer)]));
    let p = build(&d);
    assert_eq!(p.len(), 2);
    assert!(p[0].text().contains("Página 1 de 2") && p[1].text().contains("Página 2 de 2"));
    assert!(p[1].text().contains("dos"));
}
#[test]
fn total_in_body() {
    let mut a = para("total ");
    push_run(&mut a, RunContent::PageCount);
    push_run(&mut a, RunContent::PageBreak);
    push_run(&mut a, RunContent::Text("b".into()));
    assert!(build(&doc(vec![Block::Paragraph(a)]))[0].text().contains("total 2"));
}
/// It is also known in the cells of a table, and in those of a table inside another.
#[test]
fn total_in_cells() {
    let mut a = para("total ");
    push_run(&mut a, RunContent::PageCount);
    let one = |b: Block| Block::Table(table(vec![Row { cells: vec![cell(vec![b])], ..Default::default() }]));
    let mut last = para("");
    push_run(&mut last, RunContent::PageBreak);
    push_run(&mut last, RunContent::Text("b".into()));
    let t = one(Block::Paragraph(a));
    for t in [t.clone(), one(t)] {
        let p = build(&doc(vec![t, Block::Paragraph(last.clone())]));
        assert!(p.len() == 2 && p[0].text().contains("total 2"), "{}", p[0].text());
    }
}
/// Found by the fuzzer: headers and footers were laid out whole on every page (twice), also
/// what falls far beyond the paper; a small file with a header of many paragraphs or a
/// huge word took minutes. Only what can reach the page is laid out now.
#[test]
fn header_beyond_the_page_is_not_laid_out() {
    let many: Vec<Block> = (0..5000).map(|i| Block::Paragraph(para(&format!("cabecera {i}")))).collect();
    let word = vec![Block::Paragraph(para(&"x".repeat(100_000)))];
    let words: String = (0..20_000).map(|i| format!("w{i} ")).collect();
    let words = vec![Block::Paragraph(para(&words))];
    for story in [many, word, words] {
        let mut d = doc((0..3).map(|i| Block::Paragraph(para(&format!("cuerpo {i}")))).collect());
        let mut b = Paragraph { prop: PropP { page_break_before: true, ..Default::default() }, ..para("otra") };
        push_run(&mut b, RunContent::Text(" página".into()));
        d.sections[0].blocks.push(Block::Paragraph(b));
        d.sections[0].headers[0] = Some(Arc::new(story.clone()));
        d.sections[0].footers[0] = Some(Arc::new(story));
        let p = build(&d);
        // The text has two lines on each page.
        assert_eq!(p.len(), 3);
        assert!(together(&p).contains("cuerpo 2") && together(&p).contains("otra página"));
        for q in &p {
            assert!(q.texts.len() < 1000, "{}", q.texts.len());
            // What is shown of a long paragraph is its beginning, whole.
            let mut n: Vec<u32> = q.text().split_whitespace().filter_map(|w| w.strip_prefix('w')?.parse().ok()).collect();
            n.sort();
            n.dedup();
            assert!(n.iter().enumerate().all(|(i, k)| i as u32 == *k), "{n:?}");
        }
    }
}
/// Found by the fuzzer: a row with more cells than the 1000 columns laid out, without a grid
/// and with cell widths, indexed past the column widths.
#[test]
fn more_cells_than_columns() {
    let c = Cell { width: Some(30.), ..cell(vec![Block::Paragraph(para("x"))]) };
    for before in [0, 500] {
        let row = Row { cells: vec![c.clone(); 1001], before, ..Default::default() };
        let p = build(&doc(vec![Block::Table(table(vec![row]))]));
        assert!(!p.is_empty());
    }
}
#[test]
fn row_taller_than_page() {
    let t: String = (0..400).map(|i| format!("w{i} ")).collect();
    let header = Row { cells: vec![cell(vec![Block::Paragraph(para("CAB"))]), cell(vec![])], header: true, ..Default::default() };
    let f = |cant_split| Row {
        cells: vec![cell(vec![Block::Paragraph(para(&t))]), cell(vec![Block::Paragraph(para("corta"))])],
        cant_split,
        ..Default::default()
    };
    for np in [false, true] {
        let p = build(&doc(vec![Block::Paragraph(para("antes")), Block::Table(table(vec![header.clone(), f(np)])), Block::Paragraph(para("despues"))]));
        assert!(p.len() > 2 && p.len() < 60, "{}", p.len());
        let s = together(&p);
        assert!((0..400).all(|i| s.contains(&format!("w{i} "))) && s.ends_with("despues"));
        assert!(s.matches("CAB").count() >= p.len() - 1);
    }
}
/// A table that stays together goes whole to the next page, and with the paragraph after it.
#[test]
fn table_kept_on_a_page() {
    let line = |t: &str, keep_next| {
        let mut p = para(t);
        p.prop.keep_next = keep_next;
        Block::Paragraph(p)
    };
    // How many rows (and whether the paragraph after them) are on each page.
    let pages = |before: usize, rows: usize, whole: bool, next: bool| -> Vec<(usize, bool)> {
        let mut v: Vec<Block> = (0..before).map(|_| line("antes", false)).collect();
        let row = |i| Row { cells: vec![cell(vec![line("fila", if i + 1 == rows { next } else { whole })])], ..Default::default() };
        v.extend([Block::Table(table((0..rows).map(row).collect())), line("detras", false)]);
        build(&doc(v)).iter().map(|p| (p.texts.iter().filter(|t| &*t.shape.text == "fila").count(), p.texts.iter().any(|t| &*t.shape.text == "detras"))).collect()
    };
    // As many lines as fit a page.
    let n = (1..200).find(|n| pages(*n, 1, false, false).len() > 1).unwrap() - 1;
    assert!(pages(n - 3, 6, false, false)[0].0 > 0);
    assert_eq!(pages(n - 3, 6, true, false), [(0, false), (6, true)]);
    // Only the last row goes with what follows, or all of it does.
    let end = (1..n).rev().map(|k| pages(k, 3, true, false)).find(|p| p[0].0 == 3).unwrap();
    assert_eq!(end, [(3, false), (0, true)]);
    let k = (1..n).rev().find(|k| pages(*k, 3, true, false)[0].0 == 3).unwrap();
    assert_eq!(pages(k, 3, true, true), [(0, false), (3, true)]);
    // One that does not fit a page is cut as always, and nothing is lost.
    let long = pages(5, n * 2, true, true);
    assert!(long[0].0 > 0 && long.iter().map(|p| p.0).sum::<usize>() == n * 2, "{long:?}");
}
/// A heading that begins with a break goes to the next page, and not to the one after it when what
/// it stays with does not fit under the last lines.
#[test]
fn a_heading_with_a_break_leaves_no_empty_page() {
    let doc_with = |lines: usize| {
        let mut head = para("");
        push_run(&mut head, RunContent::PageBreak);
        head.chunks.extend(para("titulo").chunks);
        head.prop.keep_next = true;
        let mut under = para(&"texto ".repeat(20));
        under.prop.keep_lines = true;
        doc((0..lines).map(|_| Block::Paragraph(para("antes"))).chain([Block::Paragraph(head), Block::Paragraph(under)]).collect())
    };
    let full = (1..200).find(|n| build(&doc((0..*n).map(|_| Block::Paragraph(para("antes"))).collect())).len() > 1).unwrap() - 1;
    for lines in 1..full {
        let p = build(&doc_with(lines));
        assert!(p.len() == 2 && p[1].text().trim_start().starts_with("titulo"), "{lines}: {}", p.len());
    }
}
#[test]
fn huge_and_floating_object() {
    let o = |anchor| {
        RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 100., height: 900., anchor, drawing: Drawing::Stub("x".into()) }))
    };
    let mut a = para("");
    push_run(&mut a, o(None));
    assert!(build(&doc(vec![Block::Paragraph(a), Block::Paragraph(para("b"))])).len() == 2);
    for fitting in [Wrap::Square, Wrap::TopAndBottom, Wrap::Nothing] {
        let an = Anchor { h: (RelativeTo::Text, Place::Aligned(1.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
        let mut a = para(&"texto alrededor ".repeat(30));
        push_run(&mut a, o(Some(an)));
        let p = build(&doc(vec![Block::Paragraph(a), Block::Paragraph(para("fin"))]));
        assert!(p.len() < 10 && together(&p).ends_with("fin"));
        if fitting == Wrap::Square {
            assert!(p[0].texts.iter().all(|t| t.x + t.w <= 181.), "el texto se aparta");
        }
    }
}
#[test]
fn vertical_merge_across_pages() {
    for (rows, de) in [(6, 0), (40, 0), (3, 1)] {
        let mut v = vec![];
        for i in 0..rows {
            let mut a = cell(if i == de { (0..90).map(|k| Block::Paragraph(para(&format!("u{k}")))).collect() } else { vec![Block::Paragraph(para(""))] });
            a.union = if i < de { UnionV::No } else if i == de { UnionV::Start } else { UnionV::Continue };
            v.push(Row { cells: vec![a, cell(vec![Block::Paragraph(para(&format!("f{i}")))])], ..Default::default() });
        }
        let p = build(&doc(vec![Block::Table(table(v)), Block::Paragraph(para("fin"))]));
        let s = together(&p);
        assert!((0..90).all(|k| s.contains(&format!("u{k}"))) && (0..rows).all(|k| s.contains(&format!("f{k}"))), "{s}");
        for g in &p {
            assert!(g.texts.iter().all(|t| t.y + t.h <= g.height), "nada fuera de la hoja");
        }
    }
}
#[test]
fn floating_does_not_cover_footer() {
    let bbox = |fitting| {
        let an = Anchor { h: (RelativeTo::Text, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(100.)), fitting, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
        let mut a = para("a");
        push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 50., height: 100., anchor: Some(an), drawing: Drawing::Stub("IMG".into()) })));
        let d = doc(vec![Block::Paragraph(a)]);
        let s = &d.sections[0];
        let floor = s.height - s.margin[2];
        let p = build(&d);
        let y = p[0].commands.iter().filter_map(|o| match o {
            Command::Rect { y, h, .. } => Some(y + h),
            _ => None,
        });
        (y.fold(0f32, f32::max), floor)
    };
    let (y, floor) = bbox(Wrap::TopAndBottom);
    assert!(y > 0. && y <= floor + 0.5, "{y} {floor}");
    let (y, floor) = bbox(Wrap::Nothing);
    assert!(y > floor, "sin ajuste se respeta la posición: {y} {floor}");
}
/// The two lines of its paragraph do not fit at the end of the page: the picture goes with them.
#[test]
fn a_picture_goes_with_its_paragraph_to_the_next_page() {
    let an = Anchor { h: (RelativeTo::Margin, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(5.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let picture = |lines: usize, above: usize, keep_lines: bool| {
        let mut a = para(&"ancla ".repeat(7 * lines));
        push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 20., height: 20., anchor: Some(an.clone()), drawing: Drawing::Stub("IMG".into()) })));
        (a.prop.widow_control, a.prop.keep_lines) = (true, keep_lines);
        let mut v: Vec<Block> = (0..above).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
        v.push(Block::Paragraph(a));
        let p = build(&doc(v));
        let with = |f: &dyn Fn(&Page) -> bool| p.iter().position(f).unwrap();
        let (of_text, of_picture) = (with(&|p| p.text().contains("ancla")), with(&|p| !p.objects.is_empty()));
        let y = p[of_text].texts.iter().find(|t| t.shape.text.contains("ancla")).unwrap().y;
        assert_eq!(p.iter().map(|p| p.objects.len()).sum::<usize>(), 1);
        (of_text, of_picture, p[of_picture].objects[0].bbox[1] - y)
    };
    let fits = (1..200).find(|n| build(&doc((0..*n).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect())).len() > 1).unwrap() - 1;
    for (lines, above, keep) in [(4, fits - 1, false), (5, fits - 3, true)] {
        let (text, object, down) = picture(lines, above, keep);
        assert_eq!((text, object), (1, 1), "{lines} {above}");
        assert!((0. ..12.).contains(&down), "{down}");
    }
    assert_eq!(picture(4, 2, true).0, 0);
}
#[test]
fn footnotes() {
    let mut a = para("texto");
    push_run(&mut a, RunContent::Note(0));
    let mut d = doc(vec![Block::Paragraph(a)]);
    d.notes.push(Note { mark: "1".into(), blocks: vec![Block::Paragraph(para("la nota"))], final_: false, id: "1".into() });
    let p = build(&d);
    let t = p[0].texts.iter().find(|t| &*t.shape.text == "nota").unwrap();
    assert!((t.y + t.h - 180.).abs() < 0.5);
    d.notes[0].blocks = (0..60).map(|i| Block::Paragraph(para(&format!("n{i}")))).collect();
    let s = together(&build(&d));
    assert!((0..60).all(|i| s.contains(&format!("n{i}"))));
}
#[test]
fn balanced_columns() {
    let mut d = doc((0..10).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect());
    d.sections[0].columns = 2;
    d.sections[0].column_gap = 20.;
    let mut s = d.sections[0].clone();
    (s.columns, s.start, s.blocks) = (1, Start::Continuous, vec![Block::Paragraph(para("final"))]);
    d.sections.push(s);
    let p = build(&d);
    assert_eq!(p.len(), 1);
    let de = |x: &str| p[0].texts.iter().find(|t| &*t.shape.text == x).unwrap();
    assert!(de("l4").x < 100. && de("l5").x > 100. && de("final").y > de("l4").y);
}
#[test]
fn tab_stops() {
    let mut a = para("a");
    push_run(&mut a, RunContent::Tab);
    push_run(&mut a, RunContent::Text("99".into()));
    a.prop.tabs.push(TabStop { pos: 260., kind: Align::Right, decimal: false, leader: Some('.') });
    let p = build(&doc(vec![Block::Paragraph(a)]));
    let t = p[0].texts.last().unwrap();
    assert!((t.x + t.w - 280.).abs() < 0.1);
    assert!(p[0].commands.iter().any(|o| matches!(o, Command::Text { shape, .. } if shape.text.starts_with("..."))));
}
#[test]
fn impossible_pages() {
    let mut d = doc(vec![Block::Paragraph(para("hola que tal")), Block::Table(table(vec![Row { cells: (0..60).map(|_| cell(vec![Block::Paragraph(para("abc"))])).collect(), ..Default::default() }]))]);
    d.sections[0].width = 36.;
    d.sections[0].height = 36.;
    d.sections[0].margin = [3.; 4];
    d.sections[0].headers[0] = Some(Arc::new((0..50).map(|_| Block::Paragraph(para("cab"))).collect()));
    assert!(build(&d).len() < 200);
}
#[test]
fn relayout_matches_full_layout() {
    let mut v: Vec<Block> = (0..120)
        .map(|i| {
            let mut p = para(&format!("{i} {}", "palabra ".repeat(i % 40)));
            p.prop.keep_next = i % 7 == 0;
            Block::Paragraph(p)
        })
        .collect();
    v.insert(50, Block::Table(table((0..9).map(|_| Row { cells: vec![cell(vec![Block::Paragraph(para("x"))])], ..Default::default() }).collect())));
    let mut d = doc(v);
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    assert!(p.len() > 4);
    let mut fast = 0;
    for b in [0, 3, 30, 49, 51, 70, 119, 120] {
        for n in [1, 9, 60, 2] {
            d.sections[0].blocks[b] = Block::Paragraph(para(&"cambio ".repeat(n)));
            let ok = relayout(&d, &mut f, 0, b, &mut p, &mut h);
            let (q, g) = layout_editable(&d, &mut f);
            if ok {
                fast += 1;
                assert_eq!(format!("{p:?}"), format!("{q:?}"), "bloque {b}, {n}");
            } else {
                (p, h) = (q, g);
            }
        }
    }
    assert!(fast > 10, "{fast}");
}
#[test]
fn relayout_split_matches_full_layout() {
    let v: Vec<Block> = (0..120).map(|i| Block::Paragraph(para(&format!("{i} {}", "palabra ".repeat(i % 40))))).collect();
    let mut d = doc(v);
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    let mut fast = 0;
    for b in [0, 3, 30, 49, 70, 118, 121] {
        // Enter in the middle of block `b`: two halves where there was one.
        d.sections[0].blocks[b] = Block::Paragraph(para("primera mitad"));
        d.sections[0].blocks.insert(b + 1, Block::Paragraph(para(&"segunda ".repeat(b % 30 + 1))));
        let ok = crate::relayout_split(&d, &mut f, 0, b, &mut p, &mut h);
        let (q, g) = layout_editable(&d, &mut f);
        if ok {
            fast += 1;
            assert_eq!(format!("{p:?}"), format!("{q:?}"), "bloque {b}");
        } else {
            (p, h) = (q, g);
        }
    }
    assert!(fast > 3, "{fast}");
}
/// The bar of a change is in the margin of the page also in the cells of a table, those of an inner one too.
#[test]
fn the_bar_of_a_change_in_a_cell_is_in_the_margin() {
    let made = Some(Arc::new(Revision { kind: RevisionKind::Inserted, author: "Eva".into(), date: "".into() }));
    let changed = || {
        let mut p = para("new");
        p.chunks.iter_mut().for_each(|r| Arc::make_mut(&mut r.prop).change = made.clone());
        Block::Paragraph(p)
    };
    let row = |v: Vec<Block>| Row { cells: v.into_iter().map(|b| cell(vec![b])).collect(), ..Default::default() };
    let same = || Block::Paragraph(para("same"));
    let inner = Block::Table(table(vec![row(vec![same(), changed()])]));
    let mut d = doc(vec![Block::Table(table(vec![row(vec![same(), changed(), changed()]), row(vec![same(), same(), inner])])), changed()]);
    d.show_changes = true;
    let p = build(&d);
    let bars: Vec<f32> = p[0].commands.iter().filter_map(|c| if let Command::Line { x0, x1, color: 0x404040, .. } = c { (x0 == x1).then_some(*x0) } else { None }).collect();
    assert_eq!(bars, [10.; 4]);
}
#[test]
fn deleted_rows_and_paragraphs_go_when_changes_are_hidden() {
    let gone = Some(Arc::new(Revision { kind: RevisionKind::Deleted, author: "Eva".into(), date: "".into() }));
    let deleted = |t: &str| {
        let mut p = para(t);
        p.mark_revision = gone.clone();
        p.chunks.iter_mut().for_each(|r| Arc::make_mut(&mut r.prop).change = gone.clone());
        Block::Paragraph(p)
    };
    let row = |b: Block, deleted: bool| Row { cells: vec![cell(vec![b])], deleted, ..Default::default() };
    let t = table(vec![row(Block::Paragraph(para("stays")), false), row(deleted("row"), true)]);
    let mut d = doc(vec![deleted("paragraph"), Block::Table(t), Block::Paragraph(para("end"))]);
    d.show_changes = true;
    let shown = build(&d);
    assert_eq!(together(&shown), "paragraph stays row end");
    d.show_changes = false;
    let hidden = build(&d);
    assert_eq!(together(&hidden), "stays end");
    // They leave no gap either.
    let y = |p: &[Page]| p[0].texts.last().unwrap().y;
    assert!(y(&hidden) < y(&shown) - 20.);
    let mut o = String::new();
    document::export::html_blocks(&d.sections[0].blocks, &mut o);
    assert!(o.contains("stays") && !o.contains("row<") && !o.contains("paragraph<"), "{o}");
}

#[test]
fn relayout_join_matches_full_layout() {
    let v: Vec<Block> = (0..140).map(|i| Block::Paragraph(para(&format!("{i} {}", "palabra ".repeat(i % 40))))).collect();
    let mut d = doc(v);
    let mut f = Fonts::default();
    let (mut p, mut h) = layout_editable(&d, &mut f);
    let mut fast = 0;
    for b in [0, 3, 29, 49, 70, 20, 20, 20, 20, 21, 22, 23, 100, 125] {
        // Backspace at the start of block `b + 1`: one block where there were two.
        d.sections[0].blocks[b] = Block::Paragraph(para(&"unidas ".repeat(b % 30 + 1)));
        d.sections[0].blocks.remove(b + 1);
        let ok = crate::relayout_join(&d, &mut f, 0, b, &mut p, &mut h);
        let (q, g) = layout_editable(&d, &mut f);
        if ok {
            fast += 1;
            assert_eq!(format!("{p:?}"), format!("{q:?}"), "bloque {b}");
        } else {
            (p, h) = (q, g);
        }
    }
    assert!(fast > 5, "{fast}");
}

/// Which sides of the cells no line is drawn on: the same as looking at all the cells of the row
/// and of the one above for each one, which with many cells takes the square of them.
#[test]
fn the_sides_without_a_line() {
    let side = Side { thickness: 1., color: 0, style: BorderStyle::Simple, space: 0. };
    let rows = |columns: usize, n: usize| {
        let ruled = |k: usize| (k * k + k / 3) % 5 == 0;
        let row = |f: usize| {
            let mut k = f * columns * 4;
            let mut left = columns;
            let mut cells = vec![];
            while left > 0 {
                let c = (1 + k % 3).min(left);
                left -= c;
                let borders = [0, 1, 2, 3].map(|s| ruled(k + s).then_some(side));
                cells.push(Cell { columns: c, borders, ..cell(vec![Block::Paragraph(Paragraph { id: 1 + k as u32, ..para("") })]) });
                k += 4;
            }
            Row { cells, ..Default::default() }
        };
        doc(vec![Block::Table(table((0..n).map(row).collect()))])
    };
    let d = rows(9, 7);
    let Block::Table(t) = &d.sections[0].blocks[0] else { unreachable!() };
    let p = build(&d);
    let laid: Vec<&PageCell> = p.iter().flat_map(|p| &p.tables).flat_map(|t| &t.cells).collect();
    assert_eq!(laid.len(), t.rows.iter().map(|f| f.cells.len()).sum::<usize>());
    // Each cell with its place in its row, its box and its borders.
    let mut all = laid.iter();
    let lines: Vec<Vec<([f32; 4], Borders)>> = t.rows.iter().map(|f| f.cells.iter().map(|c| (all.next().unwrap().bbox, c.borders)).collect()).collect();
    let mut all = laid.iter();
    let (mut with, mut without) = (0, 0);
    for (i, f) in lines.iter().enumerate() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        let ruled = |x: f32| f.iter().any(|(b, l)| l[3].is_some() && near(b[0], x) || l[1].is_some() && near(b[0] + b[2], x));
        for (j, (b, l)) in f.iter().enumerate() {
            let over = i > 0 && lines[i - 1].iter().any(|(a, m)| m[2].is_some() && a[0] < b[0] + b[2] - 0.5 && b[0] < a[0] + a[2] - 0.5);
            let bare = [l[0].is_none() && !over, j + 1 == f.len() && !ruled(b[0] + b[2]), i + 1 == lines.len() && l[2].is_none(), !ruled(b[0])];
            assert_eq!(all.next().unwrap().bare, bare, "row {i}, cell {j}");
            bare.iter().for_each(|x| if *x { without += 1 } else { with += 1 });
        }
    }
    assert!(with > 20 && without > 20, "{with} {without}");

    let time = |n: usize| {
        let d = rows(n, 3);
        let t = testdir::CpuTimer::start();
        build(&d);
        t.elapsed().as_secs_f64()
    };
    time(100);
    let (short, long) = (time(3000), time(24_000));
    // 0.006 and 0.05 s now; 0.01 and 0.33 s before.
    assert!(long < short * 20. + 0.08, "{short} {long}");
}
/// The rows under a heading may all be deleted, and not shown.
#[test]
fn a_caption_above_a_table_with_deleted_rows() {
    let mut caption = para("leyenda");
    caption.prop.keep_next = true;
    for (deleted, seen) in [([false, true, true], 1), ([true, false, false], 2), ([true; 3], 0)] {
        let row = |i: usize| Row { cells: vec![cell(vec![Block::Paragraph(para("fila"))])], header: i == 0, deleted: deleted[i], ..Default::default() };
        let mut d = doc(vec![Block::Paragraph(para("antes")), Block::Paragraph(caption.clone()), Block::Table(table((0..3).map(row).collect()))]);
        d.show_changes = false;
        assert_eq!(build(&d)[0].texts.iter().filter(|t| &*t.shape.text == "fila").count(), seen);
    }
}

/// Headings and a caption above a long table do not measure all of it once for each one.
#[test]
fn what_is_above_a_long_table_does_not_measure_it_again() {
    let time = |kept: bool| {
        let row = |i: usize| Row { cells: (0..4).map(|c| cell(vec![Block::Paragraph(para(&format!("fila {i} celda {c}")))])).collect(), header: i == 0, ..Default::default() };
        let mut b = vec![Block::Paragraph(para("antes"))];
        for k in 0..6 {
            let mut p = para(&format!("título {k}"));
            p.prop.keep_next = kept;
            b.push(Block::Paragraph(p));
        }
        b.push(Block::Table(table((0..6000).map(row).collect())));
        let d = doc(b);
        let t = testdir::CpuTimer::start();
        assert!(build(&d).len() > 5);
        t.elapsed().as_secs_f64()
    };
    time(false);
    let (plain, kept) = (time(false), time(true));
    assert!(kept < plain * 1.5 + 0.1, "{plain} {kept}");
}

/// The caption above a table that stays together goes to the next page with it.
#[test]
fn caption_goes_with_the_table_that_moves() {
    let line = |t: &str, keep_next| {
        let mut p = para(t);
        p.prop.keep_next = keep_next;
        Block::Paragraph(p)
    };
    let pages = |before: usize, rows: usize| -> Vec<(bool, usize)> {
        let mut v: Vec<Block> = (0..before).map(|_| line("antes", false)).collect();
        let row = |i| Row { cells: vec![cell(vec![line("fila", i + 1 < rows)])], ..Default::default() };
        v.extend([line("leyenda", true), Block::Table(table((0..rows).map(row).collect()))]);
        build(&doc(v)).iter().map(|p| (p.texts.iter().any(|t| &*t.shape.text == "leyenda"), p.texts.iter().filter(|t| &*t.shape.text == "fila").count())).collect()
    };
    let n = (1..200).find(|n| pages(*n, 1).len() > 1).unwrap();
    for before in n.saturating_sub(12)..n + 2 {
        let v = pages(before, 6);
        assert!(v.contains(&(true, 6)), "{before}: {v:?}");
    }
    // With one as tall as the page, or taller, some of its rows go under the caption.
    for before in [0, 5] {
        for rows in n - 5..n + 5 {
            let v = pages(before, rows);
            assert!(v.iter().any(|p| p.0 && p.1 > 0) && v.iter().map(|p| p.1).sum::<usize>() == rows, "{before} {rows}: {v:?}");
        }
    }
}

/// Everything of an even page goes by its own margins: text, header, table and notes.
#[test]
fn mirrored_margins_turn_the_even_pages() {
    let mut a = para("uno");
    push_run(&mut a, RunContent::PageBreak);
    let mut d = doc(vec![Block::Paragraph(a), Block::Paragraph(para("dos")), Block::Table(table(vec![Row { cells: vec![cell(vec![Block::Paragraph(para("tres"))])], ..Default::default() }]))]);
    d.sections[0].margin = [20., 30., 20., 80.];
    d.sections[0].headers[0] = Some(Arc::new(vec![Block::Paragraph(para("cabecera"))]));
    let left = |p: &Page| p.texts.iter().filter(|t| t.w > 0.).map(|t| t.x).fold(f32::MAX, f32::min);
    let p = build(&d);
    assert_eq!((left(&p[0]), left(&p[1])), (80., 80.));
    d.mirrored = true;
    let p = build(&d);
    assert_eq!((left(&p[0]), left(&p[1])), (80., 30.));
    assert_eq!((p[0].margin, p[1].margin), ([20., 30., 20., 80.], [20., 80., 20., 30.]));
    assert!(p[1].texts.iter().all(|t| t.x < 35.), "{:?}", p[1].texts.iter().map(|t| t.x).collect::<Vec<_>>());
}
/// The header that says the same in all the pages is laid out once; the one with the number, in each.
#[test]
fn only_what_is_the_same_in_all_the_pages_is_laid_out_once() {
    let mut d = doc((0..60).map(|i| Block::Paragraph(para(&format!("texto {i}")))).collect());
    let mut number = para("hoja ");
    push_run(&mut number, RunContent::PageNum);
    let mut left = para("");
    left.chunks = vec![Run { prop: left.end.clone(), content: RunContent::PageNum }].into_iter().collect();
    let inside = table(vec![Row { cells: vec![cell(vec![Block::Paragraph(left)])], ..Default::default() }]);
    let head = |b: Vec<Block>| Some(Arc::new(b));
    d.sections[0].headers[0] = head(vec![Block::Paragraph(para("igual"))]);
    d.sections[0].footers[0] = head(vec![Block::Paragraph(number)]);
    let p = build(&d);
    assert!(p.len() > 3);
    for (i, p) in p.iter().enumerate() {
        let t = p.text();
        assert!(t.contains("igual") && t.contains(&format!("hoja {}", i + 1)), "{i}: {t}");
    }
    // Also when only a cell of it has the number.
    d.sections[0].footers[0] = head(vec![Block::Table(inside)]);
    for (i, p) in build(&d).iter().enumerate() {
        assert!(p.text().split_whitespace().any(|w| w == (i + 1).to_string()), "{i}: {}", p.text());
    }
}
/// Once for each different one, or in each page if it does not depend only on its text.
#[test]
fn how_many_times_a_header_is_laid_out() {
    let head = |b: Paragraph| Some(Arc::new(vec![Block::Paragraph(b)]));
    let long = || {
        let mut d = doc((0..60).map(|i| Block::Paragraph(para(&format!("texto {i}")))).collect());
        d.sections[0].headers[0] = head(para("igual"));
        d
    };
    let laid = |d: &Document| {
        crate::pages::STORIES.set(0);
        let p = build(d);
        assert!(p.len() > 3);
        (p, crate::pages::STORIES.get())
    };
    let shown = |p: &[Page], what: &str| p.iter().map(|p| p.text().contains(what)).collect::<Vec<_>>();
    let all = |v: Vec<bool>| v.into_iter().all(|x| x);
    let (p, n) = laid(&long());
    assert!(all(shown(&p, "igual")));
    assert_eq!(n, 1);
    // The first page with another, and even and odd ones.
    let mut d = long();
    d.sections[0].title_page = true;
    d.sections[0].headers[1] = head(para("portada"));
    let (p, n) = laid(&d);
    assert_eq!((shown(&p, "portada").iter().filter(|x| **x).count(), n), (1, 2));
    assert!(p[0].text().contains("portada") && !p[0].text().contains("igual") && all(shown(&p[1..], "igual")));
    let mut d = long();
    d.even_and_odd_headers = true;
    d.sections[0].headers[2] = head(para("pares"));
    let (p, n) = laid(&d);
    assert_eq!(n, 2);
    assert!(p.iter().enumerate().all(|(i, p)| p.text().contains("pares") == (i % 2 == 1) && p.text().contains("igual") == (i % 2 == 0)));
    // The heading of each page.
    let mut d = long();
    d.shows_headings = true;
    for (i, b) in d.sections[0].blocks.iter_mut().enumerate().filter(|x| x.0 % 5 == 0) {
        let Block::Paragraph(p) = b else { continue };
        *p = para(&format!("capítulo{i}"));
        (p.prop.style, p.prop.outline) = ("Heading1".into(), Some(0));
    }
    let kind = document::fields::parse("STYLEREF 1").unwrap();
    let mut h = para("en ");
    push_run(&mut h, RunContent::Field(Arc::new(document::fields::Field { kind, cached: "nada".into(), case: None })));
    d.sections[0].headers[0] = head(h);
    let (p, n) = laid(&d);
    let said = |p: &Page| p.text().split_whitespace().skip_while(|w| *w != "en").nth(1).unwrap().to_string();
    // The first pages are also closed before the rest, to be seen soon.
    assert!(n >= p.len());
    assert!((1..p.len()).any(|i| said(&p[i]) != said(&p[0])), "{}", said(&p[0]));
    // What is not only its text, a note or a comment, is laid out in each one.
    let mut d = long();
    let mut h = para("con nota");
    push_run(&mut h, RunContent::Note(0));
    d.notes.push(Note { mark: "7".into(), blocks: vec![Block::Paragraph(para("la nota"))], final_: false, id: "1".into() });
    d.sections[0].headers[0] = head(h);
    let (p, n) = laid(&d);
    assert!(n >= p.len() && all(shown(&p, "con nota")));
    let mut d = long();
    let mut h = para("comentado");
    h.chunks[0].prop = Arc::new(PropC { comment: Some("0".into()), ..(*h.end).clone() });
    d.comments = vec![Comment { id: "0".into(), text: "ojo".into(), ..Default::default() }];
    d.sections[0].headers[0] = head(h);
    let (p, n) = laid(&d);
    assert!(n >= p.len() && p.iter().all(|p| p.balloons.len() == 1));
    // Two sections, one wider, with the same header: it goes to the right of each.
    let mut d = long();
    let mut h = para("igual");
    h.prop.align = Align::Right;
    d.sections[0].headers[0] = head(h);
    let mut wide = d.sections[0].clone();
    wide.width = 500.;
    d.sections.push(wide);
    let (p, n) = laid(&d);
    assert_eq!(n, 2);
    for p in &p {
        let t = p.texts.iter().find(|t| &*t.shape.text == "igual").unwrap();
        assert!((t.x + t.w - (p.width - 20.)).abs() < 1., "{} {} {}", t.x, t.w, p.width);
    }
    assert!(p[0].width != p[p.len() - 1].width);
}
/// A page number, the mark of a note or a break that were deleted: struck out, where they were, and
/// nowhere for the cursor. A paragraph with nothing more has its place, as an empty one.
#[test]
fn what_is_deleted_without_being_text_is_struck_out() {
    let gone = Some(Arc::new(Revision { kind: RevisionKind::Deleted, author: "Eva".into(), date: "".into() }));
    let run = |x: RunContent| Run { prop: Arc::new(PropC { change: gone.clone(), size: 12., ..Default::default() }), content: RunContent::Gone(x.into()) };
    let mut p = para("ab");
    p.id = 7;
    let after = p.chunks[0].clone();
    p.chunks.extend([run(RunContent::PageNum), run(RunContent::Text("9".into())), after]);
    let mut alone = para("");
    alone.id = 8;
    alone.chunks = vec![run(RunContent::PageNum)];
    let mut d = doc(vec![Block::Paragraph(p), Block::Paragraph(alone)]);
    d.show_changes = true;
    let shown = build(&d);
    assert_eq!(together(&shown), "ab19ab 1");
    // Not the bars in the margin.
    let lines = |v: &[Page]| v[0].commands.iter().filter(|c| matches!(c, render::Command::Line { x0, x1, .. } if x0 != x1)).count();
    assert_eq!(lines(&shown), 3);
    let own: Vec<_> = shown[0].texts.iter().filter(|t| t.source.p != 0).map(|t| (t.source.p, t.source.begin)).collect();
    assert_eq!(own, [(7, 0), (7, 2), (8, 0)]);
    d.show_changes = false;
    let hidden = build(&d);
    assert_eq!((together(&hidden).as_str(), lines(&hidden)), ("abab", 0));
    assert!(hidden[0].texts.iter().any(|t| t.source.p == 8), "no place for the cursor");
}

//! Details of the layout that Word and LibreOffice share.
use super::*;
use document::*;

fn para(t: &str) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), ..Default::default() };
    p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    p
}
fn push_run(p: &mut Paragraph, c: RunContent) {
    let prop = p.end.clone();
    p.chunks.push(Run { prop, content: c });
}
fn doc(b: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 400., height: 400., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() }
}
fn build(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
fn word<'a>(p: &'a Page, t: &str) -> &'a PageText {
    p.texts.iter().find(|x| &*x.shape.text == t).unwrap()
}

#[test]
fn only_the_larger_space_between_paragraphs_counts() {
    let (mut a, mut b) = (para("uno"), para("dos"));
    a.prop.after = 20.;
    b.prop.before = 12.;
    let mut d = doc(vec![Block::Paragraph(a), Block::Paragraph(b)]);
    let gap = |d: &Document| {
        let p = build(d);
        word(&p[0], "dos").y - word(&p[0], "uno").y - word(&p[0], "uno").h
    };
    assert!((gap(&d) - 20.).abs() < 0.1);
    d.add_spacing = true;
    assert!((gap(&d) - 32.).abs() < 0.1);
}

#[test]
fn justified_line_with_a_line_break_reaches_the_margin() {
    let mut a = para("una línea");
    push_run(&mut a, RunContent::LineBreak);
    push_run(&mut a, RunContent::Text("fin".into()));
    a.prop.align = Align::Justified;
    let mut d = doc(vec![Block::Paragraph(a)]);
    let end = |d: &Document| {
        let p = build(d);
        let t = word(&p[0], "línea");
        t.x + t.w
    };
    assert!((end(&d) - 380.).abs() < 0.2);
    d.no_expand_break = true;
    assert!(end(&d) < 200.);
}

#[test]
fn text_goes_round_both_sides_of_a_centred_object() {
    let text = "palabra ".repeat(120);
    let mut a = para(&text);
    let anchor = Anchor { h: (RelativeTo::Margin, Place::Aligned(0.5)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    a.chunks.insert(0, Run { prop: a.end.clone(), content: RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 100., height: 60., anchor: Some(anchor) })) });
    let p = build(&doc(vec![Block::Paragraph(a)]));
    let first: Vec<_> = p[0].texts.iter().filter(|t| &*t.shape.text == "palabra" && (t.y - 20.).abs() < 0.1).collect();
    assert!(first.iter().any(|t| t.x + t.w <= 150.) && first.iter().any(|t| t.x >= 250.), "both sides");
    assert!(first.iter().all(|t| t.x + t.w <= 150.1 || t.x >= 249.9));
    assert_eq!(p[0].texts.iter().filter(|t| &*t.shape.text == "palabra").count(), 120);
}

/// What floats beside a word that is in the middle of it does not cut it.
#[test]
fn an_anchor_inside_a_word_does_not_cut_it() {
    let run = |floats: bool| {
        let mut a = para(&format!("{}dura", "palabra ".repeat(5)));
        let anchor = Anchor { h: (RelativeTo::Margin, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(200.)), fitting: Wrap::Nothing, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
        if floats {
            push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 50., height: 20., anchor: Some(anchor) })));
        }
        push_run(&mut a, RunContent::Text("nte mucho tiempo".into()));
        let mut d = doc(vec![Block::Paragraph(a)]);
        // As wide as the line with half of the word.
        d.sections[0].width = 300.;
        build(&d)[0].texts.iter().filter(|t| t.source.p == 0).map(|t| (t.shape.text.to_string(), (t.y * 10.) as i32)).collect::<Vec<_>>()
    };
    let y = |v: &[(String, i32)], t: &str| v.iter().find(|x| x.0.starts_with(t)).map(|x| x.1);
    let (without, with) = (run(false), run(true));
    assert_eq!(y(&with, "dura"), y(&without, "dura"));
    assert_eq!(y(&with, "nte").or(y(&with, "durante")), y(&with, "dura"), "{with:?}");
}

#[test]
fn borders_push_the_next_paragraph() {
    let mut a = para("uno");
    let d = |a: &Paragraph| build(&doc(vec![Block::Paragraph(a.clone()), Block::Paragraph(para("dos"))]));
    let before = word(&d(&a)[0], "dos").y;
    a.prop.borders[2] = Some(Side { thickness: 3., color: 0, style: BorderStyle::Simple, space: 4. });
    assert!((word(&d(&a)[0], "dos").y - before - 7.).abs() < 0.1);
}

/// Sections: one column, two that go on to the next page and one column again.
fn columns() -> Document {
    let mut d = doc(vec![Block::Paragraph(para("antes"))]);
    let base = d.sections[0].clone();
    let lines = |n: usize| (0..n).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect::<Vec<_>>();
    let mut s = Section { columns: 2, column_gap: 20., column_line: true, start: Start::Continuous, blocks: lines(62), ..base.clone() };
    let mut mark = para("");
    mark.chunks.clear();
    s.blocks.push(Block::Paragraph(mark));
    d.sections.push(s);
    d.sections.push(Section { start: Start::Continuous, blocks: vec![Block::Paragraph(para("final"))], ..base });
    d
}

#[test]
fn columns_are_balanced_on_the_last_page() {
    let p = build(&columns());
    assert_eq!(p.len(), 2);
    let rest: Vec<_> = p[1].texts.iter().filter(|t| t.shape.text.starts_with('l')).collect();
    let (left, right) = (rest.iter().filter(|t| t.x < 200.).count(), rest.iter().filter(|t| t.x > 200.).count());
    assert!(right > 0 && left >= right && left - right <= 1, "{left} {right}");
    // The end of the section does not leave an empty line.
    let last = rest.iter().map(|t| t.y + t.h).fold(0., f32::max);
    assert!((word(&p[1], "final").y - last).abs() < 0.6);
}

#[test]
fn the_line_between_columns_is_only_in_its_section() {
    let p = build(&columns());
    for (page, others) in p.iter().zip(["antes", "final"]) {
        let v: Vec<_> = page.commands.iter().filter_map(|c| match c {
            Command::Line { x0, y0, x1, y1, .. } if x0 == x1 => Some((*y0, *y1)),
            _ => None,
        }).collect();
        assert_eq!(v.len(), 1);
        let t = word(page, others);
        assert!(v[0].1 <= t.y + 0.6 || v[0].0 >= t.y + t.h - 0.1, "{v:?}");
    }
}

#[test]
fn a_heading_does_not_count_the_height_of_floating_objects() {
    // The heading and a line fit; the object beside the text goes up with them.
    let mut v: Vec<Block> = (0..20).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
    let mut h = para("título");
    h.prop.keep_next = true;
    v.push(Block::Paragraph(h));
    let anchor = Anchor { h: (RelativeTo::Margin, Place::Aligned(1.)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let mut a = para("texto");
    a.chunks.insert(0, Run { prop: a.end.clone(), content: RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 100., height: 100., anchor: Some(anchor) })) });
    v.push(Block::Paragraph(a));
    assert_eq!(build(&doc(v)).len(), 1);
}

#[test]
fn a_justified_line_shrinks_its_spaces_for_one_more_word() {
    let mut a = para("aa aa aa aa aa aa aa aa aa aa bbbbbbbbb cc");
    a.prop.align = Align::Justified;
    let mut d = doc(vec![Block::Paragraph(a)]);
    // As wide as the text up to the long word, less a point and a half.
    let natural = build(&d);
    let b = word(&natural[0], "bbbbbbbbb");
    d.sections[0].width = b.x + b.w + 20. - 1.5;
    assert!(word(&build(&d)[0], "bbbbbbbbb").y > 21.);
    d.shrink_spaces = true;
    let p = build(&d);
    let b = word(&p[0], "bbbbbbbbb");
    assert!(b.y < 21. && (b.x + b.w - (d.sections[0].width - 20.)).abs() < 0.1);
    assert!(word(&p[0], "cc").y > 21.);
}

#[test]
fn a_page_break_before_a_section_break_does_not_leave_a_blank_page() {
    let mut a = para("uno");
    push_run(&mut a, RunContent::PageBreak);
    let mut d = doc(vec![Block::Paragraph(a)]);
    d.sections.push(Section { blocks: vec![Block::Paragraph(para("dos"))], ..d.sections[0].clone() });
    let p = build(&d);
    assert_eq!(p.len(), 2);
    word(&p[1], "dos");
    // The same if the break is in a section that began halfway down the page.
    let first = Section { blocks: vec![Block::Paragraph(para("cero"))], ..d.sections[0].clone() };
    d.sections[0].start = Start::Continuous;
    d.sections.insert(0, first);
    let p = build(&d);
    assert_eq!(p.len(), 2);
    word(&p[1], "dos");
}

#[test]
fn letters_are_kerned_only_if_asked() {
    let width = |kern: f32| {
        let mut a = para("");
        a.chunks[0] = Run { prop: Arc::new(PropC { kern, ..(*a.end).clone() }), content: RunContent::Text("Teatro".into()) };
        let p = build(&doc(vec![Block::Paragraph(a)]));
        word(&p[0], "Teatro").w
    };
    assert!(width(0.) > width(1.) + 0.3);
    // From a size on.
    assert_eq!(width(0.), width(14.));
}

#[test]
fn line_spacing_goes_under_the_text() {
    let mut a = para("uno");
    let y = |a: &Paragraph| {
        let p = build(&doc(vec![Block::Paragraph(a.clone()), Block::Paragraph(para("dos"))]));
        let base = |w: &str| p[0].commands.iter().find_map(|c| match c {
            Command::Text { y, shape, .. } if &*shape.text == w => Some(*y),
            _ => None,
        }).unwrap();
        (base("uno"), base("dos"))
    };
    let single = y(&a);
    a.prop.line_spacing = LineRule::Multiple(2.);
    let double = y(&a);
    assert!((single.0 - double.0).abs() < 0.01 && double.1 > single.1 + 10.);
}

#[test]
fn table_rules_take_height() {
    let side = |thickness| Some(Side { thickness, color: 0, style: BorderStyle::Simple, space: 0. });
    let table = |b: Option<Side>| {
        let cell = |t: &str| Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(para(t))], background: None, borders: [b; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
        let rows = ["a", "b"].map(|t| Row { cells: vec![cell(t)], ..Default::default() }).to_vec();
        let p = build(&doc(vec![Block::Table(Table { grid: vec![100.], rows, align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None }), Block::Paragraph(para("fin"))]));
        ["a", "b", "fin"].map(|t| word(&p[0], t).y)
    };
    let (none, thick) = (table(None), table(side(2.)));
    // One above each row and another at the end.
    for (k, moved) in [2., 4., 6.].into_iter().enumerate() {
        assert!((thick[k] - none[k] - moved).abs() < 0.01, "{none:?} {thick:?}");
    }
}

/// The sides went on to the edge of the last rule, and on the screen they stuck out a pixel.
#[test]
fn the_sides_of_a_table_end_at_its_rules() {
    let b = Some(Side { thickness: 0.5, color: 0, style: BorderStyle::Simple, space: 0. });
    let cell = |t: &str| Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(para(t))], background: None, borders: [b; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let rows = ["a", "b", "c"].map(|t| Row { cells: vec![cell(t), cell(t)], ..Default::default() }).to_vec();
    let p = build(&doc(vec![Block::Table(Table { grid: vec![100.; 2], rows, align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None })]));
    let (mut rules, mut sides) = (vec![], vec![]);
    for c in &p[0].commands {
        if let Command::Line { x0, y0, x1, y1, .. } = c {
            if x0 == x1 { sides.extend([*y0, *y1]) } else { rules.push(*y0) }
        }
    }
    let ends = |v: &[f32]| [v.iter().copied().fold(f32::MAX, f32::min), v.iter().copied().fold(0., f32::max)];
    assert!(rules.len() == 12 && sides.len() == 24);
    let (r, s) = (ends(&rules), ends(&sides));
    assert!((r[0] - s[0]).abs() < 0.001 && (r[1] - s[1]).abs() < 0.001, "{r:?} {s:?}");
}

/// Before Word 2013 the indent of a table is that of its text.
#[test]
fn old_documents_indent_the_text_of_their_tables() {
    let at = |mode: &str, pr: &str| {
        let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
        let table = format!(r#"<w:tbl><w:tblPr>{pr}<w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>"#);
        let mut q = document::blank::template();
        q.set("word/document.xml", format!("<w:document {ns}><w:body>{table}</w:body></w:document>").into_bytes());
        q.set("word/settings.xml", format!(r#"<w:settings {ns}><w:compat><w:compatSetting w:name="compatibilityMode" w:val="{mode}"/></w:compat></w:settings>"#).into_bytes());
        q.set("word/_rels/document.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#.to_vec());
        let n = q.xml("word/document.xml").unwrap();
        let d = Document::read(&mut q, "word/document.xml", &n, &mut Default::default()).unwrap();
        word(&build(&d)[0], "cell").x
    };
    let indent = r#"<w:tblInd w:w="0" w:type="dxa"/>"#;
    assert!((at("15", indent) - at("14", indent) - 5.4).abs() < 0.01);
    assert_eq!(at("15", ""), at("14", ""));
}

/// `textDirection` of a cell and `vert` of a shape.
#[test]
fn turned_text_reads_along_its_box() {
    let cell = |d: &str, t: &str| Cell { turn: if d == "up" { -1 } else { (d == "down") as i8 }, blocks: vec![Block::Paragraph(para(t))], columns: 1, union: UnionV::No, background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None };
    let build_row = |height: f32| {
        let rows = vec![Row { height, cells: vec![cell("up", "going up"), cell("down", "going down"), cell("", "as always")], ..Default::default() }];
        build(&doc(vec![Block::Table(Table { grid: vec![60.; 3], rows, align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None }), Block::Paragraph(para("end"))]))
    };
    let p = build_row(100.);
    let (up, up2, down, down2) = (word(&p[0], "going"), word(&p[0], "up"), p[0].texts.iter().filter(|t| &*t.shape.text == "going").nth(1).unwrap(), word(&p[0], "down"));
    let (x, y) = (p[0].margin[3], p[0].margin[0]);
    // It starts at the bottom left and at the top right.
    assert!((up.x - x).abs() < 0.1 && (up.y + up.h - y - 100.).abs() < 0.1 && up2.y < up.y, "{up:?}");
    assert!((down.x + down.w - x - 120.).abs() < 0.1 && (down.y - y).abs() < 0.1 && down2.y > down.y, "{down:?}");
    assert_eq!([up.turn, down.turn, word(&p[0], "always").turn], [-1, 1, 0]);
    assert!((word(&p[0], "end").y - y - 100.).abs() < 0.1);
    assert_eq!(p[0].commands.iter().filter(|c| matches!(c, Command::Text { rotation, .. } if rotation.abs() == 90.)).count(), p[0].texts.iter().filter(|t| t.turn != 0 && !t.shape.text.trim().is_empty()).count());
    // Along its line and back.
    for t in [up, down] {
        let [x, y, w, h] = t.part(2., 5.);
        assert!((t.along(x + w / 2., y + h / 2.) - 3.5).abs() < 0.01 && (h - 3.).abs() < 0.01);
    }
    // Without a height, that of the longest line.
    let p = build_row(0.);
    let height = word(&p[0], "end").y - y;
    let line: f32 = ["going", "down"].iter().map(|t| word(&p[0], t).h).sum();
    assert!(height > line && height < line + 12., "{height} {line}");
}

#[test]
fn turned_cells_inside_others_take_no_longer() {
    let mut inner = vec![Block::Paragraph(para("deep"))];
    for _ in 0..24 {
        let cell = Cell { turn: 1, blocks: inner, columns: 1, union: UnionV::No, background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None };
        inner = vec![Block::Table(Table { grid: vec![60.], rows: vec![Row { cells: vec![cell], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None }), Block::Paragraph(para("x"))];
    }
    let time = testdir::CpuTimer::start();
    build(&doc(inner));
    assert!(time.elapsed().as_secs_f64() < 1., "{:?}", time.elapsed());
}

/// A page break in the first paragraph of a table moves the whole table to the next page.
#[test]
fn a_page_break_in_the_first_cell_goes_before_the_table() {
    let mut first = para("celda");
    first.prop.page_break_before = true;
    let cell = Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(first)], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let row = Row { cells: vec![cell], ..Default::default() };
    let t = Table { grid: vec![200.], rows: vec![row], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None };
    let p = build(&doc(vec![Block::Paragraph(para("antes")), Block::Table(t)]));
    assert_eq!(p.len(), 2);
    assert!(p[1].texts.iter().any(|x| &*x.shape.text == "celda"));
}

/// Text for the screen only is laid out like the rest, between marks that the paper leaves out.
#[test]
fn text_for_the_screen_keeps_its_gap_on_paper() {
    let mut a = para("before ");
    let hint = Arc::new(PropC { screen_only: true, ..(*a.end).clone() });
    a.chunks.push(Run { prop: hint, content: RunContent::Text("hint".into()) });
    push_run(&mut a, RunContent::Text(" after".into()));
    let mut p = build(&doc(vec![Block::Paragraph(a)])).remove(0);
    assert!(word(&p, "after").x > word(&p, "hint").x + word(&p, "hint").w);
    let texts = |p: &Page| p.commands.iter().filter_map(|c| if let render::Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).collect::<Vec<_>>();
    assert_eq!(texts(&p), ["before", "hint", "after"]);
    render::for_paper(&mut p.commands);
    assert_eq!(texts(&p), ["before", "after"]);
}

/// An object with nothing beside it does not stay in a page where its paragraph does not fit.
#[test]
fn an_object_on_its_own_goes_with_the_text_under_it() {
    let mut v: Vec<Block> = (0..18).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
    let anchor = Anchor { h: (RelativeTo::Margin, Place::Aligned(0.5)), v: (RelativeTo::Text, Place::Offset(0.)), fitting: Wrap::TopAndBottom, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let mut a = para("texto");
    a.chunks.insert(0, Run { prop: a.end.clone(), content: RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 100., height: 150., anchor: Some(anchor) })) });
    v.push(Block::Paragraph(a));
    let p = build(&doc(v));
    assert_eq!(p.len(), 2);
    assert!(p[0].objects.is_empty() && p[1].objects.len() == 1 && word(&p[1], "texto").y > 150.);
}

/// A running header shows the first heading of its page, or the last one before it.
#[test]
fn a_running_header_shows_the_heading_of_its_page() {
    let heading = |t: &str| {
        let mut p = para(t);
        (p.prop.outline, p.prop.style) = (Some(0), "Heading1".into());
        Block::Paragraph(p)
    };
    let filler = |n: usize| (0..n).map(|_| Block::Paragraph(para("x")));
    let mut v = vec![heading("Uno")];
    v.extend(filler(60));
    v.extend([heading("Dos"), heading("Tres")]);
    let mut d = doc(v);
    d.shows_headings = true;
    let mut h = para("");
    let kind = document::fields::parse("STYLEREF \"Heading 1\"").unwrap();
    h.chunks = vec![Run { prop: h.end.clone(), content: RunContent::Field(Arc::new(document::fields::Field { kind, cached: "old".into(), case: None })) }];
    d.sections[0].headers[0] = Some(Arc::new(vec![Block::Paragraph(h)]));
    d.sections[0].header_dist = 2.;
    let p = build(&d);
    assert!(p.len() > 2);
    let top = |p: &Page| p.texts.iter().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap().shape.text.to_string();
    assert_eq!((top(&p[0]), top(&p[1])), ("Uno".into(), "Uno".into()));
    assert_eq!(top(p.last().unwrap()), "Dos");
    assert!(document::fields::parse("STYLEREF 1 \\n").is_none());
}

/// The space under what a heading keeps with it does not count, but the third of three lines does.
#[test]
fn a_heading_needs_the_lines_that_go_with_it_and_no_more() {
    let build_with = |n: usize, text: &str, after: f32| {
        let mut v: Vec<Block> = (0..n).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
        let mut h = para("título");
        h.prop.keep_next = true;
        let mut t = para(text);
        (t.prop.after, t.prop.widow_control) = (after, true);
        v.extend([Block::Paragraph(h), Block::Paragraph(t)]);
        build(&doc(v))
    };
    // How many lines fit on a page, less the heading and one more.
    let n = (1..200).take_while(|n| build_with(*n, "texto", 0.).len() == 1).count();
    assert_eq!(build_with(n, "texto", 40.).len(), 1);
    let three = "palabra ".repeat(100);
    let p = build(&doc(vec![Block::Paragraph(para(&three))]));
    let per_line = p[0].texts.iter().filter(|t| t.y == p[0].texts[0].y && &*t.shape.text == "palabra").count();
    let p = build_with(n - 1, &"palabra ".repeat(per_line * 2 + 2), 0.);
    assert!(p.len() == 2 && p[1].texts.iter().any(|t| &*t.shape.text == "título"), "the heading goes with its text");
}

/// The room around a table is added to that of the paragraphs, or only the larger one stays.
#[test]
fn a_table_keeps_the_room_around_it() {
    let at = |space: [f32; 2], add: bool| {
        let cell = Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(para("a"))], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
        let t = Table { grid: vec![100.], rows: vec![Row { cells: vec![cell], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space, float: None, web: None };
        let (mut first, mut last) = (para("up"), para("fin"));
        first.prop.after = 5.;
        last.prop.before = 5.;
        let mut d = doc(vec![Block::Paragraph(first), Block::Table(t), Block::Paragraph(last)]);
        d.add_spacing = add;
        let p = build(&d);
        [word(&p[0], "a").y, word(&p[0], "fin").y]
    };
    let none = at([0.; 2], true);
    let moved = |space, add| {
        let v = at(space, add);
        [0, 1].map(|k| (v[k] - none[k]).round())
    };
    assert_eq!((moved([6., 9.], true), moved([6., 9.], false), moved([3., 4.], false)), ([6., 15.], [1., 5.], [0., 0.]));
}

/// What a line spacing of more than one adds goes under the text: the last line of a page does
/// not need it.
#[test]
fn the_last_line_of_a_page_does_not_need_its_spacing() {
    let lines = |n: usize| {
        let mut v = vec![];
        for _ in 0..n {
            let mut a = para("x");
            a.prop.line_spacing = LineRule::Multiple(2.);
            v.push(Block::Paragraph(a));
        }
        doc(v)
    };
    let mut d = lines(4);
    let p = build(&d);
    let y: Vec<f32> = p[0].texts.iter().map(|t| t.y).collect();
    let step = y[1] - y[0];
    assert!(((step * 20.) - (step * 20.).round()).abs() < 0.01, "whole twips: {step}");
    // Room for three lines and the text of the fourth.
    let s = &mut d.sections[0];
    s.height = s.margin[0] + s.margin[2] + step * 3.6;
    assert_eq!(build(&d).len(), 1);
    d.sections[0].height -= step * 0.2;
    assert_eq!(build(&d).len(), 2);
}

/// The line of a form starts where its text ends; dots are aligned between lines.
#[test]
fn a_line_to_write_on_touches_its_text() {
    let start = |leader: char| {
        let mut a = para("Name:");
        push_run(&mut a, RunContent::Tab);
        a.prop.tabs = vec![TabStop { pos: 300., kind: Align::Right, leader: Some(leader), decimal: false }];
        let p = build(&doc(vec![Block::Paragraph(a)]));
        let w = word(&p[0], "Name:");
        let x = p[0].commands.iter().find_map(|c| if let Command::Text { x, shape, .. } = c { shape.text.starts_with(leader).then(|| x.to_owned()) } else { None }).unwrap();
        x - (w.x + w.w)
    };
    assert!(start('_').abs() < 0.01 && start('.') >= 0., "{} {}", start('_'), start('.'));
}

fn cell(blocks: Vec<Block>) -> Cell {
    Cell { columns: 1, union: UnionV::No, blocks, background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 }
}
fn table_of(cells: Vec<Cell>) -> Table {
    let width = 340. / cells.len() as f32;
    Table { grid: vec![width; cells.len()], rows: vec![Row { cells, ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None }
}

/// Lines of each page that have some of these words.
fn lines(p: &[Page], mark: char) -> Vec<usize> {
    p.iter()
        .map(|p| {
            let mut y: Vec<i32> = p.texts.iter().filter(|t| t.shape.text.starts_with(mark)).map(|t| (t.y * 10.) as i32).collect();
            y.sort_unstable();
            y.dedup();
            y.len()
        })
        .collect()
}

#[test]
fn a_split_row_does_not_leave_a_line_alone() {
    let long = |widow_control| {
        let mut q = para(&"xxxxxxxx ".repeat(16));
        q.prop.widow_control = widow_control;
        Block::Paragraph(q)
    };
    let mut seen = false;
    for before in 14..26 {
        let mut v: Vec<Block> = (0..before).map(|_| Block::Paragraph(para("a"))).collect();
        let row = |w| Block::Table(table_of(vec![cell(vec![Block::Paragraph(para("b")), long(w)]), cell(vec![])]));
        v.push(row(true));
        let n = lines(&build(&doc(v.clone())), 'x');
        assert!(n[0] != 1, "{n:?}");
        v.pop();
        v.push(row(false));
        seen |= lines(&build(&doc(v)), 'x')[0] == 1;
    }
    assert!(seen);
}

#[test]
fn rows_of_inner_tables_are_split_too() {
    // One row inside another inside another, longer than two pages.
    let text: String = (0..300).map(|i| format!("w{i} ")).collect();
    let mut t = table_of(vec![cell(vec![Block::Paragraph(para(&text))]), cell(vec![Block::Paragraph(para("s"))])]);
    for _ in 0..2 {
        t = table_of(vec![cell(vec![Block::Paragraph(para("before")), Block::Table(t), Block::Paragraph(para("after"))])]);
    }
    let p = build(&doc(vec![Block::Paragraph(para("first")), Block::Table(t)]));
    assert!(p.len() > 1);
    // Everything is there, once, inside the page, and the first page is used up.
    let mut n: Vec<u32> = p.iter().flat_map(|p| &p.texts).filter_map(|t| t.shape.text.strip_prefix('w')?.parse().ok()).collect();
    n.sort_unstable();
    assert_eq!(n, (0..300).collect::<Vec<_>>());
    assert!(p.iter().flat_map(|p| &p.texts).all(|t| t.y + t.h <= 380.5));
    assert!(p[0].texts.iter().any(|t| t.y > 340.));
}

#[test]
fn a_table_that_goes_on_in_another_page_begins_with_a_line() {
    // As LibreOffice writes them: each cell only has the line below, but in the first row.
    let line = Some(Side { thickness: 0.5, color: 0xFF, style: BorderStyle::Simple, space: 0. });
    let row = |i: usize, cant_split| {
        let mut c = cell(vec![Block::Paragraph(para("x"))]);
        c.borders = [line.filter(|_| i == 0), None, line, None];
        Row { cells: vec![c.clone(), c], cant_split, ..Default::default() }
    };
    let p = build(&doc(vec![Block::Table(crate::tests::table((0..90).map(|i| row(i, i % 2 == 0)).collect()))]));
    assert!(p.len() > 2);
    for p in &p {
        let top = p.texts.iter().map(|t| t.y).fold(f32::MAX, f32::min);
        let above = p.commands.iter().filter(|c| matches!(c, Command::Line { y0, y1, color: 0xFF, .. } if y0 == y1 && *y0 <= top + 1.)).count();
        assert_eq!(above, 2);
    }
}

#[test]
fn a_box_grows_with_its_text() {
    let boxed = |grows: bool| {
        let bbox = Drawing::Rect { blocks: vec![Block::Paragraph(para(&"word ".repeat(40)))], background: Some(0xFF), border: None, margin: [2.; 4], vertical: Vertical::Top, ellipse: false, linked: None };
        let drawing = if grows { Drawing::Grows(Box::new(bbox)) } else { bbox };
        let mut a = para("");
        push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 100., height: 20., anchor: None, drawing })));
        let p = build(&doc(vec![Block::Paragraph(a), Block::Paragraph(para("end"))]));
        let last = p[0].texts.iter().filter(|t| t.shape.text.starts_with("word")).map(|t| t.y + t.h).fold(0f32, f32::max);
        (word(&p[0], "end").y - last, p[0].objects[0].bbox[3], p[0].objects[0].spills)
    };
    let ((over, small, spills), (under, tall, fits)) = (boxed(false), boxed(true));
    assert!(over < 0. && small == 20. && spills, "{over} {small}");
    assert!(under >= 0. && tall > 60. && !fits, "{under} {tall}");
}

/// In a footer it grows too, and goes up if it does not fit under its paragraph. The picture of a letterhead that
/// goes off the paper stays where it is.
#[test]
fn what_does_not_fit_under_the_footer_goes_up() {
    let words = |n: usize| (0..n).map(|i| Block::Paragraph(para(&format!("word{i}")))).collect::<Vec<_>>();
    let page = |grows: bool, fitting: Wrap, v: RelativeTo, tall: f32| {
        let bbox = Drawing::Rect { blocks: words(5), background: None, border: None, margin: [2.; 4], vertical: Vertical::Top, ellipse: false, linked: None };
        let drawing = if grows { Drawing::Grows(Box::new(bbox)) } else { bbox };
        let mut foot = para("foot");
        let mut d = doc((0..200).map(|_| Block::Paragraph(para("body"))).collect());
        let from = if v == RelativeTo::Page { d.sections[0].height - 60. } else { 0. };
        let anchor = Anchor { h: (RelativeTo::Page, Place::Offset(0.)), v: (v, Place::Offset(from)), fitting, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
        push_run(&mut foot, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 100., height: tall, anchor: Some(anchor), drawing })));
        d.sections[0].footers[0] = Some(Arc::new(vec![Block::Paragraph(foot)]));
        let p = build(&d).remove(0);
        let [_, y, _, h] = p.objects[0].bbox;
        let last = p.texts.iter().filter(|t| &*t.shape.text == "body").map(|t| t.y + t.h).fold(0f32, f32::max);
        (y, y + h - p.height, last, p.texts.iter().filter(|t| t.shape.text.starts_with("word") && t.y + t.h <= p.height).count())
    };
    for fitting in [Wrap::Nothing, Wrap::Square, Wrap::TopAndBottom] {
        let (y, past, last, whole) = page(true, fitting, RelativeTo::Text, 10.);
        assert!(past < 0.1 && whole == 5, "{fitting:?}: {past} {whole}");
        assert!(fitting != Wrap::TopAndBottom || last <= y + 0.1, "{last} {y}");
    }
    assert!(page(false, Wrap::Square, RelativeTo::Text, 120.).1.abs() < 0.1);
    assert!(page(false, Wrap::Nothing, RelativeTo::Text, 120.).1 > 10.);
    assert!(page(true, Wrap::Nothing, RelativeTo::Page, 90.).1 > 10.);
}

/// A row of an inner table through many pages: nothing is drawn or copied again in each one.
#[test]
fn a_long_inner_row_takes_time_by_its_length() {
    let time = |n: usize| {
        let mut t = table_of(vec![cell((0..n).map(|_| Block::Paragraph(para("x"))).collect())]);
        for _ in 0..6 {
            t = table_of(vec![cell(vec![Block::Table(t)])]);
        }
        let d = doc(vec![Block::Table(t)]);
        let at = std::time::Instant::now();
        let p = build(&d);
        assert_eq!(p.iter().map(|p| p.texts.iter().filter(|t| &*t.shape.text == "x").count()).sum::<usize>(), n);
        at.elapsed()
    };
    time(100);
    let (short, long) = (time(1500), time(12_000));
    assert!(long < short * 32 + std::time::Duration::from_millis(200), "{short:?} {long:?}");
}

fn floating(w: f32, h: f32, k: f32, fitting: Wrap) -> RunContent {
    let anchor = Anchor { h: (RelativeTo::Text, Place::Aligned(k)), v: (RelativeTo::Text, Place::Offset(0.)), fitting, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: w, height: h, anchor: Some(anchor) }))
}

#[test]
fn an_object_of_the_header_is_beside_the_text() {
    let page = |w: f32, h: f32, fitting: Wrap| {
        let mut head = para("cabecera");
        push_run(&mut head, floating(w, h, 0., fitting));
        let mut d = doc((0..60).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect());
        d.sections[0].margin[0] = 60.;
        d.sections[0].header_dist = 20.;
        d.sections[0].headers[0] = Some(Arc::new(vec![Block::Paragraph(head)]));
        build(&d)
    };
    let first = |p: &[Page]| (word(&p[0], "l0").x, word(&p[0], "l0").y);
    // It ends inside the header: the text does not notice.
    assert_eq!(first(&page(100., 38., Wrap::Square)), (20., 60.));
    // It goes down to the text, which starts at the same height, beside it and on every page.
    let p = page(100., 80., Wrap::Square);
    assert_eq!(first(&p), (120., 60.));
    assert!(p.len() > 1 && p[1].texts.iter().any(|t| t.x == 120. && t.y == 60.));
    // With nothing beside it, it makes the header taller.
    assert!((first(&page(100., 80., Wrap::TopAndBottom)).1 - 100.).abs() < 0.1);
    // One that would leave no room for the text is not taken into account.
    let p = page(360., 390., Wrap::Square);
    assert!(p.len() < 5 && first(&p) == (20., 60.));
}

#[test]
fn the_link_of_an_object_of_the_header() {
    let mut head = para("cabecera");
    push_run(&mut head, floating(100., 38., 0., Wrap::Square));
    Arc::make_mut(&mut head.chunks.last_mut().unwrap().prop).link = Some("https://example.org/".into());
    let mut d = doc((0..60).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect());
    d.sections[0].headers[0] = Some(Arc::new(vec![Block::Paragraph(head)]));
    let p = build(&d);
    assert!(p.len() > 1 && p.iter().all(|p| p.links.len() == 1 && p.links[0].bbox[2..] == [100., 38.] && &*p.links[0].target == "https://example.org/"));
}

#[test]
fn the_text_of_a_cell_goes_round_its_objects() {
    let page = |w: f32, text: &str| {
        let mut a = para(text);
        a.chunks.insert(0, Run { prop: a.end.clone(), content: floating(w, 60., 0., Wrap::Square) });
        let cell = Cell { columns: 1, blocks: vec![Block::Paragraph(a), Block::Paragraph(para("dos"))], turn: 0, union: UnionV::No, background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None };
        let t = Table { grid: vec![300.], rows: vec![Row { cells: vec![cell], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None };
        build(&doc(vec![Block::Table(t), Block::Paragraph(para("después"))])).remove(0)
    };
    let p = page(100., "uno");
    let (one, two, after) = (word(&p, "uno"), word(&p, "dos"), word(&p, "después"));
    assert!(one.x >= 120. && two.x >= 120. && one.y < 30. && two.y < 45., "{} {} {} {}", one.x, one.y, two.x, two.y);
    // The row holds the whole object.
    assert!(after.y >= 80. && after.y < 90., "{}", after.y);
    // Without room beside it, the text goes below.
    let p = page(290., "uno");
    assert!(word(&p, "uno").y >= 80. && word(&p, "uno").x < 40.);
}

fn story(w: f32, h: f32, at: (f32, f32), side: WrapSide) -> Option<Arc<Vec<Block>>> {
    let mut p = para("cabecera");
    let anchor = Anchor { h: (RelativeTo::Page, Place::Offset(at.0)), v: (RelativeTo::Page, Place::Offset(at.1)), fitting: Wrap::Square, side, behind: false, depth: 0, distance: [0.; 4], contour: None };
    push_run(&mut p, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: w, height: h, anchor: Some(anchor) })));
    Some(Arc::new(vec![Block::Paragraph(p)]))
}

/// Each object counts by the height it takes from the text: a wide footer does not undo the room of the
/// logo, and a strip that leaves its text no place is ignored.
#[test]
fn what_is_beside_the_text_leaves_it_room() {
    let page = |header, footer| {
        let mut d = doc((0..60).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect());
        d.sections[0].margin = [60., 20., 60., 20.];
        (d.sections[0].headers[0], d.sections[0].footers[0]) = (header, footer);
        build(&d)
    };
    let logo = || story(100., 80., (20., 20.), WrapSide::Both);
    let p = page(logo(), story(360., 60., (20., 320.), WrapSide::Both));
    assert!(word(&p[0], "l0").x == 120. && p[0].texts.iter().all(|t| !t.shape.text.starts_with('l') || t.y + t.h < 320.2));
    let plain = page(None, None).len();
    // All the text would go to the left of a strip that is at the left margin.
    let p = page(story(10., 390., (20., 5.), WrapSide::Left), None);
    assert_eq!((p.len(), word(&p[0], "l0").x), (plain, 20.));
    // On the right there is room.
    assert_eq!(word(&page(story(10., 390., (20., 5.), WrapSide::Right), None)[0], "l0").x, 30.);
    // Two halves, one over the other, are as much as a whole one.
    let mut two = story(300., 150., (20., 60.), WrapSide::Both).unwrap().to_vec();
    two.extend(story(300., 150., (80., 210.), WrapSide::Both).unwrap().to_vec());
    assert_eq!(page(Some(Arc::new(two)), None).len(), plain);
}

fn cell_page(b: Vec<Block>, change: impl Fn(&mut Document)) -> Page {
    cell_pages(b, change).remove(0)
}
fn cell_pages(b: Vec<Block>, change: impl Fn(&mut Document)) -> Vec<Page> {
    let cell = Cell { columns: 1, blocks: b, turn: 0, union: UnionV::No, background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None };
    let t = Table { grid: vec![300.], rows: vec![Row { cells: vec![cell], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None };
    let mut d = doc(vec![Block::Table(t), Block::Paragraph(para("después"))]);
    change(&mut d);
    build(&d)
}

#[test]
fn a_deleted_object_of_a_cell_goes_with_the_changes() {
    let page = |shown: bool| {
        let mut a = para("uno");
        let change = Revision { kind: RevisionKind::Deleted, author: "".into(), date: "".into() };
        a.chunks.insert(0, Run { prop: Arc::new(PropC { change: Some(change.into()), ..PropC::clone(&a.end) }), content: floating(100., 60., 0., Wrap::Square) });
        cell_page(vec![Block::Paragraph(a)], |d| d.show_changes = shown)
    };
    let stubs = |p: &Page| p.commands.iter().filter(|c| matches!(c, Command::Text { shape, .. } if &*shape.text == "x")).count();
    let (with, without) = (page(true), page(false));
    assert_eq!((stubs(&with), word(&with, "uno").x >= 120.), (1, true));
    // With a cross over it.
    let cross = |p: &Page| p.commands.iter().filter(|c| matches!(c, Command::Line { x0, y0, x1, y1, .. } if x0 != x1 && y0 != y1)).count();
    assert_eq!((cross(&with), cross(&without)), (2, 0));
    assert_eq!((stubs(&without), word(&without, "uno").x < 40., word(&without, "después").y < 45.), (0, true, true));
}

/// However many there are, all of them are drawn; and one placed on the page does not stretch its row.
#[test]
fn every_object_of_a_cell_is_drawn_and_its_row_stays_low() {
    let count = |n: usize| {
        let mut a = para("uno");
        (0..n).for_each(|_| a.chunks.insert(0, Run { prop: a.end.clone(), content: floating(5., 5., 0., Wrap::Square) }));
        let p = cell_page(vec![Block::Paragraph(a)], |d| (d.sections[0].height, d.sections[0].width) = (4000., 400.));
        p.commands.iter().filter(|c| matches!(c, Command::Text { shape, .. } if &*shape.text == "x")).count()
    };
    assert_eq!([count(3), count(70)], [3, 70]);
    let mut a = para("uno");
    let RunContent::Object(o) = floating(100., 20., 0., Wrap::Square) else { unreachable!() };
    let mut o = Object::clone(&o);
    o.anchor.as_mut().unwrap().v = (RelativeTo::Page, Place::Offset(300.));
    push_run(&mut a, RunContent::Object(Arc::new(o)));
    assert!(word(&cell_page(vec![Block::Paragraph(a)], |_| ()), "después").y < 70.);
}

/// A box inside another, and so on, is drawn once.
#[test]
fn nested_boxes_do_not_double_the_work() {
    let time = |n: usize| {
        let mut a = para("dentro");
        for _ in 0..n {
            let mut b = para("caja");
            let RunContent::Object(o) = floating(200., 100., 0., Wrap::Square) else { unreachable!() };
            let drawing = Drawing::Rect { blocks: vec![Block::Paragraph(a)], background: None, border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: None };
            push_run(&mut b, RunContent::Object(Arc::new(Object { drawing, ..Object::clone(&o) })));
            a = b;
        }
        let t = testdir::CpuTimer::start();
        let p = cell_page(vec![Block::Paragraph(a)], |_| ());
        assert!(!p.commands.is_empty());
        t.elapsed().as_secs_f64()
    };
    time(4);
    let (short, long) = (time(10), time(20));
    assert!(long < short * 20. + 0.2, "{short} {long}");
}

/// The text of a header past the end of the paper is not laid out, in any of the sections.
#[test]
fn an_endless_header_with_objects_takes_little() {
    let time = |words: usize| {
        let mut head = para(&"palabra larga ".repeat(words));
        head.chunks.insert(0, Run { prop: head.end.clone(), content: floating(20., 20., 0., Wrap::Square) });
        let head = Some(Arc::new(vec![Block::Paragraph(head.clone()), Block::Paragraph(head)]));
        let mut d = doc(vec![Block::Paragraph(para("texto"))]);
        d.sections[0].headers[0] = head;
        d.sections = vec![d.sections[0].clone(); 10];
        let t = testdir::CpuTimer::start();
        assert_eq!(build(&d).len(), 10);
        t.elapsed().as_secs_f64()
    };
    time(100);
    let (short, long) = (time(5_000), time(100_000));
    assert!(long < short * 6. + 0.15, "{short} {long}");
}

/// A heading stays with one line of its text where lines may be left alone, and with two if not.
#[test]
fn a_heading_needs_one_line_where_loose_lines_are_allowed() {
    let page = |fill: usize, widow_control: bool| {
        let mut b: Vec<Block> = (0..fill).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
        let (mut h, mut t) = (para("Título"), para(&"palabra ".repeat(60)));
        h.prop.keep_next = true;
        t.prop.widow_control = widow_control;
        b.extend([Block::Paragraph(h), Block::Paragraph(t)]);
        build(&doc(b)).iter().position(|p| p.texts.iter().any(|t| &*t.shape.text == "Título")).unwrap()
    };
    let last = |widow_control| (1..60).take_while(|n| page(*n, widow_control) == 0).count();
    assert_eq!(last(false), last(true) + 1);
}

/// An object that the text goes under moves the line that a heading needs, and the heading with it.
#[test]
fn a_heading_does_not_stay_over_an_object_without_its_text() {
    let page = |tall: f32| {
        let mut a = para("ancla");
        let anchor = Anchor { h: (RelativeTo::Page, Place::Offset(0.)), v: (RelativeTo::Page, Place::Offset(300.)), fitting: Wrap::TopAndBottom, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
        push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 400., height: tall, anchor: Some(anchor) })));
        let mut b = vec![Block::Paragraph(a)];
        b.extend((0..17).map(|i| Block::Paragraph(para(&format!("l{i}")))));
        let mut h = para("Título");
        h.prop.keep_next = true;
        b.extend([Block::Paragraph(h), Block::Paragraph(para("texto"))]);
        let p = build(&doc(b));
        ["Título", "texto"].map(|w| p.iter().position(|p| p.texts.iter().any(|t| &*t.shape.text == w)).unwrap())
    };
    assert_eq!([page(10.), page(75.)], [[0, 0], [1, 1]]);
}

/// What is cut of a header taller than the paper is of the header: the first table of the text is whole.
#[test]
fn a_header_too_tall_leaves_the_text_whole() {
    let blocks = (0..6).map(|i| Block::Paragraph(para(&format!("celda{i}")))).collect();
    let p = cell_pages(blocks, |d| {
        let mut head = story(20., 20., (20., 20.), WrapSide::Both).unwrap().to_vec();
        head.extend((0..200).map(|i| Block::Paragraph(para(&format!("alto{i}")))));
        d.sections[0].headers[0] = Some(Arc::new(head));
    });
    assert!((0..6).all(|i| p.iter().flat_map(|p| &p.texts).filter(|t| *t.shape.text == format!("celda{i}")).count() == 1));
}

/// The background of a page, which is a shape of its header, does not hide the border.
#[test]
fn the_border_of_a_page_is_over_its_background() {
    let mut d = doc(vec![Block::Paragraph(para("texto"))]);
    let line = Side { thickness: 2., color: 0xE6E6FF, style: BorderStyle::Simple, space: 0. };
    (d.sections[0].borders, d.sections[0].text_borders) = ([Some(line); 4], true);
    let mut head = para("cabecera");
    let anchor = Anchor { h: (RelativeTo::Page, Place::Offset(0.)), v: (RelativeTo::Page, Place::Offset(0.)), fitting: Wrap::Nothing, side: WrapSide::Both, behind: true, depth: 0, distance: [0.; 4], contour: None };
    let drawing = Drawing::Rect { blocks: vec![], background: Some(0x123456), border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: None };
    push_run(&mut head, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing, width: 400., height: 400., anchor: Some(anchor) })));
    d.sections[0].headers[0] = Some(Arc::new(vec![Block::Paragraph(head)]));
    let p = build(&d).remove(0);
    let at = |c: u32| p.commands.iter().position(|o| matches!(o, Command::Rect { color, .. } | Command::Line { color, .. } if *color == c)).unwrap();
    assert!(at(0x123456) < at(0xE6E6FF));
}

/// Before a paragraph that is not to be split, a heading needs all of its lines.
#[test]
fn a_heading_goes_with_a_paragraph_that_is_kept_whole() {
    for fill in 1..40 {
        let mut b: Vec<Block> = (0..fill).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
        let (mut h, mut t) = (para("Título"), para(&"palabra ".repeat(60)));
        h.prop.keep_next = true;
        t.prop.keep_lines = true;
        b.extend([Block::Paragraph(h), Block::Paragraph(t)]);
        let p = build(&doc(b));
        let at = |w: &str| p.iter().position(|p| p.texts.iter().any(|t| t.shape.text.starts_with(w))).unwrap();
        assert_eq!(at("Título"), at("palabra"), "{fill}");
    }
}

#[test]
fn what_is_higher_in_its_line_makes_it_as_tall_as_it_needs() {
    // The top of the next line and of the thing, with something 20 pt tall in the first one.
    let with = |raise: f32| {
        let mut a = para("one");
        push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 10., height: 20., anchor: None, drawing: Drawing::Stub("x".into()) })));
        Arc::make_mut(&mut a.chunks.last_mut().unwrap().prop).raise = raise;
        let p = build(&doc(vec![Block::Paragraph(a), Block::Paragraph(para("end"))]));
        (word(&p[0], "end").y, p[0].objects[0].bbox[1])
    };
    let (none, up, down) = (with(0.), with(30.), with(-20.));
    assert!((up.0 - none.0 - 30.).abs() < 0.1 && (up.1 - none.1).abs() < 0.1, "{none:?} {up:?}");
    // It hangs from where the letters stand, and the next line starts under it.
    assert!(down.1 > none.1 + 5. && (down.0 - down.1 - 20.).abs() < 0.1, "{none:?} {down:?}");
}

/// The two parts of a line that goes on past an object are one line, not two.
#[test]
fn a_line_cut_by_an_object_is_not_left_alone() {
    let anchor = |h| Anchor { h, v: (RelativeTo::Page, Place::Offset(0.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let post = |h, height| Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 100., height, anchor: Some(anchor(h)) };
    let page = |fill: usize, words: usize, loose: bool| {
        let mut b: Vec<Block> = (0..fill).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect();
        let mut t = para(&"xxxxxxx ".repeat(words));
        t.prop.widow_control = !loose;
        b.push(Block::Paragraph(t));
        let Block::Paragraph(a) = &mut b[0] else { unreachable!() };
        push_run(a, RunContent::Object(Arc::new(post((RelativeTo::Page, Place::Offset(150.)), 400.))));
        // The lines of the first page, and the words of a whole one and of the second page.
        let p = build(&doc(b));
        let words = |p: &Page| p.texts.iter().filter(|t| &*t.shape.text == "xxxxxxx").map(|t| (t.y * 10.) as i32).collect::<Vec<_>>();
        let all = words(&p[0]);
        let whole = all.first().map_or(0, |y| all.iter().filter(|z| *z == y).count());
        (lines(&p, 'x')[0], whole, p.get(1).map_or(0, |p| words(p).len()))
    };
    let (mut first, mut last) = (false, false);
    for fill in 5..30 {
        for words in 9..30 {
            let (n, whole, rest) = page(fill, words, false);
            assert!(n != 1 && (n == 0 || rest == 0 || rest > whole), "{fill} {words} {n} {whole} {rest}");
            let (n, whole, rest) = page(fill, words, true);
            first |= n == 1;
            last |= n > 1 && rest > 0 && rest <= whole;
        }
    }
    assert!(first && last);
}

/// In a cell too, when what is between two lines is the room of an object.
#[test]
fn in_a_cell_the_first_line_goes_with_the_one_under_an_object() {
    let anchor = Anchor { h: (RelativeTo::Text, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(18.)), fitting: Wrap::Square, side: WrapSide::Both, behind: false, depth: 0, distance: [0.; 4], contour: None };
    let mut split = false;
    for before in 5..26 {
        let mut b: Vec<Block> = (0..before).map(|_| Block::Paragraph(para("a"))).collect();
        let mut t = para(&"xxxxxxxx ".repeat(30));
        t.prop.widow_control = true;
        push_run(&mut t, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 160., height: 40., anchor: Some(anchor.clone()) })));
        b.push(Block::Table(table_of(vec![cell(vec![Block::Paragraph(para("b")), Block::Paragraph(t)]), cell(vec![])])));
        let n = lines(&build(&doc(b)), 'x');
        assert!(n[0] != 1, "{before} {n:?}");
        split |= n.len() > 1 && n[0] > 1;
    }
    assert!(split);
}

/// Letters of no colour of their own are white over what is dark: a cell, a shape or the page.
#[test]
fn automatic_letters_are_seen_over_what_is_behind() {
    const DARK: Color = 0x203864;
    let color = |d: &Document, t: &str| build(d)[0].commands.iter().find_map(|c| match c {
        Command::Text { color, shape, .. } if &*shape.text == t => Some(*color),
        _ => None,
    });
    let p = |t: &str| Block::Paragraph(para(t));
    let shaded = |c: Option<Color>, blocks: Vec<Block>| Cell { background: c, ..cell(blocks) };
    let mut light = para("light");
    light.prop.background = Some(0xFFFF99);
    let mut own = para("own");
    Arc::make_mut(&mut own.chunks[0].prop).color = Some(0x112233);
    let inner = Block::Table(table_of(vec![shaded(None, vec![p("inner")]), shaded(Some(0xFFFFFF), vec![p("paper")])]));
    let dark = shaded(Some(DARK), vec![p("dark"), Block::Paragraph(light), Block::Paragraph(own), inner]);
    let turned = Cell { turn: 1, ..shaded(Some(DARK), vec![p("turned")]) };
    let d = doc(vec![Block::Table(table_of(vec![dark, shaded(None, vec![p("none")]), turned])), p("after")]);
    let want = [("dark", 0xFFFFFF), ("light", 0), ("own", 0x112233), ("inner", 0xFFFFFF), ("paper", 0), ("none", 0), ("turned", 0xFFFFFF), ("after", 0)];
    for (t, c) in want {
        assert_eq!(color(&d, t), Some(c), "{t}");
    }
    // Shapes, on a page that is dark and on one that is not.
    let boxed = |background| Drawing::Rect { blocks: vec![p("boxed")], background, border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: None };
    let figure = |c| Drawing::Figure { geometry: "ellipse".into(), dash: None, background: c, border: None, inside: Some(Box::new(boxed(None))) };
    let art = |fill| Drawing::Art(Box::new(document::art::Art { geometry: Arc::new(ooxml::xml::Node::read(b"<a:prstGeom xmlns:a='a' prst='rect'/>").unwrap()), rotation: 0., flip: (false, false), fill, line: None, inside: Some(Box::new(boxed(None))), warp: None, letters: Default::default(), effects: None }));
    use document::art::Fill;
    let cases = [
        (boxed(None), [0, 0xFFFFFF]), (boxed(Some(DARK)), [0xFFFFFF; 2]), (boxed(Some(0xFFFFFF)), [0; 2]), (figure(Some(DARK)), [0xFFFFFF; 2]), (figure(None), [0, 0xFFFFFF]),
        (art(Some(Fill::Solid(DARK, 1.))), [0xFFFFFF; 2]), (art(Some(Fill::Solid(DARK, 0.2))), [0, 0xFFFFFF]), (art(None), [0, 0xFFFFFF]),
        (art(Some(Fill::Gradient { stops: vec![(0., 0xFFFFFF, 1.), (1., DARK, 1.)], angle: 0., radial: false })), [0; 2]),
        (art(Some(Fill::Gradient { stops: vec![(0., 0x4472C4, 1.), (1., DARK, 1.)], angle: 0., radial: false })), [0xFFFFFF; 2]),
        // By the light it gives, as LibreOffice: the first two are not dark by their levels.
        (boxed(Some(0x4472C4)), [0xFFFFFF; 2]), (boxed(Some(0x808080)), [0xFFFFFF; 2]), (boxed(Some(0xA0A0A0)), [0; 2]),
    ];
    for (i, (drawing, want)) in cases.into_iter().enumerate() {
        let mut a = para("");
        push_run(&mut a, RunContent::Object(Arc::new(Object { around: [0.; 4], map: None, alt: String::new(), width: 100., height: 40., anchor: None, drawing })));
        let mut d = doc(vec![Block::Paragraph(a), p("after")]);
        for (c, page) in want.into_iter().zip([None, Some(DARK)]) {
            d.background = page;
            assert_eq!((color(&d, "boxed"), color(&d, "after")), (Some(c), Some(if page.is_some() { 0xFFFFFF } else { 0 })), "{i}");
        }
    }
}

/// What hangs from the text after a break goes to its page, and what comes before the break stays.
#[test]
fn an_object_after_a_break_goes_with_the_text_after_it() {
    let mut p = para("antes");
    push_run(&mut p, floating(30., 20., 0., Wrap::Square));
    push_run(&mut p, RunContent::PageBreak);
    push_run(&mut p, floating(40., 20., 0., Wrap::Square));
    push_run(&mut p, RunContent::Text("después".into()));
    push_run(&mut p, RunContent::PageBreak);
    push_run(&mut p, floating(50., 20., 0., Wrap::Square));
    let d = doc(vec![Block::Paragraph(para("uno")), Block::Paragraph(p)]);
    let g = build(&d);
    let v: Vec<Vec<f32>> = g.iter().map(|p| p.objects.iter().map(|o| o.bbox[2]).collect()).collect();
    assert_eq!(v, [vec![30.], vec![40.], vec![50.]]);
    // It is beside the text, at the top of the page.
    let top = d.sections[0].margin[0];
    assert!((g[1].objects[0].bbox[1] - top).abs() < 0.1 && word(&g[1], "después").x > 50.);
}

/// What is added to each line goes between them all, whatever their letters, once between two paragraphs, and
/// not over the first one. The numbers are those of LibreOffice with letters of 12 points and one line of 30.
#[test]
fn what_is_added_to_the_lines_is_the_same_for_all() {
    let tops = |added: f32| -> Vec<f32> {
        let blocks = ["one", "two", "three", "four"].iter().enumerate().map(|(k, t)| {
            let mut a = para(t);
            if k == 1 || k == 2 {
                a.prop.line_spacing = LineRule::Added(added);
            }
            if k == 2 {
                Arc::make_mut(&mut a.chunks[0].prop).size = 30.;
            }
            Block::Paragraph(a)
        });
        build(&doc(blocks.collect()))[0].commands.iter().filter_map(|c| if let Command::Text { y, .. } = c { Some(*y) } else { None }).collect()
    };
    let more: Vec<f32> = tops(10.).iter().zip(tops(0.)).map(|(a, b)| ((a - b) * 10.).round() / 10.).collect();
    assert_eq!(more, [0., 10., 20., 30.]);
}

/// It is one for the whole paragraph, also in a cell, where each line is drawn on its own.
#[test]
fn a_gradient_goes_over_the_whole_paragraph() {
    let shade = |stops: Vec<(f32, u32)>| Some(Arc::new(ooxml::shade::Gradient::new(stops, ooxml::shade::Kind::Linear(90.)).unwrap()));
    let mut p = para(&"word ".repeat(60));
    p.prop.gradient = shade(vec![(0., 0xFF0000), (1., 0x0000FF)]);
    p.prop.background = p.prop.gradient.as_ref().map(|g| g.mean());
    let cell = Cell { columns: 1, union: UnionV::No, blocks: vec![Block::Paragraph(p.clone())], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, width: None, turn: 0 };
    let table = Table { grid: vec![150.], rows: vec![Row { cells: vec![cell], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None };
    for (b, one) in [(Block::Paragraph(p), true), (Block::Table(table), false)] {
        let page = build(&doc(vec![b])).remove(0);
        let all: Vec<_> = page.commands.iter().filter_map(|c| if let Command::Figure(f) = c { Some(f) } else { None }).collect();
        assert_eq!(all.len() == 1, one);
        let ys = |f: &render::Figure| f.contours[0].0.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        let (top, bottom) = (ys(all[0]).0, ys(all[all.len() - 1]).1);
        assert!(bottom - top > 30.);
        for f in &all {
            let Some(render::Paint::Linear { a, b, .. }) = &f.fill else { panic!("{f:?}") };
            assert!((a.1 - top).abs() < 0.1 && (b.1 - bottom).abs() < 0.1, "{a:?} {b:?} {top} {bottom}");
        }
    }
}

/// After a column break at the end of a paragraph there is the line of its end, as in LibreOffice;
/// not after a page break.
#[test]
fn the_end_of_a_paragraph_after_a_column_break() {
    let place = |brk: RunContent, text: &str| {
        let mut p = super::tests::para("one");
        p.prop.after = 20.;
        p.chunks.push(Run { prop: p.end.clone(), content: brk });
        if !text.is_empty() {
            p.chunks.push(Run { prop: p.end.clone(), content: RunContent::Text(text.into()) });
        }
        let s = Section { width: 400., height: 400., margin: [40.; 4], columns: 2, column_gap: 20., blocks: vec![Block::Paragraph(p), Block::Paragraph(super::tests::para("two"))], ..Default::default() };
        let v = layout(&Document { sections: vec![s], default_tab: 36., ..Default::default() }, &mut Fonts::default());
        let t = v.last().unwrap().texts.iter().find(|t| &*t.shape.text == "two").unwrap().clone();
        (v.len(), t.x, t.y, t.h)
    };
    let (n, x, y, h) = place(RunContent::ColumnBreak, "");
    assert!((n, x) == (1, 210.) && (y - 60. - h).abs() < 0.1, "{y} {h}");
    assert_eq!(place(RunContent::ColumnBreak, "more"), (n, x, y, h));
    assert_eq!(place(RunContent::PageBreak, "").2, 40.);
}

/// The least space says how much they shrink, whatever the document does; the wanted one, which words fit.
#[test]
fn a_paragraph_says_how_much_its_spaces_change() {
    let mut a = para("aa aa aa aa aa aa aa aa aa aa bbbbbbbbb cc");
    a.prop.align = Align::Justified;
    let mut d = doc(vec![Block::Paragraph(a.clone())]);
    let natural = build(&d);
    let b = word(&natural[0], "bbbbbbbbb");
    let space = {
        let v: Vec<_> = natural[0].texts.iter().filter(|t| &*t.shape.text == "aa").take(2).collect();
        v[1].x - v[0].x - v[0].w
    };
    let mut first = |min, wanted, less: f32, shrink| {
        a.prop.word_spaces = Some(WordSpaces { min, wanted, max: 0 });
        d.sections[0].blocks = vec![Block::Paragraph(a.clone())];
        d.sections[0].width = b.x + b.w + 20. - less * space;
        d.shrink_spaces = shrink;
        let p = build(&d);
        let b = word(&p[0], "bbbbbbbbb");
        assert!(b.x + b.w < d.sections[0].width - 19.9);
        b.y < 21.
    };
    // Ten spaces. A quarter of them is two and a half.
    assert!(first(75, 0, 2., false) && !first(75, 0, 3., false));
    assert!(first(50, 0, 3., false) && !first(100, 0, 0.5, true));
    assert!(first(0, 60, 3.5, false) && !first(0, 60, 4.5, false));
    assert!(!first(0, 150, -4., false) && first(0, 150, -6., false));
}

/// Marks of emphasis: one for each letter, over or under it, in a line with room for them.
#[test]
fn marks_of_emphasis() {
    let look = |k: Emphasis| {
        let mut p = para("ab c");
        Arc::make_mut(&mut p.chunks[0].prop).fx.emphasis = k;
        let d = doc(vec![Block::Paragraph(p), Block::Paragraph(para("dos"))]);
        let p = build(&d).remove(0);
        let marks: Vec<f32> = p.commands.iter().filter_map(|c| if let render::Command::Figure(f) = c { Some(f.contours[0].0[0].1) } else { None }).collect();
        (marks, word(&p, "dos").y, word(&p, "ab").y)
    };
    let (none, two, one) = look(Emphasis::None);
    assert!(none.is_empty());
    for k in [Emphasis::Dot, Emphasis::Comma, Emphasis::Circle, Emphasis::Under] {
        let (marks, y, _) = look(k);
        assert_eq!(marks.len(), 3, "{k:?}");
        assert!((y - two - (two - one) / 4.).abs() < 1., "{k:?}: {y} {two} {one}");
        assert!(marks.iter().all(|m| *m > 19. && *m < y), "{k:?} {marks:?}");
    }
    assert!(look(Emphasis::Under).0[0] > look(Emphasis::Dot).0[0] + 10.);
}

/// `w:display`: the borders only on the first page of the section, or on the others.
#[test]
fn borders_of_the_first_page_alone() {
    let mut d = doc((0..200).map(|i| Block::Paragraph(para(&format!("l{i}")))).collect());
    d.sections[0].borders = [Some(Side { thickness: 2., color: 0xE6E6FF, style: BorderStyle::Simple, space: 0. }); 4];
    for (on, seen) in [(None, [true, true]), (Some(true), [true, false]), (Some(false), [false, true])] {
        d.sections[0].borders_on_first = on;
        let p = build(&d);
        assert!(p.len() > 2);
        let drawn = |i: usize| p[i].commands.iter().any(|o| matches!(o, Command::Rect { color, .. } | Command::Line { color, .. } if *color == 0xE6E6FF));
        assert_eq!([drawn(0), drawn(1)], seen, "{on:?}");
        assert_eq!(drawn(2), seen[1]);
    }
}

/// A picture as the sign of a list: it takes the place of the text, and it is not an object of it.
#[test]
fn the_picture_of_a_bullet() {
    let mut a = para("uno");
    let prop = a.end.clone();
    let drawing = Drawing::Line { thickness: 1., color: 0x123456, rise: false };
    let o = Object { around: [0.; 4], map: None, alt: String::new(), width: 12., height: 12., anchor: None, drawing };
    a.mark = Some(Mark { text: "•".into(), picture: Some(Arc::new(o)), number: (0, 0), prop, align: Align::Left, tab: false, space: false });
    let p = build(&doc(vec![Block::Paragraph(a)])).remove(0);
    assert!(!p.commands.is_empty());
    assert!(p.objects.is_empty() && !p.texts.iter().any(|t| t.shape.text.contains('•')));
    let t = p.texts.iter().find(|t| &*t.shape.text == "uno").unwrap();
    assert!((t.x - 20. - 12.).abs() < 0.1, "{}", t.x);
}

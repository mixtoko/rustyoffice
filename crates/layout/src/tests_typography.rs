use super::*;
use document::typography::{DropCap, LineNumbers};
use document::*;

fn par_in(t: &str, lang: u16) -> Paragraph {
    let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., lang, ..Default::default() });
    let mut p = Paragraph { end: prop.clone(), ..Default::default() };
    if !t.is_empty() {
        p.chunks.push(Run { prop, content: RunContent::Text(t.into()) });
    }
    p
}
fn doc(b: Vec<Block>) -> Document {
    Document { sections: vec![Section { width: 300., height: 400., margin: [20.; 4], blocks: b, ..Default::default() }], default_tab: 36., ..Default::default() }
}
fn lay(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
fn hyphens(p: &[Page]) -> usize {
    p.iter().flat_map(|p| &p.commands).filter(|o| matches!(o, render::Command::Text { shape, .. } if &*shape.text == "-")).count()
}
fn words(p: &[Page]) -> String {
    p.iter().map(|p| p.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn install_patterns() -> u16 {
    let h = spellcheck::hyphen::Hyphenator::parse(b"UTF-8\n1ta\n1pa\n1ma\n1ra\n1ca\n".to_vec()).unwrap();
    spellcheck::hyphen::install("qx-QX", h);
    document::lang::number("qx-QX")
}

#[test]
fn hyphenation_splits_long_words_only_when_on() {
    let lang = install_patterns();
    let text = "acaparamaratapatacara ".repeat(30);
    let mut q = par_in(&text, lang);
    q.prop.align = Align::Justified;
    let mut d = doc(vec![Block::Paragraph(q.clone())]);
    assert_eq!(hyphens(&lay(&d)), 0);
    d.hyphenation = true;
    let p = lay(&d);
    assert!(hyphens(&p) > 3, "{}", hyphens(&p));
    // The text of the page is still the document's: the hyphens are only drawn.
    assert_eq!(words(&p), text.trim());
    // Lines end close to the margin and never beyond it.
    for t in p.iter().flat_map(|p| &p.texts) {
        assert!(t.x + t.w <= 280.5, "{} {}", t.x, t.w);
    }
    // The paragraph can refuse it.
    let mut r = q.clone();
    r.prop.no_hyphenation = true;
    d.sections[0].blocks = vec![Block::Paragraph(r)];
    assert_eq!(hyphens(&lay(&d)), 0);
}

/// A text that does not say its language is split as the one it is in, whatever the preferences say.
#[test]
fn an_undeclared_text_is_split_in_its_language() {
    // Polish, that no test nor computer has as the usual one: split before every `ta`.
    let h = spellcheck::hyphen::Hyphenator::parse(b"UTF-8\n1ta\n".to_vec()).unwrap();
    spellcheck::hyphen::install("pl-PL", h);
    let text = "nie jest to tylko dla tego kto przez lata potatatatatatata oraz by\u{142}a ju\u{17c} po tym jak si\u{119} ".repeat(20);
    let mut d = doc(vec![Block::Paragraph(par_in(&text, 0))]);
    d.hyphenation = true;
    assert!(hyphens(&lay(&d)) > 0);
}

/// It went by the mark of the end of the paragraph, which an ODT does not keep: it was other when opened again.
#[test]
fn a_drop_cap_is_as_tall_as_the_lines_beside_it() {
    let mut frame = par_in("L", 0);
    frame.prop.drop_cap = Some(DropCap { lines: 3, distance: 4., margin: false });
    let mut body = par_in(&"orem ipsum dolor sit amet consectetur ".repeat(12), 0);
    let mut size = |end: f32| {
        body.end = Arc::new(PropC { size: end, ..(*body.end).clone() });
        let p = lay(&doc(vec![Block::Paragraph(frame.clone()), Block::Paragraph(body.clone())]));
        p[0].commands.iter().find_map(|o| match o {
            render::Command::Text { size, shape, .. } if &*shape.text == "L" => Some(*size),
            _ => None,
        })
    };
    let own = size(12.).unwrap();
    assert_eq!([size(8.), size(30.)], [Some(own); 2]);
}

#[test]
fn drop_cap_pushes_the_first_lines() {
    let mut frame = par_in("L", 0);
    frame.id = 7;
    frame.prop.drop_cap = Some(DropCap { lines: 3, distance: 4., margin: false });
    let body = par_in(&"orem ipsum dolor sit amet consectetur ".repeat(12), 0);
    let d = doc(vec![Block::Paragraph(frame), Block::Paragraph(body)]);
    let p = lay(&d);
    let big = p[0].commands.iter().find_map(|o| match o {
        render::Command::Text { size, shape, x, .. } if &*shape.text == "L" => Some((*size, *x)),
        _ => None,
    });
    let (size, x) = big.expect("the letter is drawn");
    assert!(size > 30., "{size}");
    assert!((x - 20.).abs() < 0.5);
    let mut ys: Vec<f32> = p[0].texts.iter().filter(|t| t.source.p != 7).map(|t| t.y).collect();
    ys.dedup();
    let left = |y: f32| p[0].texts.iter().filter(|t| t.y == y && t.source.p != 7).map(|t| t.x).fold(f32::MAX, f32::min);
    for y in &ys[..3] {
        assert!(left(*y) > 40., "{}", left(*y));
    }
    assert!((left(ys[3]) - 20.).abs() < 0.5);
    // The letter can be clicked: it is the text of its own paragraph.
    assert!(p[0].texts.iter().any(|t| t.source.p == 7 && &*t.shape.text == "L"));
    assert_eq!(words(&p).chars().next(), Some('L'));
}

#[test]
fn line_numbers_in_the_margin() {
    let mut d = doc(vec![Block::Paragraph(par_in(&"palabra ".repeat(80), 0))]);
    d.sections[0].line_numbers = Some(LineNumbers { count_by: 2, ..Default::default() });
    let p = lay(&d);
    let nums: Vec<String> = p[0].commands.iter().filter_map(|o| match o {
        render::Command::Text { shape, x, .. } if *x < 20. => Some(shape.text.to_string()),
        _ => None,
    }).collect();
    assert!(nums.len() >= 3);
    assert_eq!(&nums[..3], ["2", "4", "6"]);
    // Not part of the text.
    assert!(!words(&p).contains('2'));
}

/// A section that begins in the middle of a page has its own numbers, or none.
#[test]
fn a_section_in_the_same_page_has_its_own_line_numbers() {
    use document::typography::LineRestart;
    let numbers = |a: Option<LineNumbers>, b: Option<LineNumbers>| {
        let mut d = doc(vec![Block::Paragraph(par_in(&"palabra ".repeat(30), 0))]);
        let mut second = doc(vec![Block::Paragraph(par_in(&"palabra ".repeat(80), 0))]).sections.remove(0);
        second.start = document::Start::Continuous;
        (d.sections[0].line_numbers, second.line_numbers) = (a, b);
        d.sections.push(second);
        lay(&d).iter().map(|p| p.commands.iter().filter_map(|o| match o {
            render::Command::Text { shape, x, .. } if *x < 20. => shape.text.parse::<u32>().ok(),
            _ => None,
        }).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let every = |restart| Some(LineNumbers { restart, ..Default::default() });
    let (first, second) = (numbers(every(LineRestart::Page), None)[0].len() as u32, numbers(None, every(LineRestart::Page)));
    assert!(first > 1 && second[0].len() > 1);
    assert_eq!(second[0], (1..=second[0].len() as u32).collect::<Vec<_>>());
    // One after the other, and beginning again in each one.
    let on = numbers(every(LineRestart::Continuous), every(LineRestart::Continuous)).concat();
    assert_eq!(on, (1..=on.len() as u32).collect::<Vec<_>>());
    let again = numbers(every(LineRestart::Section), every(LineRestart::Section)).concat();
    assert_eq!(again, (1..=first).chain(1..=again.len() as u32 - first).collect::<Vec<_>>());
}

#[test]
fn unequal_columns_have_their_widths() {
    let mut d = doc(vec![Block::Paragraph(par_in(&"palabra ".repeat(400), 0))]);
    let s = &mut d.sections[0];
    s.columns = 2;
    s.column_widths = vec![(60., 20.), (180., 0.)];
    let p = lay(&d);
    let xs: Vec<f32> = p[0].texts.iter().map(|t| t.x).collect();
    let second = xs.iter().copied().filter(|x| *x > 85.).fold(f32::MAX, f32::min);
    assert!((second - 100.).abs() < 0.5, "{second}");
    assert!(p[0].texts.iter().filter(|t| t.x < 90.).all(|t| t.x + t.w <= 80.5));
}

#[test]
fn live_fields_show_the_document_data() {
    let mut q = par_in("De ", 0);
    q.chunks.push(Run { prop: q.end.clone(), content: RunContent::Field(Arc::new(fields::Field { kind: fields::LiveField::Title, cached: "viejo".into(), case: None })) });
    let mut d = doc(vec![Block::Paragraph(q)]);
    d.field_data.title = "Informe anual".into();
    assert_eq!(words(&lay(&d)), "De Informe anual");
}

/// Those of LibreOffice: the next page, two more, the one before; with none there, nothing.
#[test]
fn the_number_of_a_page_near_this_one() {
    let field = |i: &str| {
        let kind = fields::parse(&format!(" ADDIN RustyOffice.OdfField \"text:page-number\" {i} ")).unwrap();
        RunContent::Field(Arc::new(fields::Field { kind, cached: "99".into(), case: None }))
    };
    let page = |id: u32| {
        let mut p = par_in("p", 0);
        p.id = id;
        p.prop.page_break_before = id > 1;
        let all = [r#""text:select-page=next""#, r#""text:select-page=current" "text:page-adjust=2" "style:num-format=I""#, r#""text:select-page=previous" "text:page-adjust=-1""#];
        for i in all {
            for c in [RunContent::Text("/".into()), field(i)] {
                p.chunks.push(Run { prop: p.end.clone(), content: c });
            }
        }
        Block::Paragraph(p)
    };
    let shown = |d: &Document| lay(d).iter().map(|p| words(std::slice::from_ref(p))).collect::<Vec<_>>();
    let mut d = doc((1..4).map(page).collect());
    assert_eq!(shown(&d), ["p/2/III/", "p/3//0", "p///1"]);
    d.sections[0].page_num_start = Some(5);
    assert_eq!(shown(&d), ["p/6/VII/3", "p/7/VIII/4", "p/8/IX/5"]);
    d.sections[0].page_num_start = Some(1);
    assert_eq!(shown(&d), ["p/2/III/", "p/3/IV/0", "p/4/V/1"]);
}

/// A page number and how many there are with a format of their own, whatever that of the section is.
#[test]
fn page_numbers_in_their_own_format() {
    let field = |i: &str| RunContent::Field(Arc::new(fields::Field { kind: fields::parse(i).unwrap(), cached: "99".into(), case: None }));
    let page = |id: u32| {
        let mut p = par_in("p", 0);
        p.id = id;
        p.prop.page_break_before = id > 1;
        for c in [RunContent::PageNum, field(" PAGE \\* roman "), field(" PAGE \\* Arabic \\* MERGEFORMAT "), field(" NUMPAGES \\* ROMAN "), RunContent::PageCount] {
            for c in [RunContent::Text("/".into()), c] {
                p.chunks.push(Run { prop: p.end.clone(), content: c });
            }
        }
        Block::Paragraph(p)
    };
    let mut d = doc((1..5).map(page).collect());
    d.sections[0].page_num_format = "upperLetter".into();
    let shown: Vec<_> = lay(&d).iter().map(|p| words(std::slice::from_ref(p))).collect();
    assert_eq!(shown, ["p/A/i/1/IV/4", "p/B/ii/2/IV/4", "p/C/iii/3/IV/4", "p/D/iv/4/IV/4"]);
    // The plain ones, and those that are words, are not fields of these.
    for i in ["PAGE", "NUMPAGES", "NUMPAGES \\* Arabic", "PAGE \\* MERGEFORMAT", "NUMPAGES \\* CardText", "NUMPAGES \\* Hex"] {
        assert!(fields::parse(i).is_none(), "{i}");
    }
}

/// A frame of Word: its paragraphs go together where it says, and the text goes round them.
#[test]
fn frames_have_a_place_of_their_own() {
    use document::typography::Frame;
    let frame = Frame { h: (RelativeTo::Page, Place::Aligned(1.)), v: (RelativeTo::Page, Place::Offset(50.)), width: Some(100.), height: 0., exact: false, distance: [5., 0.], fitting: Wrap::Square };
    let framed = |t: &str, id: u32, f: &Frame| {
        let mut p = par_in(t, 0);
        p.id = id;
        p.prop.frame = Some(Arc::new(f.clone()));
        Block::Paragraph(p)
    };
    let mut body = par_in(&"lorem ipsum dolor sit amet ".repeat(20), 0);
    body.id = 9;
    let blocks = |f: &Frame| vec![framed("Uno", 1, f), framed("Dos", 2, f), Block::Paragraph(body.clone())];
    let p = lay(&doc(blocks(&frame)));
    let at = |p: &[Page], id: u32| p[0].texts.iter().find(|t| t.source.p == id).map(|t| (t.x, t.y)).unwrap();
    let (a, b) = (at(&p, 1), at(&p, 2));
    assert!((a.0 - 200.).abs() < 0.5 && (a.1 - 50.).abs() < 2. && a.0 == b.0 && b.1 > a.1 + 8., "{a:?} {b:?}");
    // The text starts where it would without it, and the lines beside it are shorter.
    assert!((at(&p, 9).1 - 20.).abs() < 2.);
    let end = |y0: f32, y1: f32| p[0].texts.iter().filter(|t| t.source.p == 9 && t.y > y0 && t.y < y1).map(|t| t.x + t.w).fold(0f32, f32::max);
    assert!(end(50., 60.) <= 195.5 && end(100., 200.) > 210., "{} {}", end(50., 60.), end(100., 200.));
    // As wide as its text, and nothing beside it.
    let alone = Frame { h: (RelativeTo::Text, Place::Offset(0.)), v: (RelativeTo::Text, Place::Offset(0.)), width: None, height: 60., fitting: Wrap::TopAndBottom, ..frame.clone() };
    let p = lay(&doc(blocks(&alone)));
    assert!((at(&p, 9).1 - 80.).abs() < 2., "{:?}", at(&p, 9));
    // In a header, at the right of the margin.
    let mut d = doc(vec![Block::Paragraph(body.clone())]);
    let number = Frame { h: (RelativeTo::Margin, Place::Aligned(1.)), v: (RelativeTo::Text, Place::Offset(0.)), width: None, ..frame };
    d.sections[0].header_dist = 5.;
    d.sections[0].headers[0] = Some(vec![framed("7", 3, &number), Block::Paragraph(par_in("Cabecera", 0))].into());
    let p = lay(&d);
    let t = p[0].texts.iter().find(|t| &*t.shape.text == "7").unwrap();
    assert!((t.x + t.w - 280.).abs() < 1.5 && t.y < 10., "{} {}", t.x, t.y);
}

/// Wider letters take more room, everywhere the same: where they are drawn and where the cursor goes.
#[test]
fn stretched_letters_are_measured_as_drawn() {
    let words = "unas letras de ancho distinto ".repeat(12);
    let lay_as = |stretch: u16| {
        let prop = Arc::new(PropC { font: "Carlito".into(), size: 12., fx: LetterFx { stretch, ..Default::default() }, ..Default::default() });
        lay(&doc(vec![Block::Paragraph(Paragraph { end: prop.clone(), chunks: vec![Run { prop, content: RunContent::Text(words.clone()) }], ..Default::default() })]))
    };
    let first = |p: &[Page]| p[0].texts[0].shape.width;
    let lines = |p: &[Page]| {
        let mut v: Vec<i32> = p.iter().flat_map(|p| p.texts.iter().map(|t| t.y as i32)).collect();
        v.dedup();
        v.len()
    };
    let (normal, wide, narrow) = (lay_as(100), lay_as(200), lay_as(50));
    assert!((first(&wide) / first(&normal) - 2.).abs() < 0.01 && (first(&narrow) / first(&normal) - 0.5).abs() < 0.01);
    assert!(lines(&narrow) < lines(&normal) && lines(&normal) * 3 / 2 < lines(&wide), "{} {} {}", lines(&narrow), lines(&normal), lines(&wide));
    for p in [&normal, &wide, &narrow] {
        let right = p[0].width - 20. + 0.5;
        for t in p.iter().flat_map(|p| &p.texts) {
            let last = t.shape.glyphs.last().map_or(0., |g| g.x + g.advance);
            assert!(t.shape.text.trim().is_empty() || t.x + last * t.size <= right + 40., "{}", t.shape.text);
            assert!((last - t.shape.width).abs() < 0.01);
        }
    }
    // The limits of the format, in time.
    let clock = testdir::CpuTimer::start();
    for s in [1, 600] {
        assert!(!lay_as(s).is_empty());
    }
    assert!(clock.elapsed().as_secs() < 5);
}

/// Paragraphs with the same borders share a box, with a line between them if the document says so;
/// its shadow only goes round the whole box.
#[test]
fn line_between_paragraphs_and_shadow_of_the_box() {
    use render::Command;
    let line = |space: f32| Some(Side { thickness: 1., color: 7, style: BorderStyle::Simple, space });
    let lay_as = |between: Option<Side>, shadow: bool| {
        let v = (0..3).map(|_| {
            let mut p = par_in("texto", 0);
            p.prop.borders = [line(4.), line(20.), line(9.), line(4.)];
            (p.prop.border_between, p.prop.border_shadow) = (between, shadow);
            Block::Paragraph(p)
        });
        lay(&doc(v.collect()))
    };
    let across = |p: &[Page]| p[0].commands.iter().filter_map(|c| if let Command::Line { x0, x1, y0, y1, .. } = c { (y0 == y1).then_some((*x0, *x1, *y0)) } else { None }).collect::<Vec<_>>();
    let shade = |p: &[Page]| p[0].commands.iter().filter(|c| matches!(c, Command::Rect { color: 0x808080, .. })).count();
    let plain = lay_as(None, false);
    let v = across(&plain);
    assert_eq!((v.len(), shade(&plain)), (2, 0));
    // Each side as far from the text as it says.
    assert_eq!((v[0].0, v[0].1), (16., 300.));
    let p = lay_as(line(3.), true);
    let w = across(&p);
    // The three pieces of the right side and the one below.
    assert_eq!((w.len(), shade(&p)), (4, 4));
    assert!((w[3].2 - w[0].2) - (v[1].2 - v[0].2) - 2. * (3. + 3. + 1.) < 0.1, "{v:?} {w:?}");
}

#[test]
fn a_deleted_drop_cap_goes_with_the_changes_hidden() {
    let mut frame = par_in("H", 0);
    frame.id = 7;
    frame.prop.drop_cap = Some(DropCap { lines: 3, distance: 4., margin: false });
    let mut new = frame.chunks[0].clone();
    new.content = RunContent::Text("S".into());
    frame.chunks.push(new);
    let gone = Revision { kind: RevisionKind::Deleted, author: "Eva".into(), date: "".into() };
    Arc::make_mut(&mut frame.chunks[0].prop).change = Some(Arc::new(gone));
    let mut d = doc(vec![Block::Paragraph(frame), Block::Paragraph(par_in("abía una vez", 0))]);
    let letters = |d: &Document| lay(d)[0].texts.iter().find(|t| t.source.p == 7).map(|t| (t.shape.text.to_string(), t.source.begin)).unwrap();
    d.show_changes = true;
    assert_eq!(letters(&d), ("HS".into(), 0));
    d.show_changes = false;
    assert_eq!(letters(&d), ("S".into(), 1));
}

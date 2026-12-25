//! The last line of a justified paragraph, and what the letters have beyond their font.
use super::*;
use document::*;

fn prop() -> PropC {
    PropC { font: "Carlito".into(), size: 12., ..Default::default() }
}
fn run(t: &str, prop: PropC) -> Run {
    Run { prop: Arc::new(prop), content: RunContent::Text(t.into()) }
}
fn doc(chunks: Vec<Run>, align: Align) -> Document {
    let mut p = Paragraph { end: Arc::new(prop()), chunks, ..Default::default() };
    p.prop.align = align;
    Document { sections: vec![Section { width: 300., height: 400., margin: [20.; 4], blocks: vec![Block::Paragraph(p)], ..Default::default() }], default_tab: 36., ..Default::default() }
}
fn lay(d: &Document) -> Vec<Page> {
    layout(d, &mut Fonts::default())
}
/// Where each line begins and ends.
fn lines(d: &Document) -> Vec<(f32, f32)> {
    let mut v: Vec<(f32, f32, f32)> = vec![];
    for t in lay(d).iter().flat_map(|p| &p.texts).filter(|t| !t.shape.text.trim().is_empty()) {
        match v.last_mut() {
            Some(l) if (l.0 - t.y).abs() < 1. => l.2 = l.2.max(t.x + t.w),
            _ => v.push((t.y, t.x, t.x + t.w)),
        }
    }
    v.into_iter().map(|l| (l.1, l.2)).collect()
}

#[test]
fn the_last_line_is_spread_centred_or_left_alone() {
    let text = "una palabra detras de otra ".repeat(5) + "y el final";
    let ends = |a| {
        let v = lines(&doc(vec![run(&text, prop())], a));
        assert!(v.len() > 2);
        // All but the last reach from side to side.
        assert!(v[..v.len() - 1].iter().all(|l| (l.0 - 20.).abs() < 0.5 && (l.1 - 280.).abs() < 1.), "{v:?}");
        *v.last().unwrap()
    };
    let plain = ends(Align::Justified);
    assert!((plain.0 - 20.).abs() < 0.5 && plain.1 < 250., "{plain:?}");
    let all = ends(Align::JustifiedAll);
    assert!((all.0 - 20.).abs() < 0.5 && (all.1 - 280.).abs() < 1., "{all:?}");
    let centred = ends(Align::JustifiedCenter);
    assert!((centred.0 + centred.1 - 300.).abs() < 1. && ((centred.1 - centred.0) - (plain.1 - plain.0)).abs() < 0.5, "{centred:?} {plain:?}");
}

#[test]
fn a_single_word_stays_where_it_begins() {
    let v = lines(&doc(vec![run("sola", prop())], Align::JustifiedAll));
    assert!((v[0].0 - 20.).abs() < 0.5 && v[0].1 < 60., "{v:?}");
}

fn with(f: impl FnOnce(&mut PropC)) -> PropC {
    let mut c = prop();
    f(&mut c);
    c
}

#[test]
fn the_features_of_a_font_change_its_letters() {
    let glyphs = |x: Option<&str>| {
        let d = doc(vec![run("1234 ABC", with(|c| c.features = x.map(Into::into)))], Align::Left);
        let v: Vec<u16> = lay(&d).iter().flat_map(|p| &p.commands).filter_map(|c| if let render::Command::Text { shape, .. } = c { Some(shape.glyphs.iter().map(|g| g.id).collect::<Vec<_>>()) } else { None }).flatten().collect();
        v
    };
    let plain = glyphs(None);
    assert_eq!((glyphs(Some("lnum")), plain.len()), (plain.clone(), 7));
    let old = glyphs(Some("onum"));
    assert!(old[..4] != plain[..4] && old[4..] == plain[4..]);
    assert_eq!(glyphs(Some("!onum")), old);
}

#[test]
fn transparent_letters_and_their_lines() {
    let c = with(|c| {
        c.fx.opacity = 40;
        c.underline = Some(Underline::Simple);
    });
    let p = lay(&doc(vec![run("clara", c)], Align::Left));
    let c = &p[0].commands;
    assert!(c.iter().any(|c| matches!(c, render::Command::Text { shape, .. } if shape.look.opacity == 40)));
    assert!(c.iter().any(|c| matches!(c, render::Command::Overlay { alpha, h, .. } if (*alpha - 0.4).abs() < 0.01 && *h < 2.)));
}

#[test]
fn turned_letters_take_what_they_are_high() {
    let page = |turn: u16| lay(&doc(vec![run("antes ", prop()), run("girado", with(|c| c.fx.turn = turn)), run(" fin", prop())], Align::Left)).remove(0);
    let flat = page(0);
    let find = |p: &Page, s: &str| p.texts.iter().find(|t| &*t.shape.text == s).cloned().unwrap();
    let wide = find(&flat, "girado").w;
    for (turn, way) in [(90, -1), (270, 1)] {
        let p = page(turn);
        let t = find(&p, "girado");
        assert_eq!(t.turn, way);
        assert!((t.h - wide).abs() < 0.5 && (t.w - find(&flat, "girado").h).abs() < 0.5, "{t:?}");
        // What follows begins after it, with room for its height only, in the middle of its length.
        let next = find(&p, "fin");
        assert!(next.x < find(&flat, "fin").x && next.x >= t.x + t.w - 0.01);
        assert!((next.y + next.h / 2. - t.y - t.h / 2.).abs() < 1.5, "{next:?} {t:?}");
        assert!(p.commands.iter().any(|c| matches!(c, render::Command::Text { rotation, shape, .. } if &*shape.text == "girado" && rotation.abs() == 90. && (*rotation > 0.) == (turn == 90))));
        assert!(t.y >= 19.9, "{t:?}");
    }
    // A long one goes in several pieces, and none is higher than a page.
    let p = lay(&doc(vec![run(&"palabra ".repeat(200), with(|c| c.fx.turn = 90))], Align::Left));
    assert!(p.iter().flat_map(|p| &p.texts).filter(|t| t.turn != 0).count() == 400);
}

#[test]
fn lines_of_whole_rows_of_the_grid() {
    let at = |grid: f32, change: &dyn Fn(&mut Paragraph)| {
        let mut d = doc(vec![run("uno", prop())], Align::Left);
        d.sections[0].grid = grid;
        let Block::Paragraph(p) = d.sections[0].blocks[0].clone() else { panic!() };
        let mut q = p.clone();
        change(&mut q);
        d.sections[0].blocks = vec![Block::Paragraph(p.clone()), Block::Paragraph(q), Block::Paragraph(p)];
        let v = lay(&d);
        let t: Vec<_> = v[0].texts.iter().filter(|t| !t.shape.text.is_empty()).map(|t| (t.y, t.h)).collect();
        t.windows(2).map(|w| w[1].0 - w[0].0).collect::<Vec<_>>()
    };
    let near = |a: Vec<f32>, b: [f32; 2]| assert!(a.len() == 2 && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.06), "{a:?} {b:?}");
    let (free, tall) = (at(0., &|_| {})[0], |v: f32| at(20., &move |p| p.prop.line_spacing = LineRule::Multiple(v)));
    assert!(free < 20.);
    near(at(20., &|_| {}), [20., 20.]);
    near(tall(1.5), [20., 30.]);
    near(tall(0.8), [20., 20.]);
    near(at(20., &|p| p.prop.line_spacing = LineRule::Exact(15.)), [20., 15.]);
    near(at(20., &|p| p.prop.line_spacing = LineRule::AtLeast(25.)), [20., 25.]);
    near(at(20., &|p| p.prop.no_grid = true), [20., free]);
    near(at(free / 2. + 0.5, &|_| {}), [free + 1., free + 1.]);
}

#[test]
fn the_grid_of_the_page_in_tables_and_turned_letters() {
    let one = |t: &str| doc(vec![run(t, prop())], Align::Left).sections[0].blocks.remove(0);
    let table = |blocks: Vec<Block>| Block::Table(super::tests::table(vec![Row { cells: vec![super::tests::cell(blocks)], ..Default::default() }]));
    let rows = |grid: f32, all: bool| {
        let mut d = doc(vec![run("x", prop())], Align::Left);
        d.sections[0].grid = grid;
        d.grid_in_tables = all;
        d.sections[0].blocks = vec![table(vec![one("a"), one("b"), table(vec![one("c"), one("d")])]), one("e"), one("f")];
        let y: Vec<f32> = lay(&d)[0].texts.iter().filter(|t| !t.shape.text.is_empty()).map(|t| t.y).collect();
        assert_eq!(y.len(), 6);
        [y[1] - y[0], y[3] - y[2], y[5] - y[4]]
    };
    let near = |a: [f32; 3], b: [f32; 3]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.06), "{a:?} {b:?}");
    let free = rows(0., false)[0];
    near(rows(30., false), [free, free, 30.]);
    near(rows(30., true), [30.; 3]);
    // The width of what is turned is that of its letters.
    let next = |grid: f32| {
        let mut d = doc(vec![run("antes ", prop()), run("girado", with(|c| c.fx.turn = 90)), run(" fin", prop())], Align::Left);
        d.sections[0].grid = grid;
        lay(&d)[0].texts.iter().find(|t| &*t.shape.text == "fin").unwrap().x
    };
    assert!((next(0.) - next(40.)).abs() < 0.01);
}

/// The grid is of the text of the body: LibreOffice leaves the rest without it.
#[test]
fn no_grid_in_headers_notes_and_what_ends_the_document() {
    let two = |a: &str, b: &str| [a, b].map(|t| doc(vec![run(t, prop())], Align::Left).sections[0].blocks.remove(0)).to_vec();
    let lines = |grid: f32| {
        let note = |a, b, final_| Note { mark: "1".into(), blocks: two(a, b), final_, id: a.into() };
        let mut d = doc(vec![run("x", prop()), Run { prop: Arc::new(prop()), content: RunContent::Note(0) }], Align::Left);
        d.notes = vec![note("a", "b", false), note("c", "d", true)];
        d.sections[0].grid = grid;
        d.sections[0].header_dist = 2.;
        d.sections[0].headers[0] = Some(Arc::new(two("e", "f")));
        d.sections[0].blocks.extend(two("g", "h"));
        let p = lay(&d);
        let y = |s: &str| p[0].texts.iter().find(|t| &*t.shape.text == s).unwrap_or_else(|| panic!("{s}")).y;
        [("a", "b"), ("c", "d"), ("e", "f"), ("g", "h")].map(|(a, b)| y(b) - y(a))
    };
    let (free, on) = (lines(0.), lines(30.));
    assert!((0..3).all(|i| (free[i] - on[i]).abs() < 0.06) && (on[3] - 30.).abs() < 0.06, "{free:?} {on:?}");
}

/// What a multiple line spacing adds is of the letters of the line, whatever the size of the mark at
/// the end of the paragraph, and never of the picture.
#[test]
fn multiple_lines_with_an_object_and_on_a_grid() {
    let gap = |grid: f32, plus: bool, m: f32, object: f32| {
        let big = with(|c| c.size = 16.);
        let object = Object { around: [0.; 4], map: None, alt: String::new(), drawing: Drawing::Stub("x".into()), width: 30., height: object, anchor: None };
        let mut d = doc(vec![run("a", big.clone())], Align::Left);
        d.sections[0].grid = grid;
        d.grid_plus_text = plus;
        let Block::Paragraph(p) = d.sections[0].blocks[0].clone() else { panic!() };
        let mut q = p.clone();
        q.prop.line_spacing = LineRule::Multiple(m);
        q.chunks.push(Run { prop: Arc::new(big), content: RunContent::Object(Arc::new(object)) });
        d.sections[0].blocks = vec![Block::Paragraph(q), Block::Paragraph(p)];
        let v = lay(&d);
        let rows: Vec<_> = v[0].texts.iter().filter(|t| &*t.shape.text == "a").map(|t| t.y).collect();
        rows[1] - rows[0]
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.06, "{a} {b}");
    let letters = gap(0., false, 1., 5.);
    assert!(letters > 15. && letters < 20.);
    near(gap(0., false, 1.5, 5.) - letters, letters / 2.);
    near(gap(0., false, 1.5, 60.) - gap(0., false, 1., 60.), letters / 2.);
    for plus in [false, true] {
        near(gap(20., plus, 1., 5.), 20.);
        near(gap(20., plus, 1., 50.) % 20., 0.);
        near(gap(20., plus, 1.5, 50.) - gap(20., plus, 1., 50.), if plus { letters / 2. } else { 10. });
    }
}

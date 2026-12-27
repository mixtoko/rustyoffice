//! Comments on no text: the reader shows them on a word that it splits off its run, or on the
//! mark of a paragraph with no text.
use super::*;
use document::*;

fn para(parts: &[(&str, Option<&str>)], end: Option<&str>) -> Block {
    let prop = |c: Option<&str>| Arc::new(PropC { font: "Carlito".into(), size: 12., comment: c.map(Into::into), ..Default::default() });
    let chunks = parts.iter().map(|(t, c)| Run { prop: prop(*c), content: RunContent::Text((*t).into()) }).collect();
    Block::Paragraph(Paragraph { end: prop(end), chunks, ..Default::default() })
}
fn build(body: Vec<Block>, header: Block, comments: usize) -> Vec<Page> {
    let section = Section { width: 300., height: 200., margin: [40., 20., 20., 20.], blocks: body, headers: [Some(Arc::new(vec![header])), None, None], ..Default::default() };
    let comments = (0..comments).map(|i| Comment { id: i.to_string(), text: format!("nota {i}"), ..Default::default() }).collect();
    layout(&Document { sections: vec![section], default_tab: 36., comments, ..Default::default() }, &mut Fonts::default())
}

#[test]
fn they_are_seen_and_move_nothing() {
    let long = "AVATAR Toledo fijo, ".repeat(40);
    let cell = |b: Block| {
        let c = Cell { columns: 1, union: UnionV::No, blocks: vec![b], background: None, borders: [None; 4], margin: [0.; 4], vertical: Vertical::Top, turn: 0, width: None };
        Block::Table(Table { grid: vec![], rows: vec![Row { cells: vec![c], ..Default::default() }], align: Align::Left, indent: 0., width: TableWidth::Auto, fixed_layout: false, space: [0.; 2], float: None, web: None })
    };
    let plain = build(vec![para(&[(&format!("{long}AVATAR, Tos fin"), None)], None), cell(para(&[("la celda", None)], None)), para(&[], None)], para(&[("el encabezado", None)], None), 0);
    let with = build(
        vec![para(&[(&format!("{long}AVATAR, "), None), ("Tos", Some("0 1")), (" fin", None)], None), cell(para(&[("la ", None), ("celda", Some("2"))], None)), para(&[], Some("3"))],
        para(&[("el ", None), ("encabezado", Some("4"))], None),
        5,
    );
    assert!(plain.len() > 1);
    let places = |v: &[Page]| -> Vec<Vec<[i32; 4]>> { v.iter().map(|p| p.texts.iter().filter(|t| t.w > 0.).map(|t| [t.x, t.y, t.w, t.h].map(|a| (a * 100.).round() as i32)).collect()).collect() };
    assert_eq!(places(&plain), places(&with));
    let mut seen: Vec<usize> = with.iter().flat_map(|p| &p.balloons).map(|b| b.comment).collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, [0, 1, 2, 3, 4]);
    assert!(plain.iter().all(|p| p.balloons.is_empty()));
}

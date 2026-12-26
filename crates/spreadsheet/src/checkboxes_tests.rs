use super::*;
use crate::styles::Fancy;

fn book() -> (Workbook, Editor) {
    let mut q = crate::blank::template("H");
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
fn again(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
fn r(a1: &str) -> Range {
    Range::read(a1).unwrap()
}
fn seen(l: &Workbook, a1: &str) -> String {
    let r = r(a1);
    let one = |f, c| match l.checkbox(0, f, c) {
        Some(true) => 'x',
        Some(false) => 'o',
        None => '.',
    };
    (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| one(f, c)).collect()
}

#[test]
fn put_ticked_saved_and_taken_away() {
    let (mut l, mut e) = book();
    e.write(&mut l, 0, vec![(1, 0, "texto".into()), (2, 0, "=1=1".into()), (3, 0, "VERDADERO".into())]).unwrap();
    assert!(!l.has_checkboxes(0, &[r("A1:A9")]));
    e.set_checkboxes(&mut l, 0, &[r("A1:A4")], true).unwrap();
    assert_eq!((seen(&l, "A1:A5"), l.visible(&l.sheets[0], 1, 0)), ("o.xx.".into(), "texto".into()));
    // The one of the formula is not ticked by hand.
    assert!(e.tick(&mut l, 0, &[r("A1:A9")]).unwrap());
    assert_eq!(seen(&l, "A1:A4"), "x.xx");
    e.tick(&mut l, 0, &[r("A4")]).unwrap();
    assert_eq!(seen(&l, "A1:A4"), "x.xo");
    let (mut m, mut d) = again(&mut e, &l);
    assert_eq!(seen(&m, "A1:A5"), "x.xo.");
    // The part is the one it had, and it is not written twice.
    d.set_checkboxes(&mut m, 0, &[r("C1:C2")], true).unwrap();
    let mut q = Package::from_bytes(d.bytes(&m).unwrap()).unwrap();
    let x = String::from_utf8(q.part("xl/featurePropertyBag/featurePropertyBag.xml").unwrap()).unwrap();
    assert_eq!(x.matches("type=\"Checkbox\"").count(), 1, "{x}");
    assert!(String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap().contains(super::CONTENT));
    // Deleting: first the ticks, then the boxes. With something else, all goes as always.
    assert!(!e.delete_checkboxes(&mut l, 0, &[r("A1:A2")]).unwrap());
    assert!(e.delete_checkboxes(&mut l, 0, &[r("A1")]).unwrap());
    assert_eq!(seen(&l, "A1"), "o");
    assert!(e.delete_checkboxes(&mut l, 0, &[r("A1")]).unwrap());
    assert_eq!((seen(&l, "A1"), l.visible(&l.sheets[0], 0, 0)), (".".into(), String::new()));
    e.undo(&mut l, false).unwrap();
    assert_eq!(seen(&l, "A1"), "o");
    e.set_checkboxes(&mut l, 0, &[r("A1:A4")], false).unwrap();
    assert_eq!((seen(&l, "A1:A4"), l.visible(&l.sheets[0], 3, 0)), ("....".into(), "FALSO".into()));
}

#[test]
fn undone_and_put_again() {
    let (mut l, mut e) = book();
    e.set_checkboxes(&mut l, 0, &[r("B2:B3")], true).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(seen(&l, "B2:B3"), "..");
    e.undo(&mut l, true).unwrap();
    assert_eq!(seen(&l, "B2:B3"), "oo");
    e.undo(&mut l, false).unwrap();
    e.set_checkboxes(&mut l, 0, &[r("B3")], true).unwrap();
    assert_eq!(seen(&again(&mut e, &l).0, "B2:B3"), ".o");
}

#[test]
fn to_another_workbook() {
    let (mut l, mut e) = book();
    e.set_checkboxes(&mut l, 0, &[r("A1:A2")], true).unwrap();
    e.tick(&mut l, 0, &[r("A2")]).unwrap();
    let (mut m, mut d) = book();
    let (i, _) = d.import_sheets(&mut m, 0, &l, &mut e, &[0]).unwrap();
    assert_eq!([0, 1].map(|f| m.checkbox(i, f, 0)), [Some(false), Some(true)]);
    let m = again(&mut d, &m).0;
    assert_eq!([0, 1].map(|f| m.checkbox(i, f, 0)), [Some(false), Some(true)]);
}

#[test]
fn odd_parts() {
    let of = |x: &str| marks(&Node::read(format!("<FeaturePropertyBags>{x}</FeaturePropertyBags>").as_bytes()).unwrap()).to_vec();
    // Items that lead to themselves, or nowhere.
    let list = |v: &str| format!("<bag type=\"XFComplements\"><a k=\"MappedFeaturePropertyBags\">{v}</a></bag>");
    assert_eq!(of(&list("<bagId>0</bagId><bagId>9</bagId><bagId/><bagId>-1</bagId>")), [false; 4]);
    assert_eq!(of(&format!("<bag type=\"XFComplement\"><bagId k=\"XFControls\">0</bagId></bag>{}", list("<bagId>0</bagId>"))), [false]);
    assert!(of("").is_empty() && of("<bag type=\"XFComplements\"/>").is_empty());
    // Another item is there before: ours goes after it.
    let (mut l, mut e) = book();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let w = q.primary().unwrap();
    let other = format!("<FeaturePropertyBags xmlns=\"{NS}\"><bag type=\"XFComplement\"/>{}</FeaturePropertyBags>", list("<bagId>0</bagId>"));
    add_part(&mut q, &w, "xl/featurePropertyBag/featurePropertyBag.xml", other.into_bytes(), KIND, CONTENT).unwrap();
    (l, e) = (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap());
    e.set_checkboxes(&mut l, 0, &[r("A1")], true).unwrap();
    assert_eq!((l.styles.checks.to_vec(), seen(&again(&mut e, &l).0, "A1")), (vec![false, true], "o".into()));
}

#[test]
fn patterns_and_gradients() {
    let (mut l, mut e) = book();
    let pattern = Fancy::Pattern { kind: "lightUp", front: 0xFF0000, back: 0xFFFF00 };
    let straight = Fancy::Gradient { degrees: 45., from: None, stops: vec![(0., 0xFFFFFF), (1., 0x4472C4)] };
    let out = Fancy::Gradient { degrees: 0., from: Some([0.5; 4]), stops: vec![(0., 0xFFFFFF), (0.5, 0x00FF00), (1., 0x4472C4)] };
    let all = [pattern.clone(), straight, out];
    for (c, f) in all.iter().enumerate() {
        e.style(&mut l, 0, Range::single(0, c as u32), &|_, _| vec![Restyle::Fancy(f.clone())]).unwrap();
    }
    let see = |l: &Workbook| (0..3).map(|c| l.styles.style(l.sheets[0].style(0, c)).fancy.as_deref().cloned()).collect::<Vec<_>>();
    assert_eq!(see(&l), all.iter().cloned().map(Some).collect::<Vec<_>>());
    let (mut m, mut d) = again(&mut e, &l);
    assert_eq!(see(&m), see(&l));
    // Something else of the cell changes, and it stays; with a colour, it goes.
    d.style(&mut m, 0, r("A1"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    assert_eq!(see(&m)[0], Some(pattern));
    d.style(&mut m, 0, r("A1"), &|_, _| vec![Restyle::Fill(Some(0x112233))]).unwrap();
    assert_eq!((see(&m)[0].clone(), m.styles.style(m.sheets[0].style(0, 0)).fill), (None, Some(0x112233)));
}

#[test]
fn odd_gradients() {
    let fill = |x: &str| {
        let t = format!("<styleSheet><fills><fill>{x}</fill></fills><cellXfs><xf fillId=\"0\"/></cellXfs></styleSheet>");
        crate::styles::Styles::read(&Node::read(t.as_bytes()).unwrap(), Default::default()).style(0).fancy.as_deref().cloned()
    };
    let stop = |p: &str| format!("<stop position=\"{p}\"><color rgb=\"FF010203\"/></stop>");
    assert_eq!(fill("<gradientFill/>"), None);
    assert_eq!(fill(&format!("<gradientFill>{}</gradientFill>", stop("0"))), None);
    let Some(Fancy::Gradient { degrees, from, stops }) = fill(&format!("<gradientFill type=\"path\" degree=\"NaN\" left=\"9\" right=\"-3\" top=\"inf\">{}</gradientFill>", [stop("1"), stop("-7"), stop("x")].concat().repeat(40))) else { panic!() };
    assert_eq!((degrees, from, stops.len()), (0., Some([0., 0., 1., 0.]), 32));
    assert!(stops.windows(2).all(|w| w[0].0 <= w[1].0) && stops.iter().all(|s| (0. ..=1.).contains(&s.0)));
    assert_eq!(fill("<patternFill patternType=\"other\"/>"), None);
}

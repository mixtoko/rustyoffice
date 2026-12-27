use super::super::super::tracked_wide_tests::{bytes_of, open, p};
use super::*;

fn r(t: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
}
fn lines(v: &[&str]) -> String {
    v.iter().map(|t| if t.is_empty() { p("") } else { p(&t.split('\n').map(|l| l.split('\t').map(r).collect::<Vec<_>>().join("<w:r><w:tab/></w:r>")).collect::<Vec<_>>().join("<w:r><w:br/></w:r>")) }).collect()
}
fn texts(e: &Editor) -> Vec<String> {
    e.ids.iter().map(|p| e.logical(*p)).collect()
}
fn tidy(body: &str, what: Tidy, sel: Option<(usize, usize)>) -> (usize, Vec<String>) {
    let mut e = open(&bytes_of(body));
    let before = texts(&e);
    let s = sel.map_or((e.start(), e.start()), |(a, b)| (TextPos { p: e.ids[a], i: 0 }, TextPos { p: e.ids[b], i: e.len(e.ids[b]) }));
    let (n, _) = e.tidy_lines(s, what).unwrap();
    let now = texts(&e);
    if n > 0 {
        assert!(e.undo(false).is_some() && texts(&e) == before, "one step");
        assert!(e.undo(true).is_some() && texts(&e) == now, "and again");
    } else {
        assert_eq!(before, now);
    }
    // It is read again to check it.
    let b = e.bytes().unwrap();
    assert_eq!(texts(&open(&b)), now);
    (n, now)
}

const PDF: [&str; 9] = [
    "Informe de la reunión",
    "La comisión se reunió el martes por la tarde para hablar de las",
    "cuentas del año pasado y del presu-",
    "puesto del siguiente, que presentó la tesorera de la asociación.",
    "Se aprobó sin votos en contra.",
    "Después se habló de la fiesta. Será en junio, como siempre, y en",
    "Valencia. Hay que pedir permiso al ayuntamiento antes de abril.",
    "- Alquilar las sillas y las mesas para todas las personas que van",
    "a venir",
];

#[test]
fn the_lines_of_a_pdf() {
    let (n, v) = tidy(&lines(&PDF), Tidy::Cut, None);
    assert_eq!(v, [
        "Informe de la reunión",
        "La comisión se reunió el martes por la tarde para hablar de las cuentas del año pasado y del presupuesto del siguiente, que presentó la tesorera de la asociación. Se aprobó sin votos en contra.",
        "Después se habló de la fiesta. Será en junio, como siempre, y en Valencia. Hay que pedir permiso al ayuntamiento antes de abril.",
        "- Alquilar las sillas y las mesas para todas las personas que van a venir",
    ]);
    assert_eq!(n, 5);
    // The same with line breaks instead of paragraphs.
    let (n, v) = tidy(&lines(&[&PDF[1..5].join("\n")]), Tidy::Cut, None);
    assert_eq!((n, v.len()), (3, 1));
    assert!(v[0].contains("las cuentas") && v[0].contains("presupuesto") && !v[0].contains('\n'));
}
#[test]
fn what_is_not_a_cut_text_stays() {
    for t in [
        &["Ana Ruiz", "Calle Mayor, 3", "46001 Valencia"][..],
        &["leche", "pan", "huevos"],
        &["Un capítulo con un título bastante largo\t12", "Otro capítulo con un título también largo\t27"],
        &["Un párrafo entero, con su punto final y bastante largo para serlo.", "", "Otro párrafo entero, con su punto final y bastante largo para serlo."],
        &["1. El primer punto de una lista larga con texto suficiente", "2. El segundo punto de una lista larga con texto suficiente"],
    ] {
        assert_eq!(tidy(&lines(t), Tidy::Cut, None), (0, t.iter().map(|x| x.to_string()).collect()));
    }
    let long = "Una frase que se repite para llenar. ".repeat(12);
    assert_eq!(tidy(&lines(&[&long, "Y otra."]), Tidy::Cut, None).0, 0);
    // A heading is not a line of the text that follows.
    let head = format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr>{}</w:p>", r("Un título largo que ocupa toda la línea de la página entera"));
    assert_eq!(tidy(&(head + &lines(&["y debajo, un texto que empieza con minúscula"])), Tidy::Cut, None).0, 0);
}
#[test]
fn all_the_chosen_lines_are_one() {
    let b = lines(&["cero", " uno. ", "", "Dos", "", "tres", "cuatro"]);
    assert_eq!(tidy(&b, Tidy::One, Some((1, 5))), (2, ["cero", " uno. Dos tres", "cuatro"].map(String::from).into()));
    assert_eq!(tidy(&lines(&["漢字の", "文章"]), Tidy::One, Some((0, 1))).1, ["漢字の文章"]);
    let mut e = open(&bytes_of(&b));
    let s = (e.start(), e.start());
    assert!(e.tidy_lines(s, Tidy::One).is_err());
}
#[test]
fn the_empty_ones() {
    let b = lines(&["", "uno", "", " \t", "dos\n\n \ntres\ncuatro", "", ""]);
    assert_eq!(tidy(&b, Tidy::Blank, None).1, ["uno", "dos\ntres\ncuatro"]);
    // Only among the chosen ones.
    assert_eq!(tidy(&b, Tidy::Blank, Some((1, 3))).1, ["", "uno", "dos\n\n \ntres\ncuatro", "", ""]);
}
#[test]
fn empty_ones_that_are_there_for_something() {
    let rule = "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"auto\"/></w:pBdr></w:pPr></w:p>";
    let page = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";
    let before = "<w:p><w:pPr><w:pageBreakBefore/></w:pPr></w:p>";
    let cell = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>";
    let body = [&lines(&["uno", ""]), rule, page, before, cell, "<w:p/>", cell, &lines(&["", "dos"])].concat();
    let (n, v) = tidy(&body, Tidy::Blank, None);
    assert_eq!((n, v), (2, ["uno", "", "\u{c}", "", "", "", "", "dos"].map(String::from).into()));
    // The end of a section goes with the text before it.
    let section = "<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"9000\" w:h=\"9000\"/></w:sectPr></w:pPr></w:p>";
    let mut e = open(&bytes_of(&[&lines(&["uno", ""]), section, &lines(&["dos"])].concat()));
    let s = (e.start(), e.start());
    e.tidy_lines(s, Tidy::Blank).unwrap();
    assert_eq!((texts(&e), e.doc.sections.len()), (["uno", "dos"].map(String::from).into(), 2));
}
#[test]
fn with_changes_tracked() {
    let mut e = open(&bytes_of(&lines(&PDF[1..4])));
    let s = (e.start(), e.start());
    e.doc.track_changes = true;
    assert_eq!(e.tidy_lines(s, Tidy::Cut).unwrap().0, 2);
    let b = e.bytes().unwrap();
    for (accept, n) in [(true, 1), (false, 3)] {
        let mut e = open(&b);
        let s = (e.start(), e.start());
        e.resolve_all_changes(s, accept).unwrap();
        assert_eq!(texts(&e).len(), n, "{:?}", texts(&e));
        assert_eq!(texts(&e).concat().contains("presupuesto"), accept);
    }
}
/// In proportion to the text.
#[test]
fn long_texts() {
    let time = |n: usize| {
        let v: Vec<&str> = (0..n).map(|k| PDF[1 + k % 4]).collect();
        let mut e = open(&bytes_of(&lines(&v)));
        let s = (e.start(), e.start());
        let t = testdir::CpuTimer::start();
        assert!(e.tidy_lines(s, Tidy::Cut).unwrap().0 > n / 2);
        t.elapsed().as_secs_f32()
    };
    let (a, b) = (time(1000), time(8000));
    assert!(b < a.max(0.02) * 40., "{a} {b}");
}
#[test]
fn narrow_lines_only_when_they_are_chosen() {
    let letter = ["Hola, María:", "Esta es una carta pegada", "de un correo con las líneas", "cortadas a mano.", "Un saludo"];
    let joined = ["Hola, María:", "Esta es una carta pegada de un correo con las líneas cortadas a mano.", "Un saludo"];
    assert_eq!(tidy(&lines(&letter), Tidy::Cut, None).0, 0);
    let (n, v) = tidy(&lines(&letter), Tidy::Cut, Some((0, 4)));
    assert_eq!((n, v.iter().map(|x| x.as_str()).collect::<Vec<_>>()), (2, joined.to_vec()));
    // Only what is chosen, although the end of the sentence is out of it. And between line breaks.
    assert_eq!(tidy(&lines(&letter), Tidy::Cut, Some((1, 2))).0, 1);
    assert_eq!(tidy(&lines(&[&letter.join("\n")]), Tidy::Cut, Some((0, 0))), (2, vec![joined.join("\n")]));
    // Lists and addresses stay, also chosen.
    for t in [
        &["leche", "pan", "tomates", "aceite de oliva", "arroz"][..],
        &["Lista de la compra", "aceite de oliva virgen", "leche", "pan de molde"],
        &["Para la cena de hoy:", "aceite de oliva", "huevos."],
        &["María Pérez Gil", "calle Mayor, 3", "puerta b", "28001 Madrid"],
        &["Muebles García y Cía. S.A.", "calle del Olmo 4", "puerta b"],
        &["Salimos a las ocho.", "nota de última hora", "traed agua"],
    ] {
        assert_eq!(tidy(&lines(t), Tidy::Cut, Some((0, t.len() - 1))).0, 0, "{t:?}");
    }
}

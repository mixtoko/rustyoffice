//! Index, hyphenation options, table formulas and frames, from the interface.
use super::super::tests::Bench;
use super::dialog::Value;
use super::*;

fn bench(text: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    for c in text.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    b
}
fn vw(b: &mut Bench) -> &mut WordView {
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn set(b: &mut Bench, i: usize, v: &str) {
    if let Some((_, Value::Text(c))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(i) {
        *c = TextField::new(v);
    }
}
fn accept(b: &mut Bench) {
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.is_none(), "{:?}", b.app.writer_layout.dialog.as_ref().and_then(|d| d.error.clone()));
    b.paint();
}
fn texts(b: &mut Bench) -> Vec<String> {
    let mut t = vec![];
    if let Some(e) = vw(b).editor() {
        let mut q = Some(e.start().p);
        while let Some(x) = q {
            t.push(e.paragraph(x).unwrap().text());
            q = e.neighbor(x, 1);
        }
    }
    t
}

#[test]
fn index_entry_and_index_from_menu() {
    let mut b = bench("Hola");
    assert!(b.app.writer_insert_menu().iter().any(|o| o.order == Some(Action::WriterLayout(Am::IndexEntry))));
    b.app.writer_layout_cmd(Am::IndexEntry);
    // An entry needs its text.
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "saludo");
    accept(&mut b);
    b.app.writer_layout_cmd(Am::AlphabeticalIndex);
    accept(&mut b);
    let t = texts(&mut b);
    assert_eq!(t, ["Índice alfabético", "S", "saludo, 1", "Hola"]);
    // Again: it is updated, not repeated.
    b.app.writer_layout_cmd(Am::AlphabeticalIndex);
    accept(&mut b);
    assert_eq!(texts(&mut b).len(), 4);
}

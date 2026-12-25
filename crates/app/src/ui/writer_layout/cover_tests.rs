use super::*;
use crate::ui::tests::Bench;

fn run(b: &mut Bench, t: Tool) {
    b.app.writer_layout_cmd(Am::Tool(t));
    b.paint();
}
fn texts(b: &mut Bench) -> Vec<String> {
    let mut v = vec![];
    b.app.vw_layout().unwrap().with_editor(|e| document::all_paragraphs(&e.doc, &mut |p| v.push(p.text())));
    v
}

#[test]
fn a_cover_is_put_changed_and_taken_away() {
    let mut b = Bench::new();
    b.app.new_document();
    b.paint();
    b.type_text("Cuerpo");
    assert!(!b.app.cover_options().iter().any(|o| o.text == "Quitar la portada"));
    run(&mut b, Tool::Cover);
    let d = b.app.dialog.as_mut().unwrap();
    d.set(TEXTS + 2, "Ana");
    assert_eq!(d.text(TEXTS), "");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some(), "it has to say something");
    (TEXTS..TEXTS + 4).for_each(|k| b.app.dialog.as_mut().unwrap().set(k, ""));
    b.app.dialog.as_mut().unwrap().set(TEXTS, "Memoria");
    b.app.dialog_action(Act::Choose(LOOK, 2));
    b.paint();
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert!(b.app.dialog.is_none());
    let t = texts(&mut b);
    assert_eq!((t[0].as_str(), t.last().unwrap().as_str()), ("Memoria", "Cuerpo"));
    let v = b.app.vw_layout().unwrap();
    assert_eq!((v.pages.len(), v.bar(true).0), (2, 0.), "it is what is seen");
    // What is written goes on where it was.
    b.type_text("!");
    assert_eq!(texts(&mut b).last().unwrap(), "Cuerpo!");
    run(&mut b, Tool::Cover);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(TEXTS), "Memoria");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.cover_options().iter().any(|o| o.text == "Quitar la portada"));
    run(&mut b, Tool::RemoveCover);
    assert_eq!(texts(&mut b), ["Cuerpo!"]);
    run(&mut b, Tool::BlankPage);
    assert_eq!(b.app.vw_layout().unwrap().pages.len(), 3);
}
#[test]
fn the_colours_of_a_document() {
    let mut b = Bench::new();
    b.app.new_document();
    b.paint();
    b.type_text("Cuerpo");
    let saved = b.app.vw_layout().unwrap().editor_mut().unwrap().bytes().unwrap();
    run(&mut b, Tool::Colors);
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(b.app.vw_layout().unwrap().editor_mut().unwrap().bytes().unwrap(), saved, "nothing was changed");
    run(&mut b, Tool::Colors);
    // The third set, with its own letters.
    b.app.dialog_action(Act::Choose(1, 3));
    b.app.dialog_action(Act::Accept);
    b.paint();
    let t = presentation::edit::THEMES[2];
    let now = b.app.vw_layout().unwrap().editor_mut().unwrap().colors_and_fonts();
    assert_eq!((now.0, now.1.as_str(), now.2.as_str()), (t.1, t.2, t.3));
}

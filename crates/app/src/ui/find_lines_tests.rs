//! Find and replace from one paragraph to another, as it is done in the window.
use super::tests::Bench;
use super::*;

fn doc(text: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.edit_word(|e, s| e.paste_text(s, text));
    b.paint();
    b
}
fn texts(b: &Bench) -> Vec<String> {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let mut t = vec![];
    document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| t.push(p.logical()));
    t
}
fn find(b: &mut Bench, what: &str, by: &str, regex: bool) -> usize {
    b.app.herr.options.regex = regex;
    b.app.query = Some(TextField::new(what));
    b.app.replacement = Some(TextField::new(by));
    b.app.find_again();
    b.paint();
    b.app.match_count().0
}

#[test]
fn the_empty_paragraphs_go() {
    let mut b = doc("a\n\nb\n\n\nc");
    assert_eq!(find(&mut b, "^$", "", true), 3);
    // One, and the next one is chosen.
    b.app.make(Action::Replace(false));
    assert_eq!((texts(&b), b.app.match_count()), (vec!["a", "b", "", "", "c"].into_iter().map(String::from).collect(), (2, 0)));
    b.app.make(Action::Replace(true));
    assert_eq!((texts(&b).concat().as_str(), texts(&b).len(), b.app.match_count().0), ("abc", 3, 0));
    b.app.make(Action::Undo);
    assert_eq!(texts(&b).len(), 5);
}
#[test]
fn the_lines_of_a_pdf_are_joined() {
    let mut b = doc("The text of\na file is cut\nin lines.\nAnother one.");
    assert_eq!(find(&mut b, "([a-z])\\n([a-z])", "$1 $2", true), 2);
    b.app.make(Action::Replace(false));
    assert_eq!(texts(&b)[0], "The text of a file is cut");
    b.app.make(Action::Replace(false));
    assert_eq!(texts(&b), ["The text of a file is cut in lines.", "Another one."]);
    assert_eq!(find(&mut b, "^p", " ", false), 1);
    b.app.next(1);
    b.app.make(Action::Replace(false));
    assert_eq!(texts(&b), ["The text of a file is cut in lines. Another one."]);
    assert_eq!(find(&mut b, " is ", "^p", false), 1);
    b.app.make(Action::Replace(true));
    assert_eq!(texts(&b), ["The text of a file", "cut in lines. Another one."]);
}
#[test]
fn tabs_and_line_breaks_are_found() {
    let mut b = doc("a\tb");
    b.app.edit_word(|e, s| e.write(s, "\nc", &[]));
    assert_eq!((find(&mut b, "^t", "-", false), find(&mut b, "\\t", "-", true)), (1, 1));
    b.app.make(Action::Replace(false));
    assert_eq!(texts(&b), ["a-b\nc"]);
    assert_eq!(find(&mut b, "^l", "", false), 1);
    b.app.make(Action::Replace(false));
    assert_eq!(texts(&b), ["a-bc"]);
}

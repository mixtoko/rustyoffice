//! What is created and written carries the language of the application, not always Spanish.
//! In its own process: the language is one for all.
use presentation::edit::{Editor, Footer};

#[test]
fn everything_new_is_in_the_chosen_language() {
    ooxml::set_text_language("en-GB");
    let mut e = Editor::blank();
    e.insert_text_box(0, [50., 50., 200., 60.]).unwrap();
    e.insert_shape(0, 0, [50., 150., 200., 60.]).unwrap();
    e.set_footer(&[0], &Footer { number: true, text: Some("Foot".into()), ..Default::default() }, false).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut marked = 0;
    for p in q.names().map(|s| s.to_string()).filter(|s| s.ends_with(".xml")).collect::<Vec<_>>() {
        let s = String::from_utf8_lossy(&q.part(&p).unwrap()).into_owned();
        assert!(!s.contains("es-ES"), "{p}");
        marked += s.matches("lang=\"en-GB\"").count();
    }
    assert!(marked > 20, "{marked}");
}

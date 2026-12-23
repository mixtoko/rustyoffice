//! The names in a new presentation are in the language of the interface. In its own process:
//! how they are translated is one for all.
use presentation::edit::{Editor, Footer};

#[test]
fn every_name_given_here_is_translated() {
    ooxml::set_words(|s| format!("~{s}").leak());
    let mut e = Editor::blank();
    e.new_slide(None, 3).unwrap();
    e.insert_text_box(0, [50., 50., 200., 60.]).unwrap();
    let a = e.insert_shape(0, 0, [50., 150., 200., 60.]).unwrap();
    let b = e.insert_shape(0, 2, [350., 150., 200., 60.]).unwrap();
    e.group_shapes(0, &[(a, [50., 150., 200., 60.]), (b, [350., 150., 200., 60.])]).unwrap();
    e.set_notes(0, "x").unwrap();
    e.set_footer(&[0], &Footer { number: true, text: Some("Foot".into()), ..Default::default() }, false).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut n = 0;
    for p in q.names().map(|s| s.to_string()).filter(|s| s.starts_with("ppt/") && s.ends_with(".xml")).collect::<Vec<_>>() {
        let s = String::from_utf8_lossy(&q.part(&p).unwrap()).into_owned();
        for t in ["<p:cSld name=\"", "<p:cNvPr "] {
            for x in s.split(t).skip(1) {
                let name = if t.ends_with('"') { x } else { x.split_once("name=\"").unwrap().1 }.split('"').next().unwrap();
                // Once, and no more than once.
                assert!(name.is_empty() || name.starts_with('~') && !name.starts_with("~~"), "{p}: {name}");
                n += usize::from(!name.is_empty());
            }
        }
    }
    assert!(n > 30, "{n}");
}

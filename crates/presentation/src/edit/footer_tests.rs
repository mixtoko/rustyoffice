use super::*;
use render::Fonts;

fn texts(e: &mut Editor, i: usize) -> String {
    let p = e.page(i, &mut Fonts::default()).unwrap();
    p.texts.iter().map(|t| &*t.shape.text).collect::<Vec<_>>().join("|")
}

#[test]
fn footer_date_and_number_on_all_but_title() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    assert!(e.is_title_slide(0) && !e.is_title_slide(1));
    let p = Footer { date: Some(FooterDate::Auto), number: true, text: Some("Curso <2026>".into()) };
    e.set_footer(&[0, 1, 2], &p, true).unwrap();
    assert_eq!(e.footer(0), Footer::default(), "not on the title slide");
    assert_eq!(e.footer(1), p);
    let t = texts(&mut e, 2);
    assert!(t.contains("Curso <2026>") && t.contains(&today_date()), "{t}");
    assert!(t.split('|').any(|s| s == "3"), "slide number: {t}");
    // Saved as PowerPoint does, with the layout's idx.
    let b = e.bytes().unwrap();
    let mut q = Package::from_bytes(b).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.starts_with("ppt/slides/slide")).map(String::from).collect();
    let xs: Vec<String> = names.iter().map(|n| String::from_utf8(q.part(n).unwrap()).unwrap()).collect();
    assert_eq!(xs.iter().filter(|x| x.contains("type=\"ftr\"")).count(), 2);
    assert!(xs.iter().any(|x| x.contains("type=\"sldNum\" sz=\"half\" idx=\"12\"") && x.contains("type=\"slidenum\"") && x.contains("type=\"datetime1\"") && x.contains("Curso &lt;2026&gt;")));
    // Changed again: a fixed date and no number; undone in one step.
    let p2 = Footer { date: Some(FooterDate::Fixed("1 de enero".into())), number: false, text: None };
    e.set_footer(&[1, 2], &p2, false).unwrap();
    assert_eq!(e.footer(2), p2);
    assert!(texts(&mut e, 2).contains("1 de enero"));
    assert!(e.undo(false));
    assert_eq!(e.footer(2), p);
    assert!(e.undo(false));
    assert_eq!(e.footer(1), Footer::default());
}

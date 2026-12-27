use super::*;
use crate::ui::tests::Bench;
use crate::ui::writer::Extra;

fn vw(b: &mut Bench) -> &mut WordView {
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => v,
        _ => panic!("not a document"),
    }
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
/// What each section shows at the top of its pages.
fn heads(b: &mut Bench) -> Vec<String> {
    let e = vw(b).editor().unwrap();
    (0..e.doc.sections.len()).map(|k| e.story_start(k, false, Pages::Usual).map_or(String::new(), |p| e.logical(p.p))).collect()
}

#[test]
fn a_header_for_each_section() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    write(&mut b, "uno");
    b.app.enter_edge(false, true);
    write(&mut b, "Parte A");
    b.app.make(Action::Writer(Extra::ExitHeaderFooter));
    b.app.make(Action::Writer(Extra::SectionBreak));
    write(&mut b, "dos");
    assert_eq!(heads(&mut b), ["Parte A"; 2]);
    assert_eq!(vw(&mut b).pages.len(), 2);
    // Not in a header yet.
    b.app.make(Action::Writer(Extra::LinkPrevious));
    assert_eq!(heads(&mut b), ["Parte A"; 2]);
    // The one of the second page is that of the first until it is said otherwise.
    b.app.enter_edge(false, true);
    let here = vw(&mut b).edge_here().unwrap();
    assert_eq!(here, Edge { section: 1, footer: false, pages: Pages::Usual });
    assert_eq!(here.follows(vw(&mut b)), Some(true));
    assert!(here.name(vw(&mut b)).ends_with("2 · igual que la anterior"));
    b.app.make(Action::Writer(Extra::LinkPrevious));
    assert_eq!(vw(&mut b).edge_here(), Some(here));
    b.key(Key::End, false);
    write(&mut b, " y B");
    assert_eq!(heads(&mut b), ["Parte A", "Parte A y B"]);
    assert_eq!(vw(&mut b).cursor_page(), 2);
    b.app.make(Action::Writer(Extra::LinkPrevious));
    assert_eq!(heads(&mut b), ["Parte A"; 2]);
    // The first page of the second section, not that of the document.
    b.app.make(Action::Writer(Extra::DifferentFirst));
    assert_eq!(vw(&mut b).document().unwrap().sections.iter().map(|s| s.title_page).collect::<Vec<_>>(), [false, true]);
    b.app.enter_edge_of(Some(1), false, true);
    assert_eq!(vw(&mut b).edge_here().map(|e| (e.section, e.pages)), Some((1, Pages::First)));
    b.app.enter_edge_of(Some(0), true, true);
    assert_eq!(vw(&mut b).edge_here(), Some(Edge { section: 0, footer: true, pages: Pages::Usual }));
    b.app.make(Action::Writer(Extra::LinkPrevious));
    assert_eq!(heads(&mut b), ["Parte A"; 2]);
}

#[test]
fn each_section_break_is_its_own() {
    for (k, (name, start)) in BREAKS.iter().enumerate() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "uno");
        b.app.make(Action::Writer(Extra::SectionBreakOf(k as u8)));
        write(&mut b, "dos");
        let v = vw(&mut b);
        assert_eq!(v.document().unwrap().sections[1].start, *start, "{name}");
        assert_eq!(v.pages.len(), [1, 2, 3][k], "{name}");
    }
}

/// The footer of a section is born linked to the one before, though that one had none, and without the link
/// the number of the page does not go to the cover; from the text, it goes to the footer by itself.
#[test]
fn the_number_of_the_page_goes_to_the_footer() {
    use crate::ui::ribbon::parts::{part, Part};
    let foots = |b: &mut Bench| {
        let e = vw(b).editor().unwrap();
        (0..e.doc.sections.len()).map(|k| e.story_start(k, true, Pages::Usual).map_or("-".into(), |p| e.logical(p.p))).collect::<Vec<_>>()
    };
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    write(&mut b, "uno");
    b.app.make(Action::Writer(Extra::SectionBreak));
    write(&mut b, "dos");
    b.app.make(part(Part::Edge(true)));
    let link = Action::Writer(Extra::LinkPrevious);
    let on = |b: &mut Bench| b.app.order_state(link, None, None, &mut None);
    assert_eq!((foots(&mut b), on(&mut b)), (vec![String::new(); 2], (Some(true), true)));
    b.app.make(link);
    b.paint();
    assert!(vw(&mut b).editing_story());
    assert_eq!(on(&mut b), (Some(false), true));
    b.app.make(part(Part::PageNumberHere));
    b.paint();
    let mut n = foots(&mut b);
    assert!(n[0].is_empty() && !n[1].is_empty(), "{n:?}");
    n.remove(0);
    // Linked again, it is that of the one before.
    b.app.make(link);
    b.paint();
    assert_eq!((foots(&mut b), on(&mut b)), (vec![String::new(); 2], (Some(true), true)));
    // From the text.
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    write(&mut b, "uno");
    assert_eq!(b.app.order_state(link, None, None, &mut None), (Some(false), false));
    b.app.make(part(Part::PageNumberHere));
    assert!(vw(&mut b).editing_story() && foots(&mut b) == n[..1]);
    let e = vw(&mut b).editor().unwrap();
    assert_eq!(e.logical(e.start().p), "uno");
}

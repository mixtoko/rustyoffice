use super::super::{to_pptx, from_pptx};
use presentation::edit::{CustomShow, Editor, Pointer, ShowRange, ShowSettings};

#[test]
fn show_settings_survive_odp_both_ways() {
    let mut e = Editor::blank();
    for k in 0..3 {
        e.new_slide(Some(k), 1).unwrap();
    }
    let s = ShowSettings { looping: true, pause: 75, use_timings: false, narration: false, kiosk: None, window: true, by_click: false, pointer: Pointer::Always, range: ShowRange::Custom(1), custom: vec![CustomShow { name: "Corta".into(), slides: vec![0, 2] }, CustomShow { name: "Final & cierre".into(), slides: vec![3, 1] }] };
    e.set_show_settings(&s).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let content = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
        let mut c = String::new();
        std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut c).unwrap();
        c
    };
    assert!(content.contains("presentation:endless=\"true\" presentation:pause=\"PT00H01M15S\"") && content.contains("presentation:show=\"Final &amp; cierre\"") && content.contains("presentation:pages=\"page4,page2\""), "{content}");
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(f.show_settings(), s);
    assert!(content.contains("presentation:full-screen=\"false\""), "{content}");
    // Starting from a slide, and the default settings write nothing special.
    let s2 = ShowSettings { range: ShowRange::From(2), pointer: Pointer::Never, ..Default::default() };
    f.set_show_settings(&s2).unwrap();
    let mut g = Editor::new(to_pptx(&from_pptx(&f.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!(g.show_settings(), s2);
}

/// LibreOffice says of every presentation whether the pointer stays; by default it does not.
#[test]
fn the_pointer_of_libreoffice_hides_only_when_it_is_still() {
    use super::super::draw_tests::{part, saved_by};
    let odp = |p| {
        let mut e = Editor::blank();
        e.set_show_settings(&ShowSettings { pointer: p, ..Default::default() }).unwrap();
        from_pptx(&e.bytes().unwrap()).unwrap().bytes
    };
    let moving = odp(Pointer::Moving);
    let ours = "<presentation:settings presentation:mouse-visible=\"false\"/>";
    let read = |b: &[u8]| Editor::new(to_pptx(b).unwrap().bytes).unwrap().show_settings().pointer;
    let yes = ours.replace("false", "true");
    let lo = "LibreOffice/26.8.3.1$Linux_X86_64 LibreOffice_project/680$Build-1";
    assert_eq!(read(&saved_by(&moving, lo, ours, ours)), Pointer::Moving);
    assert_eq!(read(&saved_by(&moving, lo, ours, &yes)), Pointer::Always);
    // Ours said that it is seen before there was a choice.
    assert_eq!(read(&saved_by(&moving, "RustyOffice/0.4.4", ours, &yes)), Pointer::Moving);
    for p in [Pointer::Moving, Pointer::Always, Pointer::Never] {
        let b = odp(p);
        assert!(part(&b, "content.xml").contains(&format!("presentation:mouse-visible=\"{}\"", p == Pointer::Always)));
        assert_eq!(read(&b), p);
        // Also when LibreOffice kept what it does not know.
        assert_eq!(read(&saved_by(&b, lo, "", "")), p);
    }
}

#[test]
fn new_transitions_survive_odp() {
    use presentation::transition::{Direction, Kind, Transition};
    let kinds = [(Kind::Uncover, Direction::Right), (Kind::Split, Direction::Left), (Kind::Split, Direction::Down), (Kind::Dissolve, Direction::Left), (Kind::Zoom, Direction::Left), (Kind::Shape, Direction::Left)];
    let mut e = Editor::blank();
    for k in 1..kinds.len() {
        e.new_slide(Some(k - 1), 1).unwrap();
    }
    for (k, (t, d)) in kinds.iter().enumerate() {
        e.set_transition(k, Transition { kind: *t, dir: *d, ms: 1000 }).unwrap();
    }
    if let Some(d) = std::env::var_os("ODF_VOLCAR") {
        std::fs::write(std::path::Path::new(&d).join("trans.pptx"), e.bytes().unwrap()).unwrap();
    }
    let mut f = Editor::new(to_pptx(&from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    for (k, (t, d)) in kinds.iter().enumerate() {
        let x = f.transition(k);
        assert_eq!(x.kind, *t, "slide {k}");
        if matches!(t, Kind::Uncover | Kind::Split) {
            assert_eq!(x.dir, *d, "slide {k}");
        }
    }
}

#[test]
fn what_only_libreoffice_asks_of_a_show() {
    use super::super::draw_tests::{part, saved_by};
    let odp = from_pptx(&Editor::blank().bytes().unwrap()).unwrap().bytes;
    let usual = " presentation:mouse-visible=\"false\"";
    let all = " presentation:animations=\"disabled\" presentation:stay-on-top=\"true\" presentation:mouse-as-pen=\"true\" presentation:start-with-navigator=\"true\"";
    let odp = if part(&odp, "content.xml").contains(usual) { odp } else {
        let mut e = Editor::blank();
        e.set_show_settings(&ShowSettings { pointer: Pointer::Never, ..Default::default() }).unwrap();
        from_pptx(&e.bytes().unwrap()).unwrap().bytes
    };
    let x = to_pptx(&saved_by(&odp, "RustyOffice/0.11.0", usual, &format!("{usual}{all}"))).unwrap().bytes;
    assert!(part(&x, "ppt/presProps.xml").contains(" showAnimation=\"0\""));
    assert!(part(&from_pptx(&x).unwrap().bytes, "content.xml").contains(all));
}

#[test]
fn when_all_the_slides_go_on_is_kept() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    e.set_advance(&[0], Some(3000)).unwrap();
    e.set_by_click(&[0], false).unwrap();
    e.transition_to_all(0).unwrap();
    let mut f = Editor::new(to_pptx(&from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!([0, 1, 2].map(|i| (f.advance(i), f.by_click(i))), [(Some(3000), false); 3]);
}
/// Each master of an ODP has all the layouts, also that of its first slide, whose title is in the middle.
#[test]
fn a_summary_of_an_odp_does_not_cover_its_title() {
    let mut e = presentation::edit::Editor::blank();
    let text = e.content_layout();
    for _ in 0..2 {
        e.new_slide(Some(0), text).unwrap();
    }
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let mut e = presentation::edit::Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(e.layouts().len(), 8, "two masters: {:?}", e.layouts());
    let to = [0, 2].map(|i| (i, b"\x89PNG\r\n\x1a\n".to_vec(), format!("S{i}")));
    let at = e.insert_summary_zoom(&to, ["Summary", "Summary", "Before"]).unwrap();
    let shapes = e.draw(at, &mut render::Fonts::default()).unwrap().1;
    let zoom = e.zooms(at)[0].shape;
    let (title, zooms) = (shapes.iter().find(|s| s.id != zoom).unwrap().bbox, shapes.iter().find(|s| s.id == zoom).unwrap().bbox);
    assert!(title[1] + title[3] <= zooms[1], "{title:?} {zooms:?}");
    assert!(title[1] + title[3] < 200., "the title is at the top: {title:?}");
}

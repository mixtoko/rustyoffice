use super::super::{to_pptx, from_pptx};
use presentation::edit::{CustomShow, Editor, Pointer, ShowRange, ShowSettings};

#[test]
fn show_settings_survive_odp_both_ways() {
    let mut e = Editor::blank();
    for k in 0..3 {
        e.new_slide(Some(k), 1).unwrap();
    }
    let s = ShowSettings { looping: true, pause: 75, use_timings: false, kiosk: None, by_click: false, pointer: Pointer::Always, range: ShowRange::Custom(1), custom: vec![CustomShow { name: "Corta".into(), slides: vec![0, 2] }, CustomShow { name: "Final & cierre".into(), slides: vec![3, 1] }] };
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
    // Starting from a slide, and the default settings write nothing special.
    let s2 = ShowSettings { range: ShowRange::From(2), pointer: Pointer::Never, ..Default::default() };
    f.set_show_settings(&s2).unwrap();
    let mut g = Editor::new(to_pptx(&from_pptx(&f.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!(g.show_settings(), s2);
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

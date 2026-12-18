use super::super::{a_pptx, de_pptx};
use presentacion::edicion::{CustomShow, Editor, ShowRange, ShowSettings};

#[test]
fn show_settings_survive_odp_both_ways() {
    let mut e = Editor::en_blanco();
    for k in 0..3 {
        e.nueva_diapositiva(Some(k), 1).unwrap();
    }
    let s = ShowSettings { looping: true, use_timings: false, range: ShowRange::Custom(1), custom: vec![CustomShow { name: "Corta".into(), slides: vec![0, 2] }, CustomShow { name: "Final & cierre".into(), slides: vec![3, 1] }] };
    e.set_show_settings(&s).unwrap();
    let odp = de_pptx(&e.bytes().unwrap()).unwrap();
    let content = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
        let mut c = String::new();
        std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut c).unwrap();
        c
    };
    assert!(content.contains("presentation:endless=\"true\"") && content.contains("presentation:show=\"Final &amp; cierre\"") && content.contains("presentation:pages=\"page4,page2\""), "{content}");
    let mut f = Editor::nuevo(a_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!(f.show_settings(), s);
    // Starting from a slide, and the default settings write nothing special.
    let s2 = ShowSettings { range: ShowRange::From(2), custom: vec![], ..Default::default() };
    f.set_show_settings(&s2).unwrap();
    let mut g = Editor::nuevo(a_pptx(&de_pptx(&f.bytes().unwrap()).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!(g.show_settings(), s2);
}

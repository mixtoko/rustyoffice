use super::super::{to_pptx, from_pptx};
use presentation::animation::{Effect, Start};
use presentation::edit::Editor;
use presentation::transition::Direction;

/// Every effect we know, with starts, delays and lengths that are not the default ones.
fn animated() -> Vec<u8> {
    let mut e = Editor::blank();
    let effects = [
        (Effect::Appear, false),
        (Effect::Fade, false),
        (Effect::FlyIn(Direction::Left), false),
        (Effect::Wipe(Direction::Up), false),
        (Effect::Zoom, false),
        (Effect::Pulse, false),
        (Effect::Rotate, false),
        (Effect::MotionPath(250, -100), false),
        (Effect::Fade, true),
        (Effect::FlyIn(Direction::Right), true),
        (Effect::Wipe(Direction::Down), true),
        (Effect::Zoom, true),
        (Effect::Appear, true),
    ];
    for (k, (ef, output)) in effects.into_iter().enumerate() {
        let id = e.insert_shape(0, 0, [20. + (k % 7) as f32 * 95., 60. + (k / 7) as f32 * 120., 80., 60.]).unwrap();
        e.set_effect(0, &[id], Some((ef, output))).unwrap();
    }
    e.set_animation_start(0, 2, Start::WithPrevious).unwrap();
    e.set_animation_start(0, 3, Start::AfterPrevious).unwrap();
    e.set_animation_timing(0, 4, 500, Some(1500)).unwrap();
    e.set_animation_timing(0, 6, 250, Some(3000)).unwrap();
    e.bytes().unwrap()
}
type Row = (Option<Effect>, bool, Start, u32, u32);
fn rows(pptx: Vec<u8>) -> Vec<Row> {
    let mut e = Editor::new(pptx).unwrap();
    e.animation_list(0).into_iter().map(|x| (x.effect, x.output, x.start, x.delay_ms, x.dur_ms)).collect()
}

#[test]
fn object_animations_survive_odp_both_ways() {
    let pptx = animated();
    let before = rows(pptx.clone());
    assert_eq!(before.len(), 13);
    let odp = from_pptx(&pptx).unwrap();
    // To check by hand in LibreOffice: ODF_VOLCAR=folder cargo test.
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::Path::new(&d).join("animations.odp"), &odp.bytes);
    }
    assert!(!odp.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", odp.warnings);
    let content = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut s).unwrap();
        s
    };
    for x in ["presentation:node-type=\"main-sequence\"", "ooo-entrance-fly-in\" presentation:preset-sub-type=\"from-left\"", "presentation:node-type=\"with-previous\"", "presentation:node-type=\"after-previous\"", "ooo-emphasis-spin", "svg:path=\"M 0 0 L 0.25 -0.1\"", "ooo-exit-wipe\" presentation:preset-sub-type=\"from-bottom\"", "smil:targetElement=\"id1_"] {
        assert!(content.contains(x), "{x} missing in {content}");
    }
    let roundtrip = to_pptx(&odp.bytes).unwrap();
    assert!(!roundtrip.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", roundtrip.warnings);
    let after = rows(roundtrip.bytes);
    assert_eq!(before, after);
}

/// An ODP page with effects as LibreOffice writes them, on shapes named by `draw:id`.
#[test]
fn libreoffice_effects_are_read() {
    let pptx = animated();
    let odp = from_pptx(&pptx).unwrap();
    // The same file with LibreOffice's own ids and the click as it writes it.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == "content.xml" {
            let s = String::from_utf8(b).unwrap().replace("id1_", "shape").replace("smil:begin=\"next\"", "smil:begin=\"next\" smil:fill=\"hold\" smil:restart=\"never\"");
            b = s.into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    let odp2 = w.finish().unwrap().into_inner();
    assert_eq!(rows(to_pptx(&odp2).unwrap().bytes), rows(pptx));
}

#[test]
fn unknown_effects_are_approximated_with_a_warning() {
    let odp = from_pptx(&animated()).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == "content.xml" {
            b = String::from_utf8(b).unwrap().replace("ooo-entrance-fade-in\"", "ooo-entrance-checkerboard\"").into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    let c = to_pptx(&w.finish().unwrap().into_inner()).unwrap();
    assert!(c.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", c.warnings);
    assert_eq!(rows(c.bytes).len(), 13);
}

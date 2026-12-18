use super::super::{a_pptx, de_pptx};
use presentacion::animacion::{Efecto, Inicio};
use presentacion::edicion::Editor;
use presentacion::transicion::Dir;

/// Every effect we know, with starts, delays and lengths that are not the default ones.
fn animated() -> Vec<u8> {
    let mut e = Editor::en_blanco();
    let efectos = [
        (Efecto::Aparecer, false),
        (Efecto::Desvanecer, false),
        (Efecto::Volar(Dir::Izq), false),
        (Efecto::Barrido(Dir::Arr), false),
        (Efecto::Zoom, false),
        (Efecto::Pulso, false),
        (Efecto::Girar, false),
        (Efecto::Trayecto(250, -100), false),
        (Efecto::Desvanecer, true),
        (Efecto::Volar(Dir::Der), true),
        (Efecto::Barrido(Dir::Aba), true),
        (Efecto::Zoom, true),
        (Efecto::Aparecer, true),
    ];
    for (k, (ef, salida)) in efectos.into_iter().enumerate() {
        let id = e.insertar_forma(0, 0, [20. + (k % 7) as f32 * 95., 60. + (k / 7) as f32 * 120., 80., 60.]).unwrap();
        e.poner_efecto(0, &[id], Some((ef, salida))).unwrap();
    }
    e.set_animation_start(0, 2, Inicio::ConAnterior).unwrap();
    e.set_animation_start(0, 3, Inicio::TrasAnterior).unwrap();
    e.set_animation_timing(0, 4, 500, Some(1500)).unwrap();
    e.set_animation_timing(0, 6, 250, Some(3000)).unwrap();
    e.bytes().unwrap()
}
type Row = (Option<Efecto>, bool, Inicio, u32, u32);
fn rows(pptx: Vec<u8>) -> Vec<Row> {
    let mut e = Editor::nuevo(pptx).unwrap();
    e.animation_list(0).into_iter().map(|x| (x.efecto, x.salida, x.inicio, x.delay_ms, x.dur_ms)).collect()
}

#[test]
fn object_animations_survive_odp_both_ways() {
    let pptx = animated();
    let antes = rows(pptx.clone());
    assert_eq!(antes.len(), 13);
    let odp = de_pptx(&pptx).unwrap();
    // To check by hand in LibreOffice: ODF_VOLCAR=folder cargo test.
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(std::path::Path::new(&d).join("animations.odp"), &odp.bytes);
    }
    assert!(!odp.avisos.iter().any(|a| a.contains("animaciones")), "{:?}", odp.avisos);
    let content = {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&odp.bytes)).unwrap();
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut s).unwrap();
        s
    };
    for x in ["presentation:node-type=\"main-sequence\"", "ooo-entrance-fly-in\" presentation:preset-sub-type=\"from-left\"", "presentation:node-type=\"with-previous\"", "presentation:node-type=\"after-previous\"", "ooo-emphasis-spin", "svg:path=\"M 0 0 L 0.25 -0.1\"", "ooo-exit-wipe\" presentation:preset-sub-type=\"from-bottom\"", "smil:targetElement=\"id1_"] {
        assert!(content.contains(x), "{x} missing in {content}");
    }
    let vuelta = a_pptx(&odp.bytes).unwrap();
    assert!(!vuelta.avisos.iter().any(|a| a.contains("animaciones")), "{:?}", vuelta.avisos);
    let despues = rows(vuelta.bytes);
    assert_eq!(antes, despues);
}

/// An ODP page with effects as LibreOffice writes them, on shapes named by `draw:id`.
#[test]
fn libreoffice_effects_are_read() {
    let pptx = animated();
    let odp = de_pptx(&pptx).unwrap();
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
    assert_eq!(rows(a_pptx(&odp2).unwrap().bytes), rows(pptx));
}

#[test]
fn unknown_effects_are_approximated_with_a_warning() {
    let odp = de_pptx(&animated()).unwrap();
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
    let c = a_pptx(&w.finish().unwrap().into_inner()).unwrap();
    assert!(c.avisos.iter().any(|a| a.contains("animaciones")), "{:?}", c.avisos);
    assert_eq!(rows(c.bytes).len(), 13);
}

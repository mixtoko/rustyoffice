use super::*;
use crate::interfaz::pruebas::Banco;

const SOUND: &[u8] = b"ID3 not really a sound";

/// A blank presentation with a sound clip on its first slide.
fn with_sound() -> Vec<u8> {
    let mut q = ooxml::Paquete::de_bytes(presentacion::edicion::Editor::en_blanco().bytes().unwrap()).unwrap();
    let cambiar = |q: &mut ooxml::Paquete, n: &str, de: &str, a: &str| {
        let s = String::from_utf8(q.parte(n).unwrap()).unwrap().replacen(de, a, 1);
        q.poner(n, s.into_bytes());
    };
    let pic = "<p:pic><p:nvPicPr><p:cNvPr id=\"40\" name=\"Sonido\"/><p:cNvPicPr/><p:nvPr><a:audioFile r:link=\"rId90\"/></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId92\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
    cambiar(&mut q, "ppt/slides/slide1.xml", "</p:spTree>", &format!("{pic}</p:spTree>"));
    cambiar(&mut q, "ppt/slides/_rels/slide1.xml.rels", "</Relationships>", "<Relationship Id=\"rId90\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio\" Target=\"../media/media1.mp3\"/><Relationship Id=\"rId92\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image9.png\"/></Relationships>");
    q.poner("ppt/media/media1.mp3", SOUND.to_vec());
    q.poner("ppt/media/image9.png", b"\x89PNG\r\n\x1a\n".to_vec());
    q.escribir().unwrap()
}

#[test]
fn a_click_on_a_clip_in_the_show_plays_it() {
    let mut b = Banco::nuevo();
    // The file stays while the test runs: the editor reads it again.
    let p = std::env::temp_dir().join(format!("oficina-ui-{}-sonido.pptx", std::process::id()));
    std::fs::write(&p, with_sound()).unwrap();
    b.app.abrir(p.clone());
    b.esperar();
    assert_eq!(b.app.hacer(Accion::Presentar), Some(Orden2::Completa(true)));
    let mut px = vec![0u32; 800 * 450];
    let mut l = Lienzo::nuevo(&mut px, 800, 450);
    b.app.pintar_pase(&mut l, 800, 450, 1.);
    // The clip is at the top left corner, 100 pt wide on a 960 pt slide.
    let r = b.app.clic_pase(40., 40.);
    let Some(Orden2::Fuera(f)) = r else { panic!("{r:?}") };
    assert_eq!(std::fs::read(&f).unwrap(), SOUND);
    assert!(f.ends_with(".mp3"));
    // Elsewhere, the show goes on.
    assert_ne!(b.app.clic_pase(600., 300.), Some(Orden2::Fuera(f)));
    std::fs::remove_file(p).unwrap();
}

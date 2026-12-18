//! .ppt hecho con LibreOffice desde un PPTX escrito a mano (`pruebas/generar.py`): se traduce
//! y se comprueba lo que enseña `presentacion`.
use ooxml::Paquete;
use std::io::Read;

const VARIADO: &[u8] = include_bytes!("../pruebas/variado.ppt");

fn parte(bytes: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn tipo_de_presentacion() {
    assert_eq!(binario::tipo(VARIADO), Some(binario::Tipo::Presentacion));
}

#[test]
fn diapositivas_texto_formas_e_imagenes() {
    let c = binario::ppt::a_pptx(VARIADO).expect("se traduce");
    assert!(c.avisos.is_empty(), "{:?}", c.avisos);
    let mut q = Paquete::de_bytes(c.bytes.clone()).unwrap();
    let mut f = dibujo::Fuentes::default();
    let p = presentacion::leer(&mut q, &mut f, &mut |_| {}).expect("presentacion lo lee");
    assert_eq!(p.paginas.len(), 3);
    assert!((p.paginas[0].ancho - 720.).abs() < 1., "{}", p.paginas[0].ancho);
    let t: Vec<String> = p.paginas.iter().map(|g| g.texto()).collect();
    assert!(t[0].contains("Presentación de prueba"), "{}", t[0]);
    assert!(t[0].contains("Primer punto con negrita y cursiva"));
    assert!(t[1].contains("Caja azul") && t[1].contains("Elipse"));
    assert!(t[2].contains("Última diapositiva: año, ñandú, €"));
    assert_eq!(p.notas[0], "Notas de la primera diapositiva");
    assert_eq!(p.notas[1], "");
    assert_eq!(p.notas[2], "Notas finales");
    // Formato: título de 44 puntos en negrita y azul, viñetas, color, fuente y subrayado.
    let s1 = parte(&c.bytes, "ppt/slides/slide1.xml");
    assert!(s1.contains(r#"sz="4400" b="1" i="0"><a:solidFill><a:srgbClr val="1F497D"/>"#), "{s1}");
    assert!(s1.contains(r#"<a:buChar char="•"/>"#));
    assert!(s1.contains(r#"<a:srgbClr val="FF0000"/>"#));
    // LibreOffice guarda la Liberation Mono como su equivalente de Windows.
    assert!(s1.contains(r#"u="sng""#) && s1.contains(r#"typeface="Courier New""#));
    assert!(s1.contains(r#"algn="ctr""#) && s1.contains(r#"algn="r""#));
    // Rectángulo relleno con borde, elipse e imagen en su sitio (914400 EMU = 1 pulgada).
    let s2 = parte(&c.bytes, "ppt/slides/slide2.xml");
    assert!(s2.contains(r#"<a:off x="914400" y="914400"/><a:ext cx="2743200" cy="1371600"/>"#), "{s2}");
    assert!(s2.contains(r#"<a:srgbClr val="4F81BD"/>"#) && s2.contains(r#"prst="ellipse""#));
    assert!(s2.contains("<p:pic>") && s2.contains(r#"<a:off x="914400" y="3657600"/>"#));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&c.bytes)).unwrap();
    assert!(z.by_name("ppt/media/imagen1.png").is_ok_and(|f| f.size() > 50));
}

/// Variantes estropeadas: ni pánicos ni cuelgues, y lo que sale lo lee `presentacion`.
#[test]
fn archivos_rotos() {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut azar = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let t = std::time::Instant::now();
    let n: usize = std::env::var("BINARIO_ESTROPEAR").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
    let mut leidos = 0;
    for k in 0..n {
        let mut b = VARIADO.to_vec();
        for _ in 0..1 + azar() % 12 {
            // Casi todo lo interesante está en el flujo PowerPoint Document, al principio.
            let i = (azar() as usize) % if k % 2 == 0 { 20_000.min(b.len()) } else { b.len() };
            b[i] = match azar() % 4 {
                0 => 0xFF,
                1 => 0,
                _ => azar() as u8,
            };
        }
        if k % 10 == 0 {
            b.truncate((azar() as usize) % b.len());
        }
        let _ = binario::tipo(&b);
        if let Ok(c) = binario::ppt::a_pptx(&b) {
            if k % 4 == 0 {
                let mut q = Paquete::de_bytes(c.bytes).unwrap();
                let mut f = dibujo::Fuentes::default();
                if presentacion::leer(&mut q, &mut f, &mut |_| {}).is_ok() {
                    leidos += 1;
                }
            }
        }
    }
    assert!(leidos > 50, "{leidos}");
    assert!(t.elapsed().as_secs() < 60);
}

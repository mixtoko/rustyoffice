//! Legacy .xls, .doc and .ppt: opened through translation, saved only in the modern format.
use super::pruebas::Banco;
use super::*;

const XLS: &[u8] = include_bytes!("../../../binario/pruebas/variado.xls");
const DOC: &[u8] = include_bytes!("../../../binario/pruebas/variado.doc");
const PPT: &[u8] = include_bytes!("../../../binario/pruebas/variado.ppt");

fn carpeta(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oficina-antiguos-{n}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Opens `datos` saved as `nombre` and waits until it is read.
fn abrir(d: &Path, nombre: &str, datos: &[u8]) -> (Banco, PathBuf) {
    let p = d.join(nombre);
    std::fs::write(&p, datos).unwrap();
    let mut b = Banco::nuevo();
    b.app.abrir(p.clone());
    b.esperar();
    (b, p)
}

/// Save goes through Save as, with the modern extension proposed; then saves there.
fn guardar_como_moderno(b: &mut Banco, original: &Path, esperado: &str) -> PathBuf {
    let id = b.app.pestanas[0].id;
    let Some(Orden2::GuardarComo { nombre, .. }) = b.accion(Accion::Guardar) else { panic!("{:?}", b.app.pestanas[0].nota) };
    assert_eq!(nombre, esperado);
    // Typing the old extension does not write the old format.
    let destino = original.with_file_name(format!("copia.{}", original.extension().unwrap().to_string_lossy()));
    b.app.evento(Evento::Guardar(id, Some(destino.clone())));
    assert!(!destino.exists());
    let nuevo = PathBuf::from(format!("{}.{}", destino.display(), esperado.rsplit('.').next().unwrap()));
    assert_eq!(b.app.pestanas[0].ruta, nuevo, "{:?}", b.app.pestanas[0].nota);
    nuevo
}

/// What the translation could not carry over is told in the tab.
fn avisos_en_la_pestana(b: &Banco, avisos: Vec<String>) {
    for a in avisos {
        assert!(b.app.pestanas[0].avisos.contains(&a), "{a}");
    }
}

#[test]
fn xls_se_edita_y_se_guarda_como_xlsx() {
    let d = carpeta("xls");
    let (mut b, p) = abrir(&d, "variado.xls", XLS);
    assert_eq!(clase(&p), Clase::Hoja);
    assert!(matches!(b.app.vista(), Some(Vista::Hoja(_))), "{:?}", b.app.pestanas[0].nota);
    avisos_en_la_pestana(&b, binario::xls::a_xlsx(XLS).unwrap().avisos);
    // A new value in an empty cell far away.
    let Vista::Hoja(v) = &mut b.app.pestanas[0].vista else { panic!() };
    v.ir_a_celda(98, 25);
    for c in "1234".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.tecla(Tecla::Intro, false);
    assert!(b.app.pestanas[0].cambiado());
    let nuevo = guardar_como_moderno(&mut b, &p, "variado.xlsx");
    assert_eq!(std::fs::read(&p).unwrap(), XLS, "the original is untouched");
    let l = ::hoja::Libro::abrir(&nuevo, &mut |_| {}).unwrap();
    let h = &l.hojas[0];
    assert_eq!(l.visible(h, 98, 25), "1234");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn doc_se_edita_y_se_guarda_como_docx() {
    let d = carpeta("doc");
    let (mut b, p) = abrir(&d, "variado.doc", DOC);
    assert_eq!(clase(&p), Clase::Word);
    let Some(Vista::Word(v)) = b.app.vista() else { panic!("{:?}", b.app.pestanas[0].nota) };
    assert!(v.laminas.is_none());
    avisos_en_la_pestana(&b, binario::doc::a_docx(DOC).unwrap().avisos);
    let c = b.app.contenido;
    b.clic(c[0] + c[2] / 2., c[1] + 150.);
    b.app.tecla(Tecla::Letra('x'), Mods::default(), Some("añadido"));
    b.pintar();
    assert!(b.app.pestanas[0].cambiado());
    let nuevo = guardar_como_moderno(&mut b, &p, "variado.docx");
    let doc = documento::Documento::abrir(&nuevo).unwrap();
    let mut todo = String::new();
    for s in &doc.secciones {
        documento::parrafos(&s.bloques, &mut |p| todo.push_str(&p.texto()));
    }
    assert!(todo.contains("añadido"));
    assert_eq!(std::fs::read(&p).unwrap(), DOC, "the original is untouched");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn ppt_se_ve() {
    let d = carpeta("ppt");
    let (b, p) = abrir(&d, "variado.ppt", PPT);
    assert_eq!(clase(&p), Clase::Diapositivas);
    assert!(b.app.es_presentacion(), "{:?}", b.app.pestanas[0].nota);
    avisos_en_la_pestana(&b, binario::ppt::a_pptx(PPT).unwrap().avisos);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn cifrado_dice_que_tiene_contrasena() {
    // Set fEncrypted in the FIB of the WordDocument stream (it starts on a sector, with 0xA5EC).
    let mut b = DOC.to_vec();
    let i = (512..b.len()).step_by(512).find(|&i| b[i..].starts_with(&[0xEC, 0xA5])).unwrap();
    b[i + 0x0B] |= 1;
    let d = carpeta("cifrado");
    let (banco, _) = abrir(&d, "secreto.doc", &b);
    let Some(Vista::Error(e)) = banco.app.vista() else { panic!("expected an error view") };
    assert!(e.contains("contraseña"), "{e}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn traduccion_fallida_se_ve_fuera() {
    // A compound file that is none of the three: LibreOffice may still know it.
    let mut b = XLS.to_vec();
    let n = b.windows(16).position(|w| w == "W\0o\0r\0k\0b\0o\0o\0k\0".as_bytes()).unwrap();
    b[n] = b'X';
    let d = carpeta("rara");
    let (banco, _) = abrir(&d, "raro.xls", &b);
    assert!(matches!(banco.app.vista(), Some(Vista::Ajena(_))));
    std::fs::remove_dir_all(&d).unwrap();
}

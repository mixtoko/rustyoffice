//! Documentos ODT abiertos, editados y guardados como ODT o DOCX.
use super::pruebas::Banco;
use super::*;

fn odt(texto: &str) -> Vec<u8> {
    let mut e = documento::edicion::Editor::en_blanco();
    let s = e.inicio();
    e.escribir((s, s), texto, &[]).unwrap();
    odf::texto::de_docx(&e.bytes().unwrap()).unwrap().bytes
}
fn texto_odt(p: &Path) -> String {
    let docx = odf::texto::a_docx(&std::fs::read(p).unwrap()).unwrap().bytes;
    let f = documento::edicion::Editor::nuevo(docx).unwrap();
    f.logico(f.inicio().p)
}

#[test]
fn abre_edita_y_guarda_un_odt() {
    let dir = std::env::temp_dir().join(format!("oficina-odt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("carta.odt");
    std::fs::write(&p, odt("Hola")).unwrap();
    assert_eq!(clase(&p), Clase::Word);
    let mut b = Banco::nuevo();
    b.app.abrir(p.clone());
    b.esperar();
    assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
    let c = b.app.contenido;
    b.clic(c[0] + c[2] / 2., c[1] + 200.);
    b.app.tecla(Tecla::Fin, Mods::default(), None);
    b.app.tecla(Tecla::Letra('x'), Mods::default(), Some(" y adiós"));
    b.pintar();
    assert!(b.app.pestanas[0].cambiado());
    // Guardar escribe ODT en el mismo archivo, y F5 lo vuelve a leer.
    b.app.hacer(Accion::Guardar);
    assert!(!b.app.pestanas[0].cambiado(), "{:?}", b.app.pestanas[0].nota);
    assert_eq!(odf::tipo(&std::fs::read(&p).unwrap()), Some(odf::Tipo::Texto));
    assert_eq!(texto_odt(&p), "Hola y adiós");
    b.app.tecla(Tecla::F5, Mods::default(), None);
    b.esperar();
    assert!(matches!(b.app.vista(), Some(Vista::Word(_))));
    // Guardar como propone .odt y deja elegir .docx.
    let id = b.app.pestanas[0].id;
    let Some(Orden2::GuardarComo { nombre, .. }) = b.app.hacer(Accion::GuardarComo) else { panic!() };
    assert_eq!(nombre, "carta.odt");
    let docx = dir.join("carta.docx");
    b.app.evento(Evento::Guardar(id, Some(docx.clone())));
    let d = documento::Documento::abrir(&docx).unwrap();
    assert_eq!(d.secciones[0].bloques.len(), 1);
    assert!(b.app.pestanas[0].ruta == docx);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn odt_roto_se_ve_fuera() {
    let mut b = Banco::nuevo();
    let mut q = ooxml::Paquete::nuevo(&[]);
    q.poner("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.poner("content.xml", b"<roto".to_vec());
    b.abrir("roto.odt", &q.escribir().unwrap());
    assert!(matches!(b.app.vista(), Some(Vista::Ajena(_))));
}

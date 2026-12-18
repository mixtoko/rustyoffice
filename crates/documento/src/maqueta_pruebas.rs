//! Pruebas de la maquetación editable: estilos, navegador, objetos y tablas.
use crate::edicion::*;
use crate::*;
use ooxml::Paquete;

pub(crate) const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(crate) fn con(cuerpo: &str) -> Editor {
    let mut q = crate::nuevo::plantilla();
    q.poner("word/document.xml", format!("<w:document xmlns:w=\"{W}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{cuerpo}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::nuevo(q.escribir().unwrap()).unwrap()
}
pub(crate) fn textos(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| v.push(p.logico()));
    }
    v
}
pub(crate) fn en(e: &Editor, p: usize, i: u32) -> Sitio {
    let mut s = e.inicio();
    for _ in 0..p {
        s.p = e.vecino(s.p, 1).unwrap();
    }
    Sitio { i, ..s }
}
pub(crate) fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
/// Guarda, vuelve a abrir lo guardado y devuelve el editor nuevo y una parte.
pub(crate) fn releido(e: &mut Editor, parte: &str) -> (Editor, String) {
    let b = e.bytes().unwrap();
    let x = String::from_utf8(Paquete::de_bytes(b.clone()).unwrap().parte(parte).unwrap().to_vec()).unwrap();
    (Editor::nuevo(b).unwrap(), x)
}
fn prop(e: &Editor, i: usize) -> (PropP, PropC) {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| v.push((p.prop.clone(), p.trozos.first().map_or((*p.fin).clone(), |t| (*t.prop).clone()))));
    }
    v.swap_remove(i)
}

#[test]
fn estilos_lista_y_nuevo_desde_la_seleccion() {
    let doc = format!("<w:p><w:pPr><w:jc w:val=\"center\"/><w:spacing w:before=\"240\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr><w:t>Rótulo</w:t></w:r></w:p>{}{}", p("uno"), p("dos"));
    let mut e = con(&doc);
    let l = e.lista_estilos();
    let normal = l.iter().find(|x| x.defecto).unwrap();
    assert_eq!((normal.id.as_str(), normal.usos), ("Normal", 3));
    assert!(l.iter().any(|x| x.id == "+heading 1" && x.datos.nombre == "Título 1"));
    let s = (en(&e, 0, 0), en(&e, 0, 3));
    let (_, id) = e.nuevo_estilo(s, "Mi rótulo", false).unwrap();
    assert!(e.nuevo_estilo(s, "mi rótulo", false).is_err());
    let (pp, c) = prop(&e, 0);
    assert_eq!((pp.estilo.as_str(), pp.alin, pp.antes, c.negrita, c.tam), (id.as_str(), Alin::Centro, 12., true, 16.));
    // El estilo nuevo se aplica a otro párrafo y lo cambia entero.
    e.parrafos_con((en(&e, 2, 0), en(&e, 2, 0)), &FormatoP::Estilo(id.clone())).unwrap();
    assert_eq!(prop(&e, 2).1.tam, 16.);
    let i = e.lista_estilos().into_iter().find(|x| x.id == id).unwrap();
    assert_eq!((i.usos, i.propio), (2, true));
    // Cambiar el estilo cambia todos los párrafos que lo usan.
    let mut d = i.datos.clone();
    (d.tam, d.cursiva, d.alin, d.interlinea, d.izq) = (20., true, Alin::Derecha, Interlinea::Multiple(1.5), 36.);
    e.modificar_estilo(s, &id, &d).unwrap();
    for k in [0, 2] {
        let (pp, c) = prop(&e, k);
        assert_eq!((c.tam, c.cursiva, c.negrita, pp.alin, pp.izq, pp.interlinea), (20., true, true, Alin::Derecha, 36., Interlinea::Multiple(1.5)));
    }
    assert_eq!(prop(&e, 1).1.tam, 11.);
    // Se guarda y se vuelve a leer igual.
    let (r, x) = releido(&mut e, "word/styles.xml");
    assert!(x.contains("Mi rótulo") && x.contains("w:customStyle=\"1\""));
    assert_eq!(prop(&r, 2).1.tam, 20.);
    // Deshacer devuelve el estilo como estaba.
    e.deshacer(false).unwrap();
    assert_eq!(prop(&e, 2).1.tam, 16.);
    e.deshacer(false).unwrap();
    assert_eq!(prop(&e, 2).1.tam, 11.);
    e.deshacer(false).unwrap();
    assert!(e.lista_estilos().iter().all(|x| x.id != id));
    assert_eq!(prop(&e, 0).1.tam, 16.);
}

#[test]
fn estilos_de_caracter_y_borrar() {
    let mut e = con(&format!("{}{}", p("una frase con énfasis"), p("otra")));
    let s = (en(&e, 0, 4), en(&e, 0, 9));
    let (_, id) = e.nuevo_estilo(s, "Destacado", true).unwrap();
    let d = e.lista_estilos().into_iter().find(|x| x.id == id).unwrap();
    assert!(d.caracter && d.usos == 1);
    let mut nuevo = d.datos.clone();
    nuevo.negrita = true;
    e.modificar_estilo(s, &id, &nuevo).unwrap();
    let q = e.parrafo(s.0.p).unwrap();
    let v: Vec<_> = q.trozos.iter().map(|t| (t.cont.largo(), t.prop.negrita)).collect();
    assert_eq!(v, [(4, false), (5, true), (13, false)]);
    e.estilo_caracter((en(&e, 1, 0), en(&e, 1, 4)), Some(&id)).unwrap();
    assert!(e.parrafo(en(&e, 1, 0).p).unwrap().trozos[0].prop.negrita);
    // Borrarlo deja los textos sin él.
    e.borrar_estilo(s, &id).unwrap();
    assert!(e.lista_estilos().iter().all(|x| x.id != id));
    assert!(!e.parrafo(en(&e, 1, 0).p).unwrap().trozos[0].prop.negrita);
    let (r, x) = releido(&mut e, "word/document.xml");
    assert!(!x.contains("rStyle"));
    assert_eq!(textos(&r), ["una frase con énfasis", "otra"]);
    e.deshacer(false).unwrap();
    assert!(e.parrafo(en(&e, 1, 0).p).unwrap().trozos[0].prop.negrita);
    // Los de Word no se borran.
    assert!(e.borrar_estilo(s, "Normal").is_err());
}

#[test]
fn estilos_de_siempre_y_base() {
    let mut e = con(&p("hola"));
    let s = (en(&e, 0, 0), en(&e, 0, 0));
    let t = e.lista_estilos().into_iter().find(|x| x.id == "+heading 2").unwrap();
    let mut d = t.datos.clone();
    d.tam = 30.;
    // Cambiar uno que no existe lo crea antes.
    e.modificar_estilo(s, "+heading 2", &d).unwrap();
    let h = e.lista_estilos().into_iter().find(|x| x.datos.nombre == "Título 2" && !x.id.starts_with('+')).unwrap();
    assert_eq!(h.datos.tam, 30.);
    let mut d = h.datos.clone();
    d.basado = h.id.clone();
    assert!(e.modificar_estilo(s, &h.id, &d).is_err());
    e.parrafos_con(s, &FormatoP::Estilo(h.id.clone())).unwrap();
    assert_eq!(prop(&e, 0).1.tam, 30.);
    assert_eq!(prop(&e, 0).0.esquema, Some(1));
}

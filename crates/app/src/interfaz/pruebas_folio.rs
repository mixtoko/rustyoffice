//! Tests for what RustyWriter adds to the interface.
use super::folio::Mas;
use super::pruebas::Banco;
use super::*;

fn doc(texto: &str) -> Banco {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    for c in texto.chars() {
        let t = c.to_string();
        let k = if c == '\n' { Tecla::Intro } else { Tecla::Letra(c.to_lowercase().next().unwrap()) };
        b.app.tecla(k, Mods::default(), Some(&t));
    }
    b.pintar();
    b
}
fn ed(b: &Banco) -> &documento::edicion::Editor {
    let Some(Vista::Word(v)) = b.app.vista() else { panic!() };
    v.editor().unwrap()
}
fn tecla(b: &mut Banco, k: Tecla, ctrl: bool, mayus: bool) {
    b.app.tecla(k, Mods { ctrl, mayus, alt: false }, None);
    b.pintar();
}
fn elegir_atras(b: &mut Banco, n: usize) {
    for _ in 0..n {
        tecla(b, Tecla::Izq, false, true);
    }
}
fn escribir(b: &mut Banco, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        b.app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
    }
    b.pintar();
}

#[test]
fn registrar_cambios_con_atajo_y_aceptar_todos() {
    let mut b = doc("Hola mundo");
    tecla(&mut b, Tecla::Letra('c'), true, true);
    assert!(ed(&b).doc.registrar);
    escribir(&mut b, " nuevo");
    tecla(&mut b, Tecla::Borrar, false, false);
    assert!(ed(&b).doc.hay_cambios);
    // The count does not include deleted text.
    let Some(Vista::Word(v)) = b.app.pestanas.get_mut(0).map(|p| &mut p.vista) else { panic!() };
    assert_eq!(v.recuento().as_deref(), Some("3 palabras, 15 caracteres"));
    b.app.hacer(Accion::Folio(Mas::DecidirTodos(false)));
    assert!(!ed(&b).doc.hay_cambios);
    let mut t = vec![];
    documento::parrafos(&ed(&b).doc.secciones[0].bloques, &mut |p| t.push(p.texto()));
    assert_eq!(t, ["Hola mundo"]);
    b.app.hacer(Accion::Deshacer);
    assert!(ed(&b).doc.hay_cambios);
}

#[test]
fn comentar_responder_y_borrar_con_el_dialogo() {
    let mut b = doc("Hola mundo");
    elegir_atras(&mut b, 5);
    b.app.hacer(Accion::Folio(Mas::Comentar));
    assert!(b.app.folio.dialogo.is_some());
    b.app.pegar("Revisar");
    tecla(&mut b, Tecla::Intro, false, true);
    escribir(&mut b, "esto");
    tecla(&mut b, Tecla::Intro, false, false);
    assert!(b.app.folio.dialogo.is_none());
    assert_eq!(ed(&b).doc.comentarios.len(), 1);
    assert_eq!(ed(&b).doc.comentarios[0].texto, "Revisar\nesto");
    // It shows in the margin, and clicking it opens its menu.
    let Some(Vista::Word(v)) = b.app.vista() else { panic!() };
    assert_eq!(v.globos().len(), 1);
    let z = b.app.zonas.iter().find(|z| z.1 == Accion::Folio(Mas::Globo(0))).map(|z| z.0).expect("comentario en el margen");
    b.app.pulsar(z[0] + 5., z[1] + 5., Mods::default(), 1);
    assert!(b.app.menu.is_some());
    b.app.hacer(Accion::Folio(Mas::Responder(0)));
    escribir(&mut b, "Hecho");
    tecla(&mut b, Tecla::Intro, false, false);
    assert_eq!(ed(&b).doc.comentarios.len(), 2);
    assert_eq!(ed(&b).doc.comentarios[1].padre, Some(0));
    b.app.hacer(Accion::Folio(Mas::Resolver(0)));
    assert!(ed(&b).doc.comentarios[0].resuelto);
    b.app.hacer(Accion::Folio(Mas::BorrarComentario(0)));
    assert!(ed(&b).doc.comentarios.is_empty());
}

#[test]
fn enlace_parrafo_y_caracteres() {
    let mut b = doc("Ver la web");
    elegir_atras(&mut b, 3);
    b.app.hacer(Accion::Folio(Mas::Enlace));
    b.app.pegar("ejemplo.org");
    tecla(&mut b, Tecla::Intro, false, false);
    let s = ed(&b).inicio();
    let s = documento::edicion::Sitio { i: 8, ..s };
    assert_eq!(ed(&b).enlace_en(s).as_deref(), Some("https://ejemplo.org"));
    // Paragraph: indentation and alignment.
    b.app.hacer(Accion::Folio(Mas::Parrafo));
    if let Some(c) = b.app.campo_folio(0) {
        c.todo();
        c.insertar("1,5");
    }
    b.app.hacer(Accion::Folio(Mas::Alinear(1)));
    b.app.hacer(Accion::Folio(Mas::Marca(0)));
    b.app.hacer(Accion::Folio(Mas::Aceptar));
    let Some(documento::Bloque::Parrafo(p)) = ed(&b).doc.secciones[0].bloques.first() else { panic!() };
    assert!((p.prop.izq - 42.52).abs() < 0.1, "{}", p.prop.izq);
    assert_eq!(p.prop.alin, documento::Alin::Centro);
    assert!(p.prop.con_siguiente);
    // Special characters: search by name and click.
    tecla(&mut b, Tecla::Fin, true, false);
    b.app.hacer(Accion::Folio(Mas::Especiales));
    escribir(&mut b, "euro");
    tecla(&mut b, Tecla::Intro, false, false);
    tecla(&mut b, Tecla::Esc, false, false);
    assert!(b.app.folio.dialogo.is_none() && b.app.herr.especiales.is_none());
    let mut t = vec![];
    documento::parrafos(&ed(&b).doc.secciones[0].bloques, &mut |p| t.push(p.texto()));
    assert_eq!(t, ["Ver la web€"]);
}

#[test]
fn notas_indice_y_marcadores() {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    b.app.hacer(Accion::Estilo(1));
    escribir(&mut b, "Capítulo");
    tecla(&mut b, Tecla::Intro, false, false);
    escribir(&mut b, "Texto");
    b.app.hacer(Accion::Folio(Mas::Nota(false)));
    escribir(&mut b, "Cita");
    assert_eq!(ed(&b).doc.notas.len(), 1);
    tecla(&mut b, Tecla::Inicio, true, false);
    b.app.hacer(Accion::Folio(Mas::Indice));
    assert!(ed(&b).hay_indice());
    // Inserting the table of contents is undone in one step.
    b.app.hacer(Accion::Deshacer);
    assert!(!ed(&b).hay_indice());
    tecla(&mut b, Tecla::Fin, true, false);
    b.app.hacer(Accion::Folio(Mas::Marcadores));
    escribir(&mut b, "aqui");
    tecla(&mut b, Tecla::Intro, false, false);
    assert_eq!(ed(&b).marcadores().len(), 1);
}

#[test]
fn buscar_palabras_completas_y_pegar_html() {
    let mut b = doc("casa casas Casa");
    b.app.hacer(Accion::Buscar);
    escribir(&mut b, "casa");
    let n = |b: &Banco| match b.app.vista() {
        Some(Vista::Word(v)) => v.hallazgos.len(),
        _ => 0,
    };
    assert_eq!(n(&b), 3);
    b.app.hacer(Accion::Herr(super::herramientas::Hr::Opcion(1)));
    assert_eq!(n(&b), 2);
    b.app.hacer(Accion::Herr(super::herramientas::Hr::Opcion(0)));
    assert_eq!(n(&b), 1);
    tecla(&mut b, Tecla::Esc, false, false);
    tecla(&mut b, Tecla::Fin, true, false);
    b.app.pegar_con(" x", Some("<p>uno <b>dos</b></p><ul><li>tres</li></ul>".into()));
    let mut t = vec![];
    documento::parrafos(&ed(&b).doc.secciones[0].bloques, &mut |p| t.push(p.texto()));
    assert_eq!(t, ["casa casas Casauno dos", "tres"]);
    // Copying from a document also produces HTML.
    tecla(&mut b, Tecla::Inicio, true, false);
    tecla(&mut b, Tecla::Fin, false, true);
    b.app.hacer(Accion::Copiar);
    assert!(b.app.tomar_html().is_some_and(|h| h.contains("<b>dos</b>")));
}

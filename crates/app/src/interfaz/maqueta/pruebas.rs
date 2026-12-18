use super::super::pruebas::Banco;
use super::*;
use documento::edicion::FormatoP;

fn banco() -> Banco {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    b
}
fn vw(b: &mut Banco) -> &mut VistaWord {
    match b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) {
        Some(Vista::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn teclea(b: &mut Banco, s: &str) {
    for c in s.chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.pintar();
}
fn tecla(b: &mut Banco, k: Tecla, m: Mods) {
    b.app.tecla(k, m, None);
    b.pintar();
}

#[test]
fn panel_de_estilos_crea_aplica_y_borra() {
    let mut b = banco();
    teclea(&mut b, "Hola");
    tecla(&mut b, Tecla::F11, Mods::default());
    assert!(b.app.maq.estilos.is_some());
    assert!(b.app.nombres_estilos().iter().any(|e| e.0 == "Normal"));
    b.app.orden_maq(Am::NuevoEstilo);
    assert!(b.app.maq.dialogo.is_some());
    teclea(&mut b, "Mío");
    tecla(&mut b, Tecla::Intro, Mods::default());
    assert!(b.app.maq.dialogo.is_none());
    let n = b.app.nombres_estilos();
    let i = n.iter().position(|e| e.0 == "Mío").expect("el estilo nuevo");
    assert_eq!(n[i].1, 1, "se aplica al párrafo");
    // Changed: bigger, and every paragraph with it changes at once.
    b.app.orden_maq(Am::Modificar(i as u16));
    let d = b.app.maq.dialogo.as_mut().unwrap();
    d.foco = 2;
    teclea(&mut b, "");
    if let Some((_, dialogo::Valor::Texto(c))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(2) {
        *c = Campo::nuevo("30");
    }
    tecla(&mut b, Tecla::Intro, Mods::default());
    assert!(vw(&mut b).paginas[0].textos.iter().any(|t| t.tam == 30.));
    let i = b.app.nombres_estilos().iter().position(|e| e.0 == "Mío").unwrap();
    b.app.orden_maq(Am::Borrar(i as u16));
    assert!(!b.app.nombres_estilos().iter().any(|e| e.0 == "Mío"));
    b.app.hacer(Accion::Deshacer);
    b.app.renovar_estilos_panel();
    assert!(b.app.nombres_estilos().iter().any(|e| e.0 == "Mío"));
    tecla(&mut b, Tecla::F11, Mods::default());
    assert!(b.app.maq.estilos.is_none());
}

#[test]
fn navegador_se_pone_al_dia_y_salta() {
    let mut b = banco();
    teclea(&mut b, "Uno");
    b.app.editar_word(|e, s| e.parrafos_con(s, &FormatoP::Estilo("+heading 1".into())));
    tecla(&mut b, Tecla::Intro, Mods::default());
    teclea(&mut b, "texto");
    tecla(&mut b, Tecla::F5, Mods { ctrl: true, ..Default::default() });
    assert_eq!(b.app.textos_nav(), ["Uno"]);
    // Writing in the heading changes its entry.
    let s = vw(&mut b).con_ed(|e| e.esquema()[0].sitio).unwrap();
    b.app.orden_maq(Am::Ir(0));
    assert_eq!(vw(&mut b).sitio_cursor().map(|x| x.p), Some(s.p));
    tecla(&mut b, Tecla::Fin, Mods::default());
    teclea(&mut b, "s");
    assert_eq!(b.app.textos_nav(), ["Unos"]);
    tecla(&mut b, Tecla::F5, Mods { ctrl: true, ..Default::default() });
    assert!(b.app.maq.nav.is_none());
}

#[test]
fn formas_se_eligen_mueven_y_borran() {
    let mut b = banco();
    teclea(&mut b, "Texto");
    b.app.orden_maq(Am::Forma(1));
    tecla(&mut b, Tecla::Intro, Mods::default());
    let o = vw(&mut b).paginas[0].objetos.clone();
    assert_eq!(o.len(), 1);
    let c = vw(&mut b).a_pantalla(0, o[0].caja);
    let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    b.app.mover(x, y);
    b.app.pulsar(x, y, Mods::default(), 1);
    b.app.mover(x + 40., y + 30.);
    b.app.soltar(x + 40., y + 30.);
    b.pintar();
    assert!(b.app.objeto_elegido());
    let k = vw(&mut b).escala();
    let n = vw(&mut b).paginas[0].objetos[0].caja;
    let nota = b.app.pestanas[0].nota.clone();
    assert!((n[0] - o[0].caja[0] - 40. / k).abs() < 1., "{n:?} {:?} {nota:?}", o[0].caja);
    tecla(&mut b, Tecla::Supr, Mods::default());
    assert!(vw(&mut b).paginas[0].objetos.is_empty());
    b.app.hacer(Accion::Deshacer);
    assert_eq!(vw(&mut b).paginas[0].objetos.len(), 1);
}

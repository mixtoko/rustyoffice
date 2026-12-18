use super::*;
use crate::interfaz::pruebas::Banco;

fn four() -> Banco {
    let mut b = Banco::nuevo();
    b.app.nueva_presentacion();
    b.pintar();
    b.app.preparar_laminas().unwrap();
    for _ in 0..3 {
        b.app.hacer(Accion::Proyector(Op::Nueva(1)));
    }
    b.pintar();
    b
}
fn settings(b: &mut Banco) -> ShowSettings {
    b.app.laminas().unwrap().editor.as_mut().unwrap().show_settings()
}

#[test]
fn slides_typed_as_lists_and_ranges() {
    assert_eq!(parse_slides("1, 3, 5-7", 9).unwrap(), vec![0, 2, 4, 5, 6]);
    assert_eq!(parse_slides("4-2;1", 9).unwrap(), vec![3, 2, 1, 0]);
    assert!(parse_slides("0", 9).is_err() && parse_slides("10", 9).is_err() && parse_slides("", 9).is_err() && parse_slides("a-b", 9).is_err());
    assert_eq!(format_slides(&[0, 2, 4, 5, 6]), "1, 3, 5-7");
    assert_eq!(format_slides(&[3, 4]), "4, 5");
}

#[test]
fn custom_shows_from_the_dialog_and_presented() {
    let mut b = four();
    b.app.hacer(Accion::Proyector(Op::Extra(OpX::CustomShows)));
    let d = b.app.dialogo.as_mut().unwrap();
    d.poner(NAME, "Corta");
    d.poner(SLIDES, "4, 2");
    b.app.tocar_dialogo(Act::Boton(NEW));
    assert_eq!(settings(&mut b).custom, vec![CustomShow { name: "Corta".into(), slides: vec![3, 1] }]);
    b.pintar();
    // A wrong list is said and changes nothing.
    b.app.dialogo.as_mut().unwrap().poner(SLIDES, "9");
    b.app.tocar_dialogo(Act::Boton(SAVE));
    assert!(b.app.dialogo.as_ref().unwrap().nota.is_some());
    b.app.cerrar_dialogo();
    // From the Slide Show menu it is presented with only its slides.
    b.app.hacer(Accion::Proyector(Op::Extra(OpX::MenuShow)));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    assert_eq!(b.app.hacer(Accion::Proyector(Op::Extra(OpX::PresentCustom(0)))), Some(Orden2::Completa(true)));
    assert_eq!(b.app.pase.as_ref().unwrap().orden, vec![3, 1]);
}

#[test]
fn settings_dialog_loop_and_start() {
    let mut b = four();
    b.app.hacer(Accion::Proyector(Op::Extra(OpX::ShowSettings)));
    b.app.tocar_dialogo(Act::Elegir(RANGE, 1));
    b.app.dialogo.as_mut().unwrap().poner(FROM, "3");
    b.app.tocar_dialogo(Act::Marcar(LOOP));
    b.pintar();
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.is_none());
    let s = settings(&mut b);
    assert_eq!((s.range, s.looping), (ShowRange::From(2), true));
    // F5 starts at the third slide; after the last one comes the first again.
    assert_eq!(b.app.tecla(Tecla::F5, Mods::default(), None), Some(Orden2::Completa(true)));
    assert_eq!(b.app.pase.as_ref().unwrap().i, 2);
    b.app.tecla(Tecla::Der, Mods::default(), None);
    b.app.tecla(Tecla::Der, Mods::default(), None);
    assert_eq!(b.app.pase.as_ref().unwrap().i, 0);
}

#[test]
fn rehearsal_records_the_time_of_each_slide() {
    let mut b = four();
    assert_eq!(b.app.hacer(Accion::Proyector(Op::Extra(OpX::Rehearse))), Some(Orden2::Completa(true)));
    let mut px = vec![0u32; 320 * 180];
    let mut l = Lienzo::nuevo(&mut px, 320, 180);
    b.app.pintar_pase(&mut l, 320, 180, 1.);
    assert!(b.app.proximo_tic_pase().is_some(), "the clock ticks");
    b.app.tecla(Tecla::Der, Mods::default(), None);
    b.app.pintar_pase(&mut l, 320, 180, 1.);
    b.app.tecla(Tecla::Esc, Mods::default(), None);
    let e = b.app.laminas().unwrap().editor.as_mut().unwrap();
    assert_eq!((e.avance(0), e.avance(1), e.avance(2)), (Some(1000), Some(1000), None));
    // One undo step takes them all back.
    b.app.hacer(Accion::Deshacer);
    let e = b.app.laminas().unwrap().editor.as_mut().unwrap();
    assert_eq!((e.avance(0), e.avance(1)), (None, None));
}

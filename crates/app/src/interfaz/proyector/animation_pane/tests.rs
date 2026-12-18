use super::*;
use crate::interfaz::pruebas::Banco;
use presentacion::animacion::Efecto;

/// A presentation with three animated shapes: the title (fade), a text box (fly in) and another
/// text box (spin).
fn animated() -> (Banco, Vec<u32>) {
    let mut b = Banco::nuevo();
    b.app.nueva_presentacion();
    b.pintar();
    b.app.preparar_laminas().unwrap();
    b.pintar();
    let v = b.app.laminas().unwrap();
    let e = v.editor.as_mut().unwrap();
    let a = e.insertar_cuadro(0, [50., 50., 200., 60.]).unwrap();
    let c = e.insertar_cuadro(0, [50., 150., 200., 60.]).unwrap();
    e.poner_efecto(0, &[a], Some((Efecto::Desvanecer, false))).unwrap();
    e.poner_efecto(0, &[c], Some((Efecto::Volar(Dir::Izq), false))).unwrap();
    e.poner_efecto(0, &[a], Some((Efecto::Girar, false))).unwrap();
    b.pintar();
    (b, vec![a, c])
}
fn pane(b: &mut Banco) -> Vec<PaneEffect> {
    b.app.laminas().unwrap().editor.as_mut().unwrap().animation_list(0)
}

#[test]
fn opens_from_the_animation_menu_without_a_shape() {
    let (mut b, _) = animated();
    b.app.laminas().unwrap().sel.clear();
    b.app.hacer(Accion::Proyector(Op::MenuAnimacion));
    assert!(b.app.menu.is_some(), "the menu offers the pane");
    b.app.menu = None;
    b.app.hacer(Accion::Proyector(Op::Extra(super::super::OpX::AnimationPane)));
    assert!(b.app.dialogo.is_some());
    b.pintar();
}

#[test]
fn reorder_remove_and_retime_from_the_dialog() {
    let (mut b, ids) = animated();
    b.app.hacer(Accion::Proyector(Op::Extra(super::super::OpX::AnimationPane)));
    b.app.tocar_dialogo(Act::Boton(DOWN));
    assert_eq!(pane(&mut b).iter().map(|e| e.shape.unwrap()).collect::<Vec<_>>(), [ids[1], ids[0], ids[0]]);
    // The moved effect stays chosen: start it with the previous one, then after it.
    b.app.tocar_dialogo(Act::Elegir(START, 2));
    let l = pane(&mut b);
    assert_eq!(l[1].inicio, Inicio::TrasAnterior);
    // Delay and duration typed in seconds, with a comma.
    let d = b.app.dialogo.as_mut().unwrap();
    d.poner(DELAY, "0,25");
    d.poner(DURATION, "1,5");
    b.app.tocar_dialogo(Act::Boton(APPLY));
    let l = pane(&mut b);
    assert_eq!((l[1].delay_ms, l[1].dur_ms), (250, 1500));
    // Wrong numbers are said, not applied.
    b.app.dialogo.as_mut().unwrap().poner(DELAY, "pronto");
    b.app.tocar_dialogo(Act::Boton(APPLY));
    assert!(b.app.dialogo.as_ref().unwrap().nota.is_some());
    b.app.dialogo.as_mut().unwrap().poner(DELAY, "0,25");
    // Another effect and another side, keeping the timing.
    b.app.tocar_dialogo(Act::Elegir(EFFECT, 3));
    b.app.tocar_dialogo(Act::Elegir(DIRECTION, 3));
    let l = pane(&mut b);
    assert_eq!((l[1].efecto, l[1].dur_ms), (Some(Efecto::Barrido(Dir::Arr)), 1500));
    b.app.tocar_dialogo(Act::Boton(REMOVE));
    assert_eq!(pane(&mut b).len(), 2);
    // Every change is one undo step.
    b.app.cerrar_dialogo();
    b.app.hacer(Accion::Deshacer);
    assert_eq!(pane(&mut b).len(), 3);
    b.pintar();
}

#[test]
fn preview_plays_the_slide_and_leaves() {
    let (mut b, _) = animated();
    b.app.hacer(Accion::Proyector(Op::Extra(super::super::OpX::AnimationPane)));
    b.app.tocar_dialogo(Act::Boton(PREVIEW));
    assert!(b.app.dialogo.is_none());
    assert_eq!(b.app.orden_pase(), Some(Orden2::Completa(true)));
    let mut px = vec![0u32; 320 * 180];
    let mut l = Lienzo::nuevo(&mut px, 320, 180);
    // Each step goes on by itself; at the end the show closes.
    for _ in 0..400 {
        b.app.pintar_pase(&mut l, 320, 180, 1.);
        if let Some(o) = b.app.orden_pase() {
            assert_eq!(o, Orden2::Completa(false));
            assert!(b.app.pase.is_none());
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the preview did not end");
}

#[test]
fn labels_and_choices() {
    assert_eq!(seconds(500), "0,5");
    assert_eq!(seconds(2000), "2");
    assert_eq!(choice_of(Efecto::Volar(Dir::Der), true), Some(7));
    assert_eq!(choice_of(Efecto::Trayecto(-10, 300), false), Some(14));
    let e = PaneEffect { shape: None, name: String::new(), efecto: None, salida: false, inicio: Inicio::TrasAnterior, delay_ms: 0, dur_ms: 500 };
    assert!(label(0, &e).starts_with("1.  →"));
}

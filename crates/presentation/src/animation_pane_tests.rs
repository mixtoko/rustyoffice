use super::*;
use crate::animacion::{anadir, efectos};
use crate::transicion::Dir;

const SLIDE: &str = r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/></p:nvSpPr><p:txBody><a:p/></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Box"/></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="4" name="Star"/></p:nvSpPr></p:sp></p:spTree></p:cSld></p:sld>"#;

fn slide() -> (Arbol, Vec<u32>) {
    let a = Arbol::leer(SLIDE.as_bytes()).unwrap();
    let t = a.raiz.hijo("cSld").unwrap().hijo("spTree").unwrap();
    let ids = t.elems().filter(|e| e.es("sp")).map(|e| e.id).collect();
    (a, ids)
}
fn three() -> (Arbol, Vec<u32>) {
    let (mut a, ids) = slide();
    anadir(&mut a, &[ids[0]], Efecto::Desvanecer, false).unwrap();
    anadir(&mut a, &[ids[1]], Efecto::Volar(Dir::Izq), false).unwrap();
    anadir(&mut a, &[ids[2]], Efecto::Girar, false).unwrap();
    (a, ids)
}
fn unique_ctn_ids(a: &Arbol) {
    let x = String::from_utf8(a.escribir()).unwrap();
    let mut seen = BTreeSet::new();
    for t in x.split("<p:cTn id=\"").skip(1) {
        assert!(seen.insert(t.split('"').next().unwrap().to_string()), "repeated cTn id in {x}");
    }
}

#[test]
fn lists_effects_with_names_and_timing() {
    let (a, ids) = three();
    let l = list(&a.raiz);
    assert_eq!(l.len(), 3);
    assert_eq!((l[0].shape, l[0].name.as_str(), l[0].efecto, l[0].inicio, l[0].delay_ms, l[0].dur_ms), (Some(ids[0]), "Title", Some(Efecto::Desvanecer), Inicio::Clic, 0, 500));
    assert_eq!((l[1].name.as_str(), l[1].efecto), ("Box", Some(Efecto::Volar(Dir::Izq))));
    assert_eq!((l[2].efecto, l[2].dur_ms), (Some(Efecto::Girar), 2000));
    assert!(editable(&a.raiz));
}

#[test]
fn reorders_and_deletes() {
    let (mut a, ids) = three();
    move_effect(&mut a, 2, 0).unwrap();
    let l = list(&a.raiz);
    assert_eq!(l.iter().map(|e| e.shape.unwrap()).collect::<Vec<_>>(), [ids[2], ids[0], ids[1]]);
    assert_eq!(efectos(&a.raiz).len(), 3);
    unique_ctn_ids(&a);
    delete(&mut a, 1).unwrap();
    let l = list(&a.raiz);
    assert_eq!(l.iter().map(|e| e.shape.unwrap()).collect::<Vec<_>>(), [ids[2], ids[1]]);
    // The title had a build entry; with its effect gone, so is the entry.
    let x = String::from_utf8(a.escribir()).unwrap();
    assert!(!x.contains("bldP spid=\"2\""), "{x}");
    delete(&mut a, 0).unwrap();
    delete(&mut a, 0).unwrap();
    assert!(!String::from_utf8(a.escribir()).unwrap().contains("timing"));
    assert!(delete(&mut a, 0).is_err());
}

#[test]
fn start_with_and_after_previous_regroups() {
    let (mut a, _) = three();
    set_start(&mut a, 1, Inicio::ConAnterior).unwrap();
    set_start(&mut a, 2, Inicio::TrasAnterior).unwrap();
    let p = efectos(&a.raiz);
    assert_eq!(p.len(), 1, "{p:?}");
    // The turn waits for the fade and the fly-in (both 500 ms).
    assert_eq!(p[0].iter().map(|x| (x.inicio, x.ini_ms)).collect::<Vec<_>>(), [(Inicio::Clic, 0), (Inicio::ConAnterior, 0), (Inicio::TrasAnterior, 500)]);
    let l = list(&a.raiz);
    assert_eq!(l.iter().map(|e| e.inicio).collect::<Vec<_>>(), [Inicio::Clic, Inicio::ConAnterior, Inicio::TrasAnterior]);
    unique_ctn_ids(&a);
    // The first one can also start by itself.
    set_start(&mut a, 0, Inicio::TrasAnterior).unwrap();
    let x = String::from_utf8(a.escribir()).unwrap();
    assert!(x.contains("evt=\"onBegin\""), "{x}");
    assert_eq!(list(&a.raiz)[0].inicio, Inicio::TrasAnterior);
    set_start(&mut a, 0, Inicio::Clic).unwrap();
    assert!(!String::from_utf8(a.escribir()).unwrap().contains("onBegin"));
}

#[test]
fn delay_and_duration() {
    let (mut a, _) = three();
    set_timing(&mut a, 1, 1500, Some(2000)).unwrap();
    let l = list(&a.raiz);
    assert_eq!((l[1].delay_ms, l[1].dur_ms), (1500, 2000));
    let p = efectos(&a.raiz);
    assert_eq!((p[1][0].ini_ms, p[1][0].dur_ms), (1500, 2000));
    // An exit fade keeps its hiding at the end when it is stretched.
    let (mut b, ids) = slide();
    anadir(&mut b, &[ids[1]], Efecto::Desvanecer, true).unwrap();
    set_timing(&mut b, 0, 0, Some(1000)).unwrap();
    let x = String::from_utf8(b.escribir()).unwrap();
    assert!(x.contains("<p:cond delay=\"998\"/>") && x.contains("dur=\"1000\""), "{x}");
    assert_eq!(list(&b.raiz)[0].dur_ms, 1000);
}

#[test]
fn change_effect_and_direction_keeps_timing() {
    let (mut a, ids) = three();
    set_start(&mut a, 1, Inicio::TrasAnterior).unwrap();
    set_timing(&mut a, 1, 250, Some(1200)).unwrap();
    set_effect(&mut a, 1, Efecto::Barrido(Dir::Arr), false).unwrap();
    let l = list(&a.raiz);
    assert_eq!((l[1].shape, l[1].efecto, l[1].inicio, l[1].delay_ms, l[1].dur_ms), (Some(ids[1]), Some(Efecto::Barrido(Dir::Arr)), Inicio::TrasAnterior, 250, 1200));
    set_effect(&mut a, 1, Efecto::Volar(Dir::Der), true).unwrap();
    let l = list(&a.raiz);
    assert_eq!((l[1].efecto, l[1].salida), (Some(Efecto::Volar(Dir::Der)), true));
    // A text shape changed to an exit gets its build entry for the exit group.
    set_effect(&mut a, 0, Efecto::Zoom, true).unwrap();
    let x = String::from_utf8(a.escribir()).unwrap();
    assert!(x.contains("<p:bldP spid=\"2\" grpId=\"1\"") && !x.contains("<p:bldP spid=\"2\" grpId=\"0\""), "{x}");
    unique_ctn_ids(&a);
}

#[test]
fn unknown_structure_is_left_alone() {
    let x = r#"<p:sld xmlns:p="p"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="a"/></p:nvSpPr></p:sp></p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id="1" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" nodeType="mainSeq"><p:childTnLst><p:excl><p:cTn id="3"/></p:excl></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"#;
    let mut a = Arbol::leer(x.as_bytes()).unwrap();
    assert!(!editable(&a.raiz));
    assert!(list(&a.raiz).is_empty());
    let antes = a.escribir();
    assert!(move_effect(&mut a, 0, 1).is_err());
    assert_eq!(a.escribir(), antes);
}

/// Writes a presentation with one shape per effect to `$SAMPLE_PPTX`, for checks by hand
/// (LibreOffice interchange, captures). `cargo test -p presentacion sample -- --ignored`.
#[test]
#[ignore]
fn sample() {
    let Ok(out) = std::env::var("SAMPLE_PPTX") else { return };
    let mut e = crate::edicion::Editor::en_blanco();
    let efectos = [(Efecto::Aparecer, false), (Efecto::Desvanecer, false), (Efecto::Volar(Dir::Izq), false), (Efecto::Barrido(Dir::Arr), false), (Efecto::Zoom, false), (Efecto::Pulso, false), (Efecto::Girar, false), (Efecto::Trayecto(250, 0), false), (Efecto::Desvanecer, true), (Efecto::Volar(Dir::Der), true), (Efecto::Barrido(Dir::Izq), false), (Efecto::Barrido(Dir::Der), false), (Efecto::Barrido(Dir::Aba), false), (Efecto::Volar(Dir::Arr), false), (Efecto::Volar(Dir::Aba), false), (Efecto::Barrido(Dir::Arr), true), (Efecto::Zoom, true), (Efecto::Aparecer, true), (Efecto::Trayecto(0, -250), false)];
    for (k, (ef, salida)) in efectos.into_iter().enumerate() {
        let id = e.insertar_forma(0, 0, [20. + (k % 7) as f32 * 95., 60. + (k / 7) as f32 * 120., 80., 60.]).unwrap();
        e.poner_efecto(0, &[id], Some((ef, salida))).unwrap();
    }
    e.set_animation_start(0, 2, Inicio::ConAnterior).unwrap();
    e.set_animation_start(0, 3, Inicio::TrasAnterior).unwrap();
    e.set_animation_timing(0, 4, 500, Some(1500)).unwrap();
    std::fs::write(out, e.bytes().unwrap()).unwrap();
}

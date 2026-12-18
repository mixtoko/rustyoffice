//! The page dialog, page borders, watermark and odd and even headers, from the interface.
use super::super::pruebas::Banco;
use super::dialogo::Valor;
use super::*;

fn banco() -> Banco {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    for c in "Hola".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.pintar();
    b
}
fn vw(b: &mut Banco) -> &mut VistaWord {
    match b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) {
        Some(Vista::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn poner(b: &mut Banco, i: usize, v: &str) {
    if let Some((_, Valor::Texto(c))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(i) {
        *c = Campo::nuevo(v);
    }
}
fn elegir(b: &mut Banco, i: usize, k: usize) {
    if let Some((_, Valor::Elige(x, _))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(i) {
        *x = k;
    }
}
fn aceptar(b: &mut Banco) {
    b.app.orden_maq(Am::Aceptar);
    b.pintar();
    let e = b.app.maq.dialogo.as_ref().and_then(|d| d.error.clone());
    assert!(b.app.maq.dialogo.is_none(), "{e:?}");
}

#[test]
fn formato_de_pagina_desde_el_dialogo() {
    let mut b = banco();
    assert!(b.app.opciones_pagina_maq().iter().any(|o| o.orden == Some(Accion::Maq(Am::FormatoPagina))));
    b.app.orden_maq(Am::FormatoPagina);
    assert!(b.app.maq.dialogo.is_some());
    b.pintar();
    // A5 lying down, roman numbers from 5, centred.
    elegir(&mut b, 0, 2);
    elegir(&mut b, 3, 1);
    poner(&mut b, 4, "1,5");
    elegir(&mut b, 10, 1);
    poner(&mut b, 11, "5");
    elegir(&mut b, 12, 1);
    aceptar(&mut b);
    let s = vw(&mut b).seccion().cloned().unwrap();
    assert!((s.ancho - 595.3).abs() < 1. && (s.alto - 419.55).abs() < 1., "{} x {}", s.ancho, s.alto);
    assert!((s.margen[0] - 42.52).abs() < 0.1);
    assert_eq!((s.num_formato.as_str(), s.num_inicial, s.vertical), ("lowerRoman", Some(5), documento::Vertical::Centro));
    assert!(vw(&mut b).paginas[0].ancho > vw(&mut b).paginas[0].alto);
    // Bad numbers keep the dialog open with the reason.
    b.app.orden_maq(Am::FormatoPagina);
    poner(&mut b, 1, "abc");
    b.app.orden_maq(Am::Aceptar);
    assert!(b.app.maq.dialogo.as_ref().is_some_and(|d| d.error.is_some()));
    b.app.orden_maq(Am::Cancelar);
}

#[test]
fn bordes_marca_de_agua_y_pares() {
    let mut b = banco();
    b.app.orden_maq(Am::BordesPagina);
    b.pintar();
    aceptar(&mut b);
    assert!(vw(&mut b).seccion().unwrap().bordes.iter().all(Option::is_some));
    b.app.orden_maq(Am::MarcaAgua);
    b.pintar();
    poner(&mut b, 0, "COPIA");
    aceptar(&mut b);
    let m = vw(&mut b).editor().unwrap().marca_agua_actual().unwrap();
    assert_eq!((m.texto.as_str(), m.diagonal), ("COPIA", true));
    assert!(vw(&mut b).paginas[0].ordenes.iter().any(|o| matches!(o, Orden::Texto { giro, .. } if *giro == 45.)));
    // Empty text takes it away.
    b.app.orden_maq(Am::MarcaAgua);
    poner(&mut b, 0, "");
    aceptar(&mut b);
    assert!(vw(&mut b).editor().unwrap().marca_agua_actual().is_none());
    b.app.orden_maq(Am::ParesImpares);
    assert!(vw(&mut b).documento().unwrap().pares_impares);
    // «Página X de Y» goes in with two live fields.
    b.app.orden_maq(Am::PaginaDe);
    let t = vw(&mut b).documento().unwrap().secciones[0].bloques.iter().find_map(|x| if let documento::Bloque::Parrafo(p) = x { Some(p.trozos.iter().filter(|t| matches!(t.cont, documento::Cont::NumPagina | documento::Cont::NumPaginas)).count()) } else { None });
    assert_eq!(t, Some(2));
}

#[test]
fn tabulaciones_con_relleno_desde_el_dialogo() {
    let mut b = banco();
    b.app.orden_maq(Am::Tabulaciones);
    assert!(b.app.maq.dialogo.is_some());
    b.pintar();
    poner(&mut b, 0, "12,5");
    elegir(&mut b, 1, 2);
    elegir(&mut b, 2, 1);
    aceptar(&mut b);
    let tabs = |b: &mut Banco| {
        let v = vw(b);
        let s = v.seleccion_actual().unwrap();
        v.editor().unwrap().parrafo(s.1.p).unwrap().prop.tabs.clone()
    };
    let t = tabs(&mut b);
    assert_eq!(t.len(), 1);
    assert!((t[0].pos - 12.5 * 28.3465).abs() < 0.5 && t[0].tipo == documento::Alin::Derecha && t[0].lider == Some('.'), "{t:?}");
    // A wrong position keeps the dialog open; «remove» clears them.
    b.app.orden_maq(Am::Tabulaciones);
    poner(&mut b, 0, "abc");
    b.app.orden_maq(Am::Aceptar);
    assert!(b.app.maq.dialogo.as_ref().is_some_and(|d| d.error.is_some()));
    poner(&mut b, 0, "");
    if let Some((_, Valor::Si(x))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(3) {
        *x = true;
    }
    aceptar(&mut b);
    assert!(tabs(&mut b).is_empty());
}

#[test]
fn reiniciar_la_numeracion_desde_el_menu() {
    let mut b = banco();
    assert!(!b.app.contexto_folio().iter().any(|o| o.orden == Some(Accion::Maq(Am::ReiniciarLista))));
    b.app.editar_word(|e, s| e.parrafos_con(s, &documento::edicion::FormatoP::Lista(Some(true))));
    b.app.tecla(Tecla::Intro, Mods::default(), None);
    for c in "dos".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.pintar();
    let marca = |b: &mut Banco| {
        let v = vw(b);
        let s = v.seleccion_actual().unwrap();
        v.editor().unwrap().parrafo(s.1.p).unwrap().marca.as_ref().map(|m| m.texto.clone()).unwrap_or_default()
    };
    assert_eq!(marca(&mut b), "2.");
    assert!(b.app.contexto_folio().iter().any(|o| o.orden == Some(Accion::Maq(Am::ReiniciarLista))));
    b.app.orden_maq(Am::ReiniciarLista);
    assert_eq!(marca(&mut b), "1.");
    b.app.orden_maq(Am::EmpezarLista);
    poner(&mut b, 0, "x");
    b.app.orden_maq(Am::Aceptar);
    assert!(b.app.maq.dialogo.as_ref().is_some_and(|d| d.error.is_some()));
    poner(&mut b, 0, "4");
    aceptar(&mut b);
    assert_eq!(marca(&mut b), "4.");
    b.app.orden_maq(Am::SeguirLista);
    assert_eq!(marca(&mut b), "2.");
}

#[test]
fn leyenda_e_indice_de_ilustraciones_desde_el_menu() {
    let mut b = banco();
    b.app.orden_maq(Am::Leyenda);
    elegir(&mut b, 0, 1);
    poner(&mut b, 1, "Ventas");
    aceptar(&mut b);
    b.app.orden_maq(Am::IndiceIlustraciones);
    elegir(&mut b, 0, 1);
    aceptar(&mut b);
    let mut t = vec![];
    if let Some(e) = vw(&mut b).editor() {
        let mut q = Some(e.inicio().p);
        while let Some(x) = q {
            t.push(e.parrafo(x).unwrap().texto());
            q = e.vecino(x, 1);
        }
    }
    assert!(t.iter().any(|x| x == "Tabla 1: Ventas"), "{t:?}");
    assert!(t.iter().any(|x| x == "Tabla 1: Ventas\t1"), "{t:?}");
}

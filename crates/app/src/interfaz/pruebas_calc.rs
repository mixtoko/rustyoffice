//! UI tests of RustyCalc's sheet tools: protection, names, filters and printing.
use super::dialogo::{Abre, Act};
use super::pruebas::Banco;
use super::*;
use ::hoja::Rango;

fn escribir(b: &mut Banco, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        b.app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap_or(c)), Mods::default(), Some(&t));
    }
}
fn hoja(b: &Banco) -> &::hoja::Hoja {
    let Some(Vista::Hoja(v)) = b.app.vista() else { panic!("not a sheet") };
    &v.libro.hojas[v.idx]
}
fn libro(b: &Banco) -> &::hoja::Libro {
    let Some(Vista::Hoja(v)) = b.app.vista() else { panic!("not a sheet") };
    &v.libro
}
fn abrir(b: &mut Banco, a: Abre) {
    b.pintar();
    b.app.tocar_dialogo(Act::Abrir(a));
    b.pintar();
}

#[test]
fn proteger_hoja_con_contrasena() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    abrir(&mut b, Abre::Proteger(Some(0)));
    assert!(b.app.dialogo.is_some());
    escribir(&mut b, "clave");
    b.tecla(Tecla::Tab, false);
    escribir(&mut b, "otra");
    b.tecla(Tecla::Intro, false);
    // Different passwords: the dialog stays and says so.
    assert!(b.app.dialogo.as_ref().is_some_and(|d| d.nota.as_deref() == Some("Las contraseñas no coinciden")));
    escribir(&mut b, "clave");
    b.tecla(Tecla::Intro, false);
    assert!(b.app.dialogo.is_none());
    assert!(hoja(&b).protegida && hoja(&b).claves.hay());
    // The typed text is never drawn.
    escribir(&mut b, "x");
    assert!(!b.app.editando(), "locked cells cannot be edited");
    // The menu now offers to unprotect; a wrong password keeps it.
    abrir(&mut b, Abre::Desproteger(Some(0)));
    escribir(&mut b, "mala");
    b.tecla(Tecla::Intro, false);
    assert!(b.app.dialogo.is_some() && hoja(&b).protegida);
    escribir(&mut b, "clave");
    b.tecla(Tecla::Intro, false);
    assert!(b.app.dialogo.is_none() && !hoja(&b).protegida);
}

#[test]
fn proteger_estructura_sin_contrasena() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    abrir(&mut b, Abre::Proteger(None));
    b.tecla(Tecla::Intro, false);
    assert!(libro(&b).estructura);
    let n = libro(&b).hojas.len();
    b.app.hacer(Accion::NuevaHoja);
    assert_eq!(libro(&b).hojas.len(), n, "no sheet can be added");
    // Without a password it is removed at once.
    abrir(&mut b, Abre::Desproteger(None));
    assert!(b.app.dialogo.is_none() && !libro(&b).estructura);
}

fn seleccion(b: &Banco) -> Rango {
    let Some(Vista::Hoja(v)) = b.app.vista() else { panic!("not a sheet") };
    v.seleccion().unwrap().0
}
/// Clicks the Name Box and types into it.
fn caja(b: &mut Banco, s: &str) {
    b.pintar();
    b.app.tocar_dialogo(Act::Nombre(super::dialogo::HaceNombre::Caja));
    assert_eq!(b.app.foco, Some(Cual::Caja));
    escribir(b, s);
    b.tecla(Tecla::Intro, false);
    b.pintar();
}

#[test]
fn cuadro_de_nombres() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    // A reference goes there.
    caja(&mut b, "c3:d5");
    assert_eq!(seleccion(&b), Rango::leer("C3:D5").unwrap());
    // A new name is defined for the selection, and then shown in the box.
    caja(&mut b, "Zona");
    assert_eq!(libro(&b).nombre("Zona", 0).map(|n| n.formula.as_str()), Some("Hoja1!$C$3:$D$5"));
    caja(&mut b, "a1");
    assert_eq!(seleccion(&b), Rango::una(0, 0));
    caja(&mut b, "zona");
    assert_eq!(seleccion(&b), Rango::leer("C3:D5").unwrap());
    // Something that is neither says so and changes nothing.
    caja(&mut b, "1x");
    assert_eq!(seleccion(&b), Rango::leer("C3:D5").unwrap());
    assert_eq!(libro(&b).nombres.len(), 1);
    // Typed in a formula, the name gives its value.
    caja(&mut b, "a1");
    escribir(&mut b, "=SUMA(Zona)+1");
    b.tecla(Tecla::Intro, false);
    assert_eq!(libro(&b).visible(hoja(&b), 0, 0), "1");
}

#[test]
fn gestionar_nombres() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    b.app.tecla(Tecla::F3, Mods { ctrl: true, ..Default::default() }, None);
    b.pintar();
    assert!(b.app.dialogo.is_some());
    // Name first; what it refers to is the selection already.
    escribir(&mut b, "Tasa");
    b.app.tocar_dialogo(Act::Boton(20));
    assert_eq!(libro(&b).nombre("Tasa", 0).map(|n| n.formula.as_str()), Some("Hoja1!$A$1"));
    // Change its scope to the sheet.
    b.app.tocar_dialogo(Act::Elegir(10, 0));
    b.app.tocar_dialogo(Act::Elegir(3, 1));
    b.app.tocar_dialogo(Act::Boton(21));
    let n = libro(&b).nombres.iter().find(|n| n.nombre == "Tasa").cloned();
    assert_eq!(n.map(|n| n.hoja), Some(Some(0)));
    // A name already there cannot be added again.
    b.app.tocar_dialogo(Act::Boton(20));
    assert!(b.app.dialogo.as_ref().is_some_and(|d| d.nota.is_some()));
    b.app.tocar_dialogo(Act::Elegir(10, 0));
    b.app.tocar_dialogo(Act::Boton(22));
    assert!(libro(&b).nombres.is_empty());
    b.tecla(Tecla::Esc, false);
    assert!(b.app.dialogo.is_none());
}

#[test]
fn filtro_estandar() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for t in ["Nombre", "Ana", "Berta", "Carlos", "Bea"] {
        escribir(&mut b, t);
        b.tecla(Tecla::Intro, false);
    }
    caja(&mut b, "a2");
    // Without a filter, the data around the cursor gets one.
    abrir(&mut b, Abre::Estandar(u16::MAX));
    escribir(&mut b, "b");
    b.app.tocar_dialogo(Act::Elegir(2, 6));
    b.tecla(Tecla::Intro, false);
    assert!(b.app.dialogo.is_none(), "{:?}", b.app.dialogo.as_ref().and_then(|d| d.nota.clone()));
    let vistas = |b: &Banco| (1..5).filter(|f| hoja(b).alto.tam(*f) > 0.).collect::<Vec<u32>>();
    assert_eq!(vistas(&b), [2, 4]);
    // Opened again it shows the condition, and a second one narrows it.
    abrir(&mut b, Abre::Estandar(0));
    assert_eq!(b.app.dialogo.as_ref().map(|d| d.texto(3).to_string()).as_deref(), Some("b"));
    b.app.tocar_dialogo(Act::Elegir(5, 2));
    b.app.dialogo.as_mut().unwrap().poner(6, "BEA");
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.is_none());
    assert_eq!(vistas(&b), [2]);
    // The largest values need a whole number.
    abrir(&mut b, Abre::Estandar(0));
    b.app.tocar_dialogo(Act::Elegir(2, 12));
    b.app.dialogo.as_mut().unwrap().poner(3, "dos");
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.as_ref().is_some_and(|d| d.nota.is_some()));
    b.tecla(Tecla::Esc, false);
    // Removing it from the column shows all.
    abrir(&mut b, Abre::Estandar(0));
    b.app.tocar_dialogo(Act::Boton(20));
    assert!(b.app.dialogo.is_none());
    assert_eq!(vistas(&b), [1, 2, 3, 4]);
}

#[test]
fn impresion_de_la_hoja() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    escribir(&mut b, "x");
    b.tecla(Tecla::Intro, false);
    abrir(&mut b, Abre::ImpresionHoja);
    b.app.tocar_dialogo(Act::Elegir(1, 2));
    {
        let d = b.app.dialogo.as_mut().unwrap();
        d.poner(3, "1");
        d.poner(5, "$1:$2");
        d.poner(6, "a");
    }
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.is_none(), "{:?}", b.app.dialogo.as_ref().and_then(|d| d.nota.clone()));
    assert_eq!(hoja(&b).impresion.ajustar, Some((1, 0)));
    assert_eq!((libro(&b).zona_impresa(0).1, libro(&b).columnas_impresas(0)), (Some((0, 1)), Some((0, 0))));
    // Wrong rows keep the dialog open.
    abrir(&mut b, Abre::ImpresionHoja);
    b.app.dialogo.as_mut().unwrap().poner(5, "x");
    b.app.tocar_dialogo(Act::Aceptar);
    assert!(b.app.dialogo.as_ref().is_some_and(|d| d.nota.is_some()));
    b.tecla(Tecla::Esc, false);
    // A page break before the cursor's row, and away again.
    caja(&mut b, "c5");
    b.app.poner_salto(true, true);
    assert_eq!(hoja(&b).impresion.saltos, (vec![4], vec![]));
    b.app.poner_salto(false, true);
    b.app.poner_salto(true, false);
    assert_eq!(hoja(&b).impresion.saltos, (vec![], vec![2]));
}

#[test]
fn insertar_imagen() {
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    caja(&mut b, "b3");
    let mut png = vec![];
    image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let r = std::env::temp_dir().join(format!("oficina-calc-im-{}.png", std::process::id()));
    std::fs::write(&r, &png).unwrap();
    let Some(Orden2::Imagen(id)) = b.app.hacer(Accion::Imagen) else { panic!("no file is asked for") };
    b.app.evento(Evento::Imagen(id, r.clone()));
    std::fs::remove_file(&r).unwrap();
    let o = &hoja(&b).objetos;
    assert_eq!(o.len(), 1);
    assert!(matches!(o[0].ancla, ::hoja::Ancla::Una(p, w, h) if (p.col, p.fila) == (1, 2) && w == 8. && h == 4.));
    b.pintar();
}

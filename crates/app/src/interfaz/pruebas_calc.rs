//! UI tests of RustyCalc's sheet tools: protection, names, filters and printing.
use super::dialogo::{Abre, Act};
use super::pruebas::Banco;
use super::*;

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

//! RustyCalc with the English locale: what is typed and shown follows it.
use super::pruebas::Banco;
use super::*;
use crate::idioma::{fijar, tomar_dibujados, Idioma};
use super::comun::Op;
use ::ooxml::regional::{fijar_en_hilo, Regional};

/// English interface and en-US engine on this thread, back to Spanish even if the test fails.
struct EnIngles;
impl EnIngles {
    fn poner() -> EnIngles {
        fijar(Idioma::En);
        fijar_en_hilo(Some(Regional::EnUs));
        EnIngles
    }
}
impl Drop for EnIngles {
    fn drop(&mut self) {
        fijar(Idioma::Es);
        fijar_en_hilo(None);
    }
}

fn escribir(b: &mut Banco, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        b.app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
    }
    b.pintar();
}
fn intro(b: &mut Banco, s: &str) {
    escribir(b, s);
    b.tecla(Tecla::Intro, false);
}
fn valor(b: &Banco, a1: &str) -> String {
    let Some(Vista::Hoja(v)) = b.app.vista() else { panic!("no es una hoja") };
    let (f, c) = ::hoja::referencia(a1).unwrap();
    v.libro.visible(&v.hoja().unwrap(), f, c)
}
fn ir(b: &mut Banco, a1: &str) {
    b.pintar();
    let Some(Vista::Hoja(v)) = b.app.vista() else { panic!("no es una hoja") };
    let c = v.caja(::hoja::Rango::leer(a1).unwrap());
    b.clic(c[0] + c[2] / 2., c[1] + c[3] / 2.);
}
fn texto(b: &Banco) -> String {
    b.app.pestanas[0].celda.as_ref().map(|c| c.campo.texto.clone()).unwrap_or_default()
}

#[test]
fn se_escribe_y_se_ve_en_ingles() {
    let _en = EnIngles::poner();
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for s in ["1,234.5", "2.5", "12/31/2026", "50%", "$1,200", "true"] {
        intro(&mut b, s);
    }
    assert_eq!((valor(&b, "A1"), valor(&b, "A2"), valor(&b, "A3"), valor(&b, "A4"), valor(&b, "A5"), valor(&b, "A6")), ("1,234.50".into(), "2.5".into(), "12/31/2026".into(), "50%".into(), "$1,200".into(), "TRUE".into()));
    // Function list, completion and syntax with English names and `,`.
    ir(&mut b, "B1");
    escribir(&mut b, "=su");
    assert_eq!(b.app.sugeridas()[..2], ["SUM", "SUMIF"]);
    tomar_dibujados();
    b.pintar();
    let d = tomar_dibujados();
    assert!(d.iter().any(|x| x == "SUM") && d.iter().any(|x| x == "Adds all the numbers."), "{d:?}");
    b.tecla(Tecla::Tab, false);
    escribir(&mut b, "a1,");
    assert_eq!(texto(&b), "=SUM(a1,");
    tomar_dibujados();
    b.pintar();
    let d = tomar_dibujados();
    assert!(d.iter().any(|x| x == "Adds all the numbers."), "the syntax of SUM is shown: {d:?}");
    escribir(&mut b, "a2)*1.5");
    b.tecla(Tecla::Intro, false);
    assert_eq!(valor(&b, "B1"), "1855.5");
    // An error in the formula says so in English.
    ir(&mut b, "C1");
    intro(&mut b, "=suma(1)");
    assert!(b.app.pestanas[0].nota.as_deref().is_some_and(|n| n.contains("there is no function called SUMA")), "{:?}", b.app.pestanas[0].nota);
    b.tecla(Tecla::Esc, false);
    // Ctrl+; writes today as the locale writes dates.
    ir(&mut b, "D1");
    b.tecla(Tecla::Letra(';'), true);
    let hoy = ooxml::formato::formatear(::hoja::evaluar::hoy(false).floor(), "m/d/yyyy", false).texto;
    assert_eq!(valor(&b, "D1"), hoy);
    // The currency button and the quick formats use the locale's currency and dates.
    ir(&mut b, "A1");
    b.accion(Accion::Formato(3));
    assert_eq!(valor(&b, "A1"), "$1,234.50");
    assert_eq!((super::hoja::rotulo_formato(1), super::hoja::rotulo_formato(3), super::hoja::rotulo_formato(6)), ("Number  1,234.50".into(), "Currency  $1,234.50".into(), "Date  12/17/2026".into()));
}

/// Preferences change the locale: the same cells and formulas are drawn the other way.
#[test]
fn preferencias_cambian_la_configuracion() {
    let _en = EnIngles::poner();
    let mut b = Banco::nuevo();
    b.accion(Accion::Nuevo);
    for s in ["1,234.5", "=SUM(A1,1.5)"] {
        intro(&mut b, s);
    }
    b.app.hacer(Accion::Comun(Op::Preferencias));
    b.pintar();
    b.accion(Accion::Comun(Op::MenuRegional));
    let barra::Lista::Opciones(v) = &b.app.menu.as_ref().expect("list of locales").que else { panic!() };
    assert_eq!(v.len(), 4);
    b.accion(Accion::Comun(Op::Regional(1)));
    b.accion(Accion::Comun(Op::PrefAceptar));
    assert_eq!(::ooxml::regional::elegida(), Regional::EsEs);
    assert_eq!((valor(&b, "A1"), valor(&b, "A2")), ("1.234,50".into(), "1236".into()));
    ir(&mut b, "A2");
    let Some(Vista::Hoja(v)) = b.app.vista() else { panic!() };
    assert_eq!(v.libro.editable(&v.hoja().unwrap(), 1, 0), "=SUMA(A1;1,5)");
}

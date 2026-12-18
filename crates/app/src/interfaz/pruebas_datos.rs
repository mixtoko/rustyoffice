//! UI tests of the Data menu: pivot tables, outline, CSV import and goal seek.
use super::datos::{Acc, Panel};
use super::pruebas::Banco;
use super::*;

impl Banco {
    fn teclear(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            self.app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
        }
        self.tecla(Tecla::Intro, false);
    }
    fn libro_datos(&self) -> &VistaHoja {
        let Some(Vista::Hoja(v)) = self.app.vista() else { panic!("not a sheet") };
        v
    }
    fn celda(&self, a1: &str) -> String {
        let (f, c) = ::hoja::referencia(a1).unwrap();
        let v = self.libro_datos();
        v.libro.visible(&v.hoja().unwrap(), f, c)
    }
    fn a(&mut self, a1: &str) {
        let c = self.libro_datos().caja(::hoja::Rango::leer(a1).unwrap());
        self.clic(c[0] + c[2] / 2., c[1] + c[3] / 2.);
    }
    /// New book with a small table in A1:B5.
    pub(super) fn tabla() -> Banco {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        for s in ["Region", "Norte", "Sur", "Norte", "Este"] {
            b.teclear(s);
        }
        b.a("B1");
        for s in ["Ventas", "10", "20", "5", "7"] {
            b.teclear(s);
        }
        b.a("A1");
        b
    }
}

#[test]
fn tabla_dinamica_desde_el_menu() {
    let mut b = Banco::tabla();
    b.accion(Accion::Dialogo(super::dialogo::Act::MenuDatos));
    b.accion(Accion::Datos(Acc::Dinamica));
    let Some(Panel::Dinamica(p)) = &b.app.datos.panel else { panic!("no panel") };
    assert_eq!(p.def.origen, ::hoja::Rango::leer("A1:B5").unwrap());
    // Region to rows with the keyboard, Ventas to values by dragging it.
    b.tecla(Tecla::Letra('3'), false);
    b.pintar();
    let campo = b.app.zonas.iter().find(|z| z.1 == Accion::Datos(Acc::DCampo(1))).unwrap().0;
    let caja = b.app.zonas.iter().find(|z| z.1 == Accion::Datos(Acc::DCaja(3))).unwrap().0;
    b.app.mover(campo[0] + 5., campo[1] + 5.);
    b.app.pulsar(campo[0] + 5., campo[1] + 5., Mods::default(), 1);
    b.app.mover(caja[0] + 20., caja[1] + 20.);
    b.pintar();
    b.app.soltar(caja[0] + 20., caja[1] + 20.);
    let Some(Panel::Dinamica(p)) = &b.app.datos.panel else { panic!("no panel") };
    assert_eq!((p.def.filas.clone(), p.def.valores.len()), (vec![0], 1));
    b.tecla(Tecla::Intro, false);
    assert!(b.app.datos.panel.is_none());
    assert_eq!(b.libro_datos().libro.hojas.len(), 2);
    assert_eq!((b.celda("A1"), b.celda("B1")), ("Region".into(), "Suma de Ventas".into()));
    assert_eq!((b.celda("A2"), b.celda("B2"), b.celda("B3"), b.celda("B5")), ("Este".into(), "7".into(), "15".into(), "42".into()));
    // Change the source, refresh from the right-click menu.
    b.app.vista_hoja().unwrap().ir_a_hoja(0);
    b.pintar();
    b.a("B2");
    b.teclear("100");
    b.app.vista_hoja().unwrap().ir_a_hoja(1);
    b.pintar();
    b.a("B3");
    let (x, y) = (b.app.raton.0, b.app.raton.1);
    b.app.pulsar_derecho(x, y);
    b.accion(Accion::Datos(Acc::Actualizar));
    assert_eq!(b.celda("B5"), "132");
    // Undo goes back to the old values.
    b.tecla(Tecla::Letra('z'), true);
    assert_eq!(b.celda("B5"), "42");
    // Changing it: Ventas becomes a count.
    b.accion(Accion::Dialogo(super::dialogo::Act::MenuDatos));
    b.accion(Accion::Datos(Acc::Dinamica));
    b.accion(Accion::Datos(Acc::DFuncion(0)));
    b.accion(Accion::Datos(Acc::Aceptar));
    assert_eq!((b.celda("B1"), b.celda("B5")), ("Cuenta de Ventas".into(), "4".into()));
}

#[test]
fn agrupar_plegar_y_subtotales() {
    let mut b = Banco::tabla();
    b.a("A2");
    b.app.tecla(Tecla::Aba, Mods { mayus: true, ..Default::default() }, None);
    b.app.tecla(Tecla::Der, Mods { alt: true, mayus: true, ..Default::default() }, None);
    b.pintar();
    let nivel = |b: &Banco, f: u32| b.libro_datos().hoja().unwrap().esquema.filas.nivel(f);
    assert_eq!((nivel(&b, 0), nivel(&b, 1), nivel(&b, 2), nivel(&b, 3)), (0, 1, 1, 0));
    // The minus button sits on the summary row, below the group.
    b.accion(Accion::Datos(Acc::Grupo(true, 3)));
    let alto = |b: &Banco, f: u32| b.libro_datos().hoja().unwrap().alto.tam(f);
    assert_eq!((alto(&b, 1), alto(&b, 2)), (0., 0.));
    b.accion(Accion::Datos(Acc::Nivel(true, 2)));
    assert!(alto(&b, 1) > 0. && alto(&b, 2) > 0.);
    // Ungrouping with the keyboard leaves no outline.
    b.a("A2");
    b.app.tecla(Tecla::Aba, Mods { mayus: true, ..Default::default() }, None);
    b.app.tecla(Tecla::Izq, Mods { alt: true, mayus: true, ..Default::default() }, None);
    assert!(b.libro_datos().hoja().unwrap().esquema.filas.vacio());
    // Subtotals by region on Ventas, with the panel.
    b.a("A1");
    b.accion(Accion::Dialogo(super::dialogo::Act::MenuDatos));
    b.accion(Accion::Datos(Acc::Subtotales));
    assert!(matches!(b.app.datos.panel, Some(Panel::Subtotales(_))));
    b.tecla(Tecla::Intro, false);
    assert!(b.app.datos.panel.is_none());
    assert_eq!((b.celda("A3"), b.celda("B3")), ("Norte Total".into(), "10".into()));
    assert_eq!((b.celda("A10"), b.celda("B10")), ("Total general".into(), "42".into()));
    b.tecla(Tecla::Letra('z'), true);
    assert_eq!(b.celda("A3"), "Sur");
}

#[test]
fn importar_csv_dudoso() {
    let mut b = Banco::nuevo();
    // Some lines have the separator and others do not: the dialog comes up.
    b.app.abrir_csv(Path::new("/nonexistent/x.csv"));
    assert!(b.app.datos.panel.is_none());
    b.abrir("dudoso.csv", b"Informe\nfecha|importe\n03/04/2024|1.5\n");
    let Some(Panel::Csv(_)) = &b.app.datos.panel else { panic!("no dialog") };
    // Start at line 2, decimal point, first column as month-day-year.
    b.accion(Accion::Datos(Acc::Foco(1)));
    b.app.tecla(Tecla::Letra('2'), Mods::default(), Some("2"));
    b.accion(Accion::Datos(Acc::CsvOpcion(2)));
    for _ in 0..3 {
        b.accion(Accion::Datos(Acc::CsvTipo(0)));
    }
    b.accion(Accion::Datos(Acc::Aceptar));
    assert!(b.app.datos.panel.is_none());
    assert_eq!((b.celda("A1"), b.celda("A2"), b.celda("B2")), ("fecha".into(), "04/03/2024".into(), "1,5".into()));
    // An ordinary CSV opens as always.
    b.abrir("bien.csv", b"a;b\n1;2\n");
    assert!(b.app.datos.panel.is_none());
}

#[test]
fn buscar_objetivo_y_estadisticas() {
    let mut b = Banco::tabla();
    b.a("C1");
    b.teclear("=B2*2");
    b.a("C1");
    b.accion(Accion::Dialogo(super::dialogo::Act::MenuDatos));
    b.accion(Accion::Datos(Acc::Objetivo));
    // The cursor was on the formula: the target value has the focus.
    for c in "50".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.tecla(Tecla::Tab, Mods::default(), None);
    for c in "b2".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.tecla(Tecla::Intro, false);
    // Found but not applied yet.
    assert_eq!(b.celda("B2"), "10");
    let Some(Panel::Objetivo(_)) = &b.app.datos.panel else { panic!("no panel: {}", b.app.pestanas[b.app.actual].nota.clone().unwrap_or_default()) };
    b.accion(Accion::Datos(Acc::Aceptar));
    assert!(b.app.datos.panel.is_none());
    assert_eq!((b.celda("B2"), b.celda("C1")), ("25".into(), "50".into()));
    b.tecla(Tecla::Letra('z'), true);
    assert_eq!(b.celda("B2"), "10");
    // Statistics of the table around the cursor, on a new sheet.
    b.a("B2");
    b.accion(Accion::Dialogo(super::dialogo::Act::MenuDatos));
    b.accion(Accion::Datos(Acc::Estadisticas));
    let v = b.libro_datos();
    assert_eq!((v.idx, v.libro.hojas[v.idx].nombre.as_str()), (1, "Estadísticas"));
    assert_eq!((b.celda("C1"), b.celda("A2"), b.celda("C2")), ("Ventas".into(), "Media".into(), "10,5".into()));
}

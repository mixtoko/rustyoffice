//! The engine in each locale: what is shown and typed changes, the file does not.
use crate::catalogo::{abierta, por_local, sugerencias, todas};
use crate::edicion::Editor;
use crate::entrada::{numero_con, Clase::*};
use crate::funciones::{a_regional, de_regional};
use crate::{Libro, Rango};
use ooxml::regional::{con, Regional::*, EN_GB, EN_US, ES_ES};
use ooxml::Paquete;

fn abrir(b: &[u8]) -> (Libro, Editor) {
    let l = Libro::de_paquete(&mut Paquete::de_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::nuevo(b.to_vec(), false).unwrap())
}
fn pon(e: &mut Editor, l: &mut Libro, v: &[(&str, &str)]) {
    for (c, t) in v {
        let p = crate::referencia(c).unwrap();
        e.escribir(l, 0, vec![(p.0, p.1, t.to_string())]).unwrap();
    }
}
fn ve(l: &Libro, c: &str) -> String {
    let p = crate::referencia(c).unwrap();
    l.visible(&l.hojas[0], p.0, p.1)
}
fn barra(l: &Libro, c: &str) -> String {
    let p = crate::referencia(c).unwrap();
    l.editable(&l.hojas[0], p.0, p.1)
}
fn editar(l: &Libro, c: &str) -> String {
    let p = crate::referencia(c).unwrap();
    l.para_editar(&l.hojas[0], p.0, p.1)
}
fn formula(l: &Libro, c: &str) -> String {
    let p = crate::referencia(c).unwrap();
    l.hojas[0].formula(p.0, p.1).unwrap_or_default()
}

#[test]
fn entrada_en_ingles() {
    let n = |t: &str| numero_con(t, 46000., false, &EN_US);
    assert_eq!((n("1.5"), n("1,234.5"), n("-3.25")), (Some((1.5, Numero)), Some((1234.5, Miles(2))), Some((-3.25, Numero))));
    assert_eq!((n("50%"), n("12.5 %")), (Some((0.5, Porcentaje(0))), Some((0.125, Porcentaje(1)))));
    assert_eq!((n("$1,200"), n("-$3.50"), n("$-3"), n("5 €")), (Some((1200., Moneda(0, '$'))), Some((-3.5, Moneda(2, '$'))), Some((-3., Moneda(0, '$'))), Some((5., Moneda(0, '€')))));
    assert_eq!((n("12/31/2026"), n("2026-12-31"), n("Dec 31, 2026"), n("31 December 2026"), n("31-Dec-2026")), (Some((46387., Fecha)), Some((46387., Fecha)), Some((46387., Fecha)), Some((46387., Fecha)), Some((46387., Fecha))));
    // Month first: 3/4 is the 4th of March.
    assert_eq!((n("3/4"), n("Jan 2025"), n("Mar 4")), (Some((45720., DiaMes)), Some((45658., MesAnio)), Some((45720., DiaMes))));
    assert_eq!((n("2:30 PM"), n("12:00 AM"), n("12/31/2026 6:00 PM")), (Some((0.6041666666666666, Hora(false))), Some((0., Hora(false))), Some((46387.75, FechaHora))));
    // What is Spanish there is text here.
    for t in ["1,5", "1.234,5", "31/12/2026", "13:00 PM", "1,2,3"] {
        assert_eq!(n(t), None, "{t}");
    }
    let g = |t: &str| numero_con(t, 46000., false, &EN_GB);
    assert_eq!((g("31/12/2026"), g("£1,200.50"), g("12/31/2026")), (Some((46387., Fecha)), Some((1200.5, Moneda(2, '£'))), None));
    let e = |t: &str| numero_con(t, 46000., false, &ES_ES);
    assert_eq!((e("1,5"), e("31/12/2026"), e("1.5"), e("12/31/2026")), (Some((1.5, Numero)), Some((46387., Fecha)), None, None));
}

#[test]
fn formulas_en_cada_configuracion() {
    let canonicas = [
        "SUM(A1,B2:C3)*1.5",
        "IF(A1>=1.5,\"a,b;c\",#N/A)",
        "_xlfn.XLOOKUP(1,'Hoja, 1'!A:A,{1,2.5;3,4})",
        "AND(TRUE,FALSE)+_xlfn.STDEV.S(A1:A3)",
        "_xlfn.LET(_xlpm.x,5,_xlpm.x+1)",
        "Tabla1[[#This Row],[Coste, €]]*2",
        "SUMIFS(C:C,A:A,\">=1.5\",B:B,\"x\")",
    ];
    let ingles = [
        "SUM(A1,B2:C3)*1.5",
        "IF(A1>=1.5,\"a,b;c\",#N/A)",
        "XLOOKUP(1,'Hoja, 1'!A:A,{1,2.5;3,4})",
        "AND(TRUE,FALSE)+STDEV.S(A1:A3)",
        "LET(x,5,x+1)",
        "Tabla1[[#This Row],[Coste, €]]*2",
        "SUMIFS(C:C,A:A,\">=1.5\",B:B,\"x\")",
    ];
    let espanol = [
        "SUMA(A1;B2:C3)*1,5",
        "SI(A1>=1,5;\"a,b;c\";#N/D)",
        "BUSCARX(1;'Hoja, 1'!A:A;{1\\2,5;3\\4})",
        "Y(VERDADERO;FALSO)+DESVEST.M(A1:A3)",
        "LET(x;5;x+1)",
        "Tabla1[[#This Row],[Coste, €]]*2",
        "SUMAR.SI.CONJUNTO(C:C;A:A;\">=1.5\";B:B;\"x\")",
    ];
    for ((c, en), es) in canonicas.iter().zip(ingles).zip(espanol) {
        assert_eq!(a_regional(c, &EN_US), en);
        assert_eq!(a_regional(c, &EN_GB), en);
        assert_eq!(a_regional(c, &ES_ES), es);
        // What is shown, typed back, is the same formula of the file.
        assert_eq!(de_regional(en, &EN_US).as_deref(), Ok(*c), "{en}");
        assert_eq!(de_regional(es, &ES_ES).as_deref(), Ok(*c), "{es}");
    }
    // Typed in English: lower case, `;` as LibreOffice also takes, unclosed brackets.
    let en = |t: &str| de_regional(t, &EN_US);
    assert_eq!(en("=sum(a1;b1)*1.5").as_deref(), Ok("SUM(A1,B1)*1.5"));
    assert_eq!(en("=if(a1>0,true,false").as_deref(), Ok("IF(A1>0,TRUE,FALSE)"));
    assert_eq!(en("={1,2;3,4}").as_deref(), Ok("{1,2;3,4}"));
    assert_eq!(en("=SUMA(A1)"), Err("there is no function called SUMA".into()));
    assert_eq!(en("=ROUND(1)"), Err("ROUND has too few arguments".into()));
    assert_eq!(en("=\"a"), Err("a quotation mark is not closed".into()));
    // Spanish still takes the file's English names.
    assert_eq!(de_regional("=SUM(A1;1,5)", &ES_ES).as_deref(), Ok("SUM(A1,1.5)"));
    assert_eq!(de_regional("=1+", &ES_ES), Err("la fórmula no está bien escrita".into()));
    assert_eq!(de_regional("=SUMA(", &ES_ES), Err("SUMA tiene pocos argumentos".into()));
}

#[test]
fn ayuda_de_funciones_en_ingles() {
    con(EnUs, || {
        let n = |p: &str| sugerencias(p, 4).iter().map(|f| f.nombre()).collect::<Vec<_>>();
        assert_eq!(n("su"), ["SUM", "SUMIF", "SUMIFS", "SUMPRODUCT"]);
        assert_eq!(n("vl"), ["VLOOKUP"]);
        assert!(n("suma").is_empty());
        let a = |t: &str| abierta(t).map(|(f, i)| (f.nombre(), i));
        assert_eq!(a("=SUM(A1,"), Some(("SUM", 1)));
        assert_eq!(a("=IF(A1>0,SUM(B1:B3),"), Some(("IF", 2)));
        assert_eq!(a("=SUM({1,2},"), Some(("SUM", 1)));
        let v = por_local("vlookup").unwrap();
        assert_eq!(v.argumentos(), ["lookup_value", "table_array", "col_index_num", "[range_lookup]"]);
        assert!(v.ayuda_local().starts_with("Looks"));
        assert!(por_local("BUSCARV").is_none());
        assert_eq!(crate::funciones::que_empiezan("xlo"), ["XLOOKUP"]);
    });
    let v = por_local("buscarv").unwrap();
    assert_eq!((v.nombre(), v.argumentos()[0]), ("BUSCARV", "valor_buscado"));
    // Same shape in both languages, so the argument being typed is the same one.
    for f in todas() {
        let (es, en): (Vec<_>, Vec<_>) = (f.sintaxis.split(';').collect(), f.sintaxis_en.split(';').collect());
        assert_eq!(es.len(), en.len(), "{}", f.ingles);
        for (a, b) in es.iter().zip(&en) {
            assert_eq!((a.starts_with('['), *a == "…"), (b.starts_with('['), *b == "…"), "{}", f.ingles);
        }
        assert!(f.ayuda_en.ends_with(['.', '…']) && f.ayuda_en.is_ascii() || f.ayuda_en.contains('…'), "{}", f.ingles);
    }
}

/// Typed in one locale, saved, opened in the other: the file holds the same formula.
#[test]
fn ida_y_vuelta_entre_configuraciones() {
    let (b, formula_en) = con(EnUs, || {
        let (mut l, mut e) = abrir(&crate::nuevo::plantilla("").escribir().unwrap());
        assert_eq!(l.hojas[0].nombre, "Sheet1");
        pon(&mut e, &mut l, &[("A1", "1,234.5"), ("A2", "2.5"), ("A3", "=SUM(A1:A2)*1.5"), ("B1", "12/31/2026"), ("B2", "$1,200"), ("B3", "50%"), ("C1", "TRUE"), ("C2", "=IF(A1>1000,\"big, very\",#N/A)"), ("C3", "=1/0")]);
        assert_eq!((ve(&l, "A1"), ve(&l, "A3"), ve(&l, "B1"), ve(&l, "B2"), ve(&l, "B3")), ("1,234.50".into(), "1855.5".into(), "12/31/2026".into(), "$1,200".into(), "50%".into()));
        assert_eq!((ve(&l, "C1"), ve(&l, "C2"), ve(&l, "C3")), ("TRUE".into(), "big, very".into(), "#DIV/0!".into()));
        assert_eq!((barra(&l, "A3"), barra(&l, "A1"), barra(&l, "B1")), ("=SUM(A1:A2)*1.5".into(), "1234.5".into(), "12/31/2026".into()));
        assert_eq!((editar(&l, "B1"), editar(&l, "B3"), editar(&l, "C1")), ("12/31/2026".into(), "50%".into(), "TRUE".into()));
        let f = formula(&l, "A3");
        (e.bytes(&l).unwrap(), f)
    });
    assert_eq!(formula_en, "SUM(A1:A2)*1.5");
    // Opened in Spanish: the same cells and formulas, as Spanish shows them.
    let (mut l, mut e) = abrir(&b);
    assert_eq!((formula(&l, "A3"), formula(&l, "C2")), ("SUM(A1:A2)*1.5".into(), "IF(A1>1000,\"big, very\",#N/A)".into()));
    assert_eq!((barra(&l, "A3"), barra(&l, "C2")), ("=SUMA(A1:A2)*1,5".into(), "=SI(A1>1000;\"big, very\";#N/D)".into()));
    assert_eq!((ve(&l, "A1"), ve(&l, "A3"), ve(&l, "B1"), ve(&l, "C1"), ve(&l, "C3")), ("1.234,50".into(), "1855,5".into(), "31/12/2026".into(), "VERDADERO".into(), "#¡DIV/0!".into()));
    // The dollar typed is part of the format: it stays a dollar.
    assert_eq!(ve(&l, "B2"), "$1.200");
    pon(&mut e, &mut l, &[("D1", "=SUMA(A1;A2)*0,5"), ("D2", "31/12/2026")]);
    let b2 = e.bytes(&l).unwrap();
    con(EnUs, || {
        let (l, _) = abrir(&b2);
        assert_eq!((formula(&l, "D1"), barra(&l, "D1"), ve(&l, "D2")), ("SUM(A1,A2)*0.5".into(), "=SUM(A1,A2)*0.5".into(), "12/31/2026".into()));
        assert_eq!(barra(&l, "A3"), "=SUM(A1:A2)*1.5");
    });
}

/// Pivot tables, subtotals and new sheets write their labels in the locale's language.
#[test]
fn rotulos_del_documento() {
    use crate::esquema::Subtotales;
    let hacer = || {
        let (mut l, mut e) = abrir(&crate::nuevo::plantilla("Datos").escribir().unwrap());
        pon(&mut e, &mut l, &[("A1", "Zona"), ("B1", "Ventas"), ("A2", "Norte"), ("B2", "1"), ("A3", "Norte"), ("B3", "2"), ("A4", "Sur"), ("B4", "4")]);
        let s = Subtotales { rango: Rango::leer("A1:B4").unwrap(), por: 0, funcion: 9, columnas: vec![1] };
        e.subtotales(&mut l, 0, &s).unwrap();
        let n = e.hoja_nueva(&mut l, 0).unwrap();
        let etiquetas: Vec<String> = (0..8).map(|f| l.visible(&l.hojas[0], f, 0)).filter(|t| t.contains("Total")).collect();
        (etiquetas, l.hojas[n].nombre.clone())
    };
    assert_eq!(con(EnUs, hacer), (vec!["Norte Total".into(), "Sur Total".into(), "Grand Total".into()], "Sheet1".into()));
    assert_eq!(hacer(), (vec!["Norte Total".into(), "Sur Total".into(), "Total general".into()], "Hoja1".into()));
    assert_eq!(con(EnUs, || crate::rotulos::de("Máx.", "Ventas")), "Max of Ventas");
    assert_eq!(crate::rotulos::de("Máx.", "Ventas"), "Máx de Ventas");
}

#[test]
fn csv_y_moneda_en_cada_configuracion() {
    use crate::csv::{detectar, entrada, TipoColumna};
    // English CSV: commas between fields, points in numbers; European ones keep commas.
    con(EnUs, || {
        assert!(detectar(b"a,b\n1.5,2\n").0.punto);
        assert!(!detectar(b"a;b\n1,5;2\n").0.punto);
        assert_eq!((entrada("1,234.5", TipoColumna::Estandar, true), entrada("1.234,5", TipoColumna::Estandar, false)), ("1234.5".into(), "1234.5".into()));
        assert_eq!(entrada("31.12.2026", TipoColumna::Fecha(0), false), "12/31/2026");
        assert_eq!(crate::csv::separador_local(), b',');
    });
    assert!(!detectar(b"a,b\n1.5,2\n").0.punto);
    assert_eq!((entrada("1,234.5", TipoColumna::Estandar, true), entrada("31.12.2026", TipoColumna::Fecha(0), false)), ("1234,5".into(), "31/12/2026".into()));
    // DOLLAR writes the locale's currency.
    let dolar = |t: &str| {
        let (mut l, mut e) = abrir(&crate::nuevo::plantilla("").escribir().unwrap());
        pon(&mut e, &mut l, &[("A1", t)]);
        ve(&l, "A1")
    };
    assert_eq!(con(EnUs, || dolar("=DOLLAR(-1234.567)")), "($1,234.57)");
    assert_eq!(dolar("=MONEDA(-1234,567)"), "-1.234,57 €");
}

/// Choosing the locale's short date stores the built-in, which every locale draws its way.
#[test]
fn fecha_corta_del_sistema() {
    let b = con(EnUs, || {
        let (mut l, mut e) = abrir(&crate::nuevo::plantilla("").escribir().unwrap());
        pon(&mut e, &mut l, &[("A1", "46387")]);
        e.estilo(&mut l, 0, Rango::una(0, 0), &|_, _| vec![crate::Estilizar::Formato("m/d/yyyy".into())]).unwrap();
        assert_eq!(ve(&l, "A1"), "12/31/2026");
        e.bytes(&l).unwrap()
    });
    let (l, _) = abrir(&b);
    assert_eq!(ve(&l, "A1"), "31/12/2026");
}

#[test]
fn tabla_dinamica_en_ingles() {
    use crate::dinamica::{calcular, pruebas::{libro, VENTAS}, Definicion, Funcion::*};
    use crate::evaluar::Valor;
    let textos = || {
        let (l, _) = libro(VENTAS);
        let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
        d.filas = vec![0];
        d.valores = vec![(2, Suma), (3, Max)];
        let c = calcular(&l, &d).unwrap();
        c.celdas.iter().filter_map(|x| if let Valor::Txt(t) = &x.2 { Some(t.clone()) } else { None }).collect::<Vec<_>>()
    };
    let en = con(EnUs, textos);
    assert!(en.contains(&"Sum of Ventas".into()) && en.contains(&"Max of Unidades".into()) && en.contains(&"Grand Total".into()) && en.contains(&"Values".into()), "{en:?}");
    let es = textos();
    assert!(es.contains(&"Suma de Ventas".into()) && es.contains(&"Total general".into()), "{es:?}");
}

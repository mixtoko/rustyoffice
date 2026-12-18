use super::*;
use crate::recalculo::completar;
use crate::{Celda, Fila};
use std::sync::Arc;

/// Sheet with a column A of values and whatever is computed in column B.
fn hoja(v: &[Valor]) -> Hoja {
    let mut h = Hoja::default();
    for (i, x) in v.iter().enumerate() {
        h.filas.push(Fila { num: i as u32, ini: h.celdas.len() as u32, estilo: None });
        h.celdas.push(Celda { col: 0, estilo: 0, tipo: Tipo::Vacia, dato: 0, formula: false });
        if *x != Valor::Vacio {
            h.poner_valor(i as u32, 0, x.clone());
        }
    }
    h
}
fn calc(h: &Hoja, f: &str) -> Option<Valor> {
    let l = Libro::default();
    Ctx::nuevo(&l, h, (9, 9), (9, 9)).calcular(&compilar(f)?)
}
#[test]
fn errores_y_textos() {
    use Valor::*;
    let h = hoja(&[Num(1.), Error(DIV0), Txt("pan de molde".into()), Txt("Pan".into()), Vacio, Txt("5".into()), Txt("1,5".into())]);
    let c = |f: &str| calc(&h, f);
    let n = |x: f64| Some(Num(x));
    assert_eq!(c("SUM(A1,A2)"), Some(Error(DIV0)));
    assert_eq!(c("IFERROR(SUM(A1:A2),7)"), n(7.));
    assert_eq!(c("SUM(A1,\"3\",TRUE)"), n(5.));
    assert_eq!(c("SUM(A1,A6)"), n(1.));
    assert_eq!(c("SUM(A1:A3*2)"), None);
    assert_eq!(c("IF(A1:A3>0,1,2)"), None);
    assert_eq!((c("A7+1"), c("\"1.5\"+1")), (n(2.5), None));
    assert_eq!((c("0.1+0.2=0.3"), c("1=1.0000001")), (Some(Log(true)), Some(Log(false))));
    assert_eq!(c("\"nan\"+1"), Some(Error(VALOR)));
    assert_eq!(c("COUNTIF(A1:A7,\"*pan*\")"), n(2.));
    assert_eq!(c("COUNTIF(A1:A7,\"p?n\")"), n(1.));
    assert_eq!(c("COUNTIF(A1:A7,\"<>pan\")"), n(6.));
    assert_eq!(c("COUNTIF(A1:A7,5)"), n(1.));
    assert_eq!(c("FIND(\" \",A3,5)"), n(7.));
    assert_eq!(c("FIND(\"z\",A3)"), Some(Error(VALOR)));
    assert_eq!(c("LEFT(A3,-1)"), Some(Error(VALOR)));
    assert_eq!(c("COUNT(A1:A7)"), n(1.));
    assert_eq!(c("COUNTA(A1:A7)"), n(6.));
    assert_eq!(c("AND(A1,A3:A4)"), Some(Log(true)));
    assert_eq!((c("WEEKDAY(45000,11)"), c("WEEKDAY(45000,2)"), c("WEEKDAY(45000)"), c("WEEKDAY(45000,17)")), (n(3.), n(3.), n(4.), n(4.)));
    assert_eq!((c("ROUND(1.005,2)"), c("ROUND(-2.5,0)"), c("ROUND(1250,-2)")), (n(1.01), n(-3.), n(1300.)));
    assert_eq!((c("ABS()"), c("MOD(1,2,3)"), c("YEAR(-1)")), (None, None, Some(Error(NUM))));
}
#[test]
fn rango_largo() {
    let h = hoja(&vec![Valor::Num(1.); 150_000]);
    assert_eq!(calc(&h, "SUM(A1:A150000)"), Some(Valor::Num(150_000.)));
}
#[test]
fn hostiles() {
    let h = hoja(&[Valor::Num(1.)]);
    assert!(compilar(&format!("1{}", "+1".repeat(2_000_000))).is_none());
    assert!(compilar(&format!("1{}", "+1".repeat(3000))).is_none());
    assert_eq!(calc(&h, &format!("1{}", "+1".repeat(900))), Some(Valor::Num(901.)));
    let f = format!("{}1{}", "ABS(".repeat(50), ")".repeat(50));
    assert_eq!(calc(&h, &f), Some(Valor::Num(1.)));
    let t = Instante::now();
    assert_eq!(calc(&h, &format!("{}1{}", "ISERROR(".repeat(50), ")".repeat(50))), Some(Valor::Log(false)));
    assert!(t.elapsed().as_secs() < 2);
}
use std::time::Instant as Instante;

fn con_formulas(n: u32, f: impl Fn(u32) -> String) -> (Libro, Vec<(usize, u32, u32)>) {
    let mut h = hoja(&vec![Valor::Num(1.); n as usize]);
    h.celdas = (0..n).flat_map(|_| [Celda { col: 0, estilo: 0, tipo: Tipo::Num, dato: 1f64.to_bits(), formula: false }, Celda { col: 1, estilo: 0, tipo: Tipo::Vacia, dato: 0, formula: true }]).collect();
    h.filas.iter_mut().enumerate().for_each(|(i, x)| x.ini = i as u32 * 2);
    h.formulas = (0..n).map(|i| (i, 1, crate::Formula::Propia(f(i).into()))).collect();
    h.sin_valor = (0..n).map(|i| (i, 1)).collect();
    h.cargada = true;
    (Libro { hojas: vec![Arc::new(h)], ..Default::default() }, (0..n).map(|i| (0, i, 1)).collect())
}
#[test]
fn cadenas_ciclos_y_texto_que_crece() {
    let t = Instante::now();
    let b = |l: &Libro, f| valor_celda(l, &l.hojas[0], f, 1);
    let quedan = |l: &Libro| l.hojas[0].sin_valor.len();
    let (mut l, sin) = con_formulas(30_000, |i| if i == 0 { "A1".into() } else { format!("B{}+A{}", i, i + 1) });
    completar(&mut l, &sin);
    assert_eq!((quedan(&l), b(&l, 29_999)), (0, Num(30_000.)));
    // The other way round: each one needs the next.
    let (mut l, sin) = con_formulas(30_000, |i| if i == 29_999 { "1".into() } else { format!("B{}+1", i + 2) });
    completar(&mut l, &sin);
    assert_eq!((quedan(&l), b(&l, 0)), (0, Num(30_000.)));
    assert!(t.elapsed().as_secs() < 5);
    let (mut l, sin) = con_formulas(4, |i| ["B2", "B1", "A1", "B1+1"][i as usize].into());
    completar(&mut l, &sin);
    assert_eq!(quedan(&l), 3);
    let (mut l, sin) = con_formulas(40, |i| if i == 0 { "\"ab\"".into() } else { format!("B{i}&B{i}") });
    completar(&mut l, &sin);
    assert!(l.hojas[0].textos.len() < 100_000);
    assert_eq!(b(&l, 39), Error(VALOR));
    // DESREF leads to a cell that has not been computed yet.
    let (mut l, sin) = con_formulas(3, |i| ["OFFSET(A1,2,1)+1", "INDIRECT(\"B1\")+1", "5"][i as usize].into());
    completar(&mut l, &sin);
    assert_eq!((b(&l, 0), b(&l, 1)), (Num(6.), Num(7.)));
}
#[test]
fn quien_depende() {
    use crate::recalculo::Grafo;
    let (l, _) = con_formulas(6, |i| ["A1+1", "SUM(A1:A3)", "B2*2", "SUM(A:A)", "A5", "SUM(B1:B5)"][i as usize].into());
    let g = Grafo::nuevo(&l);
    let mut v = g.afectadas(&l, &[(0, 0, 0)]);
    v.sort();
    assert_eq!(v.iter().map(|p| p.1).collect::<Vec<_>>(), [0, 1, 2, 3, 5]);
    assert_eq!(g.afectadas(&l, &[(0, 4, 0)]).len(), 3);
    assert_eq!(g.afectadas(&l, &[(0, 9, 5)]).len(), 0);
}
#[test]
fn grafo_en_hilos() {
    use crate::recalculo::{preparar, Grafo};
    // Enough formulas to be read by several threads: each B adds its A to the B above.
    let (mut l, _) = con_formulas(30_000, |i| if i == 0 { "A1".into() } else { format!("A{}+B{}", i + 1, i) });
    let g = Grafo::nuevo(&l);
    assert_eq!(g.afectadas(&l, &[(0, 0, 0)]).len(), 30_000);
    let mut v = g.afectadas(&l, &[(0, 29_998, 0)]);
    v.sort();
    assert_eq!(v, [(0, 29_998, 1), (0, 29_999, 1)]);
    assert!(g.afectadas(&l, &[(0, 30_000, 0)]).is_empty());
    // Built in the background: kept while the workbook is untouched, dropped once it changes.
    assert!(preparar(&l).unwrap().recoger(&l).is_some());
    let e = preparar(&l).unwrap();
    Arc::make_mut(&mut l.hojas[0]).cargada = true;
    assert!(e.recoger(&l).is_none());
    assert!(preparar(&con_formulas(100, |_| "A1".into()).0).is_none());
}
#[test]
fn de_espanol() {
    let e = crate::funciones::a_ingles;
    assert_eq!(e("=SUMA(A1;b2:c3)").unwrap(), "SUM(A1,B2:C3)");
    assert_eq!(e("=SI(A1>=1,5;\"a;b\";#N/D)").unwrap(), "IF(A1>=1.5,\"a;b\",#N/A)");
    assert_eq!(e("=BUSCARV(1;'Hoja; 1'!A:C;2;FALSO)").unwrap(), "VLOOKUP(1,'Hoja; 1'!A:C,2,FALSE)");
    assert_eq!(e("=ÍNDICE(A1:A5;2").unwrap(), "INDEX(A1:A5,2)");
    assert_eq!(e("=SUMA({1\\2,5;3\\4})").unwrap(), "SUM({1,2.5;3,4})");
    assert_eq!(e("=sumar.si.conjunto(a:a;b:b;\">1\")").unwrap(), "SUMIFS(A:A,B:B,\">1\")");
    assert_eq!(e("=UNIRCADENAS(\" \";VERDADERO;A1:A3)").unwrap(), "_xlfn.TEXTJOIN(\" \",TRUE,A1:A3)");
    assert_eq!(e("=#¡DIV/0!").unwrap(), "#DIV/0!");
    for m in ["=SUMA(", "=1+", "=SUMA()", "=NADA(1)", "=\"a", "=A1:", "=(1;2)", "=HOY(1)", "=", "=)("] {
        assert!(e(m).is_err(), "{m} {:?}", e(m));
    }
    for f in ["SUM(A1,B2)", "IF(A1>=1.5,\"a,b\",#N/A)", "_xlfn.XLOOKUP(1,'Hoja, 1'!A:A,B:B)", "SUM({1,2;3,4})", "LOG10(A1)+1E+05", "Tabla1[[#This Row],[Coste, €]]*TRUE", "1+2%*-3^2", "A1:B2"] {
        assert_eq!(e(&crate::funciones::a_espanol(f)).as_deref(), Ok(f));
    }
}
#[test]
fn texto_segun_idioma() {
    let h = hoja(&[Num(1234.5), Num(45658.)]);
    let t = |f: &str| match calc(&h, f) {
        Some(Txt(t)) => t,
        x => format!("{x:?}"),
    };
    assert_eq!(t("TEXT(A1,\"0.00\")"), "1234,50");
    assert_eq!(t("TEXT(A1,\"#.##0,00\")"), "1.234,50");
    assert_eq!(t("TEXT(A1,\"#,##0\")"), t("TEXT(A1,\"#.##0\")"));
    assert_eq!((t("TEXT(A2,\"dd/mm/aaaa\")"), t("TEXT(A2,\"dd/mm/yyyy\")")), ("01/01/2025".into(), "01/01/2025".into()));
}
#[test]
fn funciones_nuevas() {
    use Valor::*;
    let h = hoja(&[Num(3.), Num(7.5), Num(-2.), Num(12.), Num(0.), Num(7.5), Num(100.), Num(1.005)]);
    let c = |f: &str| calc(&h, f);
    let n = |f: &str| match calc(&h, f) {
        Some(Num(x)) => x,
        x => panic!("{f}: {x:?}"),
    };
    let t = |f: &str| match calc(&h, f) {
        Some(Txt(x)) => x,
        x => panic!("{f}: {x:?}"),
    };
    let cerca = |f: &str, y: f64| assert!((n(f) - y).abs() <= 1e-9 * y.abs().max(1.), "{f}: {} ≠ {y}", n(f));
    // Checked against LibreOffice (herramientas/comparar_formulas.py).
    cerca("KURT(A1:A8)", 7.562_007_295_517_99);
    cerca("SKEW(A1:A8)", 2.726_268_714_977_25);
    cerca("TRIMMEAN(A1:A8,0.3)", 5.1675);
    cerca("_xlfn.PERCENTILE.EXC(A1:A8,0.3)", 0.7035);
    cerca("_xlfn.RANK.AVG(7.5,A1:A8)", 3.5);
    cerca("_xlfn.NORM.S.INV(0.975)", 1.959_963_984_540_05);
    cerca("_xlfn.BINOM.DIST(3,10,0.3,TRUE)", 0.649_610_718_4);
    cerca("VDB(2400,300,10,0,0.875,1.5)", 315.);
    cerca("CUMIPMT(0.09/12,360,125000,13,24,0)", -11_135.232_130_750_6);
    cerca("_xlfn.AGGREGATE(14,6,A1:A8,2)", 12.);
    assert_eq!((t("ROMAN(1999,4)"), t("_xlfn.BASE(255,16,4)"), t("DEC2BIN(-3)")), ("MIM".into(), "00FF".into(), "1111111101".into()));
    assert_eq!((t("_xlfn.TEXTBEFORE(\"a-b-c\",\"-\",-1)"), t("_xlfn.TEXTAFTER(\"a-b-c\",\"x\",,,,\"no\")")), ("a-b".into(), "no".into()));
    assert_eq!(c("_xlfn.TEXTAFTER(\"a-b-c\",\"x\")"), Some(Error(ND)));
    // Dynamic arrays inside other functions.
    cerca("SUM(_xlfn._xlws.FILTER(A1:A8,A1:A8>5))", 127.);
    cerca("INDEX(_xlfn._xlws.SORT(A1:A8,1,-1),2)", 12.);
    cerca("ROWS(_xlfn.UNIQUE(A1:A8))", 7.);
    cerca("SUM(_xlfn.SEQUENCE(4,3,2,0.5))", 57.);
    cerca("SUM(_xlfn.TAKE(A1:A8,-2))", 101.005);
    cerca("INDEX(FREQUENCY(A1:A8,{0,5,10}),2)", 2.);
    cerca("SUM(_xlfn.SEQUENCE(3)*2)", 12.);
    assert_eq!(c("_xlfn._xlws.FILTER(A1:A8,A1:A8>1000)"), Some(Error(CALC)));
    // Several cells in a single one: it needs to spill, nothing is made up.
    assert_eq!(c("_xlfn._xlws.SORT(A1:A8)"), None);
    assert_eq!(c("_xlfn.SEQUENCE(3)+1"), None);
    // LET, with values, ranges and arrays.
    cerca("_xlfn.LET(_xlpm.x,5,_xlpm.y,_xlpm.x*2,_xlpm.x+_xlpm.y)", 15.);
    cerca("_xlfn.LET(_xlpm.r,A1:A8,SUM(_xlpm.r)+ROWS(_xlpm.r))", 137.005);
    cerca("_xlfn.LET(_xlpm.s,_xlfn.SEQUENCE(3),SUM(_xlpm.s*2))", 12.);
    assert_eq!(c("_xlfn.LET(_xlpm.x,1,_xlpm.y)"), Some(Error(NOMBRE)));
}
#[test]
fn let_en_espanol() {
    let e = crate::funciones::a_ingles;
    assert_eq!(e("=LET(x;5;y;x*2;x+y)").unwrap(), "_xlfn.LET(_xlpm.x,5,_xlpm.y,_xlpm.x*2,_xlpm.x+_xlpm.y)");
    assert_eq!(crate::funciones::a_espanol("_xlfn.LET(_xlpm.x,5,_xlpm.x+1)"), "LET(x;5;x+1)");
    assert_eq!(e("=DIAS.LAB.INTL(A1;A2;11)").unwrap(), "NETWORKDAYS.INTL(A1,A2,11)");
    assert_eq!(e("=ordenar(A1:A3)").unwrap(), "_xlfn._xlws.SORT(A1:A3)");
    assert_eq!(e("=MULTIPLO.SUPERIOR.MAT(A1)").unwrap(), "_xlfn.CEILING.MATH(A1)");
    assert_eq!(e("=SUMA.CUADRADOS(1;2)").unwrap(), "SUMSQ(1,2)");
    assert_eq!(crate::funciones::a_espanol("_xlfn.STDEV.S(A1:A3)+_xlfn.NORM.DIST(1,0,1,TRUE)"), "DESVEST.M(A1:A3)+DISTR.NORM.N(1;0;1;VERDADERO)");
    assert!(e("=LAMBDA(x;x+1)").is_err());
    assert!(e("=LET(x;1;x").is_ok());
    // No panic with extra parentheses.
    let _ = e("=LET(x;1;x)))");
}
#[test]
fn ninguna_revienta() {
    // Every function in the catalog with arguments of any shape: none is left unimplemented or blows up.
    let h = hoja(&[Valor::Num(3.), Valor::Txt("x".into()), Valor::Num(-1e300)]);
    for f in crate::catalogo::todas().iter().filter(|f| f.calculable()) {
        for n in f.min..=f.max.min(4) {
            for a in ["A1:A3", "1", "-1", "\"x\"", "{1,2;3,4}", "1/0", "\"\""] {
                let r = calc(&h, &format!("{}{}({})", f.prefijo, f.ingles, vec![a; n].join(",")));
                assert_ne!(r, Some(Valor::Error(crate::evaluar::NOMBRE)), "{} sin hacer", f.ingles);
            }
        }
    }
}

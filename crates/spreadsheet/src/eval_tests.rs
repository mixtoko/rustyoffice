use super::*;
use crate::recalc::complete;
use crate::{Cell, Row};
use std::sync::Arc;

/// Sheet with a column A of values and whatever is computed in column B.
fn sheet(v: &[Value]) -> Sheet {
    let mut h = Sheet::default();
    for (i, x) in v.iter().enumerate() {
        h.rows.push(Row::new(i as u32, h.cells.len() as u32, None));
        h.cells.push(Cell { col: 0, style: 0, kind: Kind::Blank, datum: 0, formula: false });
        h.end_row();
        if *x != Value::Empty {
            h.set_value(i as u32, 0, x.clone());
        }
    }
    h
}
/// As recalculating does: arrays in the middle of a formula too.
fn in_cell(h: &Sheet, f: &str) -> Option<Value> {
    let l = Workbook::default();
    let x = Ctx::new(&l, h, (9, 9), (9, 9));
    x.is_array.set(true);
    x.compute(&crate::parse::compile_cell(f)?)
}
fn calc(h: &Sheet, f: &str) -> Option<Value> {
    let l = Workbook::default();
    Ctx::new(&l, h, (9, 9), (9, 9)).compute(&compile(f)?)
}
#[test]
fn errors_and_texts() {
    use Value::*;
    let h = sheet(&[Num(1.), Error(DIV0), Txt("pan de molde".into()), Txt("Pan".into()), Empty, Txt("5".into()), Txt("1,5".into())]);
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
    assert_eq!(c("\"nan\"+1"), Some(Error(VALUE)));
    assert_eq!(c("COUNTIF(A1:A7,\"*pan*\")"), n(2.));
    assert_eq!(c("COUNTIF(A1:A7,\"p?n\")"), n(1.));
    assert_eq!(c("COUNTIF(A1:A7,\"<>pan\")"), n(6.));
    assert_eq!(c("COUNTIF(A1:A7,5)"), n(1.));
    assert_eq!(c("FIND(\" \",A3,5)"), n(7.));
    assert_eq!(c("FIND(\"z\",A3)"), Some(Error(VALUE)));
    assert_eq!(c("LEFT(A3,-1)"), Some(Error(VALUE)));
    assert_eq!(c("COUNT(A1:A7)"), n(1.));
    assert_eq!(c("COUNTA(A1:A7)"), n(6.));
    assert_eq!(c("AND(A1,A3:A4)"), Some(Log(true)));
    assert_eq!((c("WEEKDAY(45000,11)"), c("WEEKDAY(45000,2)"), c("WEEKDAY(45000)"), c("WEEKDAY(45000,17)")), (n(3.), n(3.), n(4.), n(4.)));
    assert_eq!((c("ROUND(1.005,2)"), c("ROUND(-2.5,0)"), c("ROUND(1250,-2)")), (n(1.01), n(-3.), n(1300.)));
    assert_eq!((c("ABS()"), c("MOD(1,2,3)"), c("YEAR(-1)")), (None, None, Some(Error(NUM))));
}
#[test]
fn long_range() {
    let h = sheet(&vec![Value::Num(1.); 150_000]);
    assert_eq!(calc(&h, "SUM(A1:A150000)"), Some(Value::Num(150_000.)));
}
#[test]
fn hostile() {
    let h = sheet(&[Value::Num(1.)]);
    assert!(compile(&format!("1{}", "+1".repeat(2_000_000))).is_none());
    assert!(compile(&format!("1{}", "+1".repeat(3000))).is_none());
    assert_eq!(calc(&h, &format!("1{}", "+1".repeat(900))), Some(Value::Num(901.)));
    let f = format!("{}1{}", "ABS(".repeat(50), ")".repeat(50));
    assert_eq!(calc(&h, &f), Some(Value::Num(1.)));
    let t = testdir::CpuTimer::start();
    assert_eq!(calc(&h, &format!("{}1{}", "ISERROR(".repeat(50), ")".repeat(50))), Some(Value::Log(false)));
    assert!(t.elapsed().as_secs() < 20);
}
use std::time::Instant;

fn with_formulas(n: u32, f: impl Fn(u32) -> String) -> (Workbook, Vec<(usize, u32, u32)>) {
    let mut h = sheet(&vec![Value::Num(1.); n as usize]);
    let cells: Vec<Cell> = (0..n).flat_map(|_| [Cell { col: 0, style: 0, kind: Kind::Num, datum: 1f64.to_bits(), formula: false }, Cell { col: 1, style: 0, kind: Kind::Blank, datum: 0, formula: true }]).collect();
    (h.rows, h.cells) = Default::default();
    for (i, r) in cells.chunks(2).enumerate() {
        h.rows.push(Row::new(i as u32, i as u32 * 2, None));
        h.cells.extend_from_slice(r);
        h.end_row();
    }
    h.formulas = (0..n).map(|i| (i, 1, crate::Formula::Own(f(i).into()))).collect();
    h.no_value = (0..n).map(|i| (i, 1)).collect();
    h.loaded = true;
    (Workbook { sheets: vec![Arc::new(h)], ..Default::default() }, (0..n).map(|i| (0, i, 1)).collect())
}
#[test]
fn chains_cycles_and_growing_text() {
    let t = Instant::now();
    let b = |l: &Workbook, f| cell_value(l, &l.sheets[0], f, 1);
    let remaining = |l: &Workbook| l.sheets[0].no_value.len();
    let (mut l, sin) = with_formulas(30_000, |i| if i == 0 { "A1".into() } else { format!("B{}+A{}", i, i + 1) });
    complete(&mut l, &sin);
    assert_eq!((remaining(&l), b(&l, 29_999)), (0, Num(30_000.)));
    // The other way round: each one needs the next.
    let (mut l, sin) = with_formulas(30_000, |i| if i == 29_999 { "1".into() } else { format!("B{}+1", i + 2) });
    complete(&mut l, &sin);
    assert_eq!((remaining(&l), b(&l, 0)), (0, Num(30_000.)));
    assert!(t.elapsed().as_secs() < 40);
    let (mut l, sin) = with_formulas(4, |i| ["B2", "B1", "A1", "B1+1"][i as usize].into());
    complete(&mut l, &sin);
    assert_eq!((remaining(&l), b(&l, 3)), (2, Num(1.)));
    let (mut l, sin) = with_formulas(40, |i| if i == 0 { "\"ab\"".into() } else { format!("B{i}&B{i}") });
    complete(&mut l, &sin);
    assert!(l.sheets[0].texts.len() < 100_000);
    assert_eq!(b(&l, 39), Error(VALUE));
    // DESREF leads to a cell that has not been computed yet.
    let (mut l, sin) = with_formulas(3, |i| ["OFFSET(A1,2,1)+1", "INDIRECT(\"B1\")+1", "5"][i as usize].into());
    complete(&mut l, &sin);
    assert_eq!((b(&l, 0), b(&l, 1)), (Num(6.), Num(7.)));
}
#[test]
fn who_depends() {
    use crate::recalc::Graph;
    let (l, _) = with_formulas(6, |i| ["A1+1", "SUM(A1:A3)", "B2*2", "SUM(A:A)", "A5", "SUM(B1:B5)"][i as usize].into());
    let g = Graph::new(&l);
    let mut v = g.affected(&l, &[(0, 0, 0)]);
    v.sort();
    assert_eq!(v.iter().map(|p| p.1).collect::<Vec<_>>(), [0, 1, 2, 3, 5]);
    assert_eq!(g.affected(&l, &[(0, 4, 0)]).len(), 3);
    assert_eq!(g.affected(&l, &[(0, 9, 5)]).len(), 0);
}
#[test]
fn graph_in_threads() {
    use crate::recalc::{prepare, Graph};
    // Enough formulas to be read by several threads: each B adds its A to the B above.
    let (mut l, _) = with_formulas(30_000, |i| if i == 0 { "A1".into() } else { format!("A{}+B{}", i + 1, i) });
    let g = Graph::new(&l);
    assert_eq!(g.affected(&l, &[(0, 0, 0)]).len(), 30_000);
    let mut v = g.affected(&l, &[(0, 29_998, 0)]);
    v.sort();
    assert_eq!(v, [(0, 29_998, 1), (0, 29_999, 1)]);
    assert!(g.affected(&l, &[(0, 30_000, 0)]).is_empty());
    // Built in the background: kept while the workbook is untouched, dropped once it changes.
    assert!(prepare(&l).unwrap().collect(&l).is_some());
    let e = prepare(&l).unwrap();
    Arc::make_mut(&mut l.sheets[0]).loaded = true;
    assert!(e.collect(&l).is_none());
    assert!(prepare(&with_formulas(100, |_| "A1".into()).0).is_none());
}
#[test]
fn from_spanish() {
    let e = crate::functions::to_english;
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
        assert_eq!(e(&crate::functions::to_spanish(f)).as_deref(), Ok(f));
    }
}
#[test]
fn text_by_language() {
    let h = sheet(&[Num(1234.5), Num(45658.)]);
    let t = |f: &str| match calc(&h, f) {
        Some(Txt(t)) => t,
        x => format!("{x:?}"),
    };
    assert_eq!(t("TEXT(A1,\"0.00\")"), "1234,50");
    assert_eq!((t("TEXT(A1,\"General;-General\")"), t("TEXT(-3,\"General;-General\")")), ("1234,5".into(), "-3".into()));
    assert_eq!(t("TEXT(A1,\"#.##0,00\")"), "1.234,50");
    assert_eq!(t("TEXT(A1,\"#,##0\")"), t("TEXT(A1,\"#.##0\")"));
    assert_eq!((t("TEXT(A2,\"dd/mm/aaaa\")"), t("TEXT(A2,\"dd/mm/yyyy\")")), ("01/01/2025".into(), "01/01/2025".into()));
}
#[test]
fn new_functions() {
    use Value::*;
    let h = sheet(&[Num(3.), Num(7.5), Num(-2.), Num(12.), Num(0.), Num(7.5), Num(100.), Num(1.005)]);
    let c = |f: &str| calc(&h, f);
    let n = |f: &str| match calc(&h, f) {
        Some(Num(x)) => x,
        x => panic!("{f}: {x:?}"),
    };
    let t = |f: &str| match calc(&h, f) {
        Some(Txt(x)) => x,
        x => panic!("{f}: {x:?}"),
    };
    let near = |f: &str, y: f64| assert!((n(f) - y).abs() <= 1e-9 * y.abs().max(1.), "{f}: {} ≠ {y}", n(f));
    // Checked against LibreOffice (tools/compare_formulas.py).
    near("KURT(A1:A8)", 7.562_007_295_517_99);
    near("SKEW(A1:A8)", 2.726_268_714_977_25);
    // Fewer than four, or than three, are none too.
    for f in ["KURT(Z1:Z9)", "SKEW(Z1:Z9)", "_xlfn.SKEW.P(Z1:Z9)", "KURT(A1:A3)", "SKEW(A1:A2)"] {
        assert_eq!(calc(&h, f), Some(Error(DIV0)), "{f}");
    }
    near("TRIMMEAN(A1:A8,0.3)", 5.1675);
    near("_xlfn.PERCENTILE.EXC(A1:A8,0.3)", 0.7035);
    near("_xlfn.RANK.AVG(7.5,A1:A8)", 3.5);
    near("_xlfn.NORM.S.INV(0.975)", 1.959_963_984_540_05);
    near("_xlfn.BINOM.DIST(3,10,0.3,TRUE)", 0.649_610_718_4);
    near("VDB(2400,300,10,0,0.875,1.5)", 315.);
    near("CUMIPMT(0.09/12,360,125000,13,24,0)", -11_135.232_130_750_6);
    near("_xlfn.AGGREGATE(14,6,A1:A8,2)", 12.);
    assert_eq!((t("ROMAN(1999,4)"), t("_xlfn.BASE(255,16,4)"), t("DEC2BIN(-3)")), ("MIM".into(), "00FF".into(), "1111111101".into()));
    assert_eq!((t("_xlfn.TEXTBEFORE(\"a-b-c\",\"-\",-1)"), t("_xlfn.TEXTAFTER(\"a-b-c\",\"x\",,,,\"no\")")), ("a-b".into(), "no".into()));
    assert_eq!(c("_xlfn.TEXTAFTER(\"a-b-c\",\"x\")"), Some(Error(ND)));
    // Dynamic arrays inside other functions.
    near("SUM(_xlfn._xlws.FILTER(A1:A8,A1:A8>5))", 127.);
    near("INDEX(_xlfn._xlws.SORT(A1:A8,1,-1),2)", 12.);
    near("ROWS(_xlfn.UNIQUE(A1:A8))", 7.);
    near("SUM(_xlfn.SEQUENCE(4,3,2,0.5))", 57.);
    near("SUM(_xlfn.TAKE(A1:A8,-2))", 101.005);
    near("INDEX(FREQUENCY(A1:A8,{0,5,10}),2)", 2.);
    near("SUM(_xlfn.SEQUENCE(3)*2)", 12.);
    assert_eq!(c("_xlfn._xlws.FILTER(A1:A8,A1:A8>1000)"), Some(Error(CALC)));
    assert_eq!(c("_xlfn._xlws.FILTER(A1:A8,1/0)"), Some(Error(DIV0)));
    // Several cells in a single one: it needs to spill, nothing is made up.
    assert_eq!(c("_xlfn._xlws.SORT(A1:A8)"), None);
    assert_eq!(c("_xlfn.SEQUENCE(3)+1"), None);
    // LET, with values, ranges and arrays.
    near("_xlfn.LET(_xlpm.x,5,_xlpm.y,_xlpm.x*2,_xlpm.x+_xlpm.y)", 15.);
    near("_xlfn.LET(_xlpm.r,A1:A8,SUM(_xlpm.r)+ROWS(_xlpm.r))", 137.005);
    near("_xlfn.LET(_xlpm.s,_xlfn.SEQUENCE(3),SUM(_xlpm.s*2))", 12.);
    assert_eq!(c("_xlfn.LET(_xlpm.x,1,_xlpm.y)"), Some(Error(NAME)));
}
#[test]
fn let_in_spanish() {
    let e = crate::functions::to_english;
    assert_eq!(e("=LET(x;5;y;x*2;x+y)").unwrap(), "_xlfn.LET(_xlpm.x,5,_xlpm.y,_xlpm.x*2,_xlpm.x+_xlpm.y)");
    assert_eq!(crate::functions::to_spanish("_xlfn.LET(_xlpm.x,5,_xlpm.x+1)"), "LET(x;5;x+1)");
    assert_eq!(e("=DIAS.LAB.INTL(A1;A2;11)").unwrap(), "NETWORKDAYS.INTL(A1,A2,11)");
    assert_eq!(e("=ordenar(A1:A3)").unwrap(), "_xlfn._xlws.SORT(A1:A3)");
    assert_eq!(e("=MULTIPLO.SUPERIOR.MAT(A1)").unwrap(), "_xlfn.CEILING.MATH(A1)");
    assert_eq!(e("=SUMA.CUADRADOS(1;2)").unwrap(), "SUMSQ(1,2)");
    assert_eq!(crate::functions::to_spanish("_xlfn.STDEV.S(A1:A3)+_xlfn.NORM.DIST(1,0,1,TRUE)"), "DESVEST.M(A1:A3)+DISTR.NORM.N(1;0;1;VERDADERO)");
    assert_eq!(e("=LAMBDA(x;[y];x+1)(2)").unwrap(), "_xlfn.LAMBDA(_xlpm.x,_xlop.y,_xlpm.x+1)(2)");
    assert!(e("=LET(x;1;x").is_ok());
    // No panic with extra parentheses.
    let _ = e("=LET(x;1;x)))");
}
#[test]
fn none_crashes() {
    // Every function in the catalog with arguments of any shape: none is left unimplemented or blows up.
    let h = sheet(&[Value::Num(3.), Value::Txt("x".into()), Value::Num(-1e300)]);
    for f in crate::catalog::every().iter().filter(|f| f.calculable()) {
        for n in f.min..=f.max.min(4) {
            for a in ["A1:A3", "1", "-1", "\"x\"", "{1,2;3,4}", "1/0", "\"\""] {
                let r = calc(&h, &format!("{}{}({})", f.prefix, f.english, vec![a; n].join(",")));
                assert_ne!(r, Some(Value::Error(crate::eval::NAME)), "{} sin hacer", f.english);
            }
        }
    }
}

#[test]
fn lambdas() {
    let h = sheet(&(1..=6).map(|i| Value::Num(i as f64)).collect::<Vec<_>>());
    // As it is typed in Spanish, through the file's form.
    let c = |f: &str| calc(&h, &crate::functions::to_english(f).unwrap_or_else(|e| panic!("{f}: {e}")));
    let n = |x: f64| Some(Value::Num(x));
    assert_eq!(c("=LAMBDA(x;y;x*y)(3;4)"), n(12.));
    assert_eq!(c("=LAMBDA(x;[y];SI(ISOMITTED(y);x;x+y))(3)"), n(3.));
    assert_eq!(c("=LAMBDA(x;[y];SI(ISOMITTED(y);x;x+y))(3;4)"), n(7.));
    assert_eq!(c("=LET(f;LAMBDA(x;x^2);f(3)+f(4))"), n(25.));
    assert_eq!(c("=SUMA(MAP(A1:A6;LAMBDA(x;x*2)))"), n(42.));
    assert_eq!(c("=SUMA(MAP(A1:A3;A4:A6;LAMBDA(a;b;a*b)))"), n(32.));
    assert_eq!(c("=REDUCE(0;A1:A6;LAMBDA(a;b;a+b))"), n(21.));
    assert_eq!(c("=REDUCE(;A1:A6;LAMBDA(a;b;a*b))"), n(720.));
    assert_eq!(c("=INDICE(SCAN(0;A1:A6;LAMBDA(a;b;a+b));4)"), n(10.));
    assert_eq!(c("=SUMA(BYROW(A1:A6;SUMA))"), n(21.));
    assert_eq!(c("=MAX(BYCOL(A1:A6;LAMBDA(c;MAX(c))))"), n(6.));
    assert_eq!(c("=SUMA(MAKEARRAY(3;4;LAMBDA(f;c;f*c)))"), n(60.));
    // What it sees where it was written, not where it is called.
    assert_eq!(c("=LET(x;1;f;LAMBDA(y;x+y);LET(x;100;f(1)))"), n(2.));
    // A name that is also a function keeps being the function.
    assert_eq!(c("=LET(max;MAX(A1:A6);max+1)"), n(7.));
    // A function has no value, and the arguments have to be the right ones.
    assert_eq!(c("=LAMBDA(x;x)"), Some(Error(CALC)));
    assert_eq!(c("=LAMBDA(x;x)(1;2)"), Some(Error(VALUE)));
    // Several cells do not fit in one.
    assert_eq!(c("=MAP(A1:A6;LAMBDA(x;x))"), None);
    // And back, as it was typed.
    for t in ["LAMBDA(x;[y];SI(ISOMITTED(y);x;x+y))(3)", "LET(f;LAMBDA(x;x^2);f(3))", "BYROW(A1:A6;SUMA)"] {
        assert_eq!(crate::functions::to_spanish(&crate::functions::to_english(&format!("={t}")).unwrap()), t);
    }
}
#[test]
fn a_lambda_with_a_name_that_calls_itself() {
    let b = crate::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = crate::edit::Editor::new(b, false).unwrap();
    e.define_name(&mut l, None, "Facto", None, "=LAMBDA(n;SI(n<=1;1;n*Facto(n-1)))").unwrap();
    e.define_name(&mut l, None, "Sin_fin", None, "=LAMBDA(n;Sin_fin(n+1))").unwrap();
    e.write(&mut l, 0, vec![(0, 0, "5".into()), (0, 1, "=Facto(A1)".into()), (1, 1, "=Sin_fin(1)".into()), (2, 1, "=SUMA(MAP(A1:A1;Facto))".into())]).unwrap();
    let v = |l: &Workbook, f: u32| l.visible(&l.sheets[0], f, 1);
    assert_eq!((v(&l, 0).as_str(), v(&l, 1).as_str(), v(&l, 2).as_str()), ("120", "#¡NUM!", "120"));
    // Deep enough for anything reasonable, also in the threads that calculate.
    e.define_name(&mut l, None, "Suma_hasta", None, "=LAMBDA(n;SI(n<=1;1;n+Suma_hasta(n-1)))").unwrap();
    for n in [1u64, 50, 150] {
        e.write(&mut l, 0, vec![(3, 1, format!("=Suma_hasta({n})"))]).unwrap();
        assert_eq!(v(&l, 3), (n * (n + 1) / 2).to_string());
    }
    // It depends on what is in the cells it is given, and on its definition.
    e.write(&mut l, 0, vec![(0, 0, "40".into())]).unwrap();
    assert!(v(&l, 0).starts_with("8,1"), "{}", v(&l, 0));
    e.write(&mut l, 0, vec![(0, 0, "3".into())]).unwrap();
    e.define_name(&mut l, Some(("Facto", None)), "Facto", None, "=LAMBDA(n;n*100)").unwrap();
    assert_eq!(v(&l, 0), "300");
    // One that does not exist is left as it is written.
    e.write(&mut l, 0, vec![(4, 1, "=Nada(1)".into())]).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 4, 1), "#¿NOMBRE?");
}

#[test]
fn searches_without_order() {
    use Value::*;
    let mut h = sheet(&[Num(3.), Num(7.5), Num(-2.), Txt("a".into()), Num(12.), Empty, Num(1.)]);
    h.used = (7, 1);
    let c = |f: &str| in_cell(&h, f);
    let n = |x: f64| Some(Num(x));
    // The last number, and the last one that meets something.
    assert_eq!((c("LOOKUP(9E+307,A1:A9)"), c("MATCH(9E+307,A:A)")), (n(1.), n(7.)));
    assert_eq!(c("LOOKUP(2,1/(A1:A7<>\"\"),A1:A7)"), n(1.));
    assert_eq!(c("LOOKUP(2,1/(A1:A7=\"a\"),ROW(A1:A7))"), n(4.));
    assert_eq!(c("LOOKUP(2,1/(A1:A7=99),A1:A7)"), Some(Error(ND)));
    assert_eq!((c("MATCH(1,INDEX((A1:A7>5)*(A1:A7<100),0),0)"), c("MATCH(7.5,A1:A7)")), (n(2.), n(2.)));
    assert_eq!((c("VLOOKUP(2,{1,\"x\";2,\"y\"},2,FALSE)"), c("HLOOKUP(2,{1,2;3,4},2)")), (Some(Txt("y".into())), n(4.)));
    assert_eq!((c("LOOKUP(2.5,{1,2,3})"), c("LOOKUP(0,{1,2,3})"), c("MATCH(2,{1,2;3,4},0)")), (n(2.), Some(Error(ND)), Some(Error(ND))));
    assert_eq!((c("VLOOKUP(3,A1:A7,2)"), c("VLOOKUP(3,A1:A7,1,\"x\")")), (Some(Error(REF)), Some(Error(VALUE))));
}
#[test]
fn reference_operators() {
    use Value::*;
    let h = sheet(&[Num(1.), Num(2.), Num(4.), Num(8.), Num(16.)]);
    let c = |f: &str| in_cell(&h, f);
    let n = |x: f64| Some(Num(x));
    assert_eq!((c("SUM(A1:INDEX(A1:A5,3))"), c("SUM(INDEX(A:A,4):A5)"), c("SUM(A1:A2:A4)")), (n(7.), n(24.), n(15.)));
    assert_eq!((c("SUM(A1:A4 A3:B9)"), c("A1:A9 A2:C2"), c("SUM(A1 A2)")), (n(12.), n(2.), Some(Error(NULL))));
    assert_eq!((c("SUM((A1:A2,A2:A3))"), c("AREAS((A1:A2,A5,B1))"), c("INDEX((A1:A2,A3:A5),2,1,2)")), (n(9.), n(3.), n(8.)));
    assert_eq!((c("SUM(CHOOSE(2,A1,A2:A4))"), c("SUM(IF(A1=1,A4:A5,0))"), c("SUM(IF(A1=0,A4:A5,A1))")), (n(14.), n(24.), n(1.)));
    assert_eq!((c("INDIRECT(\"R3C1\",FALSE)"), c("SUM(INDIRECT(\"R1C1:R[-8]C[-9]\",FALSE))"), c("INDIRECT(\"A3\",FALSE)")), (n(4.), n(3.), Some(Error(REF))));
    assert_eq!((c("ADDRESS(2,3,1,FALSE)"), c("ADDRESS(2,3,4,FALSE)"), c("ADDRESS(2,3,,TRUE)")), (Some(Txt("R2C3".into())), Some(Txt("R[2]C[3]".into())), Some(Txt("$C$2".into()))));
    for f in ["A1:", "A1:5", "(A1,2)", "A1 2", "SUM(A1 +)", "(A1,)", "\"a\" A1"] {
        assert!(compile(f).is_none(), "{f}");
    }
    assert!(compile(&format!("A1{}", ":A1".repeat(5000))).is_none());
    // What it covers is only known when computing it.
    let l = Workbook::default();
    let deps = |f: &str| {
        let mut d = crate::parse::Deps::default();
        crate::parse::deps(&l, 0, (0, 0), f, 0, &mut d);
        d.always
    };
    assert!(deps("SUM(A1:INDEX(B1:B9,2))") && !deps("SUM(A1:B9)+INDEX(B1:B9,2)"));
}
#[test]
fn empty_cells_are_not_omitted_arguments() {
    use Value::*;
    let h = sheet(&[Num(1.)]);
    let c = |f: &str| in_cell(&h, f);
    let n = |x: f64| Some(Num(x));
    assert_eq!((c("CEILING.PRECISE(4.2,A9)"), c("CEILING.PRECISE(4.2)"), c("CEILING.MATH(4.2,,1)"), c("CEILING.MATH(4.2,0)")), (n(0.), n(5.), n(5.), n(0.)));
    assert_eq!((c("BINOM.DIST(3,10,0,FALSE)"), c("BINOM.DIST(0,10,0,FALSE)"), c("BINOM.DIST(10,10,1,FALSE)")), (n(0.), n(1.), n(1.)));
    assert_eq!((c("TEXT(5,\"\")"), c("YEAR(A9)"), c("MONTH(A9)"), c("DAY(A9)")), (Some(Txt("".into())), n(1900.), n(1.), n(0.)));
    assert_eq!((c("EDATE(0,1)"), c("TEXT(0,\"yyyy-mm-dd\")")), (n(31.), Some(Txt("1900-01-00".into()))));
    assert_eq!((c("NORM.S.DIST(1,\"x\")"), c("SIN(1E+20)"), c("TIME(1E+20,0,0)"), c("VALUE(TRUE)")), (Some(Error(VALUE)), Some(Error(NUM)), Some(Error(NUM)), Some(Error(VALUE))));
    assert_eq!(c("TEXTJOIN({\"-\",\"/\"},TRUE,1,2,3,4)"), Some(Txt("1-2/3-4".into())));
    // A plain number is neither a date nor a time; a week without working days counts none.
    assert_eq!((c("DATEVALUE(\"7\")"), c("TIMEVALUE(\"3\")"), c("TIMEVALUE(\"10:30\")")), (Some(Error(VALUE)), Some(Error(VALUE)), n(0.4375)));
    assert!(matches!(c("DATEVALUE(\"15/3\")"), Some(Num(_))) || matches!(c("DATEVALUE(\"3/15\")"), Some(Num(_))));
    assert_eq!((c("NETWORKDAYS.INTL(45000,45010,\"1111111\")"), c("WORKDAY.INTL(45000,3,\"1111111\")"), c("NETWORKDAYS.INTL(45000,45010,A9)"), c("NETWORKDAYS.INTL(45000,45010,)")), (n(0.), Some(Error(VALUE)), Some(Error(NUM)), n(8.)));
    // An argument that fails is not a table of one cell.
    for f in ["ROWS(1/0)", "COLUMNS(1/0)", "MATCH(1,1/0,1)", "VLOOKUP(1,1/0,1,0)", "XMATCH(1,1/0)", "LOOKUP(1,1/0)", "CORREL(1/0,A1:A8)", "COVAR(A1:A8,1/0)", "PROB(1/0,A1:A8,1)"] {
        assert_eq!(c(f), Some(Error(DIV0)), "{f}");
    }
    for f in ["\"_a\"<\"1\"", "\">5\"<\"1\"", "\"a_b\"<\"a1\"", "\"ß\"<\"st\"", "\"ß\">\"sr\"", "\"ø\"<\"p\"", "\"1\"<\"a\"", "\"nz\"<\"ña\""] {
        assert_eq!(c(f), Some(Log(true)), "{f}");
    }
    assert_eq!(c("LOGNORM.INV(0.3,-1,A9)"), Some(Error(NUM)));
    // Searches that would never end, and a tail that needs too many steps.
    assert_eq!(c("BINOM.INV(1E+300,0.5,0.5)"), Some(Error(NUM)));
    // Half of the throws of an odd number of them, exactly.
    for (n, k) in [(1, 0.), (3, 1.), (5, 2.), (7, 3.), (9, 4.), (21, 10.)] {
        assert_eq!(c(&format!("CRITBINOM({n},0.5,0.5)")), Some(Num(k)), "{n}");
    }
    let Some(Num(t)) = c("T.DIST(1.5,1E+10,TRUE)") else { panic!() };
    assert!((t - 0.933192798731).abs() < 1e-9, "{t}");
}
/// The same with the indexes of a recalculation as without them, over values made to confuse
/// them: numbers that differ in the last bits, texts that look like numbers, errors, gaps.
#[test]
fn indexes_change_nothing() {
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for errors in [0, 1] {
        let v: Vec<Value> = (0..400)
            .map(|i| match next(14 + errors) {
                0 => Empty,
                1 => Txt("Pan".into()),
                2 => Txt("pan ".into()),
                3 => Txt("5".into()),
                4 => Log(true),
                5 => Num(0.1 + 0.2),
                6 => Num(0.3),
                7 => Num(9.99999999999999 * (1. + next(9) as f64 * f64::EPSILON)),
                8 => Num(-0.),
                9 => Num(1e300),
                14 if i > 200 => Error(DIV0),
                _ => Num(next(9) as f64 - 3.5 + next(2) as f64 / 2.),
            })
            .collect();
        let h = sheet(&v);
        let l = Workbook { sheets: vec![Arc::new(h)], ..Default::default() };
        let h = &l.sheets[0];
        let cache = Cache::default();
        let mut all = vec![];
        for q in ["5", "0.3", "10", "9.99999999999999", "0", "-3.5", "1E+300", "2", "77"] {
            for o in ["", "=", "<", ">", "<=", ">=", "<>"] {
                // One equality alone goes by 15 digits, which is not the same in the last bits.
                if !(q.len() > 4 || q == "10") || !matches!(o, "" | "=") {
                    all.push(format!("COUNTIF(A1:A400,\"{o}{q}\")"));
                    all.push(format!("SUMIF(A1:A400,\"{o}{q}\")"));
                }
                all.push(format!("COUNTIFS(A1:A400,\"{o}{q}\",A1:A400,\">0\")"));
                all.push(format!("SUMIFS(A1:A400,A1:A400,\"<9\",A1:A400,\"{o}{q}\")"));
            }
        }
        for q in ["pan", "PAN ", "p*", "true", "", "="] {
            all.extend(["COUNTIFS(A1:A400,\"{}\",A1:A400,\"{}\")", "MAXIFS(A1:A400,A1:A400,\"{}\",A1:A400,\"<>7\")", "AVERAGEIF(A1:A400,\"{}\")"].map(|t| t.replace("{}", q)));
        }
        for n in [1, 40, 41, 90, 60, 300, 400] {
            all.extend([format!("SUM(A$1:A{n})"), format!("AVERAGE(A$1:A{n})"), format!("SUM(A{n}:A400)")]);
        }
        for turn in 0..3 {
            for f in &all {
                let e = compile(f).unwrap();
                let get = |cache| {
                    let mut c = Ctx::new(&l, h, (9, 9), (9, 9));
                    c.cache = cache;
                    c.compute(&e)
                };
                let (a, b) = (get(None), get(Some(&cache)));
                let same = match (&a, &b) {
                    (Some(Num(x)), Some(Num(y))) => x.to_bits() == y.to_bits(),
                    _ => a == b,
                };
                assert!(same, "{f}, turn {turn}: {a:?} and {b:?}");
            }
        }
    }
}
/// What was indexed is forgotten when a cell of its range changes.
#[test]
fn indexes_follow_the_cells() {
    // Each B adds to the column that the next one reads.
    let (mut l, all) = with_formulas(300, |i| if i == 0 { "A1".into() } else { format!("SUM(B$1:B{i})-COUNTIF(B$1:B$1,\">0\")*COUNTIFS(B$1:B{i},\">=0\",A$1:A{i},1)") });
    complete(&mut l, &all);
    let mut b: Vec<f64> = vec![1.];
    for _ in 1..300 {
        b.push(sum(&b) - b.iter().filter(|x| **x >= 0.).count() as f64);
    }
    for (i, x) in b.iter().enumerate() {
        assert_eq!(cell_value(&l, &l.sheets[0], i as u32, 1), Num(*x), "row {i}");
    }
}

#[test]
fn criteria_with_nothing_to_compare_with() {
    use Value::*;
    let h = sheet(&[Num(1.), Num(-2.), Txt("uva".into()), Txt("pe*".into())]);
    let c = |f: &str| in_cell(&h, f);
    let n = |x: f64| Some(Num(x));
    assert_eq!((c("COUNTIF(A1:A4,\">=\"&A9)"), c("COUNTIF(A1:A4,\"<\"&A9)"), c("SUMIF(A1:A4,\">\"&A9)")), (n(2.), n(0.), n(0.)));
    // Wildcards are only for what is equal or different.
    assert_eq!((c("COUNTIF(A1:A4,\">pe*\")"), c("COUNTIF(A1:A4,\">=pe*\")")), (n(1.), n(2.)));
}

/// The order that decides at the first different letter is that of the whole texts.
#[test]
fn texts_in_dictionary_order() {
    let whole = |x: &str, y: &str| {
        let (x, y) = (x.to_lowercase(), y.to_lowercase());
        alphabetical(x.chars()).cmp(alphabetical(y.chars())).then_with(|| x.cmp(&y))
    };
    let letters: Vec<char> = "aAbBzZ019 -_.ñÑnNáÁäeéßsSσςΣİıK京ø😀".chars().collect();
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for _ in 0..60_000 {
        let start: String = (0..next(4)).map(|_| letters[next(letters.len())]).collect();
        let mut text = || start.chars().chain((0..next(4)).map(|_| letters[next(letters.len())])).collect::<String>();
        let (x, y) = (text(), text());
        assert_eq!(compare_texts(&x, &y), whole(&x, &y), "{x:?} and {y:?}");
    }
    let mut v = vec!["zeta", "ñu", "nube", "Ángel", "angel", "2", "-1", "10", "a", "Nz", ""];
    v.sort_by(|a, b| compare_texts(a, b));
    assert_eq!(v, ["", "-1", "10", "2", "a", "angel", "Ángel", "nube", "Nz", "ñu", "zeta"]);
}
/// A range whose cells were removed gives its error in every function that only takes ranges, as it does
/// in the others. Without a result, the cell would show its formula.
#[test]
fn ranges_that_were_removed() {
    let h = sheet(&[Value::Num(1.), Value::Num(2.), Value::Num(3.)]);
    let lost = [
        "COUNTIF(#REF!,1)", "COUNTIF(Dos!#REF!,\">1\")", "COUNTIF(#REF!,\"\")", "COUNTIFS(#REF!,1)", "COUNTIFS(A1:A3,1,#REF!,2)", "SUMIF(#REF!,1)", "SUMIF(#REF!,1,A1:A3)", "SUMIF(A1:A3,1,#REF!)",
        "AVERAGEIF(#REF!,1)", "AVERAGEIF(A1:A3,1,#REF!)", "SUMIFS(#REF!,A1:A3,1)", "SUMIFS(A1:A3,#REF!,1)", "SUMIFS(A1:A3,A1:A3,1,#REF!,1)", "MAXIFS(#REF!,#REF!,1)", "MINIFS(A1:A3,#REF!,1)", "AVERAGEIFS(A1:A3,#REF!,1)",
        "ROW(#REF!)", "COLUMN(#REF!)", "ISFORMULA(#REF!)", "COUNTBLANK(#REF!)", "OFFSET(#REF!,1,0)", "SUM(OFFSET(#REF!,1,0))", "SUBTOTAL(9,#REF!)", "COUNTIF(#REF!,1)&\"x\"", "SUMIF(#REF!:B2,1)",
    ];
    for f in lost {
        assert_eq!(in_cell(&h, f), Some(Value::Error(REF)), "{f}");
    }
    assert_eq!(in_cell(&h, "IFERROR(COUNTIF(#REF!,1),7)"), Some(Value::Num(7.)));
    assert_eq!(in_cell(&h, "COUNTA(#REF!)"), Some(Value::Num(1.)));
    // What never was a range is another thing.
    assert_eq!(in_cell(&h, "COUNTIF(5,1)"), None);
    assert_eq!(in_cell(&h, "COUNTIF(A1:A3,\">1\")"), Some(Value::Num(2.)));
}

/// A rule that takes the line of a cell away says so, and one that says nothing leaves it.
#[test]
fn a_rule_takes_away_a_line() {
    let mut q = crate::blank::template("S");
    let t = |q: &mut ooxml::Package, n: &str| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
    let s = t(&mut q, "xl/styles.xml");
    let a = s.find("<dxfs").unwrap_or(s.find("</cellStyles>").unwrap() + 13);
    let b = s[a..].find("<tableStyles").or(s[a..].find("</styleSheet>")).unwrap() + a;
    let dxfs = "<dxfs count=\"2\"><dxf><font><strike val=\"0\"/><u val=\"none\"/></font></dxf><dxf><font><b/><strike/><u/></font></dxf></dxfs>";
    q.set("xl/styles.xml", format!("{}{dxfs}{}", &s[..a], &s[b..]).into_bytes());
    let h = t(&mut q, "xl/worksheets/sheet1.xml");
    let i = h.find("<pageMargins").unwrap_or(h.find("</worksheet>").unwrap());
    let rule = |d: u8, p: u8, at: &str| format!("<conditionalFormatting sqref=\"{at}\"><cfRule type=\"expression\" dxfId=\"{d}\" priority=\"{p}\"><formula>1</formula></cfRule></conditionalFormatting>");
    q.set("xl/worksheets/sheet1.xml", format!("{}{}{}{}", &h[..i], rule(0, 1, "A1"), rule(1, 2, "A1:A2"), &h[i..]).into_bytes());
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let of = |f| crate::conditional::effect(&l, &l.sheets[0], f, 0).map(|e| (e.dxf.bold, e.dxf.underline, e.dxf.strike));
    assert_eq!(of(0), Some((Some(true), Some(false), Some(false))));
    assert_eq!(of(1), Some((Some(true), Some(true), Some(true))));
}
/// XMATCH and XLOOKUP with the closest one, by an index: the same as looking at all of them.
#[test]
fn the_closest_one() {
    use std::cmp::Ordering;
    use Value::*;
    let mut seed = 3u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let mut some = |k: u64| match next(k) {
        0 => Empty,
        1 => Log(next(2) == 0),
        2 => Error(DIV0),
        3..=5 => Txt(["a", "B", "ñu", "", "Pan", "pan"][next(6) as usize].into()),
        6 => Num(0.1 + 0.2),
        7 => Num(0.3),
        8 => Num(-0.),
        _ => Num(next(12) as f64 - 4.),
    };
    for _ in 0..60 {
        let v: Vec<Value> = (0..40).map(|_| some(20)).collect();
        let l = cache::List::new(v.clone());
        for _ in 0..30 {
            let x = some(20);
            for (below, last) in [(true, false), (true, true), (false, false), (false, true)] {
                let mut order: Vec<usize> = (0..v.len()).collect();
                if last {
                    order.reverse();
                }
                let side = if below { Ordering::Less } else { Ordering::Greater };
                let mut best: Option<usize> = None;
                for i in order {
                    let y = &v[i];
                    if std::mem::discriminant(&x) != std::mem::discriminant(y) {
                        continue;
                    }
                    let c = compare(y, &x);
                    if c == Some(Ordering::Equal) {
                        best = Some(i);
                        break;
                    }
                    if c == Some(side) && best.is_none_or(|j| compare(y, &v[j]) == Some(side.reverse())) {
                        best = Some(i);
                    }
                }
                assert_eq!(l.nearest(&x, below, last), best, "{x:?} {below} {last} in {v:?}");
            }
        }
    }
}

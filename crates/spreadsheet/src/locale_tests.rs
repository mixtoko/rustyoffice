//! The engine in each locale: what is shown and typed changes, the file does not.
use crate::catalog::{open_call, by_locale_name, suggestions};
use crate::edit::Editor;
use crate::input::{number_with, Class::*};
use crate::functions::{to_regional, from_regional};
use crate::{Workbook, Range};
use ooxml::regional::{with_regional, Regional::*, EN_GB, EN_US, ES_ES};
use ooxml::Package;

fn open(b: &[u8]) -> (Workbook, Editor) {
    let l = Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b.to_vec(), false).unwrap())
}
fn put(e: &mut Editor, l: &mut Workbook, v: &[(&str, &str)]) {
    for (c, t) in v {
        let p = crate::cell_ref(c).unwrap();
        e.write(l, 0, vec![(p.0, p.1, t.to_string())]).unwrap();
    }
}
fn ve(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.visible(&l.sheets[0], p.0, p.1)
}
fn bar(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.editable(&l.sheets[0], p.0, p.1)
}
fn edit(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.edit_text(&l.sheets[0], p.0, p.1)
}
fn formula(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.sheets[0].formula(p.0, p.1).unwrap_or_default()
}

#[test]
fn english_input() {
    let n = |t: &str| number_with(t, 46000., false, &EN_US);
    assert_eq!((n("1.5"), n("1,234.5"), n("-3.25")), (Some((1.5, Number)), Some((1234.5, Thousands(2))), Some((-3.25, Number))));
    assert_eq!((n("50%"), n("12.5 %")), (Some((0.5, Percent(0))), Some((0.125, Percent(1)))));
    assert_eq!((n("$1,200"), n("-$3.50"), n("$-3"), n("5 €")), (Some((1200., Currency(0, '$', true))), Some((-3.5, Currency(2, '$', true))), Some((-3., Currency(0, '$', true))), Some((5., Currency(0, '€', false)))));
    assert_eq!((n("12/31/2026"), n("2026-12-31"), n("Dec 31, 2026"), n("31 December 2026"), n("31-Dec-2026")), (Some((46387., Date)), Some((46387., Date)), Some((46387., Date)), Some((46387., Date)), Some((46387., Date))));
    // Month first: 3/4 is the 4th of March.
    assert_eq!((n("3/4"), n("Jan 2025"), n("Mar 4")), (Some((45720., DayMonth)), Some((45658., MonthYear)), Some((45720., DayMonth))));
    assert_eq!((n("2:30 PM"), n("12:00 AM"), n("12/31/2026 6:00 PM")), (Some((0.6041666666666666, Hour12(false))), Some((0., Hour12(false))), Some((46387.75, DateTime))));
    // What is Spanish there is text here.
    for t in ["1,5", "1.234,5", "31/12/2026", "13:00 PM", "1,2,3"] {
        assert_eq!(n(t), None, "{t}");
    }
    let g = |t: &str| number_with(t, 46000., false, &EN_GB);
    assert_eq!((g("31/12/2026"), g("£1,200.50"), g("12/31/2026")), (Some((46387., Date)), Some((1200.5, Currency(2, '£', true))), None));
    let e = |t: &str| number_with(t, 46000., false, &ES_ES);
    assert_eq!((e("1,5"), e("31/12/2026"), e("1.5"), e("12/31/2026")), (Some((1.5, Number)), Some((46387., Date)), None, None));
}

#[test]
fn formulas_in_each_locale() {
    let canonical = [
        "SUM(A1,B2:C3)*1.5",
        "IF(A1>=1.5,\"a,b;c\",#N/A)",
        "_xlfn.XLOOKUP(1,'Hoja, 1'!A:A,{1,2.5;3,4})",
        "AND(TRUE,FALSE)+_xlfn.STDEV.S(A1:A3)",
        "_xlfn.LET(_xlpm.x,5,_xlpm.x+1)",
        "Tabla1[[#This Row],[Coste, €]]*2",
        "SUMIFS(C:C,A:A,\">=1.5\",B:B,\"x\")",
    ];
    let english = [
        "SUM(A1,B2:C3)*1.5",
        "IF(A1>=1.5,\"a,b;c\",#N/A)",
        "XLOOKUP(1,'Hoja, 1'!A:A,{1,2.5;3,4})",
        "AND(TRUE,FALSE)+STDEV.S(A1:A3)",
        "LET(x,5,x+1)",
        "Tabla1[@[Coste, €]]*2",
        "SUMIFS(C:C,A:A,\">=1.5\",B:B,\"x\")",
    ];
    let es_name = [
        "SUMA(A1;B2:C3)*1,5",
        "SI(A1>=1,5;\"a,b;c\";#N/D)",
        "BUSCARX(1;'Hoja, 1'!A:A;{1\\2,5;3\\4})",
        "Y(VERDADERO;FALSO)+DESVEST.M(A1:A3)",
        "LET(x;5;x+1)",
        "Tabla1[@[Coste, €]]*2",
        "SUMAR.SI.CONJUNTO(C:C;A:A;\">=1.5\";B:B;\"x\")",
    ];
    for ((c, en), es) in canonical.iter().zip(english).zip(es_name) {
        assert_eq!(to_regional(c, &EN_US), en);
        assert_eq!(to_regional(c, &EN_GB), en);
        assert_eq!(to_regional(c, &ES_ES), es);
        // What is shown, typed back, is the same formula of the file.
        assert_eq!(from_regional(en, &EN_US).as_deref(), Ok(*c), "{en}");
        assert_eq!(from_regional(es, &ES_ES).as_deref(), Ok(*c), "{es}");
    }
    // Typed in English: lower case, `;` as LibreOffice also takes, unclosed brackets.
    let en = |t: &str| from_regional(t, &EN_US);
    assert_eq!(en("=sum(a1;b1)*1.5").as_deref(), Ok("SUM(A1,B1)*1.5"));
    assert_eq!(en("=if(a1>0,true,false").as_deref(), Ok("IF(A1>0,TRUE,FALSE)"));
    assert_eq!(en("={1,2;3,4}").as_deref(), Ok("{1,2;3,4}"));
    assert_eq!(en("=SUMA(A1)"), Err("no existe la función SUMA".into()));
    assert_eq!(en("=ROUND(1)"), Err("ROUND tiene pocos argumentos".into()));
    assert_eq!(en("=\"a"), Err("falta cerrar unas comillas".into()));
    // Spanish still takes the file's English names.
    assert_eq!(from_regional("=SUM(A1;1,5)", &ES_ES).as_deref(), Ok("SUM(A1,1.5)"));
    assert_eq!(from_regional("=1+", &ES_ES), Err("la fórmula no está bien escrita".into()));
    assert_eq!(from_regional("=SUMA(", &ES_ES), Err("SUMA tiene pocos argumentos".into()));
}

#[test]
fn function_help_in_english() {
    with_regional(EnUs, || {
        let n = |p: &str| suggestions(p, 4).iter().map(|f| f.name()).collect::<Vec<_>>();
        assert_eq!(n("su"), ["SUM", "SUMIF", "SUMIFS", "SUMPRODUCT"]);
        assert_eq!(n("vl"), ["VLOOKUP"]);
        assert!(n("suma").is_empty());
        let a = |t: &str| open_call(t).map(|(f, i)| (f.name(), i));
        assert_eq!(a("=SUM(A1,"), Some(("SUM", 1)));
        assert_eq!(a("=IF(A1>0,SUM(B1:B3),"), Some(("IF", 2)));
        assert_eq!(a("=SUM({1,2},"), Some(("SUM", 1)));
        let v = by_locale_name("vlookup").unwrap();
        assert_eq!(v.arguments(), ["lookup_value", "table_array", "col_index_num", "[range_lookup]"]);
        assert!(v.local_help().starts_with("Looks"));
        assert!(by_locale_name("BUSCARV").is_none());
        assert_eq!(crate::functions::starting_with("xlo"), ["XLOOKUP"]);
    });
    let v = by_locale_name("buscarv").unwrap();
    assert_eq!((v.name(), v.arguments()[0]), ("BUSCARV", "valor_buscado"));
}

/// A number written with the point of another locale is a text here: computing with it is an error, as
/// everywhere. The formula was shown instead. What a file of another locale has stays as it is.
#[test]
fn a_number_of_another_locale_is_an_error() {
    let (mut l, mut e) = open(&crate::blank::template("").write().unwrap());
    put(&mut e, &mut l, &[("A1", "7.5"), ("B1", "2"), ("C1", "=A1*B1"), ("D1", "=IFERROR(C1,0)"), ("E1", "=SUM(A1:B1)"), ("F1", "=VALUE(A1)")]);
    assert_eq!(["A1", "C1", "D1", "E1", "F1"].map(|a| ve(&l, a)), ["7.5", "#¡VALOR!", "0", "2", "#¡VALOR!"]);
    let b = e.bytes(&l).unwrap();
    assert_eq!(ve(&open(&b).0, "C1"), "#¡VALOR!");
    let b = with_regional(EnUs, || {
        let (mut l, mut e) = open(&crate::blank::template("").write().unwrap());
        put(&mut e, &mut l, &[("A1", "'7.5"), ("B1", "2"), ("C1", "=A1*B1")]);
        assert_eq!(ve(&l, "C1"), "15");
        e.bytes(&l).unwrap()
    });
    let (mut l, mut e) = open(&b);
    assert_eq!(ve(&l, "C1"), "15");
    put(&mut e, &mut l, &[("E9", "1")]);
    assert_eq!(ve(&l, "C1"), "15");
}

/// Typed in one locale, saved, opened in the other: the file holds the same formula.
#[test]
fn roundtrip_between_locales() {
    let (b, formula_in) = with_regional(EnUs, || {
        let (mut l, mut e) = open(&crate::blank::template("").write().unwrap());
        assert_eq!(l.sheets[0].name, "Sheet1");
        put(&mut e, &mut l, &[("A1", "1,234.5"), ("A2", "2.5"), ("A3", "=SUM(A1:A2)*1.5"), ("B1", "12/31/2026"), ("B2", "$1,200"), ("B3", "50%"), ("C1", "TRUE"), ("C2", "=IF(A1>1000,\"big, very\",#N/A)"), ("C3", "=1/0")]);
        assert_eq!((ve(&l, "A1"), ve(&l, "A3"), ve(&l, "B1"), ve(&l, "B2"), ve(&l, "B3")), ("1,234.50".into(), "1855.5".into(), "12/31/2026".into(), "$1,200".into(), "50%".into()));
        assert_eq!((ve(&l, "C1"), ve(&l, "C2"), ve(&l, "C3")), ("TRUE".into(), "big, very".into(), "#DIV/0!".into()));
        assert_eq!((bar(&l, "A3"), bar(&l, "A1"), bar(&l, "B1")), ("=SUM(A1:A2)*1.5".into(), "1234.5".into(), "12/31/2026".into()));
        assert_eq!((edit(&l, "B1"), edit(&l, "B3"), edit(&l, "C1")), ("12/31/2026".into(), "50%".into(), "TRUE".into()));
        let f = formula(&l, "A3");
        (e.bytes(&l).unwrap(), f)
    });
    assert_eq!(formula_in, "SUM(A1:A2)*1.5");
    // Opened in Spanish: the same cells and formulas, as Spanish shows them.
    let (mut l, mut e) = open(&b);
    assert_eq!((formula(&l, "A3"), formula(&l, "C2")), ("SUM(A1:A2)*1.5".into(), "IF(A1>1000,\"big, very\",#N/A)".into()));
    assert_eq!((bar(&l, "A3"), bar(&l, "C2")), ("=SUMA(A1:A2)*1,5".into(), "=SI(A1>1000;\"big, very\";#N/D)".into()));
    assert_eq!((ve(&l, "A1"), ve(&l, "A3"), ve(&l, "B1"), ve(&l, "C1"), ve(&l, "C3")), ("1.234,50".into(), "1855,5".into(), "31/12/2026".into(), "VERDADERO".into(), "#¡DIV/0!".into()));
    // The dollar typed is part of the format: it stays a dollar.
    assert_eq!(ve(&l, "B2"), "$1.200");
    put(&mut e, &mut l, &[("D1", "=SUMA(A1;A2)*0,5"), ("D2", "31/12/2026")]);
    let b2 = e.bytes(&l).unwrap();
    with_regional(EnUs, || {
        let (l, _) = open(&b2);
        assert_eq!((formula(&l, "D1"), bar(&l, "D1"), ve(&l, "D2")), ("SUM(A1,A2)*0.5".into(), "=SUM(A1,A2)*0.5".into(), "12/31/2026".into()));
        assert_eq!(bar(&l, "A3"), "=SUM(A1:A2)*1.5");
    });
}

/// Pivot tables, subtotals and new sheets write their labels in the locale's language.
#[test]
fn document_labels() {
    use crate::outline::Subtotals;
    let make = || {
        let (mut l, mut e) = open(&crate::blank::template("Datos").write().unwrap());
        put(&mut e, &mut l, &[("A1", "Zona"), ("B1", "Ventas"), ("A2", "Norte"), ("B2", "1"), ("A3", "Norte"), ("B3", "2"), ("A4", "Sur"), ("B4", "4")]);
        let s = Subtotals { range: Range::read("A1:B4").unwrap(), by: 0, function: 9, columns: vec![1], sort: true, breaks: false, more: vec![] };
        e.subtotals(&mut l, 0, &s).unwrap();
        let n = e.add_sheet(&mut l, 0).unwrap();
        let labels: Vec<String> = (0..8).map(|f| l.visible(&l.sheets[0], f, 0)).filter(|t| t.contains("Total")).collect();
        (labels, l.sheets[n].name.clone())
    };
    assert_eq!(with_regional(EnUs, make), (vec!["Norte Total".into(), "Sur Total".into(), "Grand Total".into()], "Sheet1".into()));
    assert_eq!(make(), (vec!["Total Norte".into(), "Total Sur".into(), "Total general".into()], "Hoja1".into()));
    assert_eq!(with_regional(EnUs, || crate::labels::label_for("Máx.", "Ventas")), "Max of Ventas");
    assert_eq!(crate::labels::label_for("Máx.", "Ventas"), "Máx de Ventas");
}

#[test]
fn csv_and_currency_in_each_locale() {
    use crate::csv::{detect, input, ColumnKind};
    // English CSV: commas between fields, points in numbers; European ones keep commas.
    with_regional(EnUs, || {
        assert!(detect(b"a,b\n1.5,2\n").0.point);
        assert!(!detect(b"a;b\n1,5;2\n").0.point);
        assert_eq!((input("1,234.5", ColumnKind::Standard, true), input("1.234,5", ColumnKind::Standard, false)), ("1234.5".into(), "1234.5".into()));
        assert_eq!(input("31.12.2026", ColumnKind::Date(0), false), "12/31/2026");
        assert_eq!(crate::csv::locale_separator(), b',');
    });
    // The figures say it, and without them, the locale.
    assert!(detect(b"a,b\n1.5,2\n").0.point && !detect(b"a,b\nx,2\n").0.point);
    assert_eq!((input("1,234.5", ColumnKind::Standard, true), input("31.12.2026", ColumnKind::Date(0), false)), ("1234,5".into(), "31/12/2026".into()));
    // DOLLAR writes the locale's currency.
    let dollar = |t: &str| {
        let (mut l, mut e) = open(&crate::blank::template("").write().unwrap());
        put(&mut e, &mut l, &[("A1", t)]);
        ve(&l, "A1")
    };
    assert_eq!(with_regional(EnUs, || dollar("=DOLLAR(-1234.567)")), "($1,234.57)");
    assert_eq!(dollar("=MONEDA(-1234,567)"), "-1.234,57 €");
}

/// Choosing the locale's short date stores the built-in, which every locale draws its way.
#[test]
fn system_short_date() {
    let b = with_regional(EnUs, || {
        let (mut l, mut e) = open(&crate::blank::template("").write().unwrap());
        put(&mut e, &mut l, &[("A1", "46387")]);
        e.style(&mut l, 0, Range::single(0, 0), &|_, _| vec![crate::Restyle::Format("m/d/yyyy".into())]).unwrap();
        assert_eq!(ve(&l, "A1"), "12/31/2026");
        e.bytes(&l).unwrap()
    });
    let (l, _) = open(&b);
    assert_eq!(ve(&l, "A1"), "31/12/2026");
}

#[test]
fn pivot_table_in_english() {
    use crate::pivot::{compute, tests::{workbook, SALES}, Data, Definition, Function::*};
    use crate::eval::Value;
    let texts = || {
        let (l, _) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        d.rows = vec![0];
        d.values = vec![Data::new(2, Sum), Data::new(3, Max)];
        let c = compute(&l, &d).unwrap();
        c.cells.iter().filter_map(|x| if let Value::Txt(t) = &x.2 { Some(t.clone()) } else { None }).collect::<Vec<_>>()
    };
    let en = with_regional(EnUs, texts);
    assert!(en.contains(&"Sum of Ventas".into()) && en.contains(&"Max of Unidades".into()) && en.contains(&"Grand Total".into()) && en.contains(&"Values".into()), "{en:?}");
    let es = texts();
    assert!(es.contains(&"Suma de Ventas".into()) && es.contains(&"Total general".into()), "{es:?}");
}

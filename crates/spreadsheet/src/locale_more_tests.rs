//! The locales beyond es-ES and en-US/GB: function names, separators, numbers, dates and
//! labels as LibreOffice shows them, with the file always in its canonical English form.
use crate::catalog::{by_locale_name, open_call, suggestions};
use crate::edit::Editor;
use crate::functions::{from_regional, to_regional};
use crate::input::{number_with, Class::*};
use crate::Workbook;
use ooxml::regional::{with_regional, Regional, Regional::*, CA_ES, DE_DE, EN_AU, ES_MX, FR_FR, GL_ES, EU_ES, IT_IT, NL_NL, PL_PL, PT_BR, PT_PT};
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
fn shown(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.visible(&l.sheets[0], p.0, p.1)
}
fn bar(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.editable(&l.sheets[0], p.0, p.1)
}
fn formula(l: &Workbook, c: &str) -> String {
    let p = crate::cell_ref(c).unwrap();
    l.sheets[0].formula(p.0, p.1).unwrap_or_default()
}

/// The same file formulas, as each locale shows them, and back.
#[test]
fn formulas_in_new_locales() {
    let canonical = ["SUM(A1,A2)", "IF(A1>=1.5,TRUE,FALSE)", "VLOOKUP(A1,B:C,2,FALSE)/AVERAGE(A1:A3)", "IFERROR(1/0,#N/A)", "COUNTIF(A:A,\">1,5\")+{1,2.5;3,4}"];
    let cases: [(&ooxml::regional::Conventions, [&str; 5]); 11] = [
        (&FR_FR, ["SOMME(A1;A2)", "SI(A1>=1,5;VRAI;FAUX)", "RECHERCHEV(A1;B:C;2;FAUX)/MOYENNE(A1:A3)", "SIERREUR(1/0;#N/D)", "NB.SI(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&DE_DE, ["SUMME(A1;A2)", "WENN(A1>=1,5;WAHR;FALSCH)", "SVERWEIS(A1;B:C;2;FALSCH)/MITTELWERT(A1:A3)", "WENNFEHLER(1/0;#NV)", "ZÄHLENWENN(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&IT_IT, ["SOMMA(A1;A2)", "SE(A1>=1,5;VERO;FALSO)", "CERCA.VERT(A1;B:C;2;FALSO)/MEDIA(A1:A3)", "SE.ERRORE(1/0;#N/D)", "CONTA.SE(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&PT_PT, ["SOMA(A1;A2)", "SE(A1>=1,5;VERDADEIRO;FALSO)", "PROCV(A1;B:C;2;FALSO)/MÉDIA(A1:A3)", "SE.ERRO(1/0;#N/D)", "CONTAR.SE(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&PT_BR, ["SOMA(A1;A2)", "SE(A1>=1,5;VERDADEIRO;FALSO)", "PROCV(A1;B:C;2;FALSO)/MÉDIA(A1:A3)", "SEERRO(1/0;#N/DISP)", "CONT.SE(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&CA_ES, ["SUMA(A1;A2)", "SI(A1>=1,5;CERT;FALS)", "CONSULTAV(A1;B:C;2;FALS)/MITJANA(A1:A3)", "SIERROR(1/0;#N/D)", "COMPTASI(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&ES_MX, ["SUMA(A1,A2)", "SI(A1>=1.5,VERDADERO,FALSO)", "BUSCARV(A1,B:C,2,FALSO)/PROMEDIO(A1:A3)", "SI.ERROR(1/0,#N/D)", "CONTAR.SI(A:A,\">1,5\")+{1,2.5;3,4}"]),
        (&GL_ES, ["SUMA(A1;A2)", "SE(A1>=1,5;VERDADEIRO;FALSO)", "PROCV(A1;B:C;2;FALSO)/MEDIA(A1:A3)", "SEÉERRO(1/0;#N/D)", "CONTARSE(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&EU_ES, ["SUM(A1;A2)", "IF(A1>=1,5;TRUE;FALSE)", "VLOOKUP(A1;B:C;2;FALSE)/AVERAGE(A1:A3)", "IFERROR(1/0;#E/E)", "COUNTIF(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&NL_NL, ["SOM(A1;A2)", "ALS(A1>=1,5;WAAR;ONWAAR)", "VERT.ZOEKEN(A1;B:C;2;ONWAAR)/GEMIDDELDE(A1:A3)", "ALS.FOUT(1/0;#N/B)", "AANTAL.ALS(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
        (&PL_PL, ["SUMA(A1;A2)", "JEŻELI(A1>=1,5;PRAWDA;FAŁSZ)", "WYSZUKAJ.PIONOWO(A1;B:C;2;FAŁSZ)/ŚREDNIA(A1:A3)", "JEŻELI.BŁĄD(1/0;#N/D)", "LICZ.JEŻELI(A:A;\">1,5\")+{1\\2,5;3\\4}"]),
    ];
    for (cv, shown) in cases {
        for (c, s) in canonical.iter().zip(shown) {
            assert_eq!(to_regional(c, cv), s, "{}", cv.code);
            assert_eq!(from_regional(s, cv).as_deref(), Ok(*c), "{} {s}", cv.code);
        }
    }
    // Typed by hand: lower case, without accents, the file's English names, unclosed brackets.
    let fr = |t: &str| from_regional(t, &FR_FR);
    assert_eq!(fr("=SOMME(A1;A2)").as_deref(), Ok("SUM(A1,A2)"));
    assert_eq!(fr("=somme(a1;a2)*1,5").as_deref(), Ok("SUM(A1,A2)*1.5"));
    assert_eq!(fr("=SUM(A1;A2").as_deref(), Ok("SUM(A1,A2)"));
    assert_eq!(fr("=ANNEE(AUJOURDHUI())").as_deref(), Ok("YEAR(TODAY())"));
    assert_eq!(fr("=1/0+#DIV/0 !").as_deref(), Ok("1/0+#DIV/0!"));
    assert_eq!(fr("=TRUC(1)"), Err("no existe la función TRUC".into()));
    let de = |t: &str| from_regional(t, &DE_DE);
    assert_eq!(de("=zahlenwenn(A:A;1)").as_deref(), Ok("COUNTIF(A:A,1)"));
    assert_eq!(de("=LÄNGE(\"ab\")").as_deref(), Ok("LEN(\"ab\")"));
    assert_eq!(de("=#WERT!").as_deref(), Ok("#VALUE!"));
    let pl = |t: &str| from_regional(t, &PL_PL);
    assert_eq!(pl("=jezeli(prawda;srednia(A1:A2);#ARG!)").as_deref(), Ok("IF(TRUE,AVERAGE(A1:A2),#VALUE!)"));
    assert_eq!(pl("=1/0+#DZIEL/0!").as_deref(), Ok("1/0+#DIV/0!"));
    assert_eq!(from_regional("=#DELING.DOOR.0!", &NL_NL).as_deref(), Ok("#DIV/0!"));
    // The Spanish names that Galician and Basque took before.
    assert_eq!(from_regional("=BUSCARV(1;A1:B3;2;FALSO)", &GL_ES).as_deref(), Ok("VLOOKUP(1,A1:B3,2,FALSE)"));
    assert_eq!(from_regional("=SUMAR.SI(A:A;1)", &EU_ES).as_deref(), Ok("SUMIF(A:A,1)"));
    // Catalan names with a middle dot.
    assert_eq!(from_regional("=CEL·LA(\"address\";A1)", &CA_ES).as_deref(), Ok("CELL(\"address\",A1)"));
    assert_eq!(to_regional("CELL(\"address\",A1)", &CA_ES), "CEL·LA(\"address\";A1)");
    // Functions LibreOffice has no local name for keep the English one.
    assert_eq!(to_regional("_xlfn.LET(_xlpm.x,5,_xlpm.x+1)", &FR_FR), "LET(x;5;x+1)");
    // pt-PT and pt-BR differ where LibreOffice does.
    assert_eq!((to_regional("SUMIF(A:A,1)", &PT_PT), to_regional("SUMIF(A:A,1)", &PT_BR)), ("SOMA.SE(A:A;1)".into(), "SOMASE(A:A;1)".into()));
}

#[test]
fn completion_in_new_locales() {
    with_regional(FrFr, || {
        let n = |p: &str| suggestions(p, 3).iter().map(|f| f.name()).collect::<Vec<_>>();
        assert_eq!(n("som"), ["SOMME", "SOMME.SI", "SOMME.SI.ENS"]);
        assert_eq!(n("rech")[0], "RECHERCHEV");
        assert_eq!(open_call("=SI(A1>0;SOMME(B1:B3);").map(|(f, i)| (f.name(), i)), Some(("SI", 2)));
        let f = by_locale_name("somme").unwrap();
        assert_eq!(f.english, "SUM");
        assert_eq!((f.arguments()[0], f.local_help()), ("nombre1", "Additionne tous les nombres."));
    });
    with_regional(DeDe, || {
        assert_eq!(suggestions("sum", 1)[0].name(), "SUMME");
        assert_eq!(by_locale_name("SVERWEIS").unwrap().english, "VLOOKUP");
        assert_eq!(by_locale_name("VLOOKUP").unwrap().english, "VLOOKUP");
    });
}

/// The day of the week in front, if it is that one, «1er» in French, and money of another country.
#[test]
fn dates_with_their_day_and_foreign_money() {
    let n = |t: &str, cv| number_with(t, 46000., false, cv);
    let day = Some((46381., Date));
    let us = &ooxml::regional::EN_US;
    assert_eq!((n("Friday, December 25, 2026", us), n("Fri 25 Dec 2026", us), n("Monday, December 25, 2026", us)), (day, day, None));
    assert_eq!((n("Freitag, 25. Dezember 2026", &DE_DE), n("Fr., 25.12.2026", &DE_DE), n("vendredi 25 décembre 2026", &FR_FR), n("piątek, 25 grudnia 2026", &PL_PL)), (day, day, day, day));
    // March and Tuesday are written the same.
    assert_eq!(n("mar 2026", &ooxml::regional::ES_ES), Some((46082., MonthYear)));
    assert_eq!((n("1er janvier 2026", &FR_FR), n("1er janvier 2026", &DE_DE)), (Some((46023., Date)), None));
    assert_eq!((n("€20", us), n("20 €", us), n("20 $", &DE_DE), n("€20", &DE_DE), n("£5.50", us)), (Some((20., Currency(0, '€', true))), Some((20., Currency(0, '€', false))), Some((20., Currency(0, '$', false))), Some((20., Currency(0, '€', false))), Some((5.5, Currency(2, '£', true)))));
}
/// The names of Excel where they are not those of LibreOffice.
#[test]
fn functions_by_their_name_in_excel() {
    let f = |n: &str, cv| crate::catalog::by_name(n, cv).map(|f| (f.english, f.name_in(cv.language)));
    assert_eq!((f("DATWERT", &DE_DE), f("sequenz", &DE_DE), f("DATUMWERT", &DE_DE)), (Some(("DATEVALUE", "DATUMWERT")), Some(("SEQUENCE", "FOLGE")), Some(("DATEVALUE", "DATUMWERT"))));
    assert_eq!((f("si.non.disp", &FR_FR), f("ILE.LICZB", &PL_PL), f("SENÃODISP", &PT_BR)), (Some(("IFNA", "SINA")), Some(("COUNT", "LICZBA")), Some(("IFNA", "SE.É.NÃO.DISP"))));
}

/// Numbers, dates and currency typed in each locale.
#[test]
fn numbers_typed_in_new_locales() {
    let today = 46000.;
    let fr = |t: &str| number_with(t, today, false, &FR_FR);
    assert_eq!((fr("1,5"), fr("1 234,5"), fr("1\u{a0}234,5"), fr("1\u{202f}234")), (Some((1.5, Number)), Some((1234.5, Thousands(2))), Some((1234.5, Thousands(2))), Some((1234., Thousands(0)))));
    assert_eq!((fr("31/12/2026"), fr("31 décembre 2026"), fr("31 déc. 2026"), fr("5 €"), fr("12,5 %")), (Some((46387., Date)), Some((46387., Date)), Some((46387., Date)), Some((5., Currency(0, '€', false))), Some((0.125, Percent(1)))));
    assert_eq!((fr("1.5"), fr("3 4"), fr("12/31/2026")), (None, None, None));
    let de = |t: &str| number_with(t, today, false, &DE_DE);
    assert_eq!((de("1.234,5"), de("31.12.2026"), de("31.12."), de("31. Dezember 2026"), de("3. März 2026")), (Some((1234.5, Thousands(2))), Some((46387., Date)), Some((46387. - 365., DayMonth)), Some((46387., Date)), Some((46084., Date))));
    let it = |t: &str| number_with(t, today, false, &IT_IT);
    assert_eq!((it("31/12/2026"), it("1.234,5"), it("31 dic 2026")), (Some((46387., Date)), Some((1234.5, Thousands(2))), Some((46387., Date))));
    let pt = |t: &str| number_with(t, today, false, &PT_PT);
    assert_eq!((pt("31 de dezembro de 2026"), pt("1 234,5")), (Some((46387., Date)), Some((1234.5, Thousands(2)))));
    let br = |t: &str| number_with(t, today, false, &PT_BR);
    assert_eq!((br("R$ 1.234,50"), br("-R$ 3"), br("1.234,5")), (Some((1234.5, Currency(2, '¤', true))), Some((-3., Currency(0, '¤', true))), Some((1234.5, Thousands(2)))));
    let ca = |t: &str| number_with(t, today, false, &CA_ES);
    assert_eq!((ca("31 de desembre de 2026"), ca("1.234,5")), (Some((46387., Date)), Some((1234.5, Thousands(2)))));
    let mx = |t: &str| number_with(t, today, false, &ES_MX);
    assert_eq!((mx("1,234.5"), mx("31/12/2026"), mx("$5")), (Some((1234.5, Thousands(2))), Some((46387., Date)), Some((5., Currency(0, '$', true)))));
    let au = |t: &str| number_with(t, today, false, &EN_AU);
    assert_eq!((au("31/12/2026"), au("$1,200")), (Some((46387., Date)), Some((1200., Currency(0, '$', true)))));
}

/// Typed in French and German, shown in their way, saved as English, reopened elsewhere.
#[test]
fn typed_saved_and_reopened() {
    let b = with_regional(FrFr, || {
        let (mut l, mut e) = open(&crate::blank::template("").write().unwrap());
        assert_eq!(l.sheets[0].name, "Feuille1");
        put(&mut e, &mut l, &[("A1", "1 234,5"), ("A2", "2,5"), ("A3", "=SOMME(A1;A2)*1,5"), ("B1", "31/12/2026"), ("B2", "5 €"), ("C1", "VRAI"), ("C2", "=SI(A1>1000;\"grand, oui\";#N/D)"), ("C3", "=1/0")]);
        assert_eq!(formula(&l, "A3"), "SUM(A1,A2)*1.5");
        assert_eq!((shown(&l, "A1"), shown(&l, "A3"), shown(&l, "B1"), shown(&l, "B2")), ("1\u{a0}234,50".into(), "1855,5".into(), "31/12/2026".into(), "5 €".into()));
        assert_eq!((shown(&l, "C1"), shown(&l, "C2"), shown(&l, "C3")), ("VRAI".into(), "grand, oui".into(), "#DIV/0 !".into()));
        assert_eq!((bar(&l, "A3"), bar(&l, "C2")), ("=SOMME(A1;A2)*1,5".into(), "=SI(A1>1000;\"grand, oui\";#N/D)".into()));
        e.bytes(&l).unwrap()
    });
    with_regional(DeDe, || {
        let (l, _) = open(&b);
        assert_eq!(formula(&l, "C2"), "IF(A1>1000,\"grand, oui\",#N/A)");
        assert_eq!((bar(&l, "A3"), bar(&l, "C2")), ("=SUMME(A1;A2)*1,5".into(), "=WENN(A1>1000;\"grand, oui\";#NV)".into()));
        assert_eq!((shown(&l, "A1"), shown(&l, "B1"), shown(&l, "C1"), shown(&l, "C3")), ("1.234,50".into(), "31.12.2026".into(), "WAHR".into(), "#DIV/0!".into()));
    });
    with_regional(EnUs, || {
        let (l, _) = open(&b);
        assert_eq!(bar(&l, "A3"), "=SUM(A1,A2)*1.5");
        assert_eq!(shown(&l, "B1"), "12/31/2026");
    });
}

/// Date and month names in formats, and the labels written into the document.
#[test]
fn names_and_labels_in_new_locales() {
    let f = |r: Regional, code: &str| with_regional(r, || ooxml::format::format_value(46387., code, false).text);
    assert_eq!(f(FrFr, "dddd d mmmm yyyy"), "jeudi 31 décembre 2026");
    assert_eq!(f(FrFr, "d-mmm-yy"), "31-déc.-26");
    assert_eq!(f(DeDe, "ddd, d. mmmm yyyy"), "Do, 31. Dezember 2026");
    assert_eq!(f(ItIt, "dddd d mmmm"), "giovedì 31 dicembre");
    assert_eq!(f(PtBr, "d \"de\" mmmm"), "31 de dezembro");
    assert_eq!(f(CaEs, "dddd"), "dijous");
    assert_eq!(f(DeDe, "#,##0.00"), "46.387,00");
    assert_eq!(with_regional(DeDe, || ooxml::format::Format::builtin(14).number(46387., false).text), "31.12.2026");
    assert_eq!(with_regional(PtBr, || ooxml::format::Format::builtin(7).number(3., false).text), "R$ 3,00");
    assert_eq!(with_regional(EnIn, || ooxml::format::Format::builtin(7).number(3., false).text), "₹3.00");
    let l = |r: Regional| with_regional(r, || (crate::labels::label("Total general"), crate::labels::label_for("Suma", "Ventas"), crate::labels::label("Hoja1")));
    assert_eq!(l(FrFr), ("Total général", "Somme de Ventas".into(), "Feuille1"));
    assert_eq!(l(DeDe), ("Gesamtergebnis", "Summe von Ventas".into(), "Tabelle1"));
    assert_eq!(l(ItIt), ("Totale complessivo", "Somma di Ventas".into(), "Foglio1"));
    assert_eq!(l(PtBr), ("Total geral", "Soma de Ventas".into(), "Planilha1"));
    assert_eq!(l(CaEs), ("Total general", "Suma de Ventas".into(), "Full1"));
    assert_eq!(l(GlEs), ("Total xeral", "Suma de Ventas".into(), "Folla1"));
    assert_eq!(l(EuEs), ("Guztira orokorra", "Batura - Ventas".into(), "Orria1"));
    assert_eq!(l(NlNl), ("Eindtotaal", "Som van Ventas".into(), "Blad1"));
    assert_eq!(l(PlPl), ("Suma końcowa", "Suma z Ventas".into(), "Arkusz1"));
    assert_eq!(with_regional(PtPt, || crate::labels::label_for("Máx.", "X")), "Máx de X");
}

/// Every localized name maps back to its own function, in every language.
#[test]
fn local_names_are_unambiguous() {
    for r in [FrFr, DeDe, ItIt, PtPt, PtBr, CaEs, GlEs, EuEs, NlNl, PlPl] {
        with_regional(r, || {
            for f in crate::catalog::every().iter().filter(|f| f.calculable()) {
                let back = by_locale_name(f.name()).map(|g| g.english);
                assert_eq!(back, Some(f.english), "{r:?} {}", f.name());
            }
        });
    }
}

/// With the English names chosen, only the names change, and what is typed goes back to the same file.
#[test]
fn english_names_in_any_locale() {
    use crate::catalog::set_english_for_thread;
    use crate::functions::{from_local, to_local};
    let file = "IF(SUM(A1:A3)>1.5,_xlfn.STDEV.S(B1:B2),TRUE)";
    for r in Regional::ALL {
        with_regional(r, || {
            let own = to_local(file);
            set_english_for_thread(Some(true));
            let c = r.conventions();
            let (d, s) = (c.decimal, c.separator);
            assert_eq!(to_local(file), format!("IF(SUM(A1:A3)>1{d}5{s}STDEV.S(B1:B2){s}TRUE)"), "{r:?}");
            for t in [to_local(file), own.clone()] {
                assert_eq!(from_local(&t).as_deref(), Ok(file), "{r:?} {t}");
            }
            // Also those called as another function in that language.
            for f in crate::catalog::every().iter().filter(|f| f.calculable()) {
                assert_eq!(by_locale_name(f.name()).map(|g| g.english), Some(f.english), "{r:?}");
            }
            assert_eq!(crate::catalog::suggestions("vlook", 3).first().map(|f| f.name()), Some("VLOOKUP"));
            set_english_for_thread(None);
            assert_eq!(to_local(file), own);
        });
    }
}

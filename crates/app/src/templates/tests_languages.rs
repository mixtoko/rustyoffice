//! The built-in templates in each language: complete, translated, and with the same sums.
use super::*;
use crate::lang::{set_global, Lang};
use ooxml::regional::{with_regional, Regional};

const WRITER: [Sketch; 4] = [Sketch::Letter, Sketch::Curriculum, Sketch::Report, Sketch::Fax];
const CALC: [Sketch; 4] = [Sketch::Invoice, Sketch::Quote, Sketch::Expenses, Sketch::Timetable];

/// In a language and the locale it goes with.
fn in_language<T>(l: Lang, f: impl FnOnce() -> T) -> T {
    set_global(l);
    let r = with_regional(Regional::from_code(l.code()).unwrap(), f);
    set_global(Lang::Es);
    r
}
fn part(b: &[u8], name: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(name).unwrap()).unwrap()
}
fn workbook(b: &[u8]) -> spreadsheet::Workbook {
    spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
fn number(l: &spreadsheet::Workbook, f: u32, c: u32) -> f64 {
    match spreadsheet::eval::cell_value(l, &l.sheets[0], f, c) {
        spreadsheet::eval::Value::Num(n) => n,
        v => panic!("{f},{c}: {v:?}"),
    }
}
fn settings() -> Settings {
    let mut a = Settings::default();
    a.set("nombre", "Ana ~ {date} | Pérez");
    a
}

/// Every language has the sections of the Spanish one, with the lines the sheets ask for, and
/// nothing is left in Spanish.
#[test]
fn every_language_is_translated() {
    // What is the same word there.
    const SAME: &[(Lang, &[&str])] = &[
        (Lang::Fr, &["1 Formation", "TOTAL", "Total", "Date", "Client", "TVA", "1 Message"]),
        (Lang::En, &["TOTAL", "Total"]),
        (Lang::It, &["Media", "Cliente"]),
        (Lang::Pt, &["1 Perfil", "TOTAL", "Total", "Cliente", "Seguros", "Número", "Hora", "Ocupadas"]),
        (Lang::PtBr, &["1 Perfil", "TOTAL", "Total", "Cliente", "Seguros", "Número", "Hora", "Ocupadas", "Transporte", "1 Idiomas", "Luz"]),
        (Lang::Ca, &["1 Perfil", "TOTAL", "Total", "Hora", "F Fax o nota", "Factura", "FACTURA", "Número", "1 Idiomas"]),
    ];
    const ANY: &[&str] = &["P", "Gas", "IVA", "[{year}-001]", "[P-{year}-001]", "[NIF]", "P {name}", "R {name}", "T {name}", "P {name} · {date}", "W De:|{name}"];
    let spanish = in_language(Lang::Es, || Texts::new("x".into()));
    let mut left = vec![];
    for l in Lang::ALL.into_iter().filter(|l| *l != Lang::Es) {
        in_language(l, || {
            let t = Texts::new("x".into());
            for name in ["letter", "curriculum", "report", "fax", "bill", "invoice", "quote", "expenses", "timetable"] {
                let (es, there) = (spanish.section(name).unwrap(), t.section(name).unwrap_or_else(|| panic!("{l:?} lacks {name}")));
                assert!(there.iter().all(|s| !s.is_empty()), "{l:?} {name}");
                if name == "letter" {
                    // Each one with its own order.
                    assert!(there.iter().any(|s| s.contains("{date}")) && there.iter().filter(|s| s.contains("{name}")).count() == 2, "{l:?}");
                } else if ["curriculum", "report", "fax"].contains(&name) {
                    let kinds = |v: &[&str]| v.iter().map(|s| (s.chars().next(), s.matches('|').count(), s.matches('{').count())).collect::<Vec<_>>();
                    assert_eq!(kinds(&es), kinds(&there), "{l:?} {name}");
                } else {
                    assert_eq!(es.len(), there.len(), "{l:?} {name}");
                }
                // Galician shares most of its short words with Spanish: only its sentences are looked at.
                let shared = |s: &str| ANY.contains(&s) || SAME.iter().any(|x| x.0 == l && x.1.contains(&s)) || l == Lang::Gl && s.split(' ').count() < 6;
                left.extend(there.iter().filter(|s| es.contains(s) && !shared(s)).map(|s| format!("{l:?} {name}: {s}")));
            }
            assert_eq!(t.section("withholding").is_some(), matches!(l, Lang::Ca | Lang::Gl | Lang::Eu), "{l:?}");
            assert!(t.section("none").is_none());
        });
    }
    assert!(left.is_empty(), "{}", left.join("\n"));
}

/// The ones of RustyWriter fit in a page, save, open, and say what language they are in.
#[test]
fn texts_open_in_every_language() {
    let mut fonts = render::Fonts::default();
    for l in Lang::ALL {
        in_language(l, || {
            for s in WRITER {
                let b = builtin(s, &settings());
                let mut e = document::edit::Editor::new(b.clone()).unwrap_or_else(|e| panic!("{l:?} {s:?}: {e}"));
                assert!(e.doc.warnings.is_empty(), "{l:?} {s:?}: {:?}", e.doc.warnings);
                e.bytes().unwrap();
                let x = part(&b, "word/document.xml");
                assert!(!x.contains("{year}") && x.contains("Ana ~ {date} | Pérez") || s == Sketch::Report && !x.contains("{year}"), "{l:?} {s:?}");
                let tag = part(&b, "word/styles.xml").split_once("<w:lang w:val=\"").unwrap().1.split('"').next().unwrap().to_string();
                assert_eq!(crate::lang::supported(&tag), Some(l), "{l:?} {s:?}: {tag}");
                assert_eq!(x.contains("w:w=\"12240\" w:h=\"15840\""), l == Lang::En, "{l:?}");
                let pages = layout::layout_with(&e.doc, &mut fonts, &mut |_| {});
                assert_eq!(pages.len(), 1, "{l:?} {s:?}");
                // And as an OpenDocument file, in the same language.
                let odt = odf::text::from_docx(&b).unwrap().bytes;
                assert_eq!(document::edit::Editor::new(odf::text::to_docx(&odt).unwrap().bytes).unwrap().doc.warnings, Vec::<String>::new(), "{l:?} {s:?}");
                assert!(part(&odt, "styles.xml").contains(&format!("fo:language=\"{}\"", &tag[..2])), "{l:?} {s:?}");
            }
        });
    }
}

/// The same numbers give the same sums in every language, with the same formulas.
#[test]
fn sheets_calculate_the_same_in_every_language() {
    let formulas = |b: &[u8]| part(b, "xl/worksheets/sheet1.xml").split("<f>").skip(1).map(|s| s.split("</f>").next().unwrap().to_string()).collect::<Vec<_>>();
    let spanish: Vec<_> = CALC.iter().map(|s| in_language(Lang::Es, || formulas(&builtin(*s, &settings())))).collect();
    for l in Lang::ALL {
        in_language(l, || {
            for (s, es) in CALC.into_iter().zip(&spanish) {
                let b = builtin(s, &settings());
                let mut w = workbook(&b);
                assert!(w.warnings.is_empty() && w.sheets[0].warnings.is_empty(), "{l:?} {s:?}");
                let shorter = s == Sketch::Invoice && !matches!(l, Lang::Es | Lang::Ca | Lang::Gl | Lang::Eu);
                if !shorter {
                    assert_eq!(&formulas(&b), es, "{l:?} {s:?}");
                }
                let mut e = spreadsheet::edit::Editor::new(b, false).unwrap();
                let half = if ooxml::regional::current().decimal == ',' { "5,5" } else { "5.5" };
                let text = |v: &[(u32, u32, &str)]| v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect::<Vec<_>>();
                match s {
                    Sketch::Invoice | Sketch::Quote => {
                        // 2 × 10 + 1 × 5.5, and a tax of 10 %; the discount of the quote, none.
                        let amount = if s == Sketch::Quote { 4 } else { 3 };
                        e.write(&mut w, 0, text(&[(16, 1, "2"), (16, 2, "10"), (17, 1, "1"), (17, 2, half), (30, amount - 1, "10%")])).unwrap();
                        assert_eq!(number(&w, 29, amount), 25.5, "{l:?} {s:?}");
                        let end = if s == Sketch::Quote || shorter { 31 } else { 32 };
                        assert!((number(&w, end, amount) - 28.05).abs() < 1e-9, "{l:?} {s:?}");
                    }
                    Sketch::Expenses => {
                        e.write(&mut w, 0, text(&[(3, 1, "1000"), (3, 2, "1000"), (6, 1, "300"), (17, 2, "100")])).unwrap();
                        assert_eq!((number(&w, 18, 13), number(&w, 19, 13), number(&w, 20, 13)), (400., 1600., 0.8), "{l:?}");
                    }
                    _ => {
                        e.write(&mut w, 0, text(&[(3, 0, "9:00"), (3, 1, "x")])).unwrap();
                        assert_eq!((number(&w, 4, 0), number(&w, 18, 1)), (10. / 24., 1.), "{l:?}");
                    }
                }
                let saved = e.bytes(&w).unwrap();
                let ods = odf::sheets::from_xlsx(&saved).unwrap().bytes;
                assert_eq!(workbook(&odf::sheets::to_xlsx(&ods).unwrap().bytes).sheets[0].name, w.sheets[0].name);
                assert_eq!(workbook(&saved).sheets[0].name, w.sheets[0].name);
            }
        });
    }
}

/// The country rules the money, the tax, the paper and the dates; the interface, the words.
#[test]
fn country_and_language_apart() {
    let sheet = |r: Regional| with_regional(r, || {
        let b = builtin(Sketch::Invoice, &settings());
        (part(&b, "xl/worksheets/sheet1.xml"), part(&b, "xl/styles.xml"))
    });
    set_global(Lang::En);
    let (x, s) = sheet(Regional::EnUs);
    assert!(x.contains("Sales tax") && x.contains("paperSize=\"1\"") && x.contains("[City, State ZIP code]") && s.contains("&quot;$&quot;#,##0.00") && s.contains("m/d/yyyy"));
    let (x, s) = sheet(Regional::EnGb);
    assert!(x.contains(">VAT<") && x.contains("<v>0.2</v>") && x.contains("paperSize=\"9\"") && x.contains("[City and postcode]") && s.contains("£"));
    // English in Spain: euros and VAT at the rate there, and no line of a tax only Spanish forms have.
    let (x, s) = sheet(Regional::EsEs);
    assert!(x.contains(">VAT<") && x.contains("<v>0.21</v>") && !x.contains("IRPF") && s.contains("€") && s.contains("dd/mm/yyyy"));
    with_regional(Regional::EsEs, || assert_eq!(texts::language(), "en-GB"));
    with_regional(Regional::EnAu, || assert_eq!(texts::language(), "en-AU"));
    set_global(Lang::Es);
    let (x, s) = sheet(Regional::EsMx);
    assert!(x.contains(">IVA<") && x.contains("<v>0.16</v>") && x.contains("[RFC]") && !x.contains("IRPF") && s.contains("$"));
    assert!(sheet(Regional::EsEs).0.contains("Retención IRPF"));
    // Dates as each language writes them.
    let sample = texts::long_date("ca-ES");
    assert!(sample.contains(" de ") && !sample.contains(" de a") && !sample.contains(" de o"), "{sample}");
    assert!(texts::long_date("en-US").contains(", 2"));
}

/// New objects are named in the language of the interface, whatever crate makes them.
#[test]
fn new_objects_are_named_in_the_language() {
    ooxml::set_words(crate::lang::tr);
    let slide = || {
        let mut e = presentation::edit::Editor::blank();
        e.insert_shape(0, 0, [10., 10., 90., 70.]).unwrap();
        e.insert_text_box(0, [10., 90., 90., 70.]).unwrap();
        part(&e.bytes().unwrap(), "ppt/slides/slide1.xml")
    };
    let x = slide();
    assert!(x.contains("name=\"Rectángulo ") && x.contains("name=\"Cuadro de texto "), "{x}");
    for (l, shape, text) in [(Lang::En, "Rectangle ", "Text Box "), (Lang::De, "Rechteck ", "Textfeld "), (Lang::Pl, "Prostokąt ", "Pole tekstowe ")] {
        let x = in_language(l, slide);
        assert!(x.contains(&format!("name=\"{shape}")) && x.contains(&format!("name=\"{text}")), "{l:?}: {x}");
    }
}

/// `ooxml::word` goes into attributes as it is: what a text has in Spanish without marks of XML
/// has none in any language. Whatever word it is given, also from a table, is one of these.
#[test]
fn words_fit_in_an_attribute() {
    let marks = |s: &str| s.contains(['<', '&', '"']);
    // Of the interface, never the name of anything in a document.
    const OTHERS: [&str; 4] = ["Reemplazar guiones (-- y « - » por –)", "Crecer y girar", "Bordes y fondo", "Sangrías y espaciado"];
    let mut n = 0;
    for l in include_str!("../../i18n/en.tsv").lines().filter(|l| !l.starts_with('#')) {
        let Some((es, _)) = l.split_once('\t') else { continue };
        if marks(es) || OTHERS.contains(&es) {
            continue;
        }
        for l in Lang::ALL {
            let s = crate::lang::in_language(l, es);
            assert!(!marks(s), "{l:?} {es:?}: {s:?}");
            n += 1;
        }
    }
    assert!(n > 40_000, "{n}");
}

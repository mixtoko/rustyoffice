use crate::edicion::{Editor, Eje2};
use crate::estilos::AlinH;
use crate::evaluar::{valor_celda, Valor};
use crate::{Estilizar, Libro, Rango};
use ooxml::Paquete;

fn r(s: &str) -> Rango {
    Rango::leer(s).unwrap()
}
fn abrir(b: &[u8]) -> (Libro, Editor) {
    let l = Libro::de_paquete(&mut Paquete::de_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::nuevo(b.to_vec(), false).unwrap())
}
fn vacio() -> (Libro, Editor) {
    let b = crate::nuevo::plantilla("Hoja1").escribir().unwrap();
    abrir(&b)
}
fn pon(e: &mut Editor, l: &mut Libro, v: &[(&str, &str)]) {
    for (c, t) in v {
        let p = crate::referencia(c).unwrap();
        e.escribir(l, 0, vec![(p.0, p.1, t.to_string())]).unwrap();
    }
}
fn ve(l: &Libro, i: usize, c: &str) -> String {
    let p = crate::referencia(c).unwrap();
    l.visible(&l.hojas[i], p.0, p.1)
}
fn f(l: &Libro, i: usize, c: &str) -> String {
    let p = crate::referencia(c).unwrap();
    l.hojas[i].formula(p.0, p.1).unwrap_or_default()
}
/// Everything that is visible, to compare two workbooks.
fn todo(l: &Libro) -> String {
    let mut o = String::new();
    for h in &l.hojas {
        o += &format!("[{} {:?} {:?} {:?} {:?}]", h.nombre, h.combinadas, h.fijas, h.ancho.lista().collect::<Vec<_>>(), h.alto.lista().map(|a| (a.0, a.1, a.2.round())).collect::<Vec<_>>());
        for (f, c) in h.en_rango(Rango { f0: 0, c0: 0, f1: u32::MAX, c1: u32::MAX }) {
            let e = l.estilos.estilo(c.estilo);
            o += &format!("{}{}={:?}|{:?}|{:?}{:?}{:?}\n", crate::letras(c.col as u32), f + 1, l.editable(h, f, c.col as u32), valor_celda(l, h, f, c.col as u32), l.estilos.fuente(e), e.relleno, e.h);
        }
    }
    o
}
fn guardado(e: &mut Editor, l: &Libro) -> Libro {
    abrir(&e.bytes(l).unwrap()).0
}

#[test]
fn escribe_calcula_y_guarda() {
    let (mut l, mut e) = vacio();
    assert!(!e.cambiado());
    pon(&mut e, &mut l, &[("A1", "10"), ("A2", "2,5"), ("A3", "=SUMA(A1:A2)"), ("B3", "=A3*2"), ("C1", "Niño <&> \u{1}x"), ("C2", "'00123"), ("C3", "25 %"), ("C4", "17/12/2026"), ("C5", "VERDADERO"), ("C6", "12,50 €"), ("D1", "a\nb")]);
    assert_eq!((ve(&l, 0, "A3"), ve(&l, 0, "B3"), ve(&l, 0, "C2")), ("12,5".into(), "25".into(), "00123".into()));
    assert_eq!((ve(&l, 0, "C3"), ve(&l, 0, "C4"), ve(&l, 0, "C5"), ve(&l, 0, "C6")), ("25%".into(), "17/12/2026".into(), "VERDADERO".into(), "12,50 €".into()));
    pon(&mut e, &mut l, &[("A1", "20")]);
    assert_eq!(ve(&l, 0, "B3"), "45");
    let g = guardado(&mut e, &l);
    assert_eq!(todo(&g), todo(&l));
    assert_eq!(f(&g, 0, "A3"), "SUM(A1:A2)");
    e.marcar_guardado();
    assert!(!e.cambiado());
    e.deshacer(&mut l, false).unwrap();
    assert!(e.cambiado());
    assert_eq!((ve(&l, 0, "A1"), ve(&l, 0, "B3")), ("10".into(), "25".into()));
    assert_eq!(todo(&guardado(&mut e, &l)), todo(&l));
    e.deshacer(&mut l, true).unwrap();
    assert!(!e.cambiado());
    assert_eq!(ve(&l, 0, "B3"), "45");
    while e.deshacer(&mut l, false).is_some() {}
    assert_eq!(l.hojas[0].num_celdas(), 0);
    assert!(e.escribir(&mut l, 0, vec![(0, 0, "=SUMA(".into()), (1, 0, "x".into())]).is_err());
    assert_eq!(l.hojas[0].num_celdas(), 0);
}

const RARO: &str = r#"<?xml version="1.0"?><x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:raro="urn:raro"><x:sheetPr raro:a="1"/><x:dimension ref="A1:C4"/><x:cols><x:col min="1" max="5" width="20" customWidth="1" raro:z="9"/></x:cols><x:sheetData raro:d="1"><!-- <x:row> --><x:row r="1" spans="1:3" raro:f="1"><x:c r="A1" raro:c="1"><x:v>1</x:v></x:c><x:c r="B1"><x:f t="shared" ref="B1:B4" si="0">A1*2</x:f><x:v>2</x:v></x:c><x:c r="C1" t="inlineStr"><x:is><x:r><x:t>dos </x:t></x:r><x:r><x:t>tramos</x:t></x:r></x:is></x:c></x:row><x:row r="2"><x:c r="A2"><x:v>2</x:v></x:c><x:c r="B2"><x:f t="shared" si="0"/><x:v>4</x:v></x:c></x:row><x:row r="4" ht="40" customHeight="1"><x:c r="A4"><x:v>4</x:v></x:c><x:c r="B4"><x:f t="shared" si="0"/><x:v>8</x:v></x:c><x:extLst><raro:q/></x:extLst></x:row></x:sheetData><x:mergeCells count="1"><x:mergeCell ref="E1:F2"/></x:mergeCells><x:extLst><x:ext uri="{A}"><raro:cosa t="&amp;"/></x:ext></x:extLst></x:worksheet>"#;

#[test]
fn conserva_lo_desconocido() {
    let mut q = crate::nuevo::plantilla("Hoja1");
    q.poner("xl/worksheets/sheet1.xml", RARO.into());
    q.poner("custom/datos.bin", vec![1, 2, 3]);
    let (mut l, mut e) = abrir(&q.escribir().unwrap());
    pon(&mut e, &mut l, &[("A2", "5"), ("B1", "=A1*3"), ("C3", "nuevo")]);
    assert_eq!((ve(&l, 0, "B2"), ve(&l, 0, "B4"), ve(&l, 0, "B1")), ("10".into(), "8".into(), "3".into()));
    e.estilo(&mut l, 0, r("A4"), &|_, _| vec![Estilizar::Negrita(true)]).unwrap();
    let mut q = Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    for x in ["raro:a=\"1\"", "raro:z=\"9\"", "raro:d=\"1\"", "<!-- <x:row> -->", "raro:f=\"1\"", "<x:c r=\"A1\" raro:c=\"1\"><x:v>1</x:v></x:c>", "<x:t>dos </x:t>", "<x:extLst><raro:q/></x:extLst>", "<raro:cosa t=\"&amp;\"/>", "<x:f>A2*2</x:f>", "<x:f>A4*2</x:f>", "ht=\"40\""] {
        assert!(s.contains(x), "falta {x} en {s}");
    }
    assert!(!s.contains("spans") && !s.contains("t=\"shared\""));
    assert_eq!(q.parte("custom/datos.bin").unwrap(), [1, 2, 3]);
    // Inserting a row moves everything, merged cells too.
    e.insertar(&mut l, 0, Eje2::Filas, 1, 2).unwrap();
    assert_eq!((f(&l, 0, "B4"), ve(&l, 0, "B4"), l.hojas[0].combinadas.clone()), ("A4*2".into(), "10".into(), vec![r("E1:F4")]));
    let s = String::from_utf8(Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap().parte("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(s.contains("raro:f=\"1\"") && s.contains("<raro:q/>") && s.contains("<x:t>dos </x:t>"));
}

#[test]
fn formatos() {
    let (mut l, mut e) = vacio();
    pon(&mut e, &mut l, &[("A1", "1234,5"), ("B2", "x")]);
    let z = r("A1:B2");
    e.estilo(&mut l, 0, z, &|_, _| vec![Estilizar::Negrita(true), Estilizar::Relleno(Some(0xFFEE00)), Estilizar::AlinH(AlinH::Centro), Estilizar::Color(Some(0x112233)), Estilizar::Tam(14.)]).unwrap();
    e.estilo(&mut l, 0, r("A1"), &|_, _| vec![Estilizar::Formato("#,##0.00\\ \"€\"".into()), Estilizar::Bordes([Some(true); 4])]).unwrap();
    let mira = |l: &Libro| {
        let s = l.estilos.estilo(l.hojas[0].estilo(0, 0)).clone();
        let fu = l.estilos.fuente(&s).clone();
        (ve(l, 0, "A1"), fu.negrita, fu.tam, fu.color, s.relleno, s.h, l.estilos.borde(&s).izq.is_some())
    };
    let bien = ("1.234,50 €".to_string(), true, 14., Some(0x112233), Some(0xFFEE00), AlinH::Centro, true);
    assert_eq!(mira(&l), bien);
    assert_eq!(mira(&guardado(&mut e, &l)), bien);
    e.estilo(&mut l, 0, r("A1"), &|_, _| vec![Estilizar::Decimales(-1), Estilizar::Negrita(false)]).unwrap();
    assert_eq!((ve(&l, 0, "A1"), mira(&l).1), ("1.234,5 €".into(), false));
    // Whole columns and rows.
    let col = Rango { f0: 0, c0: 1, f1: crate::MAX_FILAS - 1, c1: 2 };
    e.estilo(&mut l, 0, col, &|_, _| vec![Estilizar::Cursiva(true)]).unwrap();
    e.estilo(&mut l, 0, Rango { f0: 4, c0: 0, f1: 4, c1: crate::MAX_COLS - 1 }, &|_, _| vec![Estilizar::Tachado(true)]).unwrap();
    for l in [&l, &guardado(&mut e, &l)] {
        let fu = |f, c| l.estilos.fuente(l.estilos.estilo(l.hojas[0].estilo(f, c))).clone();
        assert!(fu(1, 1).cursiva && fu(1, 1).negrita && fu(900, 2).cursiva && !fu(900, 3).cursiva);
        assert!(fu(4, 2).tachado && fu(4, 2).cursiva && fu(4, 9).tachado && !fu(4, 9).cursiva);
    }
    e.ancho(&mut l, 0, 1, 1, 133.).unwrap();
    e.alto(&mut l, 0, 7, 8, 50.).unwrap();
    e.combinar(&mut l, 0, r("D1:E2")).unwrap();
    e.inmovilizar(&mut l, 0, 1, 1).unwrap();
    let g = guardado(&mut e, &l);
    assert_eq!((g.hojas[0].ancho.tam(1), g.hojas[0].alto.tam(8).round(), g.hojas[0].fijas, g.hojas[0].combinadas.len()), (133., 50., (1, 1), 1));
    assert!(g.estilos.fuente(g.estilos.estilo(g.hojas[0].estilo(900, 1))).cursiva);
    while e.deshacer(&mut l, false).is_some() {}
    assert_eq!((l.hojas[0].num_celdas(), l.hojas[0].fijas, l.hojas[0].ancho.tam(1)), (0, (0, 0), 64.));
    assert_eq!(todo(&guardado(&mut e, &l)), todo(&l));
}

#[test]
fn decimales() {
    use crate::estilizar::con_decimales as d;
    assert_eq!((d("General", 1), d("0.00%", 1), d("0.0", -1)), ("0.0".into(), "0.000%".into(), "0".into()));
    assert_eq!(d("#,##0.00\\ \"€\";[Red]-#,##0.00\\ \"€\"", -1), "#,##0.0\\ \"€\";[Red]-#,##0.0\\ \"€\"");
    assert_eq!(d("dd/mm/yyyy", 1), "dd/mm/yyyy");
}

#[test]
fn copia_mueve_y_rellena() {
    let (mut l, mut e) = vacio();
    pon(&mut e, &mut l, &[("A1", "1"), ("A2", "2"), ("B1", "=A1*10"), ("C1", "=B1+$A$1"), ("D1", "lunes 1")]);
    e.rellenar(&mut l, 0, r("B1"), r("B1:B4")).unwrap();
    e.rellenar(&mut l, 0, r("A1:A2"), r("A1:A4")).unwrap();
    e.rellenar(&mut l, 0, r("D1"), r("D1:D3")).unwrap();
    assert_eq!((f(&l, 0, "B4"), ve(&l, 0, "B4"), ve(&l, 0, "A4"), ve(&l, 0, "D3")), ("A4*10".into(), "40".into(), "4".into(), "lunes 3".into()));
    let c = Editor::copiar(&l, 0, r("B1:C1"), String::new(), false);
    assert_eq!(e.pegar(&mut l, 0, r("B6"), &c, false).unwrap(), r("B6:C6"));
    assert_eq!((f(&l, 0, "B6"), f(&l, 0, "C6")), ("A6*10".into(), "B6+$A$1".into()));
    let c = Editor::copiar(&l, 0, r("B1"), String::new(), false);
    e.pegar(&mut l, 0, r("F1:F3"), &c, true).unwrap();
    assert_eq!((f(&l, 0, "F2"), ve(&l, 0, "F2")), ("".into(), "10".into()));
    // When cutting, formulas follow what was moved.
    let c = Editor::copiar(&l, 0, r("A1:A4"), String::new(), true);
    e.pegar(&mut l, 0, r("H2"), &c, false).unwrap();
    assert_eq!((f(&l, 0, "B1"), f(&l, 0, "C1"), ve(&l, 0, "C1"), ve(&l, 0, "A1")), ("H2*10".into(), "B1+$H$2".into(), "11".into(), "".into()));
    assert_eq!(todo(&guardado(&mut e, &l)), todo(&l));
    e.deshacer(&mut l, false).unwrap();
    assert_eq!((f(&l, 0, "B1"), ve(&l, 0, "C1"), ve(&l, 0, "A1")), ("A1*10".into(), "11".into(), "1".into()));
    assert_eq!(e.pegar_texto(&mut l, 0, (9, 0), "a\t1,5\r\n\"x\ny\"\t=MAL(\r\n").unwrap(), r("A10:B11"));
    assert_eq!((ve(&l, 0, "B10"), ve(&l, 0, "A11"), ve(&l, 0, "B11")), ("1,5".into(), "x\ny".into(), "=MAL(".into()));
}

#[test]
fn ordena() {
    let (mut l, mut e) = vacio();
    for (i, (a, b)) in [("pera", "3"), ("Árbol", "1"), ("", "9"), ("casa", "2")].iter().enumerate() {
        pon(&mut e, &mut l, &[(&format!("A{}", i + 1), a), (&format!("B{}", i + 1), b), (&format!("C{}", i + 1), &format!("=B{}*2", i + 1))]);
    }
    e.ordenar(&mut l, 0, r("A1:C4"), 1, true).unwrap();
    assert_eq!(["B1", "B2", "B3", "B4", "C4"].map(|c| ve(&l, 0, c)), ["9", "3", "2", "1", "2"]);
    assert_eq!(f(&l, 0, "C4"), "B4*2");
    e.ordenar(&mut l, 0, r("A1:C4"), 0, false).unwrap();
    assert_eq!(["A1", "A2", "A3", "A4"].map(|c| ve(&l, 0, c)), ["Árbol", "casa", "pera", ""]);
}

#[test]
fn estructura() {
    let (mut l, mut e) = vacio();
    pon(&mut e, &mut l, &[("A1", "1"), ("A2", "2"), ("A3", "3"), ("A4", "=SUMA(A1:A3)"), ("B1", "=FILA()")]);
    assert_eq!(e.hoja_nueva(&mut l, 0).unwrap(), 1);
    e.escribir(&mut l, 1, vec![(0, 0, "=Hoja1!A4*2".into()), (1, 0, "=Hoja1!A2".into())]).unwrap();
    assert_eq!(ve(&l, 1, "A1"), "12");
    e.insertar(&mut l, 0, Eje2::Filas, 1, 1).unwrap();
    assert_eq!((f(&l, 0, "A5"), f(&l, 1, "A1"), f(&l, 1, "A2")), ("SUM(A1:A4)".into(), "Hoja1!A5*2".into(), "Hoja1!A3".into()));
    e.insertar(&mut l, 0, Eje2::Filas, 2, -1).unwrap();
    assert_eq!((f(&l, 0, "A4"), ve(&l, 0, "A4"), ve(&l, 1, "A1"), ve(&l, 1, "A2")), ("SUM(A1:A3)".into(), "4".into(), "8".into(), "#¡REF!".into()));
    e.insertar(&mut l, 0, Eje2::Columnas, 0, 1).unwrap();
    assert_eq!((f(&l, 0, "B4"), ve(&l, 0, "C1")), ("SUM(B1:B3)".into(), "1".into()));
    e.renombrar(&mut l, 0, "Mis datos").unwrap();
    assert_eq!((f(&l, 1, "A1"), ve(&l, 1, "A1")), ("'Mis datos'!B4*2".into(), "8".into()));
    assert!(e.renombrar(&mut l, 0, "hoja2").is_err() && e.renombrar(&mut l, 0, "a/b").is_err());
    let g = guardado(&mut e, &l);
    assert_eq!(todo(&g), todo(&l));
    e.quitar_hoja(&mut l, 0).unwrap();
    assert_eq!((l.hojas.len(), ve(&l, 0, "A1")), (1, "#¡REF!".into()));
    assert!(e.quitar_hoja(&mut l, 0).is_err());
    let mut q = Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
    assert!(!q.existe("xl/worksheets/sheet1.xml") && !String::from_utf8(q.parte("[Content_Types].xml").unwrap()).unwrap().contains("sheet1.xml"));
    for _ in 0..2 {
        e.deshacer(&mut l, false).unwrap();
    }
    assert_eq!((l.hojas.len(), l.hojas[0].nombre.as_str(), ve(&l, 1, "A1")), (2, "Hoja1", "8".into()));
    while e.deshacer(&mut l, false).is_some() {}
    assert_eq!((l.hojas.len(), l.hojas[0].num_celdas()), (1, 0));
}

#[test]
fn csv() {
    let ida = |b: &[u8], v: &[(u32, u32, &str)]| {
        let mut l = crate::csv::leer(crate::csv::decodificar(b.to_vec()), "a".into());
        let mut e = Editor::nuevo(b.to_vec(), true).unwrap();
        for (f, c, t) in v {
            e.escribir(&mut l, 0, vec![(*f, *c, t.to_string())]).unwrap();
        }
        (e.bytes(&l).unwrap(), l, e)
    };
    assert_eq!(ida("a;b\r\n\"x\";  2 ;\r\n\r\n".as_bytes(), &[(1, 1, "a;b")]).0, b"a;b\r\n\"x\";\"a;b\";\r\n\r\n");
    assert_eq!(ida(b"a,b\n1,2", &[(3, 1, "di \"no\""), (0, 0, "")]).0, b",b\n1,2\n\n,\"di \"\"no\"\"\"\n");
    assert_eq!(ida(b"a\xf1o;1\n", &[(0, 1, "\u{20ac}")]).0, b"a\xf1o;\x80\n");
    assert_eq!(ida(b"a\xf1o;1\n", &[(0, 1, "\u{3b1}")]).0, "\u{feff}año;α\n".as_bytes());
    assert_eq!(ida(b"\xff\xfea\0;\0b\0", &[(0, 1, "c")]).0, b"\xff\xfea\0;\0c\0");
    assert_eq!(ida(b"", &[(0, 0, "x")]).0, b"x\n");
    let (_, mut l, mut e) = ida(b"a;00123\n1,5;=x\n", &[]);
    assert!(e.estilo(&mut l, 0, r("A1"), &|_, _| vec![Estilizar::Negrita(true)]).is_err() && e.hoja_nueva(&mut l, 0).is_err());
    e.a_excel(&mut l).unwrap();
    assert_eq!((valor_celda(&l, &l.hojas[0], 1, 0), valor_celda(&l, &l.hojas[0], 0, 1), ve(&l, 0, "B2")), (Valor::Num(1.5), Valor::Txt("00123".into()), "=x".into()));
    assert_eq!(todo(&guardado(&mut e, &l)), todo(&l));
}

/// Many random changes: what is saved is always what is visible, and undo goes back to the start.
#[test]
fn al_azar() {
    let mut s = 12345u64;
    let mut azar = move |n: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % n
    };
    for vuelta in 0..25 {
        let (mut l, mut e) = if vuelta % 2 == 0 {
            vacio()
        } else {
            let mut q = crate::nuevo::plantilla("Hoja1");
            q.poner("xl/worksheets/sheet1.xml", RARO.into());
            abrir(&q.escribir().unwrap())
        };
        let inicio = todo(&l);
        let mut estados = vec![];
        for _ in 0..40 {
            let i = azar(l.hojas.len() as u64) as usize;
            let (f, c) = (azar(8) as u32, azar(6) as u32);
            let g = Rango { f0: f, c0: c, f1: f + azar(3) as u32, c1: c + azar(3) as u32 };
            let antes = todo(&l);
            let v = e.version();
            let r = match azar(12) {
                0..=2 => e.escribir(&mut l, i, vec![(f, c, azar(100).to_string())]),
                3 | 4 => e.escribir(&mut l, i, vec![(f, c, format!("=SUMA(A{}:{}{})+{}{}", azar(6) + 1, crate::letras(azar(5) as u32), azar(8) + 1, crate::letras(azar(6) as u32), azar(8) + 1))]),
                5 => e.borrar(&mut l, i, g),
                6 => e.estilo(&mut l, i, g, &|f, _| vec![Estilizar::Negrita(f % 2 == 0)]),
                7 => e.insertar(&mut l, i, if f % 2 == 0 { Eje2::Filas } else { Eje2::Columnas }, c, if azar(2) == 0 { 1 } else { -1 }),
                8 => {
                    let c = Editor::copiar(&l, i, g, String::new(), azar(2) == 0);
                    e.pegar(&mut l, i, Rango::una(azar(8) as u32, azar(6) as u32), &c, false).map(|_| ())
                }
                9 => e.rellenar(&mut l, i, Rango { f1: f, ..g }, Rango { f1: f + 3, ..g }),
                10 => e.hoja_nueva(&mut l, i).map(|_| ()),
                _ => e.renombrar(&mut l, i, &format!("Hoja {}", azar(1000))),
            };
            match r {
                Ok(()) => {
                    if e.version() != v {
                        estados.push(antes);
                    }
                }
                Err(_) => assert_eq!(antes, todo(&l)),
            }
            if azar(6) == 0 {
                assert_eq!(todo(&guardado(&mut e, &l)), todo(&l));
            }
        }
        let fin = todo(&l);
        assert_eq!(todo(&guardado(&mut e, &l)), fin);
        for x in estados.iter().rev() {
            e.deshacer(&mut l, false).unwrap();
            assert_eq!(&todo(&l), x);
        }
        assert_eq!(todo(&l), inicio);
        assert_eq!(todo(&guardado(&mut e, &l)), inicio);
        while e.deshacer(&mut l, true).is_some() {}
        assert_eq!(todo(&l), fin);
        assert_eq!(todo(&guardado(&mut e, &l)), fin);
    }
}
#[test]
fn comentarios_antiguos_y_modernos() {
    let mut q = crate::nuevo::plantilla("H");
    let rel = |t: &str| format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{t}");
    q.poner("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships><Relationship Id='a' Type='{}' Target='../c.xml'/><Relationship Id='b' Type='{}' Target='../t.xml'/></Relationships>", rel("comments"), rel("threadedComment")).into_bytes());
    q.poner("xl/c.xml", "<comments><authors><author>Ana</author></authors><commentList><comment ref='B2' authorId='0'><text><r><t>Mira</t></r></text></comment><comment ref='C3' authorId='0'><text><t>relleno</t></text></comment></commentList></comments>".into());
    q.poner("xl/t.xml", "<ThreadedComments><threadedComment ref='C3' personId='1'><text>Hola</text></threadedComment><threadedComment ref='C3'><text>Adiós</text></threadedComment></ThreadedComments>".into());
    q.poner("xl/persons/person.xml", "<personList><person id='1' displayName='Eva'/></personList>".into());
    let (l, _) = abrir(&q.escribir().unwrap());
    let v: Vec<(&(u32, u32), &str)> = l.hojas[0].comentarios.iter().map(|c| (c.0, c.1.as_str())).collect();
    assert_eq!(v, [(&(1, 1), "Ana:\nMira"), (&(2, 2), "Eva:\nHola\n\nAdiós")]);
}
#[test]
fn papel_se_guarda_y_deshace() {
    use ooxml::papel::Pagina;
    let (mut l, mut e) = vacio();
    pon(&mut e, &mut l, &[("A1", "x")]);
    let antes = l.hojas[0].impresion.clone();
    for p in [Pagina::Papel(1), Pagina::Girada(true), Pagina::Margenes(2), Pagina::Ajustar(Some((1, 0))), Pagina::Cuadricula(true)] {
        e.pagina(&mut l, 0, p).unwrap();
    }
    let i = abrir(&e.bytes(&l).unwrap()).0.hojas[0].impresion.clone();
    assert_eq!((i.papel.0.round(), i.papel.1.round(), i.ajustar, i.cuadricula), (1191., 842., Some((1, 0)), true));
    assert_eq!(ooxml::papel::margenes([i.margen[2], i.margen[1], i.margen[3], i.margen[0]]), Some(2));
    e.pagina(&mut l, 0, Pagina::Ajustar(None)).unwrap();
    assert_eq!(abrir(&e.bytes(&l).unwrap()).0.hojas[0].impresion.ajustar, None);
    for _ in 0..6 {
        e.deshacer(&mut l, false).unwrap();
    }
    assert_eq!(l.hojas[0].impresion, antes);
}
#[test]
fn encabezado_y_pie() {
    let (mut l, mut e) = vacio();
    pon(&mut e, &mut l, &[("A1", "x")]);
    e.poner_zona(&mut l, 0, false, "Pérez & hijos", false).unwrap();
    e.poner_zona(&mut l, 0, true, "12 uvas", true).unwrap();
    let i = abrir(&e.bytes(&l).unwrap()).0.hojas[0].impresion.clone();
    assert_eq!(i.zona(false), ("Pérez & hijos".into(), false, false));
    assert_eq!(i.zona(true), ("12 uvas".into(), true, false));
    assert!(e.poner_zona(&mut l, 0, true, &"a".repeat(300), true).is_err());
    let raro = crate::Impresion { pie: "&L&\"Arial,Bold\"&12Hola&R&D".into(), ..i };
    assert_eq!(raro.zona(true), ("Hola".into(), false, true));
}
fn columna(l: &Libro, c: &str, n: u32) -> Vec<String> {
    (1..=n).map(|f| ve(l, 0, &format!("{c}{f}"))).collect()
}
#[test]
fn lo_escondido_por_el_filtro_no_se_toca() {
    let hacer = || {
        let (mut l, mut e) = vacio();
        let v = [("A1", "tipo"), ("B1", "n"), ("C1", "doble"), ("A2", "rojo"), ("A3", "azul"), ("A4", "rojo"), ("A5", "verde"), ("B2", "3"), ("B3", "2"), ("B4", "1"), ("B5", "4"), ("C2", "=B2*2"), ("C3", "=B3*2"), ("C4", "=B4*2"), ("C5", "=B5*2"), ("A6", "fin")];
        pon(&mut e, &mut l, &v);
        e.filtrar(&mut l, 0, Some(r("A1:C5"))).unwrap();
        e.filtrar_columna(&mut l, 0, 0, Some(vec!["rojo".into(), "verde".into()])).unwrap();
        (l, e)
    };
    let (mut l, mut e) = hacer();
    e.borrar(&mut l, 0, r("B2:B5")).unwrap();
    assert_eq!(columna(&l, "B", 5), ["n", "", "2", "", ""]);
    e.deshacer(&mut l, false);
    // Copying brings only what is visible, with the formulas adjusted to their new row.
    let c = Editor::copiar(&l, 0, r("A2:C5"), String::new(), false);
    e.pegar(&mut l, 0, r("A10"), &c, false).unwrap();
    assert_eq!((columna(&l, "A", 13)[9..].to_vec(), f(&l, 0, "C11"), ve(&l, 0, "C11")), (vec!["rojo".into(), "rojo".into(), "verde".into(), "".into()], "B11*2".into(), "2".into()));
    e.estilo(&mut l, 0, r("A2:A5"), &|_, _| vec![Estilizar::Negrita(true)]).unwrap();
    let negrita = |l: &Libro, f: u32| l.estilos.fuente(l.estilos.estilo(l.hojas[0].estilo(f, 0))).negrita;
    assert_eq!((negrita(&l, 1), negrita(&l, 2), negrita(&l, 3)), (true, false, true));
    e.ordenar(&mut l, 0, r("A2:C5"), 1, false).unwrap();
    assert_eq!(columna(&l, "B", 5), ["n", "1", "2", "3", "4"]);
    let (mut l, mut e) = hacer();
    e.marcar_guardado();
    e.quitar_filas(&mut l, 0, 1, 4).unwrap();
    assert_eq!(columna(&l, "A", 4), ["tipo", "azul", "fin", ""]);
    e.deshacer(&mut l, false);
    assert_eq!(columna(&l, "A", 6), ["tipo", "rojo", "azul", "rojo", "verde", "fin"]);
    assert!(!e.cambiado());
    e.rellenar(&mut l, 0, r("B2"), r("B2:B5")).unwrap();
    assert_eq!(columna(&l, "B", 5), ["n", "3", "2", "3", "3"]);
}
#[test]
fn hoja_nombrada_con_entidades_o_minusculas() {
    let mut l0 = vacio();
    l0.1.renombrar(&mut l0.0, 0, "Año").unwrap();
    let i = l0.1.hoja_nueva(&mut l0.0, 0).unwrap();
    pon(&mut l0.1, &mut l0.0, &[("A5", "50")]);
    l0.1.escribir(&mut l0.0, i, vec![(0, 0, "=Año!A5".into())]).unwrap();
    let b = l0.1.bytes(&l0.0).unwrap();
    for otro in ["A&#241;o!A5", "año!A5"] {
        let mut q = Paquete::de_bytes(b.clone()).unwrap();
        let p = q.nombres().find(|n| n.contains("sheet2")).unwrap().to_string();
        let s = String::from_utf8(q.parte(&p).unwrap()).unwrap();
        assert!(s.contains("Año!A5"), "{s}");
        q.poner(&p, s.replace("Año!A5", otro).into_bytes());
        let (mut l, mut e) = abrir(&q.escribir().unwrap());
        e.insertar(&mut l, 0, Eje2::Filas, 0, 1).unwrap();
        assert_eq!((f(&l, i, "A1").to_lowercase(), ve(&l, i, "A1")), ("año!a6".into(), "50".into()), "{otro}");
    }
}
#[test]
fn mover_celdas_lleva_nombres_y_reglas() {
    let mut q = crate::nuevo::plantilla("H");
    let p = q.nombres().find(|n| n.ends_with("workbook.xml")).unwrap().to_string();
    let s = String::from_utf8(q.parte(&p).unwrap()).unwrap();
    q.poner(&p, s.replace("</sheets>", "</sheets><definedNames><definedName name=\"Total\">H!$A$3</definedName></definedNames>").into_bytes());
    let h = q.nombres().find(|n| n.contains("sheet1.xml") && !n.contains("rels")).unwrap().to_string();
    let s = String::from_utf8(q.parte(&h).unwrap()).unwrap();
    let cf = "<conditionalFormatting sqref=\"C1:C5\"><cfRule type=\"expression\" priority=\"1\"><formula>$A$3&gt;1</formula></cfRule></conditionalFormatting>";
    let s = if s.contains("<pageMargins") { s.replace("<pageMargins", &format!("{cf}<pageMargins")) } else { s.replace("</worksheet>", &format!("{cf}</worksheet>")) };
    q.poner(&h, s.into_bytes());
    let (mut l, mut e) = abrir(&q.escribir().unwrap());
    pon(&mut e, &mut l, &[("A3", "30"), ("B1", "=Total*2"), ("B2", "=A3+1")]);
    assert_eq!(ve(&l, 0, "B1"), "60");
    let c = Editor::copiar(&l, 0, r("A3"), String::new(), true);
    e.pegar(&mut l, 0, r("A10"), &c, false).unwrap();
    assert_eq!((ve(&l, 0, "B1"), ve(&l, 0, "B2"), l.nombres[0].formula.as_str()), ("60".into(), "31".into(), "H!$A$10"));
    pon(&mut e, &mut l, &[("A10", "5")]);
    assert_eq!(ve(&l, 0, "B1"), "10");
    let x = String::from_utf8(Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap().parte(&h).unwrap()).unwrap();
    assert!(x.contains("<formula>$A$10&gt;1"), "{x}");
    e.deshacer(&mut l, false);
    e.deshacer(&mut l, false);
    assert_eq!((ve(&l, 0, "A3"), l.nombres[0].formula.as_str()), ("30".into(), "H!$A$3"));
}
#[test]
fn matriz_dinamica_conserva_su_marca() {
    let mut q = crate::nuevo::plantilla("H");
    let h = q.nombres().find(|n| n.contains("sheet1.xml") && !n.contains("rels")).unwrap().to_string();
    q.poner(&h, b"<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"C1\" cm=\"1\"><f t=\"array\" ref=\"C1:C2\">_xlfn.UNIQUE(A1:A2)</f><v>1</v></c></row><row r=\"2\"><c r=\"A2\"><v>2</v></c><c r=\"C2\"><v>2</v></c></row></sheetData></worksheet>".to_vec());
    let (mut l, mut e) = abrir(&q.escribir().unwrap());
    pon(&mut e, &mut l, &[("A2", "7")]);
    let x = String::from_utf8(Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap().parte(&h).unwrap()).unwrap();
    assert!(x.contains("cm=\"1\"") && x.contains("t=\"array\" ref=\"C1:C2\""), "{x}");
}
#[test]
fn busquedas_con_indices_al_dia() {
    let (mut l, mut e) = vacio();
    pon(&mut e, &mut l, &[("A1", "3"), ("A2", "pera"), ("A3", "=A1*3"), ("A4", "Pera"), ("A5", "7")]);
    pon(&mut e, &mut l, &[("B1", "=COINCIDIR(9;A1:A5;0)"), ("B2", "=CONTAR.SI(A1:A5;\"pera\")"), ("B3", "=SUMAR.SI(A1:A5;9;A1:A5)"), ("B4", "=BUSCARV(7;A1:A5;1;FALSO)"), ("B5", "=COINCIDIR(5;A1:A5)")]);
    let v = |l: &Libro| ["B1", "B2", "B3", "B4", "B5"].map(|c| ve(l, 0, c));
    assert_eq!(v(&l), ["3", "2", "9", "7", "1"]);
    // Changes a cell that is both data and a formula of the table: everything is recalculated with it.
    pon(&mut e, &mut l, &[("A1", "4")]);
    assert_eq!(v(&l), ["#N/D", "2", "0", "7", "1"]);
    pon(&mut e, &mut l, &[("A2", "12")]);
    assert_eq!(v(&l), ["#N/D", "1", "0", "7", "1"]);
    e.deshacer(&mut l, false);
    e.deshacer(&mut l, false);
    assert_eq!(v(&l), ["3", "2", "9", "7", "1"]);
}
#[test]
fn formulas_matriciales_al_dia() {
    let mut p = crate::nuevo::plantilla("Hoja1");
    let n = p.nombres().find(|n| n.contains("worksheets/")).unwrap().to_string();
    let x = String::from_utf8(p.parte(&n).unwrap()).unwrap();
    let datos = "<sheetData>\
        <row r='1'><c r='A1'><v>3</v></c><c r='B1'><f t='array' ref='B1:B3'>A1:A3*2</f><v>6</v></c><c r='C1'><f t='array' ref='C1'>SUM(A1:A3*A1:A3)</f><v>14</v></c>\
        <c r='D1' cm='1'><f t='array' ref='D1:D3'>_xlfn._xlws.SORT(A1:A3)</f><v>1</v></c></row>\
        <row r='2'><c r='A2'><v>1</v></c><c r='B2'><v>2</v></c><c r='D2'><v>2</v></c></row>\
        <row r='3'><c r='A3'><v>2</v></c><c r='B3'><v>4</v></c><c r='D3'><v>3</v></c><c r='E3'><f>SUM(B1:B3)</f><v>12</v></c></row></sheetData>";
    let x = x.replacen("<sheetData/>", datos, 1);
    p.poner(&n, x.into_bytes());
    let (mut l, mut e) = abrir(&p.escribir().unwrap());
    let v = |l: &Libro| ["B1", "B2", "B3", "C1", "D1", "D2", "D3", "E3"].map(|c| ve(l, 0, c)).join(" ");
    assert_eq!(v(&l), "6 2 4 14 1 2 3 12");
    pon(&mut e, &mut l, &[("A2", "10")]);
    assert_eq!(v(&l), "6 20 4 113 2 3 10 30");
    assert!(e.escribir(&mut l, 0, vec![(2, 1, "1".into())]).is_err());
    e.deshacer(&mut l, false);
    assert_eq!(v(&l), "6 2 4 14 1 2 3 12");
}

#[test]
fn primera_edicion_con_grafo_preparado() {
    let (mut l, mut e) = vacio();
    let n = 6_000u32;
    let v: Vec<(u32, u32, String)> = (0..n).flat_map(|i| [(i, 0, format!("{i}")), (i, 1, format!("=A{}*2", i + 1))]).collect();
    e.escribir(&mut l, 0, v).unwrap();
    let b = e.bytes(&l).unwrap();
    let (mut l, mut e) = abrir(&b);
    e.recibir_grafo(crate::recalculo::preparar(&l));
    pon(&mut e, &mut l, &[("A10", "100")]);
    assert_eq!((ve(&l, 0, "B10"), ve(&l, 0, "B11")), ("200".into(), "20".into()));
    // A graph made from a workbook that changed since is not used.
    let (mut l, mut e) = abrir(&b);
    let pendiente = crate::recalculo::preparar(&l);
    pon(&mut e, &mut l, &[("A1", "7")]);
    e.recibir_grafo(pendiente);
    pon(&mut e, &mut l, &[("A2", "8"), ("B3", "=A1+A2")]);
    pon(&mut e, &mut l, &[("A1", "1")]);
    assert_eq!((ve(&l, 0, "B1"), ve(&l, 0, "B2"), ve(&l, 0, "B3")), ("2".into(), "16".into(), "9".into()));
}

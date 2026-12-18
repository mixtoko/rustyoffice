//! Round trips through ODS of the RustyCalc tools of wave 5: split window and cell styles.
use super::pruebas::libro;
use super::{a_xlsx, de_xlsx};
use hoja::edicion::Editor;

fn edited(f: impl FnOnce(&mut Editor, &mut hoja::Libro)) -> Vec<u8> {
    let b = hoja::nuevo::plantilla("Hoja1").escribir().unwrap();
    let mut l = libro(&b);
    let mut e = Editor::nuevo(b, false).unwrap();
    f(&mut e, &mut l);
    e.bytes(&l).unwrap()
}

#[test]
fn split_window_through_ods() {
    let x = edited(|e, l| e.split(l, 0, (90., 150.)).unwrap());
    let o = de_xlsx(&x).unwrap();
    let s = String::from_utf8(ooxml::Paquete::de_bytes(o.bytes.clone()).unwrap().parte("settings.xml").unwrap()).unwrap();
    assert!(s.contains("<config:config-item config:name=\"HorizontalSplitMode\" config:type=\"short\">1<"), "{s}");
    assert!(s.contains("<config:config-item config:name=\"VerticalSplitPosition\" config:type=\"int\">90<"), "{s}");
    let back = libro(&a_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!((back.hojas[0].division, back.hojas[0].fijas), ((90., 150.), (0, 0)));
}

#[test]
fn cell_styles_through_ods() {
    let x = edited(|e, l| {
        let r = hoja::Rango::leer("B2:B3").unwrap();
        e.apply_cell_style(l, 0, r, "Good").unwrap();
        e.apply_cell_style(l, 0, hoja::Rango::leer("C5").unwrap(), "Heading 1").unwrap();
        e.estilo(l, 0, hoja::Rango::leer("D1").unwrap(), &|_, _| vec![hoja::Estilizar::Cursiva(true)]).unwrap();
        e.new_cell_style(l, 0, hoja::Rango::leer("D1").unwrap(), "My style").unwrap();
        // Unused, but it must not be lost.
        e.apply_cell_style(l, 0, hoja::Rango::leer("E1").unwrap(), "Bad").unwrap();
        e.apply_cell_style(l, 0, hoja::Rango::leer("E1").unwrap(), "Normal").unwrap();
    });
    let o = de_xlsx(&x).unwrap();
    let s = String::from_utf8(ooxml::Paquete::de_bytes(o.bytes.clone()).unwrap().parte("styles.xml").unwrap()).unwrap();
    assert!(s.contains("style:name=\"Heading_20_1\" style:display-name=\"Heading 1\" style:family=\"table-cell\""), "{s}");
    assert!(s.contains("style:name=\"My_20_style\""), "{s}");
    let c = String::from_utf8(ooxml::Paquete::de_bytes(o.bytes.clone()).unwrap().parte("content.xml").unwrap()).unwrap();
    assert!(c.contains("style:parent-style-name=\"Good\""), "{c}");
    let back = libro(&a_xlsx(&o.bytes).unwrap().bytes);
    let named = |f: u32, c: u32| back.estilos.named_style(back.hojas[0].estilo(f, c)).map(|s| s.name.clone());
    assert_eq!(named(1, 1).as_deref(), Some("Good"));
    assert_eq!(named(4, 2).as_deref(), Some("Heading 1"));
    assert_eq!(named(0, 3).as_deref(), Some("My style"));
    assert_eq!(back.estilos.estilo(back.hojas[0].estilo(2, 1)).relleno, Some(0xC6EFCE));
    let names: Vec<_> = back.estilos.cell_styles.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"Bad") && names.contains(&"Normal"), "{names:?}");
    assert_eq!(back.estilos.cell_styles.iter().find(|s| s.name == "Good").unwrap().builtin, Some(26));
}

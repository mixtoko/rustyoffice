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

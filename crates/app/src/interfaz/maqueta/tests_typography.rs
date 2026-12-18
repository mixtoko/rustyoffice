//! Drop caps, line numbering, hyphenation, more fields and the thesaurus, from the interface.
use super::super::pruebas::Banco;
use super::dialogo::Valor;
use super::*;

fn bench(text: &str) -> Banco {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    for c in text.chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    b.pintar();
    b
}
fn vw(b: &mut Banco) -> &mut VistaWord {
    match b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) {
        Some(Vista::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn set(b: &mut Banco, i: usize, v: &str) {
    if let Some((_, Valor::Texto(c))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(i) {
        *c = Campo::nuevo(v);
    }
}
fn accept(b: &mut Banco) {
    b.app.orden_maq(Am::Aceptar);
    b.pintar();
    let e = b.app.maq.dialogo.as_ref().and_then(|d| d.error.clone());
    assert!(b.app.maq.dialogo.is_none(), "{e:?}");
}
fn texts(b: &mut Banco) -> Vec<String> {
    let mut v = vec![];
    for s in &vw(b).editor().unwrap().doc.secciones {
        documento::parrafos(&s.bloques, &mut |p| v.push(p.texto()));
    }
    v
}

#[test]
fn drop_cap_from_the_dialog() {
    let mut b = bench("Erase una vez");
    assert!(b.app.insertar_folio().iter().any(|o| o.orden == Some(Accion::Maq(Am::DropCap))));
    b.app.orden_maq(Am::DropCap);
    assert!(b.app.maq.dialogo.is_some());
    b.pintar();
    set(&mut b, 1, "2");
    accept(&mut b);
    assert_eq!(texts(&mut b), ["E", "rase una vez"]);
    // The dialog shows what there is, and takes it away.
    b.app.orden_maq(Am::DropCap);
    assert_eq!(b.app.maq.dialogo.as_ref().unwrap().texto(1), "2");
    if let Some((_, Valor::Si(x))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(0) {
        *x = false;
    }
    accept(&mut b);
    assert_eq!(texts(&mut b), ["Erase una vez"]);
    // Out of range: the dialog stays with the reason.
    b.app.orden_maq(Am::DropCap);
    set(&mut b, 1, "40");
    b.app.orden_maq(Am::Aceptar);
    assert!(b.app.maq.dialogo.as_ref().is_some_and(|d| d.error.is_some()));
}

#[test]
fn line_numbering_and_hyphenation_from_tools() {
    let mut b = bench("Hola");
    let mark = |si: bool, s: &str| format!("{}{s}", if si { "✓ " } else { "" });
    let tools = b.app.typography_tools(&mark);
    assert!(tools.iter().any(|o| o.orden == Some(Accion::Maq(Am::Hyphenation))));
    b.app.orden_maq(Am::Hyphenation);
    b.pintar();
    assert!(vw(&mut b).documento().unwrap().hyphenation);
    b.app.orden_maq(Am::LineNumbering);
    set(&mut b, 1, "5");
    accept(&mut b);
    let l = vw(&mut b).seccion().unwrap().line_numbers.unwrap();
    assert_eq!(l.count_by, 5);
    let tools = b.app.typography_tools(&mark);
    assert!(tools.iter().any(|o| o.orden == Some(Accion::Maq(Am::ParagraphLineNumbers))));
    b.app.orden_maq(Am::ParagraphLineNumbers);
    b.app.orden_maq(Am::ParagraphHyphenation);
    let v = vw(&mut b);
    let s = v.seleccion_actual().unwrap();
    let p = v.editor().unwrap().parrafo(s.1.p).unwrap().prop.clone();
    assert!(p.no_line_numbers && p.no_hyphenation);
}

#[test]
fn more_fields_from_insert() {
    let mut b = bench("Archivo: ");
    b.app.hacer_folio(super::super::folio::Mas::Campo(3 + 4));
    b.pintar();
    let v = vw(&mut b);
    let s = v.seleccion_actual().unwrap();
    let p = v.editor().unwrap().parrafo(s.1.p).unwrap();
    assert!(p.trozos.iter().any(|t| matches!(&t.cont, documento::Cont::Field(f) if matches!(f.kind, documento::fields::LiveField::FileName { .. }))));
}

#[test]
fn thesaurus_replaces_the_word() {
    let dir = std::env::temp_dir().join(format!("oficina-thesaurus-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (idx, dat) = ::ortografia::thesaurus::write_files(&dir, "th_xx", &[("casa", &[("(sust.)", &["hogar", "vivienda"])])]).unwrap();
    for lang in ["es-ES", "es", &::ortografia::hyphen::default_language()] {
        ::ortografia::thesaurus::install(lang, ::ortografia::thesaurus::Thesaurus::open(&idx, &dat).unwrap());
    }
    let mut b = bench("Mi Casa");
    b.app.tecla(Tecla::F7, Mods { ctrl: true, ..Default::default() }, None);
    let note = b.app.pestanas.get(b.app.actual).and_then(|p| p.nota.clone());
    let d = b.app.maq.dialogo.as_ref().unwrap_or_else(|| panic!("{note:?}"));
    assert!(matches!(&d.campos[1].1, Valor::Elige(0, v) if v == &["Hogar", "Vivienda"]), "{:?}", d.texto(0));
    if let Some((_, Valor::Elige(x, _))) = b.app.maq.dialogo.as_mut().unwrap().campos.get_mut(1) {
        *x = 1;
    }
    accept(&mut b);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(texts(&mut b), ["Mi Vivienda"]);
}

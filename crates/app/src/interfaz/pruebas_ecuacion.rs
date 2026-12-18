use super::pruebas::Banco;
use super::*;

fn ecuaciones(b: &mut Banco) -> Vec<String> {
    let bytes = b.app.pestanas[b.app.actual].bytes().unwrap();
    let p = std::env::temp_dir().join(format!("oficina-ec-{}-{:p}.docx", std::process::id(), &bytes));
    std::fs::write(&p, bytes).unwrap();
    let d = documento::Documento::abrir(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    let mut v = vec![];
    for s in &d.secciones {
        documento::parrafos(&s.bloques, &mut |p| {
            for t in &p.trozos {
                if let documento::Cont::Ecuacion(e) = &t.cont {
                    v.push(documento::ecuaciones::sintaxis::escribir(&e.raiz));
                }
            }
        });
    }
    v
}

#[test]
fn insertar_cambiar_y_deshacer_una_ecuacion() {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    for c in "Sea ".chars() {
        b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
    }
    // Insert: palette fraction, then text in its numerator.
    b.app.hacer(Accion::Ecuacion);
    assert!(b.app.ecuacion.is_some());
    b.app.hacer(Accion::TrozoEcuacion(0));
    b.app.tecla(Tecla::Letra('x'), Mods::default(), Some("x"));
    b.pintar();
    b.app.tecla(Tecla::Intro, Mods::default(), None);
    assert!(b.app.ecuacion.is_none());
    assert_eq!(ecuaciones(&mut b), vec!["x over {}"]);
    // Select it and change it: what the panel shows is its syntax.
    b.app.tecla(Tecla::Izq, Mods { mayus: true, ..Mods::default() }, None);
    b.app.hacer(Accion::Ecuacion);
    assert_eq!(b.app.ecuacion.as_ref().unwrap().campo.texto, "x over {}");
    b.app.pegar("sqrt{2}");
    b.app.hacer(Accion::CerrarEcuacion(true));
    assert_eq!(ecuaciones(&mut b), vec!["sqrt{2}"]);
    // Cancel leaves it, undo brings back the first one.
    b.app.hacer(Accion::Ecuacion);
    b.app.tecla(Tecla::Esc, Mods::default(), None);
    assert!(b.app.ecuacion.is_none());
    b.app.hacer(Accion::Deshacer);
    assert_eq!(ecuaciones(&mut b), vec!["x over {}"]);
}

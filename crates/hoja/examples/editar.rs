//! Edita copias de libros y las guarda: editar SALIDA ARCHIVOS...
//! Solo enseña recuentos, nunca el contenido.
use hoja::edicion::{Editor, Eje2};
use hoja::{Estilizar, Libro, Rango};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for (n, p) in a[1..].iter().enumerate() {
        let b = std::fs::read(p).unwrap();
        let t = std::time::Instant::now();
        let mut l = match Libro::abrir(p.as_ref(), &mut |_| {}) {
            Ok(l) => l,
            Err(e) => {
                println!("{n}: no abre: {e}");
                continue;
            }
        };
        let abre = t.elapsed();
        let mut e = Editor::nuevo(b, p.ends_with(".csv")).unwrap();
        let mut pasa = |que: &str, l: &mut Libro, e: &mut Editor, r: Result<(), String>| {
            let t = std::time::Instant::now();
            match r.and_then(|_| e.bytes(l)) {
                Ok(b) => {
                    let s = format!("{}/{n}-{que}.xlsx", a[0]);
                    std::fs::write(s, &b).unwrap();
                    println!("{n} {que}: bien, guardar {:?}", t.elapsed());
                }
                Err(x) => println!("{n} {que}: NO: {x}"),
            }
            while e.deshacer(l, false).is_some() {}
        };
        println!("{n}: abrir {abre:?}, {} hojas, {} celdas", l.hojas.len(), l.hojas.iter().map(|h| h.num_celdas()).sum::<usize>());
        let (f, c) = l.hojas[l.activa].usadas;
        let i = l.activa;
        let t = std::time::Instant::now();
        let r = e.escribir(&mut l, i, vec![(f + 1, 0, "1234,5".into()), (f + 2, 0, "=SUMA(A1:A5)".into())]);
        println!("{n}: escribir {:?}", t.elapsed());
        pasa("escribe", &mut l, &mut e, r);
        let r = e.estilo(&mut l, i, Rango { f0: 0, c0: 0, f1: 3, c1: 3 }, &|_, _| vec![Estilizar::Negrita(true), Estilizar::Relleno(Some(0xFFFF00))]);
        pasa("estilo", &mut l, &mut e, r);
        let r = e.insertar(&mut l, i, Eje2::Filas, 2, 2);
        pasa("fila", &mut l, &mut e, r);
        let r = e.insertar(&mut l, i, Eje2::Filas, f / 2, -1);
        pasa("quita", &mut l, &mut e, r);
        let r = e.insertar(&mut l, i, Eje2::Columnas, c / 2, 1);
        pasa("columna", &mut l, &mut e, r);
        let r = e.renombrar(&mut l, i, "Otro nombre");
        pasa("nombre", &mut l, &mut e, r);
        let r = e.hoja_nueva(&mut l, i).map(|_| ());
        pasa("hoja", &mut l, &mut e, r);
    }
}

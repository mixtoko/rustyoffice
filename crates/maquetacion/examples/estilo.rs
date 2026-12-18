//! Changes the size of the most used paragraph style and times what the editor does: the
//! visible pages first (a glimpse from the nearest milestone) and then the whole document.
use documento::edicion::Editor;
use std::time::Instant;

fn main() {
    for f in std::env::args_os().skip(1) {
        let Ok(mut e) = std::fs::read(&f).map_err(|e| e.to_string()).and_then(Editor::nuevo) else {
            println!("no editable");
            continue;
        };
        let mut fu = dibujo::Fuentes::default();
        let t = Instant::now();
        let (p, h) = maquetacion::maquetar_editable(&e.doc, &mut fu);
        let antes = t.elapsed().as_secs_f32() * 1000.;
        let Some(x) = e.lista_estilos().into_iter().filter(|x| !x.caracter).max_by_key(|x| x.usos) else { continue };
        let mut d = x.datos.clone();
        d.tam += 2.;
        let s = e.inicio();
        let t = Instant::now();
        e.modificar_estilo((s, s), &x.id, &d).unwrap();
        e.tomar_cambio();
        let cambio = t.elapsed().as_secs_f32() * 1000.;
        let mitad = p.len() / 2;
        let t = Instant::now();
        let v = maquetacion::vistazo(&e.doc, &mut fu, mitad, 3, &h).map_or(0, |x| x.1.len());
        let vista = t.elapsed().as_secs_f32() * 1000.;
        let t = Instant::now();
        let (q, _) = maquetacion::maquetar_editable(&e.doc, &mut fu);
        let todo = t.elapsed().as_secs_f32() * 1000.;
        println!("{} páginas ({antes:.0} ms); estilo con {} usos: cambio {cambio:.1} ms, {v} páginas visibles {vista:.1} ms, todo en segundo plano {todo:.0} ms -> {} páginas", p.len(), x.usos, q.len());
    }
}

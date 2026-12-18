//! Edits copies of workbooks and saves them: editar OUTPUT FILES...
//! Shows only counts, never the content.
use spreadsheet::edit::{Editor, Axis2};
use spreadsheet::{Restyle, Workbook, Range};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for (n, p) in a[1..].iter().enumerate() {
        let b = std::fs::read(p).unwrap();
        let t = std::time::Instant::now();
        let mut l = match Workbook::open(p.as_ref(), &mut |_| {}) {
            Ok(l) => l,
            Err(e) => {
                println!("{n}: no abre: {e}");
                continue;
            }
        };
        let opener = t.elapsed();
        let mut e = Editor::new(b, p.ends_with(".csv")).unwrap();
        let passes = |what: &str, l: &mut Workbook, e: &mut Editor, r: Result<(), String>| {
            let t = std::time::Instant::now();
            match r.and_then(|_| e.bytes(l)) {
                Ok(b) => {
                    let s = format!("{}/{n}-{what}.xlsx", a[0]);
                    std::fs::write(s, &b).unwrap();
                    println!("{n} {what}: bien, guardar {:?}", t.elapsed());
                }
                Err(x) => println!("{n} {what}: NO: {x}"),
            }
            while e.undo(l, false).is_some() {}
        };
        println!("{n}: abrir {opener:?}, {} hojas, {} celdas", l.sheets.len(), l.sheets.iter().map(|h| h.num_cells()).sum::<usize>());
        let (f, c) = l.sheets[l.active].used;
        let i = l.active;
        let t = std::time::Instant::now();
        let r = e.write(&mut l, i, vec![(f + 1, 0, "1234,5".into()), (f + 2, 0, "=SUMA(A1:A5)".into())]);
        println!("{n}: escribir {:?}", t.elapsed());
        passes("escribe", &mut l, &mut e, r);
        let r = e.style(&mut l, i, Range { f0: 0, c0: 0, f1: 3, c1: 3 }, &|_, _| vec![Restyle::Bold(true), Restyle::Fill(Some(0xFFFF00))]);
        passes("estilo", &mut l, &mut e, r);
        let r = e.insert(&mut l, i, Axis2::Rows, 2, 2);
        passes("fila", &mut l, &mut e, r);
        let r = e.insert(&mut l, i, Axis2::Rows, f / 2, -1);
        passes("quita", &mut l, &mut e, r);
        let r = e.insert(&mut l, i, Axis2::Columns, c / 2, 1);
        passes("columna", &mut l, &mut e, r);
        let r = e.rename(&mut l, i, "Otro nombre");
        passes("nombre", &mut l, &mut e, r);
        let r = e.add_sheet(&mut l, i).map(|_| ());
        passes("hoja", &mut l, &mut e, r);
    }
}

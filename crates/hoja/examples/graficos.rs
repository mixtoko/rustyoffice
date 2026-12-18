//! Creates a workbook with one chart of each kind: graficos OUTPUT.xlsx
use hoja::{edicion::Editor, Libro, Rango};
fn main() {
    let mut q = hoja::nuevo::plantilla("Datos");
    let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::de_paquete(q).unwrap();
    let t = "Mes;Luz;Agua;Gas\nEnero;42;18;60\nFebrero;39;17;55\nMarzo;35;19;40\nAbril;30;22;22\nMayo;28;25;12\nJunio;33;30;8";
    e.escribir(&mut l, 0, t.lines().enumerate().flat_map(|(f, s)| s.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    for tipo in 0..6 {
        let r = if tipo == 5 { Rango { f0: 0, c0: 1, f1: 6, c1: 2 } } else { Rango { f0: 0, c0: 0, f1: 6, c1: 3 } };
        let i = e.insertar_grafico(&mut l, 0, r, tipo).unwrap();
        e.mover_objeto(&mut l, 0, i, [300. + (i % 2) as f64 * 440., 10. + (i / 2) as f64 * 260., 420., 250.]).unwrap();
    }
    std::fs::write(std::env::args().nth(1).unwrap(), e.bytes(&l).unwrap()).unwrap();
}

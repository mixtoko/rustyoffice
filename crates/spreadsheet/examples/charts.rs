//! Creates a workbook with one chart of each kind: graficos OUTPUT.xlsx
use spreadsheet::{edit::Editor, Workbook, Range};
fn main() {
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let t = "Mes;Luz;Agua;Gas\nEnero;42;18;60\nFebrero;39;17;55\nMarzo;35;19;40\nAbril;30;22;22\nMayo;28;25;12\nJunio;33;30;8";
    e.write(&mut l, 0, t.lines().enumerate().flat_map(|(f, s)| s.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    for kind in 0..6 {
        let r = if kind == 5 { Range { f0: 0, c0: 1, f1: 6, c1: 2 } } else { Range { f0: 0, c0: 0, f1: 6, c1: 3 } };
        let i = e.insert_chart(&mut l, 0, r, kind).unwrap();
        e.move_object(&mut l, 0, i, [300. + (i % 2) as f64 * 440., 10. + (i / 2) as f64 * 260., 420., 250.]).unwrap();
    }
    std::fs::write(std::env::args().nth(1).unwrap(), e.bytes(&l).unwrap()).unwrap();
}

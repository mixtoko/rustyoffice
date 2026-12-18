//! In memory: puts a chart on the first sheet, moves and removes what is there, and opens it again. Writes nothing.
use spreadsheet::{edit::Editor, Workbook, Range};
fn main() {
    for (n, p) in std::env::args().skip(1).enumerate() {
        let r = (|| -> Result<String, String> {
            let b = std::fs::read(p).map_err(|e| e.to_string())?;
            let open = |b: Vec<u8>| -> Result<(Workbook, ooxml::Package), String> {
                let mut q = ooxml::Package::from_bytes(b).map_err(|e| e.to_string())?;
                Ok((Workbook::from_package(&mut q, &mut |_| {}).map_err(|e| e.to_string())?, q))
            };
            let (mut l, q) = open(b)?;
            let mut e = Editor::from_package(q).map_err(|e| e.to_string())?;
            let (h, before) = (l.sheets[0].clone(), l.sheets[0].objects.len());
            let r = Range { f0: 0, c0: 0, f1: h.used.0.clamp(2, 40) - 1, c1: h.used.1.clamp(2, 8) - 1 };
            let placed = e.insert_chart(&mut l, 0, r, n % 5);
            let mut moved = 0;
            for k in 0..l.sheets[0].objects.len() {
                moved += e.move_object(&mut l, 0, k, [50., 60., 200., 150.]).is_ok() as usize;
            }
            let (m, _) = open(e.bytes(&l)?)?;
            let ok = m.sheets[0].objects.len() == l.sheets[0].objects.len();
            while !l.sheets[0].objects.is_empty() && e.remove_object(&mut l, 0, 0).is_ok() {}
            let (m, _) = open(e.bytes(&l)?)?;
            Ok(format!("{before} objetos, gráfico {}, {moved} movidos, relectura {ok}, quedan {}", placed.map_or_else(|e| e, |_| "sí".into()), m.sheets[0].objects.len()))
        })();
        println!("#{} {}", n + 1, r.unwrap_or_else(|e| format!("ERROR {e}")));
    }
}

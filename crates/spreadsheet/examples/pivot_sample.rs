//! Adds the pivot table to the sample workbook written by `tools/samples.py`,
//! with RustyCalc's own engine: revenue by product (rows) and region (columns), from the
//! "Orders" sheet into the "Pivot" sheet.
//! Usage: `cargo run --example pivot_sample -p spreadsheet -- budget.xlsx`
use spreadsheet::pivot::{Data, Definition, Function};
use spreadsheet::edit::Editor;
use spreadsheet::{Target, Workbook, Range};

fn main() {
    let path = std::env::args().nth(1).expect("usage: muestra_dinamica FILE.xlsx");
    let bytes = std::fs::read(&path).expect("read the workbook");
    let mut l = Workbook::open(path.as_ref(), &mut |_| {}).expect("open the workbook");
    let mut e = Editor::new(bytes, false).expect("editor");
    let requested = l.sheet_index("Orders").expect("an Orders sheet");
    let target = l.sheet_index("Pivot").expect("a Pivot sheet");
    // `used` counts rows and columns: the last ones are one less.
    let (f1, c1) = l.sheets[requested].used;
    let mut d = Definition::fresh(requested, Range { f0: 0, c0: 0, f1: f1.saturating_sub(1), c1: c1.saturating_sub(1) });
    // Columns of Orders: Date, Region, Product, Channel, Units, Revenue.
    d.rows = vec![2];
    d.columns = vec![1];
    d.values = vec![Data::new(5, Function::Sum)];
    e.create_pivot(&mut l, &d, Target::Cell(target, 2, 0)).expect("create the pivot table");
    let b = e.bytes(&l).expect("save");
    std::fs::write(&path, in_english(&b)).expect("write the workbook");
}

/// The engine writes the pivot table's labels in Spanish for now. This is an English sample, so
/// they are renamed in the saved parts, as anyone can rename a pivot table's labels in Excel.
fn in_english(b: &[u8]) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).expect("zip");
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for i in 0..z.len() {
        let mut f = z.by_index(i).expect("part");
        let name = f.name().expect("part name").to_string();
        let mut d = Vec::new();
        f.read_to_end(&mut d).expect("read part");
        if name.ends_with(".xml") {
            let t = String::from_utf8(d).expect("utf-8");
            d = t.replace(">Suma de ", ">Sum of ").replace("\"Suma de ", "\"Sum of ").replace("Total general", "Grand Total").into_bytes();
        }
        out.start_file(name, op).expect("part");
        out.write_all(&d).expect("write part");
    }
    out.finish().expect("zip").into_inner()
}

//! Measures the recalculation of 100,000 mixed formulas over 10,000 rows of data.
//! `cargo run --release -p spreadsheet --example performance`
use spreadsheet::edit::Editor;
use spreadsheet::Workbook;
use std::time::Instant;

const ROWS: u32 = 10_000;
/// Ten columns of formulas, from F to O.
const FORMULAS: [&str; 10] = [
    "A{i}*2+D{i}",
    "IF(A{i}&gt;50,\"alto\",\"bajo\")",
    "ROUND(A{i}/3,2)+SUM(A{i}:D{i})",
    "VLOOKUP(B{i},$B$1:$D$10000,3,FALSE)",
    "MATCH(A{i},$A$1:$A$10000,0)",
    "COUNTIF($B$1:$B$10000,B{i})",
    "LEFT(B{i},3)&amp;\"-\"&amp;LEN(B{i})",
    "YEAR(C{i})+MONTH(C{i})",
    "IFERROR(INDEX($D$1:$D$10000,MATCH(B{i},$B$1:$B$10000,0)),0)",
    "SUMIF($B$1:$B$10000,B{i},$A$1:$A$10000)",
];

fn workbook() -> Vec<u8> {
    let mut q = spreadsheet::blank::template("Datos");
    let mut x = String::from("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    for i in 1..=ROWS {
        x.push_str(&format!("<row r=\"{i}\"><c r=\"A{i}\"><v>{}</v></c><c r=\"B{i}\" t=\"inlineStr\"><is><t>art{}</t></is></c><c r=\"C{i}\"><v>{}</v></c><c r=\"D{i}\"><v>{}</v></c>", (i * 37) % 101, i % 997, 45000 + i % 700, i as f64 / 7.));
        for (k, f) in FORMULAS.iter().enumerate() {
            let col = (b'F' + k as u8) as char;
            x.push_str(&format!("<c r=\"{col}{i}\"><f>{}</f><v>0</v></c>", f.replace("{i}", &i.to_string())));
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData></worksheet>");
    q.set("xl/worksheets/sheet1.xml", x.into_bytes());
    q.write().unwrap()
}

fn main() {
    let b = workbook();
    // `performance FILE.xlsx` also saves the workbook, to measure the application with it.
    if let Some(r) = std::env::args().nth(1) {
        std::fs::write(&r, &b).unwrap();
    }
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let every: Vec<_> = (0..ROWS).flat_map(|f| (5..15).map(move |c| (0, f, c))).collect();
    // Once to warm up; then the real run.
    spreadsheet::recalc::complete(&mut l, &every);
    let t = Instant::now();
    spreadsheet::recalc::complete(&mut l, &every);
    let total = t.elapsed();
    let sin = every.iter().filter(|p| l.visible(&l.sheets[0], p.1, p.2).starts_with('=')).count();
    println!("recalcular {} fórmulas: {:?} ({sin} sin resultado)", every.len(), total);
    for k in 0..FORMULAS.len() {
        let single: Vec<_> = (0..ROWS).map(|f| (0, f, 5 + k as u32)).collect();
        let t = Instant::now();
        spreadsheet::recalc::complete(&mut l, &single);
        println!("  {:<60} {:?}", FORMULAS[k].replace("&gt;", ">").replace("&amp;", "&"), t.elapsed());
    }
    // What the person typing notices: changing a value that many formulas depend on.
    let mut e = Editor::new(b, false).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "1".into())]).unwrap();
    let t = Instant::now();
    e.write(&mut l, 0, vec![(1, 1, "art5".into())]).unwrap();
    println!("escribir un dato con dependientes: {:?}", t.elapsed());
}

//! Every function that is offered, with usual and unusual arguments: whatever it gives, the workbook is saved
//! as XLSX and as ODS, opened and saved again.
use spreadsheet::edit::Editor;
use spreadsheet::Workbook;

type Pos = (u32, u32);

/// What there is in the first column, for the formulas to read: `A1` has nothing.
const CELLS: &[&str] = &[
    "", "0", "-1", "2,5", "1E308", "1E-308", "2958465", "'abc", "'_x0041_", "'a\nb\tc", "=1/0", "=NA()", "TRUE", "'😀é", "=CHAR(13)&\"x\"", "=UNICHAR(65535)", "=REPT(\"x\",32767)", "=\"\"", "'1+2i", "=-0",
];
/// Arguments, in the language of the file.
const ODD: &[&str] = &[
    "", "\"\"", "\"abc\"", "\"a&<>\"\"' \"", "0", "-0", "1", "-1", "2.5", "255", "1E+308", "-1E+308", "1E-320", "1E+308*10", "2958465", "2958466", "-657435", "TRUE", "1/0", "NA()", "{1,2;3,4}", "{\"a\",\"_x0041_\"}", "A1", "A2:A6", "A1:A20", "A:A",
    "CHAR(1)", "CHAR(13)", "\"a\"&CHAR(10)", "CHAR(9)", "UNICHAR(65534)", "UNICHAR(55357)", "UNICHAR(127)", "UNICHAR(133)", "UNICHAR(8232)", "\"_x0041_\"", "\"_x000D_\"", "\"😀\"", "\" a  b \"", "REPT(\"x\",32767)", "REPT(\"é\",32767)", "\"1+2i\"", "\"31/12/2026\"",
    "LAMBDA(x,x)", "SEQUENCE(2,2)",
];
const USUAL: &[&str] = &["1", "A2:A6", "\"abc\"", "3"];

fn read(b: &[u8]) -> (Workbook, Editor) {
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b.to_vec(), false).unwrap())
}
fn start() -> (Workbook, Editor) {
    let (mut l, mut e) = read(&spreadsheet::blank::template("Hoja1").write().unwrap());
    e.write(&mut l, 0, CELLS.iter().enumerate().map(|(i, t)| (i as u32, 0, spreadsheet::functions::to_local(t))).collect()).unwrap();
    (l, e)
}
/// Each function with all its arguments unusual, and with one among usual ones. Not all of them are tried with
/// every function unless it is asked for.
fn formulas(every: bool) -> Vec<String> {
    let mut v = vec![];
    for (j, f) in spreadsheet::catalog::every().iter().enumerate() {
        let n = f.min.max((f.max > 0) as usize).min(12);
        if n == 0 {
            v.push(format!("={}()", f.english));
            continue;
        }
        for (k, x) in ODD.iter().enumerate() {
            if !every && (j + k) % 14 > 0 && *x != "1E+308" {
                continue;
            }
            v.push(format!("={}({})", f.english, vec![*x; n].join(",")));
            for at in 0..if n == 1 { 0 } else if every { n } else { 1 } {
                let a: Vec<&str> = (0..n).map(|i| if i == (at + k) % n { x } else { USUAL[(i + k) % USUAL.len()] }).collect();
                v.push(format!("={}({})", f.english, a.join(",")));
            }
        }
    }
    v
}
fn volatile(f: &str) -> bool {
    ["RAND", "NOW", "TODAY", "CELL", "INFO"].iter().any(|x| f.contains(x))
}
fn at(i: usize) -> Pos {
    ((i / 40 * 4) as u32, 3 + (i % 40 * 5) as u32)
}
/// What is seen, without what no letter draws and a file may leave out, nor the brackets that ODF gives to TRUE
/// where a formula is seen as its text.
fn seen(t: &str) -> String {
    t.chars().filter(|c| *c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')).collect::<String>().replace("()", "").replace("#¡CALC!", "#¡VALOR!")
}
/// The cells that do not say the same in both.
fn differences(l: &Workbook, r: &Workbook, out: &mut Vec<String>, what: &str) {
    let all = spreadsheet::Range { f0: 0, c0: 0, f1: 1 << 20, c1: 1 << 14 };
    for (x, y) in l.sheets.iter().zip(&r.sheets) {
        let cells: std::collections::BTreeSet<Pos> = x.in_range(all).chain(y.in_range(all)).map(|c| (c.0, c.1.col as u32)).collect();
        for (f, c) in cells {
            let own = x.formula(f, c).unwrap_or_default();
            // ODF writes some in its own way.
            if what == "xlsx" && own != y.formula(f, c).unwrap_or_default() {
                out.push(format!("{what}: {own} is {:?}", y.formula(f, c)));
            }
            let (a, b) = (seen(&l.visible(x, f, c)), seen(&r.visible(y, f, c)));
            if a != b && !volatile(&own) {
                let cut = |s: &str| s.chars().take(30).collect::<String>();
                out.push(format!("{what}: {own} says {:?} -> {:?}", cut(&a), cut(&b)));
            }
        }
    }
}

fn all_right(v: &[String], recorded: bool) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let chunks: Vec<&[String]> = v.chunks(400).collect();
    let found = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..4 {
            std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, || {
                while let Some(c) = chunks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let out = safe(c, recorded);
                    found.lock().unwrap().extend(out);
                }
            }).unwrap();
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort();
    found.dedup();
    assert!(found.is_empty(), "{} not right:\n{}", found.len(), found.join("\n"));
}
#[test]
fn some_of_them() {
    all_right(&formulas(false), false);
}
#[test]
#[ignore = "minutes"]
fn all_of_them() {
    for recorded in [false, true] {
        all_right(&formulas(true), recorded);
    }
}
/// The same, by halves until the one that closes the program.
fn safe(v: &[String], recorded: bool) -> Vec<String> {
    match std::panic::catch_unwind(|| one(v, recorded)) {
        Ok(o) => o,
        Err(_) if v.len() > 1 => {
            let (a, b) = v.split_at(v.len() / 2);
            let mut o = safe(a, recorded);
            o.extend(safe(b, recorded));
            o
        }
        Err(_) => vec![format!("PANIC {}", v[0])],
    }
}
fn one(v: &[String], recorded: bool) -> Vec<String> {
    let mut out = vec![];
    let (mut l, mut e) = start();
    if recorded {
        e.record_changes(&mut l, true).unwrap();
    }
    let mut there = vec![];
    // All at once, or by halves until the one that is not taken.
    let mut left: Vec<Vec<(Pos, &String)>> = vec![v.iter().enumerate().map(|(i, f)| (at(i), f)).collect()];
    while let Some(w) = left.pop() {
        let r = e.write(&mut l, 0, w.iter().map(|(p, f)| (p.0, p.1, format!("={}", spreadsheet::functions::to_local(&f[1..])))).collect());
        match r {
            Ok(()) => there.extend(w),
            Err(_) if w.len() > 1 => {
                let (a, b) = w.split_at(w.len() / 2);
                left.push(a.to_vec());
                left.push(b.to_vec());
            }
            // It is told at once, and nothing is lost later.
            Err(_) => {}
        }
    }
    let b = loop {
        match e.bytes(&l) {
            Ok(b) => break b,
            Err(m) => {
                let culprit = m.split("la celda ").nth(1).and_then(|x| spreadsheet::cell_ref(x.split(' ').next().unwrap()));
                let near = culprit.and_then(|p| there.iter().filter(|x| x.0 .0 <= p.0 && x.0 .1 <= p.1 && p.0 < x.0 .0 + 4 && p.1 < x.0 .1 + 5).next().cloned());
                let Some((p, f)) = near else {
                    out.push(format!("NOT SAVED {m} near {}", v[0]));
                    return out;
                };
                out.push(format!("NOT SAVED {f}"));
                e.write(&mut l, 0, vec![(p.0, p.1, String::new())]).unwrap();
            }
        }
    };
    let (mut l2, mut e2) = read(&b);
    differences(&l, &l2, &mut out, "xlsx");
    // Something changes, and everything is worked out again.
    let touch = |l: &mut Workbook, e: &mut Editor, what: &str, out: &mut Vec<String>| {
        for (r, t) in [(1, "7"), (1, "0")] {
            e.write(l, 0, vec![(r, 0, t.into())]).unwrap();
        }
        match e.bytes(l) {
            Ok(b) => Some(b),
            Err(m) => {
                let c = m.split("la celda ").nth(1).and_then(|x| spreadsheet::cell_ref(x.split(' ').next().unwrap())).and_then(|p| l.sheets[0].formula(p.0, p.1));
                out.push(format!("NOT SAVED again {what} {m} {c:?}"));
                None
            }
        }
    };
    touch(&mut l2, &mut e2, "xlsx", &mut out);
    let ods = (|| -> Result<Vec<u8>, String> {
        let x = spreadsheet::for_ods_and(&b)?.0;
        Ok(odf::sheets::from_xlsx(x.as_ref().unwrap_or(&b))?.bytes)
    })();
    let ods = match ods {
        Ok(b) => b,
        Err(m) => {
            out.push(format!("NOT SAVED ods {m}"));
            return out;
        }
    };
    match odf::sheets::to_xlsx(&ods) {
        Ok(x) => {
            let (mut l3, mut e3) = read(&x.bytes);
            differences(&l, &l3, &mut out, "ods");
            if let Some(b) = touch(&mut l3, &mut e3, "ods", &mut out) {
                if let Err(m) = odf::sheets::from_xlsx(&b) {
                    out.push(format!("NOT SAVED ods again {m}"));
                }
            }
        }
        Err(m) => out.push(format!("ods NOT READ {m}")),
    }
    out
}

//! A workbook where one cell changes: saved, the rest of it has to be the same as before.
use spreadsheet::edit::Editor;
use spreadsheet::Workbook;
use std::path::{Path, PathBuf};

fn open(b: Vec<u8>) -> Result<(Workbook, Editor), String> {
    let mut q = ooxml::Package::from_bytes(b.clone()).map_err(|e| e.to_string())?;
    let l = Workbook::from_package(&mut q, &mut |_| {}).map_err(|e| e.to_string())?;
    Ok((l, Editor::new(b, false).map_err(|e| e.to_string())?))
}
/// What each cell of the workbook has: where it is, what is typed in it and how it is seen.
fn cells(l: &Workbook) -> Vec<(String, u32, u32, String, String)> {
    let mut v = vec![];
    for h in &l.sheets {
        for f in 0..h.used.0 {
            v.extend(h.row(f).iter().map(|c| (h.name.to_string(), f, c.col as u32)).map(|(n, f, c)| (n, f, c, l.edit_text(h, f, c), l.visible(h, f, c))));
        }
    }
    v
}
/// The parts of a package, without those that say when it was saved.
fn parts(b: &[u8]) -> std::collections::BTreeMap<String, usize> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    names.into_iter().filter(|n| !n.starts_with("docProps/") && !n.contains("calcChain")).map(|n| (n.clone(), q.part(&n).unwrap().len())).collect()
}

/// Writes in an empty cell, undoes it, writes again and saves.
fn change(name: &str, b: Vec<u8>, bad: &mut Vec<String>) {
    let (mut l, mut e) = match open(b.clone()) {
        Ok(x) => x,
        Err(x) => return bad.push(format!("{name}: {x}")),
    };
    // A protected sheet lets nothing be written.
    let rows: Vec<u32> = l.sheets.iter().map(|h| h.used.0 + 3).collect();
    let Some(i) = (0..rows.len()).find(|i| rows[*i] < 900_000 && e.write(&mut l, *i, vec![(rows[*i], 0, "x".into())]).is_ok()) else { return };
    let row = rows[i];
    e.undo(&mut l, false);
    // Not the one that is written: with a format of its own, it was there already.
    let own = l.sheets[i].name.to_string();
    let others = |v: Vec<(String, u32, u32, String, String)>| v.into_iter().filter(|c| (&c.0, c.1, c.2) != (&own, row, 0)).collect::<Vec<_>>();
    let before = others(cells(&l));
    e.write(&mut l, i, vec![(row, 0, "new & <x>".into())]).unwrap();
    let written = others(cells(&l));
    let saved = e.bytes(&l).unwrap_or_else(|x| panic!("{name}: {x}"));
    bad.extend(testdir::package::problems(&saved).into_iter().map(|x| format!("{name}: {x}")));
    let (after, _) = open(saved.clone()).unwrap();
    let mut now = cells(&after);
    let sheet = after.sheets[i].name.to_string();
    let at = now.iter().position(|c| c.0 == sheet && (c.1, c.2) == (row, 0));
    match at.map(|k| now.remove(k)) {
        Some(c) if c.3 == "new & <x>" => {}
        c => bad.push(format!("{name}: the new cell is {c:?}")),
    }
    // A formula that looks at the whole column counts it: what it gives is what was seen before saving.
    let counted = |k: usize, a: &(String, u32, u32, String, String), b: &(String, u32, u32, String, String)| !a.3.is_empty() && a.3 == b.3 && a.3.starts_with('=') && written.get(k) == Some(b);
    for (a, b) in before.iter().zip(&now).enumerate().filter(|(k, (a, b))| a != b && !counted(*k, a, b)).map(|x| x.1).take(3) {
        bad.push(format!("{name}: {a:?} is now {b:?}"));
    }
    if before.len() != now.len() {
        bad.push(format!("{name}: {} cells are now {}", before.len(), now.len()));
    }
    let (was, is) = (parts(&b), parts(&saved));
    bad.extend(was.keys().filter(|k| !is.contains_key(*k)).map(|k| format!("{name}: {k} is lost")));
    // Small parts that nobody touched are the same; a sheet only grows.
    bad.extend(was.iter().filter(|(k, n)| k.contains("worksheets/sheet") && is.get(*k).is_some_and(|m| *m + 400 < **n)).map(|(k, n)| format!("{name}: {k} had {n} bytes and now {}", is[k])));
}

#[test]
fn one_cell_more_and_the_rest_the_same() {
    let mut bad = vec![];
    for s in interop::calc::samples() {
        change(s.name, s.ooxml, &mut bad);
    }
    // Those of other programs: the ones of the repository and those in the folder of `INTEROP_SAMPLES`.
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let more = std::env::var_os("INTEROP_SAMPLES").map(PathBuf::from);
    for d in ["binary", "odf"].map(|c| here.join("..").join(c).join("tests/fixtures")).into_iter().chain(more) {
        for f in std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()) {
            let b = std::fs::read(&f).unwrap();
            let x = match f.extension().and_then(|e| e.to_str()) {
                Some("xlsx") => b,
                Some("ods" | "fods") => odf::sheets::to_xlsx(&b).unwrap().bytes,
                _ => continue,
            };
            change(&f.file_name().unwrap().to_string_lossy(), x, &mut bad);
        }
    }
    bad.sort();
    assert!(bad.is_empty(), "{} things change:\n{}", bad.len(), bad.join("\n"));
}

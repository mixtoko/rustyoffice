//! Files of every kind through the whole app without a window, as `rustyoffice --convert` and
//! `--pdf` do: opened, written in other formats and as a PDF with its transitions, and those opened
//! again.
use crate::seeds;
use crate::targets::whole;
use std::path::Path;

/// A few of each kind: what is wanted here is what the other targets do not go through.
pub fn seeds() -> Vec<Vec<u8>> {
    let plain = ["<!DOCTYPE html><html><head><title>t</title></head><body><h1>Uno</h1><ul><li>a<ul><li>b</li></ul></li></ul><table align=left width=40% style=\"margin:1em 5px\"><tr><td>1</td><td><b>2</b></td></tr></table></body></html>", "# Uno\n\n- a\n  - b\n\n| a | b |\n|---|---|\n| 1 | **2** |\n", "a;b\n1;2,5\n\"x\";=1+1\n"];
    [seeds::docx(), seeds::sheets(), seeds::slides(), seeds::charts(), seeds::embedded(), seeds::binary(), seeds::pdf().into_iter().take(3).collect(), moving().into_iter().collect()].into_iter().flatten().chain(plain.map(|s| s.into())).filter(|b| b.len() < 1 << 18 && extension(b).is_some()).collect()
}

/// Slides that come in in every way there is, and leave by themselves.
fn moving() -> Option<Vec<u8>> {
    use presentation::transition::{Direction, Transition, KINDS};
    let mut e = presentation::edit::Editor::blank();
    for (k, (kind, _)) in KINDS.into_iter().skip(1).enumerate() {
        e.new_slide(Some(k), 1).ok()?;
        let dir = [Direction::Left, Direction::Right, Direction::Up, Direction::Down][k % 4];
        e.set_transition(k + 1, Transition { kind, dir, ms: 100 * k as u32 + 100 }).ok()?;
    }
    e.set_advance(&[1, 2], Some(1500)).ok()?;
    e.bytes().ok()
}

/// The extension it would have, by what it has inside: only those that this program reads itself.
fn extension(b: &[u8]) -> Option<&'static str> {
    let has = |what: &str| b.windows(what.len()).any(|w| w == what.as_bytes());
    if b.starts_with(b"PK") {
        return match odf::kind(b) {
            Some(odf::Kind::Text) => Some("odt"),
            Some(odf::Kind::Sheet) => Some("ods"),
            Some(odf::Kind::Presentation) => Some("odp"),
            Some(odf::Kind::Drawing) => Some("odg"),
            None if has("xl/workbook.bin") => Some("xlsb"),
            None if has("xl/") => Some("xlsx"),
            None if has("ppt/") => Some("pptx"),
            None if has("word/") => Some("docx"),
            None => None,
        };
    }
    match binary::kind(b) {
        Some(binary::Kind::Text) => return Some("doc"),
        Some(binary::Kind::Sheet) => return Some("xls"),
        Some(binary::Kind::Presentation) => return Some("ppt"),
        _ if b.starts_with(&binary::CFB_MAGIC) => return None,
        _ => {}
    }
    Some(match b {
        _ if b.starts_with(b"{\\rtf") => "rtf",
        _ if b.starts_with(b"%PDF") => "pdf",
        _ if b.starts_with(b"<") => "html",
        _ if b.starts_with(b"#") => "md",
        _ => "csv",
    })
}

/// How many cells a workbook has.
fn cells(b: &[u8], ods: bool) -> usize {
    let x = if ods { odf::sheets::to_xlsx(b).map(|x| x.bytes.to_vec()) } else { Ok(b.to_vec()) };
    let Some(mut q) = x.ok().and_then(|x| ooxml::Package::from_bytes(x).ok()) else { return 0 };
    let Ok(w) = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) else { return 0 };
    w.sheets.iter().map(|h| h.in_range(spreadsheet::Range { f0: 0, c0: 0, f1: u32::MAX, c1: u32::MAX }).count()).sum()
}

pub fn run(b: &[u8], home: &Path) -> bool {
    let Some(ext) = extension(b) else { return false };
    let from = home.join(format!("given.{ext}"));
    if std::fs::write(&from, b).is_err() {
        return false;
    }
    let others: &[&str] = match ext {
        "docx" | "odt" | "doc" | "rtf" | "html" | "md" => &["docx", "odt", "html", "md", "txt", "rtf", "epub"],
        "xlsx" | "ods" | "xls" | "xlsb" | "csv" => &["xlsx", "ods", "csv"],
        "pptx" | "odp" | "ppt" => &["pptx", "odp", "svg"],
        _ => &["odg", "png"],
    };
    // A sheet full of cells is thousands of pages, which take their time.
    let paper = !(ext == "ods" || ext == "xlsx") || cells(b, ext == "ods") < 100_000;
    // The same ones each time for the same file.
    let first = b.iter().fold(b.len(), |a, c| a.wrapping_mul(31).wrapping_add(*c as usize));
    let (mut ok, mut printed) = (false, false);
    for to in paper.then_some("pdf").into_iter().chain((0..2).map(|k| others[(first % others.len() + k) % others.len()])) {
        let output = home.join(format!("made.{to}"));
        let _ = std::fs::remove_file(&output);
        if rustyoffice::convert(&from, &output, to == "pdf").is_err() {
            continue;
        }
        let made = std::fs::read(&output).unwrap_or_else(|e| panic!("nothing was written as {to}: {e}"));
        ok = true;
        match to {
            "pdf" => {
                printed = true;
                let d = pdf_import::Document::open(made, None).unwrap_or_else(|_| panic!("the PDF of a {ext} is not read"));
                assert!(d.page_count() > 0, "the PDF of a {ext} has no pages");
            }
            "docx" | "odt" | "xlsx" | "ods" | "pptx" | "odp" | "odg" => {
                // A package keeps the parts it brought; the others are made here.
                whole(&format!("a {ext} saved as {to}"), b.starts_with(b"PK").then_some(b), &made);
                let again = home.join(format!("again.{}", if to == "odg" { "odg" } else { "pdf" }));
                // What had nothing to print does not have it now either.
                if !printed {
                    continue;
                }
                rustyoffice::convert(&output, &again, to != "odg").unwrap_or_else(|e| panic!("a {ext} saved as {to} is not opened: {e}"));
            }
            _ => {}
        }
    }
    ok | (ext == "xlsx" && paper && other_front(b, home))
}

/// A workbook saved with another sheet in front, and saved again by the app.
fn other_front(b: &[u8], home: &Path) -> bool {
    let Ok(mut q) = ooxml::Package::from_bytes(b.to_vec()) else { return false };
    let Ok(l) = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) else { return false };
    let good = testdir::package::problems(b).is_empty() && !crate::targets::stray_table(b);
    let Some(front) = crate::targets::fronts(b, &l, good) else { return false };
    let (from, to) = (home.join("front.xlsx"), home.join("made.xlsx"));
    if std::fs::write(&from, &front).is_err() || rustyoffice::convert(&from, &to, false).is_err() {
        return false;
    }
    whole("an XLSX with another sheet in front, saved by the app", Some(&front), &std::fs::read(&to).expect("it is written"));
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_transitions_reach_the_pdf() {
        let home = crate::targets::Home::new();
        let (from, to) = (home.0.join("moving.pptx"), home.0.join("moving.pdf"));
        std::fs::write(&from, super::moving().unwrap()).unwrap();
        rustyoffice::convert(&from, &to, true).unwrap();
        let b = std::fs::read(&to).unwrap();
        let count = |what: &[u8]| b.windows(what.len()).filter(|w| *w == what).count();
        assert_eq!((count(b"/Trans<<"), count(b"/Dur ")), (presentation::transition::KINDS.len() - 1, 2));
    }
}

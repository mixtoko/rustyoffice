//! Everything the editors can put in a document, saved in every format each program offers, as
//! other programs would read it.
use interop::Sample;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One of the programs: its samples, the format they are made in, those it saves in (LibreOffice
/// opens these; the second list, only checked by us) and the flat ODF LibreOffice makes of them.
struct Program {
    name: &'static str,
    samples: fn() -> Vec<Sample>,
    own: &'static str,
    formats: &'static [&'static str],
    more: &'static [&'static str],
    flat: &'static str,
}
const PROGRAMS: [Program; 4] = [
    Program { name: "writer", samples: interop::writer::samples, own: "docx", formats: &["docx", "odt", "rtf"], more: &["epub"], flat: "fodt" },
    Program { name: "calc", samples: interop::calc::samples, own: "xlsx", formats: &["xlsx", "ods"], more: &[], flat: "fods" },
    Program { name: "impress", samples: interop::slides::samples, own: "pptx", formats: &["pptx", "odp"], more: &[], flat: "fodp" },
    Program { name: "draw", samples: interop::slides::drawings, own: "odg", formats: &["odg"], more: &[], flat: "fodg" },
];

/// A document saved by the program, and what it said it could not keep.
struct Saved {
    path: PathBuf,
    lost: Vec<String>,
}
/// Opens a file with the program and saves it with another extension beside it.
fn save(from: &Path, to: &str) -> Saved {
    let stem = from.file_stem().unwrap().to_string_lossy();
    let path = from.with_file_name(format!("{stem}-{to}.{to}"));
    let lost = rustyoffice::convert(from, &path, false).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Saved { path, lost }
}
/// The sample as a file of the format it is made in. A drawing goes through a presentation.
fn origin(dir: &Path, s: &Sample, own: &str) -> PathBuf {
    let p = dir.join(format!("{}.{own}", s.name));
    let b = if own == "odg" { odf::slides::from_pptx_drawing(&s.ooxml).unwrap().bytes } else { s.ooxml.clone() };
    std::fs::write(&p, b).unwrap();
    p
}

fn strict(p: &Program) {
    let dir = testdir::TempDir::new(p.name);
    let mut bad = vec![];
    for s in (p.samples)() {
        let from = origin(&dir, &s, p.own);
        for ext in p.formats.iter().chain(p.more).filter(|e| **e != "rtf") {
            let b = std::fs::read(save(&from, ext).path).unwrap();
            bad.extend(interop::strict::problems(&b).into_iter().map(|e| format!("{} in {ext}: {e}", s.name)));
        }
    }
    assert!(bad.is_empty(), "other programs may not open what is saved:\n{}", bad.join("\n"));
}
#[test]
fn writer_saves_strict_files() {
    strict(&PROGRAMS[0]);
}
#[test]
fn calc_saves_strict_files() {
    strict(&PROGRAMS[1]);
}
#[test]
fn impress_saves_strict_files() {
    strict(&PROGRAMS[2]);
}
#[test]
fn draw_saves_strict_files() {
    strict(&PROGRAMS[3]);
}

/// Converts many files in one call: starting LibreOffice is what takes long. What it could not open
/// is not in the output folder, and it says nothing.
/// Whether it got to the end, that a crash is worse than a file left out.
fn libreoffice(dir: &Path, to: &str, files: &[PathBuf]) -> (PathBuf, bool) {
    let out = dir.join("out");
    let st = Command::new("timeout")
        .args(["900", "soffice", &format!("-env:UserInstallation=file://{}", dir.join("profile").display()), "--headless", "--norestore", "--convert-to", to, "--outdir"])
        .arg(&out)
        .args(files)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    // With 1 it says that it could not open some of them.
    (out, matches!(st.code(), Some(0 | 1)))
}

/// How many times one of these pieces (`a|b`) is in the text.
fn count(flat: &str, needle: &str) -> usize {
    needle.split('|').map(|n| flat.matches(n).count()).sum()
}

/// The text of a flat ODF, without tags nor pictures.
fn words(flat: &str) -> String {
    let (mut o, mut inside) = (String::with_capacity(flat.len() / 4), false);
    for t in flat.split('<').skip(1) {
        let (tag, text) = t.split_once('>').unwrap_or((t, ""));
        if tag.starts_with("office:binary-data") || tag.starts_with("/office:binary-data") {
            inside = !tag.starts_with('/');
        }
        if tag.starts_with("text:s/") || tag.starts_with("text:s ") {
            o.push(' ');
        }
        if !inside {
            o += text.trim_matches('\n');
        }
    }
    o.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// What is known to be missing in LibreOffice and is not our file's fault, or is said elsewhere:
/// sample, format, piece.
const KNOWN: &[(&str, &str, &str)] = &[
    // A DOCX has no named sections: ours are content controls, and their text is there.
    ("named-section", "docx", "<text:section "),
    ("named-section", "docx", "text:protected=\"true\""),
    ("everything", "docx", "<text:section "),
    // LibreOffice does not read what Word asks of a font, nor the last line in the middle.
    ("letters-beyond", "docx", "Carlito:"),
    ("everything", "docx", "Carlito:"),
    ("last-line", "docx", "fo:text-align-last=\"center\""),
    ("everything", "docx", "fo:text-align-last=\"center\""),
    // Neither Word nor RTF have these: letters turned down there are turned up.
    ("letters-beyond", "docx", "style:text-rotation-angle=\"270\""),
    ("everything", "docx", "style:text-rotation-angle=\"270\""),
    ("letters-beyond", "rtf", "style:text-rotation-angle=\"270\""),
    // LibreOffice does not read these from an RTF; Word does.
    ("line-grid", "rtf", "style:layout-grid-mode=\"line\""),
    ("line-grid", "rtf", "style:snap-to-layout-grid=\"false\""),
    // The one with round corners is a text box there, that does not shrink to its text.
    ("shapes", "rtf", "<draw:custom-shape "),
    ("drop-cap", "rtf", "<style:drop-cap"),
    ("picture-looks", "rtf", "<svg:title>Un gato</svg:title>|<svg:desc>Un gato</svg:desc>"),
];

fn opened(p: &Program) {
    if Command::new("soffice").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("no LibreOffice: skipped");
        return;
    }
    let temp = testdir::TempDir::new(p.name);
    let keep = std::env::var_os("INTEROP_KEEP").map(|d| PathBuf::from(d).join(p.name));
    let dir = keep.as_deref().unwrap_or(&temp);
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let only = std::env::var("INTEROP_ONLY").ok();
    let samples: Vec<Sample> = (p.samples)().into_iter().filter(|s| only.as_ref().is_none_or(|o| o.split(',').any(|x| x == s.name))).collect();
    let mut all = vec![];
    for s in &samples {
        let from = origin(dir, s, p.own);
        all.extend(p.formats.iter().map(|ext| (s, *ext, save(&from, ext))));
    }
    let files: Vec<PathBuf> = all.iter().map(|x| x.2.path.clone()).collect();
    let (out, ended) = libreoffice(dir, p.flat, &files);
    assert!(ended, "LibreOffice crashes");
    let mut bad = vec![];
    for (s, ext, saved) in &all {
        let name = saved.path.with_extension(p.flat);
        let Ok(flat) = std::fs::read_to_string(out.join(name.file_name().unwrap())) else {
            bad.push(format!("{} in {ext}: LibreOffice does not open it", s.name));
            continue;
        };
        if !saved.lost.is_empty() {
            eprintln!("{} in {ext} says: {}", s.name, saved.lost.join("; "));
        }
        let text = words(&flat);
        let missing = s.words.iter().filter(|w| !text.contains(**w)).map(|w| (*w, format!("the text «{w}» is missing")));
        let fewer = s.expect.iter().filter(|(n, k)| count(&flat, n) < *k).map(|(n, k)| (*n, format!("{} of {k} «{n}»", count(&flat, n))));
        for (piece, e) in missing.chain(fewer) {
            if KNOWN.contains(&(s.name, ext, piece)) {
                continue;
            }
            // What is lost and said is not a fault, but it is told.
            if saved.lost.is_empty() {
                bad.push(format!("{} in {ext}: {e}", s.name));
            } else {
                eprintln!("{} in {ext}: {e}", s.name);
            }
        }
    }
    assert!(bad.is_empty(), "{} losses in LibreOffice that nobody warned about:\n{}", bad.len(), bad.join("\n"));
}
/// They must be asked for: `cargo test -p interop -- --ignored`. With `INTEROP_KEEP=folder` the
/// files stay there, and `INTEROP_ONLY=charts,shapes` tries only those.
#[test]
#[ignore]
fn libreoffice_opens_what_writer_saves() {
    opened(&PROGRAMS[0]);
}
#[test]
#[ignore]
fn libreoffice_opens_what_calc_saves() {
    opened(&PROGRAMS[1]);
}
#[test]
#[ignore]
fn libreoffice_opens_what_impress_saves() {
    opened(&PROGRAMS[2]);
}
#[test]
#[ignore]
fn libreoffice_opens_what_draw_saves() {
    opened(&PROGRAMS[3]);
}

/// The sample documents of the repository, and those in the folder of `INTEROP_SAMPLES`, of each program.
fn documents(p: &Program) -> Vec<PathBuf> {
    let kinds: &[&str] = match p.name {
        "writer" => &["doc", "docx", "odt", "rtf", "fodt"],
        "calc" => &["xls", "xlsb", "xlsx", "ods", "fods"],
        "impress" => &["ppt", "pptx", "odp", "fodp"],
        _ => &["odg", "fodg"],
    };
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut v = vec![];
    let more = std::env::var_os("INTEROP_SAMPLES").map(PathBuf::from);
    for d in ["binary", "odf", "pdf_import"].map(|c| here.join("..").join(c).join("tests/fixtures")).into_iter().chain(more) {
        v.extend(std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().path()).filter(|f| f.extension().is_some_and(|e| kinds.iter().any(|k| e == *k))));
    }
    v.sort();
    v
}
/// Each one saved in every format of its program: from which it comes, how it is said, and the result.
fn resaved(p: &Program, dir: &Path) -> Vec<(PathBuf, String, Saved)> {
    let mut all = vec![];
    for (i, f) in documents(p).iter().enumerate() {
        let (stem, ext) = (f.file_stem().unwrap().to_string_lossy(), f.extension().unwrap().to_string_lossy());
        let from = dir.join(format!("{i}-{stem}-{ext}.{ext}"));
        std::fs::copy(f, &from).unwrap();
        for to in p.formats {
            all.push((from.clone(), format!("{stem}.{ext} in {to}"), save(&from, to)));
        }
    }
    all
}
#[test]
fn documents_are_saved_again_strictly() {
    let mut bad = vec![];
    for p in &PROGRAMS {
        let dir = testdir::TempDir::new(p.name);
        let all = resaved(p, &dir);
        // What was already lost on opening an old one is said too.
        for (_, name, saved) in all.iter().filter(|x| x.1.starts_with("objects.ppt in")) {
            assert!(!saved.lost.is_empty(), "{name}: nothing is said of its objects");
        }
        for (from, name, saved) in all.iter().filter(|x| x.2.path.extension().is_some_and(|e| e != "rtf")) {
            // What was already wrong in the file of another program is left as it was.
            let before = interop::strict::problems(&std::fs::read(from).unwrap());
            bad.extend(interop::strict::problems(&std::fs::read(&saved.path).unwrap()).into_iter().filter(|e| !before.contains(e)).map(|e| format!("{name}: {e}")));
        }
    }
    assert!(bad.is_empty(), "other programs may not open what is saved:\n{}", bad.join("\n"));
}

/// What LibreOffice sees in a document must be there after saving it here in any format.
const OBJECTS: &[&str] = &["<draw:image", "<draw:custom-shape|<draw:rect |<draw:ellipse |<draw:path |<draw:polygon |<draw:line |<draw:connector |<draw:text-box", "<table:table |<table:table>", "<chart:chart ", "<draw:page ", "<text:note ", "<text:a |<form:url", "<text:list-item", "annotation ", "<table:data-pilot-table ", "table:content-validation-name=", "<calcext:condition ", "<table:covered-table-cell", "table:formula=", "<text:h ", "<text:table-of-content ", "<text:bookmark", "<anim:par ", "<math"];

/// What is there and LibreOffice sees in another way.
const SEEN_OTHERWISE: &[(&str, &str)] = &[
    // It shows a truth value of an XLSX as a formula.
    ("mixed.xlsb in ods", "10 of 11 «table:formula=»"),
    ("mixed.xlsx in ods", "38 of 39 «table:formula=»"),
    // The author it gives to a comment that has none.
    ("mixed.xls in xlsx", "without the words Autoría desconocida"),
    ("mixed.xls in ods", "without the words Autoría desconocida"),
    // The months of a pivot table, that it makes again without its groups.
    ("pivots.ods in xlsx", "without the words ene feb mar abr may jun jul ago"),
];

#[test]
#[ignore]
fn libreoffice_opens_the_documents_saved_again() {
    if Command::new("soffice").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("no LibreOffice: skipped");
        return;
    }
    let mut bad = vec![];
    for p in &PROGRAMS {
        let temp = testdir::TempDir::new(p.name);
        let keep = std::env::var_os("INTEROP_KEEP").map(|d| PathBuf::from(d).join(format!("{}-documents", p.name)));
        let dir = keep.as_deref().unwrap_or(&temp);
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let all = resaved(p, dir);
        let mut files: Vec<PathBuf> = all.iter().map(|x| x.0.clone()).collect();
        files.dedup();
        // It crashes with one of the old ones: then, each one alone.
        if !libreoffice(dir, p.flat, &files).1 {
            files.iter().for_each(|f| drop(libreoffice(dir, p.flat, std::slice::from_ref(f))));
        }
        let files: Vec<PathBuf> = all.iter().map(|x| x.2.path.clone()).collect();
        let (out, ended) = libreoffice(dir, p.flat, &files);
        if !ended {
            bad.push(format!("{}: LibreOffice crashes", p.name));
        }
        let flat = |f: &Path| {
            let s = std::fs::read_to_string(out.join(f.with_extension(p.flat).file_name().unwrap())).ok()?;
            s.find("<office:body>").map(|i| s[i..].to_string())
        };
        for (from, name, saved) in &all {
            // One it does not open cannot be compared.
            let Some(before) = flat(from) else { continue };
            let Some(after) = flat(&saved.path) else {
                bad.push(format!("{name}: LibreOffice does not open it"));
                continue;
            };
            let there = words(&after);
            // Only words: numbers can be written in other ways, or be computed again.
            let mut missing: Vec<String> = words(&before).split_whitespace().filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() > 2 && !there.contains(w) && !w.contains("LibreOffice")).map(String::from).collect();
            missing.dedup();
            missing.truncate(8);
            let mut e: Vec<String> = OBJECTS.iter().map(|n| (n, count(&before, n), count(&after, n))).filter(|x| x.2 < x.1).map(|(n, a, b)| format!("{b} of {a} «{n}»")).collect();
            if !missing.is_empty() {
                e.push(format!("without the words {}", missing.join(" ")));
            }
            if e.is_empty() || SEEN_OTHERWISE.iter().any(|x| name == x.0 && e == [x.1]) {
                continue;
            }
            let e = format!("{name}: {}", e.join(", "));
            if saved.lost.is_empty() {
                bad.push(e);
            } else {
                eprintln!("{e}; says: {}", saved.lost.join("; "));
            }
        }
    }
    assert!(bad.is_empty(), "{} losses in LibreOffice that nobody warned about:\n{}", bad.len(), bad.join("\n"));
}

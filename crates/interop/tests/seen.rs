//! What LibreOffice shows of what we save, against what we show. The tests of `formats.rs` look for
//! each thing inside of the document it opens; these look at its pages: how many there are, their
//! letters, and the colours of each zone. A field that shows an error, a number that is not the
//! same or a shape in another place are only seen there.
use interop::Sample;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Program {
    name: &'static str,
    samples: fn() -> Vec<Sample>,
    own: &'static str,
    formats: &'static [&'static str],
}
const PROGRAMS: [Program; 5] = [
    Program { name: "writer", samples: interop::writer::samples, own: "docx", formats: &["docx", "odt", "rtf"] },
    Program { name: "calc", samples: interop::calc::samples, own: "xlsx", formats: &["xlsx", "ods"] },
    Program { name: "impress", samples: interop::slides::samples, own: "pptx", formats: &["pptx", "odp"] },
    Program { name: "draw", samples: interop::slides::drawings, own: "odg", formats: &["odg"] },
    Program { name: "web", samples: interop::writer::samples, own: "docx", formats: &["html"] },
];

/// Side of a zone in pixels, and pixels per inch.
const ZONE: usize = 8;
const DPI: &str = "24";
/// How different the mean colour of a zone may be, of 255, and how many zones of a page may be more.
const MARGIN: i32 = 45;
const ZONES: usize = 3;

fn tool(name: &str) -> bool {
    Command::new(name).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}
/// LibreOffice with a profile of its own and the fonts that we carry, so that the letters are the same.
fn libreoffice(dir: &Path, to: &str, out: &Path, files: &[PathBuf]) {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../render/fonts").canonicalize().unwrap();
    let conf = dir.join("fonts.conf");
    std::fs::write(&conf, format!("<?xml version=\"1.0\"?><!DOCTYPE fontconfig SYSTEM \"fonts.dtd\"><fontconfig><include>/etc/fonts/fonts.conf</include><dir>{}</dir><cachedir>{}</cachedir></fontconfig>", fonts.display(), dir.join("fonts").display())).unwrap();
    let pieces = 4.min(files.len().max(1));
    std::thread::scope(|s| {
        for k in 0..pieces {
            let some: Vec<&PathBuf> = files.iter().skip(k).step_by(pieces).collect();
            let conf = &conf;
            s.spawn(move || {
                Command::new("timeout")
                    .args(["600", "soffice", &format!("-env:UserInstallation=file://{}", dir.join(format!("profile{k}")).display()), "--headless", "--norestore", "--convert-to", to, "--outdir"])
                    .arg(out)
                    .args(some)
                    .env_remove("DISPLAY")
                    .env_remove("WAYLAND_DISPLAY")
                    .env("SAL_USE_VCLPLUGIN", "svp")
                    .env("FONTCONFIG_FILE", conf)
                    .env("PAPERSIZE", "a4")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .unwrap();
            });
        }
    });
}

/// The words of each page. Those that change by themselves are made the same.
fn pages(pdf: &Path, name: &str) -> Vec<Vec<String>> {
    let o = Command::new("pdftotext").args(["-layout"]).arg(pdf).arg("-").output().unwrap().stdout;
    let text = String::from_utf8_lossy(&o).replace(['\u{ad}', '\u{200b}'], "").replace('\u{2011}', "-");
    let mut v: Vec<Vec<String>> = text.split('\u{c}').map(|p| p.split_whitespace().map(|w| if w.contains(':') { clock(w) } else if let Some(more) = w.strip_prefix(name).and_then(|e| e.strip_prefix('.')) { format!("file{}", more.trim_start_matches(|c: char| c.is_ascii_alphanumeric())) } else { w.to_string() }).collect()).collect();
    v.pop();
    v
}
/// `8:05` or `08:05:59` without its numbers, also with others next to it (`202611:3911`).
fn clock(w: &str) -> String {
    let parts: Vec<&str> = w.split(':').collect();
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count().min(2);
    let last = parts.len() - 1;
    let of = |(k, p): (usize, &&str)| {
        let begin = if k > 0 { digits(p) } else { 0 };
        let end = if k < last { p.bytes().rev().take_while(u8::is_ascii_digit).count().min(2).min(p.len() - begin) } else { 0 };
        p[begin..p.len() - end].to_string()
    };
    parts.iter().enumerate().map(of).collect::<Vec<_>>().join(":")
}
/// How many of each letter: turned text comes in pieces, so words are not enough. Dots of a leader
/// depend on the width of each one, and so do the `#` of a number that does not fit.
fn letters(v: &[String]) -> BTreeMap<char, i32> {
    let mut o = BTreeMap::new();
    v.iter().flat_map(|w| w.chars()).filter(|c| !matches!(c, '.' | '…' | '#')).for_each(|c| *o.entry(plain(c)).or_default() += 1);
    o
}
/// The slanted letters that an equation is written with, as any other.
fn plain(c: char) -> char {
    match c as u32 {
        n @ 0x1D434..=0x1D44D => (b'A' + (n - 0x1D434) as u8) as char,
        n @ 0x1D44E..=0x1D467 => (b'a' + (n - 0x1D44E) as u8) as char,
        _ => c,
    }
}
/// The words that only one of them has.
fn only(a: &[String], b: &[String]) -> String {
    let mut left = b.to_vec();
    let v: Vec<&str> = a.iter().filter(|w| left.iter().position(|x| x == *w).map(|i| left.swap_remove(i)).is_none()).map(|s| &**s).take(12).collect();
    v.join(" ")
}

/// The mean colour of each zone of each page: columns, and zones by rows.
type Zones = (usize, Vec<[i32; 3]>);
fn zones(pdf: &Path, dir: &Path) -> Vec<Zones> {
    let base = dir.join("page");
    Command::new("pdftoppm").args(["-r", DPI]).arg(pdf).arg(&base).stderr(Stdio::null()).status().unwrap();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "ppm")).collect();
    files.sort();
    let v = files.iter().map(|f| ppm(&std::fs::read(f).unwrap())).collect();
    files.iter().for_each(|f| std::fs::remove_file(f).unwrap());
    v
}
fn ppm(b: &[u8]) -> Zones {
    let end = b.iter().enumerate().filter(|x| *x.1 == b'\n').nth(2).unwrap().0;
    let head: Vec<usize> = String::from_utf8_lossy(&b[2..end]).split_whitespace().map(|n| n.parse().unwrap()).collect();
    let (w, h, b) = (head[0], head[1], &b[end + 1..]);
    let (cols, rows) = (w / ZONE, h / ZONE);
    let mean = |c: usize, r: usize| {
        let mut s = [0i32; 3];
        for y in 0..ZONE {
            let at = ((r * ZONE + y) * w + c * ZONE) * 3;
            b[at..at + ZONE * 3].chunks(3).for_each(|p| (0..3).for_each(|k| s[k] += p[k] as i32));
        }
        s.map(|x| x / (ZONE * ZONE) as i32)
    };
    (cols, (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).map(|(c, r)| mean(c, r)).collect())
}
/// The zones that are not alike in a page, looking also one zone around: a thin line may fall at
/// either side of an edge.
fn unlike(a: &Zones, b: &Zones) -> Vec<(usize, usize)> {
    if a.0.abs_diff(b.0) > 1 || a.1.len().abs_diff(b.1.len()) > a.0.max(b.0) {
        return vec![(0, 0); 99];
    }
    let cols = a.0.min(b.0);
    let rows = (a.1.len() / a.0.max(1)).min(b.1.len() / b.0.max(1));
    let far = |x: [i32; 3], y: [i32; 3]| (0..3).map(|k| (x[k] - y[k]).abs()).max().unwrap();
    let found = |x: [i32; 3], z: &Zones, c: usize, r: usize| (r.saturating_sub(1)..=(r + 1).min(rows - 1)).flat_map(|r| (c.saturating_sub(1)..=(c + 1).min(cols - 1)).map(move |c| (c, r))).any(|(c, r)| far(x, z.1[r * z.0 + c]) <= MARGIN);
    (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).filter(|(c, r)| !found(a.1[r * a.0 + c], b, *c, *r) || !found(b.1[r * b.0 + c], a, *c, *r)).collect()
}

/// The first difference between two PDF, if there is one: what of, and how it is told.
fn differences(ours: &Path, theirs: &Path, dir: &Path) -> Vec<(&'static str, String)> {
    let own = |p: &Path| p.file_stem().unwrap().to_string_lossy().trim_end_matches(".ours").to_string();
    let (a, b) = (pages(ours, &own(ours)), pages(theirs, &own(theirs)));
    let mut o = vec![];
    // A web page has no pages nor places: only its words, all together.
    if theirs.file_stem().is_some_and(|n| n.to_string_lossy().ends_with("-html")) {
        let (a, b) = (a.concat(), b.concat());
        if letters(&a) != letters(&b) {
            o.push(("text", format!("«{}» is seen as «{}»", only(&a, &b), only(&b, &a))));
        }
        return o;
    }
    if a.len() != b.len() {
        o.push(("pages", format!("{} pages, and there {}", a.len(), b.len())));
    }
    for (k, (x, y)) in a.iter().zip(&b).enumerate() {
        if letters(x) != letters(y) {
            o.push(("text", format!("page {}: «{}» is seen as «{}»", k + 1, only(x, y), only(y, x))));
        }
    }
    let (a, b) = (zones(ours, dir), zones(theirs, dir));
    for (k, (x, y)) in a.iter().zip(&b).enumerate() {
        let v = unlike(x, y);
        if v.len() > ZONES {
            let at: Vec<String> = v.iter().take(6).map(|(c, r)| format!("{c},{r}")).collect();
            o.push(("look", format!("page {}: {} zones have another colour ({})", k + 1, v.len(), at.join(" "))));
        }
    }
    o
}

/// What is seen in another way and is not the fault of the file: samples, formats, what of, and why.
const KNOWN: &[(&str, &str, &str, &str)] = &[
    ("chart", "docx odt pptx odp odg", "text look", "LibreOffice chooses another step for the axis"),
    ("charts chart-looks", "xlsx ods", "text look", "the steps of the axes, and the rows of height fitted again move what goes below"),
    ("surface", "xlsx ods", "text look", "there are no surfaces: they are shown as bars or as lines"),
    ("everything", "pptx odp odg", "text look", "the axis of the chart, the fields, the pages of other sizes and the footer without its master, as in their own samples"),
    ("fields", "pptx odp odg", "text", "the number of the page is shown with its name before"),
    ("hidden", "pptx odp", "open", "with no slide to show there is no PDF"),
    ("text-box", "docx", "look", "OOXML has no least height for a box as high as its text: what is empty under it is not shown"),
    ("notes", "docx odt rtf", "text pages", "notes numbered by page begin at 1, and those at the end have a page of their own"),
    ("notes-links", "xlsx ods", "text look", "a note that is always seen is also printed"),
    ("number-formats", "xlsx ods", "text", "the day zero is 30/12/1899 there"),
    ("cells", "xlsx", "text", "a space before the percent sign"),
    ("outline", "xlsx ods", "text", "a text that does not fit is cut at another letter"),
    ("page", "xlsx ods", "look", "the lines of the grid are printed black"),
    ("diagrams pictures pivot-compact", "ods", "look", "the height of the rows is fitted again"),
    ("diagrams", "xlsx", "look", "RustyCalc paints a shape one sees through as plain colours, and the circles of a Venn diagram lie one on another"),
    ("shapes", "xlsx", "text", "the turned text that does not fit is cut"),
    ("pivot pivot-compact pivot-chart-slicers", "xlsx", "text look pages", "the pivot table is made again, with its own words and borders"),
    ("slicers pivot-chart-slicers", "xlsx", "text look", "there are no slicers"),
    ("text-ways", "odp odg", "text", "turned letters are not found one by one in its PDF"),
    ("watermark", "docx odt rtf", "text look", "nor those of a watermark, which RTF places higher"),
    ("picture-watermark", "rtf", "look", "it is placed higher"),
    ("cover", "rtf", "look", "it measures the indents of a paragraph with borders to them in RTF, and to the text in DOCX, as Word does in both"),
    ("report", "docx odt", "text", "some points of difference in the heights of its rows take one to the next page"),
    ("report", "rtf", "text look", "RTF has no way to say that the spaces of justified lines may shrink"),
    ("changes", "html", "text", "the changes are written as accepted"),
    ("chart equation group shapes object-tools watermark", "html", "text", "it has only the text, the lists and the tables"),
    ("header-picture page report", "html", "text", "without pages there are no headers, nor numbers in the table of contents"),
    ("fields", "html", "text", "nor the number of the page, and the name of the file is that of the document"),
    ("letters", "html", "text", "the capitals and the spaced letters are in its style, and LibreOffice shows some of them"),
    ("group shapes object-tools diagrams", "rtf", "text look pages", "a shape is made as small as its text"),
    ("linked-picture", "docx odt xlsx ods pptx odp odg", "text look", "a picture that cannot be reached leaves its place empty, without saying where it is"),
];

/// The same, of what we show once LibreOffice has opened it and saved it again.
const KNOWN_AGAIN: &[(&str, &str, &str, &str)] = &[
    ("fields", "pptx", "text", "the author is whoever uses LibreOffice, nobody here"),
    ("everything", "pptx odp odg", "text look", "the lengths and the patterns, as in their own samples"),
    ("dimension", "odg", "text", "a length may change in its last digit"),
    ("more-looks", "pptx", "look", "it has not all the patterns, and puts another"),
    ("charts", "xlsx", "look", "the columns are saved a little narrower"),
    ("surface", "xlsx ods", "text look", "there are no surfaces: they are saved as what they were shown as"),
    ("diagrams", "xlsx", "look", "the elbows and the curves of its connectors go another way"),
    ("charts diagrams pictures", "ods", "text look", "the rows of height fitted again move what goes below"),
    ("pivot pivot-compact pivot-chart-slicers slicers", "xlsx", "text look", "the pivot table is made again and there are no slicers"),
    ("text-box", "docx", "look", "it is saved as high as its text, as it is shown there"),
    ("envelope", "docx odt", "pages text look", "the last line of the envelope is no longer the smallest, and does not fit"),
    ("envelope sections page", "rtf", "pages text look", "the columns and the background are lost, and RTF has no paper as large as that envelope"),
    ("shapes group object-tools diagrams", "rtf", "pages text look", "the text of a shape is saved as that of a WordArt, with its size"),
    ("notes report", "rtf", "pages text look", "the notes at the end have a page of their own, and the headings of a table are not repeated"),
    ("picture-looks picture-watermark watermark", "rtf", "look", "a picture is no longer washed out or mirrored, and a watermark is in another place"),
    ("linked-picture", "docx odt xlsx ods pptx odp odg", "text look", "the address is written from the folder of the document, and lost in XLSX and PPTX"),
];

/// What LibreOffice shows of what we save or, with `again`, what we show once it has saved it.
fn seen(p: &Program, again: bool) {
    if !["soffice", "pdftotext", "pdftoppm"].into_iter().all(tool) {
        eprintln!("no LibreOffice or poppler: skipped");
        return;
    }
    let title = format!("{}-{}", if again { "again" } else { "seen" }, p.name);
    let temp = testdir::TempDir::new(&title);
    let keep = std::env::var_os("INTEROP_KEEP").map(|d| PathBuf::from(d).join(&title));
    let dir = keep.as_deref().unwrap_or(&temp);
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join("lo")).unwrap();
    let only = std::env::var("INTEROP_ONLY").ok();
    let samples: Vec<Sample> = (p.samples)().into_iter().filter(|s| s.name != "everything" || p.name == "impress" || p.name == "draw").filter(|s| only.as_ref().is_none_or(|o| o.split(',').any(|x| x == s.name))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let saved = std::sync::Mutex::new(vec![]);
    // All of them in one document or workbook move one another from page to page.
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let Some(x) = samples.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                let from = dir.join(format!("{}.{}", x.name, p.own));
                std::fs::write(&from, if p.own == "odg" { odf::slides::from_pptx_drawing(&x.ooxml).unwrap().bytes } else { x.ooxml.clone() }).unwrap();
                rustyoffice::pdf_as_on_screen(&from, &dir.join(format!("{}.ours.pdf", x.name))).unwrap_or_else(|e| panic!("{}: {e}", x.name));
                for ext in p.formats {
                    let to = dir.join(format!("{}-{ext}.{ext}", x.name));
                    let lost = rustyoffice::convert(&from, &to, false).unwrap_or_else(|e| panic!("{} in {ext}: {e}", x.name));
                    saved.lock().unwrap().push((x.name, *ext, to, lost));
                }
            });
        }
    });
    let mut saved = saved.into_inner().unwrap();
    saved.sort();
    let files: Vec<PathBuf> = saved.iter().map(|x| x.2.clone()).collect();
    let out = dir.join("lo");
    if again {
        let back = dir.join("back");
        for ext in p.formats {
            let some: Vec<PathBuf> = files.iter().filter(|f| f.extension().is_some_and(|e| e == *ext)).cloned().collect();
            libreoffice(dir, ext, &back, &some);
        }
        for f in &files {
            let f = back.join(f.file_name().unwrap());
            if f.exists() {
                rustyoffice::pdf_as_on_screen(&f, &out.join(f.with_extension("pdf").file_name().unwrap())).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            }
        }
    } else {
        libreoffice(dir, "pdf", &out, &files);
    }
    let known_ones = if again { KNOWN_AGAIN } else { KNOWN };
    let mut bad = vec![];
    let mut used = vec![false; known_ones.len()];
    for (name, ext, file, lost) in &saved {
        let theirs = out.join(file.with_extension("pdf").file_name().unwrap());
        let known = |what: &str| known_ones.iter().position(|k| k.0.split(' ').any(|x| x == *name) && k.1.split(' ').any(|x| x == *ext) && k.2.split(' ').any(|x| x == what));
        if let (false, Some(k)) = (theirs.exists(), known("open")) {
            used[k] = true;
            continue;
        }
        if !theirs.exists() {
            bad.push(format!("{name} in {ext}: LibreOffice does not open it"));
            continue;
        }
        for (what, e) in differences(&dir.join(format!("{name}.ours.pdf")), &theirs, &out) {
            if let Some(k) = known(what) {
                used[k] = true;
                continue;
            }
            // What is lost and said is not a fault, but it is told.
            if lost.is_empty() {
                bad.push(format!("{name} in {ext}: {e}"));
            } else {
                eprintln!("{name} in {ext}: {e}; says: {}", lost.join("; "));
            }
        }
    }
    let formats = |k: &str| k.split(' ').any(|x| p.formats.contains(&x));
    for (k, _) in known_ones.iter().zip(&used).filter(|(k, u)| !**u && only.is_none() && formats(k.1)) {
        eprintln!("no longer different: {} in {}: {}", k.0, k.1, k.2);
    }
    assert!(bad.is_empty(), "{} things LibreOffice shows in another way:\n{}", bad.len(), bad.join("\n"));
}
/// They must be asked for: `cargo test -p interop --test seen -- --ignored`. With
/// `INTEROP_KEEP=folder` the files stay there, and `INTEROP_ONLY=charts,shapes` tries only those.
#[test]
#[ignore]
fn libreoffice_shows_what_writer_saves() {
    seen(&PROGRAMS[0], false);
}
#[test]
#[ignore]
fn libreoffice_shows_what_calc_saves() {
    seen(&PROGRAMS[1], false);
}
#[test]
#[ignore]
fn libreoffice_shows_what_impress_saves() {
    seen(&PROGRAMS[2], false);
}
#[test]
#[ignore]
fn libreoffice_shows_what_draw_saves() {
    seen(&PROGRAMS[3], false);
}
#[test]
#[ignore]
fn writer_shows_what_libreoffice_saves_again() {
    seen(&PROGRAMS[0], true);
}
#[test]
#[ignore]
fn calc_shows_what_libreoffice_saves_again() {
    seen(&PROGRAMS[1], true);
}
#[test]
#[ignore]
fn impress_shows_what_libreoffice_saves_again() {
    seen(&PROGRAMS[2], true);
}
#[test]
#[ignore]
fn draw_shows_what_libreoffice_saves_again() {
    seen(&PROGRAMS[3], true);
}
#[test]
#[ignore]
fn libreoffice_reads_the_words_of_a_web_page() {
    seen(&PROGRAMS[4], false);
}

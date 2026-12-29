//! Chapters cut or copied with their page section, saved as DOCX and as ODT: each word is on the
//! page that it should, here and in LibreOffice.
use document::edit::{Editor, TextPos};
use document::Section;
use ooxml::Package;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}
/// How the page of each word is, and its header.
fn words(e: &Editor) -> BTreeMap<String, Vec<String>> {
    let page = |s: &Section| {
        let mut h = String::new();
        document::paragraphs(s.headers[0].as_deref().map_or(&[], |v| &v[..]), &mut |p| h += &p.text());
        format!("{:.0}x{:.0} {:.0} {} {h}", s.width, s.height, s.margin[1], s.columns)
    };
    let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in &e.doc.sections {
        document::paragraphs(&s.blocks, &mut |p| p.text().split_whitespace().for_each(|w| m.entry(w.to_string()).or_default().push(page(s))));
    }
    m
}
/// A document of several sections, of one to three paragraphs each, and the section of each paragraph.
fn document(g: &mut Rng) -> (Vec<u8>, Vec<usize>) {
    let mut q = Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let (n, mut body, mut of) = (3 + g.below(3), String::new(), vec![]);
    for k in 0..n {
        let (w, h) = [(11906, 16838), (16838, 11906), (8391, 11906)][g.below(3)];
        let mut heads = String::new();
        if g.below(2) == 0 {
            let x = format!("<w:hdr xmlns:w=\"{W}\"><w:p><w:r><w:t>head{k}</w:t></w:r></w:p></w:hdr>");
            let id = ooxml::parts::add_part(&mut q, "word/document.xml", &format!("word/head{k}.xml"), x.into_bytes(), "header", "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml").unwrap();
            heads = format!("<w:headerReference w:type=\"default\" r:id=\"{id}\"/>");
        }
        let cols = ["", "", "<w:cols w:num=\"2\" w:space=\"500\"/>"][g.below(3)];
        let s = format!("<w:sectPr>{heads}<w:type w:val=\"nextPage\"/><w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"1400\" w:right=\"1000\" w:bottom=\"1400\" w:left=\"1000\" w:header=\"700\" w:footer=\"700\" w:gutter=\"0\"/>{cols}</w:sectPr>");
        let m = 1 + g.below(3);
        for i in 0..m {
            let end = if i + 1 == m && k + 1 < n { format!("<w:pPr>{s}</w:pPr>") } else { String::new() };
            body += &format!("<w:p>{end}<w:r><w:t xml:space=\"preserve\"> w{0} x{0} </w:t></w:r></w:p>", of.len());
            of.push(k);
        }
        if k + 1 == n {
            body += &s;
        }
    }
    q.set("word/document.xml", format!("<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\"><w:body>{body}</w:body></w:document>").into_bytes());
    (q.write().unwrap(), of)
}
fn place(e: &Editor, i: usize, inside: bool) -> TextPos {
    let mut p = e.start().p;
    while !e.logical(p).contains(&format!(" w{i} ")) {
        p = e.neighbor(p, 1).unwrap();
    }
    let k = e.logical(p).find(&format!(" w{i} ")).unwrap();
    TextPos { p, i: if inside { k + format!(" w{i} ").len() } else { k } as u32 }
}
/// A document where whole sections have been moved or copied, and how each word has to be.
fn moved(seed: u64, from_odt: bool) -> (String, Editor, BTreeMap<String, Vec<String>>) {
    let mut g = Rng(seed + 1);
    let (b, of) = document(&mut g);
    let b = if from_odt { odf::text::to_docx(&odf::text::from_docx(&b).unwrap().bytes).unwrap().bytes } else { b };
    let mut e = Editor::new(b).unwrap();
    let n = of[of.len() - 1] + 1;
    let first = |k: usize| of.iter().position(|x| *x == k).unwrap();
    let a = g.below(n - 1);
    let z = a + 1 + g.below(n - 1 - a);
    let (from, to) = (first(a), first(z));
    let mut must = words(&e);
    let s = (place(&e, from, false), place(&e, to, false));
    let clip = e.copy(s).unwrap();
    let cut = g.below(2) == 0;
    if cut {
        e.delete(s).unwrap();
    } else {
        (from..to).flat_map(|i| [format!("w{i}"), format!("x{i}")]).for_each(|w| {
            let v = must.get_mut(&w).unwrap();
            v.push(v[0].clone());
        });
    }
    let spots: Vec<usize> = (0..of.len()).filter(|i| !(from..to).contains(i)).collect();
    let d = spots[g.below(spots.len())];
    let inside = g.below(2) == 0;
    let p = place(&e, d, inside);
    e.paste((p, p), &clip).unwrap();
    (format!("{seed}: sections {a}-{z} to {d} {inside}, cut {cut}, from ODT {from_odt}, {of:?}"), e, must)
}

#[test]
fn moved_sections_are_saved() {
    let rounds: u64 = std::env::var("SECTIONS").ok().and_then(|v| v.parse().ok()).unwrap_or(60);
    for seed in 0..rounds {
        for from_odt in [false, true] {
            let (what, mut e, must) = moved(seed, from_odt);
            assert_eq!(words(&e), must, "{what}");
            let b = e.bytes().unwrap();
            interop::strict::check(&what, &b);
            assert_eq!(words(&Editor::new(b.clone()).unwrap()), must, "{what}, DOCX");
            let odt = odf::text::from_docx(&b).unwrap().bytes;
            let back = odf::text::to_docx(&odt).unwrap().bytes;
            assert_eq!(words(&Editor::new(back).unwrap()), must, "{what}, ODT");
        }
    }
}

/// LibreOffice puts each word on a page of the size that we say.
#[test]
#[ignore = "opens LibreOffice"]
fn moved_sections_in_libreoffice() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sections-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut files, mut all) = (vec![], vec![]);
    for seed in 0..20 {
        let (what, mut e, must) = moved(seed, false);
        let b = e.bytes().unwrap();
        for (ext, b) in [("docx", b.clone()), ("odt", odf::text::from_docx(&b).unwrap().bytes)] {
            // Each in its folder: the PDF is only called as the document.
            let f = dir.join(format!("s{seed}-{ext}.{ext}"));
            std::fs::write(&f, b).unwrap();
            files.push(f.clone());
            all.push((format!("{what}, {ext}"), f.with_extension("pdf"), must.clone()));
        }
    }
    let done = Command::new("timeout")
        .args(["-k", "5", "300", "soffice", &format!("-env:UserInstallation=file://{}", dir.join("profile").display()), "--headless", "--norestore", "--convert-to", "pdf", "--outdir"])
        .arg(&dir)
        .args(&files)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(done.success());
    let mut wrong = vec![];
    for (what, pdf, must) in all {
        let o = Command::new("pdftotext").arg("-bbox").arg(&pdf).arg("-").output().unwrap().stdout;
        let mut seen: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut size = String::new();
        for l in String::from_utf8_lossy(&o).lines().map(str::trim) {
            let attr = |n: &str| l.split(&format!("{n}=\"")).nth(1).and_then(|r| r.split('"').next()).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
            if l.starts_with("<page ") {
                size = format!("{:.0}x{:.0}", attr("width"), attr("height"));
            } else if let Some(w) = l.split('>').nth(1).and_then(|w| w.split('<').next()).filter(|w| l.starts_with("<word") && !w.starts_with("head")) {
                seen.entry(w.to_string()).or_default().push(size.clone());
            }
        }
        let must: BTreeMap<String, Vec<String>> = must.into_iter().map(|(w, v)| (w, v.iter().map(|p| p.split(' ').next().unwrap().to_string()).collect())).collect();
        if seen != must {
            wrong.push(format!("{what}\n  here {must:?}\n  there {seen:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

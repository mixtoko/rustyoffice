use super::super::super::tests::Bench;
use super::*;
use crate::ui::dialog::Act;
use ::image::{Rgba, RgbaImage};
use ooxml::Package;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RED: u32 = 0xFF1020;

fn png() -> Vec<u8> {
    render::image_write::png_of(&RgbaImage::from_pixel(60, 30, Rgba([0xFF, 0x10, 0x20, 255])).into()).unwrap()
}
fn change(q: &mut Package, part: &str, from: &str, to: &str) {
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    assert!(x.contains(from), "{part}: {x}");
    q.set(part, x.replacen(from, to, 1).into_bytes());
}
/// Makes the picture of `part` a link to that target.
fn link(b: Vec<u8>, part: &str, target: &str) -> Vec<u8> {
    let mut q = Package::from_bytes(b).unwrap();
    let id = q.relationships(part).into_iter().find(|r| r.1.kind == "image").unwrap().0;
    change(&mut q, part, &format!("r:embed=\"{id}\""), "r:link=\"out\"");
    let (dir, name) = part.rsplit_once('/').unwrap();
    change(&mut q, &format!("{dir}/_rels/{name}.rels"), "</Relationships>", &format!("<Relationship Id=\"out\" Type=\"{REL}/image\" Target=\"{target}\" TargetMode=\"External\"/></Relationships>"));
    q.write().unwrap()
}
fn word(target: &str) -> Vec<u8> {
    let mut b = Bench::new();
    b.app.new_document();
    b.paint();
    b.app.edit_word(|e, s| e.insert_image(s, png(), "png", 60, 30));
    let v = b.app.writer_editor(|e| e.bytes().unwrap()).unwrap();
    link(v, "word/document.xml", target)
}
fn slides(target: &str) -> Vec<u8> {
    let mut b = Bench::new();
    b.app.new_presentation();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.insert_image(0, png(), "png", 60, 30).unwrap();
    link(e.bytes().unwrap(), "ppt/slides/slide1.xml", target)
}
fn sheet(target: &str) -> Vec<u8> {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.paint();
    b.app.edit(|e, v| e.insert_image(&mut v.workbook, 0, (1, 1), png(), "png", (60, 30))).unwrap();
    let t = &mut b.app.tabs[0];
    let View::Sheet(v) = &t.view else { panic!() };
    link(t.editor.as_mut().unwrap().bytes(&v.workbook).unwrap(), "xl/drawings/drawing1.xml", target)
}
fn open(dir: &Path, name: &str, bytes: &[u8]) -> Bench {
    let f = dir.join(name);
    std::fs::write(&f, bytes).unwrap();
    let mut b = Bench::new();
    b.app.open(f);
    b.wait();
    b.paint();
    b
}
fn red(b: &mut Bench) -> usize {
    b.paint();
    (0..600).flat_map(|y| (0..900).map(move |x| (x, y))).filter(|p| b.pixel(p.0, p.1) & 0xFF_FFFF == RED).count()
}
fn ask(b: &mut Bench) {
    b.app.make(Action::Shared(Cmd::LinkedPictures));
    b.paint();
}
fn accept(b: &mut Bench) {
    b.app.dialog_action(Act::Accept);
    b.wait_for(|e| matches!(e, Event::Brought(m) if matches!(*m.2, Read::Pictures(_))));
    b.paint();
}
fn note(b: &Bench) -> String {
    b.app.tabs[0].note.clone().unwrap_or_default()
}

#[test]
fn they_are_seen_only_after_asking_and_only_this_time() {
    let dir = testdir::TempDir::new("linked-pictures");
    std::fs::write(dir.join("a b.png"), png()).unwrap();
    for (name, bytes) in [("t.docx", word("a%20b.png")), ("t.pptx", slides("a%20b.png")), ("t.xlsx", sheet("a%20b.png"))] {
        let mut b = open(&dir, name, &bytes);
        assert_eq!(red(&mut b), 0, "{name}: not by itself");
        ask(&mut b);
        assert!(b.app.dialog.is_some(), "{name}: {}", note(&b));
        assert_eq!(red(&mut b), 0, "{name}: nor by asking");
        b.app.dialog_action(Act::Cancel);
        assert_eq!(red(&mut b), 0, "{name}");
        ask(&mut b);
        accept(&mut b);
        assert!(b.app.dialog.is_none(), "{name}");
        assert_eq!(note(&b), "1 imagen cargada", "{name}");
        assert!(red(&mut b) > 200, "{name}");
        // The document is the same, and does not have it inside.
        assert!(!b.app.tabs[0].is_modified(), "{name}");
        // Another one of the same file asks again.
        assert_eq!(red(&mut open(&dir, name, &bytes)), 0, "{name}");
    }
}
#[test]
fn what_is_not_a_picture_of_this_computer_is_not_read() {
    let dir = testdir::TempDir::new("linked-refused");
    std::fs::write(dir.join("text.png"), "not a picture").unwrap();
    std::fs::write(dir.join("good.png"), png()).unwrap();
    std::fs::write(dir.join("program.png"), "#!/bin/sh\n").unwrap();
    std::fs::write(dir.join("t.svg"), "<svg/>").unwrap();
    std::fs::create_dir(dir.join("folder.png")).unwrap();
    let mut all = vec!["http://127.0.0.1:9/a.png", "file://server/a.png", "\\\\server\\a.png", "//server/a.png", "/dev/zero", "/proc/self/environ", "missing.png", "program.png", "folder.png", "t.svg", "t.docx"];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero.png")).unwrap();
        std::os::unix::fs::symlink("/proc/self/environ", dir.join("proc.png")).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(dir.join("pipe.png")).status().unwrap().success());
        all.extend(["zero.png", "proc.png", "pipe.png"]);
    }
    for t in all {
        let mut b = open(&dir, "t.docx", &word(t));
        ask(&mut b);
        assert!(b.app.dialog.is_some(), "{t}");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.brought.busy.is_none(), "{t}");
    }
    // One that only seems to be, and one that is another file by the time that it is read.
    let mut b = open(&dir, "t.docx", &word("text.png"));
    ask(&mut b);
    accept(&mut b);
    assert!(b.app.dialog.as_ref().unwrap().note.as_deref().unwrap().starts_with("Ninguno"));
    #[cfg(unix)]
    {
        let mut b = open(&dir, "t.docx", &word("later.png"));
        std::fs::write(dir.join("later.png"), png()).unwrap();
        ask(&mut b);
        std::fs::remove_file(dir.join("later.png")).unwrap();
        std::os::unix::fs::symlink(dir.join("good.png"), dir.join("later.png")).unwrap();
        accept(&mut b);
        assert!(b.app.dialog.is_some() && red(&mut b) == 0);
    }
}
/// Every path is seen whole before any of them is read, in as many questions as it takes.
#[test]
fn many_are_asked_about_little_by_little() {
    let dir = testdir::TempDir::new("linked-many");
    let mut bytes = Package::from_bytes(word("p0.png")).unwrap();
    let more: String = (1..30).map(|i| format!("<Relationship Id=\"m{i}\" Type=\"{REL}/image\" Target=\"p{i}.png\" TargetMode=\"External\"/>")).collect();
    change(&mut bytes, "word/_rels/document.xml.rels", "</Relationships>", &(more + "</Relationships>"));
    (0..30).for_each(|i| std::fs::write(dir.join(format!("p{i}.png")), png()).unwrap());
    let mut b = open(&dir, "t.docx", &bytes.write().unwrap());
    ask(&mut b);
    let mut asked = 1;
    b.app.dialog_action(Act::Accept);
    while b.app.brought.busy.is_none() {
        assert_eq!(red(&mut b), 0);
        b.app.dialog_action(Act::Accept);
        asked += 1;
    }
    b.wait_for(|e| matches!(e, Event::Brought(m) if matches!(*m.2, Read::Pictures(_))));
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    assert_eq!(note(&b), "30 imágenes cargadas");
    let seen = red(&mut b);
    assert!(asked >= 5 && seen > 200, "{asked} {seen}");
}
#[test]
fn without_any_it_says_so() {
    let mut b = Bench::new();
    b.app.new_document();
    b.paint();
    ask(&mut b);
    assert!(b.app.dialog.is_none() && note(&b).starts_with("Este documento no tiene"));
}

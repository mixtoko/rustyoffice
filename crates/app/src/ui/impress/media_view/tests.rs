use super::*;
use crate::ui::tests::Bench;

const SOUND: &[u8] = b"ID3 not really a sound";
const FILM: &[u8] = b"\0\0\0\x18ftypmp42 not really a film";

/// A blank presentation with a sound clip on its first slide.
fn with_sound() -> Vec<u8> {
    with_sound_at("../media/media1.mp3\"")
}
/// The same, with the link of the sound going to `target` (its attributes after the target).
fn with_sound_at(target: &str) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
    let change = |q: &mut ooxml::Package, n: &str, de: &str, a: &str| {
        let s = String::from_utf8(q.part(n).unwrap()).unwrap().replacen(de, a, 1);
        q.set(n, s.into_bytes());
    };
    let pic = "<p:pic><p:nvPicPr><p:cNvPr id=\"40\" name=\"Sonido\"/><p:cNvPicPr/><p:nvPr><a:audioFile r:link=\"rId90\"/></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId92\"/></p:blipFill><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:spPr></p:pic>";
    change(&mut q, "ppt/slides/slide1.xml", "</p:spTree>", &format!("{pic}</p:spTree>"));
    change(&mut q, "ppt/slides/_rels/slide1.xml.rels", "</Relationships>", &format!("<Relationship Id=\"rId90\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/audio\" Target=\"{target}/><Relationship Id=\"rId92\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image9.png\"/></Relationships>"));
    q.set("ppt/media/media1.mp3", SOUND.to_vec());
    q.set("ppt/media/image9.png", b"\x89PNG\r\n\x1a\n".to_vec());
    q.write().unwrap()
}
/// A film in the place of the sound.
fn with_film() -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(with_sound_at("../media/media1.mp4\"")).unwrap();
    for (n, de, a) in [("ppt/slides/slide1.xml", "audioFile", "videoFile"), ("ppt/slides/_rels/slide1.xml.rels", "relationships/audio", "relationships/video")] {
        let s = String::from_utf8(q.part(n).unwrap()).unwrap().replace(de, a);
        q.set(n, s.into_bytes());
    }
    q.set("ppt/media/media1.mp4", FILM.to_vec());
    q.write().unwrap()
}

#[test]
fn a_click_on_a_clip_in_the_show_plays_it() {
    let mut b = Bench::new();
    // The file stays while the test runs: the editor reads it again.
    let tmp = testdir::TempDir::new("media-view");
    let p = tmp.join("film.pptx");
    std::fs::write(&p, with_film()).unwrap();
    b.app.open(p.clone());
    b.wait();
    assert_eq!(b.app.make(Action::Present), Some(WindowCommand::Fullscreen(true)));
    let mut px = vec![0u32; 800 * 450];
    let mut l = Canvas::new(&mut px, 800, 450);
    b.app.paint_show(&mut l, 800, 450, 1.);
    // The clip is at the top left corner, 100 pt wide on a 960 pt slide.
    let r = b.app.show_click(40., 40.);
    let Some(WindowCommand::OpenExternal(f)) = r else { panic!("{r:?}") };
    assert_eq!(std::fs::read(&f).unwrap(), FILM);
    assert!(f.ends_with(".mp4"));
    // Elsewhere, the show goes on.
    assert_ne!(b.app.show_click(600., 300.), Some(WindowCommand::OpenExternal(f)));
    std::fs::remove_file(p).unwrap();
}

#[test]
fn external_links_are_never_clips() {
    // Neither a file elsewhere on disk nor a web address is read or opened.
    for t in ["file:///etc/passwd\" TargetMode=\"External\"", "https://example.com/x.mp3\" TargetMode=\"External\"", "../../../../etc/passwd\""] {
        let mut e = presentation::edit::Editor::new(with_sound_at(t)).unwrap();
        assert!(e.media(0).is_empty(), "{t}");
    }
    let mut e = presentation::edit::Editor::new(with_sound()).unwrap();
    assert_eq!(e.media(0).len(), 1);
}

/// In a file that was just opened, and nobody has changed, a clip is already marked; a link out of the file is not.
#[test]
fn a_file_just_opened_shows_its_marks() {
    let tmp = testdir::TempDir::new("media-marks");
    for (name, file, marks) in [("film.pptx", with_film(), 2), ("sound.pptx", with_sound(), 3), ("out.pptx", with_sound_at("https://example.com/a.mp3\" TargetMode=\"External\""), 0)] {
        let mut b = Bench::new();
        let p = tmp.join(name);
        std::fs::write(&p, file).unwrap();
        b.app.open(p);
        b.wait();
        let v = b.app.slides().unwrap();
        assert!(v.editor.is_none(), "only read");
        let mut o = vec![];
        v.media_marks(&mut o);
        assert_eq!(o.len(), marks, "{name}");
    }
}

//! What PowerPoint says of a clip and is not understood here stays with it, wherever it goes.
use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const TRACK: &str = "http://schemas.microsoft.com/office/2017/06/relationships/track";
const VTT: &[u8] = b"WEBVTT\n\n00:00.000 --> 00:02.000\nGood morning\n";

/// A slide with a film that is cut, fades, has a mark and subtitles, and a shape: their ids.
fn film() -> (Editor, u32, u32) {
    let mut e = Editor::blank();
    e.insert_media(0, b"\0\0\0\x18ftypmp42 a film".to_vec(), "mp4", "video/mp4", "a.mp4", PNG.to_vec(), (160., 90.)).unwrap();
    e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut change = |n: &str, a: &str, b: &str| {
        let s = String::from_utf8(q.part(n).unwrap()).unwrap();
        assert!(s.contains(a), "{n}: {a}");
        q.set(n, s.replacen(a, b, 1).into_bytes());
    };
    let slide = String::from_utf8(Package::from_bytes(e.bytes().unwrap()).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let from = slide.find("<p14:media").unwrap();
    let media = &slide[from..from + slide[from..].find("/>").unwrap() + 2];
    let more = "><p14:trim st=\"500\" end=\"250\"/><p14:fade in=\"300\" out=\"700\"/><p14:bmkLst><p14:bmk name=\"Mark 1\" time=\"1200\"/></p14:bmkLst><p14:extLst><p:ext uri=\"{E8D4D0C6-0000-4000-8000-000000000001}\"><p173:tracksInfo xmlns:p173=\"http://schemas.microsoft.com/office/powerpoint/2017/3/main\" displayLoc=\"media\"><p173:trackLst><p173:track id=\"{E8D4D0C6-0000-4000-8000-000000000002}\" label=\"English\" lang=\"en\" r:embed=\"rId77\"/></p173:trackLst></p173:tracksInfo></p:ext></p14:extLst></p14:media>";
    change("ppt/slides/slide1.xml", media, &media.replace("/>", more));
    change("ppt/slides/_rels/slide1.xml.rels", "</Relationships>", &format!("<Relationship Id=\"rId77\" Type=\"{TRACK}\" Target=\"../media/words.vtt\"/></Relationships>"));
    change("[Content_Types].xml", "<Default ", "<Default Extension=\"vtt\" ContentType=\"text/vtt\"/><Default ");
    q.set("ppt/media/words.vtt", VTT.to_vec());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let film = e.media(0)[0].shape;
    let shape = e.draw(0, &mut crate::Fonts::default()).unwrap().1.iter().map(|f| f.id).find(|i| *i != film && e.kind_of_shape(0, *i)).unwrap();
    (e, film, shape)
}
impl Editor {
    /// Whether it is a shape with no place in the layout.
    fn kind_of_shape(&mut self, i: usize, id: u32) -> bool {
        tree_of(&self.xml(i).unwrap().0.root).unwrap().elems().any(|f| f.id == id && f.is("sp") && placeholder_of(f).is_none())
    }
}
/// All of it is in slide `i` once saved, with its subtitles.
fn whole(e: &mut Editor, i: usize, films: usize, what: &str) {
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let part = e.d(i).unwrap().part.clone();
    let x = String::from_utf8(q.part(&part).unwrap()).unwrap();
    for t in ["<p14:trim st=\"500\" end=\"250\"/>", "<p14:fade in=\"300\" out=\"700\"/>", "<p14:bmk name=\"Mark 1\" time=\"1200\"/>", "displayLoc=\"media\"", "label=\"English\" lang=\"en\""] {
        assert_eq!(x.matches(t).count(), films, "{what}: {t}\n{x}");
    }
    let rels = q.relationships(&part);
    let mut seen = 0;
    for t in x.split("<p173:track ").skip(1) {
        let id = t.split(":embed=\"").nth(1).unwrap().split('"').next().unwrap();
        let r = &rels[id];
        assert!(r.kind == "track" && !r.external, "{what}: {r:?}");
        assert_eq!(q.part(&r.target).unwrap(), VTT, "{what}");
        assert_eq!(e.kind_of(&r.target).as_deref(), Some("text/vtt"), "{what}");
        seen += 1;
    }
    assert_eq!((seen, e.media(i).len()), (films, films), "{what}");
}

#[test]
fn what_is_not_understood_of_a_clip_stays() {
    let (mut e, film, shape) = film();
    // Something else of its slide, and the clip itself.
    e.set_boxes(0, &[(shape, [20., 20., 60., 60.])]).unwrap();
    whole(&mut e, 0, 1, "another shape");
    e.set_boxes(0, &[(film, [300., 100., 200., 100.])]).unwrap();
    e.set_crop(0, film, [0.1, 0., 0., 0.], [300., 100., 200., 100.]).unwrap();
    e.set_media_play(0, film, &MediaPlay { start: MediaStart::Auto, looping: true, ..Default::default() }).unwrap();
    whole(&mut e, 0, 1, "the clip");
    let g = e.group_shapes(0, &[(shape, [20., 20., 60., 60.]), (film, [300., 100., 200., 100.])]).unwrap();
    whole(&mut e, 0, 1, "in a group");
    e.duplicate(0).unwrap();
    whole(&mut e, 1, 1, "another slide");
    let clip = e.copy(0, &[(g, [0.; 4])]).unwrap();
    e.paste(0, &clip).unwrap();
    whole(&mut e, 0, 2, "copied");
}
#[test]
fn a_group_with_a_clip_goes_whole_to_another_presentation() {
    let (mut e, film, shape) = film();
    let g = e.group_shapes(0, &[(shape, [20., 20., 60., 60.]), (film, [300., 100., 200., 100.])]).unwrap();
    let clip = e.copy(0, &[(g, [0.; 4])]).unwrap();
    let b = e.clip_bytes(0, &clip).unwrap();
    let mut o = Editor::blank();
    assert_eq!(o.paste_bytes(0, &b).unwrap().len(), 1);
    whole(&mut o, 0, 1, "pasted");
    let c = o.media(0);
    assert_eq!(o.media_bytes(&c[0].part).unwrap(), b"\0\0\0\x18ftypmp42 a film");
    let films = |e: &mut Editor| Package::from_bytes(e.bytes().unwrap()).unwrap().names().filter(|n| n.ends_with(".mp4")).count();
    assert_eq!(films(&mut o), 1, "the film goes once");
    // A whole slide, too.
    let mut o = Editor::blank();
    let new = o.import_slides(&mut e, &[0], 1, false).unwrap();
    whole(&mut o, new[0], 1, "with its slide");
}
#[test]
fn every_kind_of_clip_can_be_pasted_elsewhere() {
    for (ext, mime) in [("3gp", "video/3gpp"), ("avi", "video/x-msvideo"), ("wmv", "video/x-ms-wmv"), ("mkv", "video/x-matroska"), ("mpg", "video/mpeg"), ("ogv", "video/ogg"), ("wma", "audio/x-ms-wma"), ("ogg", "audio/ogg"), ("opus", "audio/opus"), ("aac", "audio/aac"), ("flac", "audio/flac"), ("aiff", "audio/aiff"), ("mid", "audio/midi")] {
        let mut e = Editor::blank();
        let id = e.insert_media(0, b"a clip".to_vec(), ext, mime, "a", PNG.to_vec(), (160., 90.)).unwrap();
        let clip = e.copy(0, &[(id, [0.; 4])]).unwrap();
        let b = e.clip_bytes(0, &clip).unwrap();
        let mut o = Editor::blank();
        assert_eq!(o.paste_bytes(0, &b).map(|v| v.len()), Ok(1), "{ext}");
        let c = o.media(0).remove(0);
        assert_eq!((o.kind_of(&c.part).as_deref(), c.video), (Some(mime), mime.starts_with("video")));
    }
}
#[test]
fn the_subtitles_go_with_a_clip_that_is_deleted() {
    let (mut e, film, _) = film();
    e.delete_shapes(0, &[film]).unwrap();
    let q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    assert!(q.names().all(|n| !n.ends_with(".vtt") && !n.ends_with(".mp4")), "{:?}", q.names().collect::<Vec<_>>());
}

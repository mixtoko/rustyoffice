use super::super::{to_pptx, from_pptx};
use presentation::edit::Editor;
use std::io::{Cursor, Read, Write};

const VIDEO: &[u8] = b"\x00\x00\x00\x18ftypmp42 not really a video";

/// A blank presentation whose first slide has a video with its poster frame.
fn with_video() -> Vec<u8> {
    let base = Editor::blank().bytes().unwrap();
    let mut z = zip::ZipArchive::new(Cursor::new(base)).unwrap();
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for k in 0..z.len() {
        let mut f = z.by_index(k).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        let mut s = String::from_utf8_lossy(&b).to_string();
        if n == "ppt/slides/slide1.xml" {
            let pic = "<p:pic><p:nvPicPr><p:cNvPr id=\"40\" name=\"Video 1\"><a:hlinkClick r:id=\"\" action=\"ppaction://media\"/></p:cNvPr><p:cNvPicPr/><p:nvPr><a:videoFile r:link=\"rId90\"/><p:extLst><p:ext uri=\"{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}\"><p14:media xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" r:embed=\"rId91\"/></p:ext></p:extLst></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId92\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"1270000\" y=\"1270000\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>";
            s = s.replacen("</p:spTree>", &format!("{pic}</p:spTree>"), 1);
        } else if n == "ppt/slides/_rels/slide1.xml.rels" {
            s = s.replacen("</Relationships>", "<Relationship Id=\"rId90\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/video\" Target=\"../media/media1.mp4\"/><Relationship Id=\"rId91\" Type=\"http://schemas.microsoft.com/office/2007/relationships/media\" Target=\"../media/media1.mp4\"/><Relationship Id=\"rId92\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image9.png\"/></Relationships>", 1);
        } else if n == "[Content_Types].xml" {
            s = s.replacen("<Default ", "<Default Extension=\"mp4\" ContentType=\"video/mp4\"/><Default ", 1);
        }
        w.start_file(n, o).unwrap();
        w.write_all(if s.len() == b.len() && s.as_bytes() == b { &b } else { s.as_bytes() }).unwrap();
    }
    w.start_file("ppt/media/media1.mp4", o).unwrap();
    w.write_all(VIDEO).unwrap();
    w.start_file("ppt/media/image9.png", o).unwrap();
    w.write_all(b"\x89PNG\r\n\x1a\n").unwrap();
    w.finish().unwrap().into_inner()
}

#[test]
fn videos_survive_odp_both_ways() {
    let pptx = with_video();
    let mut e = Editor::new(pptx.clone()).unwrap();
    let clips = e.media(0);
    assert_eq!(clips.len(), 1);
    assert!(clips[0].video && clips[0].bbox == [100., 100., 200., 100.], "{clips:?}");
    assert_eq!(e.media_bytes(&clips[0].part).unwrap(), VIDEO);
    let odp = from_pptx(&pptx).unwrap();
    if let Some(d) = std::env::var_os("ODF_VOLCAR") {
        std::fs::write(std::path::Path::new(&d).join("video.pptx"), &pptx).unwrap();
        std::fs::write(std::path::Path::new(&d).join("video.odp"), &odp.bytes).unwrap();
    }
    let mut z = zip::ZipArchive::new(Cursor::new(&odp.bytes)).unwrap();
    let mut c = String::new();
    z.by_name("content.xml").unwrap().read_to_string(&mut c).unwrap();
    assert!(c.contains("<draw:plugin") && c.contains("draw:mime-type=\"application/vnd.sun.star.media\""), "{c}");
    let mut m = String::new();
    z.by_name("META-INF/manifest.xml").unwrap().read_to_string(&mut m).unwrap();
    assert!(m.contains("video/mp4"), "{m}");
    assert!(!odp.warnings.iter().any(|a| a.contains("vídeo")), "{:?}", odp.warnings);
    // And back: the clip is still a video with its file.
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    let clips = f.media(0);
    assert_eq!(clips.len(), 1, "the clip comes back from ODP");
    assert!(clips[0].video);
    assert_eq!(f.media_bytes(&clips[0].part).unwrap(), VIDEO);
}

/// How every clip of a presentation plays, and the effects of its first slide.
fn played(b: Vec<u8>) -> (Vec<presentation::edit::MediaPlay>, Vec<Vec<presentation::animation::Effect>>) {
    let mut e = Editor::new(b).unwrap();
    let c = e.media(0);
    (c.iter().map(|c| e.media_play(0, c.shape)).collect(), e.effects(0).iter().map(|c| c.iter().map(|a| a.effect).collect()).collect())
}

#[test]
fn how_clips_play_goes_both_ways() {
    use presentation::animation::{Call, Effect, Start};
    use presentation::edit::{MediaPlay, MediaStart, ALL_SLIDES};
    let mut e = Editor::new(with_video()).unwrap();
    let film = e.media(0)[0].shape;
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    let song = e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "song.mp3", png.clone(), (100., 60.)).unwrap();
    // One that only loops when clicked, without any effect.
    let other = e.insert_media(0, b"ID3 another".to_vec(), "mp3", "audio/mpeg", "other.mp3", png, (100., 60.)).unwrap();
    let shape = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    e.set_effect(0, &[shape], Some((Effect::Fade, false))).unwrap();
    e.set_media_play(0, song, &MediaPlay { start: MediaStart::Auto, looping: true, slides: ALL_SLIDES, hide: true }).unwrap();
    e.set_media_play(0, film, &MediaPlay { start: MediaStart::Effect(Start::AfterPrevious), ..Default::default() }).unwrap();
    e.set_media_play(0, other, &MediaPlay { looping: true, slides: 3, ..Default::default() }).unwrap();
    let pptx = e.bytes().unwrap();
    let want = played(pptx.clone());
    assert_eq!(want.1, [vec![Effect::Media(Call::Play)], vec![Effect::Fade, Effect::Media(Call::Play)]]);
    let odp = from_pptx(&pptx).unwrap();
    assert!(!odp.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", odp.warnings);
    let mut z = zip::ZipArchive::new(Cursor::new(&odp.bytes)).unwrap();
    let mut c = String::new();
    z.by_name("content.xml").unwrap().read_to_string(&mut c).unwrap();
    assert!(c.contains("anim:command=\"play\"") && c.contains("presentation:preset-class=\"media-call\" presentation:preset-id=\"ooo-media-start\""), "{c}");
    assert!(c.contains("draw:name=\"Loop\" draw:value=\"true\""), "{c}");
    let back = to_pptx(&odp.bytes).unwrap();
    assert!(!back.warnings.iter().any(|a| a.contains("animaciones")), "{:?}", back.warnings);
    assert_eq!(played(back.bytes), want);
}

#[test]
fn what_libreoffice_writes_of_a_clip_is_read() {
    // As it converts them: the preset has no name.
    let base = from_pptx(&with_video()).unwrap().bytes;
    let mut z = zip::ZipArchive::new(Cursor::new(base)).unwrap();
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    for k in 0..z.len() {
        let mut f = z.by_index(k).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        if n == "content.xml" {
            let mut s = String::from_utf8(b).unwrap();
            let at = s[..s.find("<draw:plugin").unwrap()].rfind("<draw:frame").unwrap();
            s.insert_str(at + "<draw:frame".len(), " xml:id=\"clip\" draw:id=\"clip\"");
            let node = |start: &str, cmd: &str| format!("<anim:par smil:begin=\"0s\" smil:fill=\"hold\"><anim:par smil:begin=\"0s\" smil:fill=\"hold\"><anim:par smil:begin=\"0s\" smil:fill=\"hold\" presentation:node-type=\"{start}\" presentation:preset-class=\"media-call\" presentation:preset-id=\"\"><anim:command smil:dur=\"2s\" smil:fill=\"hold\" smil:targetElement=\"clip\" anim:command=\"{cmd}\"/></anim:par></anim:par></anim:par>");
            let anim = format!("<anim:par presentation:node-type=\"timing-root\"><anim:seq presentation:node-type=\"main-sequence\">{}{}{}</anim:seq><anim:audio smil:begin=\"indefinite\" smil:repeatCount=\"indefinite\"/></anim:par>", node("after-previous", "play"), node("on-click", "stop"), node("on-click", "verb"));
            let end = s.find("</draw:page>").unwrap();
            s.insert_str(s[..end].rfind("<presentation:notes").unwrap_or(end), &anim);
            b = s.into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(&b).unwrap();
    }
    let (plays, effects) = played(to_pptx(&w.finish().unwrap().into_inner()).unwrap().bytes);
    use presentation::animation::{Call, Effect};
    assert_eq!(plays[0].start, presentation::edit::MediaStart::Auto);
    assert_eq!(effects, [vec![Effect::Media(Call::Play)], vec![Effect::Media(Call::Stop)]]);
}

#[test]
fn a_clip_inside_a_group_goes_both_ways() {
    let mut e = Editor::new(with_video()).unwrap();
    let film = e.media(0)[0].clone();
    let s = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    e.group_shapes(0, &[(film.shape, film.bbox), (s, [10., 10., 50., 50.])]).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    let c = f.media(0);
    assert!(c.len() == 1 && c[0].video, "{c:?}");
    assert!(c[0].bbox.iter().zip(film.bbox).all(|(a, b)| (a - b).abs() < 0.5), "{:?}", c[0].bbox);
    assert_eq!(f.media_bytes(&c[0].part).unwrap(), VIDEO);
}

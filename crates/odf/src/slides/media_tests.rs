use super::super::{to_pptx, from_pptx};
use super::card;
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
    // How it plays goes with it.
    let how = presentation::edit::MediaPlay { start: presentation::edit::MediaStart::Auto, looping: true, ..Default::default() };
    e.set_media_play(0, film.shape, &how).unwrap();
    let s = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    e.group_shapes(0, &[(film.shape, film.bbox), (s, [10., 10., 50., 50.])]).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    let c = f.media(0);
    assert!(c.len() == 1 && c[0].video, "{c:?}");
    assert!(c[0].bbox.iter().zip(film.bbox).all(|(a, b)| (a - b).abs() < 0.5), "{:?}", c[0].bbox);
    assert_eq!(f.media_bytes(&c[0].part).unwrap(), VIDEO);
    assert_eq!(f.media_play(0, c[0].shape), how);
}

/// What is left out of a film, how it fades, its bookmarks and its subtitles.
#[test]
fn what_only_powerpoint_says_goes_both_ways() {
    const WORDS: &[u8] = b"WEBVTT\n\n00:00.000 --> 00:02.000\nGood morning\n";
    const MORE: &str = "<p14:trim st=\"500.5\" end=\"250\"/><p14:fade in=\"300\" out=\"700\"/><p14:bmkLst><p14:bmk name=\"One &amp; &lt;two&gt;\" time=\"1200\"/><p14:bmk name=\"\" time=\"0\"/></p14:bmkLst><p14:extLst><p:ext uri=\"{E8D4D0C6-0000-4000-8000-000000000001}\"><p173:tracksInfo xmlns:p173=\"http://schemas.microsoft.com/office/powerpoint/2017/3/main\" displayLoc=\"media\"><p173:trackLst><p173:track id=\"{E8D4D0C6-0000-4000-8000-000000000002}\" label=\"English, as it is\" lang=\"en\" r:embed=\"rId77\"/></p173:trackLst></p173:tracksInfo></p:ext></p14:extLst>";
    let mut q = ooxml::Package::from_bytes(with_video()).unwrap();
    let mut change = |n: &str, a: &str, b: &str| {
        let s = String::from_utf8(q.part(n).unwrap()).unwrap();
        assert!(s.contains(a), "{n}: {a}");
        q.set(n, s.replacen(a, b, 1).into_bytes());
    };
    change("ppt/slides/slide1.xml", "r:embed=\"rId91\"/>", &format!("r:embed=\"rId91\">{MORE}</p14:media>"));
    change("ppt/slides/slide1.xml", "<a:blip r:embed=\"rId92\"/>", "<a:blip r:embed=\"rId92\"/><a:srcRect l=\"10000\" t=\"20000\"/>");
    change("ppt/slides/_rels/slide1.xml.rels", "</Relationships>", "<Relationship Id=\"rId77\" Type=\"http://schemas.microsoft.com/office/2017/06/relationships/track\" Target=\"../media/words.vtt\"/></Relationships>");
    change("[Content_Types].xml", "<Default ", "<Default Extension=\"vtt\" ContentType=\"text/vtt\"/><Default ");
    q.set("ppt/media/words.vtt", WORDS.to_vec());
    let odp = from_pptx(&q.write().unwrap()).unwrap();
    if let Some(d) = std::env::var_os("ODF_VOLCAR") {
        std::fs::write(std::path::Path::new(&d).join("film.odp"), &odp.bytes).unwrap();
    }
    // Twice: the second time from what was made with the first one.
    let mut b = to_pptx(&odp.bytes).unwrap().bytes;
    b = to_pptx(&from_pptx(&b).unwrap().bytes).unwrap().bytes;
    testdir::package::check("a film with everything", &b);
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let part = "ppt/slides/slide1.xml";
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    for t in ["<p14:trim st=\"500.5\" end=\"250\"/>", "<p14:fade in=\"300\" out=\"700\"/>", "<p14:bmk name=\"One &amp; &lt;two&gt;\" time=\"1200\"/><p14:bmk name=\"\" time=\"0\"/>", "uri=\"{E8D4D0C6-0000-4000-8000-000000000001}\"", "label=\"English, as it is\" lang=\"en\""] {
        assert!(x.contains(t), "{t}\n{x}");
    }
    let id = x.split("lang=\"en\" r:embed=\"").nth(1).unwrap().split('"').next().unwrap();
    let r = &q.relationships(part)[id];
    let target = r.target.clone();
    assert_eq!((r.kind.as_str(), q.part(&target).unwrap()), ("track", WORDS.to_vec()));
}
/// A file may say anything of a clip.
#[test]
fn a_clip_that_says_too_much() {
    let odp = from_pptx(&with_video()).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(odp).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    let bad: String = ["Trim\" draw:value=\"NaN -5", "Fade\" draw:value=\"1e300 inf", "Bookmark\" draw:value=\"", "Subtitles\" draw:value=\"../../etc/passwd en x", "Subtitles\" draw:value=\"content.xml en x", "SubtitlesIn\" draw:value=\"{x}"].iter().map(|s| format!("<draw:param draw:name=\"org.rustyoffice.{s}\"/>")).collect();
    let many = "<draw:param draw:name=\"org.rustyoffice.Bookmark\" draw:value=\"5 a\"/>".repeat(5000);
    q.set("content.xml", c.replacen("</draw:plugin>", &format!("{bad}{many}</draw:plugin>"), 1).into_bytes());
    let b = to_pptx(&q.write().unwrap()).unwrap().bytes;
    testdir::package::check("a clip that says too much", &b);
    let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(!x.contains("p14:trim") && x.contains("<p14:fade in=\"604800000\" out=\"0\"/>") && !x.contains("tracksInfo"), "{}", &x[..x.len().min(3000)]);
    assert_eq!(x.matches("<p14:bmk ").count(), 500);
}

#[test]
fn a_narration_goes_both_ways_with_its_times() {
    use presentation::edit::{Recorded, Voice};
    let mut e = Editor::blank();
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x20\x03\0\0".to_vec();
    wav.extend([128; 800]);
    e.set_recorded(0, &Recorded { ms: 12_345, clicks: vec![1500, 4000], voice: Some(Voice { wav: wav.clone(), icon: b"\x89PNG\r\n\x1a\n".to_vec() }) }).unwrap();
    let kind = presentation::transition::Transition { kind: presentation::transition::Kind::Push, ms: 700, ..e.transition(0) };
    e.set_transition(0, kind).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    let c = f.media(0);
    assert_eq!((c.len(), f.narration(0)), (1, vec![c[0].shape]));
    assert_eq!((f.advance(0), f.recorded_clicks(0)), (Some(12_345), vec![1500, 4000]));
    let was = e.media(0)[0].shape;
    assert_eq!((f.media_play(0, c[0].shape), f.media_bytes(&c[0].part).unwrap()), (e.media_play(0, was), wav));
}

/// The ODP of `with_video` with its content changed, and without the parts that `gone` says.
fn changed(change: &dyn Fn(String) -> String, gone: &dyn Fn(&str) -> bool) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(Cursor::new(from_pptx(&with_video()).unwrap().bytes)).unwrap();
    let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
    for k in 0..z.len() {
        let mut f = z.by_index(k).unwrap();
        let n = f.name().unwrap().to_string();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        if n == "content.xml" {
            b = change(String::from_utf8(b).unwrap()).into_bytes();
        }
        if !gone(&n) {
            w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&b).unwrap();
        }
    }
    w.finish().unwrap().into_inner()
}
fn without_image(mut s: String) -> String {
    let from = s.find("<draw:image").unwrap();
    let tag = from + s[from..].find('>').unwrap() + 1;
    let to = if s[..tag].ends_with("/>") { tag } else { tag + s[tag..].find("</draw:image>").unwrap() + 13 };
    s.replace_range(from..to, "");
    assert!(s.contains("<draw:plugin"));
    s
}
/// A clip that comes without its picture is seen as a card, plays, and is there when it is saved again.
#[test]
fn a_clip_without_its_picture_has_a_card() {
    let none: &dyn Fn(&str) -> bool = &|_| false;
    let picture: &dyn Fn(&str) -> bool = &|n| n.ends_with(".png");
    for (what, odp) in [("no image", changed(&without_image, none)), ("its file is not there", changed(&|s| s, picture))] {
        let back = to_pptx(&odp).unwrap();
        assert!(back.warnings.is_empty(), "{what}: {:?}", back.warnings);
        let mut e = Editor::new(back.bytes.clone()).unwrap();
        let c = e.media(0);
        assert!(c.len() == 1 && c[0].video, "{what}: {c:?}");
        assert!(c[0].bbox.iter().zip([100., 100., 200., 100.]).all(|(a, b)| (a - b).abs() < 0.5), "{what}: {:?}", c[0].bbox);
        assert_eq!(e.media_bytes(&c[0].part).unwrap(), VIDEO);
        // It is drawn: something dark in its corner.
        let page = e.draw(0, &mut render::Fonts::default()).unwrap().0;
        assert!(page.commands.iter().any(|c| matches!(c, render::Command::Image { .. } | render::Command::Figure(_))), "{what}");
        let again = from_pptx(&back.bytes).unwrap().bytes;
        let mut e = Editor::new(to_pptx(&again).unwrap().bytes).unwrap();
        let c = e.media(0);
        assert_eq!((c.len(), e.media_bytes(&c[0].part).unwrap()), (1, VIDEO.to_vec()), "{what}");
    }
}
/// One that is not in the file keeps its place and its address.
#[test]
fn a_clip_out_of_the_file_is_named() {
    let out = |s: String| {
        let from = s.find("<draw:plugin").unwrap();
        let h = from + s[from..].find("xlink:href=\"").unwrap() + 12;
        let to = h + s[h..].find('"').unwrap();
        format!("{}file:///films/a.mp4{}", &s[..h], &s[to..])
    };
    for odp in [changed(&|s| without_image(out(s)), &|_| false), changed(&out, &|_| false)] {
        let back = to_pptx(&odp).unwrap();
        let x = super::super::drawing_tests::part(&back.bytes, "ppt/slides/slide1.xml");
        assert!(x.contains("<p:pic>") && x.contains("<a:videoFile r:link="), "{x}");
        let again = super::super::drawing_tests::part(&from_pptx(&back.bytes).unwrap().bytes, "content.xml");
        assert!(again.contains("<draw:plugin xlink:href=\"file:///films/a.mp4\""), "{again}");
    }
}
#[test]
fn cards_are_of_a_few_sizes() {
    let sizes: std::collections::HashSet<String> = (1..3000).step_by(59).flat_map(|h| [card(h, 1000, true).0, card(1000, h, true).0]).collect();
    assert!(sizes.len() <= 60, "{}", sizes.len());
    assert!(card(0, 0, false).1().is_some() && card(i64::MIN, i64::MAX, true).1().is_some());
}

#[test]
fn a_transition_sound_that_goes_on_goes_both_ways() {
    let mut wav = b"RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\0\0\0".to_vec();
    wav.extend([128; 64]);
    let mut e = Editor::blank();
    e.duplicate(0).unwrap();
    for i in 0..2 {
        e.set_transition_sound(&[i], Some((wav.clone(), "in.wav".into()))).unwrap();
    }
    e.set_transition_sound_loops(&[0], true).unwrap();
    let id = e.insert_shape(0, 0, [0., 0., 50., 50.]).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    assert!(!odp.warnings.iter().any(|a| a.contains("sonidos")), "{:?}", odp.warnings);
    let mut f = Editor::new(to_pptx(&odp.bytes).unwrap().bytes).unwrap();
    assert_eq!([0, 1].map(|i| (f.transition_sound(i).is_some(), f.transition_sound_loops(i))), [(true, true), (true, false)]);
    // The sound of a click too.
    e.set_click_sound(0, &[id], Some((wav, "a.wav".into()))).unwrap();
    let odp = from_pptx(&e.bytes().unwrap()).unwrap();
    assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
    let back = to_pptx(&odp.bytes).unwrap().bytes;
    let slide = String::from_utf8(ooxml::Package::from_bytes(back).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(slide.contains(" action=\"ppaction://noaction\"><a:snd r:embed=\"") && slide.contains(" name=\"a.wav\"/></a:hlinkClick>"), "{slide}");
}

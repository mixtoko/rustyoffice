use super::super::{a_pptx, de_pptx};
use presentacion::edicion::Editor;
use std::io::{Cursor, Read, Write};

const VIDEO: &[u8] = b"\x00\x00\x00\x18ftypmp42 not really a video";

/// A blank presentation whose first slide has a video with its poster frame.
fn with_video() -> Vec<u8> {
    let base = Editor::en_blanco().bytes().unwrap();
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
    let mut e = Editor::nuevo(pptx.clone()).unwrap();
    let clips = e.media(0);
    assert_eq!(clips.len(), 1);
    assert!(clips[0].video && clips[0].caja == [100., 100., 200., 100.], "{clips:?}");
    assert_eq!(e.media_bytes(&clips[0].part).unwrap(), VIDEO);
    let odp = de_pptx(&pptx).unwrap();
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
    assert!(!odp.avisos.iter().any(|a| a.contains("vídeo")), "{:?}", odp.avisos);
    // And back: the clip is still a video with its file.
    let mut f = Editor::nuevo(a_pptx(&odp.bytes).unwrap().bytes).unwrap();
    let clips = f.media(0);
    assert_eq!(clips.len(), 1, "the clip comes back from ODP");
    assert!(clips[0].video);
    assert_eq!(f.media_bytes(&clips[0].part).unwrap(), VIDEO);
}

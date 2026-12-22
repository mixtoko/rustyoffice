//! Video and sound on slides: PowerPoint keeps them as a picture (the poster frame) with a link to
//! the media part (`a:videoFile`/`a:audioFile` and `p14:media`). The editor leaves them as they
//! are; this finds them, so they can be marked and played, and inserts new ones the same way.
use super::*;

/// Relationship from a clip's picture to its media part (PowerPoint 2010).
const MEDIA_REL: &str = "http://schemas.microsoft.com/office/2007/relationships/media";

/// Largest media part handed to a player.
pub const MAX_MEDIA: u64 = 2 << 30;

#[derive(Clone, Debug, PartialEq)]
pub struct MediaClip {
    pub shape: u32,
    /// Place on the slide, in points.
    pub bbox: [f32; 4],
    /// Part with the media inside the package.
    pub part: String,
    pub video: bool,
}

fn emu(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.) as f32 / EMU
}

impl Editor {
    /// Video and sound clips of a slide (only those whose media is inside the file).
    pub fn media(&mut self, i: usize) -> Vec<MediaClip> {
        let Ok(rels) = self.rels(i) else { return vec![] };
        let Ok(x) = self.xml(i) else { return vec![] };
        let Some(t) = tree_of(&x.0.root) else { return vec![] };
        let mut v = vec![];
        for f in t.elems().filter(|f| f.is("pic")) {
            let Some(nv) = f.child("nvPicPr").and_then(|n| n.child("nvPr")) else { continue };
            let video = nv.child("videoFile").is_some() || nv.child("quickTimeFile").is_some();
            let link = nv.elems().find(|e| e.is("videoFile") || e.is("audioFile") || e.is("quickTimeFile"));
            // `p14:media` (in the extension list) points at the media part; the older link too.
            let mut ids = vec![];
            nv.walk(&mut |e| {
                if let Some(r) = e.attr("embed").filter(|_| e.is("media")) {
                    ids.push(r);
                }
            });
            if let Some(r) = link.and_then(|e| e.attr("link")) {
                ids.push(r);
            }
            if link.is_none() && ids.is_empty() {
                continue;
            }
            let Some(part) = ids.iter().filter_map(|r| rels.get(r)).find(|r| !r.external).map(|r| r.target.clone()) else { continue };
            let xf = f.child("spPr").and_then(|s| s.child("xfrm"));
            let (off, ext) = (xf.and_then(|x| x.child("off")), xf.and_then(|x| x.child("ext")));
            let bbox = [emu(off, "x"), emu(off, "y"), emu(ext, "cx"), emu(ext, "cy")];
            v.push(MediaClip { shape: f.id, bbox, part, video: video || link.is_none() });
        }
        // Only parts inside the file: a link out of the package (or to nothing) is never a clip.
        v.retain(|c| self.q.exists(&c.part));
        v
    }
    /// Inserts a clip centred on slide `i`: the media part (`ext` and `mime` already checked by
    /// the caller), its poster picture (PNG) and the picture shape linking both, `size` points
    /// big at most. Undone in one step.
    pub fn insert_media(&mut self, i: usize, media: Vec<u8>, ext: &str, mime: &str, name: &str, poster: Vec<u8>, size: (f32, f32)) -> R<u32> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let video = mime.starts_with("video/");
        let mp = self.free_part("ppt/media", "media", ext);
        self.q.set(&mp, media);
        self.added.push((mp.clone(), mime.to_string()));
        let pp = self.free_part("ppt/media", "imagen", "png");
        self.q.set(&pp, poster);
        self.added.push((pp.clone(), "image/png".into()));
        let (sw, sh) = self.size_of(i);
        let k = (sw * 0.6 / size.0.max(1.)).min(sh * 0.6 / size.1.max(1.)).min(1.);
        let (cw, ch) = (size.0 * k, size.1 * k);
        let xf = super::xfrm_xml([(sw - cw) / 2., (sh - ch) / 2., cw, ch]);
        let name = ooxml::tree::escape(&name.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
        self.load(i)?;
        self.group(|e| {
            let dir = super::dir_of(&part).to_string();
            let (link, embed, img) = e.make(None, |e| {
                let r = &mut e.touch(i)?.1;
                let link = add_rel(r, &dir, if video { "video" } else { "audio" }, &mp, false);
                let embed = add_rel(r, &dir, MEDIA_REL, &mp, false);
                let img = add_rel(r, &dir, "image", &pp, false);
                Ok((link, embed, img))
            })?;
            e.put(i, |p, a, r, n| {
                let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
                let k = if video { "videoFile" } else { "audioFile" };
                format!("<{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"{n}\" name=\"{name}\"><{a}:hlinkClick {r}:id=\"\" action=\"ppaction://media\"/></{p}:cNvPr><{p}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{p}:cNvPicPr><{p}:nvPr><{a}:{k} {r}:link=\"{link}\"/><{p}:extLst><{p}:ext uri=\"{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}\"><p14:media xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" {r}:embed=\"{embed}\"/></{p}:ext></{p}:extLst></{p}:nvPr></{p}:nvPicPr><{p}:blipFill><{a}:blip {r}:embed=\"{img}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch></{p}:blipFill><{p}:spPr>{xf}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom></{p}:spPr></{p}:pic>")
            })
        })
    }
    /// The bytes of a media part, if it is not too big.
    pub fn media_bytes(&mut self, part: &str) -> Option<Vec<u8>> {
        self.q.part(part).ok().filter(|b| (b.len() as u64) <= MAX_MEDIA)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserted_clips_are_found_saved_and_undone() {
        let mut e = Editor::blank();
        let video = b"\x00\x00\x00\x18ftypmp42 a video".to_vec();
        let id = e.insert_media(0, video.clone(), "mp4", "video/mp4", "viaje <1>.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (640., 360.)).unwrap();
        e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "song.mp3", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        let c = e.media(0);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].shape, c[0].video, c[1].video), (id, true, false));
        assert!(c[0].bbox[2] > 0. && c[0].bbox[2] <= e.sizes().0 * 0.6 + 0.5);
        // Saved and read again: the media is inside, with its type.
        let b = e.bytes().unwrap();
        let mut f = Editor::new(b.clone()).unwrap();
        let c = f.media(0);
        assert_eq!(c.len(), 2);
        assert_eq!(f.media_bytes(&c[0].part).unwrap(), video);
        let mut q = Package::from_bytes(b).unwrap();
        let ct = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert!(ct.contains("video/mp4") && ct.contains("audio/mpeg"), "{ct}");
        // One undo per clip.
        e.undo(false);
        assert_eq!(e.media(0).len(), 1);
    }
}

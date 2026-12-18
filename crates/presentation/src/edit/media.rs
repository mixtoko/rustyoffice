//! Video and sound on slides: PowerPoint keeps them as a picture (the poster frame) with a link to
//! the media part (`a:videoFile`/`a:audioFile` and `p14:media`). The editor leaves them as they
//! are; this finds them, so they can be marked and played.
use super::*;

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
    /// The bytes of a media part, if it is not too big.
    pub fn media_bytes(&mut self, part: &str) -> Option<Vec<u8>> {
        self.q.part(part).ok().filter(|b| (b.len() as u64) <= MAX_MEDIA)
    }
}

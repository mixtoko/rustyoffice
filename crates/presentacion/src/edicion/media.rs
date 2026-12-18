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
    pub caja: [f32; 4],
    /// Part with the media inside the package.
    pub part: String,
    pub video: bool,
}

fn emu(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.atr(k)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.) as f32 / EMU
}

impl Editor {
    /// Video and sound clips of a slide (only those whose media is inside the file).
    pub fn media(&mut self, i: usize) -> Vec<MediaClip> {
        let Ok(rels) = self.rels(i) else { return vec![] };
        let Ok(x) = self.xml(i) else { return vec![] };
        let Some(t) = arbol_de(&x.0.raiz) else { return vec![] };
        let mut v = vec![];
        for f in t.elems().filter(|f| f.es("pic")) {
            let Some(nv) = f.hijo("nvPicPr").and_then(|n| n.hijo("nvPr")) else { continue };
            let video = nv.hijo("videoFile").is_some() || nv.hijo("quickTimeFile").is_some();
            let enlace = nv.elems().find(|e| e.es("videoFile") || e.es("audioFile") || e.es("quickTimeFile"));
            // `p14:media` (in the extension list) points at the media part; the older link too.
            let mut ids = vec![];
            nv.recorrer(&mut |e| {
                if let Some(r) = e.atr("embed").filter(|_| e.es("media")) {
                    ids.push(r);
                }
            });
            if let Some(r) = enlace.and_then(|e| e.atr("link")) {
                ids.push(r);
            }
            if enlace.is_none() && ids.is_empty() {
                continue;
            }
            let Some(part) = ids.iter().filter_map(|r| rels.get(r)).find(|r| !r.externa).map(|r| r.destino.clone()) else { continue };
            let xf = f.hijo("spPr").and_then(|s| s.hijo("xfrm"));
            let (off, ext) = (xf.and_then(|x| x.hijo("off")), xf.and_then(|x| x.hijo("ext")));
            let caja = [emu(off, "x"), emu(off, "y"), emu(ext, "cx"), emu(ext, "cy")];
            v.push(MediaClip { shape: f.id, caja, part, video: video || enlace.is_none() });
        }
        v
    }
    /// The bytes of a media part, if it is not too big.
    pub fn media_bytes(&mut self, part: &str) -> Option<Vec<u8>> {
        self.q.parte(part).ok().filter(|b| (b.len() as u64) <= MAX_MEDIA)
    }
}

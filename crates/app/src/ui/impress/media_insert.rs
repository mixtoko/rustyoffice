//! Insert > Audio or Video…: a clip from a file goes into the presentation with a neutral poster
//! frame (a dark card with a play mark or a loudspeaker and the file's name). The file must be
//! one of the media kinds `media_file` accepts, told by its content, not by its name, so what is
//! embedded is what the show may later hand to the system's player.
use super::media_file::safe_extension;
use super::*;

/// Largest clip inserted (it is kept in memory and inside the file).
const MAX_INSERT: u64 = 512 << 20;

/// Media type of a checked extension (one of `media_file`'s list).
fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "3gp" => "video/3gpp",
        "avi" => "video/x-msvideo",
        "wmv" | "asf" => "video/x-ms-wmv",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "mpg" | "mpeg" => "video/mpeg",
        "ogv" => "video/ogg",
        "m4a" => "audio/mp4",
        "wma" => "audio/x-ms-wma",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "mp3" => "audio/mpeg",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "aif" | "aiff" => "audio/aiff",
        "mid" | "midi" => "audio/midi",
        _ => return None,
    })
}

/// Extension and media type a file may be inserted with, by its name and first bytes; `None`
/// if its content is not a known video or sound.
pub(in crate::ui) fn media_kind(name: &str, bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let ext = safe_extension(name, bytes)?;
    Some((ext, mime(ext)?))
}

/// Extensions offered by the file chooser.
pub(crate) const EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "3gp", "avi", "wmv", "asf", "mkv", "webm", "mpg", "mpeg", "ogv", "m4a", "wma", "ogg", "oga", "opus", "mp3", "aac", "wav", "flac", "aif", "aiff", "mid", "midi"];

impl App {
    /// Poster frame of a clip: PNG bytes and its size in points on the slide.
    fn poster(&mut self, name: &str, video: bool) -> Result<(Vec<u8>, (f32, f32)), String> {
        let (w, h) = if video { (640usize, 360usize) } else { (400, 240) };
        let mut px = vec![0x2B2B2Bu32; w * h];
        let mut l = Canvas::new(&mut px, w, h);
        let mut o = vec![];
        let (cx, cy) = (w as f32 / 2., h as f32 / 2.);
        // Where and as large as the mark drawn over it, which hides it.
        super::media_view::play_mark(&mut o, cx, cy, super::media_view::mark_radius(w as f32, h as f32), video);
        let tw = self.raw_width(name, 22., false).min(w as f32 - 40.);
        self.raw_clipped(&mut o, name, cx - tw / 2., h as f32 - 52., w as f32 - 40., 22., 0xE6E6E6);
        self.painter.paint(&mut l, &o, 1., 0., 0.);
        let b = render::canvas::rgb8(&px);
        let png = render::image_write::png(&b, w as u32, h as u32, image::ExtendedColorType::Rgb8).unwrap_or_default();
        // The card is drawn at three quarters of a point per pixel.
        Ok((png, (w as f32 * 0.75, h as f32 * 0.75)))
    }
    /// Inserts the clip in `path` into the slide in view of tab `id`.
    pub(in crate::ui) fn slides_media(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if self.slides().is_some_and(|v| v.extra.sound.take().is_some()) {
            return self.sound_chosen(id, &path);
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let read = (|| {
            let m = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if !m.is_file() {
                return Err("no es un archivo".to_string());
            }
            if m.len() > MAX_INSERT {
                return Err("el vídeo o sonido es demasiado grande".to_string());
            }
            // Its first bytes say what it is: nothing more is read from a file that is not media.
            use std::io::Read;
            let mut f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
            let mut head = vec![];
            (&mut f).take(64).read_to_end(&mut head).map_err(|e| e.to_string())?;
            media_kind(&name, &head).ok_or("ese archivo no es un vídeo o sonido conocido")?;
            // The rest, never past the limit even if the file grew since it was measured.
            let mut b = head;
            b.reserve(m.len().min(MAX_INSERT) as usize);
            f.take(MAX_INSERT + 1 - b.len() as u64).read_to_end(&mut b).map_err(|e| e.to_string())?;
            if b.len() as u64 > MAX_INSERT {
                return Err("el vídeo o sonido es demasiado grande".to_string());
            }
            let (ext, mime) = media_kind(&name, &b).ok_or("ese archivo no es un vídeo o sonido conocido")?;
            Ok((b, ext, mime))
        })();
        let (b, ext, mime) = match read {
            Ok(x) => x,
            Err(e) => {
                self.notify(trf!("No se ha insertado: {}", e));
                return;
            }
        };
        let (poster, size) = match self.poster(&name, mime.starts_with("video/")) {
            Ok(p) => p,
            Err(e) => {
                self.notify(trf!("No se ha insertado: {}", e));
                return;
            }
        };
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        // The card has no size of its own: a video takes all the room there is for it.
        let k = if mime.starts_with("video/") { 8. } else { 1. };
        let fit = placing::Fit::Natural(size.0.max(1.) * k, size.1.max(1.) * k);
        self.with_slides(|v, f| v.insert_object(f, fit, |e, i, _| e.insert_media(i, b, ext, mime, &name, poster, size)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn only_real_media_is_inserted() {
        assert_eq!(media_kind("viaje.MP4", b"\x00\x00\x00\x18ftypmp42...."), Some(("mp4", "video/mp4")));
        // The content decides: a script named like a video is refused, a song named .txt is a song.
        assert_eq!(media_kind("film.mp4", b"#!/bin/sh\nrm -rf ~"), None);
        assert_eq!(media_kind("song.txt", b"ID3\x03\x00 a song"), Some(("mp3", "audio/mpeg")));
        assert!(EXTENSIONS.iter().all(|e| mime(e).is_some()));
    }

    #[test]
    fn insert_a_clip_from_a_file() {
        let dir = testdir::TempDir::new("media-insert");
        let video = dir.join("viaje.mp4");
        std::fs::write(&video, b"\x00\x00\x00\x18ftypmp42 a video").unwrap();
        let fake = dir.join("falso.mp4");
        std::fs::write(&fake, b"<html>not a video</html>").unwrap();
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let id = b.app.tabs[b.app.current].id;
        let Some(WindowCommand::Media(t)) = b.app.make(Action::Impress(Op::Extra(OpX::InsertMedia))) else { panic!("asks for a file") };
        assert_eq!(t, id);
        b.app.slides_media(id, fake.clone());
        assert!(b.app.slides().unwrap().editor.as_mut().unwrap().media(0).is_empty());
        b.app.slides_media(id, video.clone());
        let v = b.app.slides().unwrap();
        let c = v.editor.as_mut().unwrap().media(0);
        assert_eq!(c.len(), 1);
        assert!(c[0].video && v.sel == vec![c[0].shape]);
        // Saved as ODP too: the clip is a plugin next to its poster.
        let bytes = v.editor.as_mut().unwrap().bytes().unwrap();
        b.paint();
        let odp = odf::slides::from_pptx(&bytes).unwrap();
        let mut z = ooxml::Package::from_bytes(odp.bytes.clone()).unwrap();
        let s = String::from_utf8(z.part("content.xml").unwrap()).unwrap();
        assert!(s.contains("<draw:plugin") && s.contains("<draw:image"), "{s}");
        let back = odf::slides::to_pptx(&odp.bytes).unwrap();
        assert_eq!(presentation::edit::Editor::new(back.bytes).unwrap().media(0).len(), 1);
    }
}

//! Insert > Audio or Video…: a clip from a file goes into the presentation with its first frame, if
//! it is a video and the system can show it, or a card (a strip of film with a play mark, or a
//! loudspeaker, and the file's name). The file must be
//! one of the media kinds `media_file` accepts, told by its content, not by its name, so what is
//! embedded is what the show may later hand to the system's player.
use super::media_file::safe_extension;
use super::*;
use crate::player::still::Still;
use presentation::edit::media_length;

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

/// A clip already read, on its way to a slide.
pub struct Clip {
    bytes: Vec<u8>,
    ext: &'static str,
    mime: &'static str,
    name: String,
    /// Where it was asked for.
    to: Place,
    /// Its first frame, as a PNG, and its size in points.
    poster: Option<(Vec<u8>, (f32, f32))>,
}
/// Where a clip was asked for: the part of the slide, and what was chosen there.
struct Place {
    slide: String,
    sel: Vec<u32>,
}
/// What gives the first frame of a video, where the system can.
type Stills = fn(&std::path::Path) -> Option<Still>;
#[cfg(test)]
thread_local! {
    static STILLS: std::cell::Cell<Option<Stills>> = const { std::cell::Cell::new(None) };
}
fn stills() -> Option<Stills> {
    #[cfg(test)]
    return STILLS.get();
    #[cfg(not(test))]
    crate::ui::slides::film::here().map(|_| crate::player::still::of as Stills)
}
/// What says it is in the first bytes of a file.
fn head_of(name: &str, path: &std::path::Path) -> Result<(std::fs::File, Vec<u8>, &'static str), String> {
    use std::io::Read;
    let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
    if !m.is_file() {
        return Err("no es un archivo".to_string());
    }
    if m.len() > MAX_INSERT {
        return Err("el vídeo o sonido es demasiado grande".to_string());
    }
    let mut f = std::fs::File::open(path).map_err(ooxml::why_not_read)?;
    let mut head = vec![];
    (&mut f).take(64).read_to_end(&mut head).map_err(|e| e.to_string())?;
    let (_, mime) = media_kind(name, &head).ok_or("ese archivo no es un vídeo o sonido conocido")?;
    head.reserve((m.len() as usize).saturating_sub(head.len()));
    Ok((f, head, mime))
}
/// The clip of a file, all of it. Nothing more than its first bytes is read from one that is not media.
fn read_clip(name: String, path: &std::path::Path, to: Place, stills: Option<Stills>) -> Result<Clip, String> {
    use std::io::Read;
    let (f, mut b, _) = head_of(&name, path)?;
    // Never past the limit, even if the file grew since it was measured.
    f.take(MAX_INSERT + 1 - b.len() as u64).read_to_end(&mut b).map_err(|e| e.to_string())?;
    if b.len() as u64 > MAX_INSERT {
        return Err("el vídeo o sonido es demasiado grande".to_string());
    }
    let (ext, mime) = media_kind(&name, &b).ok_or("ese archivo no es un vídeo o sonido conocido")?;
    let poster = stills.filter(|_| mime.starts_with("video/")).and_then(|f| f(path)).and_then(|s| {
        let png = render::image_write::png(&render::canvas::rgb8(&s.px), s.w as u32, s.h as u32, image::ExtendedColorType::Rgb8)?;
        Some((png, (s.w as f32 * 0.75, s.h as f32 * 0.75)))
    });
    Ok(Clip { bytes: b, ext, mime, name, to, poster })
}

impl App {
    /// Card for a clip without a frame of its own: PNG bytes and its size in points on the slide. That of a
    /// video has its shape, if the file says it.
    fn poster(&mut self, name: &str, video: bool, shape: Option<(f32, f32)>) -> (Vec<u8>, (f32, f32)) {
        let (w, h) = match shape.unwrap_or((16., 9.)) {
            _ if !video => (400usize, 240usize),
            (w, h) => {
                let k = 640. / w.max(h);
                ((w * k).round() as usize, (h * k).round() as usize)
            }
        };
        let mut px = vec![0x2B2B2Bu32; w * h];
        let mut l = Canvas::new(&mut px, w, h);
        let mut o = vec![];
        let (cx, cy) = (w as f32 / 2., h as f32 / 2.);
        // A strip of film, so that it is seen that there is a video.
        let edge = if video && h >= 160 { 38. } else { 0. };
        if edge > 0. {
            for y in [0., h as f32 - edge] {
                o.push(Command::Rect { x: 0., y, w: w as f32, h: edge, color: 0x141414 });
                o.extend((0..w.div_ceil(40)).map(|k| Command::Rect { x: k as f32 * 40. + 9., y: y + 11., w: 22., h: 16., color: 0x6E6E6E }));
            }
        }
        // Where and as large as the mark drawn over it, which hides it.
        super::media_view::play_mark(&mut o, cx, cy, super::media_view::mark_radius(w as f32, h as f32), video);
        let letter = if video { 26. } else { 22. };
        if w.min(h) >= 160 {
            let tw = self.raw_width(name, letter, false).min(w as f32 - 40.);
            self.raw_clipped(&mut o, name, cx - tw / 2., h as f32 - edge - letter - 24., w as f32 - 40., letter, 0xF2F2F2);
        }
        self.painter.paint(&mut l, &o, 1., 0., 0.);
        let b = render::canvas::rgb8(&px);
        let png = render::image_write::png(&b, w as u32, h as u32, image::ExtendedColorType::Rgb8).unwrap_or_default();
        // The card is drawn at three quarters of a point per pixel.
        (png, (w as f32 * 0.75, h as f32 * 0.75))
    }
    /// Inserts the clip in `path` into the slide in view of tab `id`. The first frame of a video
    /// is asked for in another thread, which reads it too.
    pub(in crate::ui) fn slides_media(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if self.slides().is_some_and(|v| v.extra.sound.take().is_some()) {
            return self.sound_chosen(id, &path);
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mime = match head_of(&name, &path) {
            Ok((_, _, mime)) => mime,
            Err(e) => return self.notify(trf!("No se ha insertado: {}", e)),
        };
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let to = Place { slide: v.editor.as_ref().and_then(|e| e.slide_part(v.current)).unwrap_or_default().to_string(), sel: v.sel.clone() };
        let Some(stills) = stills().filter(|_| mime.starts_with("video/")) else {
            return match read_clip(name, &path, to, None) {
                Ok(c) => drop(self.put_clip(c, true)),
                Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
            };
        };
        v.extra.bringing += 1;
        self.notify("Leyendo el vídeo…");
        let (em, path) = (self.sender.clone(), std::path::absolute(&path).unwrap_or(path));
        std::thread::spawn(move || {
            let r = catch_unwind(AssertUnwindSafe(|| read_clip(name, &path, to, Some(stills)))).unwrap_or_else(|_| Err("no se ha podido hacer".into()));
            em(Event::Clip(id, Box::new(r)));
        });
    }
    /// A clip that has been read goes to the slide it was asked for. Whoever is still there gets it chosen;
    /// anybody who went on with something else stays where they are, and is told.
    pub(in crate::ui) fn clip_read(&mut self, id: u64, r: Result<Clip, String>) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        let was = self.current;
        if let View::Slides(v) = &mut self.tabs[i].view {
            v.extra.bringing = v.extra.bringing.saturating_sub(1);
        }
        let c = match r {
            Ok(c) => c,
            Err(e) => return self.notify(trf!("No se ha insertado: {}", e)),
        };
        let name = c.name.clone();
        let busy = i != was || self.dialog.is_some() || self.prompt.is_some() || self.show.is_some() || self.menu.is_some();
        self.current = i;
        let awaited = !busy && self.waits_for_clip();
        let put = self.put_clip(c, awaited);
        let note = self.tabs[i].note.clone();
        self.current = was;
        match put {
            Some(Some(k)) => self.notify(trf!("Se ha insertado «{}» en la diapositiva {}", name, k + 1)),
            // Why not, where it can be read.
            None if i != was => note.into_iter().for_each(|n| self.notify(n)),
            _ => {}
        }
    }
    /// Whether the user is doing nothing else in the presentation.
    fn waits_for_clip(&mut self) -> bool {
        self.slides().is_some_and(|v| v.text.is_none() && v.notes_field.is_none() && matches!(v.gesture, Gesture::Nothing))
    }
    /// Puts a clip in its slide, or in the one in view if that one is gone, and chooses it if it is `awaited` and
    /// nothing else was chosen meanwhile. If not, the slide it went to is told. `None`: it could not be.
    fn put_clip(&mut self, mut c: Clip, awaited: bool) -> Option<Option<usize>> {
        let video = c.mime.starts_with("video/");
        let (poster, size) = c.poster.take().unwrap_or_else(|| self.poster(&c.name, video, media_length::shape(&c.bytes)));
        // The card has no size of its own: a video takes all the room there is for it.
        let k = if video { 8. } else { 1. };
        let fit = placing::Fit::Natural(size.0.max(1.) * k, size.1.max(1.) * k);
        self.with_slides(|v, f| {
            let e = v.editor.as_ref().ok_or("no se puede editar")?;
            let to = Some(v.current).into_iter().chain(0..v.num()).find(|k| e.slide_part(*k) == Some(&*c.to.slide)).unwrap_or(v.current);
            let put = |e: &mut Editor, i: usize, _: &mut Fonts| e.insert_media(i, c.bytes, c.ext, c.mime, &c.name, poster, size);
            if awaited && to == v.current && v.sel == c.to.sel {
                return v.insert_object(f, fit, put).map(|_| None);
            }
            v.insert_apart(f, to, fit, put).map(|_| Some(to))
        })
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

    fn blue(p: &std::path::Path) -> Option<Still> {
        p.to_string_lossy().contains("viaje").then(|| Still { w: 90, h: 160, px: vec![0x1020F0; 90 * 160] })
    }
    #[test]
    fn a_video_has_its_first_frame_and_goes_to_its_slide() {
        let dir = testdir::TempDir::new("media-still");
        let (video, dark) = (dir.join("viaje.mp4"), dir.join("otro.mp4"));
        for f in [&video, &dark] {
            std::fs::write(f, b"\x00\x00\x00\x18ftypmp42 a video").unwrap();
        }
        STILLS.set(Some(blue));
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.with_slides(|v, _| v.editor.as_mut().ok_or("")?.new_slide(Some(0), 6).map(drop)).unwrap();
        b.paint();
        b.app.slides().unwrap().go_to(1).unwrap();
        b.paint();
        let id = b.app.tabs[b.app.current].id;
        let wait = |b: &mut Bench| {
            b.wait_for(|e| matches!(e, Event::Clip(..)));
        };
        assert_eq!(b.app.slides().unwrap().current, 1);
        b.app.slides_media(id, video);
        assert!(b.app.is_loading() && b.app.slides().unwrap().editor.as_mut().unwrap().media(1).is_empty());
        // Meanwhile another one is in view.
        b.app.slides().unwrap().go_to(0).unwrap();
        wait(&mut b);
        assert!(!b.app.is_loading());
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        assert_eq!((v.current, e.media(0).len(), e.media(1).len()), (0, 0, 1), "nobody is moved");
        assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("viaje.mp4") && n.contains('2')), "{:?}", b.app.tabs[0].note);
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        let c = e.media(1)[0].clone();
        assert!((c.bbox[3] / c.bbox[2] - 16. / 9.).abs() < 0.02, "{:?}", c.bbox);
        // Seen in the slide, as in every picture of it.
        let page = e.draw(1, &mut Fonts::default()).unwrap().0;
        let m = crate::ui::impress::Map::from_page(&page, page.width as usize, page.height as usize, 0xFFFFFF, &mut Painter::default());
        let at = (c.bbox[1] + c.bbox[3] * 0.1) as usize * page.width as usize + (c.bbox[0] + c.bbox[2] / 2.) as usize;
        assert_eq!(m.px[at] & 0xFFFFFF, 0x1020F0);
        // One step to undo.
        b.app.make(Action::Undo);
        assert!(b.app.slides().unwrap().editor.as_mut().unwrap().media(1).is_empty());
        // Whoever waits for it gets it chosen.
        b.app.slides().unwrap().go_to(1).unwrap();
        b.paint();
        b.app.slides_media(id, dir.join("viaje.mp4"));
        wait(&mut b);
        let v = b.app.slides().unwrap();
        assert_eq!(v.sel, [v.editor.as_mut().unwrap().media(1)[0].shape]);
        b.app.make(Action::Undo);
        b.paint();
        // Without a frame, a card; and nothing happens if its tab is closed meanwhile.
        b.app.slides_media(id, dark.clone());
        wait(&mut b);
        assert_eq!(b.app.slides().unwrap().editor.as_mut().unwrap().media(1).len(), 1);
        b.app.slides_media(id, dark);
        let r = b.rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        b.app.tabs.clear();
        b.app.handle_event(r);
        STILLS.set(None);
    }

    /// Where the system does not show it, a video has the shape that its file says.
    #[test]
    fn a_video_without_a_frame_has_its_shape() {
        let atom = |kind: &[u8], b: &[u8]| [&(b.len() as u32 + 8).to_be_bytes()[..], kind, b].concat();
        let film = |w: u32, h: u32| {
            let mut t = vec![0; 40];
            t.extend([1i32, 0, 0, 0, 1, 0, 0, 0, 0x4000].iter().flat_map(|n| (n << 16).to_be_bytes()));
            t.extend([w << 16, h << 16].iter().flat_map(|n| n.to_be_bytes()));
            let mdia = atom(b"mdia", &atom(b"hdlr", &[&[0; 8], &b"vide"[..], &[0; 12]].concat()));
            [b"\0\0\0\x10ftypmp42\0\0\0\0".to_vec(), atom(b"moov", &atom(b"trak", &[atom(b"tkhd", &t), mdia].concat()))].concat()
        };
        let dir = testdir::TempDir::new("media-shape");
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let id = b.app.tabs[b.app.current].id;
        for (i, (w, h)) in [(1080, 1920), (640, 480), (3840, 160), (0, 0)].into_iter().enumerate() {
            let f = dir.join(format!("{i}.mp4"));
            std::fs::write(&f, film(w, h)).unwrap();
            b.app.slides_media(id, f);
            b.paint();
            let e = b.app.slides().unwrap().editor.as_mut().unwrap();
            let c = e.media(0).pop().unwrap();
            let shape = if w == 0 { 16. / 9. } else { w as f32 / h as f32 };
            assert!((c.bbox[2] / c.bbox[3] / shape - 1.).abs() < 0.02, "{w} x {h}: {:?}", c.bbox);
            // Its card is not stretched.
            let png = e.image_data(0, c.shape).unwrap().0;
            let n = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap()) as f32;
            assert!((n(16) / n(20) / shape - 1.).abs() < 0.03, "{w} x {h}: {} x {}", n(16), n(20));
        }
    }

    /// Waits for the clip that is being read.
    fn arrives(b: &mut Bench) {
        // Other threads may have something to say before.
        b.wait_for(|e| matches!(e, Event::Clip(..)));
        b.paint();
    }
    #[test]
    fn whoever_is_typing_goes_on() {
        let dir = testdir::TempDir::new("media-typing");
        let video = dir.join("viaje.mp4");
        std::fs::write(&video, b"\x00\x00\x00\x18ftypmp42 a video").unwrap();
        STILLS.set(Some(blue));
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let id = b.app.tabs[b.app.current].id;
        b.app.slides_media(id, video.clone());
        // In the title, in the middle of a word.
        b.app.next_text();
        b.write("Hol");
        let text = b.app.slides().unwrap().text.clone().unwrap();
        arrives(&mut b);
        let v = b.app.slides().unwrap();
        assert_eq!((v.text.as_ref().map(|t| (t.shape, t.body, t.cur)), v.sel.clone()), (Some((text.shape, text.body, text.cur)), vec![text.shape]));
        assert_eq!(v.editor.as_mut().unwrap().media(0).len(), 1);
        b.write("a");
        let line = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().lines_of(0, text.body).unwrap().join("|");
        assert_eq!(line(&mut b), "Hola");
        // What was typed after it, the clip and what was typed before, each one undone apart.
        let clips = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().media(0).len();
        b.app.make(Action::Undo);
        assert_eq!((line(&mut b).as_str(), clips(&mut b)), ("Hol", 1));
        b.app.make(Action::Undo);
        assert_eq!((line(&mut b).as_str(), clips(&mut b)), ("Hol", 0));

        // In another tab: it stays there, and there is where it is told.
        b.app.slides_media(id, video.clone());
        b.app.new_presentation();
        b.paint();
        let here = b.app.current;
        assert_ne!(b.app.tabs[here].id, id);
        arrives(&mut b);
        assert_eq!(b.app.current, here);
        assert!(b.app.tabs[here].note.as_deref().is_some_and(|n| n.contains("viaje.mp4")));
        assert!(b.app.slides().unwrap().editor.as_mut().is_none_or(|e| e.media(0).is_empty()));
        b.app.choose(0);
        assert_eq!(clips(&mut b), 1);
        STILLS.set(None);
    }
    /// Another shape chosen meanwhile stays so, also inside a group, and the clip does not go into it.
    #[test]
    fn what_is_chosen_meanwhile_stays_chosen() {
        let dir = testdir::TempDir::new("media-chosen");
        let video = dir.join("viaje.mp4");
        std::fs::write(&video, b"\x00\x00\x00\x18ftypmp42 a video").unwrap();
        STILLS.set(Some(blue));
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let id = b.app.tabs[b.app.current].id;
        let (one, group) = b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("")?;
            let boxes = [[10., 10., 50., 50.], [80., 10., 50., 50.]];
            let s = [e.insert_shape(0, 0, boxes[0])?, e.insert_shape(0, 0, boxes[1])?];
            Ok((s[0], e.group_shapes(0, &[(s[0], boxes[0]), (s[1], boxes[1])])?))
        }).unwrap();
        b.paint();
        b.app.slides_media(id, video);
        let v = b.app.slides().unwrap();
        v.enter_group(group).unwrap();
        b.paint();
        b.app.slides().unwrap().sel = vec![one];
        arrives(&mut b);
        let v = b.app.slides().unwrap();
        assert_eq!(v.sel, [one]);
        let e = v.editor.as_mut().unwrap();
        assert_eq!(e.inside_of(), Some((0, &[group][..])));
        e.leave_groups();
        let clip = e.media(0)[0].shape;
        assert!(e.draw(0, &mut Fonts::default()).unwrap().1.iter().any(|s| s.id == clip), "in the slide itself");
        STILLS.set(None);
    }
}

//! How a video or a sound plays in the show: when it starts, whether it starts again, over how
//! many slides it goes on, whether it is seen, the part of it that plays and how it comes and goes. From the clip's menu and Format.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::*;
use presentation::animation::Start;
use presentation::edit::{MediaCut, MediaPlay, MediaStart, ALL_SLIDES};

const START: u8 = 10;
const LOOP: u8 = 11;
const UNTIL: u8 = 12;
const SLIDES: u8 = 13;
const HIDE: u8 = 14;
const FROM: u8 = 15;
const TO: u8 = 16;
const COME: u8 = 17;
const GO: u8 = 18;
/// Longest time that can be typed, in milliseconds.
const LONGEST: u32 = 24 * 3_600_000;

const STARTS: [(&str, MediaStart); 5] = [
    ("Al pulsar sobre él", MediaStart::OnIt),
    ("Solo, al llegar a la diapositiva", MediaStart::Auto),
    ("Al hacer clic", MediaStart::Effect(Start::Click)),
    ("Con la anterior", MediaStart::Effect(Start::WithPrevious)),
    ("Después de la anterior", MediaStart::Effect(Start::AfterPrevious)),
];
const UNTILS: [&str; 3] = ["Al pasar de diapositiva", "Al acabar la presentación", "Tras varias diapositivas"];

struct MediaOptions {
    slide: usize,
    shape: u32,
    video: bool,
    play: MediaPlay,
    until: usize,
    cut: MediaCut,
    /// How long it is, if its file says it. If not, what goes with `TO` is what is left out at the end.
    length: Option<u32>,
    /// The times as they were shown first: untouched, they are left as they are.
    shown: [String; 4],
    odp: bool,
}

/// A time typed: seconds, or minutes and seconds, or hours too. In milliseconds.
fn time(s: &str) -> Option<u32> {
    let mut parts = s.trim().rsplit(':');
    let seconds = parts.next().and_then(number).filter(|n| *n >= 0.)?;
    let (mut ms, mut unit, mut last) = (seconds * 1000., 60_000., seconds);
    for p in parts {
        // Only the first one may be large.
        let n = p.trim().parse::<u32>().ok().filter(|_| last < 60. && unit < 1e9)? as f64;
        (ms, unit, last) = (ms + n * unit, unit * 60., n);
    }
    (ms <= LONGEST as f64).then_some(ms.round() as u32)
}
/// The same as it is shown: `5.25`, `1:30`, `1:00:00`.
fn time_text(ms: u32) -> String {
    let (s, rest) = (ms / 1000, ms % 1000);
    let mut o = match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => s.to_string(),
        (0, m, s) => format!("{m}:{s:02}"),
        (h, m, s) => format!("{h}:{m:02}:{s:02}"),
    };
    if rest > 0 {
        o += &crate::regional::decimal(format!(".{rest:03}").trim_end_matches('0').into());
    }
    o
}

impl App {
    /// Whether there is a clip picked, or only one in the slide and nothing picked.
    pub(in crate::ui) fn clip_chosen(&mut self) -> bool {
        let picked = self.affected();
        self.slides().is_some_and(|v| {
            let clips = v.clips(v.current);
            clips.iter().any(|c| picked.contains(&c.shape)) || (picked.is_empty() && clips.len() == 1)
        })
    }
    /// The options of the clip picked, or of the only one of the slide.
    pub(super) fn open_media_options(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let picked = self.affected();
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let clips = v.clips(i).to_vec();
        let c = match (clips.iter().find(|c| picked.contains(&c.shape)), clips.as_slice()) {
            (Some(c), _) => c.clone(),
            (None, [c]) => c.clone(),
            _ => return self.notify("Elige antes un audio o un vídeo"),
        };
        let play = v.editor.as_mut().map(|e| e.media_play(i, c.shape)).unwrap_or_default();
        let until = match play.slides {
            1 => 0,
            n if n >= ALL_SLIDES => 1,
            _ => 2,
        };
        let n = if until == 2 { play.slides } else { 3 };
        let (cut, length) = v.editor.as_mut().map(|e| (e.media_cut(i, c.shape), e.media_length(i, c.shape))).unwrap_or_default();
        let shown = [cut.start, length.map_or(cut.end, |n| n.saturating_sub(cut.end)), cut.fade.0, cut.fade.1].map(time_text);
        let odp = self.tabs.get(self.current).is_some_and(|p| p.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("odp")));
        let fields = [FROM, TO, COME, GO].into_iter().zip(shown.clone()).chain([(SLIDES, n.to_string())]).collect();
        self.open_dialog(Box::new(MediaOptions { slide: i, shape: c.shape, video: c.video, play, until, cut, length, shown, odp }), fields, START);
    }
}
impl SlidesView {
    /// Whether that shape is a video or a sound.
    pub(super) fn is_clip(&self, id: u32) -> bool {
        self.extra.media.has(self.current, id)
    }
}
impl MediaOptions {
    /// What is typed about the part that plays, or why it cannot be.
    fn typed(&self, d: &Dialog) -> Result<MediaCut, String> {
        let ids = [FROM, TO, COME, GO];
        if ids.iter().zip(&self.shown).all(|(id, s)| d.text(*id) == s) {
            return Ok(self.cut);
        }
        let get = |id: u8, low: u32, high: u32| time(d.text(id)).filter(|t| (low..=high).contains(t)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), time_text(low), time_text(high)));
        let Some(all) = self.length else {
            return Ok(MediaCut { start: get(FROM, 0, LONGEST)?, end: get(TO, 0, LONGEST)?, fade: (get(COME, 0, LONGEST)?, get(GO, 0, LONGEST)?) });
        };
        let start = get(FROM, 0, all.saturating_sub(1))?;
        let to = get(TO, start + 1, all.max(start + 1))?;
        let part = to - start;
        Ok(MediaCut { start, end: all.saturating_sub(to), fade: (get(COME, 0, part)?, get(GO, 0, part)?) })
    }
}
impl Content for MediaOptions {
    fn title(&self) -> String {
        if self.video { "Reproducción del vídeo" } else { "Reproducción del audio" }.into()
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let names = |v: Vec<&'static str>| v.into_iter().map(|n| crate::lang::tr(n).to_string()).collect::<Vec<_>>();
        let start = STARTS.iter().position(|s| s.1 == self.play.start).unwrap_or(0);
        let label = |s: &str| Control::Column(110., vec![vec![Control::Label(s.into())]]);
        let mut v = vec![vec![label("Empieza"), Control::Dropdown { id: START, width: 280., options: names(STARTS.iter().map(|s| s.0).collect()), selected: start }]];
        let mut until = vec![label("Se para"), Control::Dropdown { id: UNTIL, width: 280., options: names(UNTILS.to_vec()), selected: self.until }];
        if self.until == 2 {
            until.push(Control::TextField { id: SLIDES, width: 60. });
        }
        v.push(until);
        v.push(vec![Control::Checkbox { id: LOOP, text: "Repetir hasta que se pare".into(), on: self.play.looping }]);
        v.push(vec![Control::Checkbox { id: HIDE, text: "Ocultarlo durante la presentación".into(), on: self.play.hide }]);
        let (field, small) = (|id| Control::TextField { id, width: 80. }, |s: &str| Control::Column(100., vec![vec![Control::Label(s.into())]]));
        let mut part = vec![label("Desde"), field(FROM), small(if self.length.is_some() { "Hasta" } else { "Quitar del final" }), field(TO)];
        part.extend(self.length.map(|n| Control::Muted(trf!("Dura {}", time_text(n)))));
        v.push(part);
        v.push(vec![label("Aparece en"), field(COME), small("Desaparece en"), field(GO)]);
        v.push(vec![Control::Muted("En segundos, o en minutos y segundos: 1:30".into())]);
        if self.odp && self.typed(d).is_ok_and(|c| c != MediaCut::default()) {
            v.push(vec![Control::Muted("LibreOffice no lee el recorte ni los fundidos: allí se reproduce entero.".into())]);
        }
        if self.video {
            v.push(vec![Control::Muted("Si el vídeo no se puede ver aquí, se abre en el reproductor del sistema, que decide cuándo parar y si repite.".into())]);
        } else if self.play.hide && self.play.start == MediaStart::OnIt {
            v.push(vec![Control::Muted("Se verá mientras solo empiece al pulsar sobre él.".into())]);
        }
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(START, c) => self.play.start = STARTS.get(c as usize).map_or(self.play.start, |s| s.1),
            Act::Choose(UNTIL, c) => self.until = (c as usize).min(2),
            Act::Toggle(LOOP) => self.play.looping = !self.play.looping,
            Act::Toggle(HIDE) => self.play.hide = !self.play.hide,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.play.slides = match self.until {
            0 => 1,
            1 => ALL_SLIDES,
            _ => number(d.text(SLIDES)).filter(|n| n.fract() == 0. && (1. ..ALL_SLIDES as f64).contains(n)).ok_or("escribe cuántas diapositivas, con esta")? as u32,
        };
        let (i, shape, play, cut) = (self.slide, self.shape, self.play, self.typed(d)?);
        let both = |e: &mut presentation::edit::Editor| {
            e.set_media_play(i, shape, &play)?;
            e.set_media_cut(i, shape, &cut)
        };
        match app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.group(both)) {
            Some(_) => Ok(()),
            None => Err(app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn a_clip_is_told_how_to_play() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let order = || Action::Impress(Op::Extra(OpX::MediaOptions));
        b.app.make(order());
        assert!(b.app.dialog.is_none() && !b.app.clip_chosen(), "there is no clip");
        let dir = testdir::TempDir::new("media-options");
        std::fs::write(dir.join("song.mp3"), b"ID3\x03\x00 a song").unwrap();
        let id = b.app.tabs[b.app.current].id;
        b.app.slides_media(id, dir.join("song.mp3"));
        b.paint();
        let shape = b.app.slides().unwrap().sel[0];
        assert!(b.app.clip_chosen());
        assert!(b.app.shape_options(shape).iter().any(|c| c.order == Some(order())));
        b.app.make(order());
        b.app.dialog_action(Act::Choose(START, 1));
        b.app.dialog_action(Act::Toggle(LOOP));
        b.app.dialog_action(Act::Toggle(HIDE));
        b.app.dialog_action(Act::Choose(UNTIL, 2));
        b.paint();
        b.app.dialog.as_mut().unwrap().set(SLIDES, "0");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.as_ref().unwrap().note.is_some());
        b.app.dialog.as_mut().unwrap().set(SLIDES, "4");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let play = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().media_play(0, shape);
        assert_eq!(play(&mut b), MediaPlay { start: MediaStart::Auto, looping: true, slides: 4, hide: true });
        // Opened again it says the same, and accepting it changes nothing.
        b.app.make(order());
        b.paint();
        assert_eq!(b.app.dialog.as_ref().unwrap().text(SLIDES), "4");
        b.app.dialog_action(Act::Accept);
        b.app.make(Action::Undo);
        assert_eq!(play(&mut b), MediaPlay::default());
    }

    #[test]
    fn times_are_typed_and_shown() {
        let ms = |s: &str| time(s);
        assert_eq!([ms("0"), ms("5,25"), ms(" 1.5 "), ms("1:30"), ms("1:02,5"), ms("90"), ms("1:00:00"), ms("90:00")], [0, 5250, 1500, 90_000, 62_500, 90_000, 3_600_000, 5_400_000].map(Some));
        for bad in ["", "x", "-1", "1:60", "1:-5", ":", "1:2:3:4", "25:00:00", "1:90:00", "nan", "1e99", "1:"] {
            assert_eq!(ms(bad), None, "{bad}");
        }
        for t in [0, 7, 250, 59_999, 60_000, 61_010, 3_599_999, 3_600_000, LONGEST] {
            assert_eq!(ms(&time_text(t)), Some(t), "{}", time_text(t));
        }
    }
    /// So many milliseconds of silence, at 8 kHz and 8 bits.
    fn silence(ms: u32) -> Vec<u8> {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data".to_vec();
        w.extend((ms * 8).to_le_bytes());
        w.extend(vec![128; ms as usize * 8]);
        w
    }
    #[test]
    fn the_part_that_plays_and_its_fades() {
        let dir = testdir::TempDir::new("media-cut");
        // Of the second one it is not known how long it is.
        for (name, data, to, end) in [("a.wav", silence(4000), "3", 1000), ("a.ogg", b"OggS a song".to_vec(), "1", 1000)] {
            std::fs::write(dir.join(name), &data).unwrap();
            let mut b = Bench::new();
            b.app.new_presentation();
            b.paint();
            let id = b.app.tabs[b.app.current].id;
            b.app.slides_media(id, dir.join(name));
            b.paint();
            let shape = b.app.slides().unwrap().sel[0];
            let cut = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().media_cut(0, shape);
            let order = || Action::Impress(Op::Extra(OpX::MediaOptions));
            b.app.make(order());
            b.paint();
            let known = name == "a.wav";
            assert_eq!([FROM, TO, COME, GO].map(|k| b.app.dialog.as_ref().unwrap().text(k).to_string()), ["0", if known { "4" } else { "0" }, "0", "0"]);
            let set = |b: &mut Bench, k: u8, s: &str| b.app.dialog.as_mut().unwrap().set(k, s);
            set(&mut b, FROM, if known { "4" } else { "x" });
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "nothing would be left of it");
            for (k, s) in [(FROM, "0,5"), (TO, to), (COME, "0.25"), (GO, "1")] {
                set(&mut b, k, s);
            }
            b.app.dialog_action(Act::Toggle(LOOP));
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none());
            assert_eq!(cut(&mut b), MediaCut { start: 500, end, fade: (250, 1000) });
            // The same when it is opened again, and one step to undo with the rest.
            b.app.make(order());
            assert_eq!(b.app.dialog.as_ref().unwrap().text(TO), to);
            b.app.dialog_action(Act::Accept);
            b.app.make(Action::Undo);
            assert_eq!(cut(&mut b), MediaCut::default());
            let e = b.app.slides().unwrap().editor.as_mut().unwrap();
            assert_eq!(e.media_play(0, shape), MediaPlay::default());
        }
    }
}

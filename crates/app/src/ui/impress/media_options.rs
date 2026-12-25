//! How a video or a sound plays in the show: when it starts, whether it starts again, over how
//! many slides it goes on and whether it is seen. From the clip's menu and Format.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::*;
use presentation::animation::Start;
use presentation::edit::{MediaPlay, MediaStart, ALL_SLIDES};

const START: u8 = 10;
const LOOP: u8 = 11;
const UNTIL: u8 = 12;
const SLIDES: u8 = 13;
const HIDE: u8 = 14;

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
        self.open_dialog(Box::new(MediaOptions { slide: i, shape: c.shape, video: c.video, play, until }), vec![(SLIDES, n.to_string())], START);
    }
}
impl SlidesView {
    /// Whether that shape is a video or a sound.
    pub(super) fn is_clip(&self, id: u32) -> bool {
        self.extra.media.has(self.current, id)
    }
}
impl Content for MediaOptions {
    fn title(&self) -> String {
        if self.video { "Reproducción del vídeo" } else { "Reproducción del audio" }.into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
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
        let (i, shape, play) = (self.slide, self.shape, self.play);
        match app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_media_play(i, shape, &play)) {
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
}

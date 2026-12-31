//! Options of an effect, over the animation pane: text by words or letters, repeats, how it starts
//! and ends, and its sound; and the dialog to choose one among all the effects.
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::*;
use presentation::anim::options::{After, Options, Repeat, TextBy};
use presentation::animation::THEME;
use presentation::animation_pane::PaneEffect;
use presentation::edit::sounds::{is_wav, MAX_SOUND};

const TEXT: u8 = 30;
const GAP: u8 = 31;
const REPEAT: u8 = 32;
const REWIND: u8 = 33;
const REVERSE: u8 = 34;
const START: u8 = 35;
const END: u8 = 36;
pub(super) const CHOOSE: u8 = 37;
pub(super) const REMOVE: u8 = 38;
const AFTER: u8 = 39;
const DIM: u8 = 42;

const AFTERS: [&str; 4] = ["No cambia", "Atenuar con un color", "Ocultar", "Ocultar con el siguiente clic"];
/// The colour a shape is dimmed with until another is chosen.
const DIMMED: u32 = 0xBFBFBF;

const TEXTS: [(&str, TextBy); 3] = [("Todo a la vez", TextBy::All), ("Por palabras", TextBy::Word), ("Por letras", TextBy::Letter)];
const REPEATS: [(&str, Repeat); 8] = [
    ("No", Repeat::Once),
    ("2 veces", Repeat::Times(2000)),
    ("3 veces", Repeat::Times(3000)),
    ("4 veces", Repeat::Times(4000)),
    ("5 veces", Repeat::Times(5000)),
    ("10 veces", Repeat::Times(10_000)),
    ("Hasta el siguiente clic", Repeat::UntilClick),
    ("Hasta el final de la diapositiva", Repeat::UntilSlideEnd),
];

/// Letters of a sound's name that fit.
const LONG: usize = 28;
/// What a dialog does with a sound when it is accepted.
#[derive(Default)]
pub(super) enum Sound {
    /// As it was, with its name if there is one.
    #[default]
    None,
    Kept(String),
    Removed,
    New(Vec<u8>, String),
}
impl Sound {
    pub fn of(name: Option<String>) -> Sound {
        name.map_or(Sound::None, |n| Sound::Kept(if n.is_empty() { "WAV".into() } else { n }))
    }
    /// Whether there is one now.
    pub fn is_some(&self) -> bool {
        matches!(self, Sound::Kept(_) | Sound::New(..))
    }
    /// The row with its name and buttons.
    pub fn row(&self) -> Vec<Control> {
        let name = match self {
            Sound::Kept(n) | Sound::New(_, n) => Some(n.clone()),
            _ => None,
        };
        let shown = match &name {
            Some(n) if n.chars().count() > LONG => n.chars().take(LONG).chain(['…']).collect(),
            Some(n) => n.clone(),
            None => crate::lang::tr("Sin sonido").to_string(),
        };
        let mut v = vec![Control::Label("Sonido".into()), Control::Label(shown), Control::Button { id: CHOOSE, text: "Elegir…".into() }];
        if name.is_some() {
            v.push(Control::Button { id: REMOVE, text: "Quitar".into() });
        }
        v
    }
    /// Its buttons.
    pub fn touch(&mut self, app: &mut App, a: Act) {
        match a {
            Act::Button(CHOOSE) => {
                if let Some(v) = app.slides() {
                    v.extra.sound = Some(true);
                }
            }
            Act::Button(REMOVE) => *self = if matches!(self, Sound::None) { Sound::None } else { Sound::Removed },
            _ => {}
        }
    }
    /// A sound that was asked for.
    pub fn receive(&mut self, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        match x.downcast::<Result<(Vec<u8>, String), String>>().map(|x| *x) {
            Ok(Ok((b, n))) => *self = Sound::New(b, n),
            Ok(Err(e)) => d.note = Some(e),
            Err(_) => {}
        }
    }
    /// The change to make: `Some(None)` takes it away.
    pub fn change(&mut self) -> Option<Option<(Vec<u8>, String)>> {
        match std::mem::take(self) {
            Sound::New(b, n) => {
                *self = Sound::Kept(n.clone());
                Some(Some((b, n)))
            }
            Sound::Removed => Some(None),
            x => {
                *self = x;
                None
            }
        }
    }
}

impl App {
    /// The sound chooser a dialog asked for, once.
    pub(in crate::ui) fn ask_sound(&mut self) -> Option<WindowCommand> {
        if let Some(c) = self.area_picture_asked() {
            return Some(c);
        }
        let p = self.tabs.get_mut(self.current)?;
        let View::Slides(v) = &mut p.view else { return None };
        if std::mem::take(&mut v.extra.link_file) {
            return Some(WindowCommand::Files(p.id, FilesFor::Link));
        }
        if std::mem::take(&mut v.extra.art_folder) {
            return Some(WindowCommand::Files(p.id, FilesFor::Gallery));
        }
        if v.extra.fill_ask == Some(true) {
            v.extra.fill_ask = Some(false);
            return Some(WindowCommand::Image(p.id));
        }
        if let Some(only) = v.extra.design_file.take() {
            v.extra.design_only = only;
            return Some(WindowCommand::Files(p.id, FilesFor::Design));
        }
        if v.extra.sound != Some(true) {
            return None;
        }
        v.extra.sound = Some(false);
        Some(WindowCommand::Sound(p.id))
    }
    /// The file chosen for the dialog that asked for it.
    pub(super) fn sound_chosen(&mut self, tab: u64, path: &Path) {
        let read = || {
            use std::io::Read;
            let bad = "solo se pueden usar sonidos WAV de hasta 50 MB";
            let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
            if !m.is_file() || m.len() > MAX_SOUND as u64 {
                return Err(bad.to_string());
            }
            let mut b = vec![];
            std::fs::File::open(path).map_err(ooxml::why_not_read)?.take(MAX_SOUND as u64 + 1).read_to_end(&mut b).map_err(|e| e.to_string())?;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if is_wav(&b) { Ok((b, name)) } else { Err(bad.to_string()) }
        };
        let r: Result<(Vec<u8>, String), String> = read();
        self.give_dialog(tab, Box::new(r));
    }
}

pub(super) struct EffectOptions {
    slide: usize,
    k: usize,
    o: Options,
    has_text: bool,
    sound: Sound,
}
impl EffectOptions {
    pub fn of(slide: usize, k: usize, e: &PaneEffect) -> (EffectOptions, Vec<(u8, String)>) {
        let x = EffectOptions { slide, k, o: e.options, has_text: e.has_text && e.para.is_none() || e.options.text != TextBy::All, sound: Sound::of(e.sound.as_ref().map(|s| s.1.clone())) };
        (x, vec![(GAP, e.options.gap.max(if e.options.text == TextBy::All { presentation::anim::options::GAP } else { 0 }).to_string())])
    }
}
impl Content for EffectOptions {
    fn follows_theme(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        "Opciones del efecto".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        if self.has_text {
            let k = TEXTS.iter().position(|t| t.1 == self.o.text).unwrap_or(0);
            let mut r = vec![Control::Label("Texto".into()), Control::Dropdown { id: TEXT, width: 150., options: TEXTS.iter().map(|t| t.0.to_string()).collect(), selected: k }];
            if self.o.text != TextBy::All {
                r.extend([Control::Label("Espera entre ellas (%)".into()), Control::TextField { id: GAP, width: 60. }]);
            }
            v.push(r);
        }
        let mut names: Vec<String> = REPEATS.iter().map(|r| r.0.to_string()).collect();
        let k = REPEATS.iter().position(|r| r.1 == self.o.repeat).unwrap_or_else(|| {
            if let Repeat::Times(n) = self.o.repeat {
                names.push(trf!("{} veces", crate::regional::decimal(format!("{}", n as f32 / 1000.))));
            }
            names.len() - 1
        });
        v.push(vec![Control::Label("Repetir".into()), Control::Dropdown { id: REPEAT, width: 260., options: names, selected: k }]);
        v.push(vec![Control::Checkbox { id: REWIND, text: "Rebobinar al terminar".into(), on: self.o.rewind }, Control::Checkbox { id: REVERSE, text: "Ida y vuelta".into(), on: self.o.auto_reverse }]);
        v.push(vec![Control::Checkbox { id: START, text: "Comienzo suave".into(), on: self.o.smooth_start }, Control::Checkbox { id: END, text: "Final suave".into(), on: self.o.smooth_end }]);
        let k = match self.o.after {
            None => 0,
            Some(After { dim: Some(_), .. }) => 1,
            Some(After { next, .. }) => 2 + next as usize,
        };
        let mut r = vec![Control::Label("Después de la animación".into()), Control::Dropdown { id: AFTER, width: 230., options: AFTERS.iter().map(|a| crate::lang::tr(a).to_string()).collect(), selected: k }];
        if let Some(After { dim: Some(c), .. }) = self.o.after {
            r.push(Control::Color { id: DIM, color: (c != THEME).then_some(c) });
        }
        v.push(r);
        v.push(self.sound.row());
        v
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(TEXT, c) => self.o.text = TEXTS.get(c as usize).map_or(self.o.text, |t| t.1),
            Act::Choose(REPEAT, c) => self.o.repeat = REPEATS.get(c as usize).map_or(self.o.repeat, |t| t.1),
            Act::Toggle(REWIND) => self.o.rewind = !self.o.rewind,
            Act::Toggle(REVERSE) => self.o.auto_reverse = !self.o.auto_reverse,
            Act::Toggle(START) => self.o.smooth_start = !self.o.smooth_start,
            Act::Toggle(END) => self.o.smooth_end = !self.o.smooth_end,
            Act::Choose(AFTER, c) => {
                self.o.after = match (c, self.o.after) {
                    (1, Some(a @ After { dim: Some(_), .. })) => Some(a),
                    (1, _) => Some(After { dim: Some(DIMMED), next: true }),
                    (2 | 3, _) => Some(After { dim: None, next: c == 3 }),
                    _ => None,
                }
            }
            Act::Color(DIM, Some(c)) => {
                if let Some(a) = &mut self.o.after {
                    a.dim = Some(c & 0xFF_FFFF);
                }
            }
            a => self.sound.touch(app, a),
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        self.sound.receive(d, x);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let mut o = self.o;
        if o.text != TextBy::All {
            o.gap = whole(number(d.text(GAP)).filter(|x| (0. ..=1000.).contains(x)).ok_or("la espera tiene que ser un tanto por ciento")?)? as u32;
        }
        let sound = self.sound.change();
        let (i, k) = (self.slide, self.k);
        app.with_slides(|v, _| {
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                e.set_animation_options(i, k, &o)?;
                sound.map_or(Ok(()), |s| e.set_animation_sound(i, k, s))
            })
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())?;
        d.returns = Some(Box::new(()));
        Ok(())
    }
}

const NEW_CLASS: u8 = 40;
const NEW_EFFECT: u8 = 41;
/// Chooses an effect for some shapes, among all of them.
struct AddEffect {
    ids: Vec<u32>,
    class: usize,
    k: usize,
}
impl App {
    pub(super) fn open_add_effect(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        if ids.is_empty() {
            return self.notify("Elige una forma para animarla");
        }
        self.open_dialog(Box::new(AddEffect { ids, class: 0, k: 0 }), vec![], NEW_EFFECT);
    }
}
impl Content for AddEffect {
    fn title(&self) -> String {
        "Más efectos".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let names = |v: Vec<&'static str>| v.into_iter().map(|n| crate::lang::tr(n).to_string()).collect::<Vec<_>>();
        vec![
            vec![Control::Tabs { id: NEW_CLASS, options: animation_pane::CLASSES.to_vec(), selected: self.class }],
            vec![Control::List { id: NEW_EFFECT, width: 380., rows: 12, options: names(animation_pane::effects_of(self.class).iter().map(|e| e.0).collect()), selected: self.k }],
        ]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Añadir")
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(NEW_CLASS, c) => {
                (self.class, self.k) = ((c as usize).min(animation_pane::CLASSES.len() - 1), 0);
                d.focus = NEW_EFFECT;
            }
            Act::Choose(NEW_EFFECT, c) => self.k = c as usize,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let Some(e) = animation_pane::effects_of(self.class).get(self.k).map(|e| e.1) else { return Ok(()) };
        let output = self.class == animation_pane::EXIT;
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.animate(v.current, &self.ids, Some((e, output))));
        Ok(())
    }
}

#[cfg(test)]
#[path = "effect_options_tests.rs"]
mod tests;

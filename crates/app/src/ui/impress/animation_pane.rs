//! Animation pane (Animation > Animation Pane…): the effects of the slide in view in the order
//! they play. Each one can be moved, removed, changed, started on click, with or after the
//! previous one, delayed and lengthened, its text built paragraph by paragraph, or started by a
//! click on a shape (a trigger); its options (repeats, words and letters, sound) are in a dialog of
//! their own. One effect is seen in the slide itself, and the preview plays them all full screen.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::effect_options::EffectOptions;
use super::*;
use presentation::anim::presets;
use presentation::animation::{Effect, Start, THEME};
use presentation::animation_pane::{PaneEffect, MAX_MS};

const LIST: u8 = 10;
const EFFECT: u8 = 11;
const START: u8 = 12;
const DIRECTION: u8 = 13;
const DELAY: u8 = 14;
const DURATION: u8 = 15;
const UP: u8 = 20;
const DOWN: u8 = 21;
const REMOVE: u8 = 22;
const APPLY: u8 = 23;
const PREVIEW: u8 = 24;
const TEXT: u8 = 16;
const TRIGGER: u8 = 17;
const CLASS: u8 = 18;
const COLOR: u8 = 19;
const ADD: u8 = 25;
const OPTIONS: u8 = 26;
const DRAW: u8 = 27;
const SEE: u8 = 28;

/// How a text can come in: as one object, or paragraph by paragraph down to a level.
pub(super) const BUILDS: [(&str, Option<u8>); 4] = [("Como un objeto", None), ("Por párrafos de 1.er nivel", Some(1)), ("Por párrafos de 2.º nivel", Some(2)), ("Por párrafos de 3.er nivel", Some(3))];
/// Shapes offered as triggers, at most.
const MAX_TRIGGERS: usize = 60;

/// What an effect is for, in the order the pane offers it.
pub(super) const CLASSES: [&str; 4] = ["Entrada", "Salida", "Énfasis", "Trayectoria"];
pub(super) const EXIT: usize = 1;
const PATH: usize = 3;
pub(super) const STARTS: [(&str, Start); 3] = [("Al hacer clic", Start::Click), ("Con la anterior", Start::WithPrevious), ("Después de la anterior", Start::AfterPrevious)];

/// The effects of a class, with their names.
pub(super) fn effects_of(class: usize) -> Vec<(&'static str, Effect)> {
    match class {
        0 | EXIT => presets::IN_OUTS.iter().map(|p| (if class == EXIT && !p.2.is_empty() { p.2 } else { p.1 }, presets::first_choice(presets::in_out(p.0, 0)))).collect(),
        PATH => presets::LINES_OUT.iter().map(|l| (l.1, Effect::MotionPath(l.2 .0, l.2 .1))).chain(presets::PATHS.iter().map(|p| (p.1, Effect::Path(p.0)))).collect(),
        _ => presets::EMPHASES.iter().map(|p| (p.1, presets::first_choice(presets::emphasis(p.0, 0)))).chain(presets::COLOURS.iter().map(|c| (c.1, Effect::Color(c.0, 0xC00000)))).collect(),
    }
}
/// The same effect, whatever its options are.
pub(super) fn same(a: Effect, b: Effect) -> bool {
    match (a, b) {
        (Effect::Color(a, _), Effect::Color(b, _)) => a == b,
        (Effect::MotionPath(..), Effect::MotionPath(..)) => presets::name(a, false) == presets::name(b, false),
        (Effect::Rotate | Effect::Emphasis(8, _), Effect::Rotate | Effect::Emphasis(8, _)) => true,
        (Effect::Emphasis(a, _), Effect::Emphasis(b, _)) => a == b,
        (a, b) => a == b || presets::in_out_of(a).zip(presets::in_out_of(b)).is_some_and(|(a, b)| a.0 == b.0),
    }
}
/// Class of an effect and its position there (`None` if it is not in the list).
fn choice_of(e: Effect, output: bool) -> (usize, Option<usize>) {
    let class = match e {
        Effect::MotionPath(..) | Effect::Path(_) => PATH,
        Effect::Pulse | Effect::Rotate | Effect::Emphasis(..) | Effect::Color(..) => 2,
        _ if output => EXIT,
        _ => 0,
    };
    (class, effects_of(class).iter().position(|x| same(x.1, e)))
}
fn effect_name(e: Effect, output: bool) -> String {
    let Some(n) = presets::name(e, output) else { return crate::lang::tr("Otro efecto").to_string() };
    if n.starts_with("Trayectoria") || matches!(e, Effect::Media(_)) {
        return crate::lang::tr(n).to_string();
    }
    format!("{}: {}", crate::lang::tr(CLASSES[choice_of(e, output).0]), crate::lang::tr(n))
}
/// Seconds as typed in the fields: the decimal sign of the locale, at most two of them.
pub(super) fn seconds(ms: u32) -> String {
    let s = format!("{:.2}", ms as f64 / 1000.);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    crate::regional::decimal(s.into())
}
/// One line of the list.
fn label(k: usize, e: &PaneEffect) -> String {
    let effect = e.effect.map_or_else(|| crate::lang::tr("Otro efecto").to_string(), |x| effect_name(x, e.output));
    let name = if e.name.is_empty() { crate::lang::tr("Forma").to_string() } else { e.name.clone() };
    let start = match e.start {
        Start::Click => "",
        Start::WithPrevious => "  ↔",
        Start::AfterPrevious => "  →",
    };
    let len = if e.dur_ms > 1 { format!(" · {} s", seconds(e.dur_ms)) } else { String::new() };
    let sound = if e.sound.is_some() { "  ♪" } else { "" };
    let para = e.para.map(|p| format!(" ¶{}", p + 1)).unwrap_or_default();
    let trigger = match e.trigger {
        Some(_) => format!("  ▶ {}", if e.trigger_name.is_empty() { crate::lang::tr("Forma").to_string() } else { e.trigger_name.clone() }),
        None => String::new(),
    };
    format!("{}.{start}  {name}{para} · {effect}{len}{sound}{trigger}", k + 1)
}

pub(in crate::ui) struct AnimationPane {
    effects: Vec<PaneEffect>,
    sel: usize,
    /// Shapes of the slide that can start effects: tree id and name.
    shapes: Vec<(u32, String)>,
    /// Shapes picked on the slide, which can get more effects.
    picked: Vec<u32>,
}

impl App {
    pub(super) fn open_animation_pane(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        let picked = self.affected();
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return };
        if !e.animations_editable(i) {
            self.notify("esta diapositiva tiene animaciones que aquí no se saben cambiar");
            return;
        }
        let effects = e.animation_list(i);
        // The effect of the chosen shape, if it has one.
        let selected = picked.first().copied();
        let sel = selected.and_then(|id| effects.iter().position(|x| x.shape == Some(id))).unwrap_or(0);
        let fields = effects.get(sel).map(|x| vec![(DELAY, seconds(x.delay_ms)), (DURATION, seconds(x.dur_ms))]).unwrap_or_default();
        let shapes = e.shape_names(i).into_iter().take(MAX_TRIGGERS).collect();
        self.open_dialog(Box::new(AnimationPane { effects, sel, shapes, picked }), fields, LIST);
    }
}

impl AnimationPane {
    /// Reads the list again after a change, keeping the chosen effect in view.
    fn reload(&mut self, app: &mut App, d: &mut Dialog, sel: usize) {
        let Some(v) = app.slides() else { return };
        let i = v.current;
        self.effects = v.editor.as_mut().map(|e| e.animation_list(i)).unwrap_or_default();
        self.sel = sel.min(self.effects.len().saturating_sub(1));
        self.fields(d);
    }
    fn fields(&self, d: &mut Dialog) {
        if let Some(x) = self.effects.get(self.sel) {
            d.set(DELAY, &seconds(x.delay_ms));
            d.set(DURATION, &seconds(x.dur_ms));
        }
    }
    /// One more effect for the shapes picked, to be changed from here.
    fn add(&mut self, app: &mut App, d: &mut Dialog) {
        let (ids, before) = (self.picked.clone(), self.effects.clone());
        self.change(app, d, 0, |ed, i| ed.set_effect(i, &ids, Some((Effect::Fade, false))));
        // The new one goes after the slide's own clicks, before those of the triggers.
        let new = self.effects.iter().rposition(|x| x.trigger.is_none() && x.shape.is_some_and(|s| ids.contains(&s)));
        self.sel = if self.effects.len() > before.len() { new.unwrap_or(0) } else { self.sel };
        self.fields(d);
    }
    /// Runs a change on the slide in view; a failure is shown in the dialog.
    fn change(&mut self, app: &mut App, d: &mut Dialog, sel: usize, f: impl FnOnce(&mut presentation::edit::Editor, usize) -> Result<(), String>) {
        let r = app.with_slides(|v, _| {
            let i = v.current;
            f(v.editor.as_mut().ok_or("no se puede editar")?, i)
        });
        if r.is_none() {
            d.note = app.tabs.get(app.current).and_then(|p| p.note.clone());
        }
        self.reload(app, d, sel);
    }
    /// Delay and duration typed in the fields.
    fn timing(&self, d: &Dialog) -> Result<(u32, Option<u32>), String> {
        let ms = |id: u8| number(d.text(id)).filter(|x| *x >= 0. && *x * 1000. <= MAX_MS as f64).map(|x| (x * 1000.).round() as u32);
        let delay = ms(DELAY).ok_or("el retraso tiene que ser un número de segundos")?;
        let dur = ms(DURATION).ok_or("la duración tiene que ser un número de segundos")?;
        // An appearance has no length to change.
        let changes = self.effects.get(self.sel).is_some_and(|x| x.dur_ms > 1);
        Ok((delay, (changes && dur > 0).then_some(dur)))
    }
    fn apply_timing(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let Some(x) = self.effects.get(self.sel) else { return Ok(()) };
        let (delay, dur) = self.timing(d)?;
        if delay == x.delay_ms && dur.is_none_or(|v| v == x.dur_ms) {
            return Ok(());
        }
        let k = self.sel;
        self.change(app, d, k, |e, i| e.set_animation_timing(i, k, delay, dur));
        d.note.clone().map_or(Ok(()), Err)
    }
}

impl Content for AnimationPane {
    fn follows_theme(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        "Panel de animación".into()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        if self.effects.is_empty() {
            let mut v = vec![vec![Control::Muted("Esta diapositiva no tiene animaciones. Elige una forma y usa el menú Animación.".into())]];
            if !self.picked.is_empty() {
                v.push(vec![Control::Button { id: ADD, text: "Añadir".into() }]);
            }
            return v;
        }
        let options = self.effects.iter().enumerate().map(|(k, e)| label(k, e)).collect();
        let mut v = vec![vec![Control::List { id: LIST, width: 580., rows: 8, options, selected: self.sel }]];
        let mut b = vec![
            Control::Button { id: UP, text: "Subir".into() },
            Control::Button { id: DOWN, text: "Bajar".into() },
            Control::Button { id: REMOVE, text: "Quitar".into() },
            Control::Button { id: SEE, text: "Ver este efecto".into() },
            Control::Button { id: PREVIEW, text: "Vista previa".into() },
        ];
        if !self.picked.is_empty() {
            b.insert(0, Control::Button { id: ADD, text: "Añadir".into() });
        }
        v.push(b);
        let Some(x) = self.effects.get(self.sel) else { return v };
        match x.effect {
            Some(e @ Effect::Media(_)) => v.push(vec![Control::Label("Efecto".into()), Control::Label(effect_name(e, false))]),
            Some(e) => {
                let (class, k) = choice_of(e, x.output);
                let mut names: Vec<String> = effects_of(class).iter().map(|c| crate::lang::tr(c.0).to_string()).collect();
                let k = k.unwrap_or_else(|| {
                    names.push(presets::name(e, x.output).map_or_else(|| crate::lang::tr("Otro efecto").to_string(), |n| crate::lang::tr(n).to_string()));
                    names.len() - 1
                });
                v.push(vec![Control::Label("Efecto".into()), Control::Dropdown { id: CLASS, width: 120., options: CLASSES.iter().map(|c| crate::lang::tr(c).to_string()).collect(), selected: class }, Control::Dropdown { id: EFFECT, width: 270., options: names, selected: k }]);
                let mut o = vec![Control::Label("Opciones".into())];
                let c = presets::choices(e);
                if !c.is_empty() {
                    let now = presets::choice(e);
                    let mut names: Vec<String> = c.iter().map(|c| crate::lang::tr(c.1).to_string()).collect();
                    let k = c.iter().position(|c| c.0 == now).unwrap_or_else(|| {
                        names.push(crate::lang::tr("Otra").to_string());
                        c.len()
                    });
                    o.push(Control::Dropdown { id: DIRECTION, width: 250., options: names, selected: k });
                }
                if let Effect::Color(_, c) = e {
                    o.push(Control::Color { id: COLOR, color: (c != THEME).then_some(c) });
                }
                if class == PATH {
                    o.push(Control::Button { id: DRAW, text: "Dibujar…".into() });
                }
                o.push(Control::Button { id: OPTIONS, text: "Repetición, texto y sonido…".into() });
                v.push(o);
            }
            None => v.push(vec![Control::Label("Efecto".into()), Control::Label("Otro efecto (se conserva tal cual)".into()), Control::Button { id: OPTIONS, text: "Repetición, texto y sonido…".into() }]),
        }
        let start = STARTS.iter().position(|s| s.1 == x.start).unwrap_or(0);
        v.push(vec![Control::Label("Empieza".into()), Control::Dropdown { id: START, width: 260., options: STARTS.iter().map(|s| s.0.to_string()).collect(), selected: start }]);
        if x.has_text && x.effect.is_some() {
            let k = BUILDS.iter().position(|b| b.1 == x.build_level.map(|l| l.min(3))).unwrap_or(0);
            v.push(vec![Control::Label("Texto".into()), Control::Dropdown { id: TEXT, width: 260., options: BUILDS.iter().map(|b| b.0.to_string()).collect(), selected: k }]);
        }
        let mut triggers = vec![crate::lang::tr("Con la secuencia de clics").to_string()];
        triggers.extend(self.shapes.iter().map(|s| trf!("Al hacer clic en {}", if s.1.is_empty() { crate::lang::tr("Forma").to_string() } else { s.1.clone() })));
        let k = x.trigger.and_then(|t| self.shapes.iter().position(|s| s.0 == t)).map_or(0, |p| p + 1);
        v.push(vec![Control::Label("Desencadenador".into()), Control::Dropdown { id: TRIGGER, width: 260., options: triggers, selected: k }]);
        let mut t = vec![Control::Label("Retraso (s)".into()), Control::TextField { id: DELAY, width: 70. }];
        if x.dur_ms > 1 {
            t.extend([Control::Label("Duración (s)".into()), Control::TextField { id: DURATION, width: 70. }]);
        }
        t.push(Control::Button { id: APPLY, text: "Aplicar".into() });
        v.push(t);
        v
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let k = self.sel;
        match a {
            Act::Choose(LIST, i) if (i as usize) < self.effects.len() => {
                self.sel = i as usize;
                self.fields(d);
            }
            Act::Choose(CLASS, c) => {
                let Some(x) = self.effects.get(k).filter(|x| !matches!(x.effect, Some(Effect::Media(_)))) else { return };
                let class = (c as usize).min(PATH);
                let Some(now) = x.effect.filter(|e| choice_of(*e, x.output).0 != class) else { return };
                // An entrance and its exit are the same effect.
                let e = if class <= EXIT && presets::in_out_of(now).is_some() { Some(now) } else { effects_of(class).get(class.min(1)).map(|x| x.1) };
                let Some(e) = e else { return };
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, e, class == EXIT));
            }
            Act::Choose(EFFECT, c) => {
                let Some((x, now)) = self.effects.get(k).and_then(|x| Some((x, x.effect?))) else { return };
                let class = choice_of(now, x.output).0;
                let Some(&(_, mut e)) = effects_of(class).get(c as usize) else { return };
                if same(e, now) {
                    return;
                }
                // It keeps the side it had, if the new one can come from there, and its colour.
                let side = presets::choice(now);
                e = match (e, now) {
                    (Effect::Color(id, _), Effect::Color(_, c)) if c != THEME => Effect::Color(id, c),
                    _ if class <= EXIT && matches!(side, 1 | 2 | 4 | 8) && presets::choices(e).iter().any(|c| c.0 == side) && presets::in_out_of(e).is_some_and(|x| x.0 != 21) => presets::with_choice(e, side),
                    _ => e,
                };
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, e, class == EXIT));
            }
            Act::Choose(DIRECTION, c) => {
                let Some((output, e)) = self.effects.get(k).and_then(|x| Some((x.output, x.effect?))) else { return };
                let Some(c) = presets::choices(e).get(c as usize) else { return };
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, presets::with_choice(e, c.0), output));
            }
            Act::Color(COLOR, Some(c)) => {
                let Some(Effect::Color(id, _)) = self.effects.get(k).and_then(|x| x.effect) else { return };
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, Effect::Color(id, c & 0xFFFFFF), false));
            }
            Act::Choose(START, c) => {
                let Some(&(_, start)) = STARTS.get(c as usize) else { return };
                self.change(app, d, k, |ed, i| ed.set_animation_start(i, k, start));
            }
            Act::Choose(TEXT, c) => {
                let Some(&(_, level)) = BUILDS.get(c as usize) else { return };
                self.change(app, d, k, |ed, i| ed.set_text_build(i, k, level));
            }
            Act::Choose(TRIGGER, c) => {
                let trigger = match c {
                    0 => None,
                    c => match self.shapes.get(c as usize - 1) {
                        Some(s) => Some(s.0),
                        None => return,
                    },
                };
                // The effect moves with its sequence: follow it.
                let shape = self.effects.get(k).and_then(|x| x.shape);
                self.change(app, d, k, |ed, i| ed.set_animation_trigger(i, k, trigger));
                if let Some(p) = self.effects.iter().position(|x| x.shape == shape && x.trigger == trigger) {
                    self.sel = p;
                    self.fields(d);
                }
            }
            Act::Button(ADD) => self.add(app, d),
            Act::Button(OPTIONS) => {
                if let (Some(x), Some(v)) = (self.effects.get(k), app.slides()) {
                    let (what, fields) = EffectOptions::of(v.current, k, x);
                    d.over(Box::new(what), fields, 0);
                }
            }
            Act::Button(DRAW) => {
                d.close = true;
                if let Some(id) = self.effects.get(k).and_then(|x| x.shape) {
                    app.draw_path(Some((id, k)));
                }
            }
            Act::Button(UP) if k > 0 => self.change(app, d, k - 1, |ed, i| ed.move_animation(i, k, k - 1)),
            Act::Button(DOWN) if k + 1 < self.effects.len() => self.change(app, d, k + 1, |ed, i| ed.move_animation(i, k, k + 1)),
            Act::Button(REMOVE) if k < self.effects.len() => self.change(app, d, k, |ed, i| ed.delete_animation(i, k)),
            Act::Button(APPLY) => {
                if let Err(e) = self.apply_timing(app, d) {
                    d.note = Some(e);
                }
            }
            Act::Button(SEE) => {
                if let Err(e) = self.apply_timing(app, d) {
                    d.note = Some(e);
                    return;
                }
                if let Some(x) = self.effects.get(self.sel) {
                    app.glance_at(vec![x.node]);
                }
            }
            Act::Button(PREVIEW) => {
                if let Err(e) = self.apply_timing(app, d) {
                    d.note = Some(e);
                    return;
                }
                d.close = true;
                app.start_preview();
            }
            _ => {}
        }
    }
    /// Its options were accepted.
    fn receive(&mut self, app: &mut App, d: &mut Dialog, _: Box<dyn std::any::Any>) {
        self.reload(app, d, self.sel);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.apply_timing(app, d)
    }
}

#[cfg(test)]
mod tests;

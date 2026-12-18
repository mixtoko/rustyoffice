//! Animation pane (Animation > Animation Pane…): the effects of the slide in view in the order
//! they play. Each one can be moved, removed, changed, started on click, with or after the
//! previous one, delayed and lengthened, its text built paragraph by paragraph, or started by a
//! click on a shape (a trigger); the preview plays the slide's effects full screen.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::*;
use presentation::animation::{Effect, Start};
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

/// How a text can come in: as one object, or paragraph by paragraph down to a level.
const BUILDS: [(&str, Option<u8>); 4] = [("Como un objeto", None), ("Por párrafos de 1.er nivel", Some(1)), ("Por párrafos de 2.º nivel", Some(2)), ("Por párrafos de 3.er nivel", Some(3))];
/// Shapes offered as triggers, at most.
const MAX_TRIGGERS: usize = 60;

/// Effects the pane offers: label, effect and whether it is an exit.
const CHOICES: [(&str, Effect, bool); 16] = [
    ("Entrada: Aparecer", Effect::Appear, false),
    ("Entrada: Desvanecer", Effect::Fade, false),
    ("Entrada: Volar", Effect::FlyIn(Direction::Down), false),
    ("Entrada: Barrido", Effect::Wipe(Direction::Left), false),
    ("Entrada: Zoom", Effect::Zoom, false),
    ("Salida: Desaparecer", Effect::Appear, true),
    ("Salida: Desvanecer", Effect::Fade, true),
    ("Salida: Volar", Effect::FlyIn(Direction::Down), true),
    ("Salida: Barrido", Effect::Wipe(Direction::Left), true),
    ("Salida: Zoom", Effect::Zoom, true),
    ("Énfasis: Pulso", Effect::Pulse, false),
    ("Énfasis: Girar", Effect::Rotate, false),
    ("Trayectoria a la derecha", Effect::MotionPath(250, 0), false),
    ("Trayectoria a la izquierda", Effect::MotionPath(-250, 0), false),
    ("Trayectoria hacia abajo", Effect::MotionPath(0, 250), false),
    ("Trayectoria hacia arriba", Effect::MotionPath(0, -250), false),
];
const STARTS: [(&str, Start); 3] = [("Al hacer clic", Start::Click), ("Con la anterior", Start::WithPrevious), ("Después de la anterior", Start::AfterPrevious)];
const DIRECTIONS: [(&str, Direction); 4] = [("Desde abajo", Direction::Down), ("Desde la izquierda", Direction::Left), ("Desde la derecha", Direction::Right), ("Desde arriba", Direction::Up)];

/// Position in `CHOICES` of an effect (a path goes to the nearest of the four).
fn choice_of(e: Effect, output: bool) -> Option<usize> {
    CHOICES.iter().position(|(_, c, s)| {
        *s == output
            && match (c, e) {
                (Effect::FlyIn(_), Effect::FlyIn(_)) | (Effect::Wipe(_), Effect::Wipe(_)) => true,
                (Effect::MotionPath(cx, cy), Effect::MotionPath(x, y)) => {
                    if x.abs() >= y.abs() { cx.signum() == x.signum() && *cy == 0 } else { cy.signum() == y.signum() && *cx == 0 }
                }
                (a, b) => *a == b,
            }
    })
}
fn direction_of(e: Effect) -> Option<Direction> {
    match e {
        Effect::FlyIn(d) | Effect::Wipe(d) => Some(d),
        _ => None,
    }
}
/// Seconds as typed in the fields: a comma for decimals, at most two of them.
fn seconds(ms: u32) -> String {
    let s = format!("{:.2}", ms as f64 / 1000.);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    s.replace('.', ",")
}
/// One line of the list.
fn label(k: usize, e: &PaneEffect) -> String {
    let effect = match e.effect.and_then(|x| choice_of(x, e.output)) {
        Some(c) => crate::lang::tr(CHOICES[c].0).to_string(),
        None => crate::lang::tr("Otro efecto").to_string(),
    };
    let name = if e.name.is_empty() { crate::lang::tr("Forma").to_string() } else { e.name.clone() };
    let start = match e.start {
        Start::Click => "",
        Start::WithPrevious => "  ↔",
        Start::AfterPrevious => "  →",
    };
    let len = if e.dur_ms > 1 { format!(" · {} s", seconds(e.dur_ms)) } else { String::new() };
    let para = e.para.map(|p| format!(" ¶{}", p + 1)).unwrap_or_default();
    let trigger = match e.trigger {
        Some(_) => format!("  ▶ {}", if e.trigger_name.is_empty() { crate::lang::tr("Forma").to_string() } else { e.trigger_name.clone() }),
        None => String::new(),
    };
    format!("{}.{start}  {name}{para} · {effect}{len}{trigger}", k + 1)
}

pub(in crate::ui) struct AnimationPane {
    effects: Vec<PaneEffect>,
    sel: usize,
    /// Shapes of the slide that can start effects: tree id and name.
    shapes: Vec<(u32, String)>,
}

impl App {
    pub(super) fn open_animation_pane(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return };
        if !e.animations_editable(i) {
            self.notify("esta diapositiva tiene animaciones que aquí no se saben cambiar");
            return;
        }
        let effects = e.animation_list(i);
        // The effect of the chosen shape, if it has one.
        let selected = v.sel.first().copied();
        let sel = selected.and_then(|id| effects.iter().position(|x| x.shape == Some(id))).unwrap_or(0);
        let fields = effects.get(sel).map(|x| vec![(DELAY, seconds(x.delay_ms)), (DURATION, seconds(x.dur_ms))]).unwrap_or_default();
        let shapes = e.shape_names(i).into_iter().take(MAX_TRIGGERS).collect();
        self.open_dialog(Box::new(AnimationPane { effects, sel, shapes }), fields, LIST);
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
    fn title(&self) -> String {
        "Panel de animación".into()
    }
    fn width(&self) -> f32 {
        600.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        if self.effects.is_empty() {
            return vec![vec![Control::Muted("Esta diapositiva no tiene animaciones. Elige una forma y usa el menú Animación.".into())]];
        }
        let options = self.effects.iter().enumerate().map(|(k, e)| label(k, e)).collect();
        let mut v = vec![vec![Control::List { id: LIST, width: 560., rows: 8, options, selected: self.sel }]];
        v.push(vec![
            Control::Button { id: UP, text: "Subir".into() },
            Control::Button { id: DOWN, text: "Bajar".into() },
            Control::Button { id: REMOVE, text: "Quitar".into() },
            Control::Button { id: PREVIEW, text: "Vista previa".into() },
        ]);
        let Some(x) = self.effects.get(self.sel) else { return v };
        let effects: Vec<String> = CHOICES.iter().map(|c| c.0.to_string()).collect();
        match x.effect.and_then(|e| choice_of(e, x.output)) {
            Some(c) => v.push(vec![Control::Label("Efecto".into()), Control::Dropdown { id: EFFECT, width: 260., options: effects, selected: c }]),
            None => v.push(vec![Control::Label("Efecto".into()), Control::Muted("Otro efecto (se conserva tal cual)".into())]),
        }
        let start = STARTS.iter().position(|s| s.1 == x.start).unwrap_or(0);
        v.push(vec![Control::Label("Inicio".into()), Control::Dropdown { id: START, width: 260., options: STARTS.iter().map(|s| s.0.to_string()).collect(), selected: start }]);
        if x.has_text && x.effect.is_some() {
            let k = BUILDS.iter().position(|b| b.1 == x.build_level.map(|l| l.min(3))).unwrap_or(0);
            v.push(vec![Control::Label("Texto".into()), Control::Dropdown { id: TEXT, width: 260., options: BUILDS.iter().map(|b| b.0.to_string()).collect(), selected: k }]);
        }
        let mut triggers = vec![crate::lang::tr("Con la secuencia de clics").to_string()];
        triggers.extend(self.shapes.iter().map(|s| trf!("Al hacer clic en {}", if s.1.is_empty() { crate::lang::tr("Forma").to_string() } else { s.1.clone() })));
        let k = x.trigger.and_then(|t| self.shapes.iter().position(|s| s.0 == t)).map_or(0, |p| p + 1);
        v.push(vec![Control::Label("Desencadenador".into()), Control::Dropdown { id: TRIGGER, width: 260., options: triggers, selected: k }]);
        if let Some(dir) = x.effect.and_then(direction_of) {
            let k = DIRECTIONS.iter().position(|d| d.1 == dir).unwrap_or(0);
            v.push(vec![Control::Label("Dirección".into()), Control::Dropdown { id: DIRECTION, width: 260., options: DIRECTIONS.iter().map(|s| s.0.to_string()).collect(), selected: k }]);
        }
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
            Act::Choose(EFFECT, c) => {
                let Some(x) = self.effects.get(k) else { return };
                let Some(&(_, mut e, output)) = CHOICES.get(c as usize) else { return };
                // Flying and wiping keep the side they had.
                if let (Some(dir), Effect::FlyIn(_) | Effect::Wipe(_)) = (x.effect.and_then(direction_of), e) {
                    e = match e {
                        Effect::FlyIn(_) => Effect::FlyIn(dir),
                        _ => Effect::Wipe(dir),
                    };
                }
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, e, output));
            }
            Act::Choose(DIRECTION, c) => {
                let Some(x) = self.effects.get(k) else { return };
                let Some(&(_, dir)) = DIRECTIONS.get(c as usize) else { return };
                let e = match x.effect {
                    Some(Effect::FlyIn(_)) => Effect::FlyIn(dir),
                    Some(Effect::Wipe(_)) => Effect::Wipe(dir),
                    _ => return,
                };
                let output = x.output;
                self.change(app, d, k, |ed, i| ed.set_animation_effect(i, k, e, output));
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
            Act::Button(UP) if k > 0 => self.change(app, d, k - 1, |ed, i| ed.move_animation(i, k, k - 1)),
            Act::Button(DOWN) if k + 1 < self.effects.len() => self.change(app, d, k + 1, |ed, i| ed.move_animation(i, k, k + 1)),
            Act::Button(REMOVE) if k < self.effects.len() => self.change(app, d, k, |ed, i| ed.delete_animation(i, k)),
            Act::Button(APPLY) => {
                if let Err(e) = self.apply_timing(app, d) {
                    d.note = Some(e);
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
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.apply_timing(app, d)
    }
}

#[cfg(test)]
mod tests;

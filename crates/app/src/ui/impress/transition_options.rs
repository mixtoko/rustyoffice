//! Transition options: kind, direction, length, sound and when it goes on, for the slide in view or for all.
use super::super::dialog::docked::narrow_rows;
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::effect_options::Sound;
use super::*;
use presentation::transition::By;

const KIND: u8 = 10;
const WAY: u8 = 11;
const LENGTH: u8 = 12;
const ALL: u8 = 13;
const ALONE: u8 = 14;
const AFTER: u8 = 15;
const CLICK: u8 = 16;
const LOOP: u8 = 17;
pub(super) const SPOKES: [(u8, &str); 5] = [(1, "1 radio"), (2, "2 radios"), (3, "3 radios"), (4, "4 radios"), (8, "8 radios")];
/// Longest transition, in seconds.
const MAX: f64 = 60.;

struct TransitionOptions {
    t: Transition,
    sound: Sound,
    /// It starts again until another one comes, now and at first.
    loops: [bool; 2],
    all: bool,
    /// Goes on by itself after some time, now and at first (in milliseconds).
    alone: bool,
    after: Option<u32>,
    /// A click goes on, now and at first.
    click: [bool; 2],
}
/// How long a new transition lasts, in milliseconds.
pub(super) fn length(k: Kind) -> u32 {
    if matches!(k, Kind::Morph(_)) { 2000 } else { 700 }
}
/// Longest time a slide stays before going on by itself, in seconds.
const STAY: f64 = 86_400.;

impl App {
    pub(super) fn open_transition_options(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let i = v.current;
        let mut t = v.transition(i);
        let sound = v.editor.as_mut().and_then(|e| e.transition_sound(i)).map(|s| s.1);
        let loops = v.editor.as_mut().is_some_and(|e| e.transition_sound_loops(i));
        if t.kind == Kind::Nothing {
            t.ms = 700;
        }
        let length = animation_pane::seconds(t.ms);
        let after = v.editor.as_mut().and_then(|e| e.advance(i));
        let click = v.editor.as_mut().map_or(true, |e| e.by_click(i));
        self.open_dialog(Box::new(TransitionOptions { t, sound: Sound::of(sound), loops: [loops; 2], all: false, alone: after.is_some(), after, click: [click; 2] }), vec![(LENGTH, length), (AFTER, animation_pane::seconds(after.unwrap_or(5000)))], KIND);
    }
}
impl Content for TransitionOptions {
    fn title(&self) -> String {
        "Transición".into()
    }
    /// All but the sound, which needs its file.
    fn brief(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut v = self.rows(d);
        let sound = v.len() - 4;
        v.remove(sound);
        v.pop();
        let mut v = narrow_rows(v);
        v.push(vec![Control::Button { id: ALL, text: "Aplicar a todas".into() }]);
        v
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let names = |v: Vec<&'static str>| v.into_iter().map(|n| crate::lang::tr(n).to_string()).collect::<Vec<_>>();
        let mut v = vec![vec![Control::Label("Efecto".into()), Control::Dropdown { id: KIND, width: 280., options: names(KINDS.iter().map(|k| k.1).collect()), selected: self.t.kind.index() }]];
        let ways = self.t.kind.directions();
        if !ways.is_empty() {
            let k = ways.iter().position(|w| w.0 == self.t.dir).unwrap_or(0);
            v.push(vec![Control::Label(crate::lang::trc("movimiento", "Dirección").into()), Control::Dropdown { id: WAY, width: 280., options: names(ways.iter().map(|w| w.1).collect()), selected: k }]);
        }
        if let Kind::Wheel(n) = self.t.kind {
            let k = SPOKES.iter().position(|s| s.0 == n).unwrap_or(3);
            v.push(vec![Control::Label("Radios".into()), Control::Dropdown { id: WAY, width: 280., options: names(SPOKES.iter().map(|w| w.1).collect()), selected: k }]);
        }
        if let Kind::Morph(by) = self.t.kind {
            v.push(vec![Control::Label("Qué se mueve".into()), Control::Dropdown { id: WAY, width: 280., options: names(By::ALL.iter().map(|b| b.2).collect()), selected: by as usize }]);
        }
        if self.t.kind != Kind::Nothing {
            v.push(vec![Control::Label("Duración (s)".into()), Control::TextField { id: LENGTH, width: 70. }]);
        }
        v.push(self.sound.row());
        if self.sound.is_some() {
            v.push(vec![Control::Checkbox { id: LOOP, text: "Repetirlo hasta el siguiente sonido".into(), on: self.loops[0] }]);
        }
        v.push(vec![Control::Checkbox { id: CLICK, text: "Pasar al hacer clic".into(), on: self.click[0] }]);
        let mut alone = vec![Control::Checkbox { id: ALONE, text: "Pasar sola a los segundos:".into(), on: self.alone }];
        if self.alone {
            alone.push(Control::TextField { id: AFTER, width: 70. });
        }
        v.push(alone);
        v.push(vec![Control::Checkbox { id: ALL, text: "Aplicar a todas".into(), on: self.all }]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(KIND, c) => {
                let Some(k) = KINDS.get(c as usize).map(|k| k.0) else { return };
                if k.index() != self.t.kind.index() {
                    // It needs more time to be followed than the others: two seconds, if nobody has said another.
                    let (now, new) = (length(self.t.kind), length(k));
                    if d.text(LENGTH) == animation_pane::seconds(now) {
                        d.set(LENGTH, &animation_pane::seconds(new));
                    }
                    self.t.kind = k;
                    let ways = k.directions();
                    if !ways.iter().any(|w| w.0 == self.t.dir) {
                        self.t.dir = ways.first().map_or(Direction::Left, |w| w.0);
                    }
                }
            }
            Act::Choose(WAY, c) => match self.t.kind {
                Kind::Morph(_) => self.t.kind = Kind::Morph(By::ALL.get(c as usize).map_or(By::Object, |b| b.0)),
                Kind::Wheel(_) => self.t.kind = Kind::Wheel(SPOKES.get(c as usize).map_or(4, |s| s.0)),
                k => self.t.dir = k.directions().get(c as usize).map_or(self.t.dir, |w| w.0),
            },
            Act::Button(ALL) => self.all = true,
            Act::Toggle(ALL) => self.all = !self.all,
            Act::Toggle(LOOP) => self.loops[0] = !self.loops[0],
            Act::Toggle(CLICK) => self.click[0] = !self.click[0],
            Act::Toggle(ALONE) => self.alone = !self.alone,
            a => self.sound.touch(app, a),
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        self.sound.receive(d, x);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let mut t = self.t;
        if t.kind != Kind::Nothing {
            t.ms = number(d.text(LENGTH)).filter(|x| (0.01..=MAX).contains(x)).map(|x| (x * 1000.).round() as u32).ok_or("la duración tiene que ser un número de segundos")?;
        }
        let after = if self.alone { Some(number(d.text(AFTER)).filter(|x| (0.0..=STAY).contains(x)).map(|x| (x * 1000.).round() as u32).ok_or("el tiempo tiene que ser un número de segundos")?) } else { None };
        let timed = after != self.after;
        let (sound, all, click, loops) = (self.sound.change(), self.all, self.click, self.loops);
        app.with_slides(|v, _| {
            let i = v.current;
            let slides = v.picked();
            // Without one there is no length to compare.
            let changed: Vec<usize> = slides.iter().copied().filter(|i| {
                let now = v.transition(*i);
                now != t && !(now.kind == Kind::Nothing && t.kind == Kind::Nothing)
            }).collect();
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                // A transition that is not known stays as it is if nothing else was chosen.
                changed.iter().try_for_each(|i| e.set_transition(*i, t))?;
                let new = sound.is_some();
                if let Some(s) = sound {
                    e.set_transition_sound(&slides, s)?;
                }
                if new || loops[0] != loops[1] {
                    e.set_transition_sound_loops(&slides, loops[0])?;
                }
                let on = if all { (0..e.num()).collect() } else { slides };
                if timed || all {
                    e.set_advance(&on, after)?;
                }
                if click[0] != click[1] || all {
                    e.set_by_click(&on, click[0])?;
                }
                if all { e.transition_to_all(i) } else { Ok(()) }
            })
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn morph_and_what_moves() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(Op::Extra(OpX::TransitionOptions)));
        b.app.dialog_action(Act::Choose(KIND, Kind::Morph(By::Object).index() as u16));
        b.paint();
        assert_eq!(b.app.dialog.as_ref().unwrap().text(LENGTH), "2");
        b.app.dialog_action(Act::Choose(WAY, 2));
        b.app.dialog_action(Act::Accept);
        let v = b.app.slides().unwrap();
        assert_eq!(v.transition(0), Transition { kind: Kind::Morph(By::Letter), dir: Direction::Left, ms: 2000 });
        // What is chosen in the menu too, and one that is written stays.
        b.app.make(Action::Impress(Op::Transition(Kind::Fade.index() as u8)));
        assert_eq!(b.app.slides().unwrap().transition(0).ms, 700);
        b.app.make(Action::Impress(Op::Transition(Kind::Morph(By::Object).index() as u8)));
        assert_eq!(b.app.slides().unwrap().transition(0).ms, 2000);
        b.app.make(Action::Impress(Op::Extra(OpX::TransitionOptions)));
        b.app.dialog.as_mut().unwrap().set(LENGTH, "3");
        b.app.dialog_action(Act::Choose(KIND, Kind::Push.index() as u16));
        b.app.dialog_action(Act::Accept);
        assert_eq!(b.app.slides().unwrap().transition(0).ms, 3000);
    }
    #[test]
    fn kind_direction_length_and_all() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.slides().unwrap().editor.as_mut().unwrap().new_slide(Some(0), 1).unwrap();
        b.paint();
        b.app.slides().unwrap().go_to(0).unwrap();
        b.app.make(Action::Impress(Op::Extra(OpX::TransitionOptions)));
        let k = Kind::Split.index() as u16;
        b.app.dialog_action(Act::Choose(KIND, k));
        b.app.dialog_action(Act::Choose(WAY, 2));
        b.paint();
        b.app.dialog.as_mut().unwrap().set(LENGTH, "mucho");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.as_ref().unwrap().note.is_some());
        b.app.dialog.as_mut().unwrap().set(LENGTH, "1,25");
        b.app.dialog_action(Act::Toggle(ALL));
        b.app.dialog_action(Act::Toggle(ALONE));
        b.app.dialog_action(Act::Toggle(CLICK));
        b.app.dialog.as_mut().unwrap().set(AFTER, "-1");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_some());
        b.app.dialog.as_mut().unwrap().set(AFTER, "2,5");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let want = Transition { kind: Kind::Split, dir: Kind::Split.directions()[2].0, ms: 1250 };
        let v = b.app.slides().unwrap();
        assert_eq!((v.transition(0), v.transition(1)), (want, want));
        assert_eq!([0, 1].map(|i| v.editor.as_mut().unwrap().advance(i)), [Some(2500); 2]);
        assert_eq!([0, 1].map(|i| v.editor.as_mut().unwrap().by_click(i)), [false; 2]);
        // Everything is one step to undo.
        b.app.make(Action::Undo);
        let v = b.app.slides().unwrap();
        assert_eq!((v.transition(0).kind, v.transition(1).kind), (Kind::Nothing, Kind::Nothing));
        assert_eq!(v.editor.as_mut().unwrap().advance(1), None);
    }
}

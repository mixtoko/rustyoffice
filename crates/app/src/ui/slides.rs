//! Full-screen slideshow. Transitions blend two already drawn images; a click's effects are played
//! by `play`, which moves images of the shapes over the slide without them. The slide as shown is kept, so menus, the
//! laser pointer and the typed slide number repaint without drawing it again.
use super::console::Console;
use super::impress::{Map, Op, SlidesView};
use super::*;
use presentation::anim::play::Timeline;
use presentation::edit::Editor;
use presentation::animation::{self, Animation, Steps};
use presentation::transition::{Direction, Kind, Transition};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[path = "show_effects.rs"]
mod effects;
#[path = "show_play.rs"]
mod play;
#[path = "show_glance.rs"]
pub(super) mod glance;
#[path = "show_sound.rs"]
pub(crate) mod sound;
#[path = "show_media.rs"]
mod media;
#[path = "show_film.rs"]
pub(super) mod film;
#[path = "show_triggers.rs"]
mod triggers;
#[path = "show_extra.rs"]
mod extra;
#[path = "show_record.rs"]
mod record;
#[path = "show_ink.rs"]
pub(super) mod ink;
#[path = "show_window.rs"]
mod window;
#[path = "show_export.rs"]
pub(super) mod export;
#[path = "show_reels.rs"]
mod reels;
#[path = "show_ask.rs"]
mod ask;
#[path = "transitions.rs"]
mod transitions;
#[path = "show_morph.rs"]
mod morph;
#[path = "show_zoom.rs"]
mod zoom;
#[cfg(test)]
pub(super) use transitions::frame;
#[cfg(test)]
#[path = "show_bench.rs"]
mod bench;
#[cfg(test)]
#[path = "show_chain_tests.rs"]
mod chain_tests;

/// The pointer hides after this long without moving.
pub(super) const CURSOR_IDLE: Duration = Duration::from_secs(3);
/// Right-click menu of the show, in logical pixels.
pub(super) const MENU_ROW_H: f32 = 30.;
const MENU_WIDTH: f32 = 270.;
/// Slides listed at once by "Go to slide".
const MAX_LIST: usize = 24;
pub(super) const LASER: u32 = 0xFF2020;

/// What the show can be asked to do, from its menu, keys or the presenter console.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum ShowCmd {
    Next,
    Previous,
    /// Position in the show order.
    GoTo(u32),
    Black,
    Blank,
    Laser,
    Console,
    /// From the window to the whole screen, or back.
    Place,
    /// Swap the screens of the show and the console.
    Change,
    Finish,
    Pause,
    Restart,
    /// Notes text size, up or down.
    Char(i8),
    /// Opens the list of slides in the menu.
    GoToMenu,
    /// Opens the pen's list in the menu.
    PenMenu,
    Pen(ink::PenCmd),
}

pub(super) struct ShowMenu {
    x: f32,
    y: f32,
    /// The list open beside it.
    sub: Option<Sub>,
}
#[derive(Clone, Copy, PartialEq)]
enum Sub {
    Slides,
    Pen,
}

/// Running slide show.
pub(super) struct SlideShow {
    tab: u64,
    /// The ones that are shown, without the hidden ones.
    pub(super) order: Vec<usize>,
    pub(super) i: usize,
    /// Click steps already shown on the current slide.
    pub(super) click: usize,
    /// Animations of the last slide that had them, with each shape's order range and box.
    anim: Option<Anim>,
    step: Option<Step>,
    /// Black or white screen hiding the slide (B and W).
    pub(super) screen: Option<u32>,
    /// Slide number typed before Enter.
    pub(super) number: String,
    pub(super) menu: Option<ShowMenu>,
    mouse: (f32, f32),
    pub(super) moved_at: Instant,
    pub(super) laser: bool,
    /// The laser pointer while Ctrl and the button are held.
    held: bool,
    /// The slide as last shown: (slide, clicks, version, width, height).
    frame: Option<((usize, usize, u64, usize, usize), Seen)>,
    pub(super) console: Console,
    /// The show has its own window on another screen; the main window shows the console.
    pub(super) separate: bool,
    /// Logical size of the show screen, for the menu.
    pub(super) size: (f32, f32),
    /// Since when the current step is shown, and after how long it goes on by itself.
    pub(super) arrival: Option<((usize, usize), Instant, Option<Duration>)>,
    change: bool,
    /// The first effects of this slide already started by themselves, or do not have to.
    auto_hecho: bool,
    /// Preview, settings and rehearsal of the show.
    pub(super) extra: extra::ShowExtra,
    /// Trigger clicks played: (slide, trigger shape, click position where they were played).
    fired: Vec<(usize, u32, usize)>,
    sound: sound::Player,
    media: media::Media,
    films: film::Films,
    /// The last one: what plays them stops before.
    clips: crate::ui::impress::clip_files::Clips,
}
/// A slide drawn, without anything of it moving but its videos.
enum Seen {
    Map(Map),
    Films(Box<play::Scene>),
}
impl Seen {
    /// The videos it was drawn for.
    fn films(&self) -> &[u32] {
        match self {
            Seen::Map(_) => &[],
            Seen::Films(s) => &s.films,
        }
    }
}
/// A shape, or one paragraph of its text.
type Part = (u32, Option<u32>);
struct Anim {
    k: usize,
    page: Page,
    ranges: HashMap<Part, ((usize, usize), [f32; 4])>,
    /// Animated shapes that are inside a group: the closest one that is in `ranges`.
    within: HashMap<u32, u32>,
    /// The slide's clicks, then the trigger clicks not yet played.
    steps: Steps,
    /// The trigger shape of each of the last clicks of `steps`.
    trig: Vec<u32>,
    /// Every trigger shape, also those with all their clicks played.
    triggers: HashSet<u32>,
    /// How many played trigger clicks it was built with.
    fired: usize,
    /// What each effect does over time, by its place in the slide.
    timelines: HashMap<u32, Arc<Timeline>>,
    /// Clips that are not seen in the show.
    hidden: HashSet<u32>,
    /// Those, and the ones that are seen only because they play now.
    hideable: HashSet<u32>,
}
impl Anim {
    /// What moves on slide `k`, or what may be hidden there; `None` if nothing does. `clips` are its
    /// sounds and videos, and `films` those that play.
    fn of(e: &mut Editor, k: usize, clips: &[u32], fired: &[(u32, usize)], films: Option<&film::Films>, f: &mut Fonts) -> Option<Anim> {
        let filmed = films.is_some_and(|f| !f.on(k).is_empty());
        Anim::made(e, k, clips, fired, films, filmed, f)
    }
    /// The same, `always` if it is wanted with nothing that moves.
    fn made(e: &mut Editor, k: usize, clips: &[u32], fired: &[(u32, usize)], films: Option<&film::Films>, always: bool, f: &mut Fonts) -> Option<Anim> {
        let mut steps = e.effects(k);
        let triggers = e.triggers(k);
        let hideable = media::hidden(e, clips, k, &triggers);
        if steps.is_empty() && triggers.is_empty() && hideable.is_empty() && !always {
            return None;
        }
        let (page, shapes) = e.draw_every(k, f).ok()?;
        // Of the shapes inside groups, only those that do something, and the clips, that may play.
        let acts: HashSet<u32> = clips.iter().copied().chain(steps.iter().flatten().map(|a| a.id).chain(triggers.iter().flat_map(|(t, v)| v.iter().flatten().map(|a| a.id).chain([*t])))).collect();
        let parents: HashMap<u32, u32> = shapes.iter().filter_map(|f| Some((f.id, f.within?))).collect();
        let shapes: Vec<_> = shapes.into_iter().filter(|f| f.within.is_none() || acts.contains(&f.id)).collect();
        let kept: HashSet<u32> = shapes.iter().map(|f| f.id).collect();
        let within = shapes.iter().filter(|f| f.within.is_some()).filter_map(|f| Some((f.id, std::iter::successors(f.within, |g| parents.get(g).copied()).find(|g| kept.contains(g))?))).collect();
        let mut ranges: HashMap<Part, ((usize, usize), [f32; 4])> = shapes.iter().map(|f| ((f.id, None), (f.commands, f.bbox))).collect();
        ranges.extend(shapes.iter().flat_map(|f| f.paragraphs.iter().map(|p| ((f.id, Some(p.0)), (p.1, p.2)))));
        let mut trig = vec![];
        for (t, clicks) in triggers {
            trig.extend(std::iter::repeat_n(t, clicks.len()));
            steps.extend(clicks);
        }
        let timelines = e.timelines(k, f).into_iter().map(|(n, t)| (n, Arc::new(t))).collect();
        let hidden = hideable.iter().copied().filter(|c| !films.is_some_and(|f| f.unhides(k, *c))).collect();
        let mut a = Anim { k, page, ranges, within, steps, trig, triggers: HashSet::new(), fired: fired.len(), timelines, hidden, hideable };
        triggers::replay(&mut a, fired);
        Some(a)
    }
}
/// Something in progress.
struct Step {
    a: (usize, usize),
    run: Run,
}
enum Run {
    /// From (slide, clicks shown; `None` is black) to the step's slide. Both images and the start
    /// time are made on the first paint. With `morph`, that is what is drawn, and they are empty; with
    /// `spot`, the new one grows from there (or the old one goes into it).
    Transition { de: Option<(usize, usize)>, t: Transition, maps: Option<(Map, Map, Instant)>, morph: Option<Box<presentation::morph::Morph>>, spot: Option<zoom::Spot> },
    /// The effects of a click, and its scene, made on the first paint.
    Effects { plays: Vec<play::Playing>, scene: Option<Box<play::Scene>> },
}

impl SlideShow {
    /// The slide in view is another one, or the same from its beginning. What starts by itself does so, unless
    /// one goes `back` to it, that could not leave it then.
    fn arrive(&mut self, back: bool) {
        (self.arrival, self.auto_hecho, self.frame, self.extra.began) = (None, back, None, None);
        self.media.leave();
    }
    /// Something has to end before the show can go on by itself. An effect that lasts until the
    /// slide ends does not count.
    pub(super) fn busy(&self) -> bool {
        match self.step.as_ref().map(|s| &s.run) {
            None => false,
            Some(Run::Effects { scene: Some(s), .. }) => !(s.endless && s.settled()),
            Some(_) => true,
        }
    }
    /// The show waits for an answer: its menu or a question is open.
    pub(super) fn pointing(&self) -> bool {
        self.laser || self.held
    }
    pub(super) fn asks(&self) -> bool {
        self.menu.is_some() || self.extra.question.is_some()
    }
    /// Sounds playing and where the pointer is, for the tests of the console.
    #[cfg(test)]
    pub(super) fn now(&self) -> (usize, (f32, f32)) {
        (self.sound.voices.len(), self.mouse)
    }
    /// The slide in view has videos playing in it.
    fn filmed(&self) -> bool {
        self.order.get(self.i).is_some_and(|k| !self.films.on(*k).is_empty())
    }
    pub(super) fn at_end(&self) -> bool {
        self.i >= self.order.len()
    }
    pub(super) fn tab_id(&self) -> u64 {
        self.tab
    }
    /// The presenter console is drawn in the main window.
    pub(super) fn with_console(&self) -> bool {
        self.separate || self.console.visible
    }
}

impl App {
    pub(super) fn is_presentation(&self) -> bool {
        matches!(self.view(), Some(View::Slides(_)))
    }
    /// In presentations the notes always go below, in their own panel.
    pub(super) fn current_notes(&self) -> Option<&str> {
        None
    }
    pub(super) fn paint_notes(&mut self, _o: &mut [Command], _t: &Theme) {}
    /// There is a transition halfway in this window, or an effect in its slide: painting has to go on.
    pub(super) fn animating(&self) -> bool {
        self.glance.is_some() || self.show.as_ref().is_some_and(|p| p.step.is_some() && p.screen.is_none() && !p.with_console())
    }
    /// The same, for the show's own window on another screen.
    pub(super) fn separate_animating(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.step.is_some() && p.screen.is_none() && p.separate)
    }
    /// Starts from the first one or from the one in view.
    pub(super) fn present(&mut self, from_here: bool) -> Option<WindowCommand> {
        self.keep_recorded();
        // Animations need the slide trees; without them the show still runs.
        if self.is_presentation() {
            let _ = self.load_slides();
        }
        let p = self.tabs.get_mut(self.current)?;
        let (id, is_loading) = (p.id, p.is_loading);
        let View::Slides(v) = &mut p.view else { return None };
        if let Err(e) = v.leave_notes() {
            p.note = Some(e);
        }
        v.exit_master();
        v.leave_text();
        // From a hidden slide, that one is shown.
        let order: Vec<usize> = (0..v.num()).filter(|i| !v.hidden(*i) || from_here && *i == v.current).collect();
        if order.is_empty() || is_loading {
            return None;
        }
        let i = if from_here { order.iter().position(|i| *i >= v.current).unwrap_or(0) } else { 0 };
        (self.menu, self.target, self.help) = (None, None, None);
        // It takes the whole screen its own way.
        self.shared.full = false;
        self.show = Some(SlideShow {
            tab: id,
            order,
            i,
            click: 0,
            anim: None,
            step: None,
            screen: None,
            number: String::new(),
            menu: None,
            mouse: (-1., -1.),
            moved_at: Instant::now(),
            laser: false,
            held: false,
            frame: None,
            console: Console::fresh(),
            separate: false,
            size: (0., 0.),
            arrival: None,
            change: false,
            auto_hecho: false,
            extra: Default::default(),
            fired: vec![],
            sound: Default::default(),
            media: Default::default(),
            films: Default::default(),
            clips: Default::default(),
        });
        self.setup_show(from_here);
        if let Some(k) = self.show.as_ref().and_then(|p| p.order.get(p.i).copied()) {
            self.transition_sound(k);
        }
        Some(self.show_place())
    }
    pub(super) fn end_show(&mut self) -> Option<WindowCommand> {
        let mut p = self.show.take()?;
        self.finish_rehearsal(&p);
        self.finish_recording(&mut p);
        let strokes = p.extra.ink.take();
        let i = *p.order.get(p.i.min(p.order.len() - 1))?;
        if let Some(View::Slides(v)) = self.tabs.iter_mut().find(|x| x.id == p.tab).map(|p| &mut p.view) {
            let _ = v.go_to(i);
        }
        if let Some(t) = self.tabs.iter_mut().find(|x| x.id == p.tab) {
            t.leave_editing();
        }
        self.ask_to_keep_ink(p.tab, strokes);
        Some(WindowCommand::Fullscreen(false))
    }
    /// The program ends in the middle of a show: what it took out of its document goes with it.
    pub fn forget_show(&mut self) {
        self.keep_recorded();
        self.show = None;
    }
    pub(super) fn show_view(&mut self) -> Option<&mut SlidesView> {
        let id = self.show.as_ref()?.tab;
        match &mut self.tabs.iter_mut().find(|x| x.id == id)?.view {
            View::Slides(v) => Some(v),
            _ => None,
        }
    }
    /// Number of click steps of slide `k`, reading its animations if needed.
    pub(super) fn show_steps(&mut self, k: usize) -> usize {
        let fired: Vec<(u32, usize)> = self.show.as_ref().map(|p| p.fired.iter().filter(|f| f.0 == k).map(|f| (f.1, f.2)).collect()).unwrap_or_default();
        if let Some(a) = self.show.as_ref().and_then(|p| p.anim.as_ref()).filter(|a| a.k == k && a.fired == fired.len()) {
            return a.main();
        }
        let Some(id) = self.show.as_ref().map(|p| p.tab) else { return 0 };
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.iter_mut().find(|x| x.id == id).map(|p| &mut p.view) else { return 0 };
        let clips: Vec<u32> = v.clips(k).iter().map(|c| c.shape).collect();
        let Some(e) = v.editor.as_mut() else { return 0 };
        let Some(a) = Anim::of(e, k, &clips, &fired, self.show.as_ref().map(|p| &p.films), f) else { return 0 };
        let n = a.main();
        if let Some(p) = self.show.as_mut() {
            p.anim = Some(a);
        }
        n
    }
    pub(super) fn move_show(&mut self, d: i32) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
        // What is being recorded only goes on.
        if d < 0 && p.extra.recording.as_ref().is_some_and(|r| r.runs()) {
            return None;
        }
        p.menu = None;
        p.number.clear();
        // A black or white screen goes away first, on the same slide.
        if p.screen.take().is_some() {
            return None;
        }
        let (i, click) = (p.i, p.click);
        let current = p.order.get(i).copied();
        if let Some(k) = current {
            let n = self.show_steps(k);
            if d > 0 && click < n {
                self.record_click(k, click);
            }
            let p = self.show.as_mut()?;
            if d > 0 && click < n {
                // Next effect on the same slide.
                p.play_click(k);
                return None;
            }
            if d < 0 && click > 0 {
                (p.click, p.step) = (click - 1, None);
                // A trigger's click goes back to waiting for its shape.
                if let Some(j) = p.fired.iter().rposition(|f| f.0 == k && f.2 + 1 == click) {
                    p.fired.remove(j);
                    // Another click may be the next one.
                    p.frame = None;
                }
                return None;
            }
        }
        if d < 0 && i == 0 || d > 0 && self.zoom_back() {
            return None;
        }
        let p = self.show.as_ref()?;
        let mut n = i as i64 + d as i64;
        // Looping: after the last slide comes the first again.
        // Or a black screen before it, if there is a pause.
        let end = p.order.len() as i64 + !p.extra.pause.is_zero() as i64;
        if d > 0 && p.extra.looping && n >= end {
            n = 0;
        }
        // After the last one there is a black screen, and then the show exits.
        if n > p.order.len() as i64 {
            return self.end_show();
        }
        let a = n.max(0) as usize;
        // Only when moving forward, as in PowerPoint.
        let t = match p.order.get(a).copied() {
            Some(k) if d > 0 && i < p.order.len() => self.show_view().map(|v| v.transition(k)),
            _ => None,
        };
        // Going back shows the previous slide complete.
        let click_target = match self.show.as_ref()?.order.get(a).copied() {
            Some(k) if d < 0 => self.show_steps(k),
            _ => 0,
        };
        let p = self.show.as_mut()?;
        let de = current.map(|k| (k, click));
        // A slide comes in with its triggers not played.
        if let Some(&k) = p.order.get(a).filter(|_| d > 0) {
            p.fired.retain(|f| f.0 != k);
        }
        if a != i {
            p.extra.last = current;
        }
        (p.i, p.click) = (a, click_target);
        p.arrive(d < 0);
        p.step = match p.order.get(a) {
            Some(&k) => t.filter(|t| t.kind != Kind::Nothing && t.ms > 0).map(|t| {
                let seed = p.moved_at.elapsed().subsec_micros() as usize + a;
                Step { a: (k, 0), run: Run::Transition { de, t: transitions::chosen(t, seed), maps: None, morph: None, spot: None } }
            }),
            None => None,
        };
        if d > 0 {
            if let Some(k) = p.order.get(a).copied() {
                self.transition_sound(k);
            }
        }
        None
    }
    /// Jumps to a position of the show, with the slide's animations not yet shown.
    pub(super) fn go_to_show_slide(&mut self, n: usize) {
        let Some(p) = self.show.as_mut() else { return };
        let n = n.min(p.order.len().saturating_sub(1));
        if let Some(k) = p.order.get(p.i).filter(|_| n != p.i) {
            p.extra.last = Some(*k);
        }
        (p.i, p.click, p.step, p.screen, p.menu) = (n, 0, None, None, None);
        p.arrive(false);
        p.fired.clear();
        p.number.clear();
    }
    /// Slide `k` by its number as typed (1 is the first): a hidden one is shown anyway.
    fn go_to_number(&mut self) {
        let Some(p) = self.show.as_mut() else { return };
        let n = std::mem::take(&mut p.number).parse::<usize>().unwrap_or(0);
        if n == 0 {
            return;
        }
        self.go_to_slide_shown(n - 1);
    }
    /// Slide `k` of the presentation in the show, also if it is hidden.
    pub(super) fn go_to_slide_shown(&mut self, k: usize) {
        let total = self.show_view().map_or(0, |v| v.num());
        if k >= total {
            return;
        }
        let Some(p) = self.show.as_mut() else { return };
        let pos = match p.order.iter().position(|x| *x == k) {
            Some(pos) => pos,
            None => {
                let pos = p.order.iter().position(|x| *x > k).unwrap_or(p.order.len());
                p.order.insert(pos, k);
                p.i += (pos <= p.i) as usize;
                pos
            }
        };
        self.go_to_show_slide(pos);
    }
    pub(super) fn show_cmd(&mut self, m: ShowCmd) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
        if !matches!(m, ShowCmd::GoToMenu | ShowCmd::PenMenu) {
            p.menu = None;
        }
        match m {
            ShowCmd::Next => return self.move_show(1),
            ShowCmd::Previous => return self.move_show(-1),
            ShowCmd::GoTo(n) => self.go_to_show_slide(n as usize),
            // They would not be seen again when it is played, and the console has no bar.
            ShowCmd::Black | ShowCmd::Blank | ShowCmd::Console if p.extra.recording.is_some() => {}
            ShowCmd::Black | ShowCmd::Blank => {
                let c = if m == ShowCmd::Black { 0 } else { 0xFFFFFF };
                p.screen = if p.screen == Some(c) { None } else { Some(c) };
            }
            ShowCmd::Laser => {
                p.laser = !p.laser;
                p.extra.ink.tool = None;
            }
            ShowCmd::Pen(c) => self.pen_cmd(c),
            ShowCmd::Console => {
                if !p.separate {
                    p.console.visible = !p.console.visible;
                }
            }
            ShowCmd::Place => return self.swap_show_place(),
            ShowCmd::Change => p.change = true,
            ShowCmd::Finish => return self.end_show(),
            ShowCmd::Pause => p.console.pause(),
            ShowCmd::Restart => p.console.reset(),
            ShowCmd::Char(d) => p.console.letter(d),
            ShowCmd::GoToMenu | ShowCmd::PenMenu => {
                let sub = Some(if m == ShowCmd::PenMenu { Sub::Pen } else { Sub::Slides });
                if let Some(x) = &mut p.menu {
                    x.sub = if x.sub == sub { None } else { sub };
                }
            }
        }
        None
    }
    pub(super) fn show_key(&mut self, k: Key, m: Mods) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
        if p.extra.question.is_some() {
            return match k {
                Key::Enter => self.answer_question(true),
                Key::Esc => self.answer_question(false),
                _ => None,
            };
        }
        if p.extra.kiosk.is_some() {
            p.extra.used = Some(Instant::now());
            return if k == Key::Esc { self.end_show() } else { None };
        }
        if !m.ctrl && !m.alt && p.extra.recording.is_some() {
            if let Some(o) = self.record_key(k) {
                return o;
            }
        }
        if m.alt && self.film_key(k) {
            return None;
        }
        let p = self.show.as_mut()?;
        if m.ctrl {
            use ink::{PenCmd, Tool};
            match k {
                Key::Char('p') => self.pen_cmd(PenCmd::Tool(Tool::Pen)),
                Key::Char('i') => self.pen_cmd(PenCmd::Tool(Tool::Marker)),
                Key::Char('e') => self.pen_cmd(PenCmd::Tool(Tool::Eraser)),
                Key::Char('z') => self.pen_cmd(PenCmd::Undo),
                // As in PowerPoint: the laser pointer, and the arrow again.
                Key::Char('l') => return self.show_cmd(ShowCmd::Laser),
                Key::Char('a') => {
                    p.laser = false;
                    p.extra.ink.tool = None;
                }
                _ => {}
            }
            return None;
        }
        match k {
            Key::Esc if p.menu.is_some() => p.menu = None,
            Key::Esc if !p.number.is_empty() => p.number.clear(),
            Key::Esc if p.extra.ink.tool.is_some() => p.extra.ink.tool = None,
            Key::Char('e') => self.pen_cmd(ink::PenCmd::Clear),
            Key::Esc | Key::F5 => return self.end_show(),
            Key::Char(c) if c.is_ascii_digit() => {
                if p.number.len() < 5 {
                    p.number.push(c);
                }
            }
            Key::Enter if !p.number.is_empty() => self.go_to_number(),
            Key::Backspace if !p.number.is_empty() => {
                p.number.pop();
            }
            Key::Char('b' | '.') => return self.show_cmd(ShowCmd::Black),
            Key::Char('w' | ',') => return self.show_cmd(ShowCmd::Blank),
            Key::Char('l') => return self.show_cmd(ShowCmd::Laser),
            Key::Char('c') => return self.show_cmd(ShowCmd::Console),
            Key::F11 => return self.show_cmd(ShowCmd::Place),
            Key::Right | Key::Down | Key::PageDown | Key::Enter | Key::Char(' ' | 'n') => return self.move_show(1),
            Key::Left | Key::Up | Key::PageUp | Key::Backspace | Key::Char('p') => return self.move_show(-1),
            Key::Home => self.go_to_show_slide(0),
            Key::End => {
                let n = p.order.len().saturating_sub(1);
                self.go_to_show_slide(n);
            }
            _ => {}
        }
        None
    }
    /// A click on the show: the menu, or the next step.
    pub(super) fn show_click(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
        p.mouse = (x, y);
        p.extra.used = Some(Instant::now());
        if p.extra.question.is_some() {
            return self.question_click(x, y);
        }
        if p.menu.is_some() {
            let m = self.show_menu_option(x, y);
            if let Some(p) = self.show.as_mut() {
                if !matches!(m, Some(ShowCmd::GoToMenu | ShowCmd::PenMenu)) {
                    p.menu = None;
                }
            }
            return m.and_then(|m| self.show_cmd(m));
        }
        if let Some(o) = self.record_press(x, y) {
            return o;
        }
        if self.ink_press(x, y, false) {
            return None;
        }
        if self.film_press(x, y) {
            return None;
        }
        if let Some(o) = self.media_click(x, y) {
            return o;
        }
        if self.trigger_click(x, y) {
            return None;
        }
        if let Some(r) = self.link_click(x, y) {
            return r;
        }
        if self.show.as_ref().is_some_and(|p| p.extra.kiosk.is_some() || p.extra.no_click) {
            return None;
        }
        // One that a click does not leave still has the effects that wait for one, and so does the screen in black.
        let here = self.show.as_ref().filter(|p| p.screen.is_none()).and_then(|p| Some((*p.order.get(p.i)?, p.click)));
        if let Some((k, click)) = here {
            let stays = self.show_view().and_then(|v| v.editor.as_mut()).is_some_and(|e| !e.by_click(k));
            if stays && click >= self.show_steps(k) {
                return None;
            }
        }
        self.move_show(1)
    }
    pub(super) fn show_right_click(&mut self, x: f32, y: f32) {
        if let Some(p) = self.show.as_mut() {
            p.mouse = (x, y);
            p.moved_at = Instant::now();
            if p.extra.question.is_none() && p.extra.kiosk.is_none() {
                p.menu = Some(ShowMenu { x, y, sub: None });
            }
        }
    }
    /// The pointer moved over the show. Whether to repaint.
    pub(super) fn show_mouse_move(&mut self, x: f32, y: f32) -> bool {
        let drawn = self.ink_move(x, y) | self.film_move(Some((x, y)), false).0;
        let Some(p) = self.show.as_mut() else { return false };
        let still = p.moved_at.elapsed() >= CURSOR_IDLE;
        p.mouse = (x, y);
        p.moved_at = Instant::now();
        p.extra.used = Some(p.moved_at);
        drawn || p.pointing() || p.menu.is_some() || p.extra.question.is_some() || still
    }
    pub(super) fn show_wheel(&mut self, dy: f64) {
        if dy == 0. || self.show.as_ref().is_some_and(|p| p.extra.kiosk.is_some()) {
            return;
        }
        // The wheel does not exit.
        let end = self.show.as_ref().is_some_and(|p| p.at_end());
        if dy < 0. || !end {
            let n = self.wheel.turn(("show", 0), dy);
            if n != 0 {
                self.move_show(n);
            }
        }
    }
    /// The pointer should be hidden over the show.
    pub(super) fn show_cursor_hidden(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.menu.is_none() && p.extra.question.is_none() && p.extra.ink.tool.is_none() && (p.pointing() || p.extra.hides_pointer(p.moved_at.elapsed() >= CURSOR_IDLE)) && (p.separate || !p.console.visible))
    }
    /// When something has to change by itself: the console clock or hiding the pointer.
    pub(super) fn show_next_tick(&self) -> Option<Instant> {
        let p = self.show.as_ref()?;
        let now = Instant::now();
        let clock = p.with_console().then(|| p.console.next_tick(now));
        let cursor = (p.extra.pointer == Default::default() && !self.show_cursor_hidden() && p.menu.is_none() && p.extra.question.is_none() && p.extra.ink.tool.is_none() && (p.separate || !p.console.visible)).then(|| p.moved_at + CURSOR_IDLE);
        let clip = p.media.next().into_iter().chain(p.sound.next()).chain(p.films.next()).min();
        let only = p.arrival.and_then(|(_, t, d)| Some(t + d?));
        [clock, cursor, only, clip, p.extra.next_tick(), p.abandoned_at()].into_iter().flatten().min()
    }
    /// The screens are to be swapped; asks once.
    pub(super) fn take_show_change(&mut self) -> bool {
        self.show.as_mut().is_some_and(|p| std::mem::take(&mut p.change))
    }
    /// Slide `k` with `click` steps shown: shapes not in sight are left out.
    pub(super) fn show_page(&mut self, k: usize, click: usize) -> Option<Arc<Page>> {
        // Shapes still to come must not show before the first click.
        self.show_steps(k);
        let animated = self.show.as_ref().and_then(|p| p.anim.as_ref()).is_some_and(|a| a.k == k);
        if animated {
            let a = self.show.as_ref()?.anim.as_ref()?;
            return Some(Arc::new(a.page_with(click)));
        }
        let id = self.show.as_ref()?.tab;
        let f = &mut self.fonts;
        let View::Slides(v) = &mut self.tabs.iter_mut().find(|x| x.id == id)?.view else { return None };
        v.page(k, f)
    }
    /// A slide of the show drawn full screen.
    fn show_bitmap(&mut self, k: usize, click: usize, w: usize, h: usize) -> Option<Map> {
        let mut m = self.clean_bitmap(k, click, w, h)?;
        self.ink_on_map(k, &mut m);
        Some(m)
    }
    /// The slide as it is shown: an image, or a scene if it has videos playing.
    fn slide_seen(&mut self, k: usize, click: usize, w: usize, h: usize) -> Option<Seen> {
        let on = self.films_on(k);
        if on.is_empty() {
            return self.show_bitmap(k, click, w, h).map(Seen::Map);
        }
        self.show_steps(k);
        let a = self.show.as_ref()?.anim.as_ref().filter(|a| a.k == k)?;
        Some(Seen::Films(Box::new(play::Scene::build(a, click, vec![], on, w, h, &mut self.painter))))
    }
    fn films_on(&self, k: usize) -> Vec<u32> {
        self.show.as_ref().map_or(vec![], |p| p.films.on(k))
    }
    fn clean_bitmap(&mut self, k: usize, click: usize, w: usize, h: usize) -> Option<Map> {
        self.show_steps(k);
        if let Some((a, films)) = self.show.as_ref().and_then(|p| Some((p.anim.as_ref().filter(|a| a.k == k)?, &p.films))) {
            return Some(play::still(a, click, films, w, h, &mut self.painter));
        }
        let g = self.show_page(k, click)?;
        Some(Map::from_page(&g, w, h, 0, &mut self.painter))
    }
    /// Paints the main window during the show: the slide, or the presenter console. False if it cannot.
    pub(super) fn paint_show(&mut self, l: &mut Canvas, w: usize, h: usize, e: f32) -> bool {
        if self.show_view().is_none() {
            return false;
        }
        if self.show.as_ref().is_some_and(|p| p.with_console()) {
            self.auto_advance();
            return self.paint_console(l, w, h, e);
        }
        self.paint_show_slide(l, w, h, e)
    }
    /// Slides with a timing go on by themselves: after it, the next step (effect or slide).
    fn auto_advance(&mut self) {
        self.rehearsal_tick();
        self.recording_tick();
        self.media_tick();
        let Some(p) = self.show.as_ref() else { return };
        let (pos, k) = ((p.i, p.click), p.order.get(p.i).copied());
        // The first effects of a slide can start by themselves when it comes in (once).
        if let Some(k) = k.filter(|_| pos.1 == 0 && !p.busy() && !p.auto_hecho) {
            self.show_steps(k);
            let p = self.show.as_mut().expect("show");
            (p.auto_hecho, p.extra.began) = (true, Some(Instant::now()));
            if p.anim.as_ref().filter(|a| a.k == k).and_then(|a| a.steps.first()?.first()).is_some_and(|x| x.start != animation::Start::Click) {
                self.move_show(1);
                return;
            }
        }
        let Some(p) = self.show.as_ref() else { return };
        if p.arrival.is_none_or(|l| l.0 != pos) {
            let pause = Some(p.extra.pause).filter(|d| k.is_none() && p.extra.looping && !d.is_zero());
            let d = match p.extra.wait() {
                _ if pause.is_some() => pause,
                Some(d) => d,
                None => k.and_then(|k| self.recorded_wait(k, pos.1)),
            };
            if let Some(p) = self.show.as_mut() {
                p.arrival = Some((pos, Instant::now(), d));
                p.extra.began.get_or_insert_with(Instant::now);
            }
            return;
        }
        if p.abandoned_at().is_some_and(|t| t <= Instant::now()) {
            self.go_to_show_slide(0);
            return;
        }
        // Neither in the middle of a video that began by itself.
        let still = !p.busy() && p.screen.is_none() && p.menu.is_none() && !k.is_some_and(|k| p.films.waits(k));
        if still && p.arrival.is_some_and(|(_, t, d)| d.is_some_and(|d| t.elapsed() >= d)) {
            if self.preview_over() {
                return;
            }
            self.move_show(1);
        }
    }
    /// Paints the show itself.
    pub(super) fn paint_show_slide(&mut self, l: &mut Canvas, w: usize, h: usize, e: f32) -> bool {
        if self.show_view().is_none() {
            return false;
        }
        self.auto_advance();
        let Some(p) = self.show.as_mut() else { return false };
        p.size = (w as f32 / e, h as f32 / e);
        p.films.scale = e;
        let (current, click, seen) = (p.order.get(p.i).copied(), p.click, p.screen.is_none());
        // Images are prepared once and then only blended or moved. A black or white screen hides
        // what is moving too.
        if seen && self.prepare_step(w, h) {
            if !self.show_frame(l) {
                self.show_overlay(l, e);
                return true;
            }
            if let Some(p) = self.show.as_mut() {
                p.step = None;
            }
        }
        let (wf, hf) = (w as f32, h as f32);
        let screen = self.show.as_ref().and_then(|p| p.screen);
        match (screen, current) {
            (Some(c), _) => l.rect(0., 0., wf, hf, c),
            (None, Some(k)) => {
                let show = self.show_view().map_or(0, |v| v.show(k));
                let key = (k, click, show, w, h);
                let films = self.films_on(k);
                let done = self.show.as_ref().and_then(|p| p.frame.as_ref()).is_some_and(|c| c.0 == key && c.1.films() == films);
                if !done {
                    // The file has changed and is now shorter.
                    let Some(m) = self.slide_seen(k, click, w, h) else { return false };
                    if let Some(p) = self.show.as_mut() {
                        if let Seen::Films(s) = &m {
                            s.wishes.iter().for_each(|x| p.films.want(k, x.0, x.1));
                        }
                        p.frame = Some((key, m));
                    }
                }
                if let Some((films, Some((_, m)))) = self.show.as_mut().map(|p| (&p.films, &mut p.frame)) {
                    match m {
                        Seen::Map(m) => l.dump(0, 0, m.w, m.h, &m.px),
                        Seen::Films(s) => {
                            s.feed(k, films);
                            s.draw(l, 0.);
                        }
                    }
                }
            }
            (None, None) => {
                l.rect(0., 0., wf, hf, 0);
                let mut o = vec![];
                let looping = self.show.as_ref().is_some_and(|p| p.extra.looping);
                let text = if looping { "Pausa: la presentación vuelve a empezar enseguida" } else { "Fin de la presentación. Pulsa para salir." };
                self.label(&mut o, text, wf / e / 2., 24., 15., 0xB0B0B0, true);
                self.painter.paint(l, &o, e, 0., 0.);
            }
        }
        self.show_overlay(l, e);
        true
    }
    /// Makes the images of the step in progress, if there is one. Whether there is.
    fn prepare_step(&mut self, w: usize, h: usize) -> bool {
        let Some(Step { a, run }) = self.show.as_ref().and_then(|p| p.step.as_ref()) else { return false };
        let a = *a;
        let ready = match run {
            Run::Transition { maps: Some(m), .. } if !window::resized(&m.0, w, h) => return true,
            // A video that has begun or ended since then has its own place in it.
            Run::Effects { scene: Some(s), .. } if s.films == self.films_on(a.0) && !window::resized(&s.base, w, h) => return true,
            Run::Transition { de, t, .. } => {
                let (de, kind) = (*de, t.kind);
                let made = match (kind, de) {
                    (Kind::Morph(by), Some(de)) => self.morph(de, a, by, w, h),
                    _ => None,
                };
                let (m0, m1) = if made.is_some() {
                    (Some(Map { w, h, px: vec![] }), Some(Map { w, h, px: vec![] }))
                } else {
                    let m0 = match de {
                        Some((k, c)) => self.show_bitmap(k, c, w, h),
                        None => Some(Map { w, h, px: vec![0; w * h] }),
                    };
                    (m0, self.show_bitmap(a.0, a.1, w, h))
                };
                match (m0.zip(m1), self.show.as_mut().and_then(|p| p.step.as_mut()).map(|s| &mut s.run)) {
                    (Some((m0, m1)), Some(Run::Transition { maps, morph, .. })) => {
                        let began = maps.as_ref().map_or_else(Instant::now, |m| m.2);
                        *maps = Some((m0, m1, began));
                        *morph = made;
                        true
                    }
                    _ => false,
                }
            }
            Run::Effects { plays, .. } => {
                let plays = plays.clone();
                self.show_steps(a.0);
                let on = self.films_on(a.0);
                match self.show.as_mut().map(|p| (p.anim.as_ref().filter(|x| x.k == a.0), p.step.as_mut().map(|s| &mut s.run))) {
                    Some((Some(an), Some(Run::Effects { scene, .. }))) => {
                        let mut s = play::Scene::build(an, a.1.saturating_sub(1), plays, on, w, h, &mut self.painter);
                        if let Some(old) = scene {
                            s.go_on_from(old);
                        }
                        *scene = Some(Box::new(s));
                        true
                    }
                    _ => false,
                }
            }
        };
        if !ready {
            if let Some(p) = self.show.as_mut() {
                p.step = None;
            }
        }
        ready
    }
    /// The step in progress `ms` milliseconds later: tests do not wait for the clock, which
    /// also runs while the machine does something else.
    #[cfg(test)]
    pub(super) fn advance_step(&mut self, ms: u64) {
        let d = Duration::from_millis(ms);
        match self.show.as_mut().and_then(|p| p.step.as_mut()).map(|s| &mut s.run) {
            Some(Run::Transition { maps: Some(m), .. }) => m.2 -= d,
            Some(Run::Effects { scene: Some(s), .. }) => s.advance(d),
            _ => panic!("nothing is playing"),
        }
    }
    /// One frame of a transition or of a click's effects. True when it is over.
    fn show_frame(&mut self, l: &mut Canvas) -> bool {
        let Some((films, Step { a, run })) = self.show.as_mut().and_then(|p| Some((&p.films, p.step.as_mut()?))) else { return true };
        match run {
            Run::Transition { t, maps: Some((m0, m1, t0)), morph, spot, .. } => {
                let k = t0.elapsed().as_secs_f32() * 1000. / t.ms.max(1) as f32;
                match morph {
                    _ if k >= 1. => {}
                    Some(m) => m.draw(l, k, &mut self.painter),
                    None => match spot {
                        Some(s) => transitions::from_spot(l, m0, m1, *s, t.dir == Direction::Right, k),
                        None => transitions::frame(l, m0, m1, t, k),
                    },
                }
                k >= 1.
            }
            Run::Effects { scene: Some(s), .. } => {
                let k = a.0;
                let sounds = s.due_sounds();
                let over = s.settled() && !s.endless;
                if !over {
                    s.feed(k, films);
                    s.draw(l, s.elapsed());
                }
                for r in sounds {
                    self.effect_sound(k, &r);
                }
                over
            }
            _ => true,
        }
    }
    /// Over the slide: the number being typed, the menu and the laser pointer.
    fn show_overlay(&mut self, l: &mut Canvas, e: f32) {
        let Some(p) = self.show.as_ref() else { return };
        let (tw, th) = p.size;
        let number = p.number.clone();
        let menu = p.menu.as_ref().map(|m| (m.x, m.y, m.sub));
        let (laser, mouse) = (p.pointing(), p.mouse);
        let mut o = vec![];
        self.ink_overlay(&mut o);
        if !number.is_empty() {
            let s = trf!("Ir a la diapositiva {}", number);
            let w = self.width(&s, 18., false) + 32.;
            o.push(Command::Overlay { x: 20., y: th - 64., w, h: 40., color: 0, alpha: 0.7 });
            self.label(&mut o, &s, 36., th - 44., 18., 0xFFFFFF, false);
        }
        if let Some((mx, my, sub)) = menu {
            let items = self.show_menu_items();
            let (x, y) = menu_pos(mx, my, items.len(), MENU_WIDTH, tw, th);
            self.show_menu_box(&mut o, x, y, MENU_WIDTH, &items, mouse);
            if let Some(sub) = sub {
                let list = self.sub_items(sub);
                let (lx, ly) = menu_pos(x + MENU_WIDTH - 4., y + 2. * MENU_ROW_H, list.len(), MENU_WIDTH, tw, th);
                self.show_menu_box(&mut o, lx, ly, MENU_WIDTH, &list, mouse);
            }
        }
        self.rehearsal_overlay(&mut o, th);
        self.record_overlay(&mut o);
        self.media_overlay(&mut o);
        self.film_overlay(&mut o, false);
        self.film_notice(&mut o);
        self.paint_question(&mut o);
        if laser && mouse.0 >= 0. && menu.is_none() {
            let (x, y) = mouse;
            o.push(Command::Overlay { x: x - 9., y: y - 9., w: 18., h: 18., color: LASER, alpha: 0.25 });
            o.push(Command::Overlay { x: x - 5., y: y - 5., w: 10., h: 10., color: LASER, alpha: 0.6 });
            o.push(Command::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: LASER });
        }
        if !o.is_empty() {
            self.painter.paint(l, &o, e, 0., 0.);
        }
    }
    /// Items of the show's right-click menu.
    fn show_menu_items(&self) -> Vec<(String, Option<ShowCmd>)> {
        let Some(p) = self.show.as_ref() else { return vec![] };
        let mark = |b: bool, s: &str| format!("{}{}", if b { "✓ " } else { "" }, crate::lang::tr(s));
        let mut v = vec![
            ("Siguiente".into(), Some(ShowCmd::Next)),
            ("Anterior".into(), Some(ShowCmd::Previous)),
            (mark(false, "Ir a la diapositiva ›"), Some(ShowCmd::GoToMenu)),
            (String::new(), None),
            (mark(p.screen == Some(0), "Pantalla negra (B)"), Some(ShowCmd::Black)),
            (mark(p.screen == Some(0xFFFFFF), "Pantalla blanca (W)"), Some(ShowCmd::Blank)),
            (mark(p.laser, "Puntero láser (L)"), Some(ShowCmd::Laser)),
            (mark(p.extra.ink.tool.is_some(), "Dibujar ›"), Some(ShowCmd::PenMenu)),
        ];
        if !p.separate {
            v.push(("Consola del presentador (C)".into(), Some(ShowCmd::Console)));
        }
        v.push((if p.extra.window { "Pantalla completa (F11)" } else { "En una ventana (F11)" }.into(), Some(ShowCmd::Place)));
        v.extend([(String::new(), None), ("Terminar la presentación".into(), Some(ShowCmd::Finish))]);
        v
    }
    fn sub_items(&mut self, sub: Sub) -> Vec<(String, Option<ShowCmd>)> {
        match sub {
            Sub::Slides => self.show_go_to_list(),
            Sub::Pen => self.pen_items(),
        }
    }
    /// Slides around the current one, for "Go to slide".
    fn show_go_to_list(&mut self) -> Vec<(String, Option<ShowCmd>)> {
        let Some(p) = self.show.as_ref() else { return vec![] };
        let (order, i) = (p.order.clone(), p.i);
        let begin = i.saturating_sub(MAX_LIST / 2).min(order.len().saturating_sub(MAX_LIST));
        let Some(v) = self.show_view() else { return vec![] };
        order.iter().enumerate().skip(begin).take(MAX_LIST).map(|(n, k)| {
            let t = v.title(*k);
            let mark = if n == i { "✓ " } else { "" };
            (format!("{mark}{}  {}", k + 1, if t.is_empty() { "Diapositiva".into() } else { t }), Some(ShowCmd::GoTo(n as u32)))
        }).collect()
    }
    fn show_menu_box(&mut self, o: &mut Vec<Command>, x: f32, y: f32, w: f32, items: &[(String, Option<ShowCmd>)], mouse: (f32, f32)) {
        let h = items.iter().map(|it| if it.1.is_some() { MENU_ROW_H } else { 9. }).sum::<f32>() + 8.;
        o.push(Command::Overlay { x: x + 3., y: y + 4., w, h, color: 0, alpha: 0.3 });
        o.push(Command::Rect { x, y, w, h, color: 0x2B2F35 });
        o.extend(render::frame(x, y, w, h, 1., 0x4A515A));
        let mut yy = y + 4.;
        for (s, m) in items {
            if m.is_none() {
                o.push(Command::Rect { x: x + 8., y: yy + 4., w: w - 16., h: 1., color: 0x4A515A });
                yy += 9.;
                continue;
            }
            if inside([x, yy, w, MENU_ROW_H], mouse.0, mouse.1) {
                o.push(Command::Rect { x: x + 2., y: yy, w: w - 4., h: MENU_ROW_H, color: crate::DARK.button });
            }
            self.clipped(o, s, x + 14., yy + MENU_ROW_H / 2., w - 24., 15., 0xF0F2F5);
            yy += MENU_ROW_H;
        }
    }
    /// What the click at (x, y) chooses in the open menu.
    fn show_menu_option(&mut self, x: f32, y: f32) -> Option<ShowCmd> {
        let p = self.show.as_ref()?;
        let (tw, th) = p.size;
        let m = p.menu.as_ref()?;
        let (mx, my, sub) = (m.x, m.y, m.sub);
        let items = self.show_menu_items();
        let (ax, ay) = menu_pos(mx, my, items.len(), MENU_WIDTH, tw, th);
        if let Some(sub) = sub {
            let list = self.sub_items(sub);
            let (lx, ly) = menu_pos(ax + MENU_WIDTH - 4., ay + 2. * MENU_ROW_H, list.len(), MENU_WIDTH, tw, th);
            if let Some(m) = item_at(&list, lx, ly, MENU_WIDTH, x, y) {
                return Some(m);
            }
        }
        item_at(&items, ax, ay, MENU_WIDTH, x, y)
    }
}

/// Where a menu goes so that it fits on the screen.
fn menu_pos(x: f32, y: f32, n: usize, w: f32, tw: f32, th: f32) -> (f32, f32) {
    let h = n as f32 * MENU_ROW_H + 8.;
    let x = if x + w > tw - 4. { (tw - w - 4.).max(0.) } else { x };
    let y = if y + h > th - 4. { (th - h - 4.).max(0.) } else { y };
    (x, y)
}
fn item_at(items: &[(String, Option<ShowCmd>)], x: f32, y: f32, w: f32, px: f32, py: f32) -> Option<ShowCmd> {
    let mut yy = y + 4.;
    for (_, m) in items {
        let h = if m.is_some() { MENU_ROW_H } else { 9. };
        if m.is_some() && inside([x, yy, w, h], px, py) {
            return *m;
        }
        yy += h;
    }
    None
}

impl App {
    /// From a button of the console or the show: the order for the show.
    pub(super) fn show_op(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::SlideShow(m) => self.show_cmd(m),
            _ => None,
        }
    }
}

/// Input in the main window during the show: the console takes it when it is there.
impl App {
    pub(super) fn show_window_move(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if self.show.as_ref().is_some_and(|p| p.with_console()) {
            let before = self.area(self.mouse.0, self.mouse.1);
            self.mouse = (x, y);
            let c = if self.area(x, y).is_some() { Cursor::Hand } else { self.pen_cursor(x, y) };
            // The laser pointer of the show follows the pointer over the slide.
            let laser = self.show.as_ref().is_some_and(|p| p.pointing());
            let at = if laser { self.console_to_show(x, y) } else { None };
            if let (true, Some(p)) = (laser, self.show.as_mut()) {
                p.mouse = at.unwrap_or((-1., -1.));
            }
            let over = self.console_to_show(x, y);
            let (film, on) = self.film_move(over, true);
            return (self.ink_move(x, y) || film || laser || before != self.area(x, y), if on { Cursor::Hand } else { c });
        }
        let redraw = self.show_mouse_move(x, y);
        if self.show.as_ref().is_some_and(|p| p.extra.ink.tool.is_some() && p.menu.is_none()) {
            return (redraw, Cursor::Crosshair);
        }
        (redraw, if self.film_hand() || self.on_record_bar(x, y) || self.show_link(x, y).is_some() || self.show_spot(x, y).is_some() { Cursor::Hand } else { Cursor::Arrow })
    }
    /// With Ctrl, the button held is the laser pointer, as in PowerPoint; `at` is where in the show. With
    /// a pen taken it draws. Whether it is that.
    fn point_held(&mut self, from: (f32, f32), at: Option<(f32, f32)>) -> bool {
        let Some((p, at)) = self.show.as_mut().filter(|p| !p.asks() && p.extra.ink.tool.is_none()).zip(at) else { return false };
        (p.held, p.mouse, p.moved_at) = (true, at, Instant::now());
        if p.with_console() {
            self.mouse = from;
        }
        true
    }
    /// The button was released. Whether it was the laser pointer.
    pub(super) fn release_held(&mut self) -> bool {
        let Some(p) = self.show.as_mut().filter(|p| p.held) else { return false };
        p.held = false;
        if p.with_console() && !p.laser {
            p.mouse = (-1., -1.);
        }
        true
    }
    pub(super) fn show_window_click(&mut self, x: f32, y: f32, ctrl: bool) -> Option<WindowCommand> {
        let console = self.show.as_ref().is_some_and(|p| p.with_console());
        if ctrl {
            let at = if console { self.console_to_show(x, y) } else { Some((x, y)) };
            if self.point_held((x, y), at) {
                return None;
            }
        }
        if console {
            return self.console_click(x, y);
        }
        self.show_click(x, y)
    }
    pub(super) fn show_window_right_click(&mut self, x: f32, y: f32) {
        if self.show.as_ref().is_some_and(|p| !p.with_console()) {
            self.show_right_click(x, y);
        }
    }
    pub(super) fn show_window_wheel(&mut self, dy: f64) {
        if self.show.as_ref().is_some_and(|p| p.with_console()) {
            self.console_wheel(dy);
        } else {
            self.show_wheel(dy);
        }
    }
}

/// What the window code needs for the show on its own screen, for the console clock and for
/// hiding the pointer.
impl App {
    /// The show got (or lost) a window of its own on another screen.
    pub fn separate_show(&mut self, on: bool) {
        if let Some(p) = self.show.as_mut() {
            p.separate = on;
            p.console.visible = false;
        }
    }
    pub fn paint_separate(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        let mut l = Canvas::new(px, w, h);
        if self.show.is_none() || !self.paint_show_slide(&mut l, w, h, e) {
            l.rect(0., 0., w as f32, h as f32, 0);
        }
    }
    pub fn separate_incomplete(&self) -> bool {
        self.separate_animating()
    }
    /// Pointer input on the show's own window.
    pub fn move_separate(&mut self, x: f32, y: f32) -> bool {
        self.show_mouse_move(x, y)
    }
    pub fn click_separate(&mut self, x: f32, y: f32, right_click: bool, ctrl: bool) -> Option<WindowCommand> {
        if !right_click && ctrl && self.point_held((x, y), Some((x, y))) {
            return None;
        }
        if right_click {
            self.show_right_click(x, y);
            return None;
        }
        self.show_click(x, y)
    }
    pub fn release_separate(&mut self) {
        self.film_release();
        self.ink_release();
        self.release_held();
    }
    pub fn wheel_separate(&mut self, dy: f64) {
        self.show_wheel(dy);
    }
    pub fn finish_show(&mut self) -> Option<WindowCommand> {
        self.end_show()
    }
    pub fn shows(&self) -> bool {
        self.show.is_some()
    }
    pub fn cursor_hidden(&self) -> bool {
        self.show_cursor_hidden()
    }
    pub fn next_tick(&self) -> Option<Instant> {
        self.show_next_tick().into_iter().chain(self.aloud_tick()).chain(self.tabs.iter().filter_map(|p| if let View::Sheet(v) = &p.view { v.link_due() } else { None })).min()
    }
    /// The pointer has stayed where it was: what was too much to look for while it moved. The pointer that applies.
    pub fn rested(&mut self) -> Option<Cursor> {
        let now = Instant::now();
        let some = self.tabs.iter().filter(|p| matches!(&p.view, View::Sheet(v) if v.link_rests(now))).count() > 0;
        (some && self.show.is_none() && self.dnd == Drag::No).then(|| self.move_to(self.mouse.0, self.mouse.1).1)
    }
    pub fn take_change(&mut self) -> bool {
        self.take_show_change()
    }
}

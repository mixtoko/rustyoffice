//! Full-screen slideshow. Transitions and fades blend two already drawn images; shapes that fly,
//! wipe or zoom are drawn over the slide without them. The slide as shown is kept, so menus, the
//! laser pointer and the typed slide number repaint without drawing it again.
use super::console::Console;
use super::impress::{Map, Op, SlidesView};
use super::*;
use presentation::animation::{self, Animation, Effect, Steps};
use presentation::transition::{Direction, Kind, Transition};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[path = "show_effects.rs"]
mod effects;
#[path = "show_triggers.rs"]
mod triggers;
#[path = "show_extra.rs"]
mod extra;
#[path = "transitions.rs"]
mod transitions;

/// The pointer hides after this long without moving.
pub(super) const CURSOR_IDLE: Duration = Duration::from_secs(3);
/// Right-click menu of the show, in logical pixels.
pub(super) const MENU_ROW_H: f32 = 30.;
const MENU_WIDTH: f32 = 270.;
/// Slides listed at once by "Go to slide".
const MAX_LIST: usize = 24;
const LASER: u32 = 0xFF2020;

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
    /// Swap the screens of the show and the console.
    Change,
    Finish,
    Pause,
    Restart,
    /// Notes text size, up or down.
    Char(i8),
    /// Opens the list of slides in the menu.
    GoToMenu,
}

pub(super) struct ShowMenu {
    x: f32,
    y: f32,
    /// The slide list is open beside it.
    go_to: bool,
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
    /// The slide as last shown: (slide, clicks, version, width, height).
    frame: Option<((usize, usize, u64, usize, usize), Map)>,
    pub(super) console: Console,
    /// The show has its own window on another screen; the main window shows the console.
    pub(super) separate: bool,
    /// Logical size of the show screen, for the menu.
    size: (f32, f32),
    /// Since when the current step is shown, and after how long it goes on by itself.
    arrival: Option<((usize, usize), Instant, Option<Duration>)>,
    change: bool,
    /// Show position whose first effects already started by themselves.
    auto_hecho: Option<usize>,
    /// Preview, settings and rehearsal of the show.
    extra: extra::ShowExtra,
    /// Trigger clicks played: (slide, trigger shape, click position where they were played).
    fired: Vec<(usize, u32, usize)>,
}
/// A shape, or one paragraph of its text.
type Part = (u32, Option<u32>);
struct Anim {
    k: usize,
    page: Page,
    ranges: HashMap<Part, ((usize, usize), [f32; 4])>,
    /// The slide's clicks, then the trigger clicks not yet played.
    steps: Steps,
    /// The trigger shape of each of the last clicks of `steps`.
    trig: Vec<u32>,
    /// How many played trigger clicks it was built with.
    fired: usize,
}
impl Anim {
    /// Clicks that come one after the other (the trigger ones wait for their shape).
    fn main(&self) -> usize {
        self.steps.len() - self.trig.len()
    }
    /// The slide with only the animated shapes (or paragraphs) for which `show` says yes.
    /// `click` clicks shown: shapes moved by motion paths are drawn where those left them.
    fn page_with(&self, click: usize, show: impl Fn(u32, Option<u32>) -> bool) -> Page {
        let outside: Vec<(usize, usize)> = self.ranges.iter().filter(|(id, _)| self.steps.iter().flatten().any(|a| (a.id, a.para) == **id) && !show(id.0, id.1)).map(|x| x.1 .0).collect();
        let mut commands: Vec<Command> = vec![];
        let mut n = 0;
        let mut moved: Vec<(usize, usize, (f32, f32))> = self.ranges.iter().filter(|(id, r)| id.1.is_none() && !outside.contains(&r.0) && self.steps.iter().flatten().any(|a| a.id == id.0 && matches!(a.effect, Effect::MotionPath(..)))).filter_map(|(id, r)| {
            let d = self.base(id.0, click);
            (d != (0., 0.)).then_some((r.0 .0, r.0 .1, d))
        }).collect();
        moved.sort_by_key(|m| m.0);
        let total = self.page.commands.len();
        while n < total {
            if let Some(m) = moved.iter().find(|m| m.0 == n && m.1 > n) {
                let end = m.1.min(total);
                // Paragraphs not yet in stay out of the moved shape too.
                let kept: Vec<Command> = (n..end).filter(|j| !outside.iter().any(|r| r.0 <= *j && *j < r.1)).map(|j| self.page.commands[j].clone()).collect();
                commands.extend(effects::translate(&kept, m.2 .0, m.2 .1));
                n = end;
                continue;
            }
            if !outside.iter().any(|r| r.0 <= n && n < r.1) {
                commands.push(self.page.commands[n].clone());
            }
            n += 1;
        }
        Page { width: self.page.width, height: self.page.height, commands, ..Default::default() }
    }
    /// Where the motion paths of the first `click` clicks left a shape, in page units.
    fn base(&self, id: u32, click: usize) -> (f32, f32) {
        let (x, y) = animation::offset(&self.steps, id, click);
        (x as f32 / 1000. * self.page.width, y as f32 / 1000. * self.page.height)
    }
}
/// A blend in progress: from (slide, clicks shown) to (slide, clicks shown); `None` is black.
struct Step {
    de: Option<(usize, usize)>,
    a: (usize, usize),
    t: Transition,
    /// Shapes that move, wipe or zoom: drawn over what both ends share instead of blending.
    shapes: Vec<Animation>,
    /// Both images (or the shared one twice) and the start time, made on the first paint.
    maps: Option<(Map, Map, Instant)>,
}

impl SlideShow {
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

/// Cheap ease so that moving shapes settle instead of stopping dead.
fn soft(k: f32) -> f32 {
    let k = k.clamp(0., 1.);
    k * k * (3. - 2. * k)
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
    /// There is a transition halfway in this window: painting has to go on.
    pub(super) fn animating(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.step.is_some() && !p.with_console())
    }
    /// The same, for the show's own window on another screen.
    pub(super) fn separate_animating(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.step.is_some() && p.separate)
    }
    /// Starts from the first one or from the one in view.
    pub(super) fn present(&mut self, from_here: bool) -> Option<WindowCommand> {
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
        let order: Vec<usize> = (0..v.num()).filter(|i| !v.hidden(*i)).collect();
        if order.is_empty() || is_loading {
            return None;
        }
        let i = if from_here { order.iter().position(|i| *i >= v.current).unwrap_or(0) } else { 0 };
        (self.menu, self.target, self.help) = (None, None, None);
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
            frame: None,
            console: Console::fresh(),
            separate: false,
            size: (0., 0.),
            arrival: None,
            change: false,
            auto_hecho: None,
            extra: Default::default(),
            fired: vec![],
        });
        self.setup_show(from_here);
        Some(WindowCommand::Fullscreen(true))
    }
    pub(super) fn end_show(&mut self) -> Option<WindowCommand> {
        let p = self.show.take()?;
        self.finish_rehearsal(&p);
        let i = *p.order.get(p.i.min(p.order.len() - 1))?;
        if let Some(View::Slides(v)) = self.tabs.iter_mut().find(|x| x.id == p.tab).map(|p| &mut p.view) {
            let _ = v.go_to(i);
        }
        if let Some(t) = self.tabs.iter_mut().find(|x| x.id == p.tab) {
            t.leave_editing();
        }
        Some(WindowCommand::Fullscreen(false))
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
        let id = match self.show.as_ref() {
            Some(p) => p.tab,
            None => return 0,
        };
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.iter_mut().find(|x| x.id == id).map(|p| &mut p.view) else { return 0 };
        let Some(e) = v.editor.as_mut() else { return 0 };
        let mut steps = e.effects(k);
        let triggers = e.triggers(k);
        if steps.is_empty() && triggers.is_empty() {
            return 0;
        }
        let Ok((page, shapes)) = e.draw(k, f) else { return 0 };
        let mut ranges: HashMap<Part, ((usize, usize), [f32; 4])> = shapes.iter().map(|f| ((f.id, None), (f.commands, f.bbox))).collect();
        ranges.extend(shapes.iter().flat_map(|f| f.paragraphs.iter().map(|p| ((f.id, Some(p.0)), (p.1, p.2)))));
        let mut trig = vec![];
        for (t, clicks) in triggers {
            trig.extend(std::iter::repeat_n(t, clicks.len()));
            steps.extend(clicks);
        }
        let mut a = Anim { k, page, ranges, steps, trig, fired: fired.len() };
        triggers::replay(&mut a, &fired);
        let n = a.main();
        if let Some(p) = self.show.as_mut() {
            p.anim = Some(a);
        }
        n
    }
    pub(super) fn move_show(&mut self, d: i32) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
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
                }
                return None;
            }
        }
        let p = self.show.as_ref()?;
        let mut n = i as i64 + d as i64;
        // Looping: after the last slide comes the first again.
        if d > 0 && p.extra.looping && n >= p.order.len() as i64 {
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
        (p.i, p.click) = (a, click_target);
        p.step = match p.order.get(a) {
            Some(&k) => t.filter(|t| t.kind != Kind::Nothing && t.ms > 0).map(|t| Step { de, a: (k, 0), t, shapes: vec![], maps: None }),
            None => None,
        };
        None
    }
    /// Jumps to a position of the show, with the slide's animations not yet shown.
    pub(super) fn go_to_show_slide(&mut self, n: usize) {
        let Some(p) = self.show.as_mut() else { return };
        let n = n.min(p.order.len().saturating_sub(1));
        (p.i, p.click, p.step, p.screen, p.menu) = (n, 0, None, None, None);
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
        let k = n - 1;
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
                pos
            }
        };
        self.go_to_show_slide(pos);
    }
    pub(super) fn show_cmd(&mut self, m: ShowCmd) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
        if m != ShowCmd::GoToMenu {
            p.menu = None;
        }
        match m {
            ShowCmd::Next => return self.move_show(1),
            ShowCmd::Previous => return self.move_show(-1),
            ShowCmd::GoTo(n) => self.go_to_show_slide(n as usize),
            ShowCmd::Black | ShowCmd::Blank => {
                let c = if m == ShowCmd::Black { 0 } else { 0xFFFFFF };
                p.screen = if p.screen == Some(c) { None } else { Some(c) };
            }
            ShowCmd::Laser => p.laser = !p.laser,
            ShowCmd::Console => {
                if !p.separate {
                    p.console.visible = !p.console.visible;
                }
            }
            ShowCmd::Change => p.change = true,
            ShowCmd::Finish => return self.end_show(),
            ShowCmd::Pause => p.console.pause(),
            ShowCmd::Restart => p.console.reset(),
            ShowCmd::Char(d) => p.console.letter(d),
            ShowCmd::GoToMenu => {
                if let Some(x) = &mut p.menu {
                    x.go_to = !x.go_to;
                }
            }
        }
        None
    }
    pub(super) fn show_key(&mut self, k: Key) -> Option<WindowCommand> {
        let p = self.show.as_mut()?;
        match k {
            Key::Esc if p.menu.is_some() => p.menu = None,
            Key::Esc if !p.number.is_empty() => p.number.clear(),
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
        if p.menu.is_some() {
            let m = self.show_menu_option(x, y);
            if let Some(p) = self.show.as_mut() {
                if m != Some(ShowCmd::GoToMenu) {
                    p.menu = None;
                }
            }
            return m.and_then(|m| self.show_cmd(m));
        }
        if let Some(o) = self.media_click(x, y) {
            return o;
        }
        if self.trigger_click(x, y) {
            return None;
        }
        self.move_show(1)
    }
    pub(super) fn show_right_click(&mut self, x: f32, y: f32) {
        if let Some(p) = self.show.as_mut() {
            p.mouse = (x, y);
            p.moved_at = Instant::now();
            p.menu = Some(ShowMenu { x, y, go_to: false });
        }
    }
    /// The pointer moved over the show. Whether to repaint.
    pub(super) fn show_mouse_move(&mut self, x: f32, y: f32) -> bool {
        let Some(p) = self.show.as_mut() else { return false };
        let still = p.moved_at.elapsed() >= CURSOR_IDLE;
        p.mouse = (x, y);
        p.moved_at = Instant::now();
        p.laser || p.menu.is_some() || still
    }
    pub(super) fn show_wheel(&mut self, dy: f64) {
        if dy == 0. {
            return;
        }
        // The wheel does not exit.
        let end = self.show.as_ref().is_some_and(|p| p.at_end());
        if dy < 0. || !end {
            self.move_show(dy.signum() as i32);
        }
    }
    /// The pointer should be hidden over the show.
    pub(super) fn show_cursor_hidden(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.menu.is_none() && (p.laser || p.moved_at.elapsed() >= CURSOR_IDLE) && (p.separate || !p.console.visible))
    }
    /// When something has to change by itself: the console clock or hiding the pointer.
    pub(super) fn show_next_tick(&self) -> Option<Instant> {
        let p = self.show.as_ref()?;
        let now = Instant::now();
        let clock = p.with_console().then(|| p.console.next_tick(now));
        let cursor = (!self.show_cursor_hidden() && p.menu.is_none() && (p.separate || !p.console.visible)).then(|| p.moved_at + CURSOR_IDLE);
        let only = p.arrival.and_then(|(_, t, d)| Some(t + d?));
        [clock, cursor, only, p.extra.next_tick()].into_iter().flatten().min()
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
            return Some(Arc::new(a.page_with(click, |id, para| animation::visible_part(&a.steps, id, para, click))));
        }
        let id = self.show.as_ref()?.tab;
        let f = &mut self.fonts;
        let View::Slides(v) = &mut self.tabs.iter_mut().find(|x| x.id == id)?.view else { return None };
        v.page(k, f)
    }
    /// A slide of the show drawn full screen.
    fn show_bitmap(&mut self, k: usize, click: usize, w: usize, h: usize) -> Option<Map> {
        let g = self.show_page(k, click)?;
        Some(Map::from_page(&g, w, h, 0, &mut self.painter))
    }
    /// What both ends of a click share: the slide without the shapes that move.
    fn shared_bitmap(&mut self, k: usize, click: usize, w: usize, h: usize) -> Option<Map> {
        let a = self.show.as_ref()?.anim.as_ref().filter(|a| a.k == k)?;
        // Shapes emphasised or moving in this click are drawn over it.
        let over = |id: u32, para: Option<u32>| a.steps.get(click).is_some_and(|p| p.iter().any(|x| x.id == id && x.para == para && x.effect.emphasis()));
        let g = a.page_with(click, |id, para| animation::visible_part(&a.steps, id, para, click) && animation::visible_part(&a.steps, id, para, click + 1) && !over(id, para));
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
        let Some(p) = self.show.as_ref() else { return };
        let (pos, k) = ((p.i, p.click), p.order.get(p.i).copied());
        // The first effects of a slide can start by themselves when it comes in (once).
        if let Some(k) = k.filter(|_| pos.1 == 0 && p.step.is_none() && p.auto_hecho != Some(pos.0)) {
            self.show_steps(k);
            let p = self.show.as_mut().expect("show");
            p.auto_hecho = Some(pos.0);
            if p.anim.as_ref().filter(|a| a.k == k).and_then(|a| a.steps.first()?.first()).is_some_and(|x| x.start != animation::Start::Click) {
                self.move_show(1);
                return;
            }
        }
        let Some(p) = self.show.as_ref() else { return };
        if p.arrival.is_none_or(|l| l.0 != pos) {
            let d = match self.show.as_ref().and_then(|p| p.extra.wait()) {
                Some(d) => d,
                None => k.and_then(|k| self.show_view()?.editor.as_mut()?.advance(k)).map(|ms| Duration::from_millis(ms as u64)),
            };
            if let Some(p) = self.show.as_mut() {
                p.arrival = Some((pos, Instant::now(), d));
            }
            return;
        }
        let still = p.step.is_none() && p.screen.is_none() && p.menu.is_none();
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
        let (current, click) = (p.order.get(p.i).copied(), p.click);
        let step = p.step.as_ref().map(|x| (x.de, x.a, x.maps.is_none(), !x.shapes.is_empty()));
        // Both images are prepared once and then only blended.
        if let Some((de, a, new, shapes)) = step {
            if new {
                let (m0, m1) = if shapes {
                    let m = self.shared_bitmap(a.0, a.1.saturating_sub(1), w, h);
                    (m, Some(Map { w: 0, h: 0, px: vec![] }))
                } else {
                    let m0 = match de {
                        Some((k, c)) => self.show_bitmap(k, c, w, h),
                        None => Some(Map { w, h, px: vec![0; w * h] }),
                    };
                    (m0, self.show_bitmap(a.0, a.1, w, h))
                };
                let x = self.show.as_mut().and_then(|p| p.step.as_mut());
                match (m0, m1, x) {
                    (Some(m0), Some(m1), Some(x)) => x.maps = Some((m0, m1, Instant::now())),
                    _ => {
                        if let Some(p) = self.show.as_mut() {
                            p.step = None;
                        }
                    }
                }
            }
            let finished = self.show_frame(l, w, h);
            if !finished {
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
                let done = self.show.as_ref().and_then(|p| p.frame.as_ref()).is_some_and(|c| c.0 == key);
                if !done {
                    // The file has changed and is now shorter.
                    let Some(m) = self.show_bitmap(k, click, w, h) else { return false };
                    if let Some(p) = self.show.as_mut() {
                        p.frame = Some((key, m));
                    }
                }
                if let Some((_, m)) = self.show.as_ref().and_then(|p| p.frame.as_ref()) {
                    l.dump(0, 0, m.w, m.h, &m.px);
                }
            }
            (None, None) => {
                l.rect(0., 0., wf, hf, 0);
                let mut o = vec![];
                self.label(&mut o, "Fin de la presentación. Pulsa para salir.", wf / e / 2., 24., 15., 0xB0B0B0, true);
                self.painter.paint(l, &o, e, 0., 0.);
            }
        }
        self.show_overlay(l, e);
        true
    }
    /// One frame of a transition or of a click's effects. True when it is over.
    fn show_frame(&mut self, l: &mut Canvas, w: usize, h: usize) -> bool {
        let Some(Step { t, maps: Some((m0, m1, t0)), shapes, a, .. }) = self.show.as_ref().and_then(|p| p.step.as_ref()) else { return true };
        let k = (t0.elapsed().as_secs_f32() * 1000. / t.ms.max(1) as f32).min(1.);
        if shapes.is_empty() {
            frame(l, m0, m1, t, k);
            return k >= 1.;
        }
        l.dump(0, 0, m0.w, m0.h, &m0.px);
        let Some(an) = self.show.as_ref().and_then(|p| p.anim.as_ref()).filter(|x| x.k == a.0) else { return true };
        let (pw, ph) = (an.page.width.max(1.), an.page.height.max(1.));
        let (wf, hf) = (w as f32, h as f32);
        let s = (wf / pw).min(hf / ph);
        let (x0, y0) = (((wf - pw * s) / 2.).round(), ((hf - ph * s) / 2.).round());
        l.push_clip(x0, y0, pw * s, ph * s);
        let n = t.ms;
        // Shapes emphasised in this click, drawn once with all their effects.
        let mut finished: Vec<Part> = vec![];
        for f in shapes {
            let q = soft(effects::progress(f, k, n));
            let Some(((i0, i1), [cx, cy, cw, ch])) = an.ranges.get(&(f.id, f.para)).copied() else { continue };
            let Some(cmds) = an.page.commands.get(i0..i1.min(an.page.commands.len())) else { continue };
            if f.effect.emphasis() {
                if finished.contains(&(f.id, f.para)) {
                    continue;
                }
                finished.push((f.id, f.para));
                // Where earlier paths left it, then this click's effects one over the other.
                let mut acc = an.base(f.id, a.1.saturating_sub(1));
                let mut o = effects::translate(cmds, acc.0, acc.1);
                for g in shapes.iter().filter(|g| g.id == f.id && g.para == f.para && g.effect.emphasis()) {
                    let qg = soft(effects::progress(g, k, n));
                    let center = (cx + cw / 2. + acc.0, cy + ch / 2. + acc.1);
                    o = effects::emphasis(&o, g.effect, qg, center, pw, ph);
                    if let Effect::MotionPath(x, y) = g.effect {
                        acc = (acc.0 + x as f32 / 1000. * pw * qg, acc.1 + y as f32 / 1000. * ph * qg);
                    }
                }
                self.painter.paint(l, &o, s, x0, y0);
                continue;
            }
            // How much of the shape is in: it grows for an entrance and shrinks for an exit.
            let inside = if f.output { 1. - q } else { q };
            match f.effect {
                Effect::FlyIn(d) => {
                    let far = 1. - inside;
                    let (dx, dy) = match d {
                        Direction::Left => (-(cx + cw) * far, 0.),
                        Direction::Right => ((pw - cx) * far, 0.),
                        Direction::Up => (0., -(cy + ch) * far),
                        Direction::Down => (0., (ph - cy) * far),
                    };
                    self.painter.paint(l, cmds, s, x0 + dx * s, y0 + dy * s);
                }
                Effect::Wipe(d) => {
                    let c = match d {
                        Direction::Left => [cx, cy, cw * inside, ch],
                        Direction::Right => [cx + cw * (1. - inside), cy, cw * inside, ch],
                        Direction::Up => [cx, cy, cw, ch * inside],
                        Direction::Down => [cx, cy + ch * (1. - inside), cw, ch * inside],
                    };
                    // A little slack for outlines and shadows.
                    l.push_clip(x0 + (c[0] - 4.) * s, y0 + (c[1] - 4.) * s, (c[2] + 8.) * s, (c[3] + 8.) * s);
                    self.painter.paint(l, cmds, s, x0, y0);
                    l.pop_clip();
                }
                Effect::Zoom => {
                    if inside > 0.02 {
                        let (mx, my) = (cx + cw / 2., cy + ch / 2.);
                        let z = s * inside;
                        self.painter.paint(l, cmds, z, x0 + mx * (s - z), y0 + my * (s - z));
                    }
                }
                // Mixed with moving shapes, fades and appearances happen halfway.
                Effect::Fade | Effect::Appear | Effect::Pulse | Effect::Rotate | Effect::MotionPath(..) => {
                    if inside >= 0.5 {
                        self.painter.paint(l, cmds, s, x0, y0);
                    }
                }
            }
        }
        l.pop_clip();
        k >= 1.
    }
    /// Over the slide: the number being typed, the menu and the laser pointer.
    fn show_overlay(&mut self, l: &mut Canvas, e: f32) {
        let Some(p) = self.show.as_ref() else { return };
        let (tw, th) = p.size;
        let number = p.number.clone();
        let menu = p.menu.as_ref().map(|m| (m.x, m.y, m.go_to));
        let (laser, mouse) = (p.laser, p.mouse);
        let mut o = vec![];
        if !number.is_empty() {
            let s = format!("Ir a la diapositiva {number}");
            let w = self.width(&s, 18., false) + 32.;
            o.push(Command::Overlay { x: 20., y: th - 64., w, h: 40., color: 0, alpha: 0.7 });
            self.label(&mut o, &s, 36., th - 44., 18., 0xFFFFFF, false);
        }
        if let Some((mx, my, go_to)) = menu {
            let items = self.show_menu_items();
            let (x, y) = menu_pos(mx, my, items.len(), MENU_WIDTH, tw, th);
            self.show_menu_box(&mut o, x, y, MENU_WIDTH, &items, mouse);
            if go_to {
                let list = self.show_go_to_list();
                let (lx, ly) = menu_pos(x + MENU_WIDTH - 4., y + 2. * MENU_ROW_H, list.len(), MENU_WIDTH, tw, th);
                self.show_menu_box(&mut o, lx, ly, MENU_WIDTH, &list, mouse);
            }
        }
        self.rehearsal_overlay(&mut o, th);
        self.media_overlay(&mut o);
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
        let mark = |b: bool| if b { "✓ " } else { "" };
        let mut v = vec![
            ("Siguiente".into(), Some(ShowCmd::Next)),
            ("Anterior".into(), Some(ShowCmd::Previous)),
            ("Ir a la diapositiva ›".into(), Some(ShowCmd::GoToMenu)),
            (String::new(), None),
            (format!("{}Pantalla negra (B)", mark(p.screen == Some(0))), Some(ShowCmd::Black)),
            (format!("{}Pantalla blanca (W)", mark(p.screen == Some(0xFFFFFF))), Some(ShowCmd::Blank)),
            (format!("{}Puntero láser (L)", mark(p.laser)), Some(ShowCmd::Laser)),
        ];
        if !p.separate {
            v.push(("Consola del presentador (C)".into(), Some(ShowCmd::Console)));
        }
        v.extend([(String::new(), None), ("Terminar la presentación".into(), Some(ShowCmd::Finish))]);
        v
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
                o.push(Command::Rect { x: x + 2., y: yy, w: w - 4., h: MENU_ROW_H, color: 0x3D8BEB });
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
        let (mx, my, go_to) = (m.x, m.y, m.go_to);
        let items = self.show_menu_items();
        let (ax, ay) = menu_pos(mx, my, items.len(), MENU_WIDTH, tw, th);
        if go_to {
            let list = self.show_go_to_list();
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

/// One frame of the transition, with `k` from 0 to 1.
pub(super) fn frame(l: &mut Canvas, m0: &Map, m1: &Map, t: &Transition, k: f32) {
    if transitions::frame(l, m0, m1, t, k) {
        return;
    }
    let (w, h) = (m0.w as f32, m0.h as f32);
    // What comes in moves towards `dir`: it comes from the opposite side.
    let (ux, uy) = match t.dir {
        Direction::Left => (-1., 0.),
        Direction::Right => (1., 0.),
        Direction::Up => (0., -1.),
        Direction::Down => (0., 1.),
    };
    let en = |k: f32| ((ux * w * k).round() as i32, (uy * h * k).round() as i32);
    match t.kind {
        Kind::Fade | Kind::Nothing => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            l.mix(0, 0, m1.w, m1.h, &m1.px, k);
        }
        Kind::Push => {
            let (a, b) = (en(k), en(k - 1.));
            l.rect(0., 0., w, h, 0);
            l.dump(a.0, a.1, m0.w, m0.h, &m0.px);
            l.dump(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Kind::Cover => {
            let b = en(k - 1.);
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            l.dump(b.0, b.1, m1.w, m1.h, &m1.px);
        }
        Kind::Wipe => {
            l.dump(0, 0, m0.w, m0.h, &m0.px);
            // It is uncovered from the side it comes from.
            let (x, y, cw, ch) = match t.dir {
                Direction::Left => (w * (1. - k), 0., w * k, h),
                Direction::Right => (0., 0., w * k, h),
                Direction::Up => (0., h * (1. - k), w, h * k),
                Direction::Down => (0., 0., w, h * k),
            };
            l.push_clip(x, y, cw, ch);
            l.dump(0, 0, m1.w, m1.h, &m1.px);
            l.pop_clip();
        }
        _ => {}
    }
}

/// Input in the main window during the show: the console takes it when it is there.
impl App {
    pub(super) fn show_window_move(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        if self.show.as_ref().is_some_and(|p| p.with_console()) {
            let before = self.area(self.mouse.0, self.mouse.1);
            self.mouse = (x, y);
            let c = if self.area(x, y).is_some() { Cursor::Hand } else { Cursor::Arrow };
            return (before != self.area(x, y), c);
        }
        (self.show_mouse_move(x, y), Cursor::Arrow)
    }
    pub(super) fn show_window_click(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        if self.show.as_ref().is_some_and(|p| p.with_console()) {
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
    pub fn click_separate(&mut self, x: f32, y: f32, right_click: bool) -> Option<WindowCommand> {
        if right_click {
            self.show_right_click(x, y);
            return None;
        }
        self.show_click(x, y)
    }
    pub fn wheel_separate(&mut self, dy: f64) {
        self.show_wheel(dy);
    }
    pub fn finish_show(&mut self) -> Option<WindowCommand> {
        self.end_show()
    }
    pub fn cursor_hidden(&self) -> bool {
        self.show_cursor_hidden()
    }
    pub fn next_tick(&self) -> Option<Instant> {
        self.show_next_tick()
    }
    pub fn take_change(&mut self) -> bool {
        self.take_show_change()
    }
}

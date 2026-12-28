//! The windows of a program: one process and one event loop for all of them. `Shell` keeps what
//! there is only one of (the clipboard, the socket that receives files, the recovery copies on
//! exit) and takes each event to its window.
use super::*;
use std::sync::{Arc, Mutex};
use winit::application::ApplicationHandler;
use winit::event::StartCause;
use winit::event_loop::{AsyncRequestSerial, ControlFlow, EventLoop, EventLoopProxy};

/// Which window an event from another thread is for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum To {
    Window(u64),
    /// The one with this surface (`platform::surface`).
    Surface(usize),
    /// The one used last: what comes from outside.
    Last,
}
struct Sent {
    to: To,
    event: Event,
}

/// What a version that is being put in its place has to end, when the program ends.
const AT_THE_END: std::time::Duration = std::time::Duration::from_secs(90);

struct Shell<P: Screen> {
    frames: Vec<Frame<P>>,
    /// The number for the next window, and how many times one has come to the front.
    next: u64,
    turn: u64,
    /// What the windows ask for, if there can be several.
    program: Option<Rc<Program>>,
    /// A window coming forward, once the token asked for it arrives.
    fronting: Option<(AsyncRequestSerial, u64)>,
    /// Every window agreed to quit, or there is none left.
    agreed: bool,
    /// Quitting is to open a new version of the program.
    reopening: Option<crate::updates::Reopen>,
    clipboard: Rc<RefCell<crate::platform::Clipboard>>,
    /// The window whose selection is PRIMARY.
    primary: Rc<Cell<u64>>,
    /// Something listens to the clipboard and to drops.
    connected: bool,
    proxy: EventLoopProxy<Sent>,
    /// Single-instance socket, removed on exit.
    socket: Option<PathBuf>,
}

/// Opens a component's window with its files.
pub fn component(c: Component, files: Vec<PathBuf>, dark: Option<bool>, start: Instant, socket: Option<PathBuf>, listen: impl FnOnce(EventSender)) -> Result<(), String> {
    run(
        |em, dark| {
            let mut app = App::fresh(em, dark);
            app.suite.component = c;
            app.start_recovery();
            // Reading starts before the window exists.
            files.into_iter().for_each(|a| app.open(a));
            app
        },
        dark,
        start,
        socket,
        listen,
    )
}
/// Opens the launcher.
pub fn launcher(dark: Option<bool>, start: Instant, socket: Option<PathBuf>, listen: impl FnOnce(EventSender)) -> Result<(), String> {
    run(Launcher::new, dark, start, socket, listen)
}

/// Sends to a window from any thread.
fn sender(p: &EventLoopProxy<Sent>, to: To) -> EventSender {
    let p = Mutex::new(p.clone());
    Arc::new(move |event| {
        let _ = p.lock().unwrap_or_else(|e| e.into_inner()).send_event(Sent { to, event });
    })
}

fn run<P: Screen>(create: impl FnOnce(EventSender, bool) -> P, dark: Option<bool>, start: Instant, socket: Option<PathBuf>, listen: impl FnOnce(EventSender)) -> Result<(), String> {
    crate::ui::allow_show_sounds();
    let mut b = EventLoop::<Sent>::with_user_event();
    let event_loop = crate::platform::prepare_event_loop(&mut b).build().map_err(|e| trf!("no hay escritorio gráfico: {}", e))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let em = sender(&proxy, To::Window(1));
    // Before the first window, which paints them later only if it will be told.
    crate::embedded::wake_with(sender(&proxy, To::Last));
    let app = create(em.clone(), dark.unwrap_or(false));
    let outside = sender(&proxy, To::Last);
    listen(outside.clone());
    crate::platform::external_documents(outside);
    let ends = sender(&proxy, To::Last);
    crate::platform::told_to_end(move || ends(Event::End));
    if dark.is_none() {
        let em = em.clone();
        std::thread::spawn(move || {
            if let Some(o) = crate::system_theme() {
                em(Event::Dark(o))
            }
        });
    }
    let clipboard = Rc::default();
    let program = app.program();
    let mut f = Frame::new(1, app, em, Rc::clone(&clipboard), start);
    f.measure = std::env::var_os("RUSTYOFFICE_MEASURE").or_else(|| std::env::var_os("OFICINA_MEDIR")).map(|_| start);
    let primary = f.primary.clone();
    let mut s = Shell { frames: vec![f], next: 2, turn: 1, program, fronting: None, agreed: false, reopening: None, clipboard, primary, connected: false, proxy, socket };
    let r = event_loop.run_app(&mut s).map_err(|e| e.to_string());
    if r.is_ok() {
        s.leave();
    }
    crate::updates::install::wait(AT_THE_END);
    r
}

impl<P: Screen> Frame<P> {
    fn new(number: u64, app: P, sender: EventSender, clipboard: Rc<RefCell<crate::platform::Clipboard>>, now: Instant) -> Frame<P> {
        Frame {
            number,
            app,
            sender,
            awake: None,
            showing: false,
            window: None,
            clipboard,
            mods: Mods::default(),
            mouse: (-1., -1.),
            click: (now, (-9., -9.), 0),
            button: false,
            cursor: CursorIcon::Default,
            title: String::new(),
            dropped: vec![],
            measure: None,
            separate: None,
            presenter_mouse: (-1., -1.),
            min_for: 1.,
            hidden: false,
            access: None,
            access_later: true,
            native: Default::default(),
            down: Default::default(),
            tick: None,
            leaving: None,
            used: 0,
            primary: Default::default(),
            primary_there: None,
        }
    }
}

impl<P: Screen> Shell<P> {
    /// The window something is for, if it is still open.
    fn find(&mut self, to: To) -> Option<&mut Frame<P>> {
        let last = self.frames.iter().max_by_key(|f| f.used)?.number;
        self.frames.iter_mut().find(|f| match to {
            To::Window(n) => f.number == n,
            To::Last => f.number == last,
            To::Surface(s) => f.window.as_ref().and_then(|(w, _)| crate::platform::surface(w)) == Some(s),
        })
    }
    /// Listens to the clipboard and to files dropped, once there is a connection to the desktop.
    fn connect(&mut self, e: &ActiveEventLoop) {
        if std::mem::replace(&mut self.connected, true) {
            return;
        }
        let Some((w, _)) = self.frames.first().and_then(|f| f.window.as_ref()) else { return };
        self.clipboard.borrow_mut().connect(e, w, sender(&self.proxy, To::Last));
        #[cfg(all(unix, not(target_os = "macos")))]
        crate::platform::outlive_x11(e);
        let p = self.proxy.clone();
        crate::platform::listen_drops(e, move |s, event| {
            let _ = p.send_event(Sent { to: To::Surface(s), event });
        });
    }
}

impl<P: Screen> Shell<P> {
    /// After every event: what the windows have asked for that is not only theirs.
    fn attend(&mut self, e: &ActiveEventLoop) {
        loop {
            // First, so that whatever is decided next is decided with what is open now.
            self.frames.iter().for_each(|f| f.app.publish());
            if let Some((n, o)) = self.frames.iter_mut().find_map(|f| Some((f.number, f.leaving.take()?))) {
                match o {
                    WindowCommand::CloseWindow => self.close(e, n),
                    WindowCommand::Leave => {
                        // Of the last time that somebody wanted to quit, not of one that was left halfway.
                        self.reopening = crate::updates::take_reopen();
                        self.frames.iter_mut().for_each(|f| f.app.forget_answers());
                        self.quit(e, n);
                    }
                    _ => self.quit(e, n),
                }
                if self.agreed {
                    return;
                }
                continue;
            }
            let asks = self.program.as_ref().map(|p| p.asked()).unwrap_or_default();
            if asks.is_empty() {
                return;
            }
            for a in asks {
                match a {
                    Ask::New => {
                        self.open(e);
                    }
                    Ask::Place(to, m) => {
                        let from = m.from;
                        let to = to.filter(|n| self.frames.iter().any(|f| f.number == *n)).or_else(|| self.open(e));
                        if place(&mut self.frames, |f| (f.number, &mut f.app), to, m) {
                            // Its last one: a window without documents is of no use beside the others.
                            if let Some(f) = self.find(To::Window(from)).filter(|f| f.app.empty()) {
                                f.leaving = Some(WindowCommand::CloseWindow);
                            }
                            to.into_iter().for_each(|n| self.front(n));
                        }
                        self.frames.iter().for_each(Frame::redraw);
                    }
                    Ask::Show(n) => self.front(n),
                    Ask::Tell(n, ev) => {
                        if let Some(f) = self.find(To::Window(n)) {
                            let o = f.app.handle_event(ev);
                            f.run_request(e, o);
                        }
                        self.front(n);
                    }
                    Ask::Settings(from) => self.frames.iter_mut().filter(|f| f.number != from).for_each(|f| {
                        f.app.settings_changed();
                        f.redraw();
                    }),
                    Ask::Dark(on) => self.frames.iter_mut().for_each(|f| {
                        f.app.handle_event(Event::Dark(on));
                        f.redraw();
                    }),
                }
            }
        }
    }
    /// Another window. If there cannot be one, the others go on.
    fn open(&mut self, e: &ActiveEventLoop) -> Option<u64> {
        let number = self.next;
        let em = sender(&self.proxy, To::Window(number));
        let app = self.find(To::Last).and_then(|f| f.app.another(number, em.clone()))?;
        let mut f = Frame::new(number, app, em, self.clipboard.clone(), Instant::now());
        if let Err(m) = f.open_window(e) {
            eprintln!("{}: {}", f.app.id(), trf!("no se puede crear la ventana: {}", m));
            return None;
        }
        self.next += 1;
        self.turn += 1;
        f.used = self.turn;
        f.primary = self.primary.clone();
        self.frames.push(f);
        Some(number)
    }
    /// Closes a window that has nothing left to ask; with the last one, the program.
    fn close(&mut self, e: &ActiveEventLoop, n: u64) {
        if self.frames.len() < 2 {
            (self.agreed, self.reopening) = (true, None);
            return e.exit();
        }
        let Some(i) = self.frames.iter().position(|f| f.number == n) else { return };
        let mut f = self.frames.remove(i);
        f.app.close_down();
        // Before the window it listens to.
        f.access = None;
        drop(f);
        crate::platform::release_memory();
    }
    /// Asks each window, from this one on, and quits when none has anything to say. The one that
    /// asks comes forward; its answer comes back here.
    fn quit(&mut self, e: &ActiveEventLoop, first: u64) {
        let i = self.frames.iter().position(|f| f.number == first).unwrap_or(0);
        let asks = who_asks(&mut self.frames, i, |f| &mut f.app);
        let Some(f) = asks.map(|i| &self.frames[i]) else {
            self.agreed = true;
            return e.exit();
        };
        let n = f.number;
        f.redraw();
        if n != first {
            self.front(n);
        }
    }
    /// Brings a window forward. On Wayland that takes a token of the one in use; without it, or if
    /// the compositor does not agree, the window only asks for attention.
    fn front(&mut self, n: u64) {
        let from = self.frames.iter().find(|f| f.number != n && f.window.as_ref().is_some_and(|(w, _)| w.has_focus()));
        let serial = from.and_then(|f| f.window.as_ref()).and_then(|(w, _)| crate::platform::token_for_another(w));
        self.turn += 1;
        let turn = self.turn;
        let Some(f) = self.find(To::Window(n)) else { return };
        f.used = turn;
        f.come_forward(serial.is_none());
        self.fronting = serial.map(|s| (s, n));
    }
    /// A token asked for in `front` arrived.
    fn token(&mut self, e: &ActiveEventLoop, serial: AsyncRequestSerial, token: &winit::window::ActivationToken) -> bool {
        let Some((_, n)) = self.fronting.filter(|x| x.0 == serial) else { return false };
        self.fronting = None;
        if let Some((w, _)) = self.find(To::Window(n)).and_then(|f| f.window.as_ref()) {
            crate::platform::activation(e, w, token.clone().into_raw());
        }
        true
    }
}

impl<P: Screen> ApplicationHandler<Sent> for Shell<P> {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        for f in &mut self.frames {
            if let Err(m) = f.open_window(e) {
                eprintln!("{}: {}", f.app.id(), trf!("no se puede crear la ventana: {}", m));
                std::process::exit(1);
            }
        }
        self.connect(e);
        self.attend(e);
    }
    fn user_event(&mut self, e: &ActiveEventLoop, s: Sent) {
        // What is not saved is copied in `exiting`.
        if let Event::End = s.event {
            return e.exit();
        }
        // The dictionaries are of all the windows.
        if let Event::Painted = s.event {
            return self.frames.iter_mut().for_each(|f| f.user_event(e, Event::Painted));
        }
        if let Event::Spelling = s.event {
            return self.frames.iter_mut().for_each(|f| f.user_event(e, Event::Spelling));
        }
        let home = s.event.tab().and_then(|t| self.program.as_ref()?.home(t));
        let to = home.map_or(s.to, To::Window);
        let to = match &s.event {
            // What had been asked in a window that has closed since: files to open, and files made
            // that have to be removed.
            Event::Open(_) | Event::Pdf(..) if self.find(to).is_none() => To::Last,
            // Whoever selected it answers.
            #[cfg(all(unix, not(target_os = "macos")))]
            Event::PrimaryRequested if self.primary.get() != 0 => To::Window(self.primary.get()),
            _ => to,
        };
        if let Some(f) = self.find(to) {
            f.user_event(e, s.event)
        }
        self.attend(e);
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        if let WindowEvent::ActivationTokenDone { serial, token } = &ev {
            if self.token(e, *serial, token) {
                return;
            }
        }
        let middle = matches!(ev, WindowEvent::MouseInput { button: MouseButton::Middle, state: ElementState::Pressed, .. });
        let owner = self.primary.get();
        let there = if middle && self.clipboard.borrow().owns_primary() { self.frames.iter_mut().find(|f| f.number == owner && !f.has_window(id)).and_then(|f| f.app.primary_text()) } else { None };
        let Some(f) = self.frames.iter_mut().find(|f| f.has_window(id)) else { return };
        f.primary_there = there;
        if let WindowEvent::Focused(true) = ev {
            self.turn += 1;
            f.used = self.turn;
            // On a Mac the menu bar is that of the window in use.
            f.native.forget_menu();
        }
        f.window_event(e, id, ev);
        self.attend(e);
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        // Idle means no timer at all; the presenter console asks for one tick a second.
        let next = self.frames.iter_mut().filter_map(|f| f.settle(e)).min();
        self.attend(e);
        if crate::platform::THROUGH_WINDOW {
            crate::platform::set_unsaved(self.frames.iter().any(|f| f.app.unsaved()));
        }
        e.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
    fn new_events(&mut self, _: &ActiveEventLoop, c: StartCause) {
        if let StartCause::ResumeTimeReached { requested_resume, .. } = c {
            self.frames.iter_mut().filter(|f| f.tick.is_some_and(|t| t <= requested_resume)).for_each(Frame::wake);
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        end(self.frames.iter_mut().map(|f| &mut f.app), self.agreed);
        crate::file_lock::finish();
        crate::ui::wait_for_the_last();
        if let Some(r) = &self.socket {
            let _ = std::fs::remove_file(r);
        }
        // Ends before the connection the other threads use is closed.
        self.clipboard.borrow_mut().release();
        if crate::updates::install::busy() || self.reopening.is_some() || crate::platform::waits_at_exit() {
            // It takes a while: no window stays there without anybody that answers.
            // The documents are left as they are: closing them would remove the copies of what is not saved.
            for f in &mut self.frames {
                (f.awake, f.access) = (None, None);
                (f.separate, f.window) = (None, None);
            }
            // Wayland only takes them away when the connection is closed, once this returns.
            if cfg!(all(unix, not(target_os = "macos"))) {
                return;
            }
        }
        self.leave();
    }
}
impl<P: Screen> Shell<P> {
    /// The last thing: everything is saved, and nobody answers any more for this program.
    fn leave(&mut self) -> ! {
        crate::updates::install::wait(AT_THE_END);
        if let Some(r) = self.reopening.take().filter(|_| self.agreed) {
            r.open();
        }
        crate::platform::at_exit();
        std::process::exit(0)
    }
}

/// The first window, from `i` on, with something to ask before the program quits.
pub(crate) fn who_asks<T, P: Screen>(v: &mut [T], i: usize, app: impl Fn(&mut T) -> &mut P) -> Option<usize> {
    let n = v.len();
    (0..n).map(|k| (i + k) % n).find(|k| app(&mut v[*k]).quit() != Some(WindowCommand::Quit))
}
/// A tab goes to a window, or back to the one it was in. Returns whether it went.
pub(crate) fn place<T, P: Screen>(v: &mut [T], app: impl Fn(&mut T) -> (u64, &mut P), to: Option<u64>, m: Box<Moved>) -> bool {
    let from = m.from;
    let m = match v.iter_mut().map(&app).find(|a| Some(a.0) == to) {
        Some(a) => a.1.receive(m),
        None => Err(m),
    };
    let Err(m) = m else { return true };
    if let Some(a) = v.iter_mut().map(app).find(|a| a.0 == from) {
        a.1.tab_back(m)
    }
    false
}
/// What has no copy yet: the window and the tab.
pub(crate) fn last_seen_first<P: Screen>(v: &[&mut P]) -> Vec<(usize, u64)> {
    let mut q: Vec<_> = v.iter().enumerate().flat_map(|(k, p)| p.uncopied().into_iter().map(move |(t, id)| (t, k, id))).collect();
    q.sort_by_key(|x| std::cmp::Reverse(x.0));
    q.into_iter().map(|(_, k, id)| (k, id)).collect()
}
/// The program ends with these windows. The recovery copies only go if everything was asked
/// (`agreed`) or none has anything unsaved: the Dock of a Mac quits without asking.
pub(crate) fn end<'a, P: Screen + 'a>(windows: impl Iterator<Item = &'a mut P>, agreed: bool) {
    let mut v: Vec<&mut P> = windows.collect();
    let all = agreed || !v.iter().any(|p| p.unsaved());
    // Nobody has been asked, and there may be little time: first of all, what was being worked on.
    if !all {
        last_seen_first(&v).into_iter().for_each(|(k, id)| v[k].copy_now(id));
    }
    v.iter_mut().for_each(|p| p.finish(all));
    v.iter_mut().for_each(|p| p.flush());
}

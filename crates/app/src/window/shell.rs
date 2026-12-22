//! The windows of a program: one process and one event loop for all of them. `Shell` keeps what
//! there is only one of (the clipboard, the socket that receives files, the recovery copies on
//! exit) and takes each event to its window.
use super::*;
use std::sync::{Arc, Mutex};
use winit::application::ApplicationHandler;
use winit::event::StartCause;
use winit::event_loop::{ControlFlow, EventLoop, EventLoopProxy};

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

struct Shell<P: Screen> {
    frames: Vec<Frame<P>>,
    /// Number of the window used last.
    last: u64,
    clipboard: Rc<RefCell<crate::platform::Clipboard>>,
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
    let event_loop = crate::platform::prepare_event_loop(&mut b).build().map_err(|e| format!("no hay escritorio gráfico: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let em = sender(&proxy, To::Window(1));
    let app = create(em.clone(), dark.unwrap_or(false));
    let outside = sender(&proxy, To::Last);
    listen(outside.clone());
    crate::platform::external_documents(outside);
    if dark.is_none() {
        let em = em.clone();
        std::thread::spawn(move || {
            if let Some(o) = crate::system_theme() {
                em(Event::Dark(o))
            }
        });
    }
    let clipboard = Rc::default();
    let mut f = Frame::new(1, app, em, Rc::clone(&clipboard), start);
    f.measure = std::env::var_os("RUSTYOFFICE_MEASURE").or_else(|| std::env::var_os("OFICINA_MEDIR")).map(|_| start);
    let mut s = Shell { frames: vec![f], last: 1, clipboard, connected: false, proxy, socket };
    event_loop.run_app(&mut s).map_err(|e| e.to_string())
}

impl<P: Screen> Frame<P> {
    fn new(number: u64, app: P, sender: EventSender, clipboard: Rc<RefCell<crate::platform::Clipboard>>, now: Instant) -> Frame<P> {
        Frame {
            number,
            app,
            sender,
            awake: None,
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
            hidden: false,
            access: None,
            access_later: true,
            native: Default::default(),
            tick: None,
        }
    }
}

impl<P: Screen> Shell<P> {
    /// The window something is for, if it is still open.
    fn find(&mut self, to: To) -> Option<&mut Frame<P>> {
        let last = self.last;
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
        let p = self.proxy.clone();
        crate::platform::listen_drops(e, move |s, event| {
            let _ = p.send_event(Sent { to: To::Surface(s), event });
        });
    }
}

impl<P: Screen> ApplicationHandler<Sent> for Shell<P> {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        self.frames.iter_mut().for_each(|f| f.open_window(e));
        self.connect(e);
    }
    fn user_event(&mut self, e: &ActiveEventLoop, s: Sent) {
        if let Some(f) = self.find(s.to) {
            f.user_event(e, s.event)
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        let Some(f) = self.frames.iter_mut().find(|f| f.has_window(id)) else { return };
        if let WindowEvent::Focused(true) = ev {
            self.last = f.number;
        }
        f.window_event(e, id, ev)
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        // Idle means no timer at all; the presenter console asks for one tick a second.
        let next = self.frames.iter_mut().filter_map(|f| f.settle(e)).min();
        e.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
    fn new_events(&mut self, _: &ActiveEventLoop, c: StartCause) {
        if let StartCause::ResumeTimeReached { requested_resume, .. } = c {
            self.frames.iter_mut().filter(|f| f.tick.is_some_and(|t| t <= requested_resume)).for_each(Frame::wake);
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        end(self.frames.iter_mut().map(|f| &mut f.app));
        if let Some(r) = &self.socket {
            let _ = std::fs::remove_file(r);
        }
        // Ends before the connection the other threads use is closed.
        self.clipboard.borrow_mut().release();
        crate::platform::at_exit();
        std::process::exit(0);
    }
}

/// The program ends with these windows. The recovery copies only go if none has anything unsaved:
/// the Dock of a Mac quits without asking.
pub(crate) fn end<'a, P: Screen + 'a>(windows: impl Iterator<Item = &'a mut P>) {
    let mut v: Vec<&mut P> = windows.collect();
    let all = !v.iter().any(|p| p.unsaved());
    v.iter_mut().for_each(|p| p.finish(all));
    v.iter_mut().for_each(|p| p.flush());
}

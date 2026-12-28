//! Connects the application with the window, the keyboard and the clipboard.
use crate::ui::{App, Cursor, EventSender, Event, Mods, WindowCommand, Key};
use crate::ui::moving::Moved;
use crate::ui::windows::{Ask, Program};
use crate::launcher::Launcher;
use std::num::NonZeroU32;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::window::{CursorIcon, UserAttentionType, Window, WindowId};
use crate::component::Component;
use crate::screens::{Preference, ScreenInfo};

/// Files slides are taken from; those from `OUTLINES` on have presentations.
const SLIDES_FROM: &[&str] = &["txt", "md", "docx", "odt", "doc", "rtf", "pptx", "pptm", "ppsx", "potx", "ppt", "pps", "odp", "otp", "fodp", "odg"];
const OUTLINES: usize = 6;

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;
mod x11;
mod access;
mod native;
mod drops;
mod shell;
mod typed;
pub use shell::{component, launcher};
#[cfg(test)]
pub(crate) use shell::{end, place, who_asks};
#[cfg(test)]
pub(crate) use shell::last_seen_first;

/// What the window shows: a component with its tabs, or the launcher.
pub trait Screen {
    /// Wayland app_id and WM_CLASS: the desktop groups windows by it.
    fn id(&self) -> &'static str;
    /// Initial and minimum size, in logical pixels.
    fn size(&self) -> ((f64, f64), (f64, f64));
    fn paint(&mut self, px: &mut [u32], w: usize, h: usize, e: f32);
    fn partial(&self) -> bool;
    fn title(&self) -> String;
    /// For `RUSTYOFFICE_MEASURE`: `None` while there is nothing to see; then, whether everything is ready.
    fn length(&self) -> Option<bool>;
    fn handle_event(&mut self, e: Event) -> Option<WindowCommand>;
    fn check(&mut self);
    fn move_to(&mut self, x: f32, y: f32) -> (bool, Cursor);
    fn press(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<WindowCommand>;
    fn release(&mut self, x: f32, y: f32) -> Option<WindowCommand>;
    fn press_middle(&mut self, x: f32, y: f32);
    fn right_click(&mut self, x: f32, y: f32);
    fn wheel(&mut self, dx: f64, dy: f64, m: Mods);
    /// Ctrl, Shift or Alt went down or up.
    /// Whether what is seen changes with them.
    fn modifiers(&mut self, _: Mods) -> bool {
        false
    }
    /// The window is no longer in front. Whether what is seen changes.
    fn left(&mut self) -> bool {
        false
    }
    fn key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand>;
    fn paste(&mut self, s: &str);
    fn decimal_comma(&self) -> bool;
    /// A step towards quitting: `WindowCommand::Quit` if nothing here is in the way; otherwise
    /// it has asked something.
    fn quit(&mut self) -> Option<WindowCommand>;
    /// The user closes the window.
    fn close(&mut self) -> Option<WindowCommand> {
        Some(WindowCommand::CloseWindow)
    }
    /// The user wants to quit: what was answered another time does not count.
    fn forget_answers(&mut self) {}
    /// Its first picture is on the screen.
    fn shown(&mut self) {}
    /// It closes, and the program goes on without it.
    fn close_down(&mut self) {}
    /// A window more, with this number.
    fn another(&self, _window: u64, _sender: EventSender) -> Option<Self>
    where
        Self: Sized,
    {
        None
    }
    /// What the windows share, for those that can be several.
    fn program(&self) -> Option<Rc<Program>> {
        None
    }
    /// Tells the others what it has open.
    fn publish(&self) {}
    /// A tab that comes from another window. It is given back if this one cannot have it now.
    fn receive(&mut self, m: Box<Moved>) -> Result<(), Box<Moved>> {
        Err(m)
    }
    /// The same tab, that could not go after all.
    fn tab_back(&mut self, _: Box<Moved>) {}
    /// Another window changed the preferences.
    fn settings_changed(&mut self) {}
    /// It has no document open.
    fn empty(&self) -> bool {
        false
    }
    /// The program ends, and `all` says that no window has anything unsaved: what was kept in
    /// case it ended badly goes.
    fn finish(&mut self, _all: bool) {}
    /// What would be lost and has no copy as it is now: when it was last in view, and its number.
    fn uncopied(&self) -> Vec<(Option<Instant>, u64)> {
        vec![]
    }
    fn copy_now(&mut self, _tab: u64) {}
    /// On exit: drops the documents before closing the connection.
    fn flush(&mut self);
    /// The token requested with `WindowCommand::ActivationToken` is here (or cannot be had).
    fn with_token(&mut self) -> Option<WindowCommand> {
        None
    }
    /// A named command from `--script` (`o:templates`…).
    fn order(&mut self, _: &str) -> Option<WindowCommand> {
        None
    }
    /// If the last one is not among those there are here, the names of these.
    fn unknown_order(&mut self) -> Option<Vec<String>> {
        Some(vec![])
    }
    /// Pastes from the clipboard, choosing among the formats it has.
    fn paste_from(&mut self, c: &mut dyn crate::clip::Source) {
        if let Some(s) = c.text() {
            self.paste(&s)
        }
    }
    /// What was just copied besides its text, made only when another program asks for it.
    fn take_extra(&mut self) -> Option<std::sync::Arc<dyn crate::clip::Render>> {
        None
    }
    /// The slide show got (or lost) its own window on another screen.
    fn separate_show(&mut self, _si: bool) {}
    fn paint_separate(&mut self, _px: &mut [u32], _w: usize, _h: usize, _e: f32) {}
    fn separate_incomplete(&self) -> bool {
        false
    }
    fn move_separate(&mut self, _x: f32, _y: f32) -> bool {
        false
    }
    fn click_separate(&mut self, _x: f32, _y: f32, _right: bool, _ctrl: bool) -> Option<WindowCommand> {
        None
    }
    fn wheel_separate(&mut self, _dy: f64) {}
    /// Each step of the wheel that comes now is a notch, whatever its size.
    fn wheel_by_notches(&mut self, _: bool) {}
    fn release_separate(&mut self) {}
    fn finish_show(&mut self) -> Option<WindowCommand> {
        None
    }
    /// A slide show goes on.
    fn shows(&self) -> bool {
        false
    }
    /// Hide the pointer over the slide show.
    fn cursor_hidden(&self) -> bool {
        false
    }
    /// When to wake up by itself (the presenter clock, hiding the pointer); `None` is never.
    fn next_tick(&self) -> Option<Instant> {
        None
    }
    /// What had to wait until the pointer stayed where it is; the pointer that applies, if it was so.
    fn rested(&mut self) -> Option<Cursor> {
        None
    }
    /// The show and the console are to swap screens.
    fn take_change(&mut self) -> bool {
        false
    }
    /// A window order the show decided by itself (a preview starting or ending).
    fn show_command(&mut self) -> Option<WindowCommand> {
        None
    }
    /// PRIMARY selection, see `ui/clipboard.rs`.
    fn has_text_selection(&mut self) -> bool {
        false
    }
    fn primary_text(&mut self) -> Option<String> {
        None
    }
    fn place_for_primary_paste(&mut self, _x: f32, _y: f32) -> bool {
        false
    }
    /// What a screen reader sees, from the last frame (`ui::access`).
    fn access_tree(&mut self) -> accesskit::TreeUpdate {
        crate::ui::access::window_only(&self.title())
    }
    /// Text being composed with an input method, and the part it marks.
    fn compose(&mut self, _text: String, _mark: Option<(usize, usize)>) {}
    /// Where the text cursor is.
    fn caret_area(&mut self) -> [f32; 4] {
        [0.; 4]
    }
    /// The keyboard is in a password.
    fn in_password(&self) -> bool {
        false
    }
    fn is_dark(&self) -> bool;
    fn is_sheet(&self) -> bool {
        false
    }
    /// There are changes that closing would lose.
    fn unsaved(&self) -> bool {
        false
    }
    /// The menu bar of a Mac, what it depends on, and what its entries do.
    fn menubar(&self) -> Vec<crate::ui::menubar::Menu> {
        crate::ui::menubar::basic(Component::from_id(self.id()).unwrap_or_default())
    }
    fn menubar_stamp(&self) -> crate::ui::menubar::Stamp {
        (crate::lang::lang() as u8, 0, 0, 0)
    }
    fn menubar_order(&mut self, o: crate::ui::menubar::Order) -> Option<WindowCommand> where Self: Sized {
        crate::ui::menubar::basic_order(self, o)
    }
    /// A screen reader pressed, focused or typed into something.
    fn access_action(&mut self, _r: accesskit::ActionRequest) -> Option<WindowCommand> {
        None
    }
}

impl Screen for App {
    fn id(&self) -> &'static str {
        self.suite.component.id()
    }
    fn size(&self) -> ((f64, f64), (f64, f64)) {
        ((1180., 800.), (420., 300.))
    }
    fn order(&mut self, s: &str) -> Option<WindowCommand> {
        if let Some(r) = self.impress_cmd(s) {
            return r;
        }
        if s.contains(" > ") {
            return self.menus_order(s);
        }
        if self.compare_cmd(s) {
            return None;
        }
        self.common_cmd(s).unwrap_or_else(|| self.calc_cmd(s))
    }
    fn unknown_order(&mut self) -> Option<Vec<String>> {
        self.no_such_order.take()
    }
    fn paint(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        App::paint(self, px, w, h, e)
    }
    fn partial(&self) -> bool {
        App::partial(self)
    }
    fn title(&self) -> String {
        App::title(self)
    }
    fn length(&self) -> Option<bool> {
        let loading = matches!(self.tabs.first().map(|p| &p.view), Some(crate::ui::View::Loading));
        (!loading).then(|| !self.is_loading())
    }
    fn handle_event(&mut self, e: Event) -> Option<WindowCommand> {
        App::handle_event(self, e)
    }
    fn check(&mut self) {
        App::check(self)
    }
    fn move_to(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let r = App::move_to(self, x, y);
        (self.updates_sign_due() || r.0, r.1)
    }
    fn press(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<WindowCommand> {
        App::press(self, x, y, m, times)
    }
    fn release(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        App::release(self, x, y)
    }
    fn press_middle(&mut self, x: f32, y: f32) {
        App::press_middle(self, x, y)
    }
    fn right_click(&mut self, x: f32, y: f32) {
        App::right_click(self, x, y)
    }
    fn modifiers(&mut self, m: Mods) -> bool {
        App::modifiers(self, m)
    }
    fn left(&mut self) -> bool {
        App::alt_forgotten(self)
    }
    fn wheel(&mut self, dx: f64, dy: f64, m: Mods) {
        App::wheel(self, dx, dy, m)
    }
    fn key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        App::key(self, k, m, text)
    }
    fn paste(&mut self, s: &str) {
        App::paste(self, s)
    }
    fn paste_from(&mut self, c: &mut dyn crate::clip::Source) {
        App::paste_from(self, c)
    }
    fn take_extra(&mut self) -> Option<std::sync::Arc<dyn crate::clip::Render>> {
        App::take_extra(self)
    }
    fn decimal_comma(&self) -> bool {
        App::decimal_comma(self)
    }
    fn quit(&mut self) -> Option<WindowCommand> {
        App::quit(self)
    }
    fn close(&mut self) -> Option<WindowCommand> {
        App::start_closing(self)
    }
    fn forget_answers(&mut self) {
        App::forget_answers(self)
    }
    fn shown(&mut self) {
        self.look_for_updates_quietly();
    }
    fn close_down(&mut self) {
        App::close_down(self);
        self.password_exit();
        self.shared_exit();
    }
    fn another(&self, window: u64, sender: EventSender) -> Option<App> {
        Some(App::another(self, window, sender))
    }
    fn program(&self) -> Option<Rc<Program>> {
        Some(self.program.clone())
    }
    fn publish(&self) {
        App::publish(self)
    }
    fn receive(&mut self, m: Box<Moved>) -> Result<(), Box<Moved>> {
        self.receive_tab(m)
    }
    fn tab_back(&mut self, m: Box<Moved>) {
        App::tab_back(self, m)
    }
    fn settings_changed(&mut self) {
        App::settings_changed(self)
    }
    fn empty(&self) -> bool {
        self.tabs.is_empty()
    }
    fn finish(&mut self, all: bool) {
        self.finish_recovery(all)
    }
    fn uncopied(&self) -> Vec<(Option<Instant>, u64)> {
        App::uncopied(self)
    }
    fn copy_now(&mut self, tab: u64) {
        App::copy_now(self, tab)
    }
    fn flush(&mut self) {
        self.password_exit();
        self.shared_exit();
        self.forget_show();
        self.tabs.clear()
    }
    fn has_text_selection(&mut self) -> bool {
        App::has_text_selection(self)
    }
    fn primary_text(&mut self) -> Option<String> {
        App::primary_text(self)
    }
    fn place_for_primary_paste(&mut self, x: f32, y: f32) -> bool {
        App::place_for_primary_paste(self, x, y)
    }
    fn separate_show(&mut self, on: bool) {
        App::separate_show(self, on)
    }
    fn paint_separate(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        App::paint_separate(self, px, w, h, e)
    }
    fn separate_incomplete(&self) -> bool {
        App::separate_incomplete(self)
    }
    fn move_separate(&mut self, x: f32, y: f32) -> bool {
        App::move_separate(self, x, y)
    }
    fn click_separate(&mut self, x: f32, y: f32, right_click: bool, ctrl: bool) -> Option<WindowCommand> {
        App::click_separate(self, x, y, right_click, ctrl)
    }
    fn release_separate(&mut self) {
        App::release_separate(self)
    }
    fn wheel_separate(&mut self, dy: f64) {
        App::wheel_separate(self, dy)
    }
    fn wheel_by_notches(&mut self, on: bool) {
        App::wheel_by_notches(self, on)
    }
    fn finish_show(&mut self) -> Option<WindowCommand> {
        App::finish_show(self)
    }
    fn shows(&self) -> bool {
        App::shows(self)
    }
    fn cursor_hidden(&self) -> bool {
        App::cursor_hidden(self)
    }
    fn next_tick(&self) -> Option<Instant> {
        App::next_tick(self)
    }
    fn rested(&mut self) -> Option<Cursor> {
        App::rested(self)
    }
    fn take_change(&mut self) -> bool {
        App::take_change(self)
    }
    fn show_command(&mut self) -> Option<WindowCommand> {
        App::show_command(self)
    }
    fn access_tree(&mut self) -> accesskit::TreeUpdate {
        App::access_tree(self)
    }
    fn compose(&mut self, text: String, mark: Option<(usize, usize)>) {
        App::compose(self, text, mark)
    }
    fn caret_area(&mut self) -> [f32; 4] {
        App::caret_area(self)
    }
    fn in_password(&self) -> bool {
        App::in_password(self)
    }
    fn is_dark(&self) -> bool {
        self.dark
    }
    fn is_sheet(&self) -> bool {
        matches!(self.view(), Some(crate::ui::View::Sheet(_)))
    }
    fn unsaved(&self) -> bool {
        App::unsaved(self)
    }
    fn menubar(&self) -> Vec<crate::ui::menubar::Menu> {
        App::menubar(self)
    }
    fn menubar_stamp(&self) -> crate::ui::menubar::Stamp {
        App::menubar_stamp(self)
    }
    fn menubar_order(&mut self, o: crate::ui::menubar::Order) -> Option<WindowCommand> {
        App::menubar_order(self, o)
    }
    fn access_action(&mut self, r: accesskit::ActionRequest) -> Option<WindowCommand> {
        App::access_action(self, r)
    }
}

/// One window: what it shows, and the state of its mouse, its keys and its screen.
struct Frame<P: Screen> {
    /// What events from other threads are addressed with (`shell::To`).
    number: u64,
    app: P,
    sender: EventSender,
    /// The screen does not go off during the show. Before the window: it goes first.
    awake: Option<crate::platform::awake::Awake>,
    /// The window was made ready for a slide show.
    showing: bool,
    window: Option<(Rc<Window>, Surface)>,
    /// The program has one, whatever the number of windows.
    clipboard: Rc<RefCell<crate::platform::Clipboard>>,
    mods: Mods,
    mouse: (f32, f32),
    click: (Instant, (f32, f32), u32),
    button: bool,
    cursor: CursorIcon,
    title: String,
    /// Files being dropped: they come one by one and go together.
    dropped: Vec<std::path::PathBuf>,
    measure: Option<Instant>,
    /// The slide show's own window on a second screen; the main one shows the presenter console.
    separate: Option<(Rc<Window>, Surface)>,
    presenter_mouse: (f32, f32),
    /// The pointer is hidden over the show.
    hidden: bool,
    /// Screen readers (`a11y`); on Linux it is made after the first frame.
    access: Option<crate::a11y::Adapter>,
    access_later: bool,
    native: native::State,
    down: typed::Down,
    /// When it asked to wake up.
    tick: Option<Instant>,
    /// What it asked for about closing it or the program.
    leaving: Option<WindowCommand>,
    /// The higher, the later it was used.
    used: u64,
    /// The window whose selection is PRIMARY, for all of them, and its text when a middle click
    /// here is about to paste it.
    primary: Rc<Cell<u64>>,
    primary_there: Option<String>,
    /// The scale of the preferences its least size is for.
    min_for: f32,
}

/// Pixels per unit of the interface: the scale of the system and that of the preferences.
fn scale_of(w: &Window) -> f32 {
    w.scale_factor() as f32 * crate::settings::ui_scale()
}
/// The least size of a window: what fits less when everything is drawn larger.
fn least((w, h): (f64, f64)) -> winit::dpi::LogicalSize<f64> {
    let k = (crate::settings::ui_scale() as f64).clamp(1., 1.5);
    winit::dpi::LogicalSize::new(w * k, h * k)
}

impl<P: Screen> Frame<P> {
    fn draw(&mut self) {
        let Some((w, s)) = &mut self.window else { return };
        let z = w.inner_size();
        let (Some(an), Some(al)) = (NonZeroU32::new(z.width), NonZeroU32::new(z.height)) else { return };
        if s.resize(an, al).is_err() {
            return;
        }
        let Ok(mut b) = s.buffer_mut() else { return };
        let scale = scale_of(w);
        self.app.paint(&mut b, z.width as usize, z.height as usize, scale);
        w.pre_present_notify();
        let _ = b.present();
        if self.app.partial() {
            w.request_redraw();
        }
        let t = self.app.title();
        if t != self.title {
            w.set_title(&t);
            self.title = t;
        }
        let ui = crate::settings::ui_scale();
        if ui != self.min_for {
            self.min_for = ui;
            w.set_min_inner_size(Some(least(self.app.size().1)));
        }
        self.access_frame();
        self.native_frame();
        if let (Some(t), Some(full)) = (self.measure, self.app.length()) {
            eprintln!("{} ms{}", t.elapsed().as_millis(), if full { " (completo)" } else { " (primer contenido)" });
            if full {
                self.measure = None;
            }
        }
    }
    fn activation(&mut self, e: &ActiveEventLoop, t: String) {
        if self.activate_x11(&t) {
            return;
        }
        let Some((w, _)) = &self.window else { return };
        if crate::platform::activation(e, w, t) {
            return;
        }
        w.request_user_attention(Some(UserAttentionType::Informational));
    }
    fn redraw(&self) {
        if let Some((w, _)) = &self.window {
            w.request_redraw();
        }
        if let Some((w, _)) = &self.separate {
            w.request_redraw();
        }
    }
    fn draw_presenter(&mut self) {
        let Some((w, s)) = &mut self.separate else { return };
        let z = w.inner_size();
        let (Some(an), Some(al)) = (NonZeroU32::new(z.width), NonZeroU32::new(z.height)) else { return };
        if s.resize(an, al).is_err() {
            return;
        }
        let Ok(mut b) = s.buffer_mut() else { return };
        self.app.paint_separate(&mut b, z.width as usize, z.height as usize, w.scale_factor() as f32);
        w.pre_present_notify();
        let _ = b.present();
        if self.app.separate_incomplete() {
            w.request_redraw();
        }
    }
    /// The screens there are, as they are told to the user.
    fn screens(e: &ActiveEventLoop) -> (Vec<winit::monitor::MonitorHandle>, Vec<ScreenInfo>) {
        let v: Vec<_> = e.available_monitors().collect();
        let told = v.iter().enumerate().map(|(i, m)| ScreenInfo::new(m.name(), i, m.size().into())).collect();
        (v, told)
    }
    /// With a second screen the show opens its own full-screen window there, and the main
    /// window becomes the presenter console; or the show is all there is, if that was chosen.
    /// Returns the screen for the main window, if it is not to stay on its own.
    fn open_presenter(&mut self, e: &ActiveEventLoop) -> Option<winit::monitor::MonitorHandle> {
        use winit::window::Fullscreen;
        let (w, _) = self.window.as_ref()?;
        let (screens, told) = Self::screens(e);
        let here = w.current_monitor().and_then(|m| screens.iter().position(|x| *x == m)).unwrap_or(0);
        let places = Preference::current().places(&told, here);
        let at = |k: Option<usize>| k.and_then(|k| screens.get(k).cloned());
        let show = at(places.show)?;
        let Some(console) = at(places.console) else { return Some(show) };
        let a = Window::default_attributes().with_title(self.app.title()).with_fullscreen(Some(Fullscreen::Borderless(Some(show.clone()))));
        let v = e.create_window(a).map_err(|e| e.to_string()).and_then(|w| {
            let w = Rc::new(w);
            let c = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
            let s = softbuffer::Surface::new(&c, w.clone()).map_err(|e| e.to_string())?;
            Ok((w, s))
        });
        if let Ok(v) = v {
            self.separate = Some(v);
            self.app.separate_show(true);
            return Some(console);
        }
        Some(show)
    }
    /// Swaps the screens of the show and of the console.
    fn swap_screens(&mut self) {
        use winit::window::Fullscreen;
        let (Some((w, _)), Some((a, _))) = (&self.window, &self.separate) else { return };
        let (m1, m2) = (w.current_monitor(), a.current_monitor());
        if let (Some(m1), Some(m2)) = (m1, m2) {
            w.set_fullscreen(Some(Fullscreen::Borderless(Some(m2))));
            a.set_fullscreen(Some(Fullscreen::Borderless(Some(m1))));
        }
    }
    fn shape_cursor(&mut self, c: Cursor) {
        let c = match c {
            Cursor::Arrow => CursorIcon::Default,
            Cursor::Hand => CursorIcon::Pointer,
            Cursor::Text => CursorIcon::Text,
            Cursor::Cell => CursorIcon::Cell,
            Cursor::ColResize => CursorIcon::ColResize,
            Cursor::RowResize => CursorIcon::RowResize,
            Cursor::Crosshair => CursorIcon::Crosshair,
        };
        if c != self.cursor {
            self.cursor = c;
            if let Some((w, _)) = &self.window {
                w.set_cursor(c);
            }
        }
    }
    /// Shows or hides the pointer over the show as the app asks.
    fn set_cursor(&mut self) {
        let o = self.app.cursor_hidden();
        if o != self.hidden {
            self.hidden = o;
            if let Some((w, _)) = self.separate.as_ref().or(self.window.as_ref()) {
                w.set_cursor_visible(!o);
            }
        }
    }
    fn run_request(&mut self, e: &ActiveEventLoop, o: Option<WindowCommand>) {
        match o {
            Some(WindowCommand::Dialog) => {
                let em = self.sender.clone();
                let c = Component::from_id(self.app.id()).unwrap_or_default();
                std::thread::spawn(move || {
                    let mut d = crate::outside::FileDialog::new().set_title(crate::lang::tr("Abrir"));
                    // Its own formats first; the rest can be chosen too and go to their component.
                    if c != Component::Office {
                        d = d.add_filter(crate::lang::tr(c.token().kinds), c.token().extensions);
                    }
                    if let Some(f) = crate::settings::documents() {
                        d = d.set_directory(f);
                    }
                    let d = d.add_filter(crate::lang::tr("Todos los documentos"), &crate::component::open_extensions()).add_filter(crate::lang::tr("Todos los archivos"), &["*"]).pick_files();
                    if let Some(v) = d {
                        em(Event::Open(v))
                    }
                });
            }
            Some(WindowCommand::Copy(s)) => {
                // The text now; the other formats (HTML, pictures, shapes) when someone asks.
                let extra = self.app.take_extra();
                if !s.is_empty() || extra.is_some() {
                    self.clipboard.borrow_mut().copy(crate::clip::Offer::new(s, extra));
                }
            }
            Some(WindowCommand::Paste) => self.app.paste_from(&mut *self.clipboard.borrow_mut()),
            Some(WindowCommand::OpenExternal(d)) => {
                let _ = crate::outside::open(std::ffi::OsStr::new(&d));
            }
            Some(WindowCommand::SaveAs { id, name, folder, pdf, purpose }) => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    let mut d = crate::outside::FileDialog::new().set_title(crate::lang::tr(if pdf { "Exportar a PDF" } else { "Guardar como" })).set_file_name(crate::platform::rules::file_name(&name, cfg!(windows)));
                    let ext = name.rsplit_once('.').map_or("", |x| x.1).to_string();
                    let filters = if matches!(purpose, crate::ui::SavePurpose::Plain) && !pdf { crate::save_filters::with_pdf(&ext) } else { crate::save_filters::of(&ext) };
                    if !filters.iter().any(|f| f.1.contains(&ext.as_str())) {
                        d = d.add_filter(crate::lang::tr("Mismo formato"), &[ext]);
                    }
                    d = filters.into_iter().fold(d, |d, (name, exts)| d.add_filter(crate::lang::tr(name), exts));
                    if let Some(c) = folder.or_else(crate::settings::documents) {
                        d = d.set_directory(c);
                    }
                    em(purpose.answer(id, d.save_file()));
                });
            }
            Some(WindowCommand::Image(id)) => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    if let Some(r) = crate::outside::FileDialog::new().set_title(crate::lang::tr("Insertar imagen")).add_filter(crate::lang::tr("Imágenes"), crate::ui::IMAGE_EXTENSIONS).pick_file() {
                        em(Event::Image(id, r))
                    }
                });
            }
            Some(WindowCommand::Media(id)) => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    if let Some(r) = crate::outside::FileDialog::new().set_title(crate::lang::tr("Insertar audio o vídeo")).add_filter(crate::lang::tr("Vídeos y sonidos"), crate::ui::MEDIA_EXTENSIONS).pick_file() {
                        em(Event::Media(id, r))
                    }
                });
            }
            Some(WindowCommand::Files(id, what)) => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    let d = crate::outside::FileDialog::new();
                    let r = match what {
                        crate::ui::FilesFor::Slides | crate::ui::FilesFor::Design | crate::ui::FilesFor::Versus => d.set_title(crate::lang::tr(match what {
                            crate::ui::FilesFor::Slides => "Importar diapositivas",
                            crate::ui::FilesFor::Versus => "Comparar con otra presentación",
                            _ => "Diseños de diapositiva",
                        })).add_filter(crate::lang::tr(if what == crate::ui::FilesFor::Slides { "Presentaciones y esquemas" } else { "Presentaciones" }), if what == crate::ui::FilesFor::Slides { SLIDES_FROM } else { &SLIDES_FROM[OUTLINES..] }).pick_file().map(|f| vec![f]),
                        crate::ui::FilesFor::Pages => d.set_title(crate::lang::tr("Insertar páginas de un archivo")).add_filter(crate::lang::tr("Dibujos y PDF"), &["odg", "otg", "fodg", "pdf"]).pick_file().map(|f| vec![f]),
                        crate::ui::FilesFor::Sheets => d.set_title(crate::lang::tr("Insertar hojas de un archivo")).add_filter(crate::lang::tr(crate::component::Component::Calc.token().kinds), crate::component::Component::Calc.token().extensions).pick_file().map(|f| vec![f]),
                        crate::ui::FilesFor::Data => d.set_title(crate::lang::tr("Traer datos de HTML o XML")).add_filter(crate::lang::tr("Páginas web y XML"), crate::file_link::DATA).add_filter(crate::lang::tr("Todos los archivos"), &["*"]).pick_file().map(|f| vec![f]),
                        crate::ui::FilesFor::Styles => {
                            let t = crate::component::Component::Writer.token();
                            d.set_title(crate::lang::tr("Cargar estilos de un archivo")).add_filter(crate::lang::tr(t.kinds), t.extensions).pick_file().map(|f| vec![f])
                        }
                        crate::ui::FilesFor::Object => d.set_title(crate::lang::tr("Elegir un archivo")).add_filter(crate::lang::tr("Todos los documentos"), &crate::component::open_extensions()).pick_file().map(|f| vec![f]),
                        crate::ui::FilesFor::Link => d.set_title(crate::lang::tr("Elegir un archivo")).pick_file().map(|f| vec![f]),
                        crate::ui::FilesFor::Documents => crate::settings::documents().map_or(d.clone(), |f| d.set_directory(f)).set_title(crate::lang::tr("Carpeta de documentos")).pick_folder().map(|f| vec![f]),
                        crate::ui::FilesFor::Parts => d.set_title(crate::lang::tr("Carpeta para los PDF")).pick_folder().map(|f| vec![f]),
                        crate::ui::FilesFor::Gallery => d.set_title(crate::lang::tr("Elegir una carpeta para la galería")).pick_folder().map(|f| vec![f]),
                        crate::ui::FilesFor::Agents => d.set_title(crate::lang::tr("Carpetas para el agente")).pick_folders(),
                        crate::ui::FilesFor::Album => d.set_title(crate::lang::tr("Álbum de fotos")).add_filter(crate::lang::tr("Imágenes"), crate::ui::IMAGE_EXTENSIONS).pick_files(),
                    };
                    if let Some(r) = r {
                        em(Event::Files(id, what, r))
                    }
                });
            }
            Some(WindowCommand::Certificate { id, folder }) => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    let d = crate::outside::FileDialog::new().set_title(crate::lang::tr("Elegir el certificado")).add_filter(crate::lang::tr("Certificados PKCS #12"), &["p12", "pfx"]);
                    if let Some(r) = folder.map_or(d.clone(), |f| d.set_directory(f)).pick_file() {
                        em(Event::Signatures(id, crate::ui::signing::Message::Certificate(r)))
                    }
                });
            }
            Some(WindowCommand::Sound(id)) => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    if let Some(r) = crate::outside::FileDialog::new().set_title(crate::lang::tr("Elegir un sonido")).add_filter(crate::lang::tr("Sonidos WAV"), &["wav"]).pick_file() {
                        em(Event::Media(id, r))
                    }
                });
            }
            Some(WindowCommand::Fullscreen(b)) => {
                self.showing = b;
                let mut screen = None;
                if b && self.separate.is_none() {
                    screen = self.open_presenter(e);
                } else if !b && self.separate.take().is_some() {
                    self.hidden = false;
                }
                if !b {
                    self.awake = None;
                }
                if let Some((w, _)) = &self.window {
                    if b && self.awake.is_none() {
                        self.awake = crate::platform::awake::keep(w);
                    }
                    w.set_fullscreen(b.then_some(winit::window::Fullscreen::Borderless(screen)));
                    if !b {
                        w.set_cursor_visible(true);
                    }
                }
            }
            Some(WindowCommand::WindowShow) => {
                self.showing = true;
                if self.separate.take().is_some() {
                    self.app.separate_show(false);
                    self.hidden = false;
                }
                if let Some((w, _)) = &self.window {
                    if self.awake.is_none() {
                        self.awake = crate::platform::awake::keep(w);
                    }
                    w.set_fullscreen(None);
                }
            }
            Some(WindowCommand::WholeScreen(b)) => {
                if let Some((w, _)) = &self.window {
                    w.set_fullscreen(b.then_some(winit::window::Fullscreen::Borderless(None)));
                }
            }
            Some(WindowCommand::Compare { id, task, folder }) => crate::ui::compare_dialog(id, task, folder, self.sender.clone()),
            Some(WindowCommand::Merge(p)) => crate::ui::merge_dialog(p, self.sender.clone()),
            // It concerns the other windows too: the shell sees to it next.
            Some(o @ (WindowCommand::Leave | WindowCommand::Quit | WindowCommand::CloseWindow)) => self.leaving = Some(o),
            Some(WindowCommand::ActivationToken) => {
                // The answer arrives in `ActivationTokenDone`.
                if self.window.as_ref().is_none_or(|(w, _)| !crate::platform::request_token(w)) {
                    let o = self.app.with_token();
                    return self.run_request(e, o);
                }
            }
            None => {}
        }
        if self.app.take_change() {
            self.swap_screens();
        }
        if crate::screens::take_ask() {
            crate::screens::set_known(Self::screens(e).1);
        }
        self.set_cursor();
        self.redraw();
    }
}

impl<P: Screen> Frame<P> {
    /// Pointer and window events of the show's own window. False for the keyboard, which goes
    /// through the main path.
    fn presenter_event(&mut self, e: &ActiveEventLoop, ev: &WindowEvent) -> bool {
        let scale = self.separate.as_ref().map_or(1., |v| v.0.scale_factor() as f32);
        match ev {
            WindowEvent::RedrawRequested => self.draw_presenter(),
            WindowEvent::CloseRequested => {
                let o = self.app.finish_show();
                self.run_request(e, o);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.redraw(),
            WindowEvent::CursorMoved { position: p, .. } => {
                if self.app.move_separate(p.x as f32 / scale, p.y as f32 / scale) {
                    self.redraw();
                }
                self.set_cursor();
                self.presenter_mouse = (p.x as f32 / scale, p.y as f32 / scale);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                let (x, y) = self.presenter_mouse;
                let o = match button {
                    MouseButton::Left => self.app.click_separate(x, y, false, self.mods.ctrl),
                    MouseButton::Right => self.app.click_separate(x, y, true, false),
                    _ => None,
                };
                self.run_request(e, o);
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                self.app.release_separate();
                self.redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (_, dy) = self.scrolled(delta, scale);
                self.app.wheel_separate(dy);
                self.run_request(e, None);
            }
            WindowEvent::KeyboardInput { .. } | WindowEvent::ModifiersChanged(_) => return false,
            _ => {}
        }
        true
    }
}

impl<P: Screen> Frame<P> {
    /// Makes the window, if it has none yet.
    fn open_window(&mut self, e: &ActiveEventLoop) -> Result<(), String> {
        if self.window.is_some() {
            return Ok(());
        }
        let ((w, h), least_size) = self.app.size();
        self.min_for = crate::settings::ui_scale();
        let id = self.app.id();
        let a = Window::default_attributes()
            .with_title(self.app.title())
            .with_inner_size(winit::dpi::LogicalSize::new(w, h))
            .with_min_inner_size(least(least_size));
        // Window name and the launcher's token, depending on the system.
        let a = crate::a11y::attributes(crate::platform::attributes(a, e, id));
        let s = e.create_window(a).map_err(|e| e.to_string()).and_then(|w| {
            let w = Rc::new(w);
            let c = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
            let s = softbuffer::Surface::new(&c, w.clone()).map_err(|e| e.to_string())?;
            Ok((w, s))
        });
        let v = s?;
        crate::platform::before_showing(&v.0);
        self.access = crate::a11y::before_showing(e, &v.0, &self.sender);
        self.access_later = self.access.is_none();
        self.window = Some(v);
        self.redraw();
        Ok(())
    }
    fn user_event(&mut self, e: &ActiveEventLoop, ev: Event) {
        if let Event::Activate(t) = ev {
            self.activation(e, t);
            return;
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Event::PrimaryRequested = ev {
            return self.answer_primary();
        }
        if let Event::Access(r) = ev {
            return self.access_request(e, r);
        }
        if let Event::Menu(o) = ev {
            let o = self.app.menubar_order(o);
            return self.run_request(e, o);
        }
        if let Event::Typed(s) = ev {
            return self.write(e, &s);
        }
        if let Event::Quit = ev {
            return self.run_request(e, Some(WindowCommand::Leave));
        }
        if matches!(&ev, Event::Dropped(..)) || matches!(&ev, Event::Open(v) if !crate::embedded::only_returned(v)) {
            self.come_forward(true);
        }
        // Said in the points of the window (Wayland); the interface may be drawn larger.
        let ev = match ev {
            Event::Dropped(v, Some((x, y))) => {
                let k = crate::settings::ui_scale();
                Event::Dropped(v, Some((x / k, y / k)))
            }
            ev => ev,
        };
        let o = self.app.handle_event(ev);
        self.run_request(e, o);
    }
    /// `notice`: asks for attention if it does not get the focus.
    fn come_forward(&self, notice: bool) {
        let Some((w, _)) = &self.window else { return };
        // A minimised window takes no focus.
        if w.is_minimized() == Some(true) {
            w.set_minimized(false);
        }
        w.focus_window();
        if notice && !w.has_focus() {
            w.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
    /// Everything that had arrived is dealt with. When to wake up by itself, if ever.
    fn settle(&mut self, e: &ActiveEventLoop) -> Option<Instant> {
        self.give_dropped(e);
        if let Some(o) = self.app.show_command() {
            self.run_request(e, Some(o));
        }
        // It ended in the middle of something else, as quitting.
        if self.showing && !self.app.shows() {
            self.run_request(e, Some(WindowCommand::Fullscreen(false)));
            self.redraw();
        }
        self.tick = self.app.next_tick();
        self.tick
    }
    /// The time it had asked for has come.
    fn wake(&mut self) {
        if let Some(c) = self.app.rested() {
            self.shape_cursor(c);
        }
        self.set_cursor();
        // Also the show on its own screen: a slide may go on by itself.
        self.redraw();
    }
    /// Whether the event is for this window, or for that of its slide show.
    fn has_window(&self, id: WindowId) -> bool {
        [&self.window, &self.separate].into_iter().flatten().any(|(w, _)| w.id() == id)
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        if self.separate.as_ref().is_some_and(|a| a.0.id() == id) && self.presenter_event(e, &ev) {
            return;
        }
        if let (Some(a), Some((w, _))) = (&mut self.access, &self.window) {
            a.process_event(w, &ev);
        }
        let scale = self.window.as_ref().map_or(1., |v| scale_of(&v.0));
        let Some(ev) = self.native_event(e, ev) else { return };
        match ev {
            WindowEvent::CloseRequested => {
                let o = self.app.close();
                self.run_request(e, o);
            }
            WindowEvent::Focused(true) => {
                self.app.check();
                self.redraw();
            }
            WindowEvent::Focused(false) => {
                self.down.forget();
                if self.app.left() {
                    self.redraw();
                }
            }
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::ActivationTokenDone { token, .. } => {
                // The window that opens, or the one that receives the files, will use it to come to the front.
                crate::platform::token_received(token);
                let o = self.app.with_token();
                self.run_request(e, o);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.redraw(),
            WindowEvent::DroppedFile(p) => {
                self.dropped.push(p);
            }
            // Windows, macOS and X11 say when files are dragged over; Wayland goes through `dnd`.
            WindowEvent::HoveredFile(_) | WindowEvent::HoveredFileCancelled => {
                self.app.handle_event(Event::Dragging(matches!(ev, WindowEvent::HoveredFile(_))));
                self.redraw();
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.native.held = s;
                self.mods = Mods { ctrl: crate::platform::ctrl(s), shift: s.shift_key(), alt: s.alt_key() };
                if self.app.modifiers(self.mods) {
                    self.redraw();
                }
            }
            WindowEvent::CursorMoved { position: p, .. } => {
                self.mouse = (p.x as f32 / scale, p.y as f32 / scale);
                let (paints, c) = self.app.move_to(self.mouse.0, self.mouse.1);
                self.shape_cursor(c);
                if paints {
                    self.redraw();
                }
                self.set_cursor();
            }
            WindowEvent::CursorLeft { .. } => {
                if !self.button && self.app.move_to(-1., -1.).0 {
                    self.redraw();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = self.mouse;
                let button = self.native.button(button, state);
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) => {
                        let (t, p, n) = self.click;
                        let double_click = t.elapsed() < Duration::from_millis(400) && (p.0 - x).abs() < 4. && (p.1 - y).abs() < 4.;
                        self.click = (Instant::now(), (x, y), if double_click { n % 3 + 1 } else { 1 });
                        self.button = true;
                        let o = self.app.press(x, y, self.mods, self.click.2);
                        self.run_request(e, o);
                    }
                    (MouseButton::Left, ElementState::Released) => {
                        self.button = false;
                        let o = self.app.release(x, y);
                        self.run_request(e, o);
                        self.selection_changed();
                    }
                    (MouseButton::Middle, ElementState::Pressed) => {
                        if !self.paste_primary(x, y) {
                            self.app.press_middle(x, y);
                        }
                        self.redraw();
                    }
                    (MouseButton::Right, ElementState::Pressed) => {
                        self.app.right_click(x, y);
                        self.redraw();
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = self.scrolled(&delta, scale);
                self.app.wheel(dx, dy, self.mods);
                self.redraw();
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                if !self.down.types(event.physical_key, event.state, is_synthetic, event.repeat) {
                    return;
                }
                let k = match &event.logical_key {
                    WinitKey::Named(n) => match n {
                        NamedKey::ArrowLeft => Key::Left,
                        NamedKey::ArrowRight => Key::Right,
                        NamedKey::ArrowUp => Key::Up,
                        NamedKey::ArrowDown => Key::Down,
                        NamedKey::PageUp => Key::PageUp,
                        NamedKey::PageDown => Key::PageDown,
                        NamedKey::Home => Key::Home,
                        NamedKey::End => Key::End,
                        NamedKey::Enter => Key::Enter,
                        NamedKey::Escape => Key::Esc,
                        NamedKey::Backspace => Key::Backspace,
                        NamedKey::Delete => Key::Delete,
                        NamedKey::Tab => Key::Tab,
                        NamedKey::F1 => Key::F1,
                        NamedKey::F2 => Key::F2,
                        NamedKey::F4 => Key::F4,
                        NamedKey::F3 => Key::F3,
                        NamedKey::F5 => Key::F5,
                        NamedKey::F7 => Key::F7,
                        NamedKey::F8 => Key::F8,
                        NamedKey::F9 => Key::F9,
                        NamedKey::F10 => Key::F10,
                        NamedKey::F6 => Key::F6,
                        NamedKey::ContextMenu => Key::ContextMenu,
                        NamedKey::F11 => Key::F11,
                        NamedKey::F12 => Key::F12,
                        NamedKey::Space => Key::Char(' '),
                        NamedKey::Insert => Key::Insert,
                        n => match typed::named(n) {
                            Some(c) => {
                                let o = self.app.key(Key::Char(c), Mods { ctrl: true, ..Default::default() }, None);
                                self.run_request(e, o);
                                self.selection_changed();
                                return;
                            }
                            None => return,
                        },
                    },
                    WinitKey::Character(s) => match s.chars().next() {
                        Some(c) => Key::Char(typed::shortcut(typed::bare(&event, self.mods).unwrap_or(c).to_lowercase().next().unwrap_or(c), &event.physical_key, self.mods.ctrl)),
                        None => return,
                    },
                    _ => match typed::bare(&event, self.mods).map(|c| Key::Char(typed::shortcut(c, &event.physical_key, true))).or_else(|| typed::from_text(event.text.as_deref(), self.mods.ctrl)) {
                        Some(k) => k,
                        None => return,
                    },
                };
                let (k, mods) = crate::platform::key(k, self.native.held, self.app.is_sheet());
                let numpad = event.physical_key == winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::NumpadDecimal);
                let text = match event.text.as_deref() {
                    Some(".") if numpad && self.app.decimal_comma() => Some(","),
                    t => t,
                };
                let o = self.app.key(k, mods, text);
                self.run_request(e, o);
                self.selection_changed();
            }
            _ => {}
        }
    }
}

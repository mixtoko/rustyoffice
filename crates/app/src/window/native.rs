//! What Windows and macOS send the window and Linux does not: input methods, a change of theme,
//! pinching the trackpad, the click with Control and the menu bar. Each system says in
//! `platform` which of these it has.
use super::*;
use winit::event::Ime;
use winit::keyboard::ModifiersState;
use winit::window::Theme;

#[derive(Default)]
pub(super) struct State {
    /// The modifier keys, before Command stands for Control.
    pub held: ModifiersState,
    /// The left button that is down counts as the right one.
    right: bool,
    /// Pinched and not yet turned into a step of zoom.
    pinch: f64,
    /// Colour of the title bar.
    dark: Option<bool>,
    /// What the menu bar was made for.
    menu: Option<crate::ui::menubar::Stamp>,
    /// Input methods are allowed.
    ime: bool,
}
impl State {
    /// Which button this is, from press to release.
    pub fn button(&mut self, b: MouseButton, s: ElementState) -> MouseButton {
        if b != MouseButton::Left {
            return b;
        }
        if s == ElementState::Pressed {
            self.right = crate::platform::click_is_right(self.held);
        }
        if self.right { MouseButton::Right } else { b }
    }
    /// The menu bar is put again after the next frame: another window may have changed it.
    pub fn forget_menu(&mut self) {
        self.menu = None;
    }
    /// Steps of zoom of a pinch: one for every tenth.
    fn steps(&mut self, delta: f64) -> i32 {
        if !delta.is_finite() {
            return 0;
        }
        self.pinch += delta.clamp(-1., 1.);
        let n = (self.pinch * 10.).trunc();
        self.pinch -= n / 10.;
        n as i32
    }
}

/// The letters accepted in an input method, one by one, as the keyboard would send them.
fn letters(s: &str) -> impl Iterator<Item = (Key, String)> + '_ {
    s.chars().filter(|c| !c.is_control()).map(|c| (Key::Char(c.to_lowercase().next().unwrap_or(c)), c.to_string()))
}

/// What the wheel or the touchpad moved, in pixels of the window (right and down are positive), and
/// whether that was one notch. X11 and Windows send lines, also parts of them for a touchpad;
/// Wayland and macOS, lines for a mouse and pixels for a touchpad. Only macOS speeds up its mice:
/// a notch there goes from a tenth of a line to many.
fn scrolled(delta: &MouseScrollDelta, scale: f32, mac: bool) -> ((f64, f64), bool) {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => ((-*x as f64 * 60., -*y as f64 * 60.), mac),
        MouseScrollDelta::PixelDelta(p) => ((-p.x / scale as f64, -p.y / scale as f64), false),
    }
}

impl<P: Screen> Frame<P> {
    pub(super) fn scrolled(&mut self, delta: &MouseScrollDelta, scale: f32) -> (f64, f64) {
        let (d, notch) = scrolled(delta, scale, cfg!(target_os = "macos"));
        self.app.wheel_by_notches(notch);
        d
    }
    /// After each frame: nothing, unless something changed.
    pub(super) fn native_frame(&mut self) {
        if !crate::platform::THROUGH_WINDOW {
            return;
        }
        // Not in a password: the input method would show it and could learn it. On a Mac it stays,
        // because the accents of a dead key come through it; what is composed is drawn as dots.
        let ime = cfg!(target_os = "macos") || !self.app.in_password();
        if let Some((w, _)) = self.window.as_ref().filter(|_| self.native.ime != ime) {
            w.set_ime_allowed(ime);
            self.native.ime = ime;
        }
        let menu = Some(self.app.menubar_stamp());
        if self.native.menu != menu {
            self.native.menu = menu;
            crate::platform::install_menu(|| self.app.menubar(), self.app.id());
        }
        let dark = Some(self.app.is_dark());
        if self.native.dark != dark {
            self.native.dark = dark;
            // The title bar goes with the window, unless both follow the system.
            let theme = crate::settings::theme().map(|_| if dark == Some(true) { Theme::Dark } else { Theme::Light });
            if let Some((w, _)) = &self.window {
                w.set_theme(theme);
            }
        }
    }
    /// `None` if it was one of these; otherwise, the event back.
    pub(super) fn native_event(&mut self, e: &ActiveEventLoop, ev: WindowEvent) -> Option<WindowEvent> {
        match ev {
            WindowEvent::Ime(i) => {
                match i {
                    Ime::Enabled => {}
                    Ime::Preedit(s, mark) => self.app.compose(s, mark),
                    Ime::Commit(s) => {
                        self.app.compose(String::new(), None);
                        for (k, t) in letters(&s) {
                            let o = self.app.key(k, Mods::default(), Some(&t));
                            self.run_request(e, o);
                        }
                    }
                    Ime::Disabled => self.app.compose(String::new(), None),
                }
                if let Some((w, _)) = &self.window {
                    let [x, y, an, al] = self.app.caret_area().map(|v| v * crate::settings::ui_scale());
                    w.set_ime_cursor_area(winit::dpi::LogicalPosition::new(x, y), winit::dpi::LogicalSize::new(an, al));
                }
                self.redraw();
            }
            WindowEvent::ThemeChanged(t) => {
                // Only while the user has not chosen one here.
                if crate::settings::theme().is_none() {
                    let o = self.app.handle_event(Event::Dark(t == Theme::Dark));
                    self.run_request(e, o);
                }
            }
            WindowEvent::PinchGesture { delta, .. } => {
                let n = self.native.steps(delta);
                for _ in 0..n.unsigned_abs().min(10) {
                    self.app.wheel(0., -60. * n.signum() as f64, Mods { ctrl: true, ..Default::default() });
                }
                if n != 0 {
                    self.redraw();
                }
            }
            ev => return Some(ev),
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepted_text_as_keys() {
        let v: Vec<_> = letters("É日\r ").collect();
        assert_eq!(v, [(Key::Char('é'), "É".into()), (Key::Char('日'), "日".into()), (Key::Char(' '), " ".into())]);
    }
    #[test]
    fn a_wheel_is_the_same_everywhere() {
        let lines = |y| MouseScrollDelta::LineDelta(0., y);
        assert_eq!(scrolled(&lines(-1.), 2., false), ((0., 60.), false));
        assert_eq!(scrolled(&lines(0.125), 2., false), ((0., -7.5), false));
        assert_eq!(scrolled(&lines(-0.5), 1., true), ((0., 30.), true));
        let p = MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(4., -6.));
        assert_eq!([scrolled(&p, 2., false), scrolled(&p, 2., true)], [((-2., 3.), false); 2]);
    }
    #[test]
    fn pinching_by_steps() {
        let mut s = State::default();
        assert_eq!([s.steps(0.06), s.steps(0.06), s.steps(-0.3), s.steps(f64::NAN)], [0, 1, -2, 0]);
    }
    #[test]
    fn a_button_is_the_same_until_it_goes_up() {
        let mut s = State { held: ModifiersState::CONTROL, ..Default::default() };
        let down = s.button(MouseButton::Left, ElementState::Pressed);
        assert_eq!(down, if cfg!(target_os = "macos") { MouseButton::Right } else { MouseButton::Left });
        s.held = ModifiersState::empty();
        assert_eq!(s.button(MouseButton::Left, ElementState::Released), down);
        assert_eq!(s.button(MouseButton::Middle, ElementState::Pressed), MouseButton::Middle);
    }
}

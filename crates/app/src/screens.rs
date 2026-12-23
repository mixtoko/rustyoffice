//! On which screen a slide show goes and on which the presenter console: the choice, which is of
//! this computer and not of the document, apart from the windows that carry it out.
use std::cell::{Cell, RefCell};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenInfo {
    /// How the system calls it: the connector, usually.
    pub name: String,
    pub size: (u32, u32),
}
impl ScreenInfo {
    /// Names come from outside: one line of a length that fits.
    pub fn new(name: Option<String>, position: usize, size: (u32, u32)) -> ScreenInfo {
        let name: String = name.unwrap_or_default().chars().filter(|c| !c.is_control()).take(60).collect();
        let name = name.trim();
        ScreenInfo { name: if name.is_empty() { (position + 1).to_string() } else { name.to_string() }, size }
    }
    pub fn label(&self) -> String {
        format!("{} ({} × {})", self.name, self.size.0, self.size.1)
    }
}

const SCREEN_KEY: &str = "presentacion_pantalla";
const CONSOLE_KEY: &str = "presentacion_consola";

/// What was asked for in the settings of the show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preference {
    /// The name of a screen; without it, another one than that of the window.
    pub screen: Option<String>,
    /// With two screens, the console on the one without the show.
    pub console: bool,
}
impl Default for Preference {
    fn default() -> Self {
        Preference { screen: None, console: true }
    }
}
impl Preference {
    pub fn read(s: &crate::settings::Settings) -> Preference {
        Preference { screen: s.value(SCREEN_KEY).map(str::to_string), console: s.value(CONSOLE_KEY) != Some("0") }
    }
    pub fn current() -> Preference {
        Preference::read(&crate::settings::current())
    }
    pub fn write(&self, s: &mut crate::settings::Settings) {
        match &self.screen {
            Some(n) => s.set(SCREEN_KEY, n.as_str()),
            None => s.remove(SCREEN_KEY),
        }
        if self.console {
            s.remove(CONSOLE_KEY);
        } else {
            s.set(CONSOLE_KEY, "0");
        }
    }
    /// Where each thing goes, with the window on screen `here`. A chosen screen that is not
    /// connected counts as not chosen.
    pub fn places(&self, screens: &[ScreenInfo], here: usize) -> Places {
        if screens.len() < 2 {
            return Places::default();
        }
        let here = here.min(screens.len() - 1);
        let other_than = |k: usize| (0..screens.len()).find(|i| *i != k);
        let chosen = self.screen.as_ref().and_then(|n| screens.iter().position(|s| s.name == *n));
        let show = chosen.or_else(|| other_than(here));
        // The console stays with the window, unless the show takes that screen.
        let console = show.filter(|_| self.console).and_then(|s| if s == here { other_than(s) } else { Some(here) });
        Places { show, console }
    }
}

/// The screens, by their number. Without one for the show, it goes where the window is; without
/// one for the console, there is only the show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub show: Option<usize>,
    pub console: Option<usize>,
}

thread_local! {
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static KNOWN: RefCell<Vec<ScreenInfo>> = const { RefCell::new(vec![]) };
}
/// Asks the window for the screens there are now; they arrive before the next frame.
pub fn ask() {
    ASKED.set(true);
}
pub fn take_ask() -> bool {
    ASKED.take()
}
pub fn set_known(v: Vec<ScreenInfo>) {
    KNOWN.set(v);
}
pub fn known() -> Vec<ScreenInfo> {
    KNOWN.with_borrow(Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens(names: &[&str]) -> Vec<ScreenInfo> {
        names.iter().enumerate().map(|(i, n)| ScreenInfo::new(Some(n.to_string()), i, (1920, 1080))).collect()
    }
    fn wants(screen: Option<&str>, console: bool) -> Preference {
        Preference { screen: screen.map(str::to_string), console }
    }

    #[test]
    fn where_the_show_and_the_console_go() {
        let at = |show, console| Places { show, console };
        let two = screens(&["DP-1", "HDMI-1"]);
        // By itself: the show on the other one, the console with the window.
        assert_eq!(wants(None, true).places(&two, 0), at(Some(1), Some(0)));
        assert_eq!(wants(None, true).places(&two, 1), at(Some(0), Some(1)));
        // The one chosen, also when the window is there: then the console moves.
        assert_eq!(wants(Some("DP-1"), true).places(&two, 0), at(Some(0), Some(1)));
        assert_eq!(wants(Some("DP-1"), true).places(&two, 1), at(Some(0), Some(1)));
        // Without a console.
        assert_eq!(wants(None, false).places(&two, 0), at(Some(1), None));
        assert_eq!(wants(Some("DP-1"), false).places(&two, 0), at(Some(0), None));
        // It was unplugged.
        assert_eq!(wants(Some("DP-9"), true).places(&two, 0), at(Some(1), Some(0)));
        // One screen, or none that the system tells of.
        assert_eq!(wants(Some("DP-1"), true).places(&two[..1], 0), Places::default());
        assert_eq!(wants(None, true).places(&[], 0), Places::default());
        let three = screens(&["A", "B", "C"]);
        assert_eq!(wants(Some("C"), true).places(&three, 1), at(Some(2), Some(1)));
        assert_eq!(wants(None, true).places(&three, 7), at(Some(0), Some(2)));
    }

    #[test]
    fn the_choice_is_kept_in_the_settings() {
        for p in [wants(None, true), wants(Some("HDMI-1"), false), wants(Some("Pantalla = 2"), true)] {
            let mut s = crate::settings::Settings::default();
            wants(Some("old"), false).write(&mut s);
            p.write(&mut s);
            assert_eq!(Preference::read(&crate::settings::Settings::parse(&s.text())), p);
        }
        // Whatever the system says fits in one line.
        assert_eq!(ScreenInfo::new(Some(format!("a\n{}", "b".repeat(500))), 0, (1, 1)).name.len(), 60);
        assert_eq!(ScreenInfo::new(None, 1, (800, 600)).label(), "2 (800 × 600)");
    }
}

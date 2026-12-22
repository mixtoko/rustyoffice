//! The menus without the mouse, as in LibreOffice: F10 opens the first menu of the top bar,
//! Alt and a letter opens the one with that letter (Alt+A Archivo, Alt+H Herramientas,
//! Alt+V Ver, Alt+D Datos, Alt+U Ayuda), Left and Right go to the neighbouring menu, and a
//! letter inside a menu goes to the next entry that starts with it (straight to it when only
//! one does).
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::ui::bar::List;

/// The menus of the top bar, and the letter that opens each with Alt in each interface
/// language (in the order of `Lang::ALL`: es en fr de it pt pt-BR ca gl eu nl pl), as LibreOffice has them.
fn bar_shortcut(a: Action) -> Option<[char; 12]> {
    Some(match a {
        Action::FileMenu => ['a', 'f', 'f', 'd', 'f', 'f', 'a', 'f', 'f', 'f', 'b', 'p'],
        Action::Spell(spelling::Oo::Tools) => ['h', 't', 'o', 'x', 'r', 't', 't', 'n', 'r', 't', 'x', 'n'],
        Action::WriterLayout(writer_layout::Am::ViewMenu) | Action::Shared(shared::Cmd::ViewMenu) => ['v', 'v', 'a', 'a', 'v', 'v', 'x', 'v', 'v', 'i', 'l', 'w'],
        Action::Dialog(dialog::Act::DataMenu) => ['d', 'd', 's', 'n', 'd', 'd', 'd', 'd', 'd', 'd', 'g', 'd'],
        Action::Help(help::Ay::Menu) => ['u', 'h', 'e', 'h', 'u', 'd', 'u', 'a', 'a', 'l', 'h', 'c'],
        _ => return None,
    })
}
/// What a menu entry starts with, without the check mark and the spaces before it.
fn initial(s: &str) -> Option<char> {
    crate::lang::tr(s).trim_start_matches(['✓', ' ']).chars().next().map(|c| c.to_lowercase().next().unwrap_or(c))
}

impl App {
    /// The menus of the top bar as painted last, from left to right.
    fn bar_menus(&self) -> Vec<(Rect, Action)> {
        let mut v: Vec<(Rect, Action)> = self.areas.iter().filter(|z| bar_shortcut(z.1).is_some() && z.0[1] < TAB_HEIGHT + BAR_HEIGHT).copied().collect();
        v.light_sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        v.dedup_by(|a, b| a.1 == b.1);
        v
    }
    /// Opens a menu of the top bar with its first entry chosen.
    fn open_from_bar(&mut self, a: Action) -> Option<WindowCommand> {
        self.menu = None;
        let r = self.make(a);
        if let Some(m) = &mut self.menu {
            if let List::Options(v) = &m.what {
                m.which = v.iter().position(|o| o.order.is_some());
            }
        }
        r
    }
    /// Keys for the menus; `None` when they are not for them.
    pub(in crate::ui) fn bar_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        let Some(menu) = &self.menu else {
            // Only where nothing else is asking for keys.
            let busy = self.dialog.is_some() || self.prompt.is_some() || self.imp.dialog.is_some() || self.common.dialog.is_some() || self.writer.dialog.is_some();
            if busy || self.herr.special_chars.is_some() || self.equation.is_some() || self.header_footer_panel.is_some() || self.data.opened() || self.show.is_some() {
                return None;
            }
            let a = match k {
                Key::F10 if !m.ctrl && !m.alt => self.bar_menus().first()?.1,
                Key::Char(c) if m.alt && !m.ctrl => {
                    let k = crate::lang::lang() as usize;
                    self.bar_menus().into_iter().find(|z| bar_shortcut(z.1).is_some_and(|l| l[k] == c.to_lowercase().next().unwrap_or(c)))?.1
                }
                _ => return None,
            };
            return Some(self.open_from_bar(a));
        };
        let List::Options(v) = &menu.what else { return None };
        match k {
            Key::Left | Key::Right | Key::F10 => {
                let bar = self.bar_menus();
                // The menu open is one of the bar's if it hangs from one of its buttons.
                let i = bar.iter().position(|z| (z.0[0] - menu.x).abs() < 1. && (z.0[1] + z.0[3] + 1. - menu.y).abs() < 1.);
                if k == Key::F10 {
                    self.menu = None;
                    return Some(None);
                }
                let i = i?;
                let n = bar.len();
                let j = if k == Key::Right { (i + 1) % n } else { (i + n - 1) % n };
                Some(self.open_from_bar(bar[j].1))
            }
            Key::Char(c) if !m.ctrl && !m.alt => {
                let c = c.to_lowercase().next().unwrap_or(c);
                let n = v.len();
                let from = menu.which.map_or(0, |i| i + 1);
                let every: Vec<usize> = (0..n).map(|d| (from + d) % n).filter(|i| v[*i].order.is_some() && initial(&v[*i].text) == Some(c)).collect();
                match every[..] {
                    [] => {}
                    // Lists of styles and fonts only move: a letter must not apply one.
                    [i] if !bar::is_document_cmd(v[i].order) => {
                        let a = v[i].order;
                        self.menu = None;
                        return Some(a.and_then(|a| self.make(a)));
                    }
                    [i, ..] => {
                        if let Some(m) = &mut self.menu {
                            m.which = Some(i);
                        }
                    }
                }
                Some(None)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn selected(b: &Bench) -> Option<String> {
        let m = b.app.menu.as_ref()?;
        let List::Options(v) = &m.what else { return None };
        Some(v[m.which?].text.clone())
    }

    #[test]
    fn menus_with_keyboard() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        let alt = Mods { alt: true, ..Default::default() };
        // F10: the first menu, its first entry.
        b.app.key(Key::F10, Mods::default(), None);
        b.paint();
        assert_eq!(selected(&b).as_deref(), Some("Nuevo libro"));
        // Right: Herramientas, then Ver, and round to Archivo from the end.
        b.app.key(Key::Right, Mods::default(), None);
        b.paint();
        assert!(selected(&b).is_some_and(|s| s.contains("Ortografía")), "{:?}", selected(&b));
        b.app.key(Key::Left, Mods::default(), None);
        b.paint();
        assert_eq!(selected(&b).as_deref(), Some("Nuevo libro"));
        b.app.key(Key::Left, Mods::default(), None);
        b.paint();
        assert!(b.app.menu.is_some(), "the last menu of the bar");
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(b.app.menu.is_none());
        // Alt+A, and a letter: «Nuevo …» has several, so it moves; «Propiedades…» is alone.
        b.app.key(Key::Char('a'), alt, Some("a"));
        b.paint();
        assert_eq!(selected(&b).as_deref(), Some("Nuevo libro"));
        b.app.key(Key::Char('n'), Mods::default(), Some("n"));
        assert_eq!(selected(&b).as_deref(), Some("Nuevo desde plantilla…"));
        b.app.key(Key::Char('g'), Mods::default(), Some("g"));
        b.app.key(Key::Char('g'), Mods::default(), Some("g"));
        assert_eq!(selected(&b).as_deref(), Some("Guardar como…"));
        b.app.key(Key::Esc, Mods::default(), None);
        // Alt+H: Herramientas; «Preferencias…» is the only one with P, so it opens.
        b.app.key(Key::Char('h'), alt, Some("h"));
        b.paint();
        assert!(selected(&b).is_some_and(|s| s.contains("Ortografía")));
        b.app.key(Key::Char('p'), Mods::default(), Some("p"));
        assert!(b.app.menu.is_none() && b.app.common.dialog.is_some(), "Preferencias… opened");
        // With a dialog open, Alt+A is not for the menus.
        b.paint();
        assert_eq!(b.app.bar_key(Key::Char('a'), alt), None);
    }
}

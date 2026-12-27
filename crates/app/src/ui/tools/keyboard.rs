//! The menus without the mouse, as in LibreOffice: F10 opens the first menu of the bar, Alt and
//! a letter opens the one with that letter (Alt+A Archivo, Alt+E Editar…: they are in
//! `menus::table`), Left and Right go to the neighbouring menu or into and out of the one inside
//! an entry, and a letter inside a menu goes to the next entry that starts with it (straight to
//! it when only one does), or to the one that several in a row spell.
use super::*;
use crate::ui::bar::List;
use crate::ui::menus::Go;

/// What a menu entry starts with, without the check mark and the spaces before it.
fn initial(s: &str) -> Option<char> {
    crate::lang::tr(s).trim_start_matches(['✓', ' ']).chars().next().map(|c| c.to_lowercase().next().unwrap_or(c))
}

impl App {
    /// Keys for the menus; `None` when they are not for them.
    pub(in crate::ui) fn bar_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        let Some(menu) = &self.menu else {
            // Only where nothing else is asking for keys.
            let busy = self.dialog.is_some() || self.prompt.is_some() || self.imp.dialog.is_some() || self.common.dialog.is_some() || self.writer.dialog.is_some();
            if busy || self.herr.special_chars.is_some() || self.equation.is_some() || self.data.opened() || self.show.is_some() {
                return None;
            }
            let i = match k {
                Key::F10 if !m.ctrl && !m.alt => 0,
                // While something is being looked for, the options of the search go first.
                Key::Char('c' | 'w' | 'r' | 'q' | 'x' | 's' | 'l' | 'm' | 'f') if m.alt && !m.ctrl && self.query.is_some() && self.focus.is_some() => return None,
                Key::Char(c) if m.alt && !m.ctrl => self.menus_letter(c.to_lowercase().next().unwrap_or(c))?,
                _ => return None,
            };
            // Without bars there is no menu to see.
            return if self.is_full() { None } else { Some(self.open_top(i)) };
        };
        let List::Options(v) = &menu.what else { return None };
        match k {
            Key::F10 => {
                self.menu = None;
                Some(None)
            }
            // Out of the menu inside another.
            Key::Left if menu.up.is_some() => {
                self.menu = self.menu.take().and_then(|m| m.up).map(|u| *u);
                Some(None)
            }
            Key::Right if menu.which.and_then(|i| v[i].order).is_some_and(|a| crate::ui::menus::opens_menu(a) || a == Action::TableMenu) => {
                let a = menu.which.and_then(|i| v[i].order)?;
                let from = self.menu.take();
                let r = self.menu_choice(from, a);
                self.first_entry();
                Some(r)
            }
            Key::Left | Key::Right => {
                let n = self.menus_count();
                // The one of the bar that is open; the «»» counts as the first that it hides.
                let mut i = None;
                let mut menu = self.menu.as_ref();
                while let Some(m) = menu {
                    if let Some(Go::Top(k)) = m.top {
                        i = Some(k);
                        break;
                    }
                    menu = m.up.as_deref();
                }
                let i = i?;
                Some(self.open_top(if k == Key::Right { (i + 1) % n } else { (i + n - 1) % n }))
            }
            Key::Char(c) if !m.ctrl && !m.alt => {
                let c = c.to_lowercase().next().unwrap_or(c);
                let n = v.len();
                // Several letters in a row spell one: "A1" is not the next one with an A.
                let list = v.as_ptr() as usize;
                let going = self.herr.spelled.going_on(list);
                let names: Vec<&str> = v.iter().map(|x| if x.order.is_some() && !x.off { x.text.as_str() } else { "" }).collect();
                let spelled = self.herr.spelled.find(list, &c.to_string(), &names, menu.which.unwrap_or(n.saturating_sub(1)));
                if going && spelled.is_some() {
                    self.menu.as_mut()?.which = spelled;
                    return Some(None);
                }
                let from = menu.which.map_or(0, |i| i + 1);
                let every: Vec<usize> = (0..n).map(|d| (from + d) % n).filter(|i| v[*i].order.is_some() && !v[*i].off && initial(&v[*i].text) == Some(c)).collect();
                match every[..] {
                    [] => {}
                    // Lists of styles and fonts only move: a letter must not apply one.
                    [i] if !bar::is_document_cmd(v[i].order) => {
                        let a = v[i].order?;
                        let from = self.menu.take();
                        let r = self.menu_choice(from, a);
                        self.first_entry();
                        return Some(r);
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

    fn press(b: &mut Bench, k: Key) {
        let t = if let Key::Char(c) = k { Some(c.to_string()) } else { None };
        b.app.key(k, Mods::default(), t.as_deref());
        b.paint();
    }

    /// Two letters in a row are the beginning of one name, in the list of a dialog too.
    #[test]
    fn letters_in_a_row_spell_an_entry() {
        let mut b = Bench::new();
        b.app.menu = Some(bar::Menu::new(10., 10., List::Options(["A0", "A1", "A4", "A5", "Letter"].map(|t| bar::op(t, "", Action::Undo)).to_vec())));
        for (k, to) in [('a', "A0"), ('5', "A5")] {
            press(&mut b, Key::Char(k));
            assert_eq!(selected(&b).as_deref(), Some(to));
        }
    }

    #[test]
    fn menus_with_keyboard() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        let alt = Mods { alt: true, ..Default::default() };
        // F10: the first menu, its first entry.
        press(&mut b, Key::F10);
        let first = selected(&b).unwrap();
        assert!(first.starts_with("Nuevo"), "{first}");
        // Right: Editar; Left twice: Ayuda, going round.
        press(&mut b, Key::Right);
        assert_eq!(b.app.menu.as_ref().and_then(|m| m.top), Some(Go::Top(1)));
        press(&mut b, Key::Left);
        assert_eq!(selected(&b), Some(first));
        press(&mut b, Key::Left);
        assert_eq!(b.app.menu.as_ref().and_then(|m| m.top), Some(Go::Top(b.app.menus_count() - 1)));
        press(&mut b, Key::Esc);
        assert!(b.app.menu.is_none());
        // Alt+A, and a letter: «Guardar…» has several, so it moves.
        b.app.key(Key::Char('a'), alt, Some("a"));
        b.paint();
        press(&mut b, Key::Char('g'));
        assert_eq!(selected(&b).as_deref(), Some("Guardar"));
        press(&mut b, Key::Char('g'));
        assert_eq!(selected(&b).as_deref(), Some("Guardar como…"));
        press(&mut b, Key::Esc);
        // Alt+H: Herramientas. «Idioma» is a menu: into it and out of it, one at a time.
        b.app.key(Key::Char('h'), alt, Some("h"));
        b.paint();
        assert!(selected(&b).is_some_and(|s| s.contains("Ortografía")));
        while selected(&b).as_deref() != Some("Idioma") {
            press(&mut b, Key::Down);
        }
        for (into, out) in [(Key::Right, Key::Left), (Key::Enter, Key::Esc)] {
            press(&mut b, into);
            assert!(selected(&b).is_some_and(|s| s.contains("Idioma del documento")), "{:?}", selected(&b));
            press(&mut b, out);
            assert_eq!(selected(&b).as_deref(), Some("Idioma"));
        }
        // Three have the P: it goes from one to the next.
        press(&mut b, Key::Char('p'));
        assert_eq!(selected(&b).as_deref(), Some("Proteger el documento…"));
        press(&mut b, Key::Char('p'));
        assert_eq!(selected(&b).as_deref(), Some("Personalizar las barras…"));
        press(&mut b, Key::Char('p'));
        press(&mut b, Key::Enter);
        assert!(b.app.menu.is_none() && b.app.common.dialog.is_some(), "Preferencias… opened");
        // With a dialog open, Alt+A is not for the menus.
        assert_eq!(b.app.bar_key(Key::Char('a'), alt), None);
    }
}

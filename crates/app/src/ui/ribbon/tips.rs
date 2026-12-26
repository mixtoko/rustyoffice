//! The ribbon from the keyboard: Alt (or F10) shows a letter on every tab, the letter opens the
//! tab and shows those of its buttons, and those press them. Arrows and Tab go from one to
//! another instead, with Enter to press.
use super::*;
use crate::ui::shared::palette::folded;

/// The letters are in view.
#[derive(Default)]
pub(super) struct Letters {
    /// Those of the buttons, and not those of the tabs.
    inside: bool,
    /// What was typed so far.
    typed: String,
}
/// Something with a letter: where it is, what it does and what to type.
type Tip = (Rect, Action, String);

/// What to type for each name: its first letter, or two if there are others with the same one, so
/// that no code begins another.
fn codes(names: &[String]) -> Vec<String> {
    let letters: Vec<Vec<char>> = names.iter().map(|s| folded(s).chars().filter(|c| c.is_alphanumeric()).collect()).collect();
    let first = |v: &[char]| v.first().copied().unwrap_or('x');
    let mut taken: Vec<String> = vec![];
    for v in &letters {
        let a = first(v);
        let code = if letters.iter().filter(|w| first(w) == a).count() == 1 {
            a.to_string()
        } else {
            let free = |c: &char| !taken.contains(&format!("{a}{c}"));
            format!("{a}{}", v.iter().skip(1).copied().chain('1'..='9').chain('a'..='z').find(free).unwrap_or('0'))
        };
        taken.push(code);
    }
    taken
}

impl App {
    pub(super) fn letters_shown(&self) -> bool {
        self.ribbon.letters.is_some()
    }
    /// Alt went down or up: alone, it shows the letters. Whether there is something to paint.
    pub(in crate::ui) fn ribbon_alt(&mut self, m: Mods) -> bool {
        let before = std::mem::replace(&mut self.ribbon.alt, m.alt && !m.ctrl && !m.shift && self.mods == Mods::default());
        if m != Mods::default() || !before || !self.has_ribbon() || self.modal() || self.is_full() {
            return false;
        }
        self.ribbon_letters();
        true
    }
    /// The window is no longer in front, or something else was done meanwhile.
    pub fn alt_forgotten(&mut self) -> bool {
        self.ribbon.alt = false;
        self.ribbon.letters.take().is_some()
    }
    /// Alt was for a shortcut.
    pub(in crate::ui) fn ribbon_alt_used(&mut self) {
        self.ribbon.alt = false;
    }
    /// Shows the letters, or hides them.
    fn ribbon_letters(&mut self) {
        self.access.pane = None;
        self.ribbon.letters = if self.letters_shown() { None } else { Some(Letters::default()) };
    }
    pub(in crate::ui) fn ribbon_flies(&self) -> bool {
        self.ribbon.fly.is_some()
    }
    pub(in crate::ui) fn ribbon_tab_action(&self) -> Action {
        ribbon(Op::Tab(self.ribbon_tab()))
    }
    /// What the keyboard goes through while something flies over the document.
    pub(in crate::ui) fn flying_items(&self) -> Vec<(Rect, Action)> {
        let mut v: Vec<(Rect, Action)> = self.tips(true).into_iter().map(|t| (t.0, t.1)).collect();
        v.light_sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        v
    }
    /// What has a letter now, as it was painted last.
    pub(super) fn tips(&self, inside: bool) -> Vec<Tip> {
        let top = TAB_HEIGHT + BAR_HEIGHT;
        let k = self.menus_kind();
        let mut v: Vec<(Rect, Action)> = vec![];
        let mut names: Vec<String> = vec![];
        if !inside {
            for &(c, a) in &self.areas {
                let name = match a {
                    Action::Menus(Go::Top(0)) => self.menus_title(0),
                    Action::Ribbon(Op::Tab(i)) => my_bars::tabs(k).get(i as usize).map_or("", tab_name),
                    Action::Ribbon(Op::TabsMenu) => "0",
                    // The buttons at the left have the number of their place.
                    a if c[1] < TAB_HEIGHT => match self.quick_name(a, c).and_then(|q| ["1", "2", "3", "4", "5", "6", "7", "8", "9"].get(q.1)) {
                        Some(n) => n,
                        None => continue,
                    },
                    _ => continue,
                };
                if c[1] < top && !v.iter().any(|x| x.1 == a) {
                    v.push((c, a));
                    names.push(name.into());
                }
            }
        } else {
            // What flies over the document is after its own backdrop.
            let from = self.areas.iter().rposition(|z| z.1 == ribbon(Op::Close)).map_or(0, |i| i + 1);
            let low = if let Some(Fly::Group(_)) = self.ribbon.fly { self.areas.get(from..).and_then(|a| a.iter().find(|z| z.1 == Action::MenuOff && z.0[3] == HEIGHT)).map_or(top, |z| z.0[1]) } else { top };
            for &(c, a) in &self.areas[from..] {
                if a == Action::MenuOff || c[1] < low || c[1] + c[3] > low + HEIGHT || v.iter().any(|x| x.0 == c) {
                    continue;
                }
                if let Some(s) = self.ribbon_name(a, c).filter(|s| !s.is_empty()) {
                    v.push((c, a));
                    names.push(s.into());
                }
            }
        }
        v.into_iter().zip(codes(&names)).map(|((c, a), s)| (c, a, s)).collect()
    }
    /// The keys while there are letters in view, or that show them; `None` if they are not for that.
    pub(super) fn tips_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if !self.letters_shown() {
            let show = match k {
                Key::F10 => !m.ctrl && !m.alt && !m.shift,
                // While something is being looked for, Alt and a letter are the options of the search.
                Key::Char(_) => m.alt && !m.ctrl && !(self.query.is_some() && self.focus.is_some()),
                _ => false,
            };
            if !show || self.is_full() {
                return None;
            }
            self.ribbon_letters();
            if k == Key::F10 {
                return Some(None);
            }
            let r = self.letter_typed(k);
            if r.is_none() {
                self.ribbon.letters = None;
            }
            return r;
        }
        match k {
            Key::Char(c) if c != ' ' && !m.ctrl => return Some(self.letter_typed(k).flatten()),
            Key::Esc => {
                let back = self.ribbon.letters.as_ref().is_some_and(|l| l.inside);
                self.ribbon.fly = None;
                self.ribbon.letters = back.then(Letters::default);
                return Some(None);
            }
            Key::F10 => {
                self.ribbon.letters = None;
                return Some(None);
            }
            _ => {}
        }
        // The arrows go on from the tab in view.
        let inside = self.ribbon.letters.take().is_some_and(|l| l.inside);
        if matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::Tab | Key::Enter | Key::Char(' ')) && !m.ctrl && !m.alt {
            self.access.pane = Some(if inside { (access::Pane::Format, ribbon(Op::Close)) } else { (access::Pane::Top, ribbon(Op::Tab(self.ribbon_tab()))) });
        }
        None
    }
    /// A letter: `None` if nothing begins with it.
    fn letter_typed(&mut self, k: Key) -> Option<Option<WindowCommand>> {
        let Key::Char(c) = k else { return None };
        let l = self.ribbon.letters.as_ref()?;
        let typed = l.typed.clone() + &folded(&c.to_string());
        let tips = self.tips(l.inside);
        let Some(&(r, a, _)) = tips.iter().find(|t| t.2 == typed) else {
            if !tips.iter().any(|t| t.2.starts_with(&typed)) {
                return None;
            }
            if let Some(l) = &mut self.ribbon.letters {
                l.typed = typed;
            }
            return Some(None);
        };
        self.ribbon.letters = None;
        let more = matches!(a, Action::Ribbon(Op::Tab(_) | Op::Group(_)));
        // The tab whose groups are folded opens, and not closes, them.
        if a == ribbon(Op::Tab(self.ribbon_tab())) {
            self.ribbon.fly = None;
        }
        let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        self.move_to(x, y);
        let r = self.press(x, y, Mods::default(), 1).or(self.release(x, y));
        // The pointer is not there: nothing under it lights up.
        self.move_to(-1., -1.);
        self.first_entry();
        if more {
            self.ribbon.letters = Some(Letters { inside: true, typed: String::new() });
        }
        Some(r)
    }
    pub(super) fn paint_tips(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let Some(l) = &self.ribbon.letters else { return };
        if self.modal() {
            self.ribbon.letters = None;
            return;
        }
        let (typed, inside) = (l.typed.clone(), l.inside);
        for (c, _, s) in self.tips(inside) {
            if !s.starts_with(&typed) {
                continue;
            }
            let s = s.to_uppercase();
            let w = self.raw_width(&s, SMALL, true).max(8.) + 8.;
            // At the foot of what is big, and on the icon of what is small.
            let mid = if inside && c[3] < 35. { c[0] + c[2].min(24.) / 2. } else { c[0] + c[2] / 2. };
            let (x, y) = ((mid - w / 2.).clamp(1., (aw - w - 1.).max(1.)), (c[1] + c[3] - if inside && c[3] < 35. { 11. } else { 12. }).round());
            o.push(Command::Rect { x, y, w, h: 15., color: t.text });
            self.raw_label(o, &s, x + w / 2., y + 7.5, SMALL, t.field, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_code_begins_another() {
        let names = ["Archivo", "Inicio", "Insertar", "Índice", "Diseño", "Disposición", "1", "字", ""].map(String::from);
        let v = codes(&names);
        for (i, a) in v.iter().enumerate() {
            assert!(!a.is_empty());
            assert!(v.iter().enumerate().all(|(j, b)| i == j || !b.starts_with(a.as_str())), "{v:?}");
        }
        assert_eq!(v[..3], ["a", "in", "is"].map(String::from));
    }
}

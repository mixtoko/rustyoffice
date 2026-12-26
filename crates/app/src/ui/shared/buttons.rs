//! Which buttons the toolbar of each program shows. What is taken out is kept by the name of its
//! order, so a button that a later version adds is seen; its menu has them all, with or without mark.
use super::*;

/// Each has its own buttons.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(in crate::ui) enum Bar {
    #[default]
    Text,
    Sheet,
    Slides,
    Drawing,
}
/// For [`Cmd::Button`]: all of them again.
const ALL: u8 = u8::MAX;

#[derive(Default)]
pub(in crate::ui) struct State {
    /// Those out of each bar, once it has been seen.
    out: [Option<Vec<String>>; 4],
    /// The bar that was painted last, and all its buttons.
    bar: Bar,
    here: Vec<Option<Action>>,
    /// Which of them were put in it.
    added: Vec<bool>,
    /// The one that its menu was asked on.
    over: Option<usize>,
}
impl State {
    fn out(&mut self, b: Bar) -> &mut Vec<String> {
        self.out[b as usize].get_or_insert_with(|| my_bars::out(b))
    }
    /// The bars changed: what is known of them is asked again.
    pub fn forget(&mut self) {
        self.out = Default::default();
    }
    /// The one that is being painted.
    pub fn bar(&self) -> Bar {
        self.bar
    }
    /// Which ones of a bar are not to be seen, with the separators that are left alone. Those that
    /// are `added` are never out; if there may be any, the separators are looked at anyway.
    pub fn without(&mut self, b: Bar, what: &[Option<(Action, bool)>], added: Option<Vec<bool>>) -> Vec<bool> {
        self.bar = b;
        self.here.clear();
        self.here.extend(what.iter().map(|w| w.map(|w| w.0)));
        let changed = added.is_some();
        self.added = added.unwrap_or_default();
        self.out(b);
        let names = self.out[b as usize].as_deref().unwrap_or_default();
        let mut out = vec![false; what.len()];
        if names.is_empty() && !changed {
            return out;
        }
        // One separator between two buttons that are seen, and only there.
        let (mut any, mut line) = (false, None);
        for (i, w) in what.iter().enumerate() {
            match w {
                Some((a, _)) if self.added.get(i) != Some(&true) && names.contains(&name(*a)) => out[i] = true,
                Some(_) => {
                    if let Some(l) = line.take() {
                        out[l] = false;
                    }
                    any = true;
                }
                None => {
                    out[i] = true;
                    if any && line.is_none() {
                        line = Some(i);
                    }
                }
            }
        }
        out
    }
}
fn name(a: Action) -> String {
    format!("{a:?}")
}
pub(in crate::ui) fn label(a: Action) -> &'static str {
    crate::ui::impress::hidden_name(a).unwrap_or_else(|| crate::ui::access::tooltip(a))
}

impl App {
    /// The menu with the buttons of the bar that is seen, under it.
    pub(in crate::ui) fn buttons_menu(&mut self, x: f32) {
        let s = &mut self.shared.buttons;
        let here = std::mem::take(&mut s.here);
        let out = s.out(s.bar).clone();
        let (added, bar) = (std::mem::take(&mut s.added), s.bar);
        let mut v: Vec<bar::Choice> = vec![];
        if let Some(c) = s.over.and_then(|i| here.get(i).copied().flatten()).and_then(|a| self.quick_entry_of(a)) {
            v.extend([c, rule()]);
        }
        let mut seen = vec![];
        for (i, a) in here.iter().enumerate().take(ALL as usize) {
            match a {
                None if v.last().is_some_and(|x| x.order.is_some()) => v.push(rule()),
                Some(a) if added.get(i) == Some(&true) => v.push(op(format!("✓ {}", my_bars::title_in(bar, *a)), "", Action::Shared(Cmd::Button(i as u8)))),
                Some(a) if !label(*a).is_empty() && !seen.contains(&label(*a)) => {
                    seen.push(label(*a));
                    let mark = if out.contains(&name(*a)) { bar::NO_MARK } else { "✓ " };
                    v.push(op(format!("{mark}{}", crate::lang::tr(label(*a))), "", Action::Shared(Cmd::Button(i as u8))));
                }
                _ => {}
            }
        }
        (self.shared.buttons.here, self.shared.buttons.added) = (here, added);
        if v.is_empty() {
            return;
        }
        if v.last().is_some_and(|x| x.order.is_some()) {
            v.push(rule());
        }
        v.push(op("Todos los botones", "", Action::Shared(Cmd::Button(ALL))).only_if(!out.is_empty()));
        v.push(op("Personalizar las barras…", "", my_bars::bars(my_bars::Op::Open(my_bars::Which::Format))));
        self.open_menu(x, TAB_HEIGHT + BAR_HEIGHT + bar::FORMAT_BAR_HEIGHT, v);
    }
    /// Takes a button out or puts it back. The menu stays, to go on with others.
    pub(super) fn toggle_button(&mut self, i: u8) {
        let s = &mut self.shared.buttons;
        let which = s.here.get(i as usize).copied().flatten();
        let bar = s.bar;
        if let Some(a) = which.filter(|_| s.added.get(i as usize) == Some(&true)) {
            return self.take_from_bar(bar, a);
        }
        let out = s.out(bar);
        match which {
            _ if i == ALL => out.clear(),
            Some(a) => {
                let n = name(a);
                match out.iter().position(|x| *x == n) {
                    Some(k) => drop(out.remove(k)),
                    None => out.push(n),
                }
            }
            None => return,
        }
        let out = std::mem::take(out);
        self.set_out(bar, out);
        self.buttons_menu(self.menu_pos.0);
    }
    /// The menu of the bar, asked on what is there.
    pub(in crate::ui) fn buttons_menu_at(&mut self, x: f32, y: f32) {
        let a = self.areas.iter().rev().find(|z| inside(z.0, x, y)).map(|z| z.1);
        let s = &mut self.shared.buttons;
        s.over = s.here.iter().position(|h| h.is_some() && *h == a);
        self.buttons_menu(x);
    }
    /// The right button over the bar.
    pub(in crate::ui) fn over_bar(&self, y: f32) -> bool {
        let top = TAB_HEIGHT + BAR_HEIGHT;
        !self.is_full() && !self.has_ribbon() && !self.shared.buttons.here.is_empty() && self.view().is_some() && (top..top + bar::FORMAT_BAR_HEIGHT).contains(&y)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;
    const TOP: f32 = TAB_HEIGHT + BAR_HEIGHT;

    /// Also those that do not fit in this window.
    fn on_bar(b: &Bench) -> Vec<Action> {
        let seen = b.app.areas.iter().filter(|z| z.0[1] >= TOP && z.0[1] < TOP + bar::FORMAT_BAR_HEIGHT).map(|z| z.1).filter(|a| !matches!(a, Action::Shared(Cmd::Button(_)) | Action::HiddenButtons));
        seen.chain(b.app.hidden.iter().map(|h| h.0)).collect()
    }
    fn press(b: &mut Bench, a: Action) {
        let i = b.app.shared.buttons.here.iter().position(|x| *x == Some(a)).unwrap();
        b.action(Action::Shared(Cmd::Button(i as u8)));
    }
    #[test]
    fn a_button_goes_and_comes_back() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.paint();
        let all = on_bar(&b);
        assert!(all.contains(&Action::Bold) && all.contains(&Action::Redo));
        b.app.right_click(300., TOP + 10.);
        assert!(b.app.menu.is_some());
        for a in [Action::Bold, Action::Undo, Action::Redo] {
            press(&mut b, a);
            assert!(b.app.menu.is_some(), "it stays, to go on");
            assert!(!on_bar(&b).contains(&a));
        }
        assert_eq!(on_bar(&b).len(), all.len() - 3);
        // It is still an order, and it does not go to the menu of those that do not fit.
        assert!(!b.app.hidden.iter().any(|x| x.0 == Action::Bold));
        press(&mut b, Action::Bold);
        assert!(on_bar(&b).contains(&Action::Bold));
        b.action(Action::Shared(Cmd::Button(ALL)));
        assert_eq!(on_bar(&b), all);
    }
    /// With the mouse too: the list is one, where it was, and with its marks up to date.
    #[test]
    fn the_list_takes_its_own_place() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.paint();
        b.app.right_click(300., TOP + 10.);
        b.paint();
        let entry = |b: &Bench, a: Action| {
            let i = b.app.shared.buttons.here.iter().position(|x| *x == Some(a)).unwrap();
            b.app.areas.iter().rfind(|z| z.1 == Action::Shared(Cmd::Button(i as u8))).unwrap().0
        };
        let marks = |b: &Bench| {
            let bar::List::Options(v) = &b.app.menu.as_ref().unwrap().what else { panic!() };
            v.iter().filter(|c| c.text.starts_with('✓')).count()
        };
        let (at, all) = (b.app.menu.as_ref().map(|m| (m.x, m.y)), marks(&b));
        for (k, a) in [Action::Bold, Action::Italic].into_iter().enumerate() {
            let c = entry(&b, a);
            b.app.press(c[0] + 9., c[1] + 9., Mods::default(), 1);
            b.app.release(c[0] + 9., c[1] + 9.);
            b.paint();
            assert_eq!(entry(&b, a), c);
            let m = b.app.menu.as_ref().unwrap();
            assert!(m.up.is_none() && m.which.is_some());
            assert_eq!((Some((m.x, m.y)), marks(&b)), (at, all - k - 1));
        }
        b.key(Key::Esc, false);
        assert!(b.app.menu.is_none());
    }
    #[test]
    fn no_separator_is_left_alone() {
        let (a, z) = (Some((Action::Undo, false)), Some((Action::Bold, false)));
        let bar = [a, None, Some((Action::Redo, false)), None, z, None];
        let mut s = State::default();
        let mut with = |v: &[Action]| {
            *s.out(Bar::Text) = v.iter().map(|a| name(*a)).collect();
            s.without(Bar::Text, &bar, None)
        };
        assert_eq!(with(&[]), [false; 6]);
        assert_eq!(with(&[Action::Redo]), [false, false, true, true, false, true]);
        assert_eq!(with(&[Action::Undo]), [true, true, false, false, false, true]);
        assert_eq!(with(&[Action::Undo, Action::Redo, Action::Bold]), [true; 6]);
    }
    #[test]
    fn each_program_has_its_own() {
        let mut b = Bench::table();
        b.paint();
        b.action(Action::Shared(Cmd::Buttons));
        press(&mut b, Action::Bold);
        assert!(!on_bar(&b).contains(&Action::Bold));
        b.app.make(Action::NewDocument);
        b.paint();
        assert!(on_bar(&b).contains(&Action::Bold));
    }
}

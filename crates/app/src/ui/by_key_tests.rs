//! Every dialog with the keyboard alone: all that is painted in one can be reached with Tab, back with
//! Shift+Tab, shows that it has the keyboard and does what it is for.
use super::*;
use dialog::{Act, Ctl};
use std::collections::BTreeSet;

/// What a control is called here: by its number, or by what it does without its numbers.
fn control(a: Action) -> Option<String> {
    let id = match a {
        Action::Dialog(Act::Nothing | Act::Board) => return None,
        Action::Dialog(Act::Accept) => dialog::ACCEPT,
        Action::Dialog(Act::Cancel) => dialog::CANCEL,
        Action::TextField(FieldId::Dialog(i)) => i,
        Action::Dialog(Act::Toggle(i) | Act::Choose(i, _) | Act::DropDown(i) | Act::Palette(i) | Act::Combo(i, _) | Act::Button(i) | Act::Grid(i, _) | Act::Cuts(i, _) | Act::Color(i, _)) => i,
        a => return Some(ring::kind(a)),
    };
    Some(id.to_string())
}
impl Walk {
    fn dialog_shown(&self) -> Option<&dialog::Dialog> {
        self.app.dialog.as_ref().or_else(|| self.app.shown_form()).filter(|_| self.app.ring_name().is_none())
    }
    /// The controls painted in front.
    fn painted_controls(&self) -> BTreeSet<String> {
        if let Some(d) = self.dialog_shown() {
            let from = front(&self.app.areas, self.size.0 as f32, self.size.1 as f32);
            // The list that a box to look in it fills has the keyboard with it.
            let form = self.app.dialog.is_none();
            let _ = d;
            return self.app.areas[from..].iter().filter_map(|z| control(z.1)).map(|s| match s.parse::<u8>() {
                Ok(i) if form && (128..dialog::CANCEL).contains(&i) => (i - 128).to_string(),
                _ => s,
            }).collect();
        }
        self.app.ring_controls()
    }
    /// The one with the keyboard.
    fn at_key(&self) -> Option<String> {
        match self.dialog_shown() {
            Some(d) => {
                let (v, at) = d.access_controls();
                v.iter().any(|c| c.id == at).then(|| at.to_string())
            }
            None => self.app.ring_at(),
        }
    }
    pub(super) fn tab(&mut self, back: bool) {
        // The cells of a grid and the lines with levels take Tab for them.
        let ctrl = self.app.dialog.as_ref().is_some_and(|d| d.in_grid() || d.in_levels());
        self.app.key(Key::Tab, Mods { shift: back, ctrl, ..Default::default() }, None);
        self.settle();
    }
    fn title(&self) -> String {
        match self.dialog_shown() {
            Some(d) => d.access_title(),
            None => format!("{:?}", self.app.ring_name()),
        }
    }
    /// Closes whatever is open.
    pub(super) fn close_all(&mut self) {
        for _ in 0..8 {
            if !self.app.modal() && self.app.picker.open.is_none() {
                break;
            }
            self.app.key(Key::Esc, Mods::default(), None);
            self.settle();
        }
    }
    /// What is wrong with the dialog in front.
    fn by_key(&mut self, wrong: &mut Vec<String>) {
        let painted = self.painted_controls();
        let mut seen = vec![];
        // In printing there are its rows between them.
        for _ in 0..painted.len() + 40 {
            let before = self.px.clone();
            self.tab(false);
            let Some(at) = self.at_key() else { continue };
            if painted.len() > 1 && before == self.px {
                wrong.push(format!("{at}: it is not seen that it has the keyboard"));
            }
            if seen.contains(&at) {
                break;
            }
            seen.push(at);
        }
        let reached: BTreeSet<String> = seen.iter().cloned().collect();
        let missing: Vec<_> = painted.difference(&reached).collect();
        if !missing.is_empty() {
            wrong.push(format!("not reached: {missing:?} (reached {seen:?})"));
        }
        // The other way.
        let first = self.at_key();
        let mut back = vec![];
        for _ in 0..seen.len() + 40 {
            self.tab(true);
            back.extend(self.at_key());
            if first.is_none() || self.at_key() == first {
                break;
            }
        }
        back.reverse();
        let k = seen.iter().position(|s| Some(s) == first.as_ref()).unwrap_or(0);
        let turned: Vec<String> = seen[k..].iter().chain(&seen[..k]).cloned().collect();
        if back != turned {
            wrong.push(format!("back it is {back:?}, and forward {turned:?}"));
        }
    }
    /// Takes the keyboard to a control.
    fn go(&mut self, to: &str) -> bool {
        for _ in 0..60 {
            if self.at_key().as_deref() == Some(to) {
                return true;
            }
            self.tab(false);
        }
        false
    }
    fn value(&self, id: u8) -> Option<(Ctl, usize, usize)> {
        self.dialog_shown()?.access_controls().0.iter().find(|c| c.id == id).map(|c| (c.kind, c.value, c.options))
    }
    /// The controls of a dialog that do nothing with the keys that are for them.
    fn keys_do(&mut self, wrong: &mut Vec<String>) {
        let Some(d) = self.dialog_shown() else { return };
        let v: Vec<u8> = d.access_controls().0.iter().map(|c| c.id).collect();
        for id in v {
            let Some((kind, value, options)) = self.value(id) else { continue };
            let name = id.to_string();
            let keys: &[Key] = match kind {
                Ctl::Check => &[Key::Char(' ')],
                Ctl::Combo | Ctl::List if options > 1 => &[Key::Down, Key::Up],
                Ctl::Tabs if options > 1 => &[Key::Right, Key::Left],
                Ctl::Color => &[Key::Char(' ')],
                _ => continue,
            };
            if !self.go(&name) {
                continue;
            }
            let title = self.title();
            let mut done = false;
            for k in keys {
                self.app.key(*k, Mods::default(), Some(" ").filter(|_| *k == Key::Char(' ')));
                self.settle();
                // A list of what can be added puts it in the line it goes to, which takes the keyboard, and is empty again.
                let added = kind == Ctl::Combo && value == 0 && self.at_key().is_some_and(|k| k != name);
                done |= added || kind == Ctl::Color && self.app.picker.open.is_some() || self.value(id).is_none_or(|v| v.1 != value) || self.title() != title;
                if done {
                    break;
                }
            }
            if self.app.picker.open.is_some() {
                if !std::mem::replace(&mut self.colors_seen, true) {
                    self.by_key(wrong);
                }
                self.app.key(Key::Esc, Mods::default(), None);
                self.settle();
            }
            if !done {
                wrong.push(format!("{id} ({kind:?}, {value} of {options}): the keys do nothing, {:?} {:?}", self.at_key(), self.value(id).map(|v| v.1)));
            }
            if self.title() != title {
                break;
            }
        }
    }
}
/// How to get to a dialog: an order, and the buttons and the pages to press there.
type Path = (Action, Vec<Do>);
#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Button(u8),
    Page(u8, usize),
}
impl Walk {
    fn open_path(&mut self, p: &Path) -> bool {
        self.close_all();
        self.app.open_without_button(p.0);
        self.settle();
        for d in &p.1 {
            let a = match *d {
                Do::Button(i) => Act::Button(i),
                Do::Page(i, k) => Act::Choose(i, k as u16),
            };
            self.app.make(Action::Dialog(a));
            self.settle();
        }
        self.app.modal() && self.app.menu.is_none() && self.app.show.is_none() && self.app.prompt.is_none() && (self.dialog_shown().is_some() || self.app.ring_name().is_some())
    }
}

#[test]
fn every_dialog_of_a_text_by_key() {
    by_key_from(&orders_text::STARTS[..4], 40);
}
#[test]
fn every_dialog_of_a_sheet_by_key() {
    by_key_from(&orders_text::STARTS[4..9], 40);
}
#[test]
fn every_dialog_of_slides_by_key() {
    by_key_from(&orders::STARTS, 40);
}
/// All those that the orders open, from each of these places: at least so many.
fn by_key_from(starts: &[Start], least: usize) {
    let only = std::env::var("BY_KEY").unwrap_or_default();
    let _kept = named::Kept::a_lot();
    let (mut titles, mut opened, mut wrong) = (HashSet::<String>::new(), HashSet::<String>::new(), vec![]);
    for &(name, make) in starts {
        let mut w = Walk::new(make, SIZE, false);
        for (order, a) in w.orders() {
            let s = format!("{a:?}");
            // It leaves the program or starts the show, or its dialog was seen.
            if ["Libreoffice", "Quit", "Close", "Theme"].iter().any(|x| s.starts_with(x)) || opened.contains(&s) || !order.contains(&only) {
                continue;
            }
            let mut queue: Vec<Path> = vec![(a, vec![])];
            let mut any = false;
            while let Some(p) = queue.pop() {
                if !w.open_path(&p) {
                    continue;
                }
                any = true;
                let page = p.1.iter().filter(|d| matches!(d, Do::Page(..))).count();
                let what = format!("{} {:?} {:?}", w.title(), w.painted_controls(), page);
                if !titles.insert(what) {
                    continue;
                }
                let mut v = vec![];
                w.named(&mut v);
                w.by_key(&mut v);
                w.open_path(&p);
                w.keys_do(&mut v);
                wrong.extend(v.into_iter().map(|e| format!("[{name}] {order} {:?} «{}»: {e}", p.1, w.title())));
                if p.1.len() < 3 && w.open_path(&p) {
                    let Some(d) = w.dialog_shown() else { continue };
                    let more = |d: Do| (p.0, p.1.iter().copied().chain([d]).collect::<Vec<_>>());
                    for c in d.access_controls().0 {
                        match c.kind {
                            Ctl::Button if c.id < dialog::CANCEL => queue.push(more(Do::Button(c.id))),
                            Ctl::Tabs if page == 0 => queue.extend((0..c.options).map(|k| more(Do::Page(c.id, k)))),
                            _ => {}
                        }
                    }
                }
            }
            w.close_all();
            // Those that open one say so in their name: the others are not tried with each start.
            if any || !order.contains('…') {
                opened.insert(s);
            }
            if !any || w.app.modal() || w.app.tabs.len() != 1 {
                w = Walk::new(make, SIZE, false);
            }
        }
    }
    eprintln!("{} dialogs and pages", titles.len());
    assert!(!only.is_empty() || titles.len() >= least, "{}", titles.len());
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
const SIZE: (usize, usize) = (1180, 900);

/// Whether something is open, and what it and the document say.
type Left = (bool, Option<String>, Option<String>);
/// Escape leaves a dialog and the keyboard is where it was, also in the one it was opened from;
/// Enter does what its main button does.
fn leaves_and_accepts(starts: &[Start]) {
    let only = std::env::var("BY_KEY").unwrap_or_default();
    let (mut titles, mut wrong) = (HashSet::<String>::new(), vec![]);
    for &(name, make) in starts {
        let mut w = Walk::new(make, SIZE, false);
        for (order, a) in w.orders() {
            let s = format!("{a:?}");
            if ["Libreoffice", "Quit", "Close", "Theme"].iter().any(|x| s.starts_with(x)) || !order.contains(&only) || !order.contains('…') {
                continue;
            }
            let mut fresh = false;
            let mut queue: Vec<Path> = vec![(a, vec![])];
            while let Some(p) = queue.pop() {
                w.close_all();
                let before = w.with_keyboard();
                if !w.open_path(&p) {
                    fresh |= w.app.tabs.len() != 1 || w.app.modal();
                    continue;
                }
                fresh = true;
                let title = w.title();
                if !titles.insert(format!("{title} {:?}", p.1)) {
                    w.close_all();
                    continue;
                }
                let what = format!("[{name}] {order} {:?} «{title}»", p.1);
                if p.1.is_empty() {
                    queue.extend(w.dialog_shown().map(|d| d.access_controls().0).unwrap_or_default().iter().filter(|c| c.kind == Ctl::Button && c.id < dialog::CANCEL).map(|c| (p.0, vec![Do::Button(c.id)])));
                }
                // Out of it.
                w.app.key(Key::Esc, Mods::default(), None);
                w.settle();
                match p.1.first() {
                    Some(Do::Button(b)) if w.app.modal() && w.title() != title => {
                        if w.dialog_shown().is_some() && w.at_key() != Some(b.to_string()) {
                            wrong.push(format!("{what}: Escape goes back to {:?}, not to its button", w.at_key()));
                        }
                    }
                    // The first one leaves waiting for the keys of an order.
                    Some(_) if title == "Cambiar los atajos de teclado" => {}
                    // Going through the records of a sheet goes through its cells.
                    Some(_) if title == "Formulario de datos" => {}
                    _ if w.app.modal() => wrong.push(format!("{what}: Escape does not close it")),
                    _ if w.with_keyboard() != before => wrong.push(format!("{what}: the keyboard was in {before:?} and is in {:?}", w.with_keyboard())),
                    _ => {}
                }
                if !p.1.is_empty() {
                    continue;
                }
                // Enter, as its main button if it is not on another one; with Ctrl where it starts a line.
                let mut after = vec![];
                for key in [false, true] {
                    let mut w = Walk::new(make, SIZE, false);
                    if !w.open_path(&p) || w.dialog_shown().is_none() || !w.painted_controls().contains(&dialog::ACCEPT.to_string()) || w.on_a_button() {
                        break;
                    }
                    // What another thread works out may not be there yet: again when it comes. Its answer takes the
                    // note away, so that it is looked at before anything else is done.
                    let working = |w: &Walk| w.app.dialog.as_ref().is_some_and(|d| d.note.as_deref() == Some("Aún se está calculando"));
                    if key {
                        w.app.key(Key::Enter, Mods::default(), None);
                    } else {
                        w.app.make(Action::Dialog(Act::Accept));
                    }
                    let mut wait = working(&w);
                    w.settle();
                    if key && !wait && w.app.modal() && w.title() == title && after.first().is_some_and(|b: &Left| !b.0 || b.1 != w.app.dialog.as_ref().and_then(|d| d.note.clone())) {
                        w.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
                        wait = working(&w);
                        w.settle();
                    }
                    let began = std::time::Instant::now();
                    while wait {
                        assert!(began.elapsed().as_secs() < 120, "still working it out");
                        // It may have come while the window was painted: then there is nothing else to wait for.
                        if let Ok(e) = w.rx.recv_timeout(std::time::Duration::from_millis(100)) {
                            w.app.handle_event(e);
                        }
                        w.app.make(Action::Dialog(Act::Accept));
                        wait = working(&w);
                        w.settle();
                    }
                    // That one is accepted, and says what came of it when its thread has done it.
                    while title == "Quitar el fondo" && w.app.dialog.as_ref().is_some_and(|d| d.note.is_none()) {
                        assert!(began.elapsed().as_secs() < 120, "it does not say what it has done");
                        if let Ok(e) = w.rx.recv_timeout(std::time::Duration::from_millis(100)) {
                            w.app.handle_event(e);
                        }
                    }
                    after.push((w.app.modal(), w.app.dialog.as_ref().and_then(|d| d.note.clone()), w.app.tabs.first().and_then(|t| t.note.clone())));
                }
                if after.len() == 2 && after[0] != after[1] {
                    wrong.push(format!("{what}: with its button {:?}, with Enter {:?}", after[0], after[1]));
                }
            }
            if fresh {
                w = Walk::new(make, SIZE, false);
            }
        }
    }
    eprintln!("{} dialogs", titles.len());
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
impl Walk {
    fn on_a_button(&self) -> bool {
        let at = self.at_key().and_then(|s| s.parse::<u8>().ok());
        at.and_then(|i| self.value(i).filter(|_| i < dialog::CANCEL)).is_some_and(|v| v.0 == Ctl::Button)
    }
    /// What a screen reader is told that has the keyboard.
    fn with_keyboard(&mut self) -> String {
        crate::a11y::set_on(true);
        self.paint(1.);
        let t = self.app.access_tree();
        crate::a11y::set_on(false);
        let n = t.nodes.iter().find(|n| n.0 == t.focus).map(|n| &n.1);
        n.map_or_else(|| "nothing".into(), |n| format!("{:?} {}", n.role(), n.label().unwrap_or_default()))
    }
}
#[test]
fn escape_and_enter_in_a_text() {
    leaves_and_accepts(&orders_text::STARTS[..4]);
}
#[test]
fn escape_and_enter_in_a_sheet() {
    leaves_and_accepts(&orders_text::STARTS[4..9]);
}
#[test]
fn escape_and_enter_in_slides() {
    leaves_and_accepts(&orders::STARTS);
}

//! The user's own shortcuts: a list that goes before the tables. Each says where it works, the
//! combination and what it does: an order, what another key of the program does, or nothing.
//!
//! They are kept in the settings, one per line (`atajo_01=textos|Ctrl+Mayús+L|Writer(Link)`).
//! What is not understood, such as an order of a later version, is left alone there.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::settings::Settings;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The settings with them start like this.
const PREFIX: &str = "atajo_";
/// More than these are not read.
pub(super) const MOST: usize = 300;
/// The kinds of document with shortcuts of their own.
pub(super) const PLACES: [At; 3] = [Writer, Sheet, Slides];

#[derive(Clone, Copy)]
pub(super) struct Mine {
    /// As those of the tables, so that everything that reads them reads these.
    pub entry: Entry,
    key: (Key, Mods),
}
#[derive(Clone, Default)]
pub(super) struct List {
    /// Those of one kind of document before those of all.
    pub list: Vec<Mine>,
    /// What other versions wrote.
    kept: Vec<String>,
}
/// What an own shortcut makes of a key.
pub(in crate::ui) enum Own {
    /// It is not one of them.
    Not,
    /// It is as if this one had been pressed.
    Key(Key, Mods),
    Done(Option<WindowCommand>),
}
/// What a window has of them.
#[derive(Default)]
pub(in crate::ui) struct State {
    /// `None` until they are read from the settings.
    list: RefCell<Option<Rc<List>>>,
    /// Changes with the list.
    pub(super) version: Cell<u32>,
    /// The dialog that changes them, while it is open.
    pub(super) dialog: RefCell<std::rc::Weak<change::Waiting>>,
}
impl State {
    pub(in crate::ui) fn forget(&self) {
        *self.list.borrow_mut() = None;
        self.version.set(self.version.get() + 1);
    }
    pub(in crate::ui) fn version(&self) -> u32 {
        self.version.get()
    }
}

/// An order that can be given a shortcut.
#[derive(Clone, Copy, Debug)]
pub(super) struct Item {
    /// Its name and the menu it is in, or empty.
    pub name: &'static str,
    pub menu: &'static str,
    /// The order of the menus.
    pub order: Option<Action>,
    /// The place in `COMMON` of the key that does it, when the tables only know that.
    pub same: Option<u16>,
    /// Where it works.
    pub at: At,
}
impl Item {
    /// Whether a shortcut is one of its own.
    pub fn has(&self, e: &Entry) -> bool {
        self.order.is_some_and(|a| gives(e, a, &|at, keys| SAME.iter().any(|x| x.0 == at && x.1 == keys && x.2 == a)))
            || self.same.is_some_and(|i| e.2 == Action::Keys(Do::Same(i)) || e.2 == ELSEWHERE && COMMON.get(i as usize).is_some_and(|x| (x.0, x.1) == (e.0, e.1)))
    }
    /// The kinds of document it is in.
    pub fn places(&self) -> impl Iterator<Item = At> + use<> {
        let at = self.at;
        PLACES.into_iter().filter(move |p| fits(at, *p))
    }
    fn what(&self) -> Action {
        match self.same {
            Some(i) => Action::Keys(Do::Same(i)),
            None => self.order.unwrap_or(Action::Keys(Do::Nothing)),
        }
    }
}
/// Whether what is for `at` works in documents of the kind `place`.
fn fits(at: At, place: At) -> bool {
    at == All || at == place || at == Letters && place != Sheet
}
/// The orders of a kind of document, each once: those of its menus and those of the tables.
pub(super) fn items(k: menus::Kind, set: Set) -> Vec<Item> {
    use menus::Kind;
    let place = place_of(k);
    let same = |a: Action| SAME.iter().find(|x| x.2 == a && fits(x.0, place)).and_then(|x| COMMON.iter().position(|e| (e.0, e.1) == (x.0, x.1))).map(|i| i as u16);
    let of = |k| menus::named_orders(k);
    let others: Vec<Vec<(&str, &str, Action)>> = [Kind::Writer, Kind::Calc, Kind::Impress, Kind::Draw].into_iter().filter(|x| *x != k).map(of).collect();
    let mut v: Vec<Item> = vec![];
    for (name, menu, a) in of(k) {
        if !v.iter().any(|i| i.order == Some(a)) {
            let everywhere = others.iter().all(|o| o.iter().any(|x| x.2 == a));
            v.push(Item { name, menu, order: Some(a), same: same(a), at: if everywhere { All } else { place } });
        }
    }
    for (name, menu, a) in my_bars::only_in_ribbon(k) {
        if !v.iter().any(|i| i.order == Some(a)) {
            v.push(Item { name, menu, order: Some(a), same: same(a), at: place });
        }
    }
    for e in tables(set).filter(|e| fits(e.0, place)) {
        if e.2 == ELSEWHERE {
            let Some(i) = COMMON.iter().position(|x| (x.0, x.1) == (e.0, e.1)) else { continue };
            if !SAME.iter().any(|x| (x.0, x.1) == (e.0, e.1) && v.iter().any(|v| v.order == Some(x.2))) {
                v.push(Item { name: e.3, menu: "", order: None, same: Some(i as u16), at: if e.0 == All { All } else { place } });
            }
        } else if !v.iter().any(|i| i.order == Some(e.2)) {
            v.push(Item { name: e.3, menu: "", order: Some(e.2), same: None, at: if e.0 == All { All } else { place } });
        }
    }
    v
}
/// The kind of document of a bar, for the shortcuts.
fn place_of(k: menus::Kind) -> At {
    match k {
        menus::Kind::Calc => Sheet,
        menus::Kind::Impress | menus::Kind::Draw => Slides,
        _ => Writer,
    }
}

/// A combination that lives as long as the program: there are only so many.
fn kept(s: &str) -> &'static str {
    static TEXTS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(vec![]);
    let mut v = TEXTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = v.iter().find(|x| **x == s) {
        return x;
    }
    let x: &'static str = Box::leak(s.to_string().into_boxed_str());
    v.push(x);
    x
}
fn place_name(a: At) -> &'static str {
    match a {
        All => "todo",
        Writer | Letters => "textos",
        Sheet => "hojas",
        Slides => "diapositivas",
    }
}

/// Why a combination cannot be a shortcut, if it cannot.
pub(super) fn refused(k: Key, m: Mods) -> Option<&'static str> {
    let f = matches!(k, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12);
    let moves = matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Enter | Key::Tab | Key::Backspace | Key::Delete);
    match k {
        Key::Esc | Key::ContextMenu => Some("Esa tecla no puede ser un atajo"),
        _ if f => None,
        _ if moves && !(m.ctrl && m.alt) => Some("Con esa tecla hacen falta Ctrl y Alt"),
        _ if m.alt && !m.ctrl => Some("Alt y una letra abre los menús: añade Ctrl"),
        _ if !m.ctrl => Some("Hace falta Ctrl o una tecla de función"),
        _ => None,
    }
}

impl List {
    pub fn read(s: &Settings) -> List {
        List::of_lines(s.starting(PREFIX).map(|x| x.1))
    }
    /// From how they are written, one in each line.
    pub fn of_lines<'a>(lines: impl Iterator<Item = &'a str>) -> List {
        let mut l = List::default();
        let lines: Vec<&str> = lines.filter(|v| !v.is_empty()).take(MOST).collect();
        if lines.is_empty() {
            return l;
        }
        // The orders by how they are written. Only made when there is something to look for.
        let mut known: Vec<(String, Action, &'static str)> = vec![];
        for k in [menus::Kind::Writer, menus::Kind::Calc, menus::Kind::Impress, menus::Kind::Draw] {
            known.extend(items(k, Set::Usual).into_iter().filter_map(|i| Some((format!("{:?}", i.order?), i.order?, i.name))));
        }
        let every = [SPANISH, SPANISH_LIBREOFFICE, FRENCH, GERMAN, ENGLISH, LIBREOFFICE, COMMON, TABLES, MICROSOFT, MICROSOFT_ENGLISH, SPANISH_MICROSOFT];
        known.extend(every.into_iter().flatten().filter(|e| e.2 != ELSEWHERE).map(|e| (format!("{:?}", e.2), e.2, e.3)));
        for line in lines {
            match one(line, &known) {
                Some(e) => l.put(e),
                None => l.kept.push(line.to_string()),
            }
        }
        l
    }
    pub fn write(&self, s: &mut Settings) {
        let old: Vec<String> = s.starting(PREFIX).map(|x| x.0.to_string()).collect();
        for k in old {
            s.remove(&k);
        }
        for (i, v) in self.lines().into_iter().enumerate() {
            s.set(&format!("{PREFIX}{:03}", i + 1), v);
        }
    }
    pub fn lines(&self) -> Vec<String> {
        let mine = self.list.iter().map(|x| {
            let what = match x.entry.2 {
                Action::Keys(Do::Nothing) => "-".into(),
                Action::Keys(Do::Same(i)) => COMMON.get(i as usize).map(|e| format!("={}:{}", place_name(e.0), e.1)).unwrap_or_default(),
                a => format!("{a:?}"),
            };
            format!("{}|{}|{what}", place_name(x.entry.0), x.entry.1)
        });
        mine.chain(self.kept.iter().cloned()).take(MOST).collect()
    }
    /// Adds one, in place of what there was for the same keys in the same place.
    fn put(&mut self, e: Entry) {
        let Some(key) = parse(e.1) else { return };
        self.list.retain(|x| (x.entry.0, x.entry.1) != (e.0, e.1));
        self.list.push(Mine { entry: e, key });
        self.list.light_sort_by_key(|x| x.entry.0 == All);
    }
    fn factory(place: At, keys: &str, set: Set) -> Option<Entry> {
        tables(set).find(|e| e.1 == keys && fits(e.0, place)).copied()
    }
    /// What a combination does in a kind of document.
    pub fn given(&self, place: At, keys: &str, set: Set) -> Option<Entry> {
        self.list.iter().map(|x| x.entry).find(|e| e.1 == keys && fits(e.0, place)).or_else(|| List::factory(place, keys, set)).filter(|e| e.2 != Action::Keys(Do::Nothing))
    }
    /// The combinations of an order, the user's first.
    pub fn keys(&self, item: &Item, set: Set) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = vec![];
        for e in self.list.iter().map(|x| x.entry).chain(tables(set).copied()) {
            if item.has(&e) && !v.contains(&e.1) && item.places().any(|p| fits(e.0, p) && self.given(p, e.1, set).is_some_and(|x| item.has(&x))) {
                v.push(e.1);
            }
        }
        v
    }
    /// Gives a combination to an order; whoever had it loses it.
    pub fn give(&mut self, item: &Item, keys: &'static str, set: Set) {
        self.list.retain(|x| x.entry.1 != keys || x.entry.0 != item.at && item.at != All);
        if !item.places().all(|p| self.given(p, keys, set).is_some_and(|e| item.has(&e))) {
            self.put(Entry(item.at, keys, item.what(), item.name));
        }
    }
    /// Takes a combination from an order.
    pub fn take(&mut self, item: &Item, keys: &'static str, set: Set) {
        self.list.retain(|x| x.entry.1 != keys || !item.has(&x.entry));
        for p in item.places() {
            if self.given(p, keys, set).is_some_and(|e| item.has(&e)) {
                self.put(Entry(p, keys, Action::Keys(Do::Nothing), ""));
            }
        }
    }
    /// An order has again the combinations of the tables, and only those.
    pub fn restore(&mut self, item: &Item, set: Set) {
        self.list.retain(|x| !item.has(&x.entry) && !item.places().any(|p| fits(x.entry.0, p) && List::factory(p, x.entry.1, set).is_some_and(|e| item.has(&e))));
    }
}
/// A line of the settings.
fn one(line: &str, known: &[(String, Action, &'static str)]) -> Option<Entry> {
    let place = |s: &str| [All, Writer, Sheet, Slides].into_iter().find(|p| place_name(*p) == s);
    // The combination can be the bar itself.
    let (at, rest) = line.split_once('|')?;
    let cut = rest.char_indices().skip(1).find(|c| c.1 == '|')?.0;
    let cut = if rest[cut + 1..].starts_with('|') { cut + 1 } else { cut };
    let (keys, what) = (&rest[..cut], &rest[cut + 1..]);
    let (k, m) = parse(keys)?;
    let fixed = matches!(k, Key::Enter | Key::Char(' ')) && m.shift && !m.ctrl;
    if fixed || matches!(k, Key::Esc | Key::ContextMenu) || what != "-" && refused(k, m).is_some() {
        return None;
    }
    let keys = kept(&write(k, m)?);
    let (action, name) = if what == "-" {
        (Action::Keys(Do::Nothing), "")
    } else if let Some(s) = what.strip_prefix('=') {
        let (p, s) = s.split_once(':')?;
        let i = COMMON.iter().position(|e| e.2 == ELSEWHERE && e.1 == s && place_name(e.0) == p)?;
        (Action::Keys(Do::Same(i as u16)), COMMON[i].3)
    } else {
        known.iter().find(|x| x.0 == what).map(|x| (x.1, x.2))?
    };
    Some(Entry(place(at)?, keys, action, name))
}
/// The combination as the tables write it, for as long as the program runs.
pub(super) fn text(k: Key, m: Mods) -> Option<&'static str> {
    write(k, m).map(|s| kept(&s))
}

impl App {
    pub(super) fn own_keys(&self) -> Rc<List> {
        if let Some(l) = &*self.own_keys.list.borrow() {
            return l.clone();
        }
        // Tests share the process, and have no settings.
        let l = Rc::new(if cfg!(test) { List::default() } else { List::read(&crate::settings::current()) });
        *self.own_keys.list.borrow_mut() = Some(l.clone());
        l
    }
    /// As they go in a file with the bars.
    pub(in crate::ui) fn keys_as_lines(&self) -> Vec<String> {
        self.own_keys().lines()
    }
    pub(in crate::ui) fn keys_from_lines(&mut self, v: &[String]) {
        self.set_own_keys(List::of_lines(v.iter().map(String::as_str)));
    }
    /// The shortcuts that some lines would change, to be read, and how many of them would do nothing.
    pub(in crate::ui) fn keys_that_change(&self, v: &[String]) -> (Vec<String>, usize) {
        let (old, new) = (self.own_keys(), List::of_lines(v.iter().map(String::as_str)));
        let there = |l: &List, e: &Entry| l.list.iter().any(|x| (x.entry.0, x.entry.1, x.entry.2) == (e.0, e.1, e.2));
        let say = |e: &Entry| {
            let place = match e.0 {
                All => "",
                Sheet => "RustyCalc",
                Slides => "RustyImpress",
                Writer | Letters => "RustyWriter",
            };
            let what = if e.2 == Action::Keys(Do::Nothing) { crate::lang::tr("Nada").to_string() } else { name(e.3) };
            format!("{}: {what}\t{place}", crate::lang::shortcut(e.1))
        };
        let mut o: Vec<String> = new.list.iter().map(|x| &x.entry).filter(|e| !there(&old, e)).map(say).collect();
        // Those of now that the file does not have, nor gives to another.
        let gone = old.list.iter().map(|x| &x.entry).filter(|e| !new.list.iter().any(|x| (x.entry.0, x.entry.1) == (e.0, e.1)));
        o.extend(gone.map(|e| format!("{}: {}", crate::lang::shortcut(e.1), crate::lang::tr("Como de fábrica"))));
        (o, new.kept.len() + v.len().saturating_sub(MOST))
    }
    /// Whether an order can have a shortcut.
    pub(in crate::ui) fn has_keys_of(&self, k: menus::Kind, a: Action) -> bool {
        items(k, Set::Usual).iter().any(|i| i.order == Some(a))
    }
    pub(super) fn set_own_keys(&mut self, l: List) {
        if let Err(e) = crate::settings::change(|s| l.write(s)) {
            self.notify(e);
        }
        self.own_keys.forget();
        *self.own_keys.list.borrow_mut() = Some(Rc::new(l));
        self.program.ask(windows::Ask::Settings(self.window));
    }
    /// The user made that key do something else.
    pub(in crate::ui) fn is_own_key(&self, k: Key, m: Mods) -> bool {
        self.own_keys().list.iter().any(|x| x.key == (k, m))
    }
    /// The first to see a key. What is typed is let through after looking at its modifiers.
    #[inline]
    pub(in crate::ui) fn own_key(&mut self, k: Key, m: Mods) -> Own {
        let typed = match k {
            Key::Char(_) | Key::Enter | Key::Tab | Key::Backspace | Key::Delete | Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End | Key::PageUp | Key::PageDown => !m.ctrl && !m.alt,
            _ => false,
        };
        if typed && self.dialog.is_none() { Own::Not } else { self.own_key_slow(k, m) }
    }
    fn own_key_slow(&mut self, k: Key, m: Mods) -> Own {
        if self.change_key(k, m) {
            return Own::Done(None);
        }
        let own = self.own_keys();
        if own.list.is_empty() || self.modal() {
            return Own::Not;
        }
        let k = if let Key::Char(c) = k { Key::Char(lower(c)) } else { k };
        let Some(e) = own.list.iter().find(|x| x.key == (k, m) && self.here(x.entry.0)).map(|x| x.entry) else { return Own::Not };
        let as_key = |i: u16| COMMON.get(i as usize).and_then(|e| parse(e.1)).map_or(Own::Done(None), |(k, m)| Own::Key(k, m));
        // In a text field, its own keys (copy, paste, the arrows) go on, whatever else is changed.
        if self.focus.is_some() || self.sheet_name.is_some() {
            return match e.2 {
                Action::Keys(Do::Same(i)) => as_key(i),
                a if always(a) => Own::Done(self.make(a)),
                _ if self.factory().find(|x| is(x.1, k, m)).is_some_and(|x| always(x.2) || (x.0, x.2) == (All, ELSEWHERE)) => Own::Done(None),
                _ => Own::Not,
            };
        }
        match e.2 {
            Action::Keys(Do::Nothing) => Own::Done(None),
            Action::Keys(Do::Same(i)) => as_key(i),
            a => {
                let usual = self.factory().find(|x| x.2 == a).and_then(|x| parse(x.1));
                match usual {
                    // While a cell is typed, some orders are for its letters.
                    Some((k, m)) if (self.is_editing() || self.writes_in_shape()) && !always(a) => Own::Key(k, m),
                    Some(_) => Own::Done(self.make(a)),
                    None => Own::Done(self.order_now(a)),
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "custom_tests.rs"]
mod tests;

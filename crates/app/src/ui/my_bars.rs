//! What each person changes of the bars of a program: the orders of the quick access bar and of
//! the format bar, and what the ribbon has, in Tools > Customize Toolbars or with the right button.
//!
//! It is kept in a file of its own (`file`), where an order goes by a name that does not depend on
//! where it is (`orders`). Without that file nothing here is made nor asked.
use super::bar::{op, rule, Choice};
use super::menus::{self, table::ribbon as places, Kind};
use super::ribbon::icons::Icon;
use super::*;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, OnceLock, RwLock};

mod dialog;
mod file;
mod format;
mod orders;
pub(super) mod other_names;
mod own;
mod quick;
#[cfg(test)]
mod tests;
use file::All;
pub(super) use orders::catalog;
use orders::{by_key, by_order, Known};
pub(super) use format::{out, Slot};
pub(super) use own::tabs;
pub(super) use quick::FACTORY as QUICK_FACTORY;

/// The programs with bars that can be changed, as `Mine` has them.
const KINDS: [Kind; 4] = [Kind::Writer, Kind::Calc, Kind::Impress, Kind::Draw];
fn has_bars(k: Kind) -> bool {
    !matches!(k, Kind::Viewer | Kind::Empty)
}

/// What the dialog begins with.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Which {
    Quick,
    Format,
    Ribbon,
}
/// Orders of the bars themselves. The numbers are places in the catalog of the program.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// The dialog.
    Open(Which),
    /// The list at the end of the quick access bar.
    Menu,
    Add(u16),
    Remove(u16),
    /// The quick access bar as it was.
    Factory,
    /// The shortcut of the order in this place of the catalog.
    Keys(u16),
}
pub(super) const fn bars(o: Op) -> Action {
    Action::MyBars(o)
}

/// What was changed, with its orders already found.
pub(super) struct Mine {
    all: All,
    quick: [OnceLock<Vec<Option<usize>>>; 4],
    bar: [OnceLock<Option<Vec<format::Piece>>>; 4],
    tabs: [OnceLock<&'static [ribbon::Tab]>; 4],
}
impl Mine {
    fn new(all: All) -> Mine {
        Mine { all, quick: Default::default(), bar: Default::default(), tabs: Default::default() }
    }
    /// The quick access bar: places in the catalog, or a separator. What is not known is not there,
    /// and neither are the separators left alone.
    fn quick(&self, k: Kind) -> &[Option<usize>] {
        let Some(b) = self.all.of.get(k as usize) else { return &[] };
        self.quick[k as usize].get_or_init(|| tidy(k, b.quick.as_deref().unwrap_or_default()))
    }
    /// The format bar, if it was changed.
    fn bar(&self, k: Kind) -> Option<&[format::Piece]> {
        let b = self.all.of.get(k as usize)?;
        self.bar[k as usize].get_or_init(|| Some(format::pieces(k, b.bar.as_ref()?))).as_deref()
    }
}
fn tidy(k: Kind, v: &[String]) -> Vec<Option<usize>> {
    let mut o: Vec<Option<usize>> = vec![];
    for x in v {
        if x == file::LINE {
            if matches!(o.last(), Some(Some(_))) {
                o.push(None);
            }
        } else if let Some(i) = by_key(k, x).filter(|i| !o.contains(&Some(*i))) {
            o.push(Some(i));
        }
    }
    while o.last() == Some(&None) {
        o.pop();
    }
    o
}

/// The same for all the windows. 0 not read yet, 1 nothing changed, 2 something.
static HOW: AtomicU8 = AtomicU8::new(0);
static NOW: RwLock<Option<Arc<Mine>>> = RwLock::new(None);
#[cfg(test)]
thread_local! {
    /// Tests run in parallel threads: each has its own.
    static IN_TEST: std::cell::RefCell<Option<Arc<Mine>>> = const { std::cell::RefCell::new(None) };
}
fn mine() -> Option<Arc<Mine>> {
    #[cfg(test)]
    return IN_TEST.with_borrow(Clone::clone);
    #[cfg(not(test))]
    match HOW.load(Relaxed) {
        1 => None,
        2 => NOW.read().unwrap_or_else(|e| e.into_inner()).clone(),
        _ => {
            put(All::read());
            mine()
        }
    }
}
/// As if they had been read from the file.
#[cfg(test)]
pub(super) fn put_lines(s: &str) {
    put(All::parse(s));
}
fn put(all: All) {
    let new = (all != All::default()).then(|| Arc::new(Mine::new(all)));
    #[cfg(test)]
    IN_TEST.set(new.clone());
    let how = 1 + new.is_some() as u8;
    if !cfg!(test) {
        *NOW.write().unwrap_or_else(|e| e.into_inner()) = new;
        HOW.store(how, Relaxed);
    }
}

/// What a window has of them.
#[derive(Default)]
pub(super) struct State {
    /// The buttons of the quick access bar as painted last: where, what, its name and its place.
    places: Vec<(Rect, Action, &'static str, Option<usize>)>,
    /// The orders put in the format bar, and their names.
    added: Vec<(Rect, Action, &'static str)>,
    /// The dialog asks where to write what it has.
    save_as: bool,
    /// The width of the window then.
    wide: f32,
    /// How the orders whose menu has to be asked are, and what they were asked for.
    states: Vec<(Action, ribbon::Can)>,
    asked: Option<ribbon::Asked>,
    /// Something was done since.
    pub stale: bool,
}

impl App {
    /// They changed, here or in another window.
    pub(super) fn bars_changed(&mut self) {
        self.my_bars = State { stale: true, ..State::default() };
        self.shared.buttons.forget();
        // Its tabs and groups may be others.
        self.ribbon_changed();
    }
    /// As they are in the file, which another program of the suite may have changed.
    fn bars_now(&self) -> All {
        let mut all = if cfg!(test) || crate::settings::in_memory() { mine().map_or_else(All::default, |m| m.all.clone()) } else { All::read() };
        for (b, k) in all.of.iter_mut().zip(KINDS) {
            let out = format::out_of(b, k);
            b.bar_without = (!out.is_empty()).then_some(out);
        }
        all
    }
    fn set_bars(&mut self, mut all: All) {
        if let Some(v) = all.keys.take() {
            self.keys_from_lines(&v);
        }
        for b in &mut all.of {
            b.bar_without.take_if(|v| v.is_empty());
        }
        let kept = all.save().and_then(|_| {
            // The buttons that are out were here before, and now they are with the rest.
            let old = |a: &crate::settings::Settings| KINDS.iter().any(|k| a.value(format::old_key(*k)).is_some());
            if !old(&crate::settings::current()) { Ok(()) } else { crate::settings::change(|a| KINDS.iter().for_each(|k| a.remove(format::old_key(*k)))) }
        });
        if let Err(e) = kept {
            self.notify(e);
        }
        put(all);
        self.bars_changed();
        self.program.ask(windows::Ask::Settings(self.window));
    }
    pub(super) fn my_bars_op(&mut self, o: Op) -> Option<WindowCommand> {
        let k = self.menus_kind();
        match o {
            Op::Open(w) => self.open_my_bars(w),
            Op::Menu => self.quick_menu(),
            Op::Keys(i) => {
                self.menu = None;
                self.open_keys_of(k, catalog(k).get(i as usize)?.order);
            }
            Op::Add(_) | Op::Remove(_) | Op::Factory => {
                self.menu = None;
                let mut all = self.bars_now();
                let Some(b) = all.of.get_mut(k as usize) else { return None };
                match o {
                    Op::Add(i) => {
                        let key = &catalog(k).get(i as usize)?.key;
                        let v = b.quick.get_or_insert_with(|| factory_quick(k));
                        if v.len() < file::MOST && !v.contains(key) {
                            v.push(key.clone());
                        }
                    }
                    Op::Remove(i) => {
                        // Also by a name it had.
                        b.quick.get_or_insert_with(|| factory_quick(k)).retain(|x| by_key(k, x) != Some(i as usize));
                    }
                    _ => b.quick = None,
                }
                self.set_bars(all);
            }
        }
        None
    }
}
impl App {
    /// The dialog wants its bars in a file: asks for its name. What is written is in `shared.files.object`.
    pub(super) fn bars_file(&mut self) -> Option<WindowCommand> {
        if !std::mem::take(&mut self.my_bars.save_as) {
            return None;
        }
        let id = self.tabs.get(self.current)?.id;
        Some(WindowCommand::SaveAs { id, name: "rustyoffice.rustybars".into(), folder: None, pdf: false, purpose: SavePurpose::Picture })
    }
}
/// The orders that only the ribbon has: the name, the tab and the order.
pub(super) fn only_in_ribbon(k: Kind) -> impl Iterator<Item = (&'static str, &'static str, Action)> {
    catalog(k).iter().filter(|x| x.row.is_none()).map(|x| (if x.name.is_empty() { access::tooltip(x.order) } else { x.name }, x.menu, x.order))
}
/// The quick access bar from the factory, as it is written.
fn factory_quick(k: Kind) -> Vec<String> {
    quick::FACTORY.iter().filter_map(|a| Some(catalog(k)[by_order(k, *a)?].key.clone())).collect()
}
/// What an order put in a bar is called.
pub(super) fn title_in(b: shared::buttons::Bar, a: Action) -> &'static str {
    title_of(KINDS[b as usize % KINDS.len()], a)
}
/// The same in a program; empty if it is not one that can be put in a bar.
pub(super) fn title_of(k: Kind, a: Action) -> &'static str {
    by_order(k, a).map_or("", |i| catalog(k)[i].title())
}
